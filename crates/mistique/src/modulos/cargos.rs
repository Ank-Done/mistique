//! Módulo `cargos`: colegiaturas (escuela), membresías (gimnasio) y cuentas de pacientes (hospital).
//! Son cuentas por cobrar que se saldan solas cuando entra el pago CoDi (`cobros::reaccionar`
//! marca el cargo como pagado y se emite el comprobante). La pieza estrella es el cobro masivo:
//! una notificación CoDi al celular de cada tutor.

use axum::Router;
use axum::extract::{Form, Json, Path, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use minijinja::context;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;

use crate::auth::Sesion;
use crate::cobros::{self, Cobro, CobroNuevo};
use crate::config::parse_centavos;
use crate::state::AppState;
use crate::util::{self, pesos};
use crate::web::{self, AppError, Org, Pagina};

/// Máximo de notificaciones por lote (los límites de `cobros::crear` siguen aplicando).
pub const MAX_LOTE: usize = 60;

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/o/{org}/cargos", get(lista))
        .route("/o/{org}/cargos/generar", post(generar))
        .route("/o/{org}/cargos/recargos", post(recargos))
        .route("/o/{org}/cargos/nuevo", post(nuevo))
        .route("/o/{org}/cargos/masivo", post(masivo))
        .route("/o/{org}/cargos/{id}/cobro", post(cobro))
}

// ---------------------------------------------------------------------------------------------
// Fechas y vocabulario
// ---------------------------------------------------------------------------------------------

pub(crate) const MESES: [&str; 12] =
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

/// `YYYY-MM` válido.
pub(crate) fn periodo_valido(p: &str) -> bool {
    p.len() == 7 && chrono::NaiveDate::parse_from_str(&format!("{p}-01"), "%Y-%m-%d").is_ok()
}

/// `YYYY-MM-DD` válido.
pub(crate) fn fecha_valida(f: &str) -> bool {
    f.len() == 10 && chrono::NaiveDate::parse_from_str(f, "%Y-%m-%d").is_ok()
}

/// `2026-12` → `diciembre 2026`.
pub(crate) fn nombre_periodo(p: &str) -> String {
    match (p.get(..4), p.get(5..7).and_then(|m| m.parse::<usize>().ok())) {
        (Some(y), Some(m)) if (1..=12).contains(&m) => format!("{} {y}", MESES[m - 1]),
        _ => p.to_string(),
    }
}

/// Palabras que cambian según el giro: el mismo módulo, otra forma.
#[derive(Debug, Serialize)]
struct Vocab {
    titulo: &'static str,
    cliente: &'static str,
    clientes: &'static str,
    /// Singular y plural del cargo ("colegiatura", "membresías", "cuentas").
    cargo: &'static str,
    cargos: &'static str,
    col_grupo: &'static str,
    tutor: bool,
    /// Texto del botón de generación mensual (si el giro la tiene).
    generar: Option<&'static str>,
    nuevo: &'static str,
    destinatario: &'static str,
}

fn vocab(o: &Org) -> Vocab {
    let g = o.giro();
    let titulo = g.modulos.iter().find(|m| m.id == "cargos").map(|m| m.titulo).unwrap_or("Cuentas por cobrar");
    match o.giro.as_str() {
        "escuela" => Vocab {
            titulo,
            cliente: g.cliente,
            clientes: g.clientes,
            cargo: "colegiatura",
            cargos: "colegiaturas",
            col_grupo: "Grupo",
            tutor: true,
            generar: Some("Generar colegiaturas del mes"),
            nuevo: "Cargo extra (inscripción, uniforme…)",
            destinatario: "tutor",
        },
        "gimnasio" => Vocab {
            titulo,
            cliente: g.cliente,
            clientes: g.clientes,
            cargo: "membresía",
            cargos: "membresías",
            col_grupo: "Plan",
            tutor: false,
            generar: Some("Generar membresías del mes"),
            nuevo: "Cargo extra",
            destinatario: "socio",
        },
        "hospital" => Vocab {
            titulo,
            cliente: g.cliente,
            clientes: g.clientes,
            cargo: "cuenta",
            cargos: "cuentas",
            col_grupo: "Aseguradora",
            tutor: false,
            generar: None,
            nuevo: "Nueva cuenta de paciente",
            destinatario: "familiar o paciente",
        },
        _ => Vocab {
            titulo,
            cliente: g.cliente,
            clientes: g.clientes,
            cargo: "cargo",
            cargos: "cargos",
            col_grupo: "Grupo",
            tutor: false,
            generar: None,
            nuevo: "Nuevo cargo",
            destinatario: "cliente",
        },
    }
}

// ---------------------------------------------------------------------------------------------
// Lista
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
pub struct Filtro {
    #[serde(default)]
    periodo: String,
    #[serde(default)]
    estado: String,
    #[serde(default)]
    hecho: String,
    #[serde(default)]
    n: String,
}

#[derive(Debug, Serialize, FromRow)]
struct Fila {
    id: i64,
    cliente_id: i64,
    cliente: String,
    tutor: String,
    grupo: String,
    beca_pct: i64,
    tiene_tel: i64,
    concepto: String,
    periodo: String,
    monto_c: i64,
    recargo_c: i64,
    vence: String,
    estado: String,
    cobro_id: Option<String>,
    cobro_canal: Option<String>,
    cobro_estado: Option<String>,
    vencido: i64,
}

#[derive(Debug, Serialize, FromRow)]
struct Kpis {
    por_cobrar: i64,
    cobrado: i64,
    vencidos: i64,
    vencido_c: i64,
    n_pendientes: i64,
    n_pagados: i64,
}

#[derive(Debug, Serialize)]
struct OpcionPeriodo {
    valor: String,
    nombre: String,
}

/// `GET /o/{org}/cargos?periodo=YYYY-MM&estado=`
async fn lista(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, Query(f): Query<Filtro>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "cargos").await?;
    let v = vocab(&o);
    let hoy = util::hoy();
    let mes_actual = hoy[..7].to_string();
    let periodo = if periodo_valido(&f.periodo) { f.periodo.clone() } else { mes_actual.clone() };
    let (estado, filtro) = match f.estado.as_str() {
        "pendiente" => ("pendiente", " AND g.estado = 'pendiente'"),
        "vencido" => ("vencido", " AND g.estado = 'pendiente' AND g.vence < ?1"),
        "pagado" => ("pagado", " AND g.estado = 'pagado'"),
        "cancelado" => ("cancelado", " AND g.estado = 'cancelado'"),
        _ => ("", ""),
    };
    let sql = format!(
        "SELECT g.id, g.cliente_id, cl.nombre AS cliente, cl.tutor, cl.grupo, cl.beca_pct,
                (cl.telefono <> '') AS tiene_tel, g.concepto, g.periodo, g.monto_c, g.recargo_c, g.vence, g.estado,
                g.cobro_id, co.canal AS cobro_canal, co.estado AS cobro_estado,
                (g.estado = 'pendiente' AND g.vence < ?1) AS vencido
         FROM cargos g
         JOIN clientes cl ON cl.id = g.cliente_id
         LEFT JOIN cobros co ON co.id = g.cobro_id
         WHERE g.org_id = ?2 AND g.periodo = ?3{filtro}
         ORDER BY cl.grupo, cl.nombre, g.id"
    );
    let filas = sqlx::query_as::<_, Fila>(&sql).bind(&hoy).bind(&o.id).bind(&periodo).fetch_all(&st.db).await?;
    let k = sqlx::query_as::<_, Kpis>(
        "SELECT
            COALESCE(SUM(CASE WHEN estado = 'pendiente' THEN monto_c + recargo_c END), 0) AS por_cobrar,
            COALESCE(SUM(CASE WHEN estado = 'pagado' THEN monto_c + recargo_c END), 0) AS cobrado,
            COALESCE(SUM(CASE WHEN estado = 'pendiente' AND vence < ?1 THEN 1 ELSE 0 END), 0) AS vencidos,
            COALESCE(SUM(CASE WHEN estado = 'pendiente' AND vence < ?1 THEN monto_c + recargo_c END), 0) AS vencido_c,
            COALESCE(SUM(CASE WHEN estado = 'pendiente' THEN 1 ELSE 0 END), 0) AS n_pendientes,
            COALESCE(SUM(CASE WHEN estado = 'pagado' THEN 1 ELSE 0 END), 0) AS n_pagados
         FROM cargos WHERE org_id = ?2 AND periodo = ?3",
    )
    .bind(&hoy)
    .bind(&o.id)
    .bind(&periodo)
    .fetch_one(&st.db)
    .await?;
    let base = k.cobrado + k.por_cobrar;
    let pct = if base > 0 { k.cobrado * 100 / base } else { 0 };
    // Recargos pendientes de aplicar (en cualquier periodo).
    let recargables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM cargos WHERE org_id = ? AND estado = 'pendiente' AND recargo_c = 0 AND monto_c > 0 AND vence < ?",
    )
    .bind(&o.id)
    .bind(&hoy)
    .fetch_one(&st.db)
    .await?;
    let mut valores: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT periodo FROM cargos WHERE org_id = ? AND periodo <> ''").bind(&o.id).fetch_all(&st.db).await?;
    for p in [&mes_actual, &periodo] {
        if !valores.contains(p) {
            valores.push(p.clone());
        }
    }
    valores.sort_unstable_by(|a, b| b.cmp(a));
    let periodos: Vec<OpcionPeriodo> = valores.into_iter().map(|p| OpcionPeriodo { nombre: nombre_periodo(&p), valor: p }).collect();
    let clientes: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, nombre FROM clientes WHERE org_id = ? ORDER BY nombre").bind(&o.id).fetch_all(&st.db).await?;
    let n: i64 = f.n.parse().unwrap_or(0);
    let aviso = match f.hecho.as_str() {
        "generar" if n > 0 => format!("Listo: se generaron {n} {} de {}. Ya puedes cobrarlas por CoDi.", v.cargos, nombre_periodo(&periodo)),
        "generar" => format!("Todo al día: las {} de {} ya estaban generadas; no se duplicó nada.", v.cargos, nombre_periodo(&periodo)),
        "recargos" if n > 0 => format!("Recargo de 10% aplicado a {n} cargo(s) vencido(s). Cada cargo recibe su recargo una sola vez."),
        "recargos" => "No hay cargos vencidos sin recargo.".to_string(),
        "nuevo" => format!("{} registrada. Cóbrala con CoDi desde su fila.", capitalizar(v.cargo)),
        _ => String::new(),
    };
    web::render(
        &st,
        &s,
        Pagina::org(&o, "cargos"),
        "cargos.html",
        context! {
            voc => v, filas, k, pct, periodo, periodos, estado, recargables, clientes, aviso, hoy,
            nombre_periodo => nombre_periodo(&periodo),
            es_actual => periodo == mes_actual,
        },
    )
}

fn capitalizar(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// Generación mensual, recargos y alta manual
// ---------------------------------------------------------------------------------------------

/// Inserta el cargo si no existe ya uno igual (cliente, periodo, concepto). `true` si es nuevo.
async fn insertar(st: &AppState, org: &str, cliente_id: i64, concepto: &str, periodo: &str, monto_c: i64, vence: &str) -> Result<bool, AppError> {
    let r = sqlx::query(
        "INSERT INTO cargos (org_id, cliente_id, concepto, periodo, monto_c, vence, creado)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
         WHERE NOT EXISTS (SELECT 1 FROM cargos WHERE org_id = ?1 AND cliente_id = ?2 AND periodo = ?4 AND concepto = ?3)",
    )
    .bind(org)
    .bind(cliente_id)
    .bind(concepto)
    .bind(periodo)
    .bind(monto_c)
    .bind(vence)
    .bind(util::ahora_iso())
    .execute(&st.db)
    .await?;
    Ok(r.rows_affected() == 1)
}

/// Nivel escolar del grupo ("3° Primaria A" → "primaria").
fn nivel(grupo: &str) -> &'static str {
    let g = grupo.to_lowercase();
    if g.contains("secundaria") {
        "secundaria"
    } else if g.contains("prepa") || g.contains("bachiller") {
        "preparatoria"
    } else if g.contains("preescolar") || g.contains("kínder") || g.contains("kinder") {
        "preescolar"
    } else {
        "primaria"
    }
}

/// Genera los cargos del periodo según el giro. Idempotente. Devuelve (nuevos, total en centavos).
pub(crate) async fn generar_periodo(st: &AppState, o: &Org, periodo: &str) -> Result<(u64, i64), AppError> {
    let clientes: Vec<(i64, String, i64)> =
        sqlx::query_as("SELECT id, grupo, beca_pct FROM clientes WHERE org_id = ? ORDER BY id").bind(&o.id).fetch_all(&st.db).await?;
    let servicios: Vec<(String, String, i64)> =
        sqlx::query_as("SELECT nombre, categoria, precio_c FROM servicios WHERE org_id = ? AND activo = 1 ORDER BY id").bind(&o.id).fetch_all(&st.db).await?;
    let (mut nuevos, mut total) = (0u64, 0i64);
    match o.giro.as_str() {
        "escuela" => {
            let colegiaturas: Vec<&(String, String, i64)> =
                servicios.iter().filter(|s| s.1 == "Colegiaturas" || s.0.to_lowercase().contains("colegiatura")).collect();
            if colegiaturas.is_empty() {
                return Err(AppError::Solicitud("Agrega al catálogo la colegiatura mensual (primaria / secundaria) para generar los cargos.".into()));
            }
            let vence = format!("{periodo}-10");
            for (id, grupo, beca) in &clientes {
                let nv = nivel(grupo);
                let precio = colegiaturas.iter().find(|s| s.0.to_lowercase().contains(nv)).or(colegiaturas.first()).map(|s| s.2).unwrap_or(0);
                let monto = precio * (100 - (*beca).clamp(0, 100)) / 100;
                if monto <= 0 {
                    continue; // beca completa: no hay nada que cobrar
                }
                let concepto = if grupo.trim().is_empty() { format!("Colegiatura {periodo}") } else { format!("Colegiatura {periodo} · {}", grupo.trim()) };
                if insertar(st, &o.id, *id, &concepto, periodo, monto, &vence).await? {
                    nuevos += 1;
                    total += monto;
                }
            }
        }
        "gimnasio" => {
            let precio = servicios
                .iter()
                .find(|s| s.0.to_lowercase().contains("membresía mensual") || s.0.to_lowercase().contains("membresia mensual"))
                .or_else(|| servicios.iter().find(|s| s.1 == "Membresías"))
                .map(|s| s.2)
                .ok_or_else(|| AppError::Solicitud("Agrega al catálogo la «Membresía mensual» para generar los cargos.".into()))?;
            let vence = format!("{periodo}-05");
            for (id, _, _) in clientes.iter().filter(|c| c.1 == "Plan mensual") {
                if insertar(st, &o.id, *id, &format!("Membresía {periodo}"), periodo, precio, &vence).await? {
                    nuevos += 1;
                    total += precio;
                }
            }
        }
        _ => return Err(AppError::Solicitud("En este giro las cuentas se registran una por una con «Nueva cuenta».".into())),
    }
    Ok((nuevos, total))
}

#[derive(Debug, Deserialize)]
pub struct GenerarForm {
    #[serde(default)]
    periodo: String,
}

/// `POST /o/{org}/cargos/generar`
async fn generar(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Form(f): Form<GenerarForm>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "cargos").await?;
    let periodo = if f.periodo.trim().is_empty() { util::hoy()[..7].to_string() } else { f.periodo.trim().to_string() };
    if !periodo_valido(&periodo) {
        return Err(AppError::Solicitud("El periodo debe tener el formato AAAA-MM".into()));
    }
    let (n, total) = generar_periodo(&st, &o, &periodo).await?;
    if n > 0 {
        let v = vocab(&o);
        st.bitacora(&o.id, "cargo", &format!("🧾 {n} {} de {} generadas · {}", v.cargos, nombre_periodo(&periodo), pesos(total)), None, None).await;
    }
    Ok(Redirect::to(&format!("/o/{}/cargos?periodo={periodo}&hecho=generar&n={n}", o.id)).into_response())
}

/// Aplica 10% de recargo a los cargos pendientes vencidos que aún no lo tienen (una sola vez).
pub(crate) async fn aplicar_recargos(st: &AppState, org: &str, hoy: &str) -> Result<u64, AppError> {
    let r = sqlx::query(
        "UPDATE cargos SET recargo_c = (monto_c + 5) / 10
         WHERE org_id = ? AND estado = 'pendiente' AND recargo_c = 0 AND monto_c > 0 AND vence < ?",
    )
    .bind(org)
    .bind(hoy)
    .execute(&st.db)
    .await?;
    Ok(r.rows_affected())
}

#[derive(Debug, Deserialize)]
pub struct VolverForm {
    #[serde(default)]
    periodo: String,
}

/// `POST /o/{org}/cargos/recargos`
async fn recargos(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Form(f): Form<VolverForm>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "cargos").await?;
    let n = aplicar_recargos(&st, &o.id, &util::hoy()).await?;
    if n > 0 {
        st.bitacora(&o.id, "cargo", &format!("⏰ Recargo de 10% aplicado a {n} cargo(s) vencido(s)"), None, None).await;
    }
    let periodo = if periodo_valido(&f.periodo) { f.periodo } else { util::hoy()[..7].to_string() };
    Ok(Redirect::to(&format!("/o/{}/cargos?periodo={periodo}&hecho=recargos&n={n}", o.id)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct NuevoForm {
    #[serde(default)]
    cliente_id: String,
    #[serde(default)]
    concepto: String,
    #[serde(default)]
    monto: String,
    #[serde(default)]
    vence: String,
}

/// `POST /o/{org}/cargos/nuevo` — alta manual (cuenta de paciente, inscripción, uniforme…).
async fn nuevo(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Form(f): Form<NuevoForm>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "cargos").await?;
    let v = vocab(&o);
    let cliente_id: i64 = f.cliente_id.trim().parse().map_err(|_| AppError::Solicitud(format!("Elige el {}", v.cliente)))?;
    let existe: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM clientes WHERE id = ? AND org_id = ?").bind(cliente_id).bind(&o.id).fetch_one(&st.db).await?;
    if existe == 0 {
        return Err(AppError::Solicitud(format!("El {} no existe en este negocio", v.cliente)));
    }
    let concepto = f.concepto.trim();
    if concepto.is_empty() || concepto.chars().count() > 120 {
        return Err(AppError::Solicitud("Escribe el concepto (máximo 120 caracteres)".into()));
    }
    let monto = parse_centavos(&f.monto).filter(|m| *m > 0 && *m <= 100_000_000).ok_or_else(|| AppError::Solicitud("Escribe un monto válido".into()))?;
    let vence = if f.vence.trim().is_empty() { util::hoy() } else { f.vence.trim().to_string() };
    if !fecha_valida(&vence) {
        return Err(AppError::Solicitud("La fecha de vencimiento no es válida".into()));
    }
    let periodo = vence[..7].to_string();
    sqlx::query("INSERT INTO cargos (org_id, cliente_id, concepto, periodo, monto_c, vence, creado) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(&o.id)
        .bind(cliente_id)
        .bind(concepto)
        .bind(&periodo)
        .bind(monto)
        .bind(&vence)
        .bind(util::ahora_iso())
        .execute(&st.db)
        .await?;
    st.bitacora(&o.id, "cargo", &format!("🧾 {} registrada: {concepto} · {}", capitalizar(v.cargo), pesos(monto)), None, None).await;
    Ok(Redirect::to(&format!("/o/{}/cargos?periodo={periodo}&hecho=nuevo", o.id)).into_response())
}

// ---------------------------------------------------------------------------------------------
// Cobro CoDi de un cargo (individual y masivo)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, FromRow)]
struct CargoCobro {
    id: i64,
    cliente_id: i64,
    concepto: String,
    monto_c: i64,
    recargo_c: i64,
    estado: String,
    cobro_id: Option<String>,
    cliente: String,
    tutor: String,
    telefono: String,
}

/// Concepto que verá quien paga (CoDi recorta a 40 caracteres: el nombre va primero).
fn concepto_cobro(cliente: &str, concepto: &str) -> String {
    let corto: Vec<&str> = cliente.split_whitespace().take(2).collect();
    if corto.is_empty() { concepto.to_string() } else { format!("{} · {concepto}", corto.join(" ")) }
}

fn mensaje(e: anyhow::Error) -> String {
    match e.downcast_ref::<cobros::ErrorCobro>() {
        Some(c) => c.0.clone(),
        None => {
            tracing::error!("cobro de cargo: {e:#}");
            "No se pudo crear el cobro (error interno).".into()
        }
    }
}

/// Resultado de cobrar un cargo: el cobro y si ya existía (no se duplicó).
struct Cobrado {
    cobro: Cobro,
    existente: bool,
    cliente: String,
    tutor: String,
}

/// Crea (o reutiliza) el cobro CoDi de un cargo. `telefono` vacío en canal `pn` usa el del cliente.
async fn cobrar_cargo(st: &AppState, o: &Org, quien: &str, id: i64, canal: &str, telefono: &str) -> Result<Cobrado, String> {
    let g = sqlx::query_as::<_, CargoCobro>(
        "SELECT g.id, g.cliente_id, g.concepto, g.monto_c, g.recargo_c, g.estado, g.cobro_id, cl.nombre AS cliente, cl.tutor, cl.telefono
         FROM cargos g JOIN clientes cl ON cl.id = g.cliente_id WHERE g.id = ? AND g.org_id = ?",
    )
    .bind(id)
    .bind(&o.id)
    .fetch_optional(&st.db)
    .await
    .map_err(|e| mensaje(e.into()))?
    .ok_or_else(|| "Cargo no encontrado".to_string())?;
    match g.estado.as_str() {
        "pendiente" => {}
        "pagado" => return Err("Este cargo ya está pagado".into()),
        _ => return Err("Este cargo está cancelado".into()),
    }
    let monto = g.monto_c + g.recargo_c;
    if monto <= 0 {
        return Err("El cargo no tiene monto por cobrar".into());
    }
    if !matches!(canal, "qr" | "pn" | "link") {
        return Err("Canal de cobro inválido".into());
    }
    let telefono = if canal != "pn" {
        String::new()
    } else if !telefono.trim().is_empty() {
        util::telefono_mx(telefono).ok_or_else(|| "El celular debe tener 10 dígitos".to_string())?
    } else if g.telefono.is_empty() {
        return Err(format!("{} no tiene celular registrado", if g.tutor.is_empty() { &g.cliente } else { &g.tutor }));
    } else {
        g.telefono.clone()
    };
    // ¿Ya hay un cobro pendiente equivalente? Se reutiliza en vez de duplicarlo.
    if let Some(cid) = &g.cobro_id
        && let Ok(Some(c)) = cobros::obtener(st, cid).await
        && c.estado == "pendiente"
        && c.canal == canal
        && c.monto_c == monto
        && (canal != "pn" || c.telefono == telefono)
    {
        return Ok(Cobrado { cobro: c, existente: true, cliente: g.cliente, tutor: g.tutor });
    }
    let c = cobros::crear(
        st,
        CobroNuevo {
            org_id: o.id.clone(),
            canal: canal.to_string(),
            monto_c: monto,
            concepto: concepto_cobro(&g.cliente, &g.concepto),
            telefono,
            cliente_id: Some(g.cliente_id),
            origen_tipo: "cargo".into(),
            origen_id: Some(g.id),
            expira_seg: 0,
            quien: quien.to_string(),
        },
    )
    .await
    .map_err(mensaje)?;
    sqlx::query("UPDATE cargos SET cobro_id = ? WHERE id = ? AND org_id = ?")
        .bind(&c.id)
        .bind(g.id)
        .bind(&o.id)
        .execute(&st.db)
        .await
        .map_err(|e| mensaje(e.into()))?;
    Ok(Cobrado { cobro: c, existente: false, cliente: g.cliente, tutor: g.tutor })
}

#[derive(Debug, Deserialize)]
pub struct CobroCargo {
    canal: String,
    #[serde(default)]
    telefono: String,
}

/// `POST /o/{org}/cargos/{id}/cobro` (JSON `{canal, telefono}`) → `{ok, url, canal, error}`.
async fn cobro(State(st): State<AppState>, s: Sesion, Path((org, id)): Path<(String, i64)>, Json(b): Json<CobroCargo>) -> Response {
    let o = match web::org_con(&st, &org, "cargos").await {
        Ok(o) => o,
        Err(e) => return e.into_response(),
    };
    match cobrar_cargo(&st, &o, &s.sid, id, &b.canal, &b.telefono).await {
        Ok(r) => web::json_ok(json!({
            "ok": true,
            "id": r.cobro.id,
            "url": format!("/o/{}/cobros/{}", o.id, r.cobro.id),
            "canal": r.cobro.canal,
            "link": r.cobro.link_url,
            "existente": r.existente,
            "error": "",
        })),
        Err(m) => web::json_ok(json!({ "ok": false, "url": null, "canal": b.canal, "error": m })),
    }
}

#[derive(Debug, Deserialize)]
pub struct Masivo {
    #[serde(default)]
    ids: Vec<i64>,
}

/// `POST /o/{org}/cargos/masivo` (JSON `{ids, telefono}`) — una notificación CoDi por cargo.
/// Cada notificación va al celular registrado de su cliente.
async fn masivo(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, Json(b): Json<Masivo>) -> Response {
    let o = match web::org_con(&st, &org, "cargos").await {
        Ok(o) => o,
        Err(e) => return e.into_response(),
    };
    let falla = |m: String| web::json_ok(json!({ "ok": false, "error": m, "enviados": 0, "resultados": [] }));
    let mut ids: Vec<i64> = Vec::with_capacity(b.ids.len());
    for id in b.ids {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return falla("Selecciona al menos un cargo pendiente".into());
    }
    if ids.len() > MAX_LOTE {
        return falla(format!("Máximo {MAX_LOTE} notificaciones por lote."));
    }
    let mut resultados = Vec::with_capacity(ids.len());
    let mut enviados = 0;
    for id in ids {
        match cobrar_cargo(&st, &o, &s.sid, id, "pn", "").await {
            Ok(r) => {
                enviados += 1;
                resultados.push(json!({
                    "id": id, "ok": true, "cliente": r.cliente, "tutor": r.tutor, "existente": r.existente,
                    "url": format!("/o/{}/cobros/{}", o.id, r.cobro.id), "error": "",
                }));
            }
            Err(m) => resultados.push(json!({ "id": id, "ok": false, "url": null, "error": m })),
        }
    }
    if enviados > 0 {
        st.bitacora(&o.id, "cobro", &format!("📲 Cobro masivo: {enviados} notificación(es) CoDi enviadas al celular de cada destinatario"), None, None).await;
    }
    web::json_ok(json!({ "ok": true, "error": "", "enviados": enviados, "resultados": resultados }))
}

// ---------------------------------------------------------------------------------------------
// Pruebas
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use tower::ServiceExt;

    async fn pedir(st: &AppState, metodo: &str, uri: &str, tipo: &str, cuerpo: String) -> (StatusCode, String, String) {
        let (cookie, csrf) = crate::pruebas::cookie(st, "jurado");
        let req = Request::builder()
            .method(metodo)
            .uri(uri)
            .header(header::COOKIE, cookie)
            .header("x-csrf", csrf)
            .header(header::CONTENT_TYPE, tipo)
            .body(Body::from(cuerpo))
            .unwrap();
        let r = crate::app(st.clone()).oneshot(req).await.unwrap();
        let code = r.status();
        let loc = r.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let b = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        (code, String::from_utf8_lossy(&b).to_string(), loc)
    }

    async fn n_cargos(st: &AppState, org: &str) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM cargos WHERE org_id = ?").bind(org).fetch_one(&st.db).await.unwrap()
    }

    #[test]
    fn fechas_y_niveles() {
        assert!(periodo_valido("2026-12"));
        assert!(!periodo_valido("2026-13"));
        assert!(!periodo_valido("2026-1"));
        assert_eq!(nombre_periodo("2026-12"), "diciembre 2026");
        assert_eq!(nivel("2° Secundaria A"), "secundaria");
        assert_eq!(nivel("3° Primaria A"), "primaria");
        assert_eq!(concepto_cobro("Ximena Rojas Treviño", "Colegiatura"), "Ximena Rojas · Colegiatura");
    }

    #[tokio::test]
    async fn pagina_y_forma_del_giro() {
        let st = crate::pruebas::estado().await;
        let (c, html, _) = pedir(&st, "GET", "/o/colegio-aurora/cargos", "text/plain", String::new()).await;
        assert_eq!(c, StatusCode::OK, "{html}");
        assert!(html.contains("Colegiaturas") && html.contains("Laura Sánchez"), "{html}");
        let (c, html, _) = pedir(&st, "GET", "/o/hospital-valle-alto/cargos?estado=vencido", "text/plain", String::new()).await;
        assert_eq!(c, StatusCode::OK, "{html}");
        assert!(html.contains("Cuentas de pacientes"));
        let (c, _, _) = pedir(&st, "GET", "/o/la-frontera-cocina/cargos", "text/plain", String::new()).await;
        assert_eq!(c, StatusCode::NOT_FOUND);
        let (c, _, _) = pedir(&st, "POST", "/o/la-frontera-cocina/cargos/masivo", "application/json", r#"{"ids":[1]}"#.into()).await;
        assert_eq!(c, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn generacion_idempotente_con_beca() {
        let st = crate::pruebas::estado().await;
        let org = "colegio-aurora";
        let antes = n_cargos(&st, org).await;
        assert_eq!(antes, 6);
        // El mes actual ya está sembrado: no se duplica.
        let (c, _, loc) = pedir(&st, "POST", &format!("/o/{org}/cargos/generar"), "application/x-www-form-urlencoded", String::new()).await;
        assert_eq!(c, StatusCode::SEE_OTHER);
        assert!(loc.contains("hecho=generar&n=0"), "{loc}");
        assert_eq!(n_cargos(&st, org).await, 6);
        // Otro mes: 6 nuevos y luego 0.
        let (_, _, loc) = pedir(&st, "POST", &format!("/o/{org}/cargos/generar"), "application/x-www-form-urlencoded", "periodo=2031-02".into()).await;
        assert!(loc.contains("n=6"), "{loc}");
        let (_, _, loc) = pedir(&st, "POST", &format!("/o/{org}/cargos/generar"), "application/x-www-form-urlencoded", "periodo=2031-02".into()).await;
        assert!(loc.contains("n=0"), "{loc}");
        assert_eq!(n_cargos(&st, org).await, 12);
        // Beca de 50% sobre secundaria (5,200.00) = 2,600.00.
        let m: i64 = sqlx::query_scalar(
            "SELECT g.monto_c FROM cargos g JOIN clientes c ON c.id = g.cliente_id WHERE g.periodo = '2031-02' AND c.nombre LIKE 'Camila%'",
        )
        .fetch_one(&st.db)
        .await
        .unwrap();
        assert_eq!(m, 260_000);
        // Gimnasio: sólo socios con plan mensual.
        let (_, _, loc) = pedir(&st, "POST", "/o/pulso-estudio/cargos/generar", "application/x-www-form-urlencoded", "periodo=2031-02".into()).await;
        assert!(loc.contains("n=2"), "{loc}");
        // Hospital: sin generación mensual.
        let (c, _, _) = pedir(&st, "POST", "/o/hospital-valle-alto/cargos/generar", "application/x-www-form-urlencoded", String::new()).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
        // Sin CSRF se rechaza.
        let (cookie, _) = crate::pruebas::cookie(&st, "jurado");
        let req = Request::builder().method("POST").uri(format!("/o/{org}/cargos/generar")).header(header::COOKIE, cookie).body(Body::empty()).unwrap();
        assert_eq!(crate::app(st.clone()).oneshot(req).await.unwrap().status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn recargos_una_sola_vez() {
        let st = crate::pruebas::estado().await;
        let org = "colegio-aurora";
        // Los datos de ejemplo se siembran relativos a hoy: fija el resto en el futuro para que la prueba no dependa de la fecha.
        sqlx::query("UPDATE cargos SET vence = '2099-12-31' WHERE org_id = ?").bind(org).execute(&st.db).await.unwrap();
        sqlx::query("UPDATE cargos SET vence = '2020-01-10' WHERE org_id = ? AND id IN (SELECT id FROM cargos WHERE org_id = ? ORDER BY id LIMIT 2)")
            .bind(org)
            .bind(org)
            .execute(&st.db)
            .await
            .unwrap();
        let (c, _, loc) = pedir(&st, "POST", &format!("/o/{org}/cargos/recargos"), "application/x-www-form-urlencoded", String::new()).await;
        assert_eq!(c, StatusCode::SEE_OTHER);
        assert!(loc.contains("n=2"), "{loc}");
        let (_, _, loc) = pedir(&st, "POST", &format!("/o/{org}/cargos/recargos"), "application/x-www-form-urlencoded", String::new()).await;
        assert!(loc.contains("n=0"), "{loc}");
        let filas: Vec<(i64, i64)> = sqlx::query_as("SELECT monto_c, recargo_c FROM cargos WHERE org_id = ? AND recargo_c > 0").bind(org).fetch_all(&st.db).await.unwrap();
        assert_eq!(filas.len(), 2);
        for (m, r) in filas {
            assert_eq!(r, (m + 5) / 10);
        }
        let (c, html, _) = pedir(&st, "GET", &format!("/o/{org}/cargos?estado=vencido"), "text/plain", String::new()).await;
        assert_eq!(c, StatusCode::OK);
        assert!(html.contains("chip-vencido"));
    }

    #[tokio::test]
    async fn cobro_individual_y_masivo_con_celulares_reales() {
        let st = crate::pruebas::estado().await;
        let org = "colegio-aurora";
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM cargos WHERE org_id = ? ORDER BY id").bind(org).fetch_all(&st.db).await.unwrap();
        // Masivo: cada cargo va al celular de su cliente; sin celular registrado se omite con su motivo.
        let cuerpo = serde_json::json!({ "ids": &ids[..2] }).to_string();
        let (c, txt, _) = pedir(&st, "POST", &format!("/o/{org}/cargos/masivo"), "application/json", cuerpo).await;
        assert_eq!(c, StatusCode::OK);
        let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["enviados"], 0);
        let res = v["resultados"].as_array().unwrap();
        assert_eq!(res.len(), 2);
        assert!(res.iter().all(|r| r["ok"] == false && r["error"].as_str().unwrap().contains("no tiene celular")), "{v}");
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cobros").fetch_one(&st.db).await.unwrap();
        assert_eq!(n, 0);
        // Con celular registrado: se intenta el cobro por el monto real (sin llave de pey, error claro).
        sqlx::query("UPDATE clientes SET telefono = '5512345678' WHERE id = (SELECT cliente_id FROM cargos WHERE id = ?)").bind(ids[0]).execute(&st.db).await.unwrap();
        let cuerpo = serde_json::json!({ "ids": &ids[..1] }).to_string();
        let (_, txt, _) = pedir(&st, "POST", &format!("/o/{org}/cargos/masivo"), "application/json", cuerpo).await;
        let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
        assert!(v["resultados"][0]["error"].as_str().unwrap().contains("llave de pey"), "{v}");
        let (tel, monto, cobrado): (String, i64, i64) =
            sqlx::query_as("SELECT telefono, monto_c, monto_cobrado_c FROM cobros WHERE origen_tipo = 'cargo'").fetch_one(&st.db).await.unwrap();
        assert_eq!(tel, "5512345678");
        assert_eq!(monto, cobrado, "se cobra el monto real");
        // Individual con celular escrito y QR: sin llave, error de pey.
        let (_, txt, _) = pedir(&st, "POST", &format!("/o/{org}/cargos/{}/cobro", ids[1]), "application/json", r#"{"canal":"pn","telefono":"55 1234 5678"}"#.into()).await;
        assert!(txt.contains("llave de pey"), "{txt}");
        let (_, txt, _) = pedir(&st, "POST", &format!("/o/{org}/cargos/{}/cobro", ids[0]), "application/json", r#"{"canal":"qr"}"#.into()).await;
        let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["canal"], "qr");
        assert!(v["error"].as_str().unwrap().contains("llave de pey"), "{v}");
        // Un cargo pagado no se vuelve a cobrar.
        sqlx::query("UPDATE cargos SET estado = 'pagado' WHERE id = ?").bind(ids[1]).execute(&st.db).await.unwrap();
        let (_, txt, _) = pedir(&st, "POST", &format!("/o/{org}/cargos/{}/cobro", ids[1]), "application/json", r#"{"canal":"qr"}"#.into()).await;
        assert!(txt.contains("ya está pagado"), "{txt}");
    }

    #[tokio::test]
    async fn cobro_pendiente_se_reutiliza() {
        let st = crate::pruebas::estado().await;
        let org = "colegio-aurora";
        let (id, monto): (i64, i64) = sqlx::query_as("SELECT id, monto_c + recargo_c FROM cargos WHERE org_id = ? ORDER BY id LIMIT 1").bind(org).fetch_one(&st.db).await.unwrap();
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, pey_id, origen_tipo, origen_id, creado) VALUES ('CX', ?, 'qr', ?, 1, 'x', 'IDCX', 'cargo', ?, '2026-12-10 10:00:00')")
            .bind(org)
            .bind(monto)
            .bind(id)
            .execute(&st.db)
            .await
            .unwrap();
        sqlx::query("UPDATE cargos SET cobro_id = 'CX' WHERE id = ?").bind(id).execute(&st.db).await.unwrap();
        let (_, txt, _) = pedir(&st, "POST", &format!("/o/{org}/cargos/{id}/cobro"), "application/json", r#"{"canal":"qr"}"#.into()).await;
        let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["existente"], true);
        assert_eq!(v["url"], format!("/o/{org}/cobros/CX"));
        // Y al pagarse, el cargo se marca pagado (reacción del giro).
        let p = cobros::PagoRecibido { pey_id: "IDCX".into(), transaction_id: "TX1".into(), monto_c: 1, pagado_unix: None, canal: "qr", raw: serde_json::Value::Null };
        assert!(cobros::registrar_pago(&st, p, "webhook").await.unwrap());
        let estado: String = sqlx::query_scalar("SELECT estado FROM cargos WHERE id = ?").bind(id).fetch_one(&st.db).await.unwrap();
        assert_eq!(estado, "pagado");
    }

    #[tokio::test]
    async fn cobro_vencido_no_se_reutiliza() {
        let st = crate::pruebas::estado().await;
        let org = "colegio-aurora";
        let (id, monto): (i64, i64) = sqlx::query_as("SELECT id, monto_c + recargo_c FROM cargos WHERE org_id = ? ORDER BY id LIMIT 1").bind(org).fetch_one(&st.db).await.unwrap();
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, pey_id, origen_tipo, origen_id, expira_seg, estado, creado) VALUES ('CV', ?, 'qr', ?, 1, 'x', 'IDCV', 'cargo', ?, 600, 'vencido', '2026-12-10 10:00:00')")
            .bind(org)
            .bind(monto)
            .bind(id)
            .execute(&st.db)
            .await
            .unwrap();
        sqlx::query("UPDATE cargos SET cobro_id = 'CV' WHERE id = ?").bind(id).execute(&st.db).await.unwrap();
        // La lista de cargos lo muestra como vencido (no como «esperando»).
        let periodo: String = sqlx::query_scalar("SELECT periodo FROM cargos WHERE id = ?").bind(id).fetch_one(&st.db).await.unwrap();
        let (_, html, _) = pedir(&st, "GET", &format!("/o/{org}/cargos?periodo={periodo}"), "", String::new()).await;
        assert!(html.contains("/cobros/CV") && html.contains("· vencido"), "la lista marca el cobro vencido");
        // No devuelve el cobro vencido: intenta crear uno nuevo (sin llave de pey, error claro) y el cargo sigue cobrable.
        let (_, txt, _) = pedir(&st, "POST", &format!("/o/{org}/cargos/{id}/cobro"), "application/json", r#"{"canal":"qr"}"#.into()).await;
        let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
        assert_ne!(v["existente"], true, "{v}");
        assert_ne!(v["url"], format!("/o/{org}/cobros/CV"), "{v}");
        assert!(v["error"].as_str().unwrap().contains("llave de pey"), "{v}");
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cobros WHERE origen_tipo = 'cargo' AND origen_id = ?").bind(id).fetch_one(&st.db).await.unwrap();
        assert_eq!(n, 2, "se intentó un cobro nuevo");
        let estado: String = sqlx::query_scalar("SELECT estado FROM cargos WHERE id = ?").bind(id).fetch_one(&st.db).await.unwrap();
        assert_eq!(estado, "pendiente");
    }

    #[tokio::test]
    async fn alta_manual_de_cuenta_hospitalaria() {
        let st = crate::pruebas::estado().await;
        let org = "hospital-valle-alto";
        let cli: i64 = sqlx::query_scalar("SELECT id FROM clientes WHERE org_id = ? ORDER BY id LIMIT 1").bind(org).fetch_one(&st.db).await.unwrap();
        let cuerpo = format!("cliente_id={cli}&concepto=Urgencias+y+curaci%C3%B3n&monto=1%2C250.50&vence=2026-12-20");
        let (c, _, loc) = pedir(&st, "POST", &format!("/o/{org}/cargos/nuevo"), "application/x-www-form-urlencoded", cuerpo).await;
        assert_eq!(c, StatusCode::SEE_OTHER, "{loc}");
        assert!(loc.contains("periodo=2026-12&hecho=nuevo"));
        let m: i64 = sqlx::query_scalar("SELECT monto_c FROM cargos WHERE concepto = 'Urgencias y curación'").fetch_one(&st.db).await.unwrap();
        assert_eq!(m, 125_050);
        // Cliente de otro negocio: rechazado.
        let ajeno: i64 = sqlx::query_scalar("SELECT id FROM clientes WHERE org_id = 'colegio-aurora' LIMIT 1").fetch_one(&st.db).await.unwrap();
        let (c, _, _) = pedir(&st, "POST", &format!("/o/{org}/cargos/nuevo"), "application/x-www-form-urlencoded", format!("cliente_id={ajeno}&concepto=x&monto=10")).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
    }
}
