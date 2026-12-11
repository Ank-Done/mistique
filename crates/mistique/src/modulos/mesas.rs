//! Módulo `mesas`: plano del salón, comandas y la cuenta cobrada por CoDi.
//!
//! - Cada platillo agregado descuenta sus insumos por receta (`inventario::aplicar_receta`); si se
//!   quita, se devuelven. Si el sistema marca stock insuficiente **se permite la venta y se avisa**:
//!   el platillo ya está en la mesa y el conteo del sistema puede ir atrasado; el faltante queda
//!   visible (stock negativo + aviso) para corregirlo con una entrada o un conteo físico.
//! - «Pedir la cuenta» crea un cobro CoDi (`origen_tipo = "comanda"`): al pagarse,
//!   `cobros::reaccionar` marca la comanda pagada y la mesa queda libre.
//! - «Dividir cuenta» crea N QR (`origen_tipo = "caja"`, ligados en `comanda_cobros`); este módulo
//!   cierra la comanda cuando todas las partes están pagadas (al consultar el plano o la cuenta).

use std::collections::BTreeMap;

use axum::Router;
use axum::extract::{Form, Path, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use chrono::NaiveDateTime;
use minijinja::context;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;

use super::inventario;
use crate::auth::Sesion;
use crate::cobros::{self, CobroNuevo};
use crate::state::AppState;
use crate::util::{self, pesos};
use crate::web::{self, AppError, Org, Pagina};

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/o/{org}/mesas", get(plano))
        .route("/o/{org}/mesas/plano", get(plano_parcial))
        .route("/o/{org}/mesas/{mesa_id}", get(mesa))
        .route("/o/{org}/mesas/{mesa_id}/abrir", post(abrir))
        .route("/o/{org}/mesas/comandas/{id}", get(cuenta_json))
        .route("/o/{org}/mesas/comandas/{id}/items", post(item))
        .route("/o/{org}/mesas/comandas/{id}/cobro", post(cobro))
        .route("/o/{org}/mesas/comandas/{id}/dividir", post(dividir))
        .route("/o/{org}/mesas/comandas/{id}/editar", post(editar))
        .route("/o/{org}/mesas/comandas/{id}/cancelar", post(cancelar))
}

/// Propinas que ofrece la pantalla (cualquier valor 0–30 % es válido en el servidor).
pub const PROPINAS: [i64; 4] = [0, 10, 15, 20];

/// Propina redondeada al centavo.
pub fn propina(subtotal_c: i64, pct: i64) -> i64 {
    (subtotal_c * pct + 50) / 100
}

/// Reparte `total_c` en `n` partes iguales; la última absorbe los centavos sobrantes.
pub fn partes_iguales(total_c: i64, n: i64) -> Vec<i64> {
    if n <= 0 {
        return vec![];
    }
    let base = total_c / n;
    let mut v = vec![base; n as usize];
    if let Some(u) = v.last_mut() {
        *u += total_c - base * n;
    }
    v
}

fn minutos_desde(iso: &str) -> i64 {
    const F: &str = "%Y-%m-%d %H:%M:%S";
    match (NaiveDateTime::parse_from_str(iso, F), NaiveDateTime::parse_from_str(&util::ahora_iso(), F)) {
        (Ok(a), Ok(b)) => (b - a).num_minutes().max(0),
        _ => 0,
    }
}

/// `{ok:false, error}` para errores de solicitud; 404/500 se respetan.
fn responder(r: Result<Value, AppError>) -> Response {
    match r {
        Ok(v) => web::json_ok(v),
        Err(AppError::Solicitud(m)) => web::json_ok(json!({ "ok": false, "error": m })),
        Err(e) => e.into_response(),
    }
}

// ---------------------------------------------------------------------------------------------
// Datos
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Serialize, FromRow)]
struct MesaFila {
    id: i64,
    nombre: String,
    lugares: i64,
    comanda_id: Option<i64>,
    estado: Option<String>,
    mesero: Option<String>,
    abierta: Option<String>,
    cobro_id: Option<String>,
    propina_pct: Option<i64>,
    items: i64,
    subtotal_c: i64,
    #[sqlx(skip)]
    minutos: i64,
    #[sqlx(skip)]
    total_c: i64,
}

#[derive(Debug, Serialize, FromRow)]
struct Mesa {
    id: i64,
    nombre: String,
    lugares: i64,
}

#[derive(Debug, Serialize, FromRow)]
struct Persona {
    id: i64,
    nombre: String,
}

#[derive(Debug, Serialize, FromRow)]
struct Platillo {
    id: i64,
    nombre: String,
    categoria: String,
    precio_c: i64,
}

#[derive(Debug, Serialize)]
struct Categoria {
    nombre: String,
    platillos: Vec<Platillo>,
}

#[derive(Debug, Serialize, FromRow)]
struct Item {
    servicio_id: i64,
    nombre: String,
    cantidad: i64,
    precio_c: i64,
    importe_c: i64,
}

#[derive(Debug, Serialize, FromRow)]
struct Parte {
    parte: i64,
    cobro_id: String,
    monto_c: i64,
    estado: String,
}

#[derive(Debug, FromRow)]
struct ComandaFila {
    id: i64,
    mesa_id: i64,
    mesa: String,
    estado: String,
    mesero: Option<String>,
    propina_pct: i64,
    cobro_id: Option<String>,
    abierta: String,
    cerrada: Option<String>,
}

/// La cuenta de una mesa, tal como la pinta la pantalla de la comanda.
#[derive(Debug, Serialize)]
struct Cuenta {
    id: i64,
    mesa_id: i64,
    mesa: String,
    estado: String,
    mesero: Option<String>,
    propina_pct: i64,
    cobro_id: Option<String>,
    cobro_estado: Option<String>,
    cobro_canal: Option<String>,
    cobro_link: Option<String>,
    abierta: String,
    cerrada: Option<String>,
    minutos: i64,
    items: Vec<Item>,
    num_items: i64,
    subtotal_c: i64,
    propina_c: i64,
    total_c: i64,
    /// Costo de insumos de lo servido (food cost de la mesa).
    costo_c: i64,
    partes: Vec<Parte>,
    /// Porciones que alcanzan con el stock actual, por platillo con receta.
    disponibles: BTreeMap<String, i64>,
    folio: Option<String>,
}

async fn org_mesas(st: &AppState, org: &str) -> Result<Org, AppError> {
    web::org_con(st, org, "mesas").await
}

async fn comanda_fila(st: &AppState, org: &str, id: i64) -> Result<ComandaFila, AppError> {
    sqlx::query_as(
        "SELECT c.id, c.mesa_id, m.nombre AS mesa, c.estado, p.nombre AS mesero, c.propina_pct, c.cobro_id, c.abierta, c.cerrada
         FROM comandas c JOIN mesas m ON m.id = c.mesa_id LEFT JOIN personal p ON p.id = c.mesero_id
         WHERE c.id = ? AND c.org_id = ?",
    )
    .bind(id)
    .bind(org)
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::NoEncontrado)
}

async fn disponibles(st: &AppState, org: &str) -> Result<BTreeMap<String, i64>, AppError> {
    let filas: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT r.servicio_id, MIN(CAST(i.stock / r.cantidad + 0.000001 AS INTEGER))
         FROM recetas r JOIN insumos i ON i.id = r.insumo_id
         WHERE i.org_id = ? AND r.cantidad > 0 GROUP BY r.servicio_id",
    )
    .bind(org)
    .fetch_all(&st.db)
    .await?;
    Ok(filas.into_iter().map(|(id, n)| (id.to_string(), n.max(0))).collect())
}

/// Cierra la comanda dividida si todas sus partes están pagadas. `true` si la cerró ahora.
async fn revisar_division(st: &AppState, org: &str, comanda_id: i64) -> Result<bool, AppError> {
    let (n, pagadas): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(co.estado = 'pagado'), 0) FROM comanda_cobros cc JOIN cobros co ON co.id = cc.cobro_id WHERE cc.comanda_id = ?",
    )
    .bind(comanda_id)
    .fetch_one(&st.db)
    .await?;
    if n == 0 || pagadas < n {
        return Ok(false);
    }
    let cerrada = sqlx::query("UPDATE comandas SET estado = 'pagada', cerrada = ? WHERE id = ? AND org_id = ? AND estado = 'por_cobrar'")
        .bind(util::ahora_iso())
        .bind(comanda_id)
        .bind(org)
        .execute(&st.db)
        .await?
        .rows_affected()
        == 1;
    if cerrada {
        let mesa: String = sqlx::query_scalar("SELECT m.nombre FROM comandas c JOIN mesas m ON m.id = c.mesa_id WHERE c.id = ?")
            .bind(comanda_id)
            .fetch_one(&st.db)
            .await?;
        st.bitacora(org, "mesa", &format!("🍽️ Cuenta dividida pagada ({n} de {n} QR CoDi) y mesa liberada: {mesa}"), None, None).await;
    }
    Ok(cerrada)
}

async fn revisar_divisiones(st: &AppState, org: &str) -> Result<(), AppError> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT c.id FROM comandas c JOIN comanda_cobros cc ON cc.comanda_id = c.id WHERE c.org_id = ? AND c.estado = 'por_cobrar'",
    )
    .bind(org)
    .fetch_all(&st.db)
    .await?;
    for id in ids {
        revisar_division(st, org, id).await?;
    }
    Ok(())
}

async fn cargar_cuenta(st: &AppState, org: &str, id: i64) -> Result<Cuenta, AppError> {
    revisar_division(st, org, id).await?;
    let c = comanda_fila(st, org, id).await?;
    let items: Vec<Item> = sqlx::query_as(
        "SELECT ci.servicio_id, s.nombre, ci.cantidad, ci.precio_c, ci.cantidad * ci.precio_c AS importe_c
         FROM comanda_items ci JOIN servicios s ON s.id = ci.servicio_id WHERE ci.comanda_id = ? ORDER BY ci.id",
    )
    .bind(id)
    .fetch_all(&st.db)
    .await?;
    let costo: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(ci.cantidad * r.cantidad * i.costo_c), 0.0)
         FROM comanda_items ci JOIN recetas r ON r.servicio_id = ci.servicio_id JOIN insumos i ON i.id = r.insumo_id
         WHERE ci.comanda_id = ?",
    )
    .bind(id)
    .fetch_one(&st.db)
    .await?;
    let partes: Vec<Parte> = sqlx::query_as(
        "SELECT cc.parte, co.id AS cobro_id, co.monto_c, co.estado FROM comanda_cobros cc JOIN cobros co ON co.id = cc.cobro_id
         WHERE cc.comanda_id = ? ORDER BY cc.parte",
    )
    .bind(id)
    .fetch_all(&st.db)
    .await?;
    let cobro: Option<(String, String, String)> = match &c.cobro_id {
        Some(cid) => sqlx::query_as("SELECT estado, canal, link_url FROM cobros WHERE id = ?").bind(cid).fetch_optional(&st.db).await?,
        None => None,
    };
    let folio: Option<String> = match &c.cobro_id {
        Some(cid) => sqlx::query_scalar("SELECT folio FROM facturas WHERE cobro_id = ? ORDER BY id DESC LIMIT 1").bind(cid).fetch_optional(&st.db).await?,
        None => None,
    };
    let subtotal_c: i64 = items.iter().map(|i| i.importe_c).sum();
    let num_items: i64 = items.iter().map(|i| i.cantidad).sum();
    let propina_c = propina(subtotal_c, c.propina_pct);
    let (cobro_estado, cobro_canal, cobro_link) = match cobro {
        Some((e, ca, l)) => (Some(e), Some(ca), (!l.is_empty()).then_some(l)),
        None => (None, None, None),
    };
    Ok(Cuenta {
        minutos: minutos_desde(&c.abierta),
        id: c.id,
        mesa_id: c.mesa_id,
        mesa: c.mesa,
        estado: c.estado,
        mesero: c.mesero,
        propina_pct: c.propina_pct,
        cobro_id: c.cobro_id,
        cobro_estado,
        cobro_canal,
        cobro_link,
        abierta: c.abierta,
        cerrada: c.cerrada,
        items,
        num_items,
        subtotal_c,
        propina_c,
        total_c: subtotal_c + propina_c,
        costo_c: costo.round() as i64,
        partes,
        disponibles: disponibles(st, org).await?,
        folio,
    })
}

async fn mesas_del_salon(st: &AppState, org: &str) -> Result<Vec<MesaFila>, AppError> {
    let mut mesas: Vec<MesaFila> = sqlx::query_as(
        "SELECT m.id, m.nombre, m.lugares, c.id AS comanda_id, c.estado, p.nombre AS mesero, c.abierta, c.cobro_id, c.propina_pct,
                COALESCE((SELECT SUM(cantidad) FROM comanda_items WHERE comanda_id = c.id), 0) AS items,
                COALESCE((SELECT SUM(cantidad * precio_c) FROM comanda_items WHERE comanda_id = c.id), 0) AS subtotal_c
         FROM mesas m
         LEFT JOIN comandas c ON c.id = (SELECT id FROM comandas WHERE mesa_id = m.id AND estado IN ('abierta', 'por_cobrar') ORDER BY id DESC LIMIT 1)
         LEFT JOIN personal p ON p.id = c.mesero_id
         WHERE m.org_id = ? ORDER BY m.id",
    )
    .bind(org)
    .fetch_all(&st.db)
    .await?;
    for m in &mut mesas {
        m.minutos = m.abierta.as_deref().map(minutos_desde).unwrap_or(0);
        m.total_c = m.subtotal_c + if m.estado.as_deref() == Some("por_cobrar") { propina(m.subtotal_c, m.propina_pct.unwrap_or(0)) } else { 0 };
    }
    Ok(mesas)
}

#[derive(Debug, Serialize, Default, PartialEq)]
struct Kpis {
    total: i64,
    ocupadas: i64,
    por_cobrar: i64,
    ocupacion_pct: i64,
    ventas_c: i64,
    tickets: i64,
    promedio_c: i64,
    propinas_c: i64,
    en_mesa_c: i64,
}

async fn kpis(st: &AppState, org: &str, mesas: &[MesaFila]) -> Result<Kpis, AppError> {
    let pagadas: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT c.propina_pct, COALESCE(SUM(ci.cantidad * ci.precio_c), 0)
         FROM comandas c LEFT JOIN comanda_items ci ON ci.comanda_id = c.id
         WHERE c.org_id = ? AND c.estado = 'pagada' AND substr(c.cerrada, 1, 10) = ?
         GROUP BY c.id",
    )
    .bind(org)
    .bind(util::hoy())
    .fetch_all(&st.db)
    .await?;
    let ventas_c: i64 = pagadas.iter().map(|(_, s)| s).sum();
    let propinas_c: i64 = pagadas.iter().map(|(p, s)| propina(*s, *p)).sum();
    let tickets = pagadas.len() as i64;
    let total = mesas.len() as i64;
    let ocupadas = mesas.iter().filter(|m| m.estado.is_some()).count() as i64;
    Ok(Kpis {
        total,
        ocupadas,
        por_cobrar: mesas.iter().filter(|m| m.estado.as_deref() == Some("por_cobrar")).count() as i64,
        ocupacion_pct: if total > 0 { ocupadas * 100 / total } else { 0 },
        ventas_c,
        tickets,
        promedio_c: if tickets > 0 { ventas_c / tickets } else { 0 },
        propinas_c,
        en_mesa_c: mesas.iter().map(|m| m.total_c).sum(),
    })
}

async fn meseros(st: &AppState, org: &str) -> Result<Vec<Persona>, AppError> {
    Ok(sqlx::query_as("SELECT id, nombre FROM personal WHERE org_id = ? AND activo = 1 AND rol LIKE 'Meser%' ORDER BY nombre")
        .bind(org)
        .fetch_all(&st.db)
        .await?)
}

async fn datos_plano(st: &AppState, o: &Org) -> Result<minijinja::Value, AppError> {
    revisar_divisiones(st, &o.id).await?;
    let mesas = mesas_del_salon(st, &o.id).await?;
    let k = kpis(st, &o.id, &mesas).await?;
    Ok(context! { mesas => mesas, kpis => k })
}

// ---------------------------------------------------------------------------------------------
// Páginas
// ---------------------------------------------------------------------------------------------

/// `GET /o/{org}/mesas` — plano del salón.
async fn plano(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = org_mesas(&st, &org).await?;
    let datos = datos_plano(&st, &o).await?;
    let meseros = meseros(&st, &o.id).await?;
    web::render(&st, &s, Pagina::org(&o, "mesas"), "mesas.html", context! { meseros => meseros, ..datos })
}

/// `GET /o/{org}/mesas/plano` — sólo la rejilla y los KPIs (refresco en vivo).
async fn plano_parcial(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = org_mesas(&st, &org).await?;
    let datos = datos_plano(&st, &o).await?;
    let html = st.tpl.get_template("mesas_plano.html")?.render(context! { org => o, ..datos })?;
    Ok(Html(html).into_response())
}

/// `GET /o/{org}/mesas/{mesa_id}` — la comanda de la mesa (o el botón para abrirla).
async fn mesa(State(st): State<AppState>, s: Sesion, Path((org, mesa_id)): Path<(String, i64)>) -> Result<Response, AppError> {
    let o = org_mesas(&st, &org).await?;
    let m: Mesa = sqlx::query_as("SELECT id, nombre, lugares FROM mesas WHERE id = ? AND org_id = ?")
        .bind(mesa_id)
        .bind(&o.id)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NoEncontrado)?;
    revisar_divisiones(&st, &o.id).await?;
    let abierta: Option<i64> = sqlx::query_scalar("SELECT id FROM comandas WHERE mesa_id = ? AND estado IN ('abierta', 'por_cobrar') ORDER BY id DESC LIMIT 1")
        .bind(m.id)
        .fetch_optional(&st.db)
        .await?;
    let cuenta = match abierta {
        Some(id) => Some(cargar_cuenta(&st, &o.id, id).await?),
        None => None,
    };
    let platillos: Vec<Platillo> = sqlx::query_as("SELECT id, nombre, categoria, precio_c FROM servicios WHERE org_id = ? AND activo = 1 ORDER BY id")
        .bind(&o.id)
        .fetch_all(&st.db)
        .await?;
    // Orden de carta: entradas, platillos, bebidas, postres; luego lo demás.
    const ORDEN: [&str; 4] = ["Entradas", "Platillos", "Bebidas", "Postres"];
    let mut menu: Vec<Categoria> = vec![];
    for p in platillos {
        let cat = if p.categoria.trim().is_empty() { "Otros".to_string() } else { p.categoria.clone() };
        match menu.iter_mut().find(|c| c.nombre == cat) {
            Some(c) => c.platillos.push(p),
            None => menu.push(Categoria { nombre: cat, platillos: vec![p] }),
        }
    }
    menu.sort_by_key(|c| ORDEN.iter().position(|x| *x == c.nombre).unwrap_or(ORDEN.len()));
    let ultima: Option<(i64, String)> = if cuenta.is_none() {
        sqlx::query_as("SELECT id, COALESCE(cerrada, '') FROM comandas WHERE mesa_id = ? AND estado = 'pagada' ORDER BY id DESC LIMIT 1")
            .bind(m.id)
            .fetch_optional(&st.db)
            .await?
    } else {
        None
    };
    web::render(
        &st,
        &s,
        Pagina::org(&o, "mesas"),
        "mesas_comanda.html",
        context! {
            mesa => m,
            cuenta => cuenta,
            menu => menu,
            meseros => meseros(&st, &o.id).await?,
            propinas => PROPINAS,
            ultima => ultima.map(|(id, cerrada)| context! { id => id, cerrada => cerrada }),
        },
    )
}

// ---------------------------------------------------------------------------------------------
// Acciones
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct AbrirForm {
    #[serde(default)]
    mesero_id: String,
}

/// `POST /o/{org}/mesas/{mesa_id}/abrir` — abre una comanda en una mesa libre.
async fn abrir(State(st): State<AppState>, _s: Sesion, Path((org, mesa_id)): Path<(String, i64)>, Form(f): Form<AbrirForm>) -> Result<Response, AppError> {
    let o = org_mesas(&st, &org).await?;
    let nombre: String = sqlx::query_scalar("SELECT nombre FROM mesas WHERE id = ? AND org_id = ?")
        .bind(mesa_id)
        .bind(&o.id)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NoEncontrado)?;
    let destino = Redirect::to(&format!("/o/{}/mesas/{mesa_id}", o.id)).into_response();
    let ya: Option<i64> = sqlx::query_scalar("SELECT id FROM comandas WHERE mesa_id = ? AND estado IN ('abierta', 'por_cobrar') LIMIT 1")
        .bind(mesa_id)
        .fetch_optional(&st.db)
        .await?;
    if ya.is_some() {
        return Ok(destino);
    }
    let mesero: Option<(i64, String)> = match f.mesero_id.trim().parse::<i64>() {
        Ok(pid) => sqlx::query_as("SELECT id, nombre FROM personal WHERE id = ? AND org_id = ?").bind(pid).bind(&o.id).fetch_optional(&st.db).await?,
        Err(_) => None,
    };
    sqlx::query("INSERT INTO comandas (org_id, mesa_id, mesero_id, estado, abierta) VALUES (?, ?, ?, 'abierta', ?)")
        .bind(&o.id)
        .bind(mesa_id)
        .bind(mesero.as_ref().map(|m| m.0))
        .bind(util::ahora_iso())
        .execute(&st.db)
        .await?;
    let quien = mesero.map(|m| format!(" · atiende {}", m.1)).unwrap_or_default();
    st.bitacora(&o.id, "mesa", &format!("🪑 {nombre} abierta{quien}"), None, None).await;
    Ok(destino)
}

/// `GET /o/{org}/mesas/comandas/{id}` — estado de la cuenta (JSON).
async fn cuenta_json(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>) -> Response {
    responder(
        async {
            let o = org_mesas(&st, &org).await?;
            let c = cargar_cuenta(&st, &o.id, id).await?;
            Ok(json!({ "ok": true, "cuenta": c }))
        }
        .await,
    )
}

#[derive(Debug, Deserialize)]
struct ItemReq {
    servicio_id: i64,
    #[serde(default = "uno")]
    delta: i64,
}
fn uno() -> i64 {
    1
}

/// `POST /o/{org}/mesas/comandas/{id}/items` — `{servicio_id, delta}`: agrega (+) o quita (−)
/// platillos y mueve el inventario por receta en la misma transacción.
async fn item(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>, axum::Json(b): axum::Json<ItemReq>) -> Response {
    responder(
        async {
            let o = org_mesas(&st, &org).await?;
            let c = comanda_fila(&st, &o.id, id).await?;
            if c.estado != "abierta" {
                return Err(AppError::Solicitud("La cuenta ya se pidió: toca «Modificar cuenta» para agregar o quitar platillos.".into()));
            }
            if b.delta == 0 || b.delta.abs() > 20 {
                return Err(AppError::Solicitud("Cantidad inválida".into()));
            }
            let (nombre, precio_c): (String, i64) = sqlx::query_as("SELECT nombre, precio_c FROM servicios WHERE id = ? AND org_id = ? AND activo = 1")
                .bind(b.servicio_id)
                .bind(&o.id)
                .fetch_optional(&st.db)
                .await?
                .ok_or_else(|| AppError::Solicitud("Ese platillo no está en la carta".into()))?;

            let mut tx = st.db.begin().await?;
            let actual: Option<(i64, i64)> = sqlx::query_as("SELECT id, cantidad FROM comanda_items WHERE comanda_id = ? AND servicio_id = ?")
                .bind(id)
                .bind(b.servicio_id)
                .fetch_optional(&mut *tx)
                .await?;
            let aplicado = if b.delta > 0 {
                match actual {
                    Some((iid, _)) => {
                        sqlx::query("UPDATE comanda_items SET cantidad = cantidad + ? WHERE id = ?").bind(b.delta).bind(iid).execute(&mut *tx).await?;
                    }
                    None => {
                        sqlx::query("INSERT INTO comanda_items (comanda_id, servicio_id, cantidad, precio_c) VALUES (?, ?, ?, ?)")
                            .bind(id)
                            .bind(b.servicio_id)
                            .bind(b.delta)
                            .bind(precio_c)
                            .execute(&mut *tx)
                            .await?;
                    }
                }
                b.delta
            } else {
                let Some((iid, cant)) = actual else {
                    return Err(AppError::Solicitud(format!("{nombre} no está en la cuenta")));
                };
                let quitar = (-b.delta).min(cant);
                if quitar >= cant {
                    sqlx::query("DELETE FROM comanda_items WHERE id = ?").bind(iid).execute(&mut *tx).await?;
                } else {
                    sqlx::query("UPDATE comanda_items SET cantidad = cantidad - ? WHERE id = ?").bind(quitar).bind(iid).execute(&mut *tx).await?;
                }
                -quitar
            };
            let cambios = inventario::aplicar_receta(&mut tx, &o.id, b.servicio_id, aplicado as f64, Some(id)).await?;
            tx.commit().await?;
            inventario::avisar(&st, &o.id, &cambios).await;

            let mut avisos: Vec<String> = vec![];
            if aplicado > 0 {
                for ch in &cambios {
                    if ch.insuficiente() {
                        avisos.push(format!(
                            "Stock insuficiente de {}: el sistema marca {} {}. Se sirvió de todos modos; registra la entrada o un conteo físico en Inventario.",
                            ch.nombre,
                            inventario::cantidad(ch.despues),
                            ch.unidad
                        ));
                    } else if ch.cruzo_minimo() {
                        avisos.push(format!("Stock bajo de {}: quedan {} {}.", ch.nombre, inventario::cantidad(ch.despues), ch.unidad));
                    }
                }
            }
            let cuenta = cargar_cuenta(&st, &o.id, id).await?;
            Ok(json!({ "ok": true, "cuenta": cuenta, "avisos": avisos, "movimientos": cambios }))
        }
        .await,
    )
}

#[derive(Debug, Deserialize)]
struct CobroReq {
    #[serde(default)]
    canal: String,
    #[serde(default)]
    telefono: String,
    #[serde(default)]
    propina_pct: i64,
}

fn validar_propina(pct: i64) -> Result<i64, AppError> {
    if (0..=30).contains(&pct) { Ok(pct) } else { Err(AppError::Solicitud("La propina debe estar entre 0 % y 30 %".into())) }
}

/// Comanda lista para cobrar: abierta o ya por cobrar (se puede cambiar de canal), con platillos.
async fn cobrable(st: &AppState, org: &str, id: i64) -> Result<Cuenta, AppError> {
    let c = cargar_cuenta(st, org, id).await?;
    match c.estado.as_str() {
        "abierta" | "por_cobrar" => {}
        "pagada" => return Err(AppError::Solicitud("Esta cuenta ya está pagada".into())),
        _ => return Err(AppError::Solicitud("Esta comanda ya no está activa".into())),
    }
    if c.subtotal_c <= 0 {
        return Err(AppError::Solicitud("Agrega al menos un platillo antes de pedir la cuenta".into()));
    }
    Ok(c)
}

/// `POST /o/{org}/mesas/comandas/{id}/cobro` — `{canal, telefono, propina_pct}`: «Pedir la cuenta».
/// Total = platillos + propina, cobrado por CoDi con `origen_tipo = "comanda"`.
async fn cobro(State(st): State<AppState>, s: Sesion, Path((org, id)): Path<(String, i64)>, axum::Json(b): axum::Json<CobroReq>) -> Response {
    responder(
        async {
            let o = org_mesas(&st, &org).await?;
            let pct = validar_propina(b.propina_pct)?;
            let c = cobrable(&st, &o.id, id).await?;
            let total_c = c.subtotal_c + propina(c.subtotal_c, pct);
            let canal = if b.canal.is_empty() { "qr".to_string() } else { b.canal.clone() };
            let cobro = cobros::crear(
                &st,
                CobroNuevo {
                    org_id: o.id.clone(),
                    canal,
                    monto_c: total_c,
                    concepto: format!("{} · {}", c.mesa, o.nombre),
                    telefono: b.telefono.clone(),
                    cliente_id: None,
                    origen_tipo: "comanda".into(),
                    origen_id: Some(id),
                    expira_seg: 0,
                    quien: s.sid.clone(),
                },
            )
            .await?;
            sqlx::query("UPDATE comandas SET estado = 'por_cobrar', cobro_id = ?, propina_pct = ? WHERE id = ? AND org_id = ? AND estado IN ('abierta', 'por_cobrar')")
                .bind(&cobro.id)
                .bind(pct)
                .bind(id)
                .bind(&o.id)
                .execute(&st.db)
                .await?;
            // Si antes se había dividido, la cuenta vuelve a ser una sola.
            sqlx::query("DELETE FROM comanda_cobros WHERE comanda_id = ?").bind(id).execute(&st.db).await?;
            let cuenta = cargar_cuenta(&st, &o.id, id).await?;
            Ok(json!({
                "ok": true,
                "cobro_id": cobro.id,
                "url": format!("/o/{}/cobros/{}", o.id, cobro.id),
                "pantalla": format!("/pantalla/{}", cobro.id),
                "canal": cobro.canal,
                "link": cobro.link_url,
                "total_c": total_c,
                "propina_c": total_c - c.subtotal_c,
                "cuenta": cuenta,
                "error": "",
            }))
        }
        .await,
    )
}

#[derive(Debug, Deserialize)]
struct DividirReq {
    partes: i64,
    #[serde(default)]
    propina_pct: i64,
}

/// `POST /o/{org}/mesas/comandas/{id}/dividir` — `{partes, propina_pct}`: N QR CoDi iguales.
async fn dividir(State(st): State<AppState>, s: Sesion, Path((org, id)): Path<(String, i64)>, axum::Json(b): axum::Json<DividirReq>) -> Response {
    responder(
        async {
            let o = org_mesas(&st, &org).await?;
            let pct = validar_propina(b.propina_pct)?;
            if !(2..=10).contains(&b.partes) {
                return Err(AppError::Solicitud("Divide la cuenta entre 2 y 10 personas".into()));
            }
            let c = cobrable(&st, &o.id, id).await?;
            let total_c = c.subtotal_c + propina(c.subtotal_c, pct);
            let montos = partes_iguales(total_c, b.partes);
            let mut creados: Vec<(i64, String, i64)> = vec![];
            for (i, monto) in montos.iter().enumerate() {
                let parte = i as i64 + 1;
                let r = cobros::crear(
                    &st,
                    CobroNuevo {
                        org_id: o.id.clone(),
                        canal: "qr".into(),
                        monto_c: *monto,
                        concepto: format!("{} · {} · parte {parte}/{}", c.mesa, o.nombre, b.partes),
                        telefono: String::new(),
                        cliente_id: None,
                        // 'caja': `reaccionar` no debe cerrar la comanda con el primer pago.
                        origen_tipo: "caja".into(),
                        origen_id: Some(id),
                        expira_seg: 0,
                        quien: s.sid.clone(),
                    },
                )
                .await;
                match r {
                    Ok(cobro) => creados.push((parte, cobro.id, *monto)),
                    Err(e) => {
                        // Los QR que sí se crearon quedan huérfanos (pendientes, sin ligar).
                        return Err(AppError::from(e));
                    }
                }
            }
            let mut tx = st.db.begin().await?;
            sqlx::query("DELETE FROM comanda_cobros WHERE comanda_id = ?").bind(id).execute(&mut *tx).await?;
            for (parte, cid, _) in &creados {
                sqlx::query("INSERT INTO comanda_cobros (comanda_id, cobro_id, parte) VALUES (?, ?, ?)").bind(id).bind(cid).bind(parte).execute(&mut *tx).await?;
            }
            sqlx::query("UPDATE comandas SET estado = 'por_cobrar', cobro_id = NULL, propina_pct = ? WHERE id = ? AND org_id = ?")
                .bind(pct)
                .bind(id)
                .bind(&o.id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            st.bitacora(&o.id, "mesa", &format!("➗ {} dividió la cuenta en {} QR CoDi de {}", c.mesa, b.partes, pesos(montos.first().copied().unwrap_or(0))), None, None)
                .await;
            let partes: Vec<Value> = creados
                .iter()
                .map(|(parte, cid, monto)| json!({ "parte": parte, "cobro_id": cid, "monto_c": monto, "pantalla": format!("/pantalla/{cid}") }))
                .collect();
            let cuenta = cargar_cuenta(&st, &o.id, id).await?;
            Ok(json!({ "ok": true, "partes": partes, "total_c": total_c, "cuenta": cuenta, "error": "" }))
        }
        .await,
    )
}

/// `POST /o/{org}/mesas/comandas/{id}/editar` — la mesa quiere algo más: vuelve a «abierta».
async fn editar(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>) -> Response {
    responder(
        async {
            let o = org_mesas(&st, &org).await?;
            let n = sqlx::query("UPDATE comandas SET estado = 'abierta', cobro_id = NULL WHERE id = ? AND org_id = ? AND estado = 'por_cobrar'")
                .bind(id)
                .bind(&o.id)
                .execute(&st.db)
                .await?
                .rows_affected();
            if n == 0 {
                return Err(AppError::Solicitud("Sólo se puede modificar una cuenta que está por cobrar".into()));
            }
            sqlx::query("DELETE FROM comanda_cobros WHERE comanda_id = ?").bind(id).execute(&st.db).await?;
            Ok(json!({ "ok": true, "cuenta": cargar_cuenta(&st, &o.id, id).await? }))
        }
        .await,
    )
}

/// `POST /o/{org}/mesas/comandas/{id}/cancelar` — libera una mesa abierta por error (sin platillos).
async fn cancelar(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>) -> Response {
    responder(
        async {
            let o = org_mesas(&st, &org).await?;
            let c = cargar_cuenta(&st, &o.id, id).await?;
            if c.estado != "abierta" {
                return Err(AppError::Solicitud("Sólo se puede liberar una comanda abierta".into()));
            }
            if c.num_items > 0 {
                return Err(AppError::Solicitud("Quita primero los platillos (sus insumos regresan al inventario)".into()));
            }
            sqlx::query("UPDATE comandas SET estado = 'cancelada', cerrada = ? WHERE id = ? AND org_id = ?")
                .bind(util::ahora_iso())
                .bind(id)
                .bind(&o.id)
                .execute(&st.db)
                .await?;
            st.bitacora(&o.id, "mesa", &format!("🪑 {} liberada sin consumo", c.mesa), None, None).await;
            Ok(json!({ "ok": true, "url": format!("/o/{}/mesas", o.id) }))
        }
        .await,
    )
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use tower::ServiceExt;

    use super::*;

    const ORG: &str = "la-frontera-cocina";

    async fn pedir(st: &AppState, metodo: &str, url: &str, cuerpo: Option<Value>) -> (StatusCode, String) {
        let (cookie, csrf) = crate::pruebas::cookie(st, "jurado");
        let mut req = Request::builder().method(metodo).uri(url).header(header::COOKIE, cookie).header("x-csrf", csrf);
        let body = match cuerpo {
            Some(v) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let r = crate::app(st.clone()).oneshot(req.body(body).expect("req")).await.expect("resp");
        let code = r.status();
        let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.expect("cuerpo");
        (code, String::from_utf8_lossy(&bytes).to_string())
    }

    async fn json_de(st: &AppState, url: &str, cuerpo: Value) -> Value {
        let (code, txt) = pedir(st, "POST", url, Some(cuerpo)).await;
        assert_eq!(code, StatusCode::OK, "{txt}");
        serde_json::from_str(&txt).expect("json")
    }

    async fn stock(st: &AppState, nombre: &str) -> f64 {
        sqlx::query_scalar("SELECT stock FROM insumos WHERE org_id = ? AND nombre = ?").bind(ORG).bind(nombre).fetch_one(&st.db).await.expect("stock")
    }

    async fn servicio(st: &AppState, prefijo: &str) -> i64 {
        sqlx::query_scalar("SELECT id FROM servicios WHERE org_id = ? AND nombre LIKE ?")
            .bind(ORG)
            .bind(format!("{prefijo}%"))
            .fetch_one(&st.db)
            .await
            .expect("servicio")
    }

    /// Abre la Mesa 4 por HTTP y devuelve (mesa_id, comanda_id).
    async fn abrir_mesa4(st: &AppState) -> (i64, i64) {
        let mesa: i64 = sqlx::query_scalar("SELECT id FROM mesas WHERE org_id = ? AND nombre = 'Mesa 4'").bind(ORG).fetch_one(&st.db).await.expect("mesa");
        let mesero: i64 = sqlx::query_scalar("SELECT id FROM personal WHERE org_id = ? AND rol = 'Mesera'").bind(ORG).fetch_one(&st.db).await.expect("mesera");
        let (cookie, csrf) = crate::pruebas::cookie(st, "jurado");
        let req = Request::post(format!("/o/{ORG}/mesas/{mesa}/abrir"))
            .header(header::COOKIE, cookie)
            .header("x-csrf", csrf)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(format!("mesero_id={mesero}")))
            .expect("req");
        let r = crate::app(st.clone()).oneshot(req).await.expect("resp");
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        let comanda: i64 = sqlx::query_scalar("SELECT id FROM comandas WHERE mesa_id = ? AND estado = 'abierta'").bind(mesa).fetch_one(&st.db).await.expect("comanda");
        (mesa, comanda)
    }

    fn cerca(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn propina_y_division() {
        assert_eq!(propina(10_000, 15), 1_500);
        assert_eq!(propina(11_550, 10), 1_155);
        assert_eq!(propina(333, 15), 50); // 49.95 → 50
        assert_eq!(partes_iguales(1_000, 3), vec![333, 333, 334]);
        assert_eq!(partes_iguales(1_000, 3).iter().sum::<i64>(), 1_000);
        assert!(partes_iguales(1_000, 0).is_empty());
    }

    #[tokio::test]
    async fn comanda_descuenta_y_devuelve_inventario() {
        let st = inventario::estado_prueba().await;
        let (mesa, comanda) = abrir_mesa4(&st).await;
        let tacos = servicio(&st, "Tacos al pastor").await;
        let url = format!("/o/{ORG}/mesas/comandas/{comanda}/items");

        let r = json_de(&st, &url, json!({ "servicio_id": tacos, "delta": 1 })).await;
        assert_eq!(r["ok"], true, "{r}");
        json_de(&st, &url, json!({ "servicio_id": tacos, "delta": 1 })).await;
        assert!(cerca(stock(&st, "Carne al pastor").await, 12.0 - 0.30));
        assert!(cerca(stock(&st, "Tortilla de maíz").await, 15.0 - 0.24));

        let r = json_de(&st, &url, json!({ "servicio_id": tacos, "delta": -1 })).await;
        assert_eq!(r["cuenta"]["num_items"], 1);
        assert_eq!(r["cuenta"]["subtotal_c"], 11_500);
        assert!(cerca(stock(&st, "Carne al pastor").await, 12.0 - 0.15));
        assert!(cerca(stock(&st, "Tortilla de maíz").await, 15.0 - 0.12));

        // Movimientos con motivo venta ligados a la comanda: el neto es una porción.
        let neto: f64 = sqlx::query_scalar(
            "SELECT SUM(m.cantidad) FROM movimientos_inventario m JOIN insumos i ON i.id = m.insumo_id WHERE m.comanda_id = ? AND m.motivo = 'venta' AND i.nombre = 'Carne al pastor'",
        )
        .bind(comanda)
        .fetch_one(&st.db)
        .await
        .expect("neto");
        assert!(cerca(neto, -0.15));

        // Quitar algo que no está en la cuenta: error claro, sin mover inventario.
        let flan = servicio(&st, "Flan").await;
        let r = json_de(&st, &url, json!({ "servicio_id": flan, "delta": -1 })).await;
        assert_eq!(r["ok"], false);
        assert!(cerca(stock(&st, "Huevo").await, 60.0));

        // El plano muestra la mesa ocupada con su total.
        let (code, html) = pedir(&st, "GET", &format!("/o/{ORG}/mesas"), None).await;
        assert_eq!(code, StatusCode::OK);
        assert!(html.contains("Mesa 4") && html.contains("$115.00"), "plano");
        let (code, html) = pedir(&st, "GET", &format!("/o/{ORG}/mesas/{mesa}"), None).await;
        assert_eq!(code, StatusCode::OK);
        assert!(html.contains("cuenta-datos"));
        let (code, _) = pedir(&st, "GET", &format!("/o/{ORG}/mesas/plano"), None).await;
        assert_eq!(code, StatusCode::OK);
    }

    #[tokio::test]
    async fn stock_bajo_e_insuficiente() {
        let st = inventario::estado_prueba().await;
        let (_, comanda) = abrir_mesa4(&st).await;
        let url = format!("/o/{ORG}/mesas/comandas/{comanda}/items");
        let mut rx = st.eventos.subscribe();

        // Aguacate: mínimo 2 kg. Con 2.1 kg un guacamole (0.25 kg) lo deja en 1.85 → alerta.
        sqlx::query("UPDATE insumos SET stock = 2.1 WHERE org_id = ? AND nombre = 'Aguacate'").bind(ORG).execute(&st.db).await.expect("upd");
        let guac = servicio(&st, "Guacamole").await;
        let r = json_de(&st, &url, json!({ "servicio_id": guac })).await;
        assert_eq!(r["ok"], true);
        assert!(r["avisos"][0].as_str().unwrap_or("").contains("Stock bajo de Aguacate"), "{r}");
        let mut vio = false;
        while let Ok(ev) = rx.try_recv() {
            vio |= ev.tipo == "inventario" && ev.mensaje.contains("Stock bajo: Aguacate 1.85 kg");
        }
        assert!(vio, "evento de stock bajo");
        // Un segundo guacamole no repite la alerta (ya estaba bajo el mínimo).
        json_de(&st, &url, json!({ "servicio_id": guac })).await;
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bitacora WHERE org_id = ? AND mensaje LIKE '%Stock bajo: Aguacate%'").bind(ORG).fetch_one(&st.db).await.expect("n");
        assert_eq!(n, 1);

        // Huevo: 1 pieza, el flan lleva 2 → se sirve y se avisa.
        sqlx::query("UPDATE insumos SET stock = 1 WHERE org_id = ? AND nombre = 'Huevo'").bind(ORG).execute(&st.db).await.expect("upd");
        let flan = servicio(&st, "Flan").await;
        let r = json_de(&st, &url, json!({ "servicio_id": flan })).await;
        assert_eq!(r["ok"], true);
        let avisos = r["avisos"].to_string();
        assert!(avisos.contains("Stock insuficiente de Huevo"), "{avisos}");
        assert!(cerca(stock(&st, "Huevo").await, -1.0));
        assert_eq!(r["cuenta"]["disponibles"][flan.to_string()], 0);
    }

    #[tokio::test]
    async fn cuenta_con_propina_y_pago_libera_la_mesa() {
        let st = inventario::estado_prueba().await;
        let (_, comanda) = abrir_mesa4(&st).await;
        let items = format!("/o/{ORG}/mesas/comandas/{comanda}/items");
        let tacos = servicio(&st, "Tacos al pastor").await;
        let horchata = servicio(&st, "Agua fresca de horchata").await;
        json_de(&st, &items, json!({ "servicio_id": tacos, "delta": 2 })).await; // 2 × 115
        json_de(&st, &items, json!({ "servicio_id": horchata })).await; // 45

        // Sin llave de pey: error claro, la comanda sigue abierta, pero el cobro quedó registrado con el total.
        let cobro_url = format!("/o/{ORG}/mesas/comandas/{comanda}/cobro");
        let r = json_de(&st, &cobro_url, json!({ "canal": "qr", "telefono": "", "propina_pct": 15 })).await;
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap_or("").contains("llave de pey"), "{r}");
        let (cid, monto, origen, oid, concepto): (String, i64, String, Option<i64>, String) =
            sqlx::query_as("SELECT id, monto_c, origen_tipo, origen_id, concepto FROM cobros WHERE org_id = ? AND origen_id = ? ORDER BY rowid DESC LIMIT 1")
                .bind(ORG)
                .bind(comanda)
                .fetch_one(&st.db)
                .await
                .expect("cobro");
        // (2 × 115 + 45) = 275 → +15 % = 41.25 → 316.25
        assert_eq!(monto, 31_625);
        assert_eq!(origen, "comanda");
        assert_eq!(oid, Some(comanda));
        assert_eq!(concepto, "Mesa 4 · La Frontera Cocina");
        let estado: String = sqlx::query_scalar("SELECT estado FROM comandas WHERE id = ?").bind(comanda).fetch_one(&st.db).await.expect("estado");
        assert_eq!(estado, "abierta");

        // Propina fuera de rango.
        let r = json_de(&st, &cobro_url, json!({ "canal": "qr", "propina_pct": 50 })).await;
        assert_eq!(r["ok"], false);

        // Simulamos que pey sí creó el QR y que la mesa paga: `reaccionar` cierra la comanda.
        sqlx::query("UPDATE cobros SET estado = 'pendiente', pey_id = 'IDC-PRUEBA-MESA', error = '' WHERE id = ?").bind(&cid).execute(&st.db).await.expect("upd");
        sqlx::query("UPDATE comandas SET estado = 'por_cobrar', cobro_id = ?, propina_pct = 15 WHERE id = ?").bind(&cid).bind(comanda).execute(&st.db).await.expect("upd");
        let r = json_de(&st, &items, json!({ "servicio_id": tacos })).await;
        assert_eq!(r["ok"], false, "no se agregan platillos a una cuenta pedida");
        let pago = cobros::PagoRecibido {
            pey_id: "IDC-PRUEBA-MESA".into(),
            transaction_id: "TX-MESA-1".into(),
            monto_c: 1,
            pagado_unix: None,
            canal: "qr",
            raw: json!({}),
        };
        let _ = cobros::registrar_pago(&st, pago, "webhook").await;
        let estado: String = sqlx::query_scalar("SELECT estado FROM comandas WHERE id = ?").bind(comanda).fetch_one(&st.db).await.expect("estado");
        assert_eq!(estado, "pagada");

        let o = web::org(&st, ORG).await.expect("org");
        let mesas = mesas_del_salon(&st, &o.id).await.expect("mesas");
        assert!(mesas.iter().all(|m| m.estado.is_none()), "todas las mesas libres");
        let k = kpis(&st, &o.id, &mesas).await.expect("kpis");
        assert_eq!((k.ventas_c, k.propinas_c, k.tickets, k.promedio_c), (27_500, 4_125, 1, 27_500));
    }

    #[tokio::test]
    async fn cuenta_dividida_se_cierra_al_pagar_todas_las_partes() {
        let st = inventario::estado_prueba().await;
        let (_, comanda) = abrir_mesa4(&st).await;
        let items = format!("/o/{ORG}/mesas/comandas/{comanda}/items");
        json_de(&st, &items, json!({ "servicio_id": servicio(&st, "Arrachera").await })).await;

        // Sin llave de pey la división falla con un mensaje claro.
        let r = json_de(&st, &format!("/o/{ORG}/mesas/comandas/{comanda}/dividir"), json!({ "partes": 3, "propina_pct": 10 })).await;
        assert_eq!(r["ok"], false);
        let r = json_de(&st, &format!("/o/{ORG}/mesas/comandas/{comanda}/dividir"), json!({ "partes": 1 })).await;
        assert_eq!(r["ok"], false);

        // Ligamos a mano dos QR (como si pey los hubiera creado).
        for (i, estado) in [(1, "pagado"), (2, "pendiente")] {
            sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, estado, origen_tipo, origen_id) VALUES (?, ?, 'qr', 100, 1, 'parte', ?, 'caja', ?)")
                .bind(format!("PARTE{i}"))
                .bind(ORG)
                .bind(estado)
                .bind(comanda)
                .execute(&st.db)
                .await
                .expect("cobro");
            sqlx::query("INSERT INTO comanda_cobros (comanda_id, cobro_id, parte) VALUES (?, ?, ?)").bind(comanda).bind(format!("PARTE{i}")).bind(i).execute(&st.db).await.expect("liga");
        }
        sqlx::query("UPDATE comandas SET estado = 'por_cobrar' WHERE id = ?").bind(comanda).execute(&st.db).await.expect("upd");
        assert!(!revisar_division(&st, ORG, comanda).await.expect("revisar"));
        sqlx::query("UPDATE cobros SET estado = 'pagado' WHERE id = 'PARTE2'").execute(&st.db).await.expect("upd");
        let (code, txt) = pedir(&st, "GET", &format!("/o/{ORG}/mesas/comandas/{comanda}"), None).await;
        assert_eq!(code, StatusCode::OK);
        let v: Value = serde_json::from_str(&txt).expect("json");
        assert_eq!(v["cuenta"]["estado"], "pagada");
        assert_eq!(v["cuenta"]["partes"].as_array().map(Vec::len), Some(2));
        assert!(!revisar_division(&st, ORG, comanda).await.expect("revisar"), "sólo se cierra una vez");
    }

    #[tokio::test]
    async fn cancelar_y_validaciones() {
        let st = inventario::estado_prueba().await;
        let (_, comanda) = abrir_mesa4(&st).await;
        let r = json_de(&st, &format!("/o/{ORG}/mesas/comandas/{comanda}/cobro"), json!({ "canal": "qr", "propina_pct": 10 })).await;
        assert_eq!(r["ok"], false, "cuenta vacía");
        assert!(r["error"].as_str().unwrap_or("").contains("al menos un platillo"));
        let r = json_de(&st, &format!("/o/{ORG}/mesas/comandas/{comanda}/cancelar"), json!({})).await;
        assert_eq!(r["ok"], true);
        let estado: String = sqlx::query_scalar("SELECT estado FROM comandas WHERE id = ?").bind(comanda).fetch_one(&st.db).await.expect("estado");
        assert_eq!(estado, "cancelada");
        // Comanda de otra organización: 404.
        let (code, _) = pedir(&st, "GET", &format!("/o/pulso-estudio/mesas/comandas/{comanda}"), None).await;
        assert_eq!(code, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn otro_giro_no_tiene_mesas() {
        let st = inventario::estado_prueba().await;
        let (code, _) = pedir(&st, "GET", "/o/hospital-valle-alto/mesas", None).await;
        assert_eq!(code, StatusCode::NOT_FOUND);
        let (code, _) = pedir(&st, "GET", "/o/hospital-valle-alto/inventario", None).await;
        assert_eq!(code, StatusCode::NOT_FOUND);
    }
}
