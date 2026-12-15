//! Páginas núcleo: inicio, tablero, caja CoDi, pantalla de cobro, eventos en vivo, directorio,
//! configuración y creación de un negocio nuevo (la "transformación").

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{Form, Path, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Redirect, Response};
use futures::Stream;
use minijinja::context;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;

use crate::auth::{Admin, Sesion};
use crate::cobros::{self, Cobro, CobroNuevo};
use crate::config::parse_centavos;
use crate::state::AppState;
use crate::util;
use crate::web::{self, AppError, Pagina};

#[derive(Debug, Serialize, FromRow)]
pub struct Bitacora {
    pub id: i64,
    pub ts: String,
    pub tipo: String,
    pub mensaje: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Cliente {
    pub id: i64,
    pub nombre: String,
    pub telefono: String,
    pub email: String,
    pub rfc: String,
    pub tutor: String,
    pub grupo: String,
    pub beca_pct: i64,
    pub notas: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Servicio {
    pub id: i64,
    pub nombre: String,
    pub categoria: String,
    pub precio_c: i64,
    pub duracion_min: i64,
}

#[derive(Debug, Serialize, FromRow)]
struct OrgResumen {
    id: String,
    nombre: String,
    giro: String,
    color: String,
    cobrado_hoy: i64,
    pendientes: i64,
}

/// `GET /` — selector de negocios (cada uno es una "forma" de Mistique).
pub async fn inicio(State(st): State<AppState>, s: Sesion) -> Result<Response, AppError> {
    if let Some(o) = &s.org {
        return Ok(Redirect::to(&format!("/o/{o}")).into_response());
    }
    let orgs = sqlx::query_as::<_, OrgResumen>(
        "SELECT o.id, o.nombre, o.giro, o.color,
            COALESCE((SELECT SUM(p.monto_c) FROM pagos p JOIN cobros c ON c.id = p.cobro_id WHERE c.org_id = o.id AND substr(p.pagado_en,1,10) = ?), 0) AS cobrado_hoy,
            (SELECT COUNT(*) FROM cobros c WHERE c.org_id = o.id AND c.estado = 'pendiente') AS pendientes
         FROM orgs o ORDER BY o.creado",
    )
    .bind(util::hoy())
    .fetch_all(&st.db)
    .await?;
    web::render(&st, &s, Pagina::global("inicio"), "inicio.html", context! { orgs })
}

#[derive(Debug, Serialize, FromRow)]
struct Kpis {
    cobrado_hoy: i64,
    cobrado_mes: i64,
    pagos_mes: i64,
    pendientes: i64,
    por_cobrar: i64,
}

/// `GET /o/{org}` — tablero: KPIs, ahorro vs. tarjeta, bitácora en vivo y módulos del giro.
pub async fn tablero(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    let hoy = util::hoy();
    let mes = &hoy[..7];
    let k = sqlx::query_as::<_, Kpis>(
        "SELECT
            COALESCE((SELECT SUM(c.monto_c) FROM cobros c WHERE c.org_id = ?1 AND c.estado = 'pagado' AND substr(c.pagado_en,1,10) = ?2), 0) AS cobrado_hoy,
            COALESCE((SELECT SUM(c.monto_c) FROM cobros c WHERE c.org_id = ?1 AND c.estado = 'pagado' AND substr(c.pagado_en,1,7) = ?3), 0) AS cobrado_mes,
            (SELECT COUNT(*) FROM pagos p JOIN cobros c ON c.id = p.cobro_id WHERE c.org_id = ?1 AND substr(p.pagado_en,1,7) = ?3) AS pagos_mes,
            (SELECT COUNT(*) FROM cobros c WHERE c.org_id = ?1 AND c.estado = 'pendiente') AS pendientes,
            COALESCE((SELECT SUM(monto_c + recargo_c) FROM cargos WHERE org_id = ?1 AND estado = 'pendiente'), 0) AS por_cobrar",
    )
    .bind(&org)
    .bind(&hoy)
    .bind(mes)
    .fetch_one(&st.db)
    .await?;
    // Ahorro: lo que una terminal de tarjeta habría cobrado por cada pago recibido por CoDi este mes
    // (comparador de comisiones reutilizado de Ankin).
    let montos: Vec<i64> = sqlx::query_scalar(
        "SELECT c.monto_c FROM pagos p JOIN cobros c ON c.id = p.cobro_id WHERE c.org_id = ? AND substr(p.pagado_en,1,7) = ? AND c.monto_c > 0",
    )
    .bind(&org)
    .bind(mes)
    .fetch_all(&st.db)
    .await?;
    let ahorro_c: i64 = montos.iter().map(|m| centavos(mistique_facturacion::comisiones::estimate(util::decimal(*m), false).total)).sum();
    let pct_tarjeta = mistique_facturacion::comisiones::estimate(util::decimal(50000), false).pct.to_string();
    let bitacora = sqlx::query_as::<_, Bitacora>("SELECT id, ts, tipo, mensaje FROM bitacora WHERE org_id = ? ORDER BY id DESC LIMIT 25")
        .bind(&org)
        .fetch_all(&st.db)
        .await?;
    let semana: Vec<(String, i64)> = sqlx::query_as(
        "SELECT substr(pagado_en,1,10) AS d, SUM(monto_c) FROM cobros WHERE org_id = ? AND estado = 'pagado' AND pagado_en >= date(?, '-6 days') GROUP BY d ORDER BY d",
    )
    .bind(&org)
    .bind(&hoy)
    .fetch_all(&st.db)
    .await?;
    web::render(&st, &s, Pagina::org(&o, "tablero"), "tablero.html", context! { k, ahorro_c, bitacora, semana, pct_tarjeta })
}

#[derive(Deserialize)]
pub struct NuevoCobroForm {
    pub canal: String,
    #[serde(default)]
    pub monto: String,
    #[serde(default)]
    pub concepto: String,
    #[serde(default)]
    pub telefono: String,
    #[serde(default)]
    pub cliente_id: Option<String>,
    #[serde(default)]
    pub libre: Option<String>,
    #[serde(default)]
    pub expira_min: Option<String>,
}

/// `GET /o/{org}/caja`
pub async fn caja(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    let cobros = sqlx::query_as::<_, Cobro>("SELECT * FROM cobros WHERE org_id = ? ORDER BY creado DESC LIMIT 30").bind(&org).fetch_all(&st.db).await?;
    let servicios = sqlx::query_as::<_, Servicio>("SELECT id, nombre, categoria, precio_c, duracion_min FROM servicios WHERE org_id = ? AND activo = 1 ORDER BY categoria, nombre")
        .bind(&org)
        .fetch_all(&st.db)
        .await?;
    let clientes = sqlx::query_as::<_, Cliente>("SELECT id, nombre, telefono, email, rfc, tutor, grupo, beca_pct, notas FROM clientes WHERE org_id = ? ORDER BY nombre")
        .bind(&org)
        .fetch_all(&st.db)
        .await?;
    web::render(&st, &s, Pagina::org(&o, "caja"), "caja.html", context! { cobros, servicios, clientes })
}

/// `POST /o/{org}/caja` — crea el cobro y lleva a su pantalla.
pub async fn caja_crear(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, Form(f): Form<NuevoCobroForm>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    let libre = f.libre.is_some() && f.canal == "qr";
    let monto_c = if libre { 0 } else { parse_centavos(&f.monto).filter(|m| *m > 0).ok_or_else(|| AppError::Solicitud("Escribe un monto válido".into()))? };
    let cliente_id = f.cliente_id.as_deref().and_then(|x| x.parse::<i64>().ok());
    let mut telefono = f.telefono.clone();
    if telefono.trim().is_empty()
        && let Some(cid) = cliente_id
    {
        telefono = sqlx::query_scalar("SELECT telefono FROM clientes WHERE id = ? AND org_id = ?").bind(cid).bind(&o.id).fetch_optional(&st.db).await?.unwrap_or_default();
    }
    let c = cobros::crear(
        &st,
        CobroNuevo {
            org_id: o.id.clone(),
            canal: f.canal.clone(),
            monto_c,
            concepto: f.concepto.clone(),
            telefono,
            cliente_id,
            origen_tipo: if libre { "multipago".into() } else { "caja".into() },
            origen_id: None,
            expira_seg: f.expira_min.as_deref().and_then(|m| m.parse::<i64>().ok()).map(|m| m * 60).unwrap_or(0),
            quien: s.sid.clone(),
        },
    )
    .await?;
    Ok(Redirect::to(&format!("/o/{}/cobros/{}", o.id, c.id)).into_response())
}

/// `POST /o/{org}/cobros` (JSON) — usado por los módulos (agenda, cargos, mesas) vía `fetch`.
#[derive(Deserialize)]
pub struct CobroJson {
    pub canal: String,
    pub monto_c: i64,
    pub concepto: String,
    #[serde(default)]
    pub telefono: String,
    #[serde(default)]
    pub cliente_id: Option<i64>,
    #[serde(default)]
    pub origen_tipo: String,
    #[serde(default)]
    pub origen_id: Option<i64>,
}

pub async fn cobro_json(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, axum::Json(b): axum::Json<CobroJson>) -> Response {
    let r = async {
        let o = web::org(&st, &org).await?;
        let c = cobros::crear(
            &st,
            CobroNuevo {
                org_id: o.id.clone(),
                canal: b.canal,
                monto_c: b.monto_c,
                concepto: b.concepto,
                telefono: b.telefono,
                cliente_id: b.cliente_id,
                origen_tipo: b.origen_tipo,
                origen_id: b.origen_id,
                expira_seg: 0,
                quien: s.sid.clone(),
            },
        )
        .await?;
        Ok::<_, AppError>(c)
    }
    .await;
    match r {
        Ok(c) => web::json_ok(json!({ "ok": true, "id": c.id, "url": format!("/o/{}/cobros/{}", c.org_id, c.id), "canal": c.canal, "link": c.link_url })),
        Err(AppError::Solicitud(m)) => web::json_ok(json!({ "ok": false, "error": m })),
        Err(e) => {
            let _ = e.into_response();
            web::json_ok(json!({ "ok": false, "error": "Error interno" }))
        }
    }
}

/// `GET /o/{org}/cobros/{id}` — pantalla del cobro con QR y estado en vivo.
pub async fn cobro(State(st): State<AppState>, s: Sesion, Path((org, id)): Path<(String, String)>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    let c = cobros::obtener(&st, &id).await?.filter(|c| c.org_id == o.id).ok_or(AppError::NoEncontrado)?;
    let pagos: Vec<(String, i64, String, String)> = sqlx::query_as("SELECT transaction_id, monto_c, fuente, pagado_en FROM pagos WHERE cobro_id = ? ORDER BY id")
        .bind(&c.id)
        .fetch_all(&st.db)
        .await?;
    let folio: Option<String> = sqlx::query_scalar("SELECT folio FROM facturas WHERE cobro_id = ? ORDER BY id DESC LIMIT 1").bind(&c.id).fetch_optional(&st.db).await?;
    // `spei`: sólo en cobros del modo temporal SPEI directo (lo pinta `_pago_spei.html`).
    let spei = crate::spei::contexto(&st, &c, true);
    web::render(&st, &s, Pagina::org(&o, "caja"), "cobro.html", context! { c, pagos, folio, spei })
}

/// `GET /pantalla/{id}` — vista para el cliente (pantalla de mostrador / tablet en la mesa).
pub async fn pantalla(State(st): State<AppState>, s: Sesion, Path(id): Path<String>) -> Result<Response, AppError> {
    let c = cobros::obtener(&st, &id).await?.ok_or(AppError::NoEncontrado)?;
    let o = web::org(&st, &c.org_id).await?;
    let spei = crate::spei::contexto(&st, &c, false);
    web::render(&st, &s, Pagina::org(&o, "caja"), "pantalla.html", context! { c, spei })
}

/// `GET /o/{org}/cobros/{id}/estado`
pub async fn cobro_estado(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, String)>) -> Result<Response, AppError> {
    let c = cobros::obtener(&st, &id).await?.filter(|c| c.org_id == org).ok_or(AppError::NoEncontrado)?;
    let folio: Option<String> = sqlx::query_scalar("SELECT folio FROM facturas WHERE cobro_id = ? ORDER BY id DESC LIMIT 1").bind(&c.id).fetch_optional(&st.db).await?;
    Ok(web::json_ok(json!({ "estado": c.estado, "pagado_en": c.pagado_en, "folio": folio })))
}

/// `POST /o/{org}/cobros/{id}/conciliar` — pregunta a pey ahora mismo. En un cobro del modo temporal
/// SPEI directo, el cuerpo `{accion: "recibi" | "cep", rastreo, emisor, fecha}` confirma la
/// transferencia en caja («Recibí la transferencia») o la comprueba en el CEP de Banxico.
pub async fn cobro_conciliar(
    State(st): State<AppState>,
    s: Sesion,
    Path((org, id)): Path<(String, String)>,
    cuerpo: Option<axum::Json<crate::spei::Confirmacion>>,
) -> Result<Response, AppError> {
    let c = cobros::obtener(&st, &id).await?.filter(|c| c.org_id == org).ok_or(AppError::NoEncontrado)?;
    if !st.permitir(&format!("conciliar:{}", s.sid), 30, 60) {
        return Ok(web::json_ok(json!({ "ok": false, "error": "Espera unos segundos" })));
    }
    if c.metodo == crate::spei::METODO {
        let f = cuerpo.map(|j| j.0).unwrap_or_default();
        return Ok(web::json_ok(crate::spei::confirmar(&st, &c, &f).await));
    }
    match cobros::conciliar_y_vencer(&st, &c).await {
        Ok((n, vencido)) => Ok(web::json_ok(json!({ "ok": true, "nuevos": n, "vencido": vencido || (n == 0 && c.estado == "vencido") }))),
        Err(e) => Ok(web::json_ok(json!({ "ok": false, "error": e.to_string() }))),
    }
}

/// `GET /pagado/{id}` — regreso público del enlace de pago de pey.
pub async fn pagado(State(st): State<AppState>, Path(id): Path<String>) -> Result<Response, AppError> {
    let c = cobros::obtener(&st, &id).await?.ok_or(AppError::NoEncontrado)?;
    let o = web::org(&st, &c.org_id).await?;
    web::render_publico(&st, "pagado.html", context! { concepto => c.concepto, org => o.nombre, color => o.color, estado => c.estado })
}

/// `GET /o/{org}/eventos` — Server-Sent Events con los eventos del negocio.
pub async fn eventos(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mut rx = st.eventos.subscribe();
    let stream = async_stream::stream! {
        loop {
            match rx.recv().await {
                Ok(ev) if ev.org_id == org => {
                    if let Ok(data) = serde_json::to_string(&ev) {
                        yield Ok(Event::default().event(ev.tipo.clone()).data(data));
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

/// `GET /o/{org}/clientes`
pub async fn clientes(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "clientes").await?;
    let clientes = sqlx::query_as::<_, Cliente>("SELECT id, nombre, telefono, email, rfc, tutor, grupo, beca_pct, notas FROM clientes WHERE org_id = ? ORDER BY nombre")
        .bind(&org)
        .fetch_all(&st.db)
        .await?;
    let servicios = sqlx::query_as::<_, Servicio>("SELECT id, nombre, categoria, precio_c, duracion_min FROM servicios WHERE org_id = ? AND activo = 1 ORDER BY categoria, nombre")
        .bind(&org)
        .fetch_all(&st.db)
        .await?;
    web::render(&st, &s, Pagina::org(&o, "clientes"), "clientes.html", context! { clientes, servicios })
}

#[derive(Deserialize)]
pub struct ClienteForm {
    nombre: String,
    #[serde(default)]
    telefono: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    rfc: String,
    #[serde(default)]
    tutor: String,
    #[serde(default)]
    grupo: String,
    #[serde(default)]
    beca_pct: String,
}

/// `POST /o/{org}/clientes`
pub async fn cliente_crear(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Form(f): Form<ClienteForm>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    if f.nombre.trim().is_empty() {
        return Err(AppError::Solicitud("El nombre es obligatorio".into()));
    }
    let tel = if f.telefono.trim().is_empty() {
        String::new()
    } else {
        util::telefono_mx(&f.telefono).ok_or_else(|| AppError::Solicitud("El celular debe tener 10 dígitos".into()))?
    };
    sqlx::query("INSERT INTO clientes (org_id, nombre, telefono, email, rfc, tutor, grupo, beca_pct) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(&o.id)
        .bind(f.nombre.trim())
        .bind(tel)
        .bind(f.email.trim())
        .bind(f.rfc.trim().to_uppercase())
        .bind(f.tutor.trim())
        .bind(f.grupo.trim())
        .bind(f.beca_pct.trim().parse::<i64>().unwrap_or(0).clamp(0, 100))
        .execute(&st.db)
        .await?;
    Ok(Redirect::to(&format!("/o/{}/clientes", o.id)).into_response())
}

#[derive(Deserialize)]
pub struct ClienteTelefonoForm {
    #[serde(default)]
    telefono: String,
}

/// `POST /o/{org}/clientes/{id}/telefono` — registra o cambia el celular de un cliente del negocio
/// (vacío lo quita). Es el número al que llegan sus notificaciones CoDi.
pub async fn cliente_telefono(
    State(st): State<AppState>,
    _s: Sesion,
    Path((org, id)): Path<(String, i64)>,
    Form(f): Form<ClienteTelefonoForm>,
) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "clientes").await?;
    let tel = if f.telefono.trim().is_empty() {
        String::new()
    } else {
        util::telefono_mx(&f.telefono).ok_or_else(|| AppError::Solicitud("El celular debe tener 10 dígitos".into()))?
    };
    let n = sqlx::query("UPDATE clientes SET telefono = ? WHERE id = ? AND org_id = ?").bind(&tel).bind(id).bind(&o.id).execute(&st.db).await?.rows_affected();
    if n == 0 {
        return Err(AppError::NoEncontrado);
    }
    Ok(Redirect::to(&format!("/o/{}/clientes", o.id)).into_response())
}

/// `GET /o/{org}/config`
pub async fn config(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    web::render(&st, &s, Pagina::org(&o, "config"), "config.html", context! { public_url => st.cfg.public_url })
}

#[derive(Deserialize)]
pub struct ConfigForm {
    nombre: String,
    #[serde(default)]
    razon_social: String,
    #[serde(default)]
    rfc: String,
    #[serde(default)]
    giro: String,
}

/// `POST /o/{org}/config` — incluido el cambio de giro: la misma organización cambia de forma.
pub async fn config_guardar(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Form(f): Form<ConfigForm>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    let giro = crate::giros::giro(if f.giro.is_empty() { &o.giro } else { &f.giro });
    sqlx::query("UPDATE orgs SET nombre = ?, razon_social = ?, rfc = ?, giro = ?, color = ?, modo_demo = 0 WHERE id = ?")
        .bind(f.nombre.trim())
        .bind(f.razon_social.trim())
        .bind(f.rfc.trim().to_uppercase())
        .bind(giro.id)
        .bind(giro.color)
        .bind(&o.id)
        .execute(&st.db)
        .await?;
    if giro.id != o.giro {
        crate::demo::catalogo_base(&st.db, &o.id, giro.id).await?;
        st.bitacora(&o.id, "sistema", &format!("✨ Mistique cambió de forma: ahora es {}", giro.nombre), None, None).await;
    }
    Ok(Redirect::to(&format!("/o/{}", o.id)).into_response())
}

#[derive(Deserialize)]
pub struct ClabeForm {
    clabe: String,
    titular: String,
    #[serde(default)]
    persona_moral: Option<String>,
}

/// `POST /o/{org}/config/clabe` — registra la CLABE del negocio en pey (sólo dueño).
pub async fn config_clabe(State(st): State<AppState>, Admin(_s): Admin, Path(org): Path<String>, Form(f): Form<ClabeForm>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    let clabe: String = f.clabe.chars().filter(char::is_ascii_digit).collect();
    if clabe.len() != 18 {
        return Err(AppError::Solicitud("La CLABE debe tener 18 dígitos".into()));
    }
    let r = st
        .pey
        .registrar_cuenta(&o.nombre.chars().take(40).collect::<String>(), f.titular.trim(), &clabe, f.persona_moral.is_some(), &o.rfc)
        .await
        .map_err(|e| AppError::Solicitud(e.to_string()))?;
    sqlx::query("UPDATE orgs SET clabe = ?, pey_bank_account_id = ?, pey_bank_status = ? WHERE id = ?")
        .bind(&clabe)
        .bind(&r.id)
        .bind(&r.codi_status)
        .bind(&o.id)
        .execute(&st.db)
        .await?;
    st.bitacora(&o.id, "sistema", &format!("🏦 CLABE ****{} registrada en pey ({})", &clabe[14..], r.codi_status), None, None).await;
    Ok(Redirect::to(&format!("/o/{}/config", o.id)).into_response())
}

/// `POST /o/{org}/config/clabe/estado` — consulta en pey si la cuenta ya está activa.
pub async fn config_clabe_estado(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    if !o.pey_bank_account_id.is_empty() {
        let r = st.pey.cuenta(&o.pey_bank_account_id).await.map_err(|e| AppError::Solicitud(e.to_string()))?;
        sqlx::query("UPDATE orgs SET pey_bank_status = ? WHERE id = ?").bind(&r.codi_status).bind(&o.id).execute(&st.db).await?;
    }
    Ok(Redirect::to(&format!("/o/{}/config", o.id)).into_response())
}

#[derive(Deserialize)]
pub struct NuevaOrg {
    nombre: String,
    giro: String,
}

/// `POST /nueva` — "¿Qué eres?": crea un negocio y Mistique toma su forma.
pub async fn nueva_org(State(st): State<AppState>, s: Sesion, Form(f): Form<NuevaOrg>) -> Result<Response, AppError> {
    let nombre = f.nombre.trim();
    if nombre.is_empty() || nombre.chars().count() > 80 {
        return Err(AppError::Solicitud("Escribe el nombre del negocio".into()));
    }
    if !st.permitir(&format!("nueva:{}", s.sid), 10, 3600) {
        return Err(AppError::Solicitud("Demasiados negocios nuevos en esta sesión".into()));
    }
    let giro = crate::giros::giro(&f.giro);
    let base: String = nombre
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let base = if base.is_empty() { "negocio".to_string() } else { base.chars().take(40).collect() };
    let mut id = base.clone();
    let mut n = 2;
    while sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM orgs WHERE id = ?").bind(&id).fetch_one(&st.db).await? > 0 {
        id = format!("{base}-{n}");
        n += 1;
    }
    sqlx::query("INSERT INTO orgs (id, nombre, giro, color, modo_demo, creado) VALUES (?, ?, ?, ?, 0, ?)")
        .bind(&id)
        .bind(nombre)
        .bind(giro.id)
        .bind(giro.color)
        .bind(util::ahora_iso())
        .execute(&st.db)
        .await?;
    crate::demo::catalogo_base(&st.db, &id, giro.id).await?;
    crate::demo::usuarios_demo(&st.db).await?;
    st.bitacora(&id, "sistema", &format!("✨ Mistique tomó la forma de {}", giro.nombre), None, None).await;
    Ok(Redirect::to(&format!("/o/{id}?nuevo=1")).into_response())
}

#[derive(Debug, Serialize, FromRow)]
struct Acceso {
    usuario: String,
    clave_demo: String,
    org_id: Option<String>,
    org_nombre: Option<String>,
    giro: Option<String>,
    plugins: Option<String>,
}

/// `GET /accesos` — todas las cuentas y sus claves (sólo el dueño del proyecto).
pub async fn accesos(State(st): State<AppState>, Admin(s): Admin) -> Result<Response, AppError> {
    let cuentas = sqlx::query_as::<_, Acceso>(
        "SELECT u.usuario, u.clave_demo, u.org_id, o.nombre AS org_nombre, o.giro, o.plugins FROM usuarios u LEFT JOIN orgs o ON o.id = u.org_id ORDER BY o.creado, u.id",
    )
    .fetch_all(&st.db)
    .await?;
    web::render(
        &st,
        &s,
        Pagina::global("accesos"),
        "accesos.html",
        context! { cuentas, jurado_usuario => st.cfg.demo_usuario, jurado_clave => st.cfg.demo_clave, admin_clave => st.cfg.admin_clave, public_url => st.cfg.public_url },
    )
}

pub async fn salud() -> &'static str {
    "ok"
}

fn centavos(d: rust_decimal::Decimal) -> i64 {
    use rust_decimal::prelude::ToPrimitive;
    (d * rust_decimal::Decimal::ONE_HUNDRED).round().to_i64().unwrap_or(0)
}
