//! Cara pública de Mistique:
//! - `GET /` para visitantes sin sesión: la presentación (con sesión sigue siendo `rutas::inicio`).
//! - PWA: `GET /sw.js` (service worker con alcance `/`), `GET /manifest.webmanifest` y la página
//!   `GET /sin-conexion` que el service worker guarda para cuando no hay red.
//! - `GET /descargas`: binarios de escritorio encontrados en `DESCARGAS_DIR`, con tamaño y SHA-256;
//!   `GET /descargas/{archivo}` sirve sólo archivos que estén en esa carpeta (sin rutas relativas).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use axum::Router;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use minijinja::context;
use serde::Serialize;

use crate::auth::Sesion;
use crate::giros;
use crate::modulos::conectores;
use crate::state::AppState;
use crate::web::{self, AppError};

/// Cabecera con la que el servidor marca páginas públicas que el service worker puede guardar
/// para verse sin conexión (nunca páginas con datos de un negocio).
const CABECERA_PUBLICA: &str = "x-mistique-publico";

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/sw.js", get(service_worker))
        .route("/manifest.webmanifest", get(manifiesto))
        .route("/sin-conexion", get(sin_conexion))
        .route("/privacidad", get(privacidad))
        .route("/descargas", get(descargas))
        .route("/descargas/{archivo}", get(descargar))
}

fn publica(mut r: Response) -> Response {
    r.headers_mut().insert(CABECERA_PUBLICA, HeaderValue::from_static("1"));
    r
}

/// `GET /` — con sesión: el selector de negocios de siempre; sin sesión: la presentación.
pub async fn raiz(State(st): State<AppState>, req: Request) -> Response {
    let (mut parts, _) = req.into_parts();
    match Sesion::from_request_parts(&mut parts, &st).await {
        Ok(s) => crate::rutas::inicio(State(st), s).await.into_response(),
        Err(_) => match presentacion(&st) {
            Ok(r) => publica(r),
            Err(e) => e.into_response(),
        },
    }
}

#[derive(Serialize)]
struct PluginVista {
    titulo: &'static str,
    icono: &'static str,
    descripcion: &'static str,
    categoria: &'static str,
}

#[derive(Serialize)]
struct ConectorVista {
    id: &'static str,
    nombre: &'static str,
    que_es: &'static str,
    fuente: Option<(&'static str, &'static str)>,
}

/// Video (720p, para la web) y su portada, servidos desde `/medios`.
const VIDEO: &str = "mistique.mp4";
const VIDEO_PORTADA: &str = "mistique-portada.webp";

/// Conectores que se presentan en la portada (los datos viven en `modulos::conectores`).
const CONECTORES_PORTADA: &[&str] = &["clabe", "cep", "rep", "spei", "referencias", "layout-spei"];

fn presentacion(st: &AppState) -> Result<Response, AppError> {
    let plugins: Vec<PluginVista> = giros::CATALOGO
        .iter()
        .map(|(m, c)| PluginVista { titulo: m.titulo, icono: m.icono, descripcion: m.descripcion, categoria: c })
        .collect();
    let conectores: Vec<ConectorVista> = CONECTORES_PORTADA
        .iter()
        .filter_map(|id| conectores::CATALOGO.iter().find(|c| c.id == *id))
        .map(|c| ConectorVista { id: c.id, nombre: c.nombre, que_es: c.que_es, fuente: c.fuentes.first().copied() })
        .collect();
    // Ejemplo honesto de comisión: estimador de tarjeta (tarifa pública típica en México) sobre $500.
    let venta_c: i64 = 50_000;
    let est = mistique_facturacion::comisiones::estimate(crate::util::decimal(venta_c), false);
    let tasas = mistique_facturacion::comisiones::rates();
    let a_centavos = |d: rust_decimal::Decimal| -> i64 { (d * rust_decimal::Decimal::ONE_HUNDRED).round().try_into().unwrap_or(0) };
    let ejemplo = context! {
        venta_c,
        comision_c => a_centavos(est.total),
        pct_efectivo => est.pct.to_string(),
        pct_base => (tasas.pct * rust_decimal::Decimal::ONE_HUNDRED).normalize().to_string(),
        fijo_c => a_centavos(tasas.fixed_mxn),
    };
    web::render_publico(
        st,
        "presentacion.html",
        context! {
            plugins, conectores, total_conectores => conectores::CATALOGO.len(), ejemplo,
            // El video sólo aparece si ya se copió a `MEDIOS_DIR`.
            video => st.cfg.medios_dir.join(VIDEO).is_file(),
            video_portada => st.cfg.medios_dir.join(VIDEO_PORTADA).is_file(),
        },
    )
}

/// Versión de los estáticos (la misma `v` de las plantillas): nombra la caché del service worker.
fn version(st: &AppState) -> String {
    st.tpl.render_str("{{ v }}", ()).unwrap_or_else(|_| "0".into())
}

/// `GET /sw.js` — se sirve en la raíz para que su alcance sea todo el sitio.
async fn service_worker(State(st): State<AppState>) -> Response {
    let Some(bytes) = crate::activos::leer_estatico(&st.cfg.assets_dir, "sw.js") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let js = String::from_utf8_lossy(&bytes).replace("__VERSION__", &version(&st));
    (
        [
            (header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::HeaderName::from_static("service-worker-allowed"), "/"),
        ],
        js,
    )
        .into_response()
}

/// `GET /manifest.webmanifest` — el archivo de `static/`, con el tipo correcto en cualquier modo.
async fn manifiesto(State(st): State<AppState>) -> Response {
    match crate::activos::leer_estatico(&st.cfg.assets_dir, "manifest.webmanifest") {
        Some(b) => ([(header::CONTENT_TYPE, "application/manifest+json"), (header::CACHE_CONTROL, "public, max-age=3600")], b.into_owned()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `GET /sin-conexion` — la página que el service worker muestra cuando no hay red.
async fn sin_conexion(State(st): State<AppState>) -> Response {
    match web::render_publico(&st, "presentacion_sin_conexion.html", context! {}) {
        Ok(r) => publica(r),
        Err(e) => e.into_response(),
    }
}

// ---------------------------------------------------------------------------------------------
// Descargas
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Plataforma {
    pub id: &'static str,
    pub archivo: &'static str,
    pub nombre: &'static str,
    pub detalle: &'static str,
    pub icono: &'static str,
}

/// Binarios que produce la compilación de escritorio (ver `Dockerfile`/scripts de escritorio).
pub const PLATAFORMAS: &[Plataforma] = &[
    Plataforma { id: "windows", archivo: "mistique-windows-x64.exe", nombre: "Windows", detalle: "Windows 10 y 11 · x64", icono: "⊞" },
    Plataforma { id: "linux", archivo: "mistique-linux-x64", nombre: "Linux", detalle: "PC o servidor · x86_64", icono: "🐧" },
    Plataforma { id: "arm", archivo: "mistique-linux-arm64", nombre: "Raspberry Pi y ARM", detalle: "Raspberry Pi 4/5 con sistema de 64 bits · aarch64", icono: "◫" },
];

#[derive(Debug, Clone, Serialize)]
pub struct Archivo {
    pub nombre: String,
    pub bytes: u64,
    pub tam: String,
    pub sha256: String,
}

/// SHA-256 ya calculados: ruta → (tamaño, fecha de modificación, hash). Se recalcula si cambia.
type Huella = (u64, Option<SystemTime>, String);
static HASHES: LazyLock<Mutex<HashMap<PathBuf, Huella>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn sha256_archivo(p: &Path) -> std::io::Result<String> {
    use sha2::Digest;
    use std::io::Read;
    let mut f = std::fs::File::open(p)?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn sha256_cacheado(p: &Path, bytes: u64, mod_: Option<SystemTime>) -> String {
    if let Some((b, m, h)) = HASHES.lock().unwrap_or_else(|e| e.into_inner()).get(p)
        && *b == bytes
        && *m == mod_
    {
        return h.clone();
    }
    let h = sha256_archivo(p).unwrap_or_default();
    if !h.is_empty() {
        HASHES.lock().unwrap_or_else(|e| e.into_inner()).insert(p.to_path_buf(), (bytes, mod_, h.clone()));
    }
    h
}

pub fn tam_legible(b: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / MB)
    } else if b >= 1024 {
        format!("{:.0} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}

/// Un nombre de archivo simple: sin separadores, sin `..`, sin ocultos.
fn nombre_simple(n: &str) -> bool {
    !n.is_empty() && !n.starts_with('.') && !n.contains(['/', '\\', ':', '\0']) && n != ".."
}

/// Archivos descargables de la carpeta (sólo archivos regulares de primer nivel).
fn listar(dir: &Path) -> Vec<Archivo> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<Archivo> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let nombre = e.file_name().into_string().ok()?;
            if !nombre_simple(&nombre) || nombre.ends_with(".sha256") || nombre.ends_with(".part") {
                return None;
            }
            // `symlink_metadata`: un enlace simbólico no cuenta (no se sale de la carpeta).
            let md = std::fs::symlink_metadata(e.path()).ok()?;
            if !md.is_file() {
                return None;
            }
            let bytes = md.len();
            Some(Archivo { sha256: sha256_cacheado(&e.path(), bytes, md.modified().ok()), tam: tam_legible(bytes), bytes, nombre })
        })
        .collect();
    v.sort_by(|a, b| a.nombre.cmp(&b.nombre));
    v
}

#[derive(Serialize)]
struct PlataformaVista {
    #[serde(flatten)]
    p: Plataforma,
    archivo_info: Option<Archivo>,
}

/// Dirección para abrir este Mistique desde otro dispositivo (celular, tableta) o `None` si sólo
/// escucha en este equipo (modo local sin `--red`).
fn direccion_compartible(st: &AppState, headers: &HeaderMap) -> Option<String> {
    if let Some(l) = crate::escritorio::activo() {
        return match (l.red, l.ip_red) {
            (true, Some(ip)) => Some(format!("http://{ip}:{}", l.puerto)),
            _ => None,
        };
    }
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    let publica_host = st.cfg.public_url.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("");
    let local = host.is_empty() || host.starts_with("localhost") || host.starts_with("127.") || host.starts_with("[::1]");
    if local || host == publica_host || !host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c)) {
        Some(st.cfg.public_url.clone())
    } else {
        Some(format!("http://{host}"))
    }
}

/// `GET /privacidad` — aviso de privacidad integral (público, sin sesión).
async fn privacidad(State(st): State<AppState>) -> Response {
    match web::render_publico(&st, "privacidad.html", context! {}) {
        Ok(r) => publica(r),
        Err(e) => e.into_response(),
    }
}

/// `GET /descargas`
async fn descargas(State(st): State<AppState>, headers: HeaderMap) -> Response {
    let dir = st.cfg.descargas_dir.clone();
    let archivos = tokio::task::spawn_blocking(move || listar(&dir)).await.unwrap_or_default();
    let plataformas: Vec<PlataformaVista> =
        PLATAFORMAS.iter().map(|p| PlataformaVista { p: *p, archivo_info: archivos.iter().find(|a| a.nombre == p.archivo).cloned() }).collect();
    let otros: Vec<&Archivo> = archivos.iter().filter(|a| !PLATAFORMAS.iter().any(|p| p.archivo == a.nombre)).collect();
    let direccion = direccion_compartible(&st, &headers);
    let qr = direccion.as_deref().map(|d| minijinja::Value::from_safe_string(crate::util::qr_svg(d)));
    let modo_local = crate::escritorio::activo().is_some();
    let r = web::render_publico(&st, "descargas.html", context! { plataformas, otros, direccion, qr, modo_local, public_url => &st.cfg.public_url });
    match r {
        Ok(r) => publica(r),
        Err(e) => e.into_response(),
    }
}

/// `GET /descargas/{archivo}` — sólo nombres que existan en la carpeta de descargas.
async fn descargar(State(st): State<AppState>, axum::extract::Path(archivo): axum::extract::Path<String>, req: Request) -> Response {
    if !nombre_simple(&archivo) {
        return AppError::NoEncontrado.into_response();
    }
    let dir = st.cfg.descargas_dir.clone();
    let lista = tokio::task::spawn_blocking({
        let dir = dir.clone();
        move || std::fs::read_dir(&dir).map(|rd| rd.filter_map(Result::ok).map(|e| e.file_name()).collect::<Vec<_>>()).unwrap_or_default()
    })
    .await
    .unwrap_or_default();
    if !lista.iter().any(|n| n.to_str() == Some(archivo.as_str())) {
        return AppError::NoEncontrado.into_response();
    }
    let ruta = dir.join(&archivo);
    if !std::fs::symlink_metadata(&ruta).is_ok_and(|m| m.is_file()) {
        return AppError::NoEncontrado.into_response();
    }
    match tower_http::services::ServeFile::new(&ruta).try_call(req).await {
        Ok(r) => {
            let (mut parts, body) = r.into_parts();
            let h = &mut parts.headers;
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
            if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{archivo}\"")) {
                h.insert(header::CONTENT_DISPOSITION, v);
            }
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=300"));
            Response::from_parts(parts, axum::body::Body::new(body))
        }
        Err(e) => AppError::Interno(format!("descarga {archivo}: {e}")).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use tower::ServiceExt;

    async fn pedir(st: &crate::state::AppState, url: &str, cookie: Option<&str>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let mut r = Request::get(url);
        if let Some(c) = cookie {
            r = r.header("cookie", c);
        }
        let resp = crate::app(st.clone()).oneshot(r.body(Body::empty()).unwrap()).await.unwrap();
        let (s, h) = (resp.status(), resp.headers().clone());
        let b = axum::body::to_bytes(resp.into_body(), 1 << 24).await.unwrap().to_vec();
        (s, h, b)
    }

    #[tokio::test]
    async fn portada_publica_y_con_sesion() {
        let st = crate::pruebas::estado().await;
        let (s, h, b) = pedir(&st, "/", None).await;
        let html = String::from_utf8_lossy(&b).replace("&#x2f;", "/");
        assert_eq!(s, StatusCode::OK, "{html}");
        assert!(html.contains("id=\"presentacion\"") && html.contains("Crea tu Mistique") && html.contains("/descargas"));
        // Los giros salen de `giros.rs`.
        for g in crate::giros::GIROS {
            assert!(html.contains(g.nombre), "{}", g.id);
        }
        assert!(html.contains("rel=\"manifest\""));
        assert_eq!(h.get(super::CABECERA_PUBLICA).unwrap(), "1");
        // Con sesión: el selector de negocios de siempre.
        let (cookie, _) = crate::pruebas::cookie(&st, "jurado");
        let (s, h, b) = pedir(&st, "/", Some(&cookie)).await;
        let html = String::from_utf8_lossy(&b);
        assert_eq!(s, StatusCode::OK);
        assert!(html.contains("Hospital Valle Alto") && !html.contains("id=\"presentacion\""));
        assert!(h.get(super::CABECERA_PUBLICA).is_none(), "nunca se guarda sin conexión una página con sesión");
        // Cookie inválida = visitante.
        let (s, _, b) = pedir(&st, "/", Some("mistique_sesion=basura.firma")).await;
        assert_eq!(s, StatusCode::OK);
        assert!(String::from_utf8_lossy(&b).contains("id=\"presentacion\""));
    }

    #[tokio::test]
    async fn pwa_service_worker_y_manifiesto() {
        let st = crate::pruebas::estado().await;
        let (s, h, b) = pedir(&st, "/sw.js", None).await;
        assert_eq!(s, StatusCode::OK);
        assert!(h[header::CONTENT_TYPE].to_str().unwrap().starts_with("application/javascript"));
        assert_eq!(h["service-worker-allowed"], "/");
        let js = String::from_utf8_lossy(&b);
        assert!(!js.contains("__VERSION__") && js.contains("/sin-conexion"));
        let (s, h, b) = pedir(&st, "/manifest.webmanifest", None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(h[header::CONTENT_TYPE], "application/manifest+json");
        let m: serde_json::Value = serde_json::from_slice(&b).expect("manifiesto JSON válido");
        assert_eq!(m["name"], "Mistique");
        assert_eq!(m["lang"], "es-MX");
        assert_eq!(m["start_url"], "/");
        let iconos = m["icons"].as_array().unwrap();
        for (tam, proposito) in [("192x192", "any"), ("512x512", "any"), ("512x512", "maskable")] {
            let i = iconos.iter().find(|i| i["sizes"] == tam && i["purpose"] == proposito).unwrap_or_else(|| panic!("{tam} {proposito}"));
            let src = i["src"].as_str().unwrap();
            let (s, h, _) = pedir(&st, src, None).await;
            assert_eq!(s, StatusCode::OK, "{src}");
            assert_eq!(h[header::CONTENT_TYPE], "image/png");
        }
        let (s, _, _) = pedir(&st, "/sin-conexion", None).await;
        assert_eq!(s, StatusCode::OK);
    }

    #[tokio::test]
    async fn descargas_lista_y_sirve_solo_lo_suyo() {
        let mut st = crate::pruebas::estado().await;
        // Sin carpeta: todo «Próximamente».
        let (s, _, b) = pedir(&st, "/descargas", None).await;
        assert_eq!(s, StatusCode::OK);
        assert!(String::from_utf8_lossy(&b).contains("Próximamente"));

        let dir = std::env::temp_dir().join(format!("mistique-desc-{}", ulid::Ulid::new()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mistique-linux-x64"), b"hola").unwrap();
        std::fs::write(dir.join(".oculto"), b"no").unwrap();
        std::fs::write(dir.parent().unwrap().join(format!("{}-fuera", ulid::Ulid::new())), b"secreto").unwrap();
        let mut cfg = (*st.cfg).clone();
        cfg.descargas_dir = dir.clone();
        st.cfg = Arc::new(cfg);

        let (s, _, b) = pedir(&st, "/descargas", None).await;
        let html = String::from_utf8_lossy(&b);
        assert_eq!(s, StatusCode::OK);
        // sha256("hola")
        assert!(html.contains("b221d9dbb083a7f33428d7c2a3c3198ae925614d70210e28716ccaa7cd4ddb79"), "{html}");
        assert!(html.contains("/descargas/mistique-linux-x64") && html.contains("Próximamente"));

        let (s, h, b) = pedir(&st, "/descargas/mistique-linux-x64", None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b, b"hola");
        assert_eq!(h[header::CONTENT_DISPOSITION], "attachment; filename=\"mistique-linux-x64\"");
        assert_eq!(h[header::CONTENT_TYPE], "application/octet-stream");

        for malo in ["/descargas/../x", "/descargas/..%2Fx", "/descargas/..%2F..%2FCargo.toml", "/descargas/.oculto", "/descargas/%2E%2E", "/descargas/mistique-windows-x64.exe", "/descargas/..%5Cx"] {
            let (s, _, _) = pedir(&st, malo, None).await;
            assert!(s == StatusCode::NOT_FOUND || s == StatusCode::BAD_REQUEST, "{malo}: {s}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nombres_y_tamanos() {
        assert!(super::nombre_simple("mistique-linux-arm64"));
        for malo in ["", "..", ".", "../x", "a/b", "a\\b", ".env", "c:x"] {
            assert!(!super::nombre_simple(malo), "{malo}");
        }
        assert_eq!(super::tam_legible(15 * 1024 * 1024 + 300 * 1024), "15.3 MB");
        assert_eq!(super::tam_legible(2048), "2 KB");
    }
}
