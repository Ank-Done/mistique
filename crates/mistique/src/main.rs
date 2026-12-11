//! Mistique — la plataforma de cobro CoDi que cambia de forma según el negocio.
//! Rust + axum + SQLite. Integración con la API CoDi de pey (QR, notificación, enlace, webhooks).

mod asistente;
mod auth;
mod cobros;
mod config;
mod demo;
mod facturas;
mod giros;
mod modulos;
mod pey;
mod rutas;
mod state;
mod util;
mod voz;
mod web;
mod webhook;

#[cfg(test)]
mod pruebas;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderValue, header};
use axum::routing::{get, post};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;

use crate::state::AppState;

pub async fn conectar(url: &str) -> anyhow::Result<sqlx::SqlitePool> {
    let opts: SqliteConnectOptions = url.parse::<SqliteConnectOptions>()?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(5));
    // En memoria (pruebas) cada conexión sería otra base: una sola conexión.
    let max = if url.contains(":memory:") { 1 } else { 8 };
    let db = SqlitePoolOptions::new().max_connections(max).connect_with(opts).await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    Ok(db)
}

pub fn app(st: AppState) -> Router {
    let static_dir = st.cfg.assets_dir.join("static");
    Router::new()
        .route("/", get(rutas::inicio))
        .route("/salud", get(rutas::salud))
        .route("/entrar", get(auth::pagina).post(auth::entrar))
        .route("/salir", get(auth::salir))
        .route("/nueva", post(rutas::nueva_org))
        .route("/accesos", get(rutas::accesos))
        .route("/webhooks/pey", post(webhook::recibir))
        .route("/pagado/{id}", get(rutas::pagado))
        .route("/pantalla/{id}", get(rutas::pantalla))
        .route("/o/{org}", get(rutas::tablero))
        .route("/o/{org}/eventos", get(rutas::eventos))
        .route("/o/{org}/caja", get(rutas::caja).post(rutas::caja_crear))
        .route("/o/{org}/cobros", post(rutas::cobro_json))
        .route("/o/{org}/cobros/{id}", get(rutas::cobro))
        .route("/o/{org}/cobros/{id}/estado", get(rutas::cobro_estado))
        .route("/o/{org}/cobros/{id}/conciliar", post(rutas::cobro_conciliar))
        .route("/o/{org}/clientes", get(rutas::clientes).post(rutas::cliente_crear))
        .route("/o/{org}/config", get(rutas::config).post(rutas::config_guardar))
        .route("/o/{org}/config/clabe", post(rutas::config_clabe))
        .route("/o/{org}/config/clabe/estado", post(rutas::config_clabe_estado))
        .route("/o/{org}/facturas", get(facturas::lista))
        .route("/o/{org}/facturas/{archivo}", get(facturas::pdf))
        .merge(modulos::rutas())
        .merge(voz::rutas())
        .merge(asistente::rutas())
        .nest_service("/static", ServeDir::new(static_dir))
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024))
        .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
        .layer(SetResponseHeaderLayer::overriding(header::REFERRER_POLICY, HeaderValue::from_static("same-origin")))
        .layer(SetResponseHeaderLayer::overriding(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")))
        .with_state(st)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into()))
        .init();
    if std::env::args().nth(1).as_deref() == Some("salud") {
        let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
        let ok = reqwest::get(format!("http://127.0.0.1:{port}/salud")).await.map(|r| r.status().is_success()).unwrap_or(false);
        std::process::exit(if ok { 0 } else { 1 });
    }
    let cfg = config::Config::from_env()?;
    std::fs::create_dir_all(&cfg.data_dir)?;
    let db = conectar(&format!("sqlite://{}", cfg.data_dir.join("mistique.db").display())).await?;
    demo::sembrar(&db).await?;
    modulos::mapa::sembrar(&db).await?;
    demo::usuarios_demo(&db).await?;
    if cfg.pey_api_key.is_empty() {
        tracing::warn!("PEY_API_KEY vacía: los cobros CoDi fallarán con un mensaje claro");
    }
    if cfg.pey_webhook_secret.is_empty() {
        tracing::warn!("PEY_WEBHOOK_SECRET vacío: los webhooks se rechazan; la conciliación activa sigue funcionando");
    }
    let (tx, _) = tokio::sync::broadcast::channel(256);
    let st = AppState {
        pey: pey::Pey::new(&cfg.pey_base_url, &cfg.pey_api_key),
        tpl: Arc::new(web::entorno(&cfg.assets_dir)),
        cfg: Arc::new(cfg),
        db,
        eventos: tx,
        limites: Arc::new(Mutex::new(HashMap::new())),
    };
    tokio::spawn(cobros::conciliador(st.clone()));
    let addr = SocketAddr::from(([0, 0, 0, 0], st.cfg.port));
    tracing::info!("Mistique escuchando en http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app(st)).await?;
    Ok(())
}
