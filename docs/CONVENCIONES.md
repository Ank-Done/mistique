# Convenciones de código de Mistique (para quien contribuya, humanos o agentes)

- **Todo en español**: interfaz, mensajes, nombres de rutas, comentarios. Código Rust idiomático (edition 2024).
- **Compilar/probar** sin Rust local: `./dev.sh cargo build`, `./dev.sh cargo test` (Docker, caché compartida).
- **Montos** en centavos `i64` (`monto_c`). Formato en plantillas: `{{ x|pesos }}`. Parseo: `config::parse_centavos`.
- **Hora** de CDMX: `util::ahora_iso()`, `util::hoy()`. Citas: `'YYYY-MM-DDTHH:MM'`.
- **Esquema**: `crates/mistique/migrations/0001_inicial.sql`. Si necesitas columnas nuevas crea `0002_<tu_modulo>.sql` (sólo `ALTER TABLE ... ADD COLUMN` / `CREATE TABLE`), nunca edites 0001.
- **Rutas de un módulo**: `pub fn rutas() -> Router<AppState>` en `src/modulos/<modulo>.rs`, rutas bajo `/o/{org}/<ruta>`;
  valida el giro con `web::org_con(&st, &org, "<id-modulo>")` (ids en `giros.rs`). Handlers reciben `s: Sesion` (o `Admin`).
- **Páginas**: plantilla en `crates/mistique/templates/<nombre>.html` que hace `{% extends "base.html" %}` y llena
  `{% block contenido %}`; render con `web::render(&st, &s, Pagina::org(&o, "<id-modulo>"), "<plantilla>", context!{...})`.
  Usa las clases de `static/mistique.css` (`tarjeta`, `rejilla`, `kpi`, `tabla`, `chip chip-<estado>`, `btn btn-acento`,
  `form-fila`, `canales`/`canal`, `dialog`, `alerta`, `vacio`). CSS propio del módulo: `<style>` en `{% block cabeza %}`, breve.
- **Formularios POST**: `static/mistique.js` añade `?csrf=` solo. Para `fetch` usa `Mistique.post(url, datos)` (manda `X-CSRF`).
- **Cobrar**: nunca llames a pey directo desde un módulo. Usa `cobros::crear(&st, CobroNuevo{..., origen_tipo, origen_id})`
  o desde el navegador `Mistique.cobrar({canal:'qr'|'pn'|'link', monto_c, concepto, telefono, cliente_id, origen_tipo, origen_id})`.
  Al pagarse, `cobros::reaccionar` ya actualiza `citas` (origen `cita`), `cargos` (`cargo`) y `comandas` (`comanda`) y emite el comprobante.
- **Eventos en vivo**: `st.bitacora(org, tipo, mensaje, cobro_id, monto_c).await` guarda y publica; en el navegador
  `document.addEventListener('mistique:evento', e => ...)` (e.detail = {org_id, tipo, mensaje, cobro_id, monto_c}).
- **Datos demo**: ficticios. Los clientes sembrados no tienen celular. Para notificaciones CoDi (canal `pn`) el usuario
  escribe un celular en el momento; nunca envíes notificaciones a números guardados en datos demo.
- **Errores al usuario**: `AppError::Solicitud("mensaje claro")`. Sin `unwrap()` en código de producción.
- **Pruebas**: `crate::pruebas::estado().await` da un `AppState` con SQLite en memoria y datos demo (sin llave de pey).
