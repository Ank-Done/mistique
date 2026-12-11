//! Asistente "Crea tu Mistique" (en construcción).

use axum::Router;

use crate::state::AppState;

pub fn rutas() -> Router<AppState> {
    Router::new()
}
