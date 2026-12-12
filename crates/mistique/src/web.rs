//! Plantillas (minijinja, cargadas de `ASSETS_DIR/templates`), errores y utilidades de página.

use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use minijinja::{Environment, Value, context};
use serde::Serialize;
use sqlx::FromRow;

use crate::auth::Sesion;
use crate::giros::{self, Giro};
use crate::state::AppState;

#[derive(Debug)]
pub enum AppError {
    NoEncontrado,
    Prohibido,
    Solicitud(String),
    Interno(String),
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Interno(e.to_string())
    }
}
impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        match e.downcast_ref::<crate::cobros::ErrorCobro>() {
            Some(c) => AppError::Solicitud(c.0.clone()),
            None => AppError::Interno(format!("{e:#}")),
        }
    }
}
impl From<minijinja::Error> for AppError {
    fn from(e: minijinja::Error) -> Self {
        AppError::Interno(format!("plantilla: {e:#}"))
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (code, msg) = match self {
            AppError::NoEncontrado => (StatusCode::NOT_FOUND, "No encontrado".to_string()),
            AppError::Prohibido => (StatusCode::FORBIDDEN, "Sólo el dueño puede entrar aquí".to_string()),
            AppError::Solicitud(m) => (StatusCode::BAD_REQUEST, m),
            AppError::Interno(m) => {
                tracing::error!("{m}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Algo salió mal. Revisa la bitácora del servidor.".to_string())
            }
        };
        let cuerpo = format!(
            "<!doctype html><html lang=es><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Mistique</title><link rel=stylesheet href=/static/mistique.css><body class=error-pag><main class=tarjeta><h1>{}</h1><p>{}</p><p><a class=btn href='javascript:history.back()'>Regresar</a></p></main></body></html>",
            code.as_u16(),
            crate::util::html(&msg)
        );
        (code, Html(cuerpo)).into_response()
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Org {
    pub id: String,
    pub nombre: String,
    pub giro: String,
    pub rfc: String,
    pub razon_social: String,
    pub color: String,
    pub clabe: String,
    pub pey_bank_account_id: String,
    pub pey_bank_status: String,
    pub modo_demo: i64,
    pub creado: String,
    pub plugins: String,
    pub perfil: String,
}

impl Org {
    pub fn giro(&self) -> &'static Giro {
        giros::giro(&self.giro)
    }
    /// Módulos encendidos (giro o combinación del asistente).
    pub fn modulos(&self) -> Vec<giros::Modulo> {
        giros::modulos_de(self.giro(), &self.plugins)
    }
    pub fn tiene(&self, modulo: &str) -> bool {
        self.modulos().iter().any(|m| m.id == modulo)
    }
}

pub async fn org(st: &AppState, id: &str) -> Result<Org, AppError> {
    sqlx::query_as::<_, Org>("SELECT * FROM orgs WHERE id = ?").bind(id).fetch_optional(&st.db).await?.ok_or(AppError::NoEncontrado)
}

/// Exige que la organización tenga el módulo encendido (la "forma" del giro).
pub async fn org_con(st: &AppState, id: &str, modulo: &str) -> Result<Org, AppError> {
    let o = org(st, id).await?;
    if o.tiene(modulo) { Ok(o) } else { Err(AppError::NoEncontrado) }
}

/// Contexto común de una página dentro de una organización.
pub struct Pagina<'a> {
    pub org: Option<&'a Org>,
    pub modulo: &'a str,
}

impl<'a> Pagina<'a> {
    pub fn org(o: &'a Org, modulo: &'a str) -> Self {
        Pagina { org: Some(o), modulo }
    }
    pub fn global(modulo: &'a str) -> Self {
        Pagina { org: None, modulo }
    }
}

pub fn entorno(assets: &std::path::Path) -> Environment<'static> {
    let mut env = Environment::new();
    crate::activos::cargar_plantillas(&mut env, assets); // disco, o el binario con `embebido`
    // Versión de los archivos estáticos: cambia en cada arranque, así un despliegue nunca queda
    // atorado con CSS/JS viejos en la caché de Cloudflare o del navegador.
    env.add_global("v", format!("{:x}", chrono::Utc::now().timestamp()));
    // Enlace opcional al LinkedIn del autor en el pie de la presentación (`LINKEDIN_URL`, sólo https).
    let linkedin = std::env::var("LINKEDIN_URL").unwrap_or_default();
    env.add_global("linkedin_url", if linkedin.starts_with("https://") { linkedin } else { String::new() });
    env.add_filter("pesos", |c: i64| crate::util::pesos(c));
    env.add_filter("hora", |s: String| s.get(11..16).unwrap_or("").to_string());
    env.add_filter("fecha", |s: String| {
        let d = s.get(..10).unwrap_or("");
        let p: Vec<&str> = d.split('-').collect();
        if p.len() == 3 { format!("{}/{}/{}", p[2], p[1], p[0]) } else { d.to_string() }
    });
    env.add_filter("qr_svg", |s: String| Value::from_safe_string(crate::util::qr_svg(&s)));
    env
}

/// Renderiza una página autenticada; añade la sesión, la organización, su giro y la navegación.
/// `PLANTILLAS_VIVAS=1` (sólo desarrollo): relee las plantillas del disco en cada petición.
fn plantillas_vivas() -> bool {
    std::env::var("PLANTILLAS_VIVAS").is_ok_and(|v| v == "1")
}

pub fn render(st: &AppState, s: &Sesion, p: Pagina<'_>, plantilla: &str, ctx: Value) -> Result<Response, AppError> {
    let fresco;
    let env = if plantillas_vivas() { fresco = entorno(&st.cfg.assets_dir); &fresco } else { &*st.tpl };
    let tpl = env.get_template(plantilla)?;
    let (giro, nav) = match p.org {
        Some(o) => {
            (Some(o.giro()), o.modulos())
        }
        None => (None, vec![]),
    };
    let base = context! {
        sesion => context! { rol => s.rol.clone(), admin => s.es_admin(), csrf => s.csrf.clone(), org => s.org.clone() },
        org => p.org,
        giro => giro,
        nav => nav,
        modulo => p.modulo,
        giros => giros::GIROS,
        pey_listo => st.pey.configurado(),
        webhook_listo => !st.cfg.pey_webhook_secret.is_empty(),
        tope_demo => st.cfg.tope_demo_c,
        rice => crate::estilos::contexto(),
    };
    let html = tpl.render(context! { ..base, ..ctx })?;
    Ok(Html(html).into_response())
}

pub fn render_publico(st: &AppState, plantilla: &str, ctx: Value) -> Result<Response, AppError> {
    let fresco;
    let env = if plantillas_vivas() { fresco = entorno(&st.cfg.assets_dir); &fresco } else { &*st.tpl };
    let tpl = env.get_template(plantilla)?;
    Ok(Html(tpl.render(context! { giros => giros::GIROS, ..ctx })?).into_response())
}

/// Respuesta para `fetch` desde la página: `{ok, error, ...}`.
pub fn json_ok(v: serde_json::Value) -> Response {
    axum::Json(v).into_response()
}
