//! Sesiones con cookie firmada (HMAC-SHA256). Dos roles:
//! - `jurado`: credenciales de prueba publicadas en la postulación; opera todas las organizaciones demo.
//! - `admin`: el dueño; además entra al estudio de voz y a la configuración sensible.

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

pub fn emitir(secreto: &[u8], rol: &str, ahora: i64) -> String {
    use rand::Rng;
    let sid: String = rand::thread_rng().sample_iter(&rand::distributions::Alphanumeric).take(16).map(char::from).collect();
    let datos = format!("{rol}|{}|{sid}", ahora + DURACION_SEG);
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
    if exp < ahora || !matches!(rol.as_str(), "jurado" | "admin") {
        return None;
    }
    let csrf = firma(secreto, &format!("csrf|{sid}"))[..22].to_string();
    Some(Sesion { rol, sid, csrf })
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
            // CSRF: toda petición que modifica debe traer el token (formulario o cabecera).
            let modifica = !matches!(parts.method.as_str(), "GET" | "HEAD" | "OPTIONS");
            if modifica {
                let cab = parts.headers.get("x-csrf").and_then(|v| v.to_str().ok()).unwrap_or("");
                let query_ok = parts.uri.query().is_some_and(|q| q.split('&').any(|kv| kv == format!("csrf={}", s.csrf)));
                let origen_ok = parts
                    .headers
                    .get("origin")
                    .and_then(|v| v.to_str().ok())
                    .is_none_or(|o| o == st.cfg.public_url || o.starts_with("http://localhost") || o.starts_with("http://127.0.0.1"));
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

pub async fn entrar(State(st): State<AppState>, headers: axum::http::HeaderMap, Form(f): Form<Entrar>) -> Response {
    let ip = headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()).unwrap_or("local").to_string();
    if !st.permitir(&format!("login:{ip}"), 12, 600) {
        return Redirect::to("/entrar?error=1").into_response();
    }
    let usuario = f.usuario.trim().to_lowercase();
    let rol = if usuario == "admin" && igual(&f.clave, &st.cfg.admin_clave) {
        Some("admin")
    } else if usuario == st.cfg.demo_usuario.to_lowercase() && igual(&f.clave, &st.cfg.demo_clave) {
        Some("jurado")
    } else {
        None
    };
    let Some(rol) = rol else {
        return Redirect::to(&format!("/entrar?error=1&siguiente={}", urlencoding::encode(&f.siguiente))).into_response();
    };
    let valor = emitir(&st.cfg.session_secret, rol, chrono::Utc::now().timestamp());
    let secure = if st.cfg.cookie_secure { "; Secure" } else { "" };
    let destino = if f.siguiente.starts_with('/') && !f.siguiente.starts_with("//") { f.siguiente } else { "/".into() };
    (
        [(SET_COOKIE, format!("{COOKIE_NOMBRE}={valor}; Path=/; HttpOnly; SameSite=Lax; Max-Age={DURACION_SEG}{secure}"))],
        Redirect::to(&destino),
    )
        .into_response()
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
    }
}
