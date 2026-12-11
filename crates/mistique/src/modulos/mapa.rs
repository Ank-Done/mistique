//! Plugin `mapa` (en construcción).

use axum::Router;

use crate::state::AppState;

pub fn rutas() -> Router<AppState> {
    Router::new()
}

/// Datos demo del plugin (se llama al arrancar, después de `demo::sembrar`).
pub async fn sembrar(_db: &sqlx::SqlitePool) -> anyhow::Result<()> {
    Ok(())
}
