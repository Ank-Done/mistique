//! Asistente "Crea tu Mistique": preguntas guiadas → motor de recomendación (Rust puro, probado)
//! → revisión de plugins y del acceso → creación del negocio con su propio usuario → revelación.
//!
//! Rutas públicas (sin sesión):
//! - `GET  /crear`                — la experiencia guiada (plantilla `asistente.html` + `static/asistente.js`).
//! - `POST /crear/recomendacion`  — JSON: respuestas → sistema recomendado y razones (sin efectos).
//! - `POST /crear`                — JSON o formulario: crea el negocio, su usuario y la sesión.
//!
//! Con sesión del dueño: `GET /crear/listo/{org}` — la revelación animada y la credencial (una sola vez).
//!
//! `POST /crear` no tiene token CSRF (aún no hay sesión): se protege con verificación de `Origin`,
//! límite por IP y un campo trampa (`sitio_web`) que sólo llenan los robots.

use axum::extract::{FromRequest, Path, Request, State};
use axum::http::header::{CONTENT_TYPE, COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{AppendHeaders, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use minijinja::context;
use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::{self, Sesion};
use crate::giros::{self, BASE, CATALOGO, Giro, Modulo};
use crate::state::AppState;
use crate::util;
use crate::web::{self, AppError};

/// Mismo nombre y duración que la cookie de `auth::entrar`.
const COOKIE_SESION: &str = "mistique_sesion";
const DURACION_SEG: i64 = 60 * 60 * 24 * 7;
/// Marca de "recién creado": permite mostrar la clave una sola vez en la revelación.
const COOKIE_RECIEN: &str = "mistique_recien";
/// Creaciones por IP por hora.
const CREACIONES_POR_HORA: i64 = 5;

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/crear", get(pagina).post(crear))
        .route("/crear/recomendacion", post(recomendacion))
        .route("/crear/listo/{org}", get(listo))
}

// ───────────────────────────── Respuestas ─────────────────────────────

/// Lo que contestó quien crea el negocio. `None` = no se preguntó (rama saltada) o no contestó:
/// entonces manda la forma típica del giro.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Respuestas {
    pub nombre: String,
    /// hospital | escuela | restaurante | gimnasio | servicios | otro
    pub giro: String,
    /// ¿Tus clientes reservan horario? → agenda
    #[serde(deserialize_with = "si_no")]
    pub reservas: Option<bool>,
    /// ¿Cobras mensualidades o cuentas a plazos? → cargos
    #[serde(deserialize_with = "si_no")]
    pub mensualidades: Option<bool>,
    /// ¿Vas a domicilio o recibes pedidos con dirección? → mapa
    #[serde(deserialize_with = "si_no")]
    pub domicilio: Option<bool>,
    /// ¿Atiendes en mesas? → mesas
    #[serde(deserialize_with = "si_no")]
    pub mesas: Option<bool>,
    /// ¿Vendes productos o platillos que gastan insumos? → inventario
    #[serde(deserialize_with = "si_no")]
    pub insumos: Option<bool>,
    /// ¿Pagas nómina o proveedores? → egresos
    #[serde(deserialize_with = "si_no")]
    pub nomina: Option<bool>,
    /// ¿Necesitas directorio de clientes con RFC? → clientes
    #[serde(deserialize_with = "si_no")]
    pub directorio: Option<bool>,
    /// ¿Te interesan otros rieles (SPEI, referencias, CFDI)? → fija conectores
    #[serde(deserialize_with = "si_no")]
    pub rieles: Option<bool>,
    /// mostrador | distancia | ambos
    pub cobro: String,
    /// solo | equipo | grande | sucursales (sólo perfil)
    pub tamano: String,
}

/// Acepta `true/false`, `"si"/"no"`, `"on"` (casillas de formulario), `1/0` o vacío.
fn si_no<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Option<bool>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("sí o no")
        }
        fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
            Ok(Some(v))
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(Some(v != 0))
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v != 0))
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            match v.trim().to_lowercase().as_str() {
                "" => Ok(None),
                "si" | "sí" | "true" | "1" | "on" | "yes" => Ok(Some(true)),
                "no" | "false" | "0" | "off" => Ok(Some(false)),
                _ => Err(E::custom("se esperaba sí o no")),
            }
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(V)
        }
    }
    d.deserialize_any(V)
}

/// Lista de ids: arreglo JSON o texto separado por comas (formulario).
fn lista<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<String>>, D::Error> {
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Option<Vec<String>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("lista de plugins")
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(Some(v.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()))
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
            let mut v = vec![];
            while let Some(p) = a.next_element::<String>()? {
                v.push(p);
            }
            Ok(Some(v))
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(V)
        }
    }
    d.deserialize_any(V)
}

// ───────────────────────────── Motor de recomendación ─────────────────────────────

#[derive(Debug, Clone)]
pub struct Recomendacion {
    pub giro: &'static Giro,
    /// Ids en el orden del catálogo; incluye la base y los conectores (siempre encendidos).
    pub plugins: Vec<&'static str>,
    /// Por qué está cada plugin, en español y con el vocabulario del giro.
    pub razones: Vec<(&'static str, String)>,
    /// Canales CoDi a destacar: qr (mostrador), pn (notificación), link (enlace).
    pub canales: Vec<&'static str>,
    /// La persona pidió otros rieles: los conectores van fijados en el resumen.
    pub conectores_fijo: bool,
}

impl Recomendacion {
    pub fn razon(&self, id: &str) -> Option<&str> {
        self.razones.iter().find(|(p, _)| *p == id).map(|(_, r)| r.as_str())
    }
    /// Plugins opcionales (sin base ni conectores).
    #[cfg(test)]
    pub fn opcionales(&self) -> Vec<&'static str> {
        self.plugins.iter().copied().filter(|p| !fijo(p)).collect()
    }
}

/// Base + conectores: siempre encendidos, no se pueden quitar.
pub fn fijo(id: &str) -> bool {
    BASE.contains(&id) || id == "conectores"
}

pub fn giro_de(r: &Respuestas) -> &'static Giro {
    giros::giro(if r.giro == "otro" { "servicios" } else { &r.giro })
}

/// El módulo con el vocabulario del giro ("Colegiaturas" en vez de "Cuentas por cobrar").
fn modulo(g: &'static Giro, id: &str) -> Option<&'static Modulo> {
    g.modulos.iter().find(|m| m.id == id).or_else(|| giros::plugin(id))
}

fn titulo(g: &'static Giro, id: &str) -> &'static str {
    modulo(g, id).map(|m| m.titulo).unwrap_or("Plugin")
}

fn minuscula_inicial(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Elige el sistema ideal a partir de las respuestas. Función pura.
pub fn recomendar(r: &Respuestas) -> Recomendacion {
    let g = giro_de(r);
    let pide = |v: Option<bool>, id: &str| v.unwrap_or_else(|| g.tiene(id));
    let agenda = pide(r.reservas, "agenda");
    let cargos = pide(r.mensualidades, "cargos");
    let mapa = r.domicilio.unwrap_or(false);
    let mesas = pide(r.mesas, "mesas");
    let inventario = pide(r.insumos, "inventario");
    let egresos = pide(r.nomina, "egresos");
    // Los cargos se asignan a personas: si no dijo nada del directorio, se lo damos.
    let clientes_por_cargos = cargos && r.directorio.is_none() && !g.tiene("clientes");
    let clientes = r.directorio.unwrap_or_else(|| g.tiene("clientes")) || clientes_por_cargos;
    let encendido = |id: &str| match id {
        "agenda" => agenda,
        "cargos" => cargos,
        "mapa" => mapa,
        "mesas" => mesas,
        "inventario" => inventario,
        "egresos" => egresos,
        "clientes" => clientes,
        otro => fijo(otro),
    };
    let plugins: Vec<&'static str> = CATALOGO.iter().map(|(m, _)| m.id).filter(|id| encendido(id)).collect();
    let razones = plugins.iter().map(|id| (*id, razon(g, id, r, clientes_por_cargos))).collect();
    let canales = match r.cobro.as_str() {
        "mostrador" => vec!["qr"],
        "distancia" => vec!["pn", "link"],
        _ => vec!["qr", "pn", "link"],
    };
    Recomendacion { giro: g, plugins, razones, canales, conectores_fijo: r.rieles == Some(true) }
}

fn razon(g: &'static Giro, id: &str, r: &Respuestas, clientes_por_cargos: bool) -> String {
    let t = titulo(g, id);
    let quienes = g.clientes.to_lowercase();
    let quien = g.cliente;
    // Encendido porque es la forma típica del giro (la pregunta no aplicó).
    let por_giro = || {
        let d = modulo(g, id).map(|m| minuscula_inicial(m.descripcion)).unwrap_or_default();
        format!("Elegimos {t} porque es parte de la forma {}: {d}.", g.nombre)
    };
    match id {
        "tablero" => format!("{t} siempre viene: ves cada pago CoDi entrar en vivo, sin recargar."),
        "caja" => match r.cobro.as_str() {
            "mostrador" => format!("{t} con el QR al frente: cobras en mostrador y cada {quien} paga escaneando, sin comisión por transacción."),
            "distancia" => format!("{t} con notificación al celular y enlace de pago: cobras a distancia sin que nadie tenga que venir."),
            _ => format!("{t} lista para ambos mundos: QR en mostrador y notificación CoDi o enlace cuando cobras a distancia."),
        },
        "facturas" => format!("{t} siempre viene: cada pago CoDi emite su comprobante CFDI-ready en automático."),
        "conectores" if r.rieles == Some(true) => {
            format!("Fijamos {t} porque te interesan otros rieles: SPEI, referencias bancarias y CFDI conviven con CoDi en el mismo tablero.")
        }
        "conectores" => format!("{t} viene incluido: cuando lo necesites, SPEI, referencias bancarias y CFDI están a un clic."),
        "agenda" if r.reservas == Some(true) => {
            format!("Elegimos {t} porque tus {quienes} reservan horario: el lugar se aparta solo cuando entra el pago CoDi.")
        }
        "cargos" if r.mensualidades == Some(true) => format!(
            "Elegimos {t} porque cobras mensualidades o a plazos: el día de corte llega un aviso CoDi al celular de cada {quien} y el pago se concilia solo."
        ),
        "mapa" => format!("Elegimos {t} porque vas a domicilio: cada visita queda en el mapa con su cobro CoDi."),
        "mesas" if r.mesas == Some(true) => format!("Elegimos {t} porque atiendes en mesas: cada mesa cobra con su propio QR CoDi y se libera al pagar."),
        "inventario" if r.insumos == Some(true) => {
            format!("Elegimos {t} porque lo que vendes gasta insumos: cada venta pagada descuenta su receta y te avisa del stock bajo.")
        }
        "egresos" if r.nomina == Some(true) => {
            format!("Elegimos {t} porque pagas nómina o proveedores: lo que entra por CoDi y lo que sale queda en un solo lugar.")
        }
        "clientes" if r.directorio == Some(true) => {
            format!("Elegimos {t} porque necesitas a tus {quienes} con RFC: sus comprobantes salen con los datos fiscales listos.")
        }
        "clientes" if clientes_por_cargos => {
            format!("Elegimos {t} porque cada cargo necesita a quién cobrarle: ahí viven tus {quienes} y su celular para el aviso CoDi.")
        }
        _ => por_giro(),
    }
}

/// Razón para la revelación: la del motor, o la de un plugin que la persona encendió a mano.
fn razon_final(g: &'static Giro, rec: &Recomendacion, id: &str) -> String {
    match rec.razon(id) {
        Some(r) => r.to_string(),
        None => {
            let d = modulo(g, id).map(|m| minuscula_inicial(m.descripcion)).unwrap_or_default();
            format!("Lo encendiste tú en la revisión: {d}.")
        }
    }
}

// ───────────────────────────── Validaciones ─────────────────────────────

pub fn usuario_valido(u: &str) -> bool {
    (3..=24).contains(&u.len()) && u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

fn slug(nombre: &str) -> String {
    let base: String = nombre
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if base.is_empty() { "negocio".to_string() } else { base.chars().take(40).collect::<String>().trim_end_matches('-').to_string() }
}

/// Ids elegidos (válidos en el catálogo) + base + conectores, en el orden del catálogo.
fn normalizar_plugins(elegidos: &[String]) -> Vec<&'static str> {
    CATALOGO.iter().map(|(m, _)| m.id).filter(|id| fijo(id) || elegidos.iter().any(|e| e == id)).collect()
}

fn ip(headers: &HeaderMap) -> String {
    headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()).unwrap_or("local").to_string()
}

fn origen_permitido(st: &AppState, headers: &HeaderMap) -> bool {
    match headers.get("origin").map(|v| v.to_str()) {
        None => true,
        Some(Ok(o)) => o == st.cfg.public_url || o.starts_with("http://localhost") || o.starts_with("http://127.0.0.1"),
        Some(Err(_)) => false,
    }
}

fn leer_cookie(headers: &HeaderMap, nombre: &str) -> Option<String> {
    headers.get_all(COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == nombre).then(|| v.to_string())
    })
}

// ───────────────────────────── Páginas y API ─────────────────────────────

#[derive(Serialize)]
struct PluginVista {
    id: &'static str,
    titulo: &'static str,
    icono: &'static str,
    descripcion: &'static str,
    categoria: &'static str,
    fijo: bool,
}

/// `GET /crear` — la experiencia guiada.
pub async fn pagina(State(st): State<AppState>) -> Result<Response, AppError> {
    let catalogo: Vec<PluginVista> = CATALOGO
        .iter()
        .map(|(m, c)| PluginVista { id: m.id, titulo: m.titulo, icono: m.icono, descripcion: m.descripcion, categoria: c, fijo: fijo(m.id) })
        .collect();
    web::render_publico(&st, "asistente.html", context! { catalogo => catalogo })
}

fn recomendacion_json(r: &Respuestas) -> serde_json::Value {
    let rec = recomendar(r);
    let g = rec.giro;
    let plugins: Vec<serde_json::Value> = CATALOGO
        .iter()
        .map(|(m, cat)| {
            let local = modulo(g, m.id).unwrap_or(m);
            json!({
                "id": m.id,
                "titulo": local.titulo,
                "icono": local.icono,
                "descripcion": local.descripcion,
                "categoria": cat,
                "fijo": fijo(m.id),
                "recomendado": rec.plugins.contains(&m.id),
                "razon": rec.razon(m.id).map(str::to_string).unwrap_or_else(|| local.descripcion.to_string()),
                "fijado": m.id == "conectores" && rec.conectores_fijo,
            })
        })
        .collect();
    json!({
        "ok": true,
        "giro": { "id": g.id, "nombre": g.nombre, "icono": g.icono, "color": g.color, "cliente": g.cliente, "clientes": g.clientes, "lema": g.lema },
        "plugins": plugins,
        "elegidos": rec.plugins,
        "canales": rec.canales,
    })
}

/// `POST /crear/recomendacion` — respuestas → sistema recomendado (sin efectos).
pub async fn recomendacion(State(st): State<AppState>, headers: HeaderMap, Json(r): Json<Respuestas>) -> Response {
    if !st.permitir(&format!("crear-rec:{}", ip(&headers)), 120, 600) {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "ok": false, "error": "Demasiadas consultas; espera un momento." }))).into_response();
    }
    Json(recomendacion_json(&r)).into_response()
}

#[derive(Debug, Deserialize)]
pub struct Solicitud {
    #[serde(flatten)]
    respuestas: Respuestas,
    /// Plugins elegidos en la revisión. Ausente = los recomendados.
    #[serde(default, deserialize_with = "lista")]
    plugins: Option<Vec<String>>,
    #[serde(default)]
    usuario: String,
    #[serde(default)]
    clave: String,
    /// "Generar una por mí".
    #[serde(default, deserialize_with = "si_no")]
    generar: Option<bool>,
    /// Campo trampa: invisible para personas.
    #[serde(default)]
    sitio_web: String,
}

#[derive(Debug)]
struct Falla {
    code: StatusCode,
    campo: &'static str,
    error: String,
}

fn falla(code: StatusCode, campo: &'static str, error: impl Into<String>) -> Falla {
    Falla { code, campo, error: error.into() }
}

struct Creado {
    org: String,
    usuario: String,
    cookies: [String; 2],
}

/// `POST /crear` — JSON (desde el asistente) o formulario.
pub async fn crear(State(st): State<AppState>, req: Request) -> Response {
    let headers = req.headers().clone();
    let es_json = headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|c| c.contains("json"));
    let sol = if es_json {
        Json::<Solicitud>::from_request(req, &st).await.map(|Json(s)| s).map_err(|e| e.body_text())
    } else {
        Form::<Solicitud>::from_request(req, &st).await.map(|Form(s)| s).map_err(|e| e.body_text())
    };
    let resultado = match sol {
        Ok(s) => procesar(&st, &headers, s).await,
        Err(e) => Err(falla(StatusCode::BAD_REQUEST, "", format!("No entendimos las respuestas: {e}"))),
    };
    match resultado {
        Ok(c) => {
            let url = format!("/crear/listo/{}", c.org);
            let [a, b] = c.cookies;
            let galletas = AppendHeaders([(SET_COOKIE, a), (SET_COOKIE, b)]);
            if es_json {
                (galletas, Json(json!({ "ok": true, "url": url, "org": c.org, "usuario": c.usuario }))).into_response()
            } else {
                (galletas, Redirect::to(&url)).into_response()
            }
        }
        Err(f) if es_json => (f.code, Json(json!({ "ok": false, "error": f.error, "campo": f.campo }))).into_response(),
        Err(f) if f.code == StatusCode::FORBIDDEN => AppError::Prohibido.into_response(),
        Err(f) => {
            let mut r = AppError::Solicitud(f.error).into_response();
            *r.status_mut() = f.code;
            r
        }
    }
}

async fn procesar(st: &AppState, headers: &HeaderMap, s: Solicitud) -> Result<Creado, Falla> {
    use StatusCode as C;
    if !origen_permitido(st, headers) {
        return Err(falla(C::FORBIDDEN, "", "Origen no permitido"));
    }
    if !s.sitio_web.trim().is_empty() {
        return Err(falla(C::BAD_REQUEST, "", "Solicitud rechazada"));
    }
    let mut r = s.respuestas;
    r.nombre = r.nombre.trim().to_string();
    if r.nombre.is_empty() || r.nombre.chars().count() > 80 {
        return Err(falla(C::BAD_REQUEST, "nombre", "Escribe el nombre de tu negocio (máximo 80 letras)."));
    }
    if !(r.giro == "otro" || giros::GIROS.iter().any(|g| g.id == r.giro)) {
        return Err(falla(C::BAD_REQUEST, "giro", "Elige a qué se dedica tu negocio."));
    }
    let usuario = s.usuario.trim().to_lowercase();
    if !usuario_valido(&usuario) {
        return Err(falla(C::BAD_REQUEST, "usuario", "El usuario debe tener de 3 a 24 caracteres: letras minúsculas, números, punto, guion o guion bajo."));
    }
    if usuario == "admin" || usuario == st.cfg.demo_usuario.to_lowercase() {
        return Err(falla(C::BAD_REQUEST, "usuario", "Ese usuario está reservado; prueba otro."));
    }
    let clave = if s.generar == Some(true) {
        let pref: String = usuario.chars().filter(char::is_ascii_alphanumeric).take(8).collect();
        auth::clave_nueva(if pref.is_empty() { "mistique" } else { &pref })
    } else {
        let n = s.clave.chars().count();
        if n < 8 {
            return Err(falla(C::BAD_REQUEST, "clave", "La clave debe tener al menos 8 caracteres (o deja que la generemos por ti)."));
        }
        if n > 128 {
            return Err(falla(C::BAD_REQUEST, "clave", "La clave es demasiado larga."));
        }
        s.clave
    };
    let ip = ip(headers);
    if !st.permitir(&format!("crear-intento:{ip}"), 40, 3600) {
        return Err(falla(C::TOO_MANY_REQUESTS, "", "Demasiados intentos; espera un rato."));
    }
    let ocupado = |e: sqlx::Error| falla(C::INTERNAL_SERVER_ERROR, "", format!("No se pudo crear: {e}"));
    let existe: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM usuarios WHERE usuario = ?").bind(&usuario).fetch_one(&st.db).await.map_err(ocupado)?;
    if existe > 0 {
        return Err(falla(C::BAD_REQUEST, "usuario", "Ese usuario ya existe; prueba otro."));
    }
    if !st.permitir(&format!("crear:{ip}"), CREACIONES_POR_HORA, 3600) {
        return Err(falla(C::TOO_MANY_REQUESTS, "", "Ya se crearon varios Mistique desde aquí; intenta de nuevo en una hora."));
    }

    let rec = recomendar(&r);
    let g = rec.giro;
    let plugins = match &s.plugins {
        Some(elegidos) => normalizar_plugins(elegidos),
        None => rec.plugins.clone(),
    };
    let perfil = serde_json::to_string(&r).unwrap_or_else(|_| "{}".into());

    // Negocio + usuario en una transacción; el catálogo después (usa el pool).
    let interno = |e: sqlx::Error| falla(C::INTERNAL_SERVER_ERROR, "", format!("No se pudo crear: {e}"));
    let mut tx = st.db.begin().await.map_err(interno)?;
    let base = slug(&r.nombre);
    let mut id = base.clone();
    let mut n = 2;
    while sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM orgs WHERE id = ?").bind(&id).fetch_one(&mut *tx).await.map_err(interno)? > 0 {
        id = format!("{base}-{n}");
        n += 1;
    }
    sqlx::query("INSERT INTO orgs (id, nombre, giro, color, modo_demo, creado, plugins, perfil) VALUES (?, ?, ?, ?, 1, ?, ?, ?)")
        .bind(&id)
        .bind(&r.nombre)
        .bind(g.id)
        .bind(g.color)
        .bind(util::ahora_iso())
        .bind(plugins.join(","))
        .bind(&perfil)
        .execute(&mut *tx)
        .await
        .map_err(interno)?;
    let alta = sqlx::query("INSERT INTO usuarios (usuario, clave_hash, clave_demo, org_id, nombre, rol) VALUES (?, ?, ?, ?, ?, 'dueno')")
        .bind(&usuario)
        .bind(auth::hash_clave(&clave))
        .bind(&clave)
        .bind(&id)
        .bind(format!("Dueño de {}", r.nombre))
        .execute(&mut *tx)
        .await;
    if let Err(e) = alta {
        let _ = tx.rollback().await;
        return Err(if e.to_string().contains("UNIQUE") {
            falla(C::BAD_REQUEST, "usuario", "Ese usuario ya existe; prueba otro.")
        } else {
            interno(e)
        });
    }
    tx.commit().await.map_err(interno)?;
    crate::demo::catalogo_base(&st.db, &id, g.id).await.map_err(|e| falla(C::INTERNAL_SERVER_ERROR, "", format!("Catálogo: {e:#}")))?;
    let titulos: Vec<&str> = plugins.iter().filter(|p| !BASE.contains(p)).map(|p| titulo(g, p)).collect();
    st.bitacora(&id, "sistema", &format!("✨ Mistique tomó tu forma: {} · {}", g.nombre, titulos.join(" · ")), None, None).await;

    let valor = auth::emitir_org(&st.cfg.session_secret, "dueno", Some(&id), chrono::Utc::now().timestamp());
    let secure = if st.cfg.cookie_secure { "; Secure" } else { "" };
    Ok(Creado {
        cookies: [
            format!("{COOKIE_SESION}={valor}; Path=/; HttpOnly; SameSite=Lax; Max-Age={DURACION_SEG}{secure}"),
            format!("{COOKIE_RECIEN}={id}; Path=/crear/listo; HttpOnly; SameSite=Lax; Max-Age=900{secure}"),
        ],
        org: id,
        usuario,
    })
}

#[derive(Serialize)]
struct PiezaVista {
    id: &'static str,
    titulo: &'static str,
    icono: &'static str,
    descripcion: &'static str,
    razon: String,
    base: bool,
    fijado: bool,
}

/// `GET /crear/listo/{org}` — la revelación (sólo el dueño de esa empresa, o jurado/admin).
pub async fn listo(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, headers: HeaderMap) -> Result<Response, AppError> {
    let propio = s.org.as_deref() == Some(org.as_str()) || (s.org.is_none() && matches!(s.rol.as_str(), "jurado" | "admin"));
    if !propio {
        return Err(AppError::Prohibido);
    }
    let o = web::org(&st, &org).await?;
    let g = o.giro();
    let mut r: Respuestas = serde_json::from_str(&o.perfil).unwrap_or_default();
    if r.giro != "otro" {
        r.giro = g.id.to_string();
    }
    let rec = recomendar(&r);
    let piezas: Vec<PiezaVista> = o
        .modulos()
        .iter()
        .map(|m| PiezaVista {
            id: m.id,
            titulo: m.titulo,
            icono: m.icono,
            descripcion: m.descripcion,
            razon: razon_final(g, &rec, m.id),
            base: BASE.contains(&m.id),
            fijado: m.id == "conectores" && rec.conectores_fijo,
        })
        .collect();
    let cuenta: Option<(String, String)> =
        sqlx::query_as("SELECT usuario, clave_demo FROM usuarios WHERE org_id = ? ORDER BY id LIMIT 1").bind(&o.id).fetch_optional(&st.db).await?;
    let recien = leer_cookie(&headers, COOKIE_RECIEN).is_some_and(|v| v == o.id);
    let (usuario, clave) = match cuenta {
        Some((u, c)) => (Some(u), recien.then_some(c)),
        None => (None, None),
    };
    let canales: Vec<&str> = rec.canales.clone();
    let mut resp = web::render_publico(
        &st,
        "asistente_listo.html",
        context! {
            org => &o,
            giro => g,
            piezas => piezas,
            usuario => usuario,
            clave => clave,
            canales => canales,
            entrar => format!("/o/{}?nuevo=1", o.id),
        },
    )?;
    if recien {
        let secure = if st.cfg.cookie_secure { "; Secure" } else { "" };
        if let Ok(v) = HeaderValue::from_str(&format!("{COOKIE_RECIEN}=; Path=/crear/listo; HttpOnly; SameSite=Lax; Max-Age=0{secure}")) {
            resp.headers_mut().append(SET_COOKIE, v);
        }
    }
    resp.headers_mut().insert("cache-control", HeaderValue::from_static("no-store"));
    Ok(resp)
}

// ───────────────────────────── Pruebas ─────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request as Peticion;
    use tower::ServiceExt;

    fn persona(giro: &str) -> Respuestas {
        Respuestas { nombre: "Prueba".into(), giro: giro.into(), ..Default::default() }
    }

    #[test]
    fn plomeria_a_domicilio_tiene_mapa_agenda_y_cargos() {
        let r = Respuestas {
            reservas: Some(true),
            mensualidades: Some(true),
            domicilio: Some(true),
            mesas: Some(false),
            insumos: Some(false),
            nomina: Some(false),
            directorio: Some(false),
            cobro: "distancia".into(),
            ..persona("servicios")
        };
        let rec = recomendar(&r);
        assert_eq!(rec.giro.id, "servicios");
        assert_eq!(rec.opcionales(), vec!["mapa", "agenda", "cargos"]);
        assert_eq!(rec.canales, vec!["pn", "link"]);
        assert!(rec.razon("mapa").unwrap().contains("vas a domicilio"));
        assert!(rec.razon("caja").unwrap().contains("a distancia"));
    }

    #[test]
    fn escuela_cobra_colegiaturas_agenda_clases_y_paga_nomina() {
        let r = Respuestas {
            reservas: Some(true),
            mensualidades: Some(true),
            domicilio: Some(false),
            insumos: Some(false),
            nomina: Some(true),
            ..persona("escuela")
        };
        let rec = recomendar(&r);
        let o = rec.opcionales();
        assert!(o.contains(&"cargos") && o.contains(&"agenda") && o.contains(&"egresos"), "{o:?}");
        assert!(!o.contains(&"mesas") && !o.contains(&"mapa") && !o.contains(&"inventario"));
        assert!(o.contains(&"clientes"), "el directorio de alumnos es parte de la forma escuela");
        let c = rec.razon("cargos").unwrap();
        assert!(c.contains("Colegiaturas") && c.contains("alumno"), "usa el vocabulario del giro: {c}");
    }

    #[test]
    fn taqueria_tiene_mesas_e_inventario() {
        let r = Respuestas {
            reservas: Some(false),
            mensualidades: Some(false),
            domicilio: Some(false),
            mesas: Some(true),
            insumos: Some(true),
            nomina: Some(false),
            directorio: Some(false),
            cobro: "mostrador".into(),
            ..persona("restaurante")
        };
        let rec = recomendar(&r);
        assert_eq!(rec.opcionales(), vec!["mesas", "inventario"]);
        assert_eq!(rec.canales, vec!["qr"]);
        assert!(rec.razon("mesas").unwrap().contains("atiendes en mesas"));
    }

    #[test]
    fn dentista_solo_tiene_agenda_y_nada_mas() {
        let r = Respuestas {
            reservas: Some(true),
            mensualidades: Some(false),
            domicilio: Some(false),
            insumos: Some(false),
            nomina: Some(false),
            directorio: Some(false),
            rieles: Some(false),
            tamano: "solo".into(),
            ..persona("hospital")
        };
        let rec = recomendar(&r);
        assert_eq!(rec.opcionales(), vec!["agenda"]);
        assert!(rec.razon("agenda").unwrap().contains("pacientes"));
        assert!(!rec.conectores_fijo);
        // La base y los conectores siempre van.
        for b in ["tablero", "caja", "facturas", "conectores"] {
            assert!(rec.plugins.contains(&b), "{b}");
        }
    }

    #[test]
    fn gimnasio_sin_respuestas_toma_su_forma_tipica() {
        let rec = recomendar(&persona("gimnasio"));
        let o = rec.opcionales();
        assert_eq!(o, vec!["agenda", "cargos", "clientes"]);
        assert!(rec.razon("cargos").unwrap().contains("Gimnasio"));
        assert_eq!(rec.canales, vec!["qr", "pn", "link"]);
    }

    #[test]
    fn otro_giro_con_rieles_y_cargos_sin_directorio() {
        let r = Respuestas { domicilio: Some(true), mensualidades: Some(true), rieles: Some(true), ..persona("otro") };
        let rec = recomendar(&r);
        assert_eq!(rec.giro.id, "servicios");
        assert!(rec.conectores_fijo && rec.razon("conectores").unwrap().contains("otros rieles"));
        assert!(rec.plugins.contains(&"mapa") && rec.plugins.contains(&"clientes"));
        // Restaurante con cargos y sin opinión del directorio: se lo damos (no lo trae su forma).
        let r = Respuestas { mensualidades: Some(true), ..persona("restaurante") };
        let rec = recomendar(&r);
        assert!(rec.razon("clientes").unwrap().contains("cada cargo"));
    }

    #[test]
    fn todo_plugin_existe_y_tiene_razon() {
        for giro in ["hospital", "escuela", "restaurante", "gimnasio", "servicios", "otro"] {
            for todo in [Some(true), Some(false), None] {
                let r = Respuestas {
                    reservas: todo,
                    mensualidades: todo,
                    domicilio: todo,
                    mesas: todo,
                    insumos: todo,
                    nomina: todo,
                    directorio: todo,
                    rieles: todo,
                    ..persona(giro)
                };
                let rec = recomendar(&r);
                for p in &rec.plugins {
                    assert!(giros::plugin(p).is_some(), "{p} no está en el catálogo");
                    assert!(rec.razon(p).is_some_and(|t| t.len() > 20), "{giro}/{p} sin razón");
                }
                assert_eq!(rec.razones.len(), rec.plugins.len());
            }
        }
    }

    #[test]
    fn validaciones_y_deserializacion() {
        assert!(usuario_valido("taqueria.el-guero_2"));
        assert!(!usuario_valido("ab") && !usuario_valido("Mayus") && !usuario_valido("con espacio") && !usuario_valido(&"x".repeat(25)));
        assert_eq!(slug("Clínica Dental Sonrisa!"), "clinica-dental-sonrisa");
        assert_eq!(slug("¡¡!!"), "negocio");
        assert_eq!(normalizar_plugins(&["mapa".into(), "inventado".into()]), vec!["tablero", "mapa", "caja", "conectores", "facturas"]);
        let r: Respuestas = serde_json::from_str(r#"{"giro":"hospital","reservas":"si","mesas":null,"nomina":false}"#).unwrap();
        assert_eq!((r.reservas, r.mesas, r.nomina, r.domicilio), (Some(true), None, Some(false), None));
        let s: Solicitud = serde_json::from_str(r#"{"nombre":"A","giro":"otro","domicilio":true,"plugins":["mapa"],"usuario":"x"}"#).unwrap();
        assert_eq!(s.respuestas.domicilio, Some(true));
        assert_eq!(s.plugins.as_deref(), Some(&["mapa".to_string()][..]));
    }

    // ─── HTTP ───

    async fn post_json(st: &AppState, cuerpo: serde_json::Value, origen: Option<&str>) -> (StatusCode, Vec<String>, serde_json::Value) {
        let mut req = Peticion::post("/crear").header("content-type", "application/json");
        if let Some(o) = origen {
            req = req.header("origin", o);
        }
        let r = crate::app(st.clone()).oneshot(req.body(Body::from(cuerpo.to_string())).unwrap()).await.unwrap();
        let s = r.status();
        let cookies = r.headers().get_all("set-cookie").iter().map(|v| v.to_str().unwrap().split(';').next().unwrap().to_string()).collect();
        let b = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (s, cookies, serde_json::from_slice(&b).unwrap_or(json!({})))
    }

    async fn get(st: &AppState, url: &str, cookie: &str) -> (StatusCode, HeaderMap, String) {
        let r = crate::app(st.clone()).oneshot(Peticion::get(url).header("cookie", cookie).body(Body::empty()).unwrap()).await.unwrap();
        let s = r.status();
        let h = r.headers().clone();
        let b = axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap();
        (s, h, String::from_utf8_lossy(&b).to_string())
    }

    fn plomeria() -> serde_json::Value {
        json!({
            "nombre": "Plomería Express", "giro": "servicios",
            "reservas": true, "mensualidades": false, "domicilio": true, "mesas": false, "insumos": false,
            "nomina": false, "directorio": false, "cobro": "distancia", "tamano": "solo", "rieles": true,
            "plugins": ["mapa", "agenda"],
            "usuario": "plomeria", "clave": "una-clave-larga", "sitio_web": ""
        })
    }

    #[tokio::test]
    async fn crear_negocio_con_plugins_exactos_login_y_sesion_acotada() {
        let st = crate::pruebas::estado().await;
        let (s, cookies, v) = post_json(&st, plomeria(), Some("http://localhost:8080")).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["url"], "/crear/listo/plomeria-express");
        let (plugins, giro, modo_demo, perfil): (String, String, i64, String) =
            sqlx::query_as("SELECT plugins, giro, modo_demo, perfil FROM orgs WHERE id = 'plomeria-express'").fetch_one(&st.db).await.unwrap();
        assert_eq!(plugins, "tablero,mapa,agenda,caja,conectores,facturas");
        assert_eq!((giro.as_str(), modo_demo), ("servicios", 1));
        assert!(perfil.contains("\"domicilio\":true") && perfil.contains("\"cobro\":\"distancia\""));
        let (hash, demo, org): (String, String, String) =
            sqlx::query_as("SELECT clave_hash, clave_demo, org_id FROM usuarios WHERE usuario = 'plomeria'").fetch_one(&st.db).await.unwrap();
        assert!(auth::verificar_clave("una-clave-larga", &hash));
        assert_eq!((demo.as_str(), org.as_str()), ("una-clave-larga", "plomeria-express"));
        let servicios: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM servicios WHERE org_id = 'plomeria-express'").fetch_one(&st.db).await.unwrap();
        assert!(servicios > 0, "catálogo base sembrado");
        let bit: String = sqlx::query_scalar("SELECT mensaje FROM bitacora WHERE org_id = 'plomeria-express'").fetch_one(&st.db).await.unwrap();
        assert!(bit.starts_with("✨ Mistique tomó tu forma") && bit.contains("Mapa de solicitudes"));

        // El login funciona con la clave elegida.
        let r = crate::app(st.clone())
            .oneshot(
                Peticion::post("/entrar")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("usuario=plomeria&clave=una-clave-larga"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.headers().get("location").unwrap(), "/o/plomeria-express");

        // La sesión emitida queda acotada a su negocio.
        let galleta = cookies.join("; ");
        assert!(galleta.contains("mistique_sesion=") && galleta.contains("mistique_recien=plomeria-express"));
        assert_eq!(get(&st, "/o/plomeria-express", &galleta).await.0, StatusCode::OK);
        assert_eq!(get(&st, "/o/plomeria-express/mesas", &galleta).await.0, StatusCode::NOT_FOUND);
        assert_eq!(get(&st, "/o/hospital-valle-alto", &galleta).await.0, StatusCode::FORBIDDEN);
        assert_eq!(get(&st, "/crear/listo/hospital-valle-alto", &galleta).await.0, StatusCode::FORBIDDEN);

        // Revelación: la clave se muestra una sola vez.
        let (s, h, b) = get(&st, "/crear/listo/plomeria-express", &galleta).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert!(b.contains("una-clave-larga") && b.contains("plomeria") && b.contains("Mapa de solicitudes"));
        assert!(b.contains("vas a domicilio") && b.contains("plomeria-express?nuevo=1"));
        assert!(h.get_all("set-cookie").iter().any(|c| c.to_str().unwrap().starts_with("mistique_recien=;")));
        let solo_sesion = cookies.iter().find(|c| c.starts_with("mistique_sesion=")).unwrap();
        let (s, _, b) = get(&st, "/crear/listo/plomeria-express", solo_sesion).await;
        assert_eq!(s, StatusCode::OK);
        assert!(!b.contains("una-clave-larga"), "la clave no se vuelve a mostrar");
    }

    #[tokio::test]
    async fn crear_con_clave_generada_usa_la_recomendacion() {
        let st = crate::pruebas::estado().await;
        let cuerpo = json!({
            "nombre": "Taquería El Güero", "giro": "restaurante", "reservas": false, "mensualidades": false,
            "domicilio": false, "mesas": true, "insumos": true, "nomina": false, "directorio": false,
            "cobro": "mostrador", "usuario": "Taqueria.El-Guero", "generar": true
        });
        let (s, _, v) = post_json(&st, cuerpo, None).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["org"], "taqueria-el-guero");
        let plugins: String = sqlx::query_scalar("SELECT plugins FROM orgs WHERE id = 'taqueria-el-guero'").fetch_one(&st.db).await.unwrap();
        assert_eq!(plugins, "tablero,mesas,inventario,caja,conectores,facturas");
        let (hash, demo): (String, String) =
            sqlx::query_as("SELECT clave_hash, clave_demo FROM usuarios WHERE usuario = 'taqueria.el-guero'").fetch_one(&st.db).await.unwrap();
        assert!(demo.starts_with("taqueria-") && auth::verificar_clave(&demo, &hash));
    }

    #[tokio::test]
    async fn rechaza_usuario_duplicado_invalido_reservado_y_clave_corta() {
        let st = crate::pruebas::estado().await;
        let antes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orgs").fetch_one(&st.db).await.unwrap();
        for (usuario, clave, campo) in [
            ("colegio", "una-clave-larga", "usuario"),
            ("Ab", "una-clave-larga", "usuario"),
            ("con espacio", "una-clave-larga", "usuario"),
            ("admin", "una-clave-larga", "usuario"),
            ("jurado", "una-clave-larga", "usuario"),
            ("nuevo-usuario", "corta", "clave"),
        ] {
            let mut c = plomeria();
            c["usuario"] = json!(usuario);
            c["clave"] = json!(clave);
            let (s, _, v) = post_json(&st, c, None).await;
            assert_eq!(s, StatusCode::BAD_REQUEST, "{usuario}: {v}");
            assert_eq!(v["campo"], campo, "{usuario}");
            assert!(!v["error"].as_str().unwrap().is_empty());
        }
        let mut c = plomeria();
        c["sitio_web"] = json!("http://spam.example");
        assert_eq!(post_json(&st, c, None).await.0, StatusCode::BAD_REQUEST, "campo trampa");
        assert_eq!(post_json(&st, plomeria(), Some("https://malicioso.example")).await.0, StatusCode::FORBIDDEN);
        let mut c = plomeria();
        c["giro"] = json!("nave-espacial");
        assert_eq!(post_json(&st, c, None).await.2["campo"], "giro");
        let despues: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orgs").fetch_one(&st.db).await.unwrap();
        assert_eq!(antes, despues, "nada se creó");
    }

    #[tokio::test]
    async fn formulario_y_limite_por_ip() {
        let st = crate::pruebas::estado().await;
        for i in 0..CREACIONES_POR_HORA {
            let r = crate::app(st.clone())
                .oneshot(
                    Peticion::post("/crear")
                        .header("content-type", "application/x-www-form-urlencoded")
                        .header("cf-connecting-ip", "203.0.113.7")
                        .body(Body::from(format!("nombre=Gym+Uno&giro=gimnasio&reservas=si&mensualidades=on&plugins=agenda,cargos&usuario=gymuno{i}&generar=on")))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(r.status(), StatusCode::SEE_OTHER);
            let destino = r.headers().get("location").unwrap().to_str().unwrap();
            assert!(destino.starts_with("/crear/listo/gym-uno"), "{destino}");
            assert!(r.headers().get("set-cookie").is_some());
        }
        let plugins: String = sqlx::query_scalar("SELECT plugins FROM orgs WHERE id = 'gym-uno'").fetch_one(&st.db).await.unwrap();
        assert_eq!(plugins, "tablero,agenda,cargos,caja,conectores,facturas");
        let r = crate::app(st.clone())
            .oneshot(
                Peticion::post("/crear")
                    .header("content-type", "application/json")
                    .header("cf-connecting-ip", "203.0.113.7")
                    .body(Body::from(json!({"nombre": "Otro", "giro": "otro", "usuario": "otro-mas", "generar": true}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn pagina_publica_y_recomendacion_json() {
        let st = crate::pruebas::estado().await;
        let (s, _, b) = get(&st, "/crear", "").await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert!(b.contains("Crea tu Mistique") && b.contains("/static/asistente.js"));
        let r = crate::app(st.clone())
            .oneshot(
                Peticion::post("/crear/recomendacion")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"giro": "hospital", "reservas": true, "mensualidades": false, "nomina": false, "directorio": false}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let v: serde_json::Value = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap()).unwrap();
        assert_eq!(v["giro"]["id"], "hospital");
        let agenda = v["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "agenda").unwrap();
        assert_eq!(agenda["titulo"], "Agenda de citas");
        assert_eq!(agenda["recomendado"], true);
        let mesas = v["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "mesas").unwrap();
        assert_eq!(mesas["recomendado"], false);
        // Sin sesión, la revelación pide entrar.
        assert_eq!(get(&st, "/crear/listo/hospital-valle-alto", "").await.0, StatusCode::SEE_OTHER);
    }
}
