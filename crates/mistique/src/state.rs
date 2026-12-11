//! Estado compartido de la app y bus de eventos en vivo (SSE).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::config::Config;
use crate::pey::Pey;

/// Evento en vivo para tableros y pantallas de cobro.
#[derive(Debug, Clone, Serialize)]
pub struct Evento {
    pub org_id: String,
    /// cobro | pago | agenda | inventario | factura | egreso | sistema
    pub tipo: String,
    pub mensaje: String,
    /// Cobro relacionado (las pantallas de cobro filtran por él).
    pub cobro_id: Option<String>,
    pub monto_c: Option<i64>,
}

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub db: SqlitePool,
    pub pey: Pey,
    pub eventos: broadcast::Sender<Evento>,
    pub tpl: Arc<minijinja::Environment<'static>>,
    /// Ventanas de límite de uso: llave → marcas de tiempo (unix).
    pub limites: Arc<Mutex<HashMap<String, Vec<i64>>>>,
}

impl AppState {
    /// Guarda en la bitácora y publica el evento en vivo.
    pub async fn bitacora(&self, org_id: &str, tipo: &str, mensaje: &str, cobro_id: Option<&str>, monto_c: Option<i64>) {
        let _ = sqlx::query("INSERT INTO bitacora (org_id, tipo, mensaje, ts) VALUES (?, ?, ?, ?)")
            .bind(org_id)
            .bind(tipo)
            .bind(mensaje)
            .bind(crate::util::ahora_iso())
            .execute(&self.db)
            .await;
        let _ = self.eventos.send(Evento {
            org_id: org_id.to_string(),
            tipo: tipo.to_string(),
            mensaje: mensaje.to_string(),
            cobro_id: cobro_id.map(str::to_string),
            monto_c,
        });
    }

    /// `true` si la llave aún tiene cupo en la ventana; registra el uso.
    pub fn permitir(&self, llave: &str, max: i64, ventana_seg: i64) -> bool {
        let ahora = chrono::Utc::now().timestamp();
        let mut m = self.limites.lock().unwrap_or_else(|e| e.into_inner());
        let v = m.entry(llave.to_string()).or_default();
        v.retain(|t| ahora - *t < ventana_seg);
        if v.len() as i64 >= max {
            return false;
        }
        v.push(ahora);
        true
    }
}
