//! Módulo `inventario`: insumos con stock contra mínimo, entradas (compras), mermas y conteos
//! físicos, recetas con costo por porción (food cost) y lista de compras sugerida.
//!
//! También expone `aplicar_receta` y `avisar`, que usa `mesas` para descontar los insumos de cada
//! platillo vendido y publicar alertas de stock bajo en la bitácora en vivo.

use axum::Router;
use axum::extract::{Form, Path, Query, State};
use axum::response::{Redirect, Response};
use axum::routing::{get, post};
use minijinja::context;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteConnection};

use crate::auth::Sesion;
use crate::config::parse_centavos;
use crate::state::AppState;
use crate::util::{self, pesos};
use crate::web::{self, AppError, Pagina};

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/o/{org}/inventario", get(pagina))
        .route("/o/{org}/inventario/entrada", post(entrada))
        .route("/o/{org}/inventario/salida", post(salida))
        .route("/o/{org}/inventario/compra-sugerida", post(compra_sugerida))
}

// ---------------------------------------------------------------------------------------------
// Movimientos de stock (compartidos con `mesas`)
// ---------------------------------------------------------------------------------------------

/// Cambio de stock de un insumo tras un movimiento.
#[derive(Debug, Clone, Serialize)]
pub struct Cambio {
    pub insumo_id: i64,
    pub nombre: String,
    pub unidad: String,
    pub antes: f64,
    pub despues: f64,
    pub minimo: f64,
}

impl Cambio {
    /// El insumo acaba de bajar de su mínimo (sólo avisamos al cruzar, no en cada venta).
    pub fn cruzo_minimo(&self) -> bool {
        self.antes >= self.minimo && self.despues < self.minimo
    }
    /// El sistema marca menos de cero: el conteo no cuadra con lo vendido.
    pub fn insuficiente(&self) -> bool {
        self.despues < 0.0 && self.despues < self.antes
    }
}

/// Redondeo a 4 decimales para que los REAL no acumulen basura (3.5 - 0.06 …).
pub fn redondear(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

/// `1.2000` → `"1.2"`, `60.0` → `"60"`.
pub fn cantidad(x: f64) -> String {
    let s = format!("{:.2}", redondear(x));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_string() } else { s.to_string() }
}

/// Mueve el stock de un insumo (delta + entrada / − salida) y registra el movimiento.
async fn mover(
    conn: &mut SqliteConnection,
    org: &str,
    insumo_id: i64,
    delta: f64,
    motivo: &str,
    comanda_id: Option<i64>,
) -> Result<Option<Cambio>, sqlx::Error> {
    let fila: Option<(String, String, f64, f64)> = sqlx::query_as("SELECT nombre, unidad, stock, minimo FROM insumos WHERE id = ? AND org_id = ?")
        .bind(insumo_id)
        .bind(org)
        .fetch_optional(&mut *conn)
        .await?;
    let Some((nombre, unidad, antes, minimo)) = fila else { return Ok(None) };
    let delta = redondear(delta);
    let despues = redondear(antes + delta);
    sqlx::query("UPDATE insumos SET stock = ? WHERE id = ?").bind(despues).bind(insumo_id).execute(&mut *conn).await?;
    sqlx::query("INSERT INTO movimientos_inventario (org_id, insumo_id, cantidad, motivo, comanda_id, ts) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(org)
        .bind(insumo_id)
        .bind(delta)
        .bind(motivo)
        .bind(comanda_id)
        .bind(util::ahora_iso())
        .execute(&mut *conn)
        .await?;
    Ok(Some(Cambio { insumo_id, nombre, unidad, antes, despues, minimo }))
}

/// Descuenta (`porciones > 0`, venta) o devuelve (`porciones < 0`, platillo quitado de la cuenta)
/// los insumos de la receta de un platillo. Movimientos con motivo `venta`: el consumo neto del día
/// es la suma de esos movimientos.
pub async fn aplicar_receta(
    conn: &mut SqliteConnection,
    org: &str,
    servicio_id: i64,
    porciones: f64,
    comanda_id: Option<i64>,
) -> Result<Vec<Cambio>, sqlx::Error> {
    let receta: Vec<(i64, f64)> = sqlx::query_as(
        "SELECT r.insumo_id, r.cantidad FROM recetas r JOIN insumos i ON i.id = r.insumo_id WHERE r.servicio_id = ? AND i.org_id = ? ORDER BY i.nombre",
    )
    .bind(servicio_id)
    .bind(org)
    .fetch_all(&mut *conn)
    .await?;
    let mut cambios = Vec::with_capacity(receta.len());
    for (insumo_id, cant) in receta {
        if let Some(c) = mover(conn, org, insumo_id, -cant * porciones, "venta", comanda_id).await? {
            cambios.push(c);
        }
    }
    Ok(cambios)
}

/// Publica en la bitácora en vivo los insumos que acaban de quedar por debajo de su mínimo.
pub async fn avisar(st: &AppState, org: &str, cambios: &[Cambio]) {
    for c in cambios.iter().filter(|c| c.cruzo_minimo()) {
        let msg = format!(
            "⚠️ Stock bajo: {} {} {} (mínimo {} {})",
            c.nombre,
            cantidad(c.despues),
            c.unidad,
            cantidad(c.minimo),
            c.unidad
        );
        st.bitacora(org, "inventario", &msg, None, None).await;
    }
}

// ---------------------------------------------------------------------------------------------
// Página
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, FromRow)]
struct Insumo {
    id: i64,
    nombre: String,
    unidad: String,
    stock: f64,
    minimo: f64,
    costo_c: i64,
}

#[derive(Debug, Serialize)]
struct InsumoVista {
    id: i64,
    nombre: String,
    unidad: String,
    stock: String,
    minimo: String,
    costo_c: i64,
    valor_c: i64,
    bajo: bool,
    /// Ancho de la barra (0–100). La escala es 2× el mínimo: la marca del mínimo queda al 50 %.
    pct: i64,
}

#[derive(Debug, Serialize)]
struct Compra {
    id: i64,
    nombre: String,
    unidad: String,
    stock: String,
    cantidad: String,
    costo_c: i64,
}

#[derive(Debug, Serialize, FromRow)]
struct Movimiento {
    ts: String,
    nombre: String,
    unidad: String,
    cantidad: f64,
    motivo: String,
    comanda_id: Option<i64>,
    costo_c: i64,
}

#[derive(Debug, Serialize)]
struct MovimientoVista {
    ts: String,
    nombre: String,
    unidad: String,
    cantidad: String,
    entrada: bool,
    motivo: String,
    comanda_id: Option<i64>,
    valor_c: i64,
}

#[derive(Debug, Serialize)]
struct LineaReceta {
    nombre: String,
    cantidad: String,
    unidad: String,
    costo_c: i64,
}

#[derive(Debug, Serialize)]
pub struct CostoPlatillo {
    pub id: i64,
    pub nombre: String,
    pub categoria: String,
    pub precio_c: i64,
    /// Costo de insumos por porción.
    pub costo_c: i64,
    /// (precio − costo) / precio.
    pub margen_pct: i64,
    /// costo / precio.
    pub food_cost_pct: i64,
    lineas: Vec<LineaReceta>,
}

impl CostoPlatillo {
    fn nivel(&self) -> &'static str {
        match self.food_cost_pct {
            0..=30 => "sano",
            31..=38 => "atento",
            _ => "caro",
        }
    }
}

type FilaReceta = (i64, String, String, i64, Option<String>, Option<f64>, Option<String>, Option<i64>);

/// Costo por porción, precio y margen de cada platillo (con o sin receta).
pub async fn costos_platillos(st: &AppState, org: &str) -> Result<Vec<CostoPlatillo>, AppError> {
    let filas: Vec<FilaReceta> = sqlx::query_as(
        "SELECT s.id, s.nombre, s.categoria, s.precio_c, i.nombre, r.cantidad, i.unidad, i.costo_c
         FROM servicios s
         LEFT JOIN recetas r ON r.servicio_id = s.id
         LEFT JOIN insumos i ON i.id = r.insumo_id AND i.org_id = s.org_id
         WHERE s.org_id = ? AND s.activo = 1
         ORDER BY s.id, i.nombre",
    )
    .bind(org)
    .fetch_all(&st.db)
    .await?;
    let mut out: Vec<CostoPlatillo> = vec![];
    let mut crudo: Vec<f64> = vec![];
    for (id, nombre, categoria, precio_c, ins, cant, unidad, costo_u) in filas {
        if out.last().is_none_or(|p| p.id != id) {
            out.push(CostoPlatillo { id, nombre, categoria, precio_c, costo_c: 0, margen_pct: 0, food_cost_pct: 0, lineas: vec![] });
            crudo.push(0.0);
        }
        if let (Some(ins), Some(cant), Some(unidad), Some(costo_u), Some(p), Some(acum)) =
            (ins, cant, unidad, costo_u, out.last_mut(), crudo.last_mut())
        {
            let costo = cant * costo_u as f64;
            *acum += costo;
            p.lineas.push(LineaReceta { nombre: ins, cantidad: cantidad(cant), unidad, costo_c: costo.round() as i64 });
        }
    }
    for (p, costo) in out.iter_mut().zip(crudo) {
        p.costo_c = costo.round() as i64;
        if p.precio_c > 0 {
            p.food_cost_pct = ((costo / p.precio_c as f64) * 100.0).round() as i64;
            p.margen_pct = 100 - p.food_cost_pct;
        }
    }
    Ok(out)
}

#[derive(Debug, Deserialize, Default)]
pub struct Aviso {
    #[serde(default)]
    msg: String,
    #[serde(default)]
    error: String,
}

/// `GET /o/{org}/inventario`
async fn pagina(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, Query(q): Query<Aviso>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "inventario").await?;
    let insumos: Vec<Insumo> = sqlx::query_as("SELECT id, nombre, unidad, stock, minimo, costo_c FROM insumos WHERE org_id = ? ORDER BY nombre")
        .bind(&o.id)
        .fetch_all(&st.db)
        .await?;

    let mut valor_total = 0.0;
    let mut vista = Vec::with_capacity(insumos.len());
    let mut compras = vec![];
    let mut total_compra = 0.0;
    for i in &insumos {
        let valor = i.stock.max(0.0) * i.costo_c as f64;
        valor_total += valor;
        let bajo = i.stock < i.minimo;
        let escala = (i.minimo * 2.0).max(i.stock).max(0.0001);
        let pct = if i.minimo <= 0.0 { 100 } else { ((i.stock.max(0.0) / escala) * 100.0).round() as i64 };
        if bajo {
            let falta = redondear(i.minimo * 2.0 - i.stock);
            let costo = falta * i.costo_c as f64;
            total_compra += costo;
            compras.push(Compra {
                id: i.id,
                nombre: i.nombre.clone(),
                unidad: i.unidad.clone(),
                stock: cantidad(i.stock),
                cantidad: cantidad(falta),
                costo_c: costo.round() as i64,
            });
        }
        vista.push(InsumoVista {
            id: i.id,
            nombre: i.nombre.clone(),
            unidad: i.unidad.clone(),
            stock: cantidad(i.stock),
            minimo: cantidad(i.minimo),
            costo_c: i.costo_c,
            valor_c: valor.round() as i64,
            bajo,
            pct: pct.clamp(0, 100),
        });
    }

    let consumo: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(-m.cantidad * i.costo_c), 0.0) FROM movimientos_inventario m JOIN insumos i ON i.id = m.insumo_id
         WHERE m.org_id = ? AND m.motivo = 'venta' AND substr(m.ts, 1, 10) = ?",
    )
    .bind(&o.id)
    .bind(util::hoy())
    .fetch_one(&st.db)
    .await?;
    let mermas: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(-m.cantidad * i.costo_c), 0.0) FROM movimientos_inventario m JOIN insumos i ON i.id = m.insumo_id
         WHERE m.org_id = ? AND m.motivo = 'merma' AND substr(m.ts, 1, 7) = ?",
    )
    .bind(&o.id)
    .bind(util::hoy().get(..7).unwrap_or(""))
    .fetch_one(&st.db)
    .await?;

    let movs: Vec<Movimiento> = sqlx::query_as(
        "SELECT m.ts, i.nombre, i.unidad, m.cantidad, m.motivo, m.comanda_id, i.costo_c
         FROM movimientos_inventario m JOIN insumos i ON i.id = m.insumo_id
         WHERE m.org_id = ? ORDER BY m.id DESC LIMIT 25",
    )
    .bind(&o.id)
    .fetch_all(&st.db)
    .await?;
    let movimientos: Vec<MovimientoVista> = movs
        .into_iter()
        .map(|m| MovimientoVista {
            entrada: m.cantidad > 0.0,
            cantidad: format!("{}{}", if m.cantidad > 0.0 { "+" } else { "" }, cantidad(m.cantidad)),
            valor_c: (m.cantidad.abs() * m.costo_c as f64).round() as i64,
            ts: m.ts,
            nombre: m.nombre,
            unidad: m.unidad,
            motivo: m.motivo,
            comanda_id: m.comanda_id,
        })
        .collect();

    let platillos = costos_platillos(&st, &o.id).await?;
    let con_receta: Vec<&CostoPlatillo> = platillos.iter().filter(|p| !p.lineas.is_empty() && p.precio_c > 0).collect();
    let food_cost_prom = if con_receta.is_empty() {
        0
    } else {
        (con_receta.iter().map(|p| p.food_cost_pct).sum::<i64>() as f64 / con_receta.len() as f64).round() as i64
    };
    let estrella = con_receta.iter().max_by_key(|p| p.margen_pct).map(|p| context! { nombre => p.nombre, margen => p.margen_pct });
    let critico = con_receta.iter().min_by_key(|p| p.margen_pct).map(|p| context! { nombre => p.nombre, margen => p.margen_pct, food => p.food_cost_pct });
    let recetas: Vec<minijinja::Value> = platillos
        .iter()
        .map(|p| {
            context! {
                id => p.id, nombre => p.nombre, categoria => p.categoria, precio_c => p.precio_c, costo_c => p.costo_c,
                margen_pct => p.margen_pct, food_cost_pct => p.food_cost_pct, nivel => p.nivel(), lineas => p.lineas,
                utilidad_c => p.precio_c - p.costo_c, fc_ancho => p.food_cost_pct.clamp(0, 100),
            }
        })
        .collect();

    let alertas = vista.iter().filter(|i| i.bajo).count();
    web::render(
        &st,
        &s,
        Pagina::org(&o, "inventario"),
        "inventario.html",
        context! {
            insumos => vista,
            kpis => context! {
                valor_c => valor_total.round() as i64,
                alertas => alertas,
                total => insumos.len(),
                consumo_c => consumo.round() as i64,
                mermas_c => mermas.round() as i64,
                food_cost => food_cost_prom,
            },
            compras => compras,
            total_compra_c => total_compra.round() as i64,
            movimientos => movimientos,
            recetas => recetas,
            estrella => estrella,
            critico => critico,
            msg => q.msg,
            error => q.error,
        },
    )
}

// ---------------------------------------------------------------------------------------------
// Formularios
// ---------------------------------------------------------------------------------------------

fn volver(org: &str, msg: &str) -> Response {
    axum::response::IntoResponse::into_response(Redirect::to(&format!("/o/{org}/inventario?msg={}", urlencoding::encode(msg))))
}

fn volver_error(org: &str, msg: &str) -> Response {
    axum::response::IntoResponse::into_response(Redirect::to(&format!("/o/{org}/inventario?error={}", urlencoding::encode(msg))))
}

/// Cantidad positiva (acepta coma decimal).
fn parse_cantidad(s: &str) -> Option<f64> {
    let x: f64 = s.trim().replace(',', ".").parse().ok()?;
    (x.is_finite() && x > 0.0 && x < 100_000.0).then_some(redondear(x))
}

async fn insumo(st: &AppState, org: &str, id: i64) -> Result<Insumo, AppError> {
    sqlx::query_as("SELECT id, nombre, unidad, stock, minimo, costo_c FROM insumos WHERE id = ? AND org_id = ?")
        .bind(id)
        .bind(org)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NoEncontrado)
}

#[derive(Debug, Deserialize)]
pub struct EntradaForm {
    insumo_id: i64,
    #[serde(default)]
    cantidad: String,
    /// Costo por unidad en pesos (opcional: actualiza el costo del insumo).
    #[serde(default)]
    costo: String,
}

/// `POST /o/{org}/inventario/entrada` — compra / recepción de mercancía.
async fn entrada(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Form(f): Form<EntradaForm>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "inventario").await?;
    let i = insumo(&st, &o.id, f.insumo_id).await?;
    let Some(cant) = parse_cantidad(&f.cantidad) else {
        return Ok(volver_error(&o.id, "Escribe una cantidad mayor a cero"));
    };
    let costo = if f.costo.trim().is_empty() {
        None
    } else {
        match parse_centavos(&f.costo).filter(|c| *c > 0) {
            Some(c) => Some(c),
            None => return Ok(volver_error(&o.id, "El costo por unidad no es válido")),
        }
    };
    let mut tx = st.db.begin().await?;
    if let Some(c) = costo {
        sqlx::query("UPDATE insumos SET costo_c = ? WHERE id = ?").bind(c).bind(i.id).execute(&mut *tx).await?;
    }
    mover(&mut tx, &o.id, i.id, cant, "compra", None).await?;
    tx.commit().await?;
    let costo_u = costo.unwrap_or(i.costo_c);
    let total = (cant * costo_u as f64).round() as i64;
    let msg = format!("📦 Entrada de inventario: +{} {} de {} ({})", cantidad(cant), i.unidad, i.nombre, pesos(total));
    st.bitacora(&o.id, "inventario", &msg, None, None).await;
    Ok(volver(&o.id, &format!("Entrada registrada: +{} {} de {}", cantidad(cant), i.unidad, i.nombre)))
}

#[derive(Debug, Deserialize)]
pub struct SalidaForm {
    insumo_id: i64,
    #[serde(default)]
    cantidad: String,
    /// `merma` (se pierde la cantidad) | `ajuste` (conteo físico: la cantidad es el stock real).
    #[serde(default)]
    tipo: String,
}

/// `POST /o/{org}/inventario/salida` — merma o conteo físico.
async fn salida(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Form(f): Form<SalidaForm>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "inventario").await?;
    let i = insumo(&st, &o.id, f.insumo_id).await?;
    let ajuste = f.tipo == "ajuste";
    let cant = if ajuste {
        // El conteo físico puede ser cero.
        match f.cantidad.trim().replace(',', ".").parse::<f64>() {
            Ok(x) if x.is_finite() && (0.0..100_000.0).contains(&x) => redondear(x),
            _ => return Ok(volver_error(&o.id, "Escribe el stock contado (cero o más)")),
        }
    } else {
        match parse_cantidad(&f.cantidad) {
            Some(x) => x,
            None => return Ok(volver_error(&o.id, "Escribe una cantidad mayor a cero")),
        }
    };
    let delta = if ajuste { redondear(cant - i.stock) } else { -cant };
    if ajuste && delta == 0.0 {
        return Ok(volver(&o.id, &format!("{}: el conteo coincide con el sistema", i.nombre)));
    }
    let mut tx = st.db.begin().await?;
    let cambio = mover(&mut tx, &o.id, i.id, delta, if ajuste { "ajuste" } else { "merma" }, None).await?;
    tx.commit().await?;
    let valor = pesos((delta.abs() * i.costo_c as f64).round() as i64);
    let msg = if ajuste {
        format!("📋 Conteo físico de {}: {} {} (ajuste {}{} {})", i.nombre, cantidad(cant), i.unidad, if delta > 0.0 { "+" } else { "" }, cantidad(delta), i.unidad)
    } else {
        format!("🗑️ Merma registrada: −{} {} de {} ({valor})", cantidad(cant), i.unidad, i.nombre)
    };
    st.bitacora(&o.id, "inventario", &msg, None, None).await;
    if let Some(c) = cambio {
        avisar(&st, &o.id, &[c]).await;
    }
    Ok(volver(&o.id, if ajuste { "Conteo físico registrado" } else { "Merma registrada" }))
}

/// `POST /o/{org}/inventario/compra-sugerida` — recibe de una vez el pedido sugerido (cada insumo
/// bajo su mínimo sube a 2× mínimo) y lo deja programado como egreso al proveedor.
async fn compra_sugerida(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "inventario").await?;
    let bajos: Vec<Insumo> = sqlx::query_as("SELECT id, nombre, unidad, stock, minimo, costo_c FROM insumos WHERE org_id = ? AND stock < minimo ORDER BY nombre")
        .bind(&o.id)
        .fetch_all(&st.db)
        .await?;
    if bajos.is_empty() {
        return Ok(volver(&o.id, "No hay insumos por debajo del mínimo"));
    }
    let mut total = 0.0;
    let mut tx = st.db.begin().await?;
    for i in &bajos {
        let falta = redondear(i.minimo * 2.0 - i.stock);
        total += falta * i.costo_c as f64;
        mover(&mut tx, &o.id, i.id, falta, "compra", None).await?;
    }
    let total_c = total.round() as i64;
    let nombres: Vec<&str> = bajos.iter().map(|i| i.nombre.as_str()).collect();
    sqlx::query("INSERT INTO egresos (org_id, tipo, beneficiario, concepto, monto_c, fecha, estado) VALUES (?, 'proveedor', 'Proveedor de insumos', ?, ?, ?, 'programado')")
        .bind(&o.id)
        .bind(format!("Compra sugerida: {}", nombres.join(", ")))
        .bind(total_c)
        .bind(util::hoy())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let msg = format!("📦 Pedido sugerido recibido: {} insumos repuestos · {} programado al proveedor", bajos.len(), pesos(total_c));
    st.bitacora(&o.id, "inventario", &msg, None, None).await;
    Ok(volver(&o.id, &format!("Pedido recibido: {} insumos repuestos ({})", bajos.len(), pesos(total_c))))
}

/// Estado de prueba con las recetas demo garantizadas. `demo::restaurante` mezcla `?` y `?2` en
/// el INSERT de recetas y sqlx los numera distinto que SQLite (no se insertan); mientras eso se
/// corrige allá, las pruebas siembran las recetas con parámetros numerados (idempotente).
#[cfg(test)]
pub(crate) async fn estado_prueba() -> AppState {
    let st = crate::pruebas::estado().await;
    let recetas: &[(&str, &[(&str, f64)])] = &[
        ("Tacos al pastor (orden de 5)", &[("Carne al pastor", 0.15), ("Tortilla de maíz", 0.12)]),
        ("Enchiladas suizas", &[("Pollo deshebrado", 0.12), ("Tortilla de maíz", 0.1), ("Queso", 0.05), ("Crema", 0.06)]),
        ("Arrachera con guarnición", &[("Arrachera", 0.3), ("Arroz", 0.1), ("Aguacate", 0.06), ("Tortilla de maíz", 0.08)]),
        ("Sopa de tortilla", &[("Tortilla de maíz", 0.06), ("Queso", 0.03), ("Crema", 0.03), ("Aguacate", 0.04)]),
        ("Guacamole con totopos", &[("Aguacate", 0.25), ("Tortilla de maíz", 0.1)]),
        ("Agua fresca de horchata", &[("Horchata (base)", 0.4)]),
        ("Café de olla", &[("Café molido", 0.02)]),
        ("Flan napolitano", &[("Leche", 0.15), ("Huevo", 2.0)]),
    ];
    for (platillo, ins) in recetas {
        for (insumo, cant) in *ins {
            sqlx::query(
                "INSERT OR IGNORE INTO recetas (servicio_id, insumo_id, cantidad)
                 SELECT s.id, i.id, ?1 FROM servicios s, insumos i WHERE s.org_id = ?2 AND i.org_id = ?2 AND s.nombre = ?3 AND i.nombre = ?4",
            )
            .bind(cant)
            .bind("la-frontera-cocina")
            .bind(platillo)
            .bind(insumo)
            .execute(&st.db)
            .await
            .expect("recetas demo");
        }
    }
    st
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use tower::ServiceExt;

    use super::*;

    const ORG: &str = "la-frontera-cocina";

    async fn stock(st: &AppState, nombre: &str) -> f64 {
        sqlx::query_scalar("SELECT stock FROM insumos WHERE org_id = ? AND nombre = ?").bind(ORG).bind(nombre).fetch_one(&st.db).await.expect("stock")
    }
    async fn id_insumo(st: &AppState, nombre: &str) -> i64 {
        sqlx::query_scalar("SELECT id FROM insumos WHERE org_id = ? AND nombre = ?").bind(ORG).bind(nombre).fetch_one(&st.db).await.expect("insumo")
    }

    async fn form(st: &AppState, url: &str, cuerpo: &str) -> StatusCode {
        let (cookie, csrf) = crate::pruebas::cookie(st, "jurado");
        let req = Request::post(url)
            .header(header::COOKIE, cookie)
            .header("x-csrf", csrf)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(cuerpo.to_string()))
            .expect("req");
        crate::app(st.clone()).oneshot(req).await.expect("resp").status()
    }

    #[test]
    fn formatos_de_cantidad() {
        assert_eq!(cantidad(1.2), "1.2");
        assert_eq!(cantidad(60.0), "60");
        assert_eq!(cantidad(3.5 - 0.06 - 0.04), "3.4");
        assert_eq!(cantidad(-0.0001), "0");
        assert_eq!(parse_cantidad("1,5"), Some(1.5));
        assert_eq!(parse_cantidad("-2"), None);
        assert_eq!(parse_cantidad("abc"), None);
    }

    #[tokio::test]
    async fn pagina_y_food_cost() {
        let st = estado_prueba().await;
        let (cookie, _) = crate::pruebas::cookie(&st, "jurado");
        let req = Request::get(format!("/o/{ORG}/inventario")).header(header::COOKIE, cookie).body(Body::empty()).expect("req");
        let r = crate::app(st.clone()).oneshot(req).await.expect("resp");
        assert_eq!(r.status(), StatusCode::OK);
        let html = String::from_utf8(axum::body::to_bytes(r.into_body(), usize::MAX).await.expect("cuerpo").to_vec()).expect("utf8");
        assert!(html.contains("Aguacate") && html.contains("Lista de compras"));

        let p = costos_platillos(&st, ORG).await.expect("costos");
        let tacos = p.iter().find(|p| p.nombre.starts_with("Tacos al pastor")).expect("tacos");
        // 0.15 kg × $180 + 0.12 kg × $26 = $27.00 + $3.12
        assert_eq!(tacos.costo_c, 3012);
        assert_eq!(tacos.food_cost_pct, 26);
        assert_eq!(tacos.margen_pct, 74);
    }

    #[tokio::test]
    async fn entradas_mermas_ajustes_y_compra_sugerida() {
        let st = estado_prueba().await;
        let agua = id_insumo(&st, "Aguacate").await;
        let base = format!("/o/{ORG}/inventario");

        assert_eq!(form(&st, &format!("{base}/entrada"), &format!("insumo_id={agua}&cantidad=2,5&costo=70")).await, StatusCode::SEE_OTHER);
        assert!((stock(&st, "Aguacate").await - 6.0).abs() < 1e-9);
        let costo: i64 = sqlx::query_scalar("SELECT costo_c FROM insumos WHERE id = ?").bind(agua).fetch_one(&st.db).await.expect("costo");
        assert_eq!(costo, 7000);

        assert_eq!(form(&st, &format!("{base}/salida"), &format!("insumo_id={agua}&cantidad=4.5&tipo=merma")).await, StatusCode::SEE_OTHER);
        assert!((stock(&st, "Aguacate").await - 1.5).abs() < 1e-9);
        let alerta: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bitacora WHERE org_id = ? AND tipo = 'inventario' AND mensaje LIKE '%Stock bajo: Aguacate%'")
            .bind(ORG)
            .fetch_one(&st.db)
            .await
            .expect("bitácora");
        assert_eq!(alerta, 1);

        assert_eq!(form(&st, &format!("{base}/salida"), &format!("insumo_id={agua}&cantidad=1&tipo=ajuste")).await, StatusCode::SEE_OTHER);
        assert!((stock(&st, "Aguacate").await - 1.0).abs() < 1e-9);
        let motivos: Vec<String> = sqlx::query_scalar("SELECT motivo FROM movimientos_inventario WHERE insumo_id = ? ORDER BY id").bind(agua).fetch_all(&st.db).await.expect("movs");
        assert_eq!(motivos, ["compra", "merma", "ajuste"]);

        // Cantidad inválida: no mueve nada.
        assert_eq!(form(&st, &format!("{base}/entrada"), &format!("insumo_id={agua}&cantidad=0")).await, StatusCode::SEE_OTHER);
        assert!((stock(&st, "Aguacate").await - 1.0).abs() < 1e-9);

        // Compra sugerida: el aguacate (mínimo 2) sube a 4 y queda un egreso programado.
        assert_eq!(form(&st, &format!("{base}/compra-sugerida"), "").await, StatusCode::SEE_OTHER);
        assert!((stock(&st, "Aguacate").await - 4.0).abs() < 1e-9);
        let egreso: i64 = sqlx::query_scalar("SELECT monto_c FROM egresos WHERE org_id = ? AND concepto LIKE 'Compra sugerida%'").bind(ORG).fetch_one(&st.db).await.expect("egreso");
        assert_eq!(egreso, 3 * 7000);
    }

    #[tokio::test]
    async fn otro_giro_no_tiene_inventario() {
        let st = estado_prueba().await;
        let (cookie, _) = crate::pruebas::cookie(&st, "jurado");
        let req = Request::get("/o/hospital-valle-alto/inventario").header(header::COOKIE, cookie).body(Body::empty()).expect("req");
        let r = crate::app(st.clone()).oneshot(req).await.expect("resp");
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
    }
}
