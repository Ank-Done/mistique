//! Ayudas para pruebas: estado con SQLite en memoria, datos demo y sin llave de pey
//! (ninguna prueba llama a la API real).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::config::Config;
use crate::state::AppState;

pub fn config() -> Config {
    Config {
        pey_api_key: String::new(),
        pey_webhook_secret: "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw".into(),
        pey_base_url: "http://127.0.0.1:9".into(),
        public_url: "http://localhost:8080".into(),
        data_dir: std::env::temp_dir().join(format!("mistique-test-{}", ulid::Ulid::new())),
        assets_dir: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        session_secret: b"0123456789abcdef0123456789abcdef".to_vec(),
        demo_usuario: "jurado".into(),
        demo_clave: "clave-jurado".into(),
        admin_clave: "clave-admin".into(),
        tope_demo_c: 1,
        limite_pn_dia: 60,
        limite_cobros_hora: 1000,
        port: 0,
        cookie_secure: false,
    }
}

pub async fn estado() -> AppState {
    let cfg = config();
    let db = crate::conectar("sqlite::memory:").await.expect("db");
    crate::demo::sembrar(&db).await.expect("demo");
    let (tx, _) = tokio::sync::broadcast::channel(64);
    AppState {
        pey: crate::pey::Pey::new(&cfg.pey_base_url, &cfg.pey_api_key),
        tpl: Arc::new(crate::web::entorno(&cfg.assets_dir)),
        cfg: Arc::new(cfg),
        db,
        eventos: tx,
        limites: Arc::new(Mutex::new(HashMap::new())),
    }
}

/// Cookie de sesión válida para el rol dado, y su token CSRF.
pub fn cookie(st: &AppState, rol: &str) -> (String, String) {
    let v = crate::auth::emitir(&st.cfg.session_secret, rol, chrono::Utc::now().timestamp());
    let s = crate::auth::leer(&st.cfg.session_secret, &v, chrono::Utc::now().timestamp()).expect("sesión");
    (format!("mistique_sesion={v}"), s.csrf)
}
