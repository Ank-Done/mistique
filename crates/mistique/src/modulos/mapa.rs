//! Plugin `mapa` — "Mapa de solicitudes": visitas, instalaciones y servicios a domicilio en un
//! mapa (Leaflet + OpenStreetMap). Cada solicitud tiene ubicación, prioridad, técnico y estado
//! (`nueva → asignada → en_camino → atendida`, o `cancelada`). Al terminar el trabajo el técnico
//! cobra con CoDi ahí mismo (QR en su celular, notificación al celular del cliente o enlace); cuando
//! entra el pago, `cobros::reaccionar` marca la solicitud como pagada y la página se repinta sola.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use chrono::{Duration, NaiveDate, NaiveDateTime};
use minijinja::context;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, SqlitePool};

use crate::auth::Sesion;
use crate::cobros::{self, CobroNuevo};
use crate::state::AppState;
use crate::util;
use crate::web::{self, AppError, Pagina};

/// Organización demo con este plugin.
pub const ORG_DEMO: &str = "servicios-tecnicos-norte";
/// Máximo de caracteres del concepto CoDi.
const MAX_CONCEPTO: usize = 40;
/// Formato de `solicitudes.programada`.
const FMT: &str = "%Y-%m-%dT%H:%M";
const ESTADOS: [&str; 5] = ["nueva", "asignada", "en_camino", "atendida", "cancelada"];
const ABIERTOS: [&str; 3] = ["nueva", "asignada", "en_camino"];
/// Centro del mapa: Monterrey, N.L.
const CENTRO: (f64, f64) = (25.6866, -100.3161);

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/o/{org}/mapa", get(pagina).post(crear))
        .route("/o/{org}/mapa/datos", get(datos))
        .route("/o/{org}/mapa/ruta", get(ruta))
        .route("/o/{org}/mapa/geocodificar", get(geocodificar))
        .route("/o/{org}/mapa/{id}/asignar", post(asignar))
        .route("/o/{org}/mapa/{id}/estado", post(estado))
        .route("/o/{org}/mapa/{id}/cobro", post(cobrar))
}

// ---------------------------------------------------------------------------------------------
// Datos

#[derive(Debug, Clone, Serialize, FromRow)]
struct Solicitud {
    id: i64,
    titulo: String,
    descripcion: String,
    direccion: String,
    lat: Option<f64>,
    lng: Option<f64>,
    prioridad: String,
    estado: String,
    programada: String,
    monto_c: i64,
    pagada: bool,
    cliente_id: Option<i64>,
    cliente: Option<String>,
    personal_id: Option<i64>,
    personal: Option<String>,
    servicio_id: Option<i64>,
    servicio: Option<String>,
    cobro_id: Option<String>,
    cobro_estado: Option<String>,
    cobro_canal: Option<String>,
    creado: String,
    /// Colonia tomada de la dirección ("Col. Contry" → "Contry").
    #[sqlx(skip)]
    colonia: String,
    /// Concepto CoDi sugerido (≤ 40 caracteres).
    #[sqlx(skip)]
    concepto: String,
    /// Hay un cobro CoDi pendiente para esta solicitud.
    #[sqlx(skip)]
    cobro_pendiente: bool,
}

const SELECT: &str = "SELECT so.id, so.titulo, so.descripcion, so.direccion, so.lat, so.lng, so.prioridad, so.estado, so.programada,
        so.monto_c, so.pagada, so.cliente_id, cl.nombre AS cliente, so.personal_id, p.nombre AS personal,
        so.servicio_id, sv.nombre AS servicio, co.id AS cobro_id, co.estado AS cobro_estado, co.canal AS cobro_canal, so.creado
     FROM solicitudes so
     LEFT JOIN clientes cl ON cl.id = so.cliente_id
     LEFT JOIN personal p ON p.id = so.personal_id
     LEFT JOIN servicios sv ON sv.id = so.servicio_id
     LEFT JOIN cobros co ON co.id = COALESCE(so.cobro_id,
        (SELECT x.id FROM cobros x WHERE x.org_id = so.org_id AND x.origen_tipo = 'solicitud' AND x.origen_id = so.id AND x.estado != 'error'
         ORDER BY x.creado DESC LIMIT 1))";

fn preparar(mut s: Solicitud) -> Solicitud {
    s.colonia = colonia_de(&s.direccion);
    let donde = if s.colonia.is_empty() { s.cliente.as_deref().map(nombre_corto).unwrap_or_default() } else { s.colonia.clone() };
    let que = s.servicio.clone().unwrap_or_else(|| s.titulo.clone());
    s.concepto = concepto(&que, &donde);
    s.cobro_pendiente = !s.pagada && s.cobro_estado.as_deref() == Some("pendiente");
    s
}

async fn solicitudes(st: &AppState, org: &str) -> Result<Vec<Solicitud>, AppError> {
    let q = format!(
        "{SELECT} WHERE so.org_id = ?
         ORDER BY (so.estado IN ('nueva', 'asignada', 'en_camino') AND so.prioridad = 'urgente') DESC,
                  CASE so.estado WHEN 'en_camino' THEN 0 WHEN 'asignada' THEN 1 WHEN 'nueva' THEN 2 WHEN 'atendida' THEN 3 ELSE 4 END,
                  so.programada = '', so.programada, so.id"
    );
    let filas = sqlx::query_as::<_, Solicitud>(&q).bind(org).fetch_all(&st.db).await?;
    Ok(filas.into_iter().map(preparar).collect())
}

async fn solicitud(st: &AppState, org: &str, id: i64) -> Result<Solicitud, AppError> {
    let q = format!("{SELECT} WHERE so.org_id = ? AND so.id = ?");
    let s = sqlx::query_as::<_, Solicitud>(&q).bind(org).bind(id).fetch_optional(&st.db).await?.ok_or(AppError::NoEncontrado)?;
    Ok(preparar(s))
}

#[derive(Debug, Clone, Serialize, FromRow)]
struct Persona {
    id: i64,
    nombre: String,
    especialidad: String,
}

#[derive(Debug, Serialize, FromRow)]
struct ClienteOpc {
    id: i64,
    nombre: String,
}

#[derive(Debug, Serialize, FromRow)]
struct ServicioOpc {
    id: i64,
    nombre: String,
    categoria: String,
    precio_c: i64,
    duracion_min: i64,
}

#[derive(Debug, Default, Serialize)]
struct Kpis {
    abiertas: i64,
    urgentes: i64,
    en_camino: i64,
    cobradas_hoy: i64,
    cobrado_hoy_c: i64,
    /// Atendidas y aún sin pagar.
    por_cobrar: i64,
    por_cobrar_c: i64,
}

#[derive(Debug, Serialize)]
struct Datos {
    ok: bool,
    hoy: String,
    /// Fin (exclusivo) del filtro "próximos 7 días".
    semana_hasta: String,
    solicitudes: Vec<Solicitud>,
    kpis: Kpis,
    personal: Vec<Persona>,
}

async fn personal(st: &AppState, org: &str) -> Result<Vec<Persona>, AppError> {
    Ok(sqlx::query_as::<_, Persona>("SELECT id, nombre, especialidad FROM personal WHERE org_id = ? AND activo = 1 ORDER BY nombre")
        .bind(org)
        .fetch_all(&st.db)
        .await?)
}

async fn cargar(st: &AppState, org: &str) -> Result<Datos, AppError> {
    let lista = solicitudes(st, org).await?;
    let hoy = util::hoy();
    let mut k = Kpis::default();
    for s in &lista {
        if ABIERTOS.contains(&s.estado.as_str()) {
            k.abiertas += 1;
            if s.prioridad == "urgente" {
                k.urgentes += 1;
            }
        }
        if s.estado == "en_camino" {
            k.en_camino += 1;
        }
        if s.estado == "atendida" && !s.pagada {
            k.por_cobrar += 1;
            k.por_cobrar_c += s.monto_c;
        }
    }
    let (n, c): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(DISTINCT origen_id), COALESCE(SUM(monto_c), 0) FROM cobros
         WHERE org_id = ? AND origen_tipo = 'solicitud' AND estado = 'pagado' AND pagado_en >= ?",
    )
    .bind(org)
    .bind(&hoy)
    .fetch_one(&st.db)
    .await?;
    (k.cobradas_hoy, k.cobrado_hoy_c) = (n, c);
    let semana_hasta = NaiveDate::parse_from_str(&hoy, "%Y-%m-%d").map(|d| (d + Duration::days(7)).to_string()).unwrap_or_else(|_| hoy.clone());
    Ok(Datos { ok: true, hoy, semana_hasta, solicitudes: lista, kpis: k, personal: personal(st, org).await? })
}

// ---------------------------------------------------------------------------------------------
// Texto y geometría

/// "Calle Río Bravo 318, Col. Contry, Monterrey" → "Contry".
fn colonia_de(direccion: &str) -> String {
    for parte in direccion.split(',') {
        let p = parte.trim();
        let l = p.to_lowercase();
        for pref in ["col. ", "colonia ", "fracc. ", "fraccionamiento ", "barrio "] {
            if l.starts_with(pref) {
                return p.get(pref.len()..).unwrap_or("").trim().to_string();
            }
        }
    }
    String::new()
}

/// "Lucía Cantú Villarreal" → "Lucía C.".
fn nombre_corto(nombre: &str) -> String {
    let mut partes = nombre.split_whitespace();
    match (partes.next(), partes.next()) {
        (Some(n), Some(a)) if !n.ends_with('.') => match a.chars().next() {
            Some(i) => format!("{n} {i}."),
            None => n.to_string(),
        },
        (Some(n), _) => n.to_string(),
        _ => String::new(),
    }
}

/// Concepto CoDi corto: "<servicio> · <colonia o cliente>" en ≤ 40 caracteres.
fn concepto(que: &str, donde: &str) -> String {
    let que = que.split(" (").next().unwrap_or("").trim();
    let donde: String = donde.trim().chars().take(18).collect::<String>().trim_end().to_string();
    if donde.is_empty() {
        return que.chars().take(MAX_CONCEPTO).collect::<String>().trim_end().to_string();
    }
    let max_que = MAX_CONCEPTO.saturating_sub(donde.chars().count() + 3);
    let q: String = que.chars().take(max_que).collect::<String>().trim_end().to_string();
    if q.is_empty() { donde } else { format!("{q} · {donde}") }
}

/// Distancia en km entre dos puntos (lat, lng).
fn km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la1, la2) = (a.0.to_radians(), b.0.to_radians());
    let (dla, dln) = ((b.0 - a.0).to_radians(), (b.1 - a.1).to_radians());
    let h = (dla / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dln / 2.0).sin().powi(2);
    2.0 * 6371.0 * h.sqrt().min(1.0).asin()
}

/// Orden de visita por vecino más cercano, empezando por el primer punto. Devuelve índices.
fn ordenar_ruta(puntos: &[(f64, f64)]) -> Vec<usize> {
    if puntos.is_empty() {
        return vec![];
    }
    let mut orden = vec![0];
    let mut quedan: Vec<usize> = (1..puntos.len()).collect();
    while !quedan.is_empty() {
        let actual = puntos[orden[orden.len() - 1]];
        let (pos, _) = quedan
            .iter()
            .enumerate()
            .map(|(i, &j)| (i, km(actual, puntos[j])))
            .fold((0, f64::INFINITY), |m, x| if x.1 < m.1 { x } else { m });
        orden.push(quedan.remove(pos));
    }
    orden
}

fn etiqueta(estado: &str) -> &'static str {
    match estado {
        "nueva" => "nueva",
        "asignada" => "asignada",
        "en_camino" => "en camino",
        "atendida" => "atendida",
        "cancelada" => "cancelada",
        _ => "desconocida",
    }
}

/// Reglas de cambio de estado: nueva → asignada → en camino → atendida; cancelar mientras siga abierta.
fn transicion(de: &str, a: &str, con_tecnico: bool) -> Result<(), String> {
    if !ESTADOS.contains(&a) {
        return Err("Estado desconocido".into());
    }
    if de == a {
        return Err(format!("La solicitud ya está {}", etiqueta(a)));
    }
    if !ABIERTOS.contains(&de) {
        return Err(format!("La solicitud ya está {} y no cambia de estado", etiqueta(de)));
    }
    match (de, a) {
        (_, "cancelada") => Ok(()),
        (_, "asignada" | "en_camino" | "atendida") if !con_tecnico => Err("Primero asigna un técnico".into()),
        ("nueva", "asignada") | ("nueva" | "asignada", "en_camino") | ("asignada" | "en_camino", "atendida") => Ok(()),
        _ => Err(format!("No se puede pasar de «{}» a «{}»", etiqueta(de), etiqueta(a))),
    }
}

// ---------------------------------------------------------------------------------------------
// Respuestas JSON

fn error_json(e: AppError) -> Response {
    let (code, msg) = match e {
        AppError::Solicitud(m) => (StatusCode::OK, m),
        AppError::NoEncontrado => (StatusCode::NOT_FOUND, "No encontrado".to_string()),
        AppError::Prohibido => (StatusCode::FORBIDDEN, "Sin permiso".to_string()),
        AppError::Interno(m) => {
            tracing::error!("mapa: {m}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Error interno. Intenta de nuevo.".to_string())
        }
    };
    (code, Json(json!({ "ok": false, "error": msg }))).into_response()
}

fn responder(r: Result<Value, AppError>) -> Response {
    match r {
        Ok(v) => web::json_ok(v),
        Err(e) => error_json(e),
    }
}

// ---------------------------------------------------------------------------------------------
// GET /o/{org}/mapa · /o/{org}/mapa/datos

async fn pagina(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "mapa").await?;
    let titulo = o.modulos().iter().find(|m| m.id == "mapa").map(|m| m.titulo).unwrap_or("Mapa de solicitudes");
    let d = cargar(&st, &o.id).await?;
    let clientes = sqlx::query_as::<_, ClienteOpc>("SELECT id, nombre FROM clientes WHERE org_id = ? ORDER BY nombre")
        .bind(&o.id)
        .fetch_all(&st.db)
        .await?;
    let servicios = sqlx::query_as::<_, ServicioOpc>(
        "SELECT id, nombre, categoria, precio_c, duracion_min FROM servicios WHERE org_id = ? AND activo = 1 ORDER BY categoria, nombre",
    )
    .bind(&o.id)
    .fetch_all(&st.db)
    .await?;
    let sugerida = format!("{}T{}", util::hoy(), "10:00");
    web::render(
        &st,
        &s,
        Pagina::org(&o, "mapa"),
        "mapa.html",
        context! { titulo, d, clientes, servicios, sugerida, centro_lat => CENTRO.0, centro_lng => CENTRO.1 },
    )
}

async fn datos_json(st: &AppState, org: &str) -> Result<Value, AppError> {
    let o = web::org_con(st, org, "mapa").await?;
    let d = cargar(st, &o.id).await?;
    serde_json::to_value(d).map_err(|e| AppError::Interno(e.to_string()))
}

async fn datos(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>) -> Response {
    responder(datos_json(&st, &org).await)
}

// ---------------------------------------------------------------------------------------------
// POST /o/{org}/mapa — nueva solicitud (JSON)

#[derive(Debug, Default, Deserialize)]
struct NuevaSolicitud {
    #[serde(default)]
    titulo: String,
    #[serde(default)]
    descripcion: String,
    #[serde(default)]
    cliente_id: Option<i64>,
    /// Nombre de un cliente nuevo (se agrega al directorio, sin celular).
    #[serde(default)]
    cliente_nuevo: String,
    #[serde(default)]
    servicio_id: Option<i64>,
    /// Monto en pesos; vacío = precio del servicio.
    #[serde(default)]
    monto: String,
    #[serde(default)]
    direccion: String,
    #[serde(default)]
    lat: Option<f64>,
    #[serde(default)]
    lng: Option<f64>,
    #[serde(default)]
    prioridad: String,
    #[serde(default)]
    personal_id: Option<i64>,
    /// `YYYY-MM-DDTHH:MM` o vacío.
    #[serde(default)]
    programada: String,
}

fn texto(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

async fn crear_solicitud(st: &AppState, org: &str, n: &NuevaSolicitud) -> Result<i64, AppError> {
    let o = web::org_con(st, org, "mapa").await?;
    let titulo = texto(&n.titulo, 120);
    if titulo.is_empty() {
        return Err(AppError::Solicitud("Escribe un título para la solicitud".into()));
    }
    let (Some(lat), Some(lng)) = (n.lat, n.lng) else {
        return Err(AppError::Solicitud("Marca la ubicación: haz clic en el mapa donde está el cliente".into()));
    };
    if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
        return Err(AppError::Solicitud("La latitud debe estar entre -90 y 90".into()));
    }
    if !lng.is_finite() || !(-180.0..=180.0).contains(&lng) {
        return Err(AppError::Solicitud("La longitud debe estar entre -180 y 180".into()));
    }
    let prioridad = match n.prioridad.trim() {
        "" => "normal",
        p @ ("baja" | "normal" | "urgente") => p,
        _ => return Err(AppError::Solicitud("Prioridad inválida (baja, normal o urgente)".into())),
    };

    let servicio: Option<(i64, String, i64)> = match n.servicio_id {
        Some(sid) => Some(
            sqlx::query_as("SELECT id, nombre, precio_c FROM servicios WHERE id = ? AND org_id = ? AND activo = 1")
                .bind(sid)
                .bind(&o.id)
                .fetch_optional(&st.db)
                .await?
                .ok_or_else(|| AppError::Solicitud("Ese servicio no existe o está inactivo".into()))?,
        ),
        None => None,
    };
    let monto_c = if n.monto.trim().is_empty() {
        servicio.as_ref().map(|s| s.2).unwrap_or(0)
    } else {
        crate::config::parse_centavos(&n.monto).ok_or_else(|| AppError::Solicitud("Escribe un monto válido, por ejemplo 950.00".into()))?
    };
    if monto_c > 100_000_000 {
        return Err(AppError::Solicitud("Monto fuera de rango (máximo $1,000,000)".into()));
    }
    let tecnico: Option<(i64, String)> = match n.personal_id {
        Some(pid) => Some(
            sqlx::query_as("SELECT id, nombre FROM personal WHERE id = ? AND org_id = ? AND activo = 1")
                .bind(pid)
                .bind(&o.id)
                .fetch_optional(&st.db)
                .await?
                .ok_or_else(|| AppError::Solicitud("Ese técnico no forma parte del equipo".into()))?,
        ),
        None => None,
    };
    let programada = match n.programada.trim() {
        "" => String::new(),
        p => NaiveDateTime::parse_from_str(p.get(..16).unwrap_or(p), FMT)
            .map(|d| d.format(FMT).to_string())
            .map_err(|_| AppError::Solicitud("Escribe una fecha y hora programadas válidas".into()))?,
    };

    let cliente: Option<(i64, String)> = match (n.cliente_id, texto(&n.cliente_nuevo, 80)) {
        (Some(cid), _) => Some(
            sqlx::query_as("SELECT id, nombre FROM clientes WHERE id = ? AND org_id = ?")
                .bind(cid)
                .bind(&o.id)
                .fetch_optional(&st.db)
                .await?
                .ok_or_else(|| AppError::Solicitud(format!("Ese cliente no existe en {}", o.nombre)))?,
        ),
        (None, nombre) if !nombre.is_empty() => {
            // Sin celular: para una notificación CoDi se escribe en el momento.
            let id: i64 = sqlx::query_scalar("INSERT INTO clientes (org_id, nombre, notas) VALUES (?, ?, 'Alta desde el mapa de solicitudes') RETURNING id")
                .bind(&o.id)
                .bind(&nombre)
                .fetch_one(&st.db)
                .await?;
            Some((id, nombre))
        }
        _ => None,
    };

    let estado = if tecnico.is_some() { "asignada" } else { "nueva" };
    let direccion = texto(&n.direccion, 200);
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO solicitudes (org_id, cliente_id, personal_id, servicio_id, titulo, descripcion, direccion, lat, lng, prioridad, estado, programada, monto_c, creado)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(&o.id)
    .bind(cliente.as_ref().map(|c| c.0))
    .bind(tecnico.as_ref().map(|t| t.0))
    .bind(servicio.as_ref().map(|s| s.0))
    .bind(&titulo)
    .bind(n.descripcion.trim().chars().take(500).collect::<String>())
    .bind(&direccion)
    .bind(lat)
    .bind(lng)
    .bind(prioridad)
    .bind(estado)
    .bind(&programada)
    .bind(monto_c)
    .bind(util::ahora_iso())
    .fetch_one(&st.db)
    .await?;

    let mut msg = format!("📍 Nueva solicitud{}: {titulo}", if prioridad == "urgente" { " URGENTE" } else { "" });
    if let Some((_, c)) = &cliente {
        msg.push_str(&format!(" · {c}"));
    }
    let col = colonia_de(&direccion);
    if !col.is_empty() {
        msg.push_str(&format!(" ({col})"));
    }
    if let Some((_, t)) = &tecnico {
        msg.push_str(&format!(" → {t}"));
    }
    st.bitacora(&o.id, "mapa", &msg, None, (monto_c > 0).then_some(monto_c)).await;
    Ok(id)
}

async fn crear(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Json(n): Json<NuevaSolicitud>) -> Response {
    responder(crear_solicitud(&st, &org, &n).await.map(|id| json!({ "ok": true, "id": id })))
}

// ---------------------------------------------------------------------------------------------
// POST /o/{org}/mapa/{id}/asignar · /estado

#[derive(Debug, Deserialize)]
struct Asignacion {
    #[serde(default)]
    personal_id: Option<i64>,
}

async fn asignar_tecnico(st: &AppState, org: &str, id: i64, personal_id: Option<i64>) -> Result<Value, AppError> {
    let o = web::org_con(st, org, "mapa").await?;
    let s = solicitud(st, &o.id, id).await?;
    if !ABIERTOS.contains(&s.estado.as_str()) {
        return Err(AppError::Solicitud(format!("La solicitud ya está {}", etiqueta(&s.estado))));
    }
    let pid = personal_id.ok_or_else(|| AppError::Solicitud("Elige un técnico".into()))?;
    let tecnico: String = sqlx::query_scalar("SELECT nombre FROM personal WHERE id = ? AND org_id = ? AND activo = 1")
        .bind(pid)
        .bind(&o.id)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(|| AppError::Solicitud("Ese técnico no forma parte del equipo".into()))?;
    if s.personal_id == Some(pid) {
        return Err(AppError::Solicitud(format!("{tecnico} ya tiene esta solicitud")));
    }
    sqlx::query(
        "UPDATE solicitudes SET personal_id = ?, estado = CASE estado WHEN 'nueva' THEN 'asignada' ELSE estado END
         WHERE id = ? AND org_id = ? AND estado IN ('nueva', 'asignada', 'en_camino')",
    )
    .bind(pid)
    .bind(s.id)
    .bind(&o.id)
    .execute(&st.db)
    .await?;
    let verbo = if s.personal_id.is_some() { "reasignada a" } else { "asignada a" };
    st.bitacora(&o.id, "mapa", &format!("🧰 Solicitud {verbo} {tecnico}: {}", s.titulo), None, None).await;
    Ok(json!({ "ok": true, "id": s.id }))
}

async fn asignar(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>, Json(b): Json<Asignacion>) -> Response {
    responder(asignar_tecnico(&st, &org, id, b.personal_id).await)
}

#[derive(Debug, Deserialize)]
struct CambioEstado {
    estado: String,
}

async fn cambiar_estado(st: &AppState, org: &str, id: i64, nuevo: &str) -> Result<Value, AppError> {
    let o = web::org_con(st, org, "mapa").await?;
    let s = solicitud(st, &o.id, id).await?;
    transicion(&s.estado, nuevo, s.personal_id.is_some()).map_err(AppError::Solicitud)?;
    if nuevo == "cancelada" && s.pagada {
        return Err(AppError::Solicitud("Esta solicitud ya se pagó por CoDi; no se puede cancelar".into()));
    }
    let n = sqlx::query("UPDATE solicitudes SET estado = ? WHERE id = ? AND org_id = ? AND estado = ?")
        .bind(nuevo)
        .bind(s.id)
        .bind(&o.id)
        .bind(&s.estado)
        .execute(&st.db)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(AppError::Solicitud("La solicitud cambió mientras tanto; recarga el mapa".into()));
    }
    let tecnico = s.personal.clone().unwrap_or_default();
    let cliente = s.cliente.as_deref().map(|c| format!(" · {c}")).unwrap_or_default();
    let msg = match nuevo {
        "asignada" => format!("🧰 Solicitud asignada a {tecnico}: {}{cliente}", s.titulo),
        "en_camino" => format!("🚐 {tecnico} va en camino: {}{cliente}", s.titulo),
        "atendida" if s.monto_c > 0 && !s.pagada => format!("✔️ Solicitud atendida por {tecnico}: {}{cliente} · por cobrar {}", s.titulo, util::pesos(s.monto_c)),
        "atendida" => format!("✔️ Solicitud atendida por {tecnico}: {}{cliente}", s.titulo),
        _ => format!("✖️ Solicitud cancelada: {}{cliente}", s.titulo),
    };
    st.bitacora(&o.id, "mapa", &msg, s.cobro_id.as_deref(), None).await;
    Ok(json!({ "ok": true, "id": s.id, "estado": nuevo }))
}

async fn estado(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>, Json(b): Json<CambioEstado>) -> Response {
    responder(cambiar_estado(&st, &org, id, b.estado.trim()).await)
}

// ---------------------------------------------------------------------------------------------
// POST /o/{org}/mapa/{id}/cobro — cobra con CoDi y liga el cobro a la solicitud

#[derive(Debug, Deserialize)]
struct CobroSolicitud {
    canal: String,
    /// Sólo para `pn`: el celular escrito en este momento (nunca uno guardado).
    #[serde(default)]
    telefono: String,
    /// Monto final (por defecto, el de la solicitud). Se guarda en la solicitud.
    #[serde(default)]
    monto_c: Option<i64>,
    /// `true` = crear otro cobro aunque ya haya uno pendiente (cambiar de canal).
    #[serde(default)]
    nuevo: bool,
}

async fn cobrar_solicitud(st: &AppState, s: &Sesion, org: &str, id: i64, b: CobroSolicitud) -> Result<Value, AppError> {
    let o = web::org_con(st, org, "mapa").await?;
    let so = solicitud(st, &o.id, id).await?;
    if so.pagada {
        return Err(AppError::Solicitud("Esta solicitud ya está pagada por CoDi".into()));
    }
    if so.estado == "cancelada" {
        return Err(AppError::Solicitud("La solicitud está cancelada".into()));
    }
    if so.cobro_pendiente
        && !b.nuevo
        && let Some(cid) = &so.cobro_id
    {
        let link = cobros::obtener(st, cid).await?.map(|c| c.link_url).unwrap_or_default();
        return Ok(json!({
            "ok": true, "existente": true, "id": cid, "url": format!("/o/{}/cobros/{cid}", o.id),
            "canal": so.cobro_canal, "link": link, "error": "",
        }));
    }
    let monto_c = b.monto_c.unwrap_or(so.monto_c);
    if monto_c <= 0 {
        return Err(AppError::Solicitud("Captura el monto a cobrar".into()));
    }
    let cobro = cobros::crear(
        st,
        CobroNuevo {
            org_id: o.id.clone(),
            canal: b.canal,
            monto_c,
            concepto: so.concepto.clone(),
            // Sólo el celular escrito en este momento; nunca uno guardado.
            telefono: b.telefono,
            cliente_id: so.cliente_id,
            origen_tipo: "solicitud".into(),
            origen_id: Some(so.id),
            expira_seg: 0,
            quien: s.sid.clone(),
        },
    )
    .await?;
    sqlx::query("UPDATE solicitudes SET cobro_id = ?, monto_c = ? WHERE id = ? AND org_id = ?")
        .bind(&cobro.id)
        .bind(monto_c)
        .bind(so.id)
        .bind(&o.id)
        .execute(&st.db)
        .await?;
    Ok(json!({
        "ok": true, "existente": false, "id": cobro.id, "url": format!("/o/{}/cobros/{}", o.id, cobro.id),
        "canal": cobro.canal, "link": cobro.link_url, "error": "",
    }))
}

async fn cobrar(State(st): State<AppState>, s: Sesion, Path((org, id)): Path<(String, i64)>, Json(b): Json<CobroSolicitud>) -> Response {
    match cobrar_solicitud(&st, &s, &org, id, b).await {
        Ok(v) => web::json_ok(v),
        Err(AppError::Solicitud(m)) => web::json_ok(json!({ "ok": false, "error": m, "url": null, "canal": null, "link": null })),
        Err(e) => error_json(e),
    }
}

// ---------------------------------------------------------------------------------------------
// GET /o/{org}/mapa/ruta?personal_id=&dia= — ruta del día de un técnico

#[derive(Debug, Default, Deserialize)]
struct RutaQ {
    #[serde(default)]
    personal_id: String,
    #[serde(default)]
    dia: String,
}

async fn ruta_del_dia(st: &AppState, org: &str, q: &RutaQ) -> Result<Value, AppError> {
    let o = web::org_con(st, org, "mapa").await?;
    let pid: i64 = q.personal_id.trim().parse().map_err(|_| AppError::Solicitud("Elige un técnico".into()))?;
    let tecnico: String = sqlx::query_scalar("SELECT nombre FROM personal WHERE id = ? AND org_id = ?")
        .bind(pid)
        .bind(&o.id)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NoEncontrado)?;
    let dia = NaiveDate::parse_from_str(q.dia.trim(), "%Y-%m-%d").map(|d| d.to_string()).unwrap_or_else(|_| util::hoy());
    let consulta = format!("{SELECT} WHERE so.org_id = ? AND so.personal_id = ? AND so.programada LIKE ? AND so.estado != 'cancelada' ORDER BY so.programada, so.id");
    let todas: Vec<Solicitud> = sqlx::query_as::<_, Solicitud>(&consulta)
        .bind(&o.id)
        .bind(pid)
        .bind(format!("{dia}T%"))
        .fetch_all(&st.db)
        .await?
        .into_iter()
        .map(preparar)
        .collect();
    let (con, sin): (Vec<Solicitud>, Vec<Solicitud>) = todas.into_iter().partition(|s| s.lat.is_some() && s.lng.is_some());
    let puntos: Vec<(f64, f64)> = con.iter().map(|s| (s.lat.unwrap_or(0.0), s.lng.unwrap_or(0.0))).collect();
    let orden = ordenar_ruta(&puntos);
    let mut paradas = vec![];
    let mut total = 0.0;
    for (n, &i) in orden.iter().enumerate() {
        let tramo = if n == 0 { 0.0 } else { km(puntos[orden[n - 1]], puntos[i]) };
        total += tramo;
        paradas.push(json!({ "orden": n + 1, "km": (tramo * 10.0).round() / 10.0, "solicitud": con[i] }));
    }
    Ok(json!({
        "ok": true, "tecnico": tecnico, "personal_id": pid, "dia": dia, "paradas": paradas,
        "km": (total * 10.0).round() / 10.0, "sin_ubicacion": sin.len(),
    }))
}

async fn ruta(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Query(q): Query<RutaQ>) -> Response {
    responder(ruta_del_dia(&st, &org, &q).await)
}

// ---------------------------------------------------------------------------------------------
// GET /o/{org}/mapa/geocodificar?q= — busca una dirección en Nominatim (OpenStreetMap)
// Política de uso: máximo 1 consulta por segundo, User-Agent identificable y caché. Sólo se
// envía el texto de la dirección que escribió el usuario.

#[derive(Debug, Default, Deserialize)]
struct GeoQ {
    #[serde(default)]
    q: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Lugar {
    nombre: String,
    lat: f64,
    lng: f64,
}

fn cache_geo() -> &'static Mutex<HashMap<String, Vec<Lugar>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<Lugar>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

async fn buscar_direccion(st: &AppState, s: &Sesion, org: &str, q: &str) -> Result<Value, AppError> {
    web::org_con(st, org, "mapa").await?;
    let q = texto(q, 160);
    if q.chars().count() < 4 {
        return Err(AppError::Solicitud("Escribe una dirección más completa (calle, número, colonia y municipio)".into()));
    }
    let llave = q.to_lowercase();
    let guardado = cache_geo().lock().unwrap_or_else(|e| e.into_inner()).get(&llave).cloned();
    if let Some(v) = guardado {
        return Ok(json!({ "ok": true, "resultados": v, "cache": true }));
    }
    if !st.permitir(&format!("geo:{}", s.sid), 40, 3600) {
        return Err(AppError::Solicitud("Demasiadas búsquedas de dirección en esta sesión. Marca el punto directamente en el mapa.".into()));
    }
    if !st.permitir("geo:nominatim", 1, 1) {
        return Err(AppError::Solicitud("Espera un segundo entre búsquedas (límite de OpenStreetMap).".into()));
    }
    let v = nominatim(&q).await.map_err(|e| {
        tracing::warn!("geocodificar: {e:#}");
        AppError::Solicitud("No se pudo consultar el buscador de direcciones. Marca el punto directamente en el mapa.".into())
    })?;
    let mut c = cache_geo().lock().unwrap_or_else(|e| e.into_inner());
    if c.len() >= 500 {
        c.clear();
    }
    c.insert(llave, v.clone());
    Ok(json!({ "ok": true, "resultados": v, "cache": false }))
}

/// Consulta real a Nominatim. En pruebas nunca sale a la red.
async fn nominatim(q: &str) -> anyhow::Result<Vec<Lugar>> {
    if cfg!(test) {
        anyhow::bail!("sin red en pruebas");
    }
    #[derive(Deserialize)]
    struct R {
        display_name: String,
        lat: String,
        lon: String,
    }
    static HTTP: OnceLock<reqwest::Client> = OnceLock::new();
    let http = HTTP.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("Mistique-demo/1.0")
            .timeout(std::time::Duration::from_secs(8))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    });
    // viewbox: área metropolitana de Monterrey (preferencia, no límite).
    let url = format!(
        "https://nominatim.openstreetmap.org/search?format=json&countrycodes=mx&limit=5&accept-language=es&viewbox=-100.65,25.95,-99.95,25.45&q={}",
        urlencoding::encode(q)
    );
    let r: Vec<R> = http.get(url).send().await?.error_for_status()?.json().await?;
    Ok(r.into_iter()
        .filter_map(|x| Some(Lugar { nombre: x.display_name, lat: x.lat.parse().ok()?, lng: x.lon.parse().ok()? }))
        .collect())
}

async fn geocodificar(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, Query(q): Query<GeoQ>) -> Response {
    responder(buscar_direccion(&st, &s, &org, &q.q).await)
}

// ---------------------------------------------------------------------------------------------
// Datos demo: "Servicios Técnicos Norte", instalaciones y reparaciones a domicilio en Monterrey.

/// (título, descripción, cliente, técnico, servicio, dirección, lat, lng, prioridad, estado, día relativo, hora, monto_c)
type Semilla = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str, f64, f64, &'static str, &'static str, i64, &'static str, i64);

/// Se llama al arrancar, después de `demo::sembrar`. Idempotente: si la organización ya existe no hace nada.
pub async fn sembrar(db: &SqlitePool) -> anyhow::Result<()> {
    let ya: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orgs WHERE id = ?").bind(ORG_DEMO).fetch_one(db).await?;
    if ya > 0 {
        return Ok(());
    }
    let o = ORG_DEMO;
    let g = crate::giros::giro("servicios");
    sqlx::query("INSERT INTO orgs (id, nombre, giro, rfc, razon_social, color, plugins, creado) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(o)
        .bind("Servicios Técnicos Norte")
        .bind(g.id)
        .bind("STN150820QW3")
        .bind("Servicios Técnicos Norte, S.A. de C.V.")
        .bind(g.color)
        .bind("mapa,agenda,cargos,clientes,egresos")
        .bind(util::ahora_iso())
        .execute(db)
        .await?;
    crate::demo::catalogo_base(db, o, "servicios").await?;

    // (nombre, categoría, precio en centavos, minutos)
    let servicios = [
        ("Mantenimiento de minisplit", "Aire acondicionado", 95_000, 90),
        ("Instalación de minisplit 1.5 ton", "Aire acondicionado", 280_000, 240),
        ("Recarga de gas refrigerante", "Aire acondicionado", 120_000, 60),
        ("Instalación de 4 cámaras de seguridad", "Cámaras", 450_000, 240),
        ("Diagnóstico de red y wifi", "Redes", 60_000, 60),
        ("Cableado de red (por punto)", "Redes", 45_000, 45),
        ("Impermeabilización de azotea (hasta 50 m²)", "Impermeabilización", 650_000, 360),
        ("Visita de diagnóstico", "Visitas", 35_000, 45),
    ];
    for (nombre, cat, precio, min) in servicios {
        sqlx::query("INSERT INTO servicios (org_id, nombre, categoria, precio_c, duracion_min) VALUES (?, ?, ?, ?, ?)")
            .bind(o)
            .bind(nombre)
            .bind(cat)
            .bind(precio)
            .bind(min)
            .execute(db)
            .await?;
    }
    for (nombre, rol, esp, salario) in [
        ("Jorge Treviño Garza", "Técnico", "Aire acondicionado", 1_650_000),
        ("Karla Mendoza Ríos", "Técnica", "Cámaras y redes", 1_700_000),
        ("Luis Villarreal Cantú", "Técnico", "Impermeabilización", 1_550_000),
    ] {
        sqlx::query("INSERT INTO personal (org_id, nombre, rol, especialidad, salario_c) VALUES (?, ?, ?, ?, ?)")
            .bind(o)
            .bind(nombre)
            .bind(rol)
            .bind(esp)
            .bind(salario)
            .execute(db)
            .await?;
    }
    // Clientes ficticios, SIN celular.
    for (nombre, grupo) in [
        ("Familia Garza Treviño", "Residencial"),
        ("Lucía Cantú Villarreal", "Residencial"),
        ("Roberto Salinas Elizondo", "Residencial"),
        ("Condominio Torres del Valle", "Condominio"),
        ("Ana Sofía Leal Montemayor", "Residencial"),
        ("Ferretería La Huasteca (demo)", "Empresa"),
        ("Martha Elizondo Rangel", "Residencial"),
    ] {
        sqlx::query("INSERT INTO clientes (org_id, nombre, grupo) VALUES (?, ?, ?)").bind(o).bind(nombre).bind(grupo).execute(db).await?;
    }

    const JORGE: &str = "Jorge Treviño Garza";
    const KARLA: &str = "Karla Mendoza Ríos";
    const LUIS: &str = "Luis Villarreal Cantú";
    let semillas: [Semilla; 11] = [
        ("Minisplit de recámara no enfría", "Tira agua y no enfría desde ayer. Hay adultos mayores en casa.", "Familia Garza Treviño", JORGE,
         "Recarga de gas refrigerante", "Calle Río Bravo 318, Col. Contry, Monterrey, N.L.", 25.6352, -100.2785, "urgente", "en_camino", 0, "09:30", 120_000),
        ("Mantenimiento preventivo de 2 minisplits", "Limpieza de filtros y serpentines.", "Lucía Cantú Villarreal", JORGE,
         "Mantenimiento de minisplit", "Calle Fray Servando 1045, Col. Mitras Centro, Monterrey, N.L.", 25.6935, -100.3452, "normal", "atendida", 0, "08:00", 95_000),
        ("Instalar minisplit 1.5 ton en oficina", "Oficina de mostrador, segundo piso. Llevar base de pared.", "Ferretería La Huasteca (demo)", JORGE,
         "Instalación de minisplit 1.5 ton", "Calle Morelos 212, Col. Centro, Santa Catarina, N.L.", 25.6745, -100.4570, "normal", "asignada", 0, "13:00", 280_000),
        ("Revisar fuga de agua del minisplit", "Gotea dentro de la sala.", "Roberto Salinas Elizondo", JORGE,
         "Visita de diagnóstico", "Calle Lirios 507, Col. Linda Vista, Guadalupe, N.L.", 25.6842, -100.2455, "normal", "asignada", 0, "16:00", 35_000),
        ("Instalación de 4 cámaras de seguridad", "Accesos y estacionamiento. Grabador incluido.", "Condominio Torres del Valle", KARLA,
         "Instalación de 4 cámaras de seguridad", "Calzada del Valle 330, Col. Del Valle, San Pedro Garza García, N.L.", 25.6573, -100.3608, "normal", "asignada", 0, "11:00", 450_000),
        ("El wifi no llega a la planta alta", "Revisar módem y proponer repetidor o cableado.", "Ana Sofía Leal Montemayor", KARLA,
         "Diagnóstico de red y wifi", "Calle Ébano 1120, Col. Valle Oriente, San Pedro Garza García, N.L.", 25.6408, -100.3163, "baja", "atendida", 0, "08:30", 60_000),
        ("Goteras en azotea después de la lluvia", "Dos goteras en recámara principal.", "Martha Elizondo Rangel", "",
         "Visita de diagnóstico", "Calle Hidalgo 845, Col. Centro, Guadalupe, N.L.", 25.6773, -100.2597, "urgente", "nueva", -1, "", 35_000),
        ("Impermeabilizar azotea de 45 m²", "Sistema acrílico de 5 años. Subir por escalera lateral.", "Lucía Cantú Villarreal", LUIS,
         "Impermeabilización de azotea (hasta 50 m²)", "Paseo de los Leones 2210, Col. Cumbres 3er Sector, Monterrey, N.L.", 25.7305, -100.3925, "normal", "asignada", 1, "09:00", 650_000),
        ("Cableado de red para 3 equipos", "Caja registradora, oficina y cámara del almacén.", "Ferretería La Huasteca (demo)", "",
         "Cableado de red (por punto)", "Av. Miguel Alemán 1500, Col. Pueblo Nuevo, Apodaca, N.L.", 25.7812, -100.1885, "normal", "nueva", 1, "10:00", 135_000),
        ("Cámara de cochera sin imagen", "El cliente reportó que ya volvió a funcionar.", "Roberto Salinas Elizondo", KARLA,
         "Visita de diagnóstico", "Calle Prolongación Madero 4310, Col. Fierro, Monterrey, N.L.", 25.6810, -100.2880, "normal", "cancelada", -1, "12:00", 35_000),
        ("Revisión de impermeabilizante (garantía)", "Sin costo: revisión de garantía.", "Ana Sofía Leal Montemayor", LUIS,
         "", "Calle Encino 76, Col. Bosques del Valle, San Pedro Garza García, N.L.", 25.6500, -100.3870, "baja", "asignada", 1, "12:30", 0),
    ];
    let hoy = NaiveDate::parse_from_str(&util::hoy(), "%Y-%m-%d")?;
    for (titulo, desc, cliente, tecnico, servicio, dir, lat, lng, prioridad, estado, dias, hora, monto) in semillas {
        let programada = if hora.is_empty() { String::new() } else { format!("{}T{hora}", hoy + Duration::days(dias)) };
        sqlx::query(
            "INSERT INTO solicitudes (org_id, cliente_id, personal_id, servicio_id, titulo, descripcion, direccion, lat, lng, prioridad, estado, programada, monto_c, creado)
             VALUES (?1, (SELECT id FROM clientes WHERE org_id = ?1 AND nombre = ?2), (SELECT id FROM personal WHERE org_id = ?1 AND nombre = ?3),
                     (SELECT id FROM servicios WHERE org_id = ?1 AND nombre = ?4), ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )
        .bind(o)
        .bind(cliente)
        .bind(tecnico)
        .bind(servicio)
        .bind(titulo)
        .bind(desc)
        .bind(dir)
        .bind(lat)
        .bind(lng)
        .bind(prioridad)
        .bind(estado)
        .bind(programada)
        .bind(monto)
        .bind(util::ahora_iso())
        .execute(db)
        .await?;
    }
    sqlx::query("INSERT INTO bitacora (org_id, tipo, mensaje, ts) VALUES (?, 'sistema', ?, ?)")
        .bind(o)
        .bind("✨ Mistique tomó la forma de Servicios técnicos a domicilio: mapa de solicitudes, agenda y cobro CoDi en sitio")
        .bind(util::ahora_iso())
        .execute(db)
        .await?;
    tracing::info!("datos demo del mapa sembrados ({o})");
    Ok(())
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cobros::PagoRecibido;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    const O: &str = ORG_DEMO;

    async fn pedir(st: &AppState, req: Request<Body>) -> (StatusCode, String) {
        let r = crate::app(st.clone()).oneshot(req).await.unwrap();
        let code = r.status();
        let b = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        (code, String::from_utf8_lossy(&b).into_owned())
    }

    async fn get(st: &AppState, url: &str) -> (StatusCode, String) {
        let (ck, _) = crate::pruebas::cookie(st, "jurado");
        pedir(st, Request::get(url).header("cookie", ck).body(Body::empty()).unwrap()).await
    }

    async fn post(st: &AppState, url: &str, cuerpo: Value) -> Value {
        let (ck, csrf) = crate::pruebas::cookie(st, "jurado");
        let req = Request::post(url)
            .header("cookie", ck)
            .header("x-csrf", csrf)
            .header("content-type", "application/json")
            .body(Body::from(cuerpo.to_string()))
            .unwrap();
        let (c, b) = pedir(st, req).await;
        assert_eq!(c, StatusCode::OK, "{url}: {b}");
        serde_json::from_str(&b).unwrap_or_else(|_| panic!("{url}: no es JSON: {b}"))
    }

    async fn id_de(st: &AppState, tabla: &str, col: &str, valor: &str) -> i64 {
        sqlx::query_scalar(&format!("SELECT id FROM {tabla} WHERE org_id = ? AND {col} = ?")).bind(O).bind(valor).fetch_one(&st.db).await.unwrap()
    }

    #[test]
    fn textos_concepto_y_colonia() {
        assert_eq!(colonia_de("Calle Río Bravo 318, Col. Contry, Monterrey, N.L."), "Contry");
        assert_eq!(colonia_de("Av. Juárez 10, Colonia Centro"), "Centro");
        assert_eq!(colonia_de("Sin colonia"), "");
        assert_eq!(concepto("Recarga de gas refrigerante", "Contry"), "Recarga de gas refrigerante · Contry");
        let largo = concepto("Impermeabilización de azotea (hasta 50 m²)", "Cumbres 3er Sector Poniente");
        assert!(largo.chars().count() <= MAX_CONCEPTO, "{largo}");
        assert!(largo.starts_with("Impermeabilización") && largo.contains(" · Cumbres"), "{largo}");
        assert_eq!(nombre_corto("Lucía Cantú Villarreal"), "Lucía C.");
        assert_eq!(concepto("Visita", ""), "Visita");
    }

    #[test]
    fn reglas_de_estado() {
        assert!(transicion("nueva", "asignada", true).is_ok());
        assert!(transicion("nueva", "en_camino", false).unwrap_err().contains("asigna un técnico"));
        assert!(transicion("asignada", "en_camino", true).is_ok());
        assert!(transicion("en_camino", "atendida", true).is_ok());
        assert!(transicion("asignada", "atendida", true).is_ok());
        assert!(transicion("nueva", "atendida", true).is_err());
        assert!(transicion("en_camino", "asignada", true).is_err());
        assert!(transicion("nueva", "cancelada", false).is_ok());
        assert!(transicion("atendida", "cancelada", true).unwrap_err().contains("no cambia"));
        assert!(transicion("cancelada", "nueva", true).is_err());
        assert_eq!(transicion("asignada", "volando", true).unwrap_err(), "Estado desconocido");
    }

    #[test]
    fn ruta_por_vecino_mas_cercano() {
        // Empieza en el primero; después siempre el más cercano.
        let p = [(25.67, -100.31), (25.78, -100.19), (25.68, -100.30), (25.69, -100.29), (25.67, -100.46)];
        assert_eq!(ordenar_ruta(&p), vec![0, 2, 3, 1, 4]);
        assert_eq!(ordenar_ruta(&[]), Vec::<usize>::new());
        assert_eq!(ordenar_ruta(&[(1.0, 1.0)]), vec![0]);
        // Monterrey centro → San Pedro (Valle Oriente): ~4 km.
        let d = km((25.6714, -100.3097), (25.6408, -100.3163));
        assert!((3.0..4.5).contains(&d), "{d}");
    }

    #[tokio::test]
    async fn siembra_una_sola_vez() {
        let st = crate::pruebas::estado().await;
        let antes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM solicitudes WHERE org_id = ?").bind(O).fetch_one(&st.db).await.unwrap();
        assert!(antes >= 10);
        sembrar(&st.db).await.unwrap();
        let orgs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orgs WHERE id = ?").bind(O).fetch_one(&st.db).await.unwrap();
        let despues: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM solicitudes WHERE org_id = ?").bind(O).fetch_one(&st.db).await.unwrap();
        assert_eq!((orgs, despues), (1, antes));
        let con_tel: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM clientes WHERE org_id = ? AND telefono != ''").bind(O).fetch_one(&st.db).await.unwrap();
        assert_eq!(con_tel, 0, "los clientes demo no tienen celular");
        let pagadas: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM solicitudes WHERE pagada = 1").fetch_one(&st.db).await.unwrap();
        assert_eq!(pagadas, 0, "no se siembran pagos");
        let usuario: String = sqlx::query_scalar("SELECT usuario FROM usuarios WHERE org_id = ?").bind(O).fetch_one(&st.db).await.unwrap();
        assert!(!usuario.is_empty());
        // Ninguna otra organización demo recibe solicitudes.
        let ajenas: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM solicitudes WHERE org_id != ?").bind(O).fetch_one(&st.db).await.unwrap();
        assert_eq!(ajenas, 0);
    }

    #[tokio::test]
    async fn pagina_datos_y_404() {
        let st = crate::pruebas::estado().await;
        let (c, b) = get(&st, &format!("/o/{O}/mapa")).await;
        assert_eq!(c, StatusCode::OK, "{b}");
        assert!(b.contains("Mapa de solicitudes") && b.contains("Servicios Técnicos Norte"));
        assert!(b.contains("/static/vendor/leaflet/leaflet.js") && b.contains("/static/mapa.js"));
        assert!(b.contains("Minisplit de recámara no enfría") && b.contains("Jorge Treviño Garza"));
        let (c, b) = get(&st, &format!("/o/{O}/mapa/datos")).await;
        assert_eq!(c, StatusCode::OK);
        let d: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(d["ok"], true);
        assert!(d["solicitudes"].as_array().unwrap().len() >= 10);
        assert_eq!(d["kpis"]["urgentes"], 2);
        assert_eq!(d["kpis"]["en_camino"], 1);
        assert_eq!(d["kpis"]["por_cobrar"], 2);
        assert_eq!(d["kpis"]["por_cobrar_c"], 155_000);
        assert_eq!(d["solicitudes"][0]["prioridad"], "urgente");
        // El tablero y el resto de plugins de la organización también responden.
        for p in ["", "/agenda", "/clientes", "/cargos", "/egresos", "/caja"] {
            let (c, b) = get(&st, &format!("/o/{O}{p}")).await;
            assert_eq!(c, StatusCode::OK, "/o/{O}{p}: {b}");
        }
        let (c, _) = get(&st, "/o/colegio-aurora/mapa").await;
        assert_eq!(c, StatusCode::NOT_FOUND);
        let (c, _) = get(&st, "/o/colegio-aurora/mapa/datos").await;
        assert_eq!(c, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn crear_con_validacion() {
        let st = crate::pruebas::estado().await;
        let url = format!("/o/{O}/mapa");
        let base = json!({ "titulo": "Instalar contactos", "lat": 25.67, "lng": -100.31 });
        let error = |v: &Value| v["error"].as_str().unwrap_or("").to_string();

        let r = post(&st, &url, json!({ "titulo": "   ", "lat": 25.67, "lng": -100.31 })).await;
        assert_eq!(r["ok"], false);
        assert!(error(&r).contains("título"), "{r}");
        let r = post(&st, &url, json!({ "titulo": "X" })).await;
        assert!(error(&r).contains("Marca la ubicación"), "{r}");
        let r = post(&st, &url, json!({ "titulo": "X", "lat": 95.0, "lng": -100.31 })).await;
        assert!(error(&r).contains("latitud"), "{r}");
        let r = post(&st, &url, json!({ "titulo": "X", "lat": 25.6, "lng": -190.0 })).await;
        assert!(error(&r).contains("longitud"), "{r}");
        let mut m = base.clone();
        m["prioridad"] = json!("altísima");
        assert!(error(&post(&st, &url, m).await).contains("Prioridad"));
        let mut m = base.clone();
        m["monto"] = json!("abc");
        assert!(error(&post(&st, &url, m).await).contains("monto válido"));
        let mut m = base.clone();
        m["programada"] = json!("mañana");
        assert!(error(&post(&st, &url, m).await).contains("fecha"));
        // Servicio de otra organización: rechazado.
        let ajeno: i64 = sqlx::query_scalar("SELECT id FROM servicios WHERE org_id = 'colegio-aurora' LIMIT 1").fetch_one(&st.db).await.unwrap();
        let mut m = base.clone();
        m["servicio_id"] = json!(ajeno);
        assert!(error(&post(&st, &url, m).await).contains("servicio"));

        // Válida: cliente nuevo (sin celular), el servicio fija el monto y el técnico la deja asignada.
        let serv = id_de(&st, "servicios", "nombre", "Diagnóstico de red y wifi").await;
        let karla = id_de(&st, "personal", "nombre", "Karla Mendoza Ríos").await;
        let r = post(&st, &url, json!({
            "titulo": "  Revisar   red de oficina ", "cliente_nuevo": "Despacho Núñez (demo)", "servicio_id": serv, "personal_id": karla,
            "direccion": "Av. Constitución 400, Col. Centro, Monterrey", "lat": 25.668, "lng": -100.305, "prioridad": "urgente",
            "programada": format!("{}T15:30", util::hoy()),
        }))
        .await;
        assert_eq!(r["ok"], true, "{r}");
        let id = r["id"].as_i64().unwrap();
        let (titulo, estado, monto, tel): (String, String, i64, String) = sqlx::query_as(
            "SELECT so.titulo, so.estado, so.monto_c, cl.telefono FROM solicitudes so JOIN clientes cl ON cl.id = so.cliente_id WHERE so.id = ?",
        )
        .bind(id)
        .fetch_one(&st.db)
        .await
        .unwrap();
        assert_eq!((titulo.as_str(), estado.as_str(), monto, tel.as_str()), ("Revisar red de oficina", "asignada", 60_000, ""));
        // Sin técnico nace "nueva"; el monto escrito manda sobre el del servicio.
        let mut m = base.clone();
        m["monto"] = json!("1,250.50");
        m["servicio_id"] = json!(serv);
        let r = post(&st, &url, m).await;
        let (estado, monto): (String, i64) =
            sqlx::query_as("SELECT estado, monto_c FROM solicitudes WHERE id = ?").bind(r["id"].as_i64().unwrap()).fetch_one(&st.db).await.unwrap();
        assert_eq!((estado.as_str(), monto), ("nueva", 125_050));
        let ev: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bitacora WHERE org_id = ? AND tipo = 'mapa' AND mensaje LIKE '%Revisar red de oficina%'")
            .bind(O)
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(ev, 1);
    }

    #[tokio::test]
    async fn flujo_de_estados_por_http() {
        let st = crate::pruebas::estado().await;
        let id = id_de(&st, "solicitudes", "titulo", "Goteras en azotea después de la lluvia").await;
        let luis = id_de(&st, "personal", "nombre", "Luis Villarreal Cantú").await;
        let estado = |e: &str| json!({ "estado": e });
        let r = post(&st, &format!("/o/{O}/mapa/{id}/estado"), estado("en_camino")).await;
        assert!(r["error"].as_str().unwrap().contains("asigna un técnico"), "{r}");
        let r = post(&st, &format!("/o/{O}/mapa/{id}/asignar"), json!({ "personal_id": null })).await;
        assert_eq!(r["ok"], false);
        let r = post(&st, &format!("/o/{O}/mapa/{id}/asignar"), json!({ "personal_id": luis })).await;
        assert_eq!(r["ok"], true, "{r}");
        for e in ["en_camino", "atendida"] {
            let r = post(&st, &format!("/o/{O}/mapa/{id}/estado"), estado(e)).await;
            assert_eq!(r["ok"], true, "{e}: {r}");
        }
        let r = post(&st, &format!("/o/{O}/mapa/{id}/estado"), estado("cancelada")).await;
        assert!(r["error"].as_str().unwrap().contains("atendida"), "{r}");
        let r = post(&st, &format!("/o/{O}/mapa/{id}/asignar"), json!({ "personal_id": luis })).await;
        assert_eq!(r["ok"], false);
        let (e, p): (String, Option<i64>) = sqlx::query_as("SELECT estado, personal_id FROM solicitudes WHERE id = ?").bind(id).fetch_one(&st.db).await.unwrap();
        assert_eq!((e.as_str(), p), ("atendida", Some(luis)));
        let msgs: Vec<String> = sqlx::query_scalar("SELECT mensaje FROM bitacora WHERE org_id = ? AND tipo = 'mapa' ORDER BY id").bind(O).fetch_all(&st.db).await.unwrap();
        assert!(msgs.iter().any(|m| m.contains("asignada a Luis")) && msgs.iter().any(|m| m.contains("va en camino")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("atendida") && m.contains("por cobrar $350.00")), "{msgs:?}");
        // Cancelar una abierta sí se puede.
        let otra = id_de(&st, "solicitudes", "titulo", "Cableado de red para 3 equipos").await;
        assert_eq!(post(&st, &format!("/o/{O}/mapa/{otra}/estado"), estado("cancelada")).await["ok"], true);
        // Otra organización: 404.
        let (ck, csrf) = crate::pruebas::cookie(&st, "jurado");
        let req = Request::post(format!("/o/colegio-aurora/mapa/{otra}/estado"))
            .header("cookie", ck)
            .header("x-csrf", csrf)
            .header("content-type", "application/json")
            .body(Body::from(estado("cancelada").to_string()))
            .unwrap();
        assert_eq!(pedir(&st, req).await.0, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn cobro_sin_llave_reutiliza_pendiente_y_pago_marca_pagada() {
        let st = crate::pruebas::estado().await;
        let id = id_de(&st, "solicitudes", "titulo", "Mantenimiento preventivo de 2 minisplits").await;
        let url = format!("/o/{O}/mapa/{id}/cobro");

        let r = post(&st, &url, json!({ "canal": "pn", "telefono": "81-12" })).await;
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("10 dígitos"), "{r}");
        let r = post(&st, &url, json!({ "canal": "qr" })).await;
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("llave de pey"), "{r}");
        for k in ["url", "canal", "link"] {
            assert!(r.get(k).is_some(), "falta {k}: {r}");
        }
        let ligado: Option<String> = sqlx::query_scalar("SELECT cobro_id FROM solicitudes WHERE id = ?").bind(id).fetch_one(&st.db).await.unwrap();
        assert!(ligado.is_none(), "un cobro fallido no se liga");
        let r = post(&st, &format!("/o/{O}/mapa/{}/cobro", id_de(&st, "solicitudes", "titulo", "Revisión de impermeabilizante (garantía)").await), json!({ "canal": "qr" })).await;
        assert!(r["error"].as_str().unwrap().contains("monto"), "{r}");

        // Cobro pendiente ligado: se reutiliza.
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, pey_id, origen_tipo, origen_id, creado) VALUES ('CM1', ?, 'qr', 95000, 1, 'Mantenimiento', 'IDCM1', 'solicitud', ?, ?)")
            .bind(O)
            .bind(id)
            .bind(util::ahora_iso())
            .execute(&st.db)
            .await
            .unwrap();
        sqlx::query("UPDATE solicitudes SET cobro_id = 'CM1' WHERE id = ?").bind(id).execute(&st.db).await.unwrap();
        let r = post(&st, &url, json!({ "canal": "qr" })).await;
        assert_eq!((r["ok"].as_bool(), r["existente"].as_bool()), (Some(true), Some(true)), "{r}");
        assert_eq!(r["url"], format!("/o/{O}/cobros/CM1"));
        assert_eq!(r["canal"], "qr");

        // Entra el pago (webhook o conciliación): la solicitud queda pagada y cuenta en "cobradas hoy".
        let p = PagoRecibido { pey_id: "IDCM1".into(), transaction_id: "TM1".into(), monto_c: 1, pagado_unix: None, canal: "qr", raw: Value::Null };
        assert!(cobros::registrar_pago(&st, p, "webhook").await.unwrap());
        let (pagada, cobro): (bool, Option<String>) = sqlx::query_as("SELECT pagada, cobro_id FROM solicitudes WHERE id = ?").bind(id).fetch_one(&st.db).await.unwrap();
        assert_eq!((pagada, cobro.as_deref()), (true, Some("CM1")));
        let (_, b) = get(&st, &format!("/o/{O}/mapa/datos")).await;
        let d: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(d["kpis"]["cobradas_hoy"], 1);
        assert_eq!(d["kpis"]["cobrado_hoy_c"], 95_000);
        assert_eq!(d["kpis"]["por_cobrar"], 1);
        let s = d["solicitudes"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap().clone();
        assert_eq!((s["pagada"].as_bool(), s["cobro_pendiente"].as_bool()), (Some(true), Some(false)));
        let r = post(&st, &url, json!({ "canal": "qr" })).await;
        assert!(r["error"].as_str().unwrap().contains("ya está pagada"), "{r}");
        let ev: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bitacora WHERE org_id = ? AND tipo = 'mapa' AND mensaje LIKE '%pagada por CoDi%'")
            .bind(O)
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(ev, 1);
    }

    #[tokio::test]
    async fn ruta_del_dia_de_un_tecnico() {
        let st = crate::pruebas::estado().await;
        let jorge = id_de(&st, "personal", "nombre", "Jorge Treviño Garza").await;
        let (c, b) = get(&st, &format!("/o/{O}/mapa/ruta?personal_id={jorge}")).await;
        assert_eq!(c, StatusCode::OK);
        let r: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        let titulos: Vec<&str> = r["paradas"].as_array().unwrap().iter().map(|p| p["solicitud"]["titulo"].as_str().unwrap()).collect();
        // Empieza por la más temprana (08:00, Mitras) y sigue por cercanía.
        assert_eq!(titulos.len(), 4, "{titulos:?}");
        assert_eq!(titulos[0], "Mantenimiento preventivo de 2 minisplits");
        assert!(r["km"].as_f64().unwrap() > 10.0);
        let (_, b) = get(&st, &format!("/o/{O}/mapa/ruta?personal_id=abc")).await;
        assert!(b.contains("Elige un técnico"));
    }

    #[tokio::test]
    async fn geocodificar_sin_red() {
        let st = crate::pruebas::estado().await;
        let (_, b) = get(&st, &format!("/o/{O}/mapa/geocodificar?q=ab")).await;
        assert!(b.contains("más completa"), "{b}");
        cache_geo()
            .lock()
            .unwrap()
            .insert("calle prueba 123, monterrey".into(), vec![Lugar { nombre: "Calle Prueba 123".into(), lat: 25.7, lng: -100.3 }]);
        let (_, b) = get(&st, &format!("/o/{O}/mapa/geocodificar?q=Calle%20Prueba%20123,%20Monterrey")).await;
        let r: Value = serde_json::from_str(&b).unwrap();
        assert_eq!((r["ok"].as_bool(), r["cache"].as_bool()), (Some(true), Some(true)), "{r}");
        assert_eq!(r["resultados"][0]["lat"], 25.7);
        // Sin caché: en pruebas no sale a la red y responde un error legible.
        let (_, b) = get(&st, &format!("/o/{O}/mapa/geocodificar?q=Otra%20calle%20456")).await;
        let r: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("Marca el punto"), "{r}");
    }
}
