//! Sesiones con cookie firmada (HMAC-SHA256). Dos roles:
//! - `jurado`: credenciales de prueba publicadas en la postulación; opera todas las organizaciones demo.
//! - `admin`: el dueño; además entra al estudio de voz y a la configuración sensible.
//! - `dueno`: usuario de UNA empresa (tabla `usuarios`); sólo ve `/o/{su-org}`.

use axum::extract::{Form, FromRequestParts, State};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::response::{IntoResponse, Redirect, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::state::AppState;
use crate::web::{self, AppError};

const COOKIE_NOMBRE: &str = "mistique_sesion";
const DURACION_SEG: i64 = 60 * 60 * 24 * 7;

#[derive(Debug, Clone)]
pub struct Sesion {
    pub rol: String,
    /// Identificador de sesión (límites de uso).
    pub sid: String,
    /// Token anti-CSRF para formularios.
    pub csrf: String,
    /// Empresa a la que está limitada la sesión (`None` = jurado/admin ven todas).
    pub org: Option<String>,
}

impl Sesion {
    pub fn es_admin(&self) -> bool {
        self.rol == "admin"
    }
}

fn firma(secreto: &[u8], datos: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secreto).expect("hmac");
    mac.update(datos.as_bytes());
    B64.encode(mac.finalize().into_bytes())
}

#[cfg(test)]
pub fn emitir(secreto: &[u8], rol: &str, ahora: i64) -> String {
    emitir_org(secreto, rol, None, ahora)
}

pub fn emitir_org(secreto: &[u8], rol: &str, org: Option<&str>, ahora: i64) -> String {
    use rand::Rng;
    let sid: String = rand::thread_rng().sample_iter(&rand::distributions::Alphanumeric).take(16).map(char::from).collect();
    let datos = format!("{rol}|{}|{sid}|{}", ahora + DURACION_SEG, org.unwrap_or(""));
    format!("{}.{}", B64.encode(&datos), firma(secreto, &datos))
}

pub fn leer(secreto: &[u8], valor: &str, ahora: i64) -> Option<Sesion> {
    let (d, f) = valor.split_once('.')?;
    let datos = String::from_utf8(B64.decode(d).ok()?).ok()?;
    let esperada = firma(secreto, &datos);
    if !bool::from(esperada.as_bytes().ct_eq(f.as_bytes())) {
        return None;
    }
    let mut it = datos.split('|');
    let rol = it.next()?.to_string();
    let exp: i64 = it.next()?.parse().ok()?;
    let sid = it.next()?.to_string();
    let org = it.next().filter(|o| !o.is_empty()).map(str::to_string);
    if exp < ahora || !matches!(rol.as_str(), "jurado" | "admin" | "dueno") || (rol == "dueno" && org.is_none()) {
        return None;
    }
    let csrf = firma(secreto, &format!("csrf|{sid}"))[..22].to_string();
    Some(Sesion { rol, sid, csrf, org })
}

/// ¿Se acepta este `Origin` en una petición que modifica? (Además del token anti-CSRF.)
/// - Siempre: `PUBLIC_URL` y el propio equipo (`http://localhost`, `127.0.0.1`, `[::1]`, con o sin puerto;
///   comparación exacta del host: `http://localhost.malo.example` no cuenta).
/// - Modo local (`mismo_host`): también cuando el origen es el mismo host por el que llegó la
///   petición (`Origin` == `Host`). Con `--red`, `PUBLIC_URL` es una sola IP detectada y un celular
///   puede entrar por otra IP o por el nombre del equipo. Es seguro: una página ajena nunca tiene
///   como origen el host de Mistique, y la cookie de sesión no viaja a otros hosts (re-enlace de DNS).
pub fn origen_permitido(origen: &str, public_url: &str, host: Option<&str>, mismo_host: bool) -> bool {
    if origen == public_url {
        return true;
    }
    let Some((esquema, autoridad)) = origen.split_once("://") else { return false };
    if autoridad.is_empty() || autoridad.contains(['/', '@', '?', '#', '\\']) {
        return false;
    }
    let autoridad = autoridad.to_ascii_lowercase();
    let nombre = match autoridad.strip_prefix('[') {
        Some(r) => r.split(']').next().unwrap_or(""),
        None => autoridad.split(':').next().unwrap_or(""),
    };
    if esquema == "http" && matches!(nombre, "localhost" | "127.0.0.1" | "::1") {
        return true;
    }
    mismo_host && matches!(esquema, "http" | "https") && host.is_some_and(|h| h.eq_ignore_ascii_case(&autoridad))
}

fn cookie(parts: &Parts) -> Option<String> {
    parts.headers.get_all(COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == COOKIE_NOMBRE).then(|| v.to_string())
    })
}

impl FromRequestParts<AppState> for Sesion {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, Self::Rejection> {
        let ahora = chrono::Utc::now().timestamp();
        if let Some(s) = cookie(parts).and_then(|c| leer(&st.cfg.session_secret, &c, ahora)) {
            // Usuario de una empresa: sólo su propia organización.
            if let Some(mia) = &s.org {
                let path = parts.uri.path();
                let ajena = path.strip_prefix("/o/").and_then(|r| r.split('/').next()).is_some_and(|o| o != mia);
                if ajena || path.starts_with("/voz") || path.starts_with("/accesos") || path == "/nueva" {
                    return Err(AppError::Prohibido.into_response());
                }
            }
            // CSRF: toda petición que modifica debe traer el token (formulario o cabecera).
            let modifica = !matches!(parts.method.as_str(), "GET" | "HEAD" | "OPTIONS");
            if modifica {
                let cab = parts.headers.get("x-csrf").and_then(|v| v.to_str().ok()).unwrap_or("");
                let query_ok = parts.uri.query().is_some_and(|q| q.split('&').any(|kv| kv == format!("csrf={}", s.csrf)));
                let host = parts.headers.get(axum::http::header::HOST).and_then(|v| v.to_str().ok());
                let origen_ok = parts
                    .headers
                    .get("origin")
                    .and_then(|v| v.to_str().ok())
                    .is_none_or(|o| origen_permitido(o, &st.cfg.public_url, host, st.cfg.modo_local));
                if !(cab == s.csrf || query_ok) || !origen_ok {
                    return Err((axum::http::StatusCode::FORBIDDEN, "Solicitud rechazada (CSRF)").into_response());
                }
            }
            return Ok(s);
        }
        let destino = parts.uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
        Err(Redirect::to(&format!("/entrar?siguiente={}", urlencoding::encode(destino))).into_response())
    }
}

/// Exige rol admin.
pub struct Admin(pub Sesion);

impl FromRequestParts<AppState> for Admin {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, Self::Rejection> {
        let s = Sesion::from_request_parts(parts, st).await?;
        if s.es_admin() { Ok(Admin(s)) } else { Err(AppError::Prohibido.into_response()) }
    }
}

#[derive(Deserialize)]
pub struct Entrar {
    usuario: String,
    clave: String,
    #[serde(default)]
    siguiente: String,
}

#[derive(Deserialize)]
pub struct Siguiente {
    #[serde(default)]
    siguiente: String,
    #[serde(default)]
    error: String,
}

pub async fn pagina(State(st): State<AppState>, axum::extract::Query(q): axum::extract::Query<Siguiente>) -> Result<Response, AppError> {
    web::render_publico(
        &st,
        "entrar.html",
        minijinja::context! { siguiente => q.siguiente, error => !q.error.is_empty(), demo_usuario => st.cfg.demo_usuario },
    )
}

fn igual(a: &str, b: &str) -> bool {
    !b.is_empty() && a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

/// Llave del límite de intentos de entrada. En servidor (detrás del túnel de Cloudflare) es
/// `CF-Connecting-IP`; en modo local esa cabecera la puede inventar cualquiera de la red, así que
/// se usa la dirección real de la conexión.
fn ip_cliente(parts: &Parts, modo_local: bool) -> String {
    if modo_local {
        return parts
            .extensions
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map(|c| c.0.ip().to_string())
            .unwrap_or_else(|| "local".into());
    }
    parts.headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()).unwrap_or("local").to_string()
}

pub async fn entrar(State(st): State<AppState>, parts: Parts, Form(f): Form<Entrar>) -> Response {
    let ip = ip_cliente(&parts, st.cfg.modo_local);
    if !st.permitir(&format!("login:{ip}"), 12, 600) {
        return Redirect::to("/entrar?error=1").into_response();
    }
    let usuario = f.usuario.trim().to_lowercase();
    let (rol, org): (Option<&str>, Option<String>) = if usuario == "admin" && igual(&f.clave, &st.cfg.admin_clave) {
        (Some("admin"), None)
    } else if usuario == st.cfg.demo_usuario.to_lowercase() && igual(&f.clave, &st.cfg.demo_clave) {
        (Some("jurado"), None)
    } else {
        let fila: Option<(String, Option<String>)> =
            sqlx::query_as("SELECT clave_hash, org_id FROM usuarios WHERE usuario = ?").bind(&usuario).fetch_optional(&st.db).await.ok().flatten();
        match fila {
            Some((hash, Some(org))) if verificar_clave(&f.clave, &hash) => (Some("dueno"), Some(org)),
            _ => (None, None),
        }
    };
    let Some(rol) = rol else {
        return Redirect::to(&format!("/entrar?error=1&siguiente={}", urlencoding::encode(&f.siguiente))).into_response();
    };
    let valor = emitir_org(&st.cfg.session_secret, rol, org.as_deref(), chrono::Utc::now().timestamp());
    let secure = if st.cfg.cookie_secure { "; Secure" } else { "" };
    let destino = match (&org, f.siguiente.starts_with('/') && !f.siguiente.starts_with("//")) {
        (Some(o), _) => format!("/o/{o}"),
        (None, true) => f.siguiente,
        (None, false) => "/".into(),
    };
    (
        [(SET_COOKIE, format!("{COOKIE_NOMBRE}={valor}; Path=/; HttpOnly; SameSite=Lax; Max-Age={DURACION_SEG}{secure}"))],
        Redirect::to(&destino),
    )
        .into_response()
}

/// Hash de clave: `sha256$<sal>$<hex(sha256(sal:clave))>`. Suficiente para la demo.
pub fn hash_clave(clave: &str) -> String {
    use rand::Rng;
    use sha2::Digest;
    let sal: String = rand::thread_rng().sample_iter(&rand::distributions::Alphanumeric).take(12).map(char::from).collect();
    let h = sha2::Sha256::digest(format!("{sal}:{clave}").as_bytes());
    format!("sha256${sal}${}", h.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

pub fn verificar_clave(clave: &str, guardado: &str) -> bool {
    use sha2::Digest;
    let mut p = guardado.split('$');
    let (Some("sha256"), Some(sal), Some(hex)) = (p.next(), p.next(), p.next()) else { return false };
    let h = sha2::Sha256::digest(format!("{sal}:{clave}").as_bytes());
    let calc: String = h.iter().map(|b| format!("{b:02x}")).collect();
    bool::from(calc.as_bytes().ct_eq(hex.as_bytes()))
}

/// Clave legible para cuentas demo: `pulso-7k3m-q9`.
pub fn clave_nueva(prefijo: &str) -> String {
    use rand::Rng;
    const A: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut r = rand::thread_rng();
    let mut t = |n: usize| (0..n).map(|_| A[r.gen_range(0..A.len())] as char).collect::<String>();
    format!("{prefijo}-{}-{}", t(4), t(2))
}

pub async fn salir() -> Response {
    ([(SET_COOKIE, format!("{COOKIE_NOMBRE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"))], Redirect::to("/entrar")).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sesion_firmada() {
        let k = b"0123456789abcdef0123456789abcdef";
        let c = emitir(k, "jurado", 1000);
        let s = leer(k, &c, 1001).expect("válida");
        assert_eq!(s.rol, "jurado");
        assert!(leer(k, &c, 1000 + DURACION_SEG + 1).is_none(), "expirada");
        assert!(leer(b"otra-llave-otra-llave-otra-llave", &c, 1001).is_none());
        let (d, f) = c.split_once('.').unwrap();
        let falsa = B64.encode("admin|99999999999|x");
        assert!(leer(k, &format!("{falsa}.{f}"), 1001).is_none());
        let _ = d;
        let c = emitir_org(k, "dueno", Some("colegio-aurora"), 1000);
        assert_eq!(leer(k, &c, 1001).unwrap().org.as_deref(), Some("colegio-aurora"));
        let h = hash_clave("secreta");
        assert!(verificar_clave("secreta", &h) && !verificar_clave("otra", &h));
    }

    #[test]
    fn origen_exacto_y_mismo_host_en_local() {
        let pu = "https://mistique.example";
        // Servidor: sólo PUBLIC_URL y el propio equipo, con comparación exacta.
        assert!(origen_permitido(pu, pu, Some("mistique.example"), false));
        assert!(origen_permitido("http://localhost:8080", pu, None, false));
        assert!(origen_permitido("http://127.0.0.1", pu, None, false));
        assert!(origen_permitido("http://[::1]:8080", pu, None, false));
        for malo in [
            "http://localhost.malo.example",
            "http://127.0.0.1.malo.example:8080",
            "http://localhost@malo.example",
            "https://malo.example",
            "http://192.168.1.50:8080",
            "null",
            "",
        ] {
            assert!(!origen_permitido(malo, pu, Some("192.168.1.50:8080"), false), "{malo}");
        }
        // Modo local: además, el mismo host por el que llegó la petición (otra IP o nombre del equipo).
        let pu = "http://192.168.1.50:8080";
        assert!(origen_permitido("http://10.0.0.7:8080", pu, Some("10.0.0.7:8080"), true));
        assert!(origen_permitido("http://MiPC.local:8080", pu, Some("mipc.local:8080"), true));
        assert!(!origen_permitido("http://malo.example", pu, Some("10.0.0.7:8080"), true), "otro sitio");
        assert!(!origen_permitido("http://10.0.0.7:9999", pu, Some("10.0.0.7:8080"), true), "otro puerto");
        assert!(!origen_permitido("http://10.0.0.7:8080", pu, None, true), "sin Host no se adivina");
        assert!(!origen_permitido("file://10.0.0.7:8080", pu, Some("10.0.0.7:8080"), true));
    }

    #[tokio::test]
    async fn post_desde_otra_ip_de_la_red_solo_en_modo_local() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode};
        use tower::ServiceExt;
        let mut st = crate::pruebas::estado().await;
        let (cookie, csrf) = crate::pruebas::cookie(&st, "admin");
        let pedir = |st: &AppState, origen: &'static str, csrf: String| {
            let st = st.clone();
            let cookie = cookie.clone();
            async move {
                let r = Request::post("/o/pulso-estudio/estilo/restablecer")
                    .header("cookie", cookie)
                    .header("x-csrf", csrf)
                    .header("host", "10.0.0.7:8080")
                    .header("origin", origen)
                    .body(Body::empty())
                    .unwrap();
                crate::app(st).oneshot(r).await.unwrap().status()
            }
        };
        // Servidor: un origen que no es PUBLIC_URL se rechaza aunque coincida con Host.
        assert_eq!(pedir(&st, "http://10.0.0.7:8080", csrf.clone()).await, StatusCode::FORBIDDEN);
        let mut cfg = (*st.cfg).clone();
        cfg.modo_local = true;
        st.cfg = std::sync::Arc::new(cfg);
        assert_eq!(pedir(&st, "http://10.0.0.7:8080", csrf.clone()).await, StatusCode::OK);
        assert_eq!(pedir(&st, "http://malo.example", csrf.clone()).await, StatusCode::FORBIDDEN);
        assert_eq!(pedir(&st, "http://10.0.0.7:8080", "token-falso".into()).await, StatusCode::FORBIDDEN, "el token sigue siendo obligatorio");
    }

    #[tokio::test]
    async fn limite_de_entrada_en_local_usa_la_ip_de_la_conexion() {
        use axum::body::Body;
        use axum::extract::ConnectInfo;
        use axum::http::Request;
        use std::net::SocketAddr;
        use tower::ServiceExt;
        let mut st = crate::pruebas::estado().await;
        let mut cfg = (*st.cfg).clone();
        cfg.modo_local = true;
        st.cfg = std::sync::Arc::new(cfg);
        let entrar = |st: &AppState, ip: &'static str, falsa: String, clave: &'static str| {
            let st = st.clone();
            async move {
                let mut r = Request::post("/entrar")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .header("cf-connecting-ip", falsa)
                    .body(Body::from(format!("usuario=admin&clave={clave}")))
                    .unwrap();
                r.extensions_mut().insert(ConnectInfo(ip.parse::<SocketAddr>().unwrap()));
                let r = crate::app(st).oneshot(r).await.unwrap();
                r.headers().get("location").unwrap().to_str().unwrap().to_string()
            }
        };
        // 12 intentos fallidos desde un equipo de la red, cambiando la cabecera en cada uno.
        for i in 0..12 {
            assert!(entrar(&st, "192.168.1.66:5000", format!("9.9.9.{i}"), "mala").await.starts_with("/entrar?error=1"));
        }
        // Ese equipo queda bloqueado aunque ahora acierte e invente otra cabecera…
        assert!(entrar(&st, "192.168.1.66:5001", "8.8.8.8".into(), "clave-admin").await.starts_with("/entrar?error=1"));
        // …pero el dueño, desde su equipo, entra sin problema.
        assert_eq!(entrar(&st, "127.0.0.1:4000", "9.9.9.1".into(), "clave-admin").await, "/");
    }
}
