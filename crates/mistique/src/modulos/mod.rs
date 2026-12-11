//! Módulos que se encienden según el giro. Cada módulo expone `rutas()` bajo `/o/{org}/...` y
//! valida con `web::org_con(&st, &org, "<id>")` que la organización lo tenga encendido.

use axum::Router;

use crate::state::AppState;

pub mod agenda;
pub mod cargos;
pub mod conectores;
pub mod egresos;
pub mod inventario;
pub mod mapa;
pub mod mesas;

pub fn rutas() -> Router<AppState> {
    Router::new()
        .merge(agenda::rutas())
        .merge(cargos::rutas())
        .merge(egresos::rutas())
        .merge(mesas::rutas())
        .merge(inventario::rutas())
        .merge(mapa::rutas())
        .merge(conectores::rutas())
}
