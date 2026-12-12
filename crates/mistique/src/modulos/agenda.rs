//! Módulo `agenda`: citas médicas (hospital), clases individuales (escuela) y clases o
//! entrenamientos (gimnasio). Una cita nace `por_pagar`; se cobra el anticipo con CoDi (QR,
//! notificación al celular o enlace) y, cuando entra el pago, `cobros::reaccionar` la pasa a
//! `confirmada` sola. La página escucha los eventos en vivo y se repinta al instante.

use axum::Router;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use minijinja::context;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::auth::Sesion;
use crate::cobros::{self, CobroNuevo};
use crate::state::AppState;
use crate::util;
use crate::web::{self, AppError, Pagina};

/// Formato de `citas.inicio` / `citas.fin`.
const FMT: &str = "%Y-%m-%dT%H:%M";
/// Máximo de caracteres del concepto CoDi.
const MAX_CONCEPTO: usize = 40;

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/o/{org}/agenda", get(agenda).post(crear))
        .route("/o/{org}/agenda/{id}/cobro", post(cobrar))
        .route("/o/{org}/agenda/{id}/completar", post(completar))
        .route("/o/{org}/agenda/{id}/cancelar", post(cancelar))
}

// ---------------------------------------------------------------------------------------------
// Vocabulario: la misma agenda habla de "citas" en el hospital y de "clases" en la escuela.

#[derive(Debug, Clone, Serialize)]
struct Vocab {
    cita: &'static str,
    citas: &'static str,
    sala: &'static str,
    sala_ejemplo: &'static str,
}

fn vocab(giro: &str) -> Vocab {
    match giro {
        "escuela" => Vocab { cita: "clase", citas: "clases", sala: "Salón", sala_ejemplo: "Salón 2" },
        "gimnasio" => Vocab { cita: "clase", citas: "clases", sala: "Sala", sala_ejemplo: "Estudio A" },
        _ => Vocab { cita: "cita", citas: "citas", sala: "Consultorio / sala", sala_ejemplo: "Consultorio 3" },
    }
}

// ---------------------------------------------------------------------------------------------
// Datos

#[derive(Debug, Clone, Serialize, FromRow)]
struct CitaFila {
    id: i64,
    cliente_id: i64,
    cliente: String,
    personal_id: Option<i64>,
    personal: Option<String>,
    servicio_id: i64,
    servicio: String,
    inicio: String,
    fin: String,
    sala: String,
    estado: String,
    monto_c: i64,
    cobro_id: Option<String>,
    cobro_estado: Option<String>,
    cobro_canal: Option<String>,
    notas: String,
    /// Minutos desde el inicio de la cuadrícula.
    #[sqlx(skip)]
    top: i64,
    /// Duración visible en minutos.
    #[sqlx(skip)]
    alto: i64,
    /// Carril (citas que se enciman en la misma columna) y total de carriles del grupo.
    #[sqlx(skip)]
    carril: i64,
    #[sqlx(skip)]
    carriles: i64,
    /// Concepto CoDi sugerido (≤ 40 caracteres).
    #[sqlx(skip)]
    concepto: String,
    /// Hay un cobro CoDi pendiente para esta cita.
    #[sqlx(skip)]
    pendiente: bool,
}

const SELECT_CITAS: &str = "SELECT ci.id, ci.cliente_id, cl.nombre AS cliente, ci.personal_id, p.nombre AS personal,
        ci.servicio_id, s.nombre AS servicio, ci.inicio, ci.fin, ci.sala, ci.estado, ci.monto_c,
        co.id AS cobro_id, co.estado AS cobro_estado, co.canal AS cobro_canal, ci.notas
     FROM citas ci
     JOIN clientes cl ON cl.id = ci.cliente_id
     JOIN servicios s ON s.id = ci.servicio_id
     LEFT JOIN personal p ON p.id = ci.personal_id
     LEFT JOIN cobros co ON co.id = COALESCE(ci.cobro_id,
        (SELECT x.id FROM cobros x WHERE x.org_id = ci.org_id AND x.origen_tipo = 'cita' AND x.origen_id = ci.id AND x.estado != 'error'
         ORDER BY x.creado DESC LIMIT 1))";

fn preparar(mut c: CitaFila) -> CitaFila {
    c.concepto = concepto(&c.servicio, &c.cliente);
    c.pendiente = c.estado == "por_pagar" && c.cobro_estado.as_deref() == Some("pendiente");
    c
}

async fn citas_entre(st: &AppState, org: &str, desde: NaiveDate, hasta: NaiveDate) -> Result<Vec<CitaFila>, AppError> {
    let q = format!("{SELECT_CITAS} WHERE ci.org_id = ? AND ci.inicio >= ? AND ci.inicio < ? ORDER BY ci.inicio, ci.id");
    let filas = sqlx::query_as::<_, CitaFila>(&q)
        .bind(org)
        .bind(format!("{desde}T00:00"))
        .bind(format!("{hasta}T00:00"))
        .fetch_all(&st.db)
        .await?;
    Ok(filas.into_iter().map(preparar).collect())
}

async fn cita(st: &AppState, org: &str, id: i64) -> Result<CitaFila, AppError> {
    let q = format!("{SELECT_CITAS} WHERE ci.org_id = ? AND ci.id = ?");
    let c = sqlx::query_as::<_, CitaFila>(&q).bind(org).bind(id).fetch_optional(&st.db).await?.ok_or(AppError::NoEncontrado)?;
    Ok(preparar(c))
}

#[derive(Debug, Serialize, FromRow)]
struct Persona {
    id: i64,
    nombre: String,
    rol: String,
    especialidad: String,
}

#[derive(Debug, Serialize, FromRow)]
struct ClienteOpc {
    id: i64,
    nombre: String,
    grupo: String,
}

#[derive(Debug, Serialize, FromRow)]
struct ServicioOpc {
    id: i64,
    nombre: String,
    categoria: String,
    precio_c: i64,
    duracion_min: i64,
}

#[derive(Debug, Serialize)]
struct Columna {
    titulo: String,
    sub: String,
    iniciales: String,
    personal_id: Option<i64>,
    fecha: String,
    hoy: bool,
    citas: Vec<CitaFila>,
}

#[derive(Debug, Serialize)]
struct Grupo {
    titulo: String,
    fecha: String,
    citas: Vec<CitaFila>,
}

#[derive(Debug, Default, Serialize)]
struct Kpis {
    total: i64,
    canceladas: i64,
    confirmadas: i64,
    por_pagar: i64,
    por_pagar_c: i64,
    agendado_c: i64,
    cobrado_c: i64,
    pct: i64,
}

// ---------------------------------------------------------------------------------------------
// Utilidades de fecha y texto

const DIAS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
const DIAS_CORTOS: [&str; 7] = ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"];
const MESES: [&str; 12] =
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

fn mayuscula(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn fecha_larga(d: NaiveDate) -> String {
    format!("{} {} de {}", mayuscula(DIAS[d.weekday().num_days_from_monday() as usize]), d.day(), MESES[d.month0() as usize])
}

fn rango_semana(lunes: NaiveDate) -> String {
    let dom = lunes + Duration::days(6);
    if lunes.month() == dom.month() {
        format!("{} – {} de {} de {}", lunes.day(), dom.day(), MESES[lunes.month0() as usize], dom.year())
    } else {
        format!("{} de {} – {} de {} de {}", lunes.day(), MESES[lunes.month0() as usize], dom.day(), MESES[dom.month0() as usize], dom.year())
    }
}

/// Minutos desde medianoche de `'YYYY-MM-DDTHH:MM'`.
fn minutos(s: &str) -> i64 {
    let h = s.get(11..13).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    let m = s.get(14..16).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    h * 60 + m
}

/// "Dra. Mariana Ríos" → "MR".
fn iniciales(nombre: &str) -> String {
    nombre.split_whitespace().filter(|p| !p.ends_with('.')).filter_map(|p| p.chars().next()).take(2).flat_map(char::to_uppercase).collect()
}

/// Concepto CoDi corto: "Consulta de pediatría" + "Sofía Hernández Ruiz" → "Consulta pediatría · Sofía H.".
fn concepto(servicio: &str, cliente: &str) -> String {
    let serv = servicio.replace(" de ", " ").replace(" del ", " ");
    let serv = serv.split(" (").next().unwrap_or("").trim().to_string();
    let mut partes = cliente.split_whitespace();
    let corto = match (partes.next(), partes.next()) {
        (Some(n), Some(a)) => match a.chars().next() {
            Some(i) => format!("{n} {i}."),
            None => n.to_string(),
        },
        (Some(n), None) => n.to_string(),
        _ => String::new(),
    };
    if corto.is_empty() {
        return serv.chars().take(MAX_CONCEPTO).collect();
    }
    let max_serv = MAX_CONCEPTO.saturating_sub(corto.chars().count() + 3);
    let serv: String = serv.chars().take(max_serv).collect::<String>().trim_end().to_string();
    if serv.is_empty() { corto.chars().take(MAX_CONCEPTO).collect() } else { format!("{serv} · {corto}") }
}

/// Reparte en carriles las citas que se enciman (para que no se tapen en la cuadrícula).
fn asignar_carriles(citas: &mut [CitaFila]) {
    let mut i = 0;
    while i < citas.len() {
        let mut fin_grupo = citas[i].fin.clone();
        let mut fines: Vec<String> = vec![];
        let mut j = i;
        while j < citas.len() && (j == i || citas[j].inicio < fin_grupo) {
            let carril = match fines.iter().position(|f| *f <= citas[j].inicio) {
                Some(l) => {
                    fines[l] = citas[j].fin.clone();
                    l
                }
                None => {
                    fines.push(citas[j].fin.clone());
                    fines.len() - 1
                }
            };
            citas[j].carril = carril as i64;
            if citas[j].fin > fin_grupo {
                fin_grupo = citas[j].fin.clone();
            }
            j += 1;
        }
        for c in &mut citas[i..j] {
            c.carriles = fines.len() as i64;
        }
        i = j;
    }
}

fn es_administrativo(rol: &str) -> bool {
    let r = rol.to_lowercase();
    ["administra", "direcci", "cocina", "meser", "recepci"].iter().any(|x| r.contains(x))
}

// ---------------------------------------------------------------------------------------------
// GET /o/{org}/agenda?dia=YYYY-MM-DD&vista=dia|semana

#[derive(Debug, Default, Deserialize)]
struct AgendaQ {
    #[serde(default)]
    dia: String,
    #[serde(default)]
    vista: String,
}

async fn agenda(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, Query(q): Query<AgendaQ>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "agenda").await?;
    let giro = o.giro();
    let v = vocab(giro.id);
    let titulo = giro.modulos.iter().find(|m| m.id == "agenda").map(|m| m.titulo).unwrap_or("Agenda");
    let hoy_s = util::hoy();
    let hoy = NaiveDate::parse_from_str(&hoy_s, "%Y-%m-%d").map_err(|e| AppError::Interno(format!("fecha de hoy: {e}")))?;
    let dia = NaiveDate::parse_from_str(q.dia.trim(), "%Y-%m-%d").unwrap_or(hoy);
    let semana = q.vista == "semana";
    let lunes = dia - Duration::days(i64::from(dia.weekday().num_days_from_monday()));
    let (desde, hasta, paso) = if semana { (lunes, lunes + Duration::days(7), 7) } else { (dia, dia + Duration::days(1), 1) };

    let mut citas = citas_entre(&st, &o.id, desde, hasta).await?;

    // KPIs del periodo visible.
    let mut k = Kpis::default();
    for c in &citas {
        match c.estado.as_str() {
            "cancelada" => k.canceladas += 1,
            e => {
                k.total += 1;
                k.agendado_c += c.monto_c;
                if e == "por_pagar" {
                    k.por_pagar += 1;
                    k.por_pagar_c += c.monto_c;
                } else {
                    k.confirmadas += 1;
                }
            }
        }
    }
    k.cobrado_c = sqlx::query_scalar(
        "SELECT COALESCE(SUM(co.monto_c), 0) FROM cobros co JOIN citas ci ON ci.id = co.origen_id
         WHERE co.origen_tipo = 'cita' AND co.estado = 'pagado' AND co.org_id = ?1 AND ci.org_id = ?1 AND ci.inicio >= ?2 AND ci.inicio < ?3",
    )
    .bind(&o.id)
    .bind(format!("{desde}T00:00"))
    .bind(format!("{hasta}T00:00"))
    .fetch_one(&st.db)
    .await?;
    k.pct = if k.agendado_c > 0 { (k.cobrado_c * 100 / k.agendado_c).clamp(0, 100) } else { 0 };

    // Rango de horas de la cuadrícula: 7:00–21:00, ampliado si alguna cita cae fuera.
    let h0 = citas.iter().map(|c| minutos(&c.inicio) / 60).min().unwrap_or(7).min(7);
    let h1 = citas.iter().map(|c| (minutos(&c.fin) + 59) / 60).max().unwrap_or(21).clamp(21, 24);
    for c in &mut citas {
        let ini = minutos(&c.inicio);
        let fin = if c.fin.get(..10) == c.inicio.get(..10) { minutos(&c.fin) } else { h1 * 60 };
        c.top = ini - h0 * 60;
        c.alto = (fin - ini).max(15);
    }

    // Columnas: una por persona del personal (día) o una por día (semana).
    let personal = sqlx::query_as::<_, Persona>("SELECT id, nombre, rol, especialidad FROM personal WHERE org_id = ? AND activo = 1 ORDER BY id")
        .bind(&o.id)
        .fetch_all(&st.db)
        .await?;
    let mut columnas: Vec<Columna> = vec![];
    if semana {
        for i in 0..7 {
            let d = lunes + Duration::days(i);
            let pref = format!("{d}T");
            let mut cs: Vec<CitaFila> = citas.iter().filter(|c| c.inicio.starts_with(&pref)).cloned().collect();
            asignar_carriles(&mut cs);
            columnas.push(Columna {
                titulo: format!("{} {}", DIAS_CORTOS[i as usize], d.day()),
                sub: MESES[d.month0() as usize].chars().take(3).collect(),
                iniciales: String::new(),
                personal_id: None,
                fecha: d.to_string(),
                hoy: d == hoy,
                citas: cs,
            });
        }
    } else {
        for p in &personal {
            let mut cs: Vec<CitaFila> = citas.iter().filter(|c| c.personal_id == Some(p.id)).cloned().collect();
            if cs.is_empty() && es_administrativo(&p.rol) {
                continue;
            }
            asignar_carriles(&mut cs);
            let sub = if p.especialidad.is_empty() { p.rol.clone() } else { p.especialidad.clone() };
            columnas.push(Columna {
                titulo: p.nombre.clone(),
                sub,
                iniciales: iniciales(&p.nombre),
                personal_id: Some(p.id),
                fecha: dia.to_string(),
                hoy: dia == hoy,
                citas: cs,
            });
        }
        let mut sueltas: Vec<CitaFila> =
            citas.iter().filter(|c| c.personal_id.is_none_or(|pid| !personal.iter().any(|p| p.id == pid))).cloned().collect();
        if !sueltas.is_empty() {
            asignar_carriles(&mut sueltas);
            columnas.push(Columna {
                titulo: "Sin asignar".into(),
                sub: String::new(),
                iniciales: "·".into(),
                personal_id: None,
                fecha: dia.to_string(),
                hoy: dia == hoy,
                citas: sueltas,
            });
        }
    }

    // Lista compacta (móvil), agrupada por día.
    let mut lista: Vec<Grupo> = vec![];
    for c in &citas {
        let f = c.inicio.get(..10).unwrap_or("").to_string();
        if lista.last().is_none_or(|g| g.fecha != f) {
            let titulo = NaiveDate::parse_from_str(&f, "%Y-%m-%d").map(fecha_larga).unwrap_or_else(|_| f.clone());
            lista.push(Grupo { titulo, fecha: f, citas: vec![] });
        }
        if let Some(g) = lista.last_mut() {
            g.citas.push(c.clone());
        }
    }

    let horas: Vec<Value> = (h0..=h1).map(|h| json!({ "top": (h - h0) * 60, "etiqueta": format!("{h:02}:00") })).collect();
    let ahora = util::ahora_iso();
    let ahora_min = minutos(&ahora.replace(' ', "T"));
    let ahora_top = (ahora_min >= h0 * 60 && ahora_min <= h1 * 60).then_some(ahora_min - h0 * 60);
    // Hora sugerida para una cita nueva: el siguiente cuarto de hora si es hoy, 09:00 si no.
    let hora_sugerida = if dia == hoy && (7 * 60..20 * 60).contains(&ahora_min) {
        let m = (ahora_min + 14) / 15 * 15;
        format!("{:02}:{:02}", m / 60, m % 60)
    } else {
        "09:00".to_string()
    };

    let clientes = sqlx::query_as::<_, ClienteOpc>("SELECT id, nombre, grupo FROM clientes WHERE org_id = ? ORDER BY nombre")
        .bind(&o.id)
        .fetch_all(&st.db)
        .await?;
    let servicios = sqlx::query_as::<_, ServicioOpc>(
        "SELECT id, nombre, categoria, precio_c, duracion_min FROM servicios WHERE org_id = ? AND activo = 1 AND duracion_min > 0 ORDER BY categoria, nombre",
    )
    .bind(&o.id)
    .fetch_all(&st.db)
    .await?;
    let salas: Vec<String> = sqlx::query_scalar("SELECT DISTINCT sala FROM citas WHERE org_id = ? AND sala != '' ORDER BY sala")
        .bind(&o.id)
        .fetch_all(&st.db)
        .await?;

    let encabezado = if semana { rango_semana(lunes) } else { fecha_larga(dia) };
    let vista = if semana { "semana" } else { "dia" };
    web::render(
        &st,
        &s,
        Pagina::org(&o, "agenda"),
        "agenda.html",
        context! {
            titulo, voc => v, k, columnas, lista, horas, personal, clientes, servicios, salas, hora_sugerida, encabezado, vista,
            dia => dia.to_string(),
            hoy => hoy_s,
            es_hoy => dia == hoy,
            semana_tiene_hoy => semana && (lunes..lunes + Duration::days(7)).contains(&hoy),
            dia_ant => (dia - Duration::days(paso)).to_string(),
            dia_sig => (dia + Duration::days(paso)).to_string(),
            minutos => (h1 - h0) * 60,
            ahora_top,
            num_citas => citas.len(),
        },
    )
}

// ---------------------------------------------------------------------------------------------
// POST /o/{org}/agenda — crear cita (formulario; responde JSON si se pide con Accept: application/json)

#[derive(Debug, Default, Deserialize)]
struct NuevaCita {
    #[serde(default)]
    cliente_id: String,
    #[serde(default)]
    servicio_id: String,
    #[serde(default)]
    personal_id: String,
    #[serde(default)]
    fecha: String,
    #[serde(default)]
    hora: String,
    #[serde(default)]
    sala: String,
    #[serde(default)]
    notas: String,
}

fn quiere_json(h: &HeaderMap) -> bool {
    h.get(header::ACCEPT).and_then(|v| v.to_str().ok()).is_some_and(|a| a.contains("application/json"))
}

fn error_json(e: AppError) -> Response {
    match e {
        AppError::Solicitud(m) => web::json_ok(json!({ "ok": false, "error": m })),
        AppError::NoEncontrado => (StatusCode::NOT_FOUND, axum::Json(json!({ "ok": false, "error": "No encontrado" }))).into_response(),
        otro => {
            let _ = otro.into_response(); // registra el detalle en el log
            web::json_ok(json!({ "ok": false, "error": "Error interno. Intenta de nuevo." }))
        }
    }
}

fn id_de(s: &str, que: &str) -> Result<i64, AppError> {
    s.trim().parse::<i64>().map_err(|_| AppError::Solicitud(format!("Elige {que} de la lista")))
}

/// Valida y guarda la cita. Rechaza traslapes del mismo personal o de la misma sala.
/// Devuelve `(id, fecha)`.
async fn crear_cita(st: &AppState, org: &str, f: &NuevaCita) -> Result<(i64, String), AppError> {
    let o = web::org_con(st, org, "agenda").await?;
    let g = o.giro();
    let v = vocab(g.id);
    let cliente_id = id_de(&f.cliente_id, &format!("un {}", g.cliente))?;
    let servicio_id = id_de(&f.servicio_id, "un servicio")?;
    let personal_id = id_de(&f.personal_id, "a quién atiende")?;

    let cliente: String = sqlx::query_scalar("SELECT nombre FROM clientes WHERE id = ? AND org_id = ?")
        .bind(cliente_id)
        .bind(&o.id)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(|| AppError::Solicitud(format!("Ese {} no existe en {}", g.cliente, o.nombre)))?;
    let (servicio, precio_c, duracion): (String, i64, i64) =
        sqlx::query_as("SELECT nombre, precio_c, duracion_min FROM servicios WHERE id = ? AND org_id = ? AND activo = 1")
            .bind(servicio_id)
            .bind(&o.id)
            .fetch_optional(&st.db)
            .await?
            .ok_or_else(|| AppError::Solicitud("Ese servicio no existe o está inactivo".into()))?;
    if duracion <= 0 {
        return Err(AppError::Solicitud(format!("«{servicio}» no se agenda: no tiene duración")));
    }
    let personal: String = sqlx::query_scalar("SELECT nombre FROM personal WHERE id = ? AND org_id = ? AND activo = 1")
        .bind(personal_id)
        .bind(&o.id)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(|| AppError::Solicitud("Esa persona no forma parte del equipo".into()))?;

    let hora = f.hora.trim().get(..5).unwrap_or("");
    let inicio = NaiveDateTime::parse_from_str(&format!("{}T{hora}", f.fecha.trim()), FMT)
        .map_err(|_| AppError::Solicitud("Escribe una fecha y hora válidas".into()))?;
    let fin = inicio + Duration::minutes(duracion);
    if fin.date() != inicio.date() {
        return Err(AppError::Solicitud(format!("La {} debe terminar el mismo día", v.cita)));
    }
    let (ini_s, fin_s) = (inicio.format(FMT).to_string(), fin.format(FMT).to_string());
    let sala: String = f.sala.trim().chars().take(60).collect();
    let notas: String = f.notas.trim().chars().take(300).collect();

    // Traslapes: [inicio, fin) se cruza con otra cita activa del mismo personal o de la misma sala.
    let choque: Option<(String, String, String, Option<i64>, String)> = sqlx::query_as(
        "SELECT ci.inicio, ci.fin, ci.sala, ci.personal_id, cl.nombre
         FROM citas ci JOIN clientes cl ON cl.id = ci.cliente_id
         WHERE ci.org_id = ?1 AND ci.estado != 'cancelada' AND ci.inicio < ?2 AND ci.fin > ?3
           AND (ci.personal_id = ?4 OR (?5 != '' AND lower(trim(ci.sala)) = lower(?5)))
         ORDER BY (ci.personal_id = ?4) DESC, ci.inicio LIMIT 1",
    )
    .bind(&o.id)
    .bind(&fin_s)
    .bind(&ini_s)
    .bind(personal_id)
    .bind(&sala)
    .fetch_optional(&st.db)
    .await?;
    if let Some((ci, cf, csala, cper, ccli)) = choque {
        let (hi, hf) = (ci.get(11..16).unwrap_or(""), cf.get(11..16).unwrap_or(""));
        return Err(AppError::Solicitud(if cper == Some(personal_id) {
            format!("{personal} ya tiene una {} de {hi} a {hf} ({ccli}). Elige otro horario u otra persona.", v.cita)
        } else {
            format!("«{csala}» ya está ocupado de {hi} a {hf} ({ccli}). Elige otro horario u otro lugar.")
        }));
    }

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO citas (org_id, cliente_id, personal_id, servicio_id, inicio, fin, sala, estado, monto_c, notas, creado)
         VALUES (?, ?, ?, ?, ?, ?, ?, 'por_pagar', ?, ?, ?) RETURNING id",
    )
    .bind(&o.id)
    .bind(cliente_id)
    .bind(personal_id)
    .bind(servicio_id)
    .bind(&ini_s)
    .bind(&fin_s)
    .bind(&sala)
    .bind(precio_c)
    .bind(&notas)
    .bind(util::ahora_iso())
    .fetch_one(&st.db)
    .await?;
    let cuando = format!("{}/{} {}", inicio.day(), inicio.month(), &ini_s[11..16]);
    st.bitacora(&o.id, "agenda", &format!("🗓️ Nueva {} por pagar: {cliente} · {servicio} ({cuando}) con {personal}", v.cita), None, Some(precio_c))
        .await;
    Ok((id, inicio.date().to_string()))
}

async fn crear(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Query(q): Query<AgendaQ>, h: HeaderMap, Form(f): Form<NuevaCita>) -> Response {
    let json = quiere_json(&h);
    match crear_cita(&st, &org, &f).await {
        Ok((id, fecha)) => {
            let vista = if q.vista == "semana" { "&vista=semana" } else { "" };
            let url = format!("/o/{org}/agenda?dia={fecha}{vista}");
            if json { web::json_ok(json!({ "ok": true, "id": id, "url": url })) } else { Redirect::to(&url).into_response() }
        }
        Err(e) if json => error_json(e),
        Err(e) => e.into_response(),
    }
}

// ---------------------------------------------------------------------------------------------
// POST /o/{org}/agenda/{id}/cobro — cobra el anticipo con CoDi y liga el cobro a la cita

#[derive(Debug, Deserialize)]
struct CobroCita {
    canal: String,
    #[serde(default)]
    telefono: String,
    /// Anticipo (por defecto, el total de la cita).
    #[serde(default)]
    monto_c: Option<i64>,
    /// `true` = crear otro cobro aunque ya haya uno pendiente (p. ej. cambiar de canal).
    #[serde(default)]
    nuevo: bool,
}

async fn cobrar_cita(st: &AppState, s: &Sesion, org: &str, id: i64, b: CobroCita) -> Result<Value, AppError> {
    let o = web::org_con(st, org, "agenda").await?;
    let v = vocab(o.giro().id);
    let c = cita(st, &o.id, id).await?;
    match c.estado.as_str() {
        "por_pagar" => {}
        "confirmada" => return Err(AppError::Solicitud(format!("Esta {} ya está pagada y confirmada", v.cita))),
        "completada" => return Err(AppError::Solicitud(format!("Esta {} ya se completó", v.cita))),
        _ => return Err(AppError::Solicitud(format!("Esta {} está cancelada", v.cita))),
    }
    if c.pendiente
        && !b.nuevo
        && let Some(cid) = &c.cobro_id
    {
        return Ok(json!({ "ok": true, "existente": true, "id": cid, "url": format!("/o/{}/cobros/{cid}", o.id), "canal": c.cobro_canal }));
    }
    let monto_c = b.monto_c.unwrap_or(c.monto_c);
    if monto_c <= 0 || monto_c > c.monto_c {
        return Err(AppError::Solicitud(format!("El anticipo debe estar entre $0.01 y {}", util::pesos(c.monto_c))));
    }
    let cobro = cobros::crear(
        st,
        CobroNuevo {
            org_id: o.id.clone(),
            canal: b.canal,
            monto_c,
            concepto: c.concepto.clone(),
            // Sólo el celular escrito en este momento; nunca uno guardado.
            telefono: b.telefono,
            cliente_id: Some(c.cliente_id),
            origen_tipo: "cita".into(),
            origen_id: Some(c.id),
            expira_seg: 0,
            quien: s.sid.clone(),
        },
    )
    .await?;
    sqlx::query("UPDATE citas SET cobro_id = ? WHERE id = ? AND org_id = ?").bind(&cobro.id).bind(c.id).bind(&o.id).execute(&st.db).await?;
    Ok(json!({
        "ok": true,
        "existente": false,
        "id": cobro.id,
        "url": format!("/o/{}/cobros/{}", o.id, cobro.id),
        "canal": cobro.canal,
        "link": cobro.link_url,
    }))
}

async fn cobrar(State(st): State<AppState>, s: Sesion, Path((org, id)): Path<(String, i64)>, axum::Json(b): axum::Json<CobroCita>) -> Response {
    match cobrar_cita(&st, &s, &org, id, b).await {
        Ok(v) => web::json_ok(v),
        Err(e) => error_json(e),
    }
}

// ---------------------------------------------------------------------------------------------
// POST /o/{org}/agenda/{id}/completar · /cancelar

async fn cambiar_estado(st: &AppState, org: &str, id: i64, nuevo: &str) -> Result<String, AppError> {
    let o = web::org_con(st, org, "agenda").await?;
    let v = vocab(o.giro().id);
    let c = cita(st, &o.id, id).await?;
    if !matches!(c.estado.as_str(), "por_pagar" | "confirmada") {
        return Err(AppError::Solicitud(format!("Esta {} ya está {}", v.cita, c.estado.replace('_', " "))));
    }
    sqlx::query("UPDATE citas SET estado = ? WHERE id = ? AND org_id = ? AND estado IN ('por_pagar', 'confirmada')")
        .bind(nuevo)
        .bind(c.id)
        .bind(&o.id)
        .execute(&st.db)
        .await?;
    let hora = c.inicio.get(11..16).unwrap_or("");
    let msg = if nuevo == "completada" {
        format!("✔️ {} completada: {} · {} ({hora})", mayuscula(v.cita), c.cliente, c.servicio)
    } else {
        format!("✖️ {} cancelada: {} · {} ({hora})", mayuscula(v.cita), c.cliente, c.servicio)
    };
    st.bitacora(&o.id, "agenda", &msg, c.cobro_id.as_deref(), None).await;
    Ok(c.inicio.get(..10).unwrap_or("").to_string())
}

fn volver(org: &str, dia: &str, q: &AgendaQ) -> Response {
    let vista = if q.vista == "semana" { "&vista=semana" } else { "" };
    Redirect::to(&format!("/o/{org}/agenda?dia={dia}{vista}")).into_response()
}

async fn completar(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>, Query(q): Query<AgendaQ>) -> Result<Response, AppError> {
    let dia = cambiar_estado(&st, &org, id, "completada").await?;
    Ok(volver(&org, &dia, &q))
}

async fn cancelar(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>, Query(q): Query<AgendaQ>) -> Result<Response, AppError> {
    let dia = cambiar_estado(&st, &org, id, "cancelada").await?;
    Ok(volver(&org, &dia, &q))
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    const H: &str = "hospital-valle-alto";

    async fn pedir(st: &AppState, req: Request<Body>) -> (StatusCode, HeaderMap, String) {
        let r = crate::app(st.clone()).oneshot(req).await.unwrap();
        let (code, headers) = (r.status(), r.headers().clone());
        let b = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        (code, headers, String::from_utf8_lossy(&b).into_owned())
    }

    async fn get(st: &AppState, url: &str) -> (StatusCode, String) {
        let (ck, _) = crate::pruebas::cookie(st, "jurado");
        let (c, _, b) = pedir(st, Request::get(url).header("cookie", ck).body(Body::empty()).unwrap()).await;
        (c, b)
    }

    async fn post(st: &AppState, url: &str, tipo: &str, cuerpo: String) -> (StatusCode, HeaderMap, String) {
        let (ck, csrf) = crate::pruebas::cookie(st, "jurado");
        let req = Request::post(url)
            .header("cookie", ck)
            .header("x-csrf", csrf)
            .header("content-type", tipo)
            .header("accept", "application/json")
            .body(Body::from(cuerpo))
            .unwrap();
        pedir(st, req).await
    }

    async fn id(st: &AppState, tabla: &str, nombre: &str) -> i64 {
        sqlx::query_scalar(&format!("SELECT id FROM {tabla} WHERE org_id = ? AND nombre = ?")).bind(H).bind(nombre).fetch_one(&st.db).await.unwrap()
    }

    fn manana() -> String {
        (NaiveDate::parse_from_str(&util::hoy(), "%Y-%m-%d").unwrap() + Duration::days(1)).to_string()
    }

    #[test]
    fn concepto_corto_para_codi() {
        assert_eq!(concepto("Consulta de pediatría", "Sofía Hernández Ruiz"), "Consulta pediatría · Sofía H.");
        let largo = concepto("Química sanguínea (laboratorio externo) con muchas palabras extra", "Maximiliano Altamirano");
        assert!(largo.chars().count() <= MAX_CONCEPTO, "{largo}");
        assert!(largo.ends_with("Maximiliano A."), "{largo}");
        assert_eq!(concepto("Clase de yoga", "Bruno"), "Clase yoga · Bruno");
        assert_eq!(iniciales("Dra. Mariana Ríos"), "MR");
    }

    #[test]
    fn carriles_de_citas_encimadas() {
        let base = || CitaFila {
            id: 0, cliente_id: 0, cliente: String::new(), personal_id: None, personal: None, servicio_id: 0, servicio: String::new(),
            inicio: String::new(), fin: String::new(), sala: String::new(), estado: String::new(), monto_c: 0, cobro_id: None,
            cobro_estado: None, cobro_canal: None, notas: String::new(), top: 0, alto: 0, carril: 0, carriles: 0,
            concepto: String::new(), pendiente: false,
        };
        let mut v: Vec<CitaFila> = [("10:00", "10:30"), ("10:15", "10:45"), ("10:30", "11:00"), ("12:00", "12:30")]
            .iter()
            .map(|(i, f)| CitaFila { inicio: format!("2026-12-10T{i}"), fin: format!("2026-12-10T{f}"), ..base() })
            .collect();
        asignar_carriles(&mut v);
        assert_eq!(v.iter().map(|c| (c.carril, c.carriles)).collect::<Vec<_>>(), vec![(0, 2), (1, 2), (0, 2), (0, 1)]);
    }

    #[tokio::test]
    async fn paginas_por_giro() {
        let st = crate::pruebas::estado().await;
        let (c, b) = get(&st, &format!("/o/{H}/agenda")).await;
        assert_eq!(c, StatusCode::OK, "{b}");
        assert!(b.contains("Agenda de citas") && b.contains("Personal médico") && b.contains("paciente"));
        assert!(b.contains("Sofía Hernández Ruiz") && b.contains("Dra. Mariana Ríos"));
        assert!(b.contains("Consulta pediatría · Sofía H."));
        let (c, b) = get(&st, &format!("/o/{H}/agenda?vista=semana")).await;
        assert_eq!(c, StatusCode::OK, "{b}");

        let (c, b) = get(&st, &format!("/o/colegio-aurora/agenda?dia={}", manana())).await;
        assert_eq!(c, StatusCode::OK, "{b}");
        assert!(b.contains("Clases individuales") && b.contains("Docentes") && b.contains("alumno"));
        assert!(b.contains("Mateo Aguilar Sánchez") && b.contains("Mtra. Lucía Benítez"));

        let (c, b) = get(&st, "/o/pulso-estudio/agenda?dia=no-es-fecha").await;
        assert_eq!(c, StatusCode::OK, "{b}");
        assert!(b.contains("Entrenadores"));

        let (c, _) = get(&st, "/o/la-frontera-cocina/agenda").await;
        assert_eq!(c, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn rechaza_traslapes_de_personal_y_sala() {
        let st = crate::pruebas::estado().await;
        let hoy = util::hoy();
        let rios = id(&st, "personal", "Dra. Mariana Ríos").await;
        let cortes = id(&st, "personal", "Dr. Iván Cortés").await;
        let pedia = id(&st, "servicios", "Consulta de pediatría").await;
        let hospi = id(&st, "servicios", "Día de hospitalización (habitación estándar)").await;
        let emilio = id(&st, "clientes", "Emilio Navarro Gil").await;
        let nueva = |per: i64, serv: i64, hora: &str, sala: &str| NuevaCita {
            cliente_id: emilio.to_string(),
            servicio_id: serv.to_string(),
            personal_id: per.to_string(),
            fecha: hoy.clone(),
            hora: hora.into(),
            sala: sala.into(),
            notas: String::new(),
        };
        // La Dra. Ríos tiene cita hoy de 10:00 a 10:30 en el Consultorio 3.
        match crear_cita(&st, H, &nueva(rios, pedia, "10:15", "Consultorio 9")).await {
            Err(AppError::Solicitud(m)) => assert!(m.contains("Dra. Mariana Ríos ya tiene una cita de 10:00 a 10:30"), "{m}"),
            otro => panic!("esperaba traslape de personal: {otro:?}"),
        }
        match crear_cita(&st, H, &nueva(cortes, pedia, "09:45", " consultorio 3 ")).await {
            Err(AppError::Solicitud(m)) => assert!(m.contains("ya está ocupado de 10:00 a 10:30"), "{m}"),
            otro => panic!("esperaba traslape de sala: {otro:?}"),
        }
        match crear_cita(&st, H, &nueva(cortes, hospi, "13:00", "")).await {
            Err(AppError::Solicitud(m)) => assert!(m.contains("no se agenda"), "{m}"),
            otro => panic!("esperaba servicio sin duración: {otro:?}"),
        }
        // Contigua (10:30–11:00) en la misma sala: válida.
        let (nid, dia) = crear_cita(&st, H, &nueva(cortes, pedia, "10:30", "Consultorio 3")).await.unwrap();
        assert_eq!(dia, hoy);
        let (ini, fin, estado, monto): (String, String, String, i64) =
            sqlx::query_as("SELECT inicio, fin, estado, monto_c FROM citas WHERE id = ?").bind(nid).fetch_one(&st.db).await.unwrap();
        assert_eq!((ini, fin, estado.as_str(), monto), (format!("{hoy}T10:30"), format!("{hoy}T11:00"), "por_pagar", 85000));
        // Una cancelada ya no bloquea el horario.
        sqlx::query("UPDATE citas SET estado = 'cancelada' WHERE id = ?").bind(nid).execute(&st.db).await.unwrap();
        crear_cita(&st, H, &nueva(cortes, pedia, "10:40", "Consultorio 3")).await.unwrap();
    }

    #[tokio::test]
    async fn flujo_http_crear_cobrar_y_cerrar() {
        let st = crate::pruebas::estado().await;
        let hoy = util::hoy();
        let rios = id(&st, "personal", "Dra. Mariana Ríos").await;
        let pedia = id(&st, "servicios", "Consulta de pediatría").await;
        let regina = id(&st, "clientes", "Regina Fuentes Lara").await;
        let form = |hora: &str| format!("cliente_id={regina}&servicio_id={pedia}&personal_id={rios}&fecha={hoy}&hora={hora}&sala=Consultorio+5");
        let url = format!("/o/{H}/agenda");
        const FORM: &str = "application/x-www-form-urlencoded";

        // Sin token CSRF: rechazada.
        let (ck, _) = crate::pruebas::cookie(&st, "jurado");
        let (c, _, _) = pedir(&st, Request::post(&url).header("cookie", ck).header("content-type", FORM).body(Body::from(form("18:00"))).unwrap()).await;
        assert_eq!(c, StatusCode::FORBIDDEN);

        let (c, _, b) = post(&st, &url, FORM, form("18:00")).await;
        assert_eq!(c, StatusCode::OK);
        let r: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(r["ok"], true, "{b}");
        let cid = r["id"].as_i64().unwrap();
        let (_, _, b) = post(&st, &url, FORM, form("18:10")).await;
        let r: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("ya tiene una cita"), "{b}");

        // Cobro: sin llave de pey falla con mensaje claro y la cita no queda ligada.
        let cobro_url = format!("/o/{H}/agenda/{cid}/cobro");
        let (_, _, b) = post(&st, &cobro_url, "application/json", json!({ "canal": "pn", "telefono": "55-12" }).to_string()).await;
        assert!(b.contains("10 dígitos"), "{b}");
        let (_, _, b) = post(&st, &cobro_url, "application/json", json!({ "canal": "qr" }).to_string()).await;
        let r: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("llave de pey"), "{b}");
        let ligado: Option<String> = sqlx::query_scalar("SELECT cobro_id FROM citas WHERE id = ?").bind(cid).fetch_one(&st.db).await.unwrap();
        assert!(ligado.is_none());

        // Con un cobro pendiente ligado, se reutiliza en vez de crear otro.
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, origen_tipo, origen_id) VALUES ('CP1', ?, 'qr', 85000, 1, 'Consulta', 'cita', ?)")
            .bind(H)
            .bind(cid)
            .execute(&st.db)
            .await
            .unwrap();
        sqlx::query("UPDATE citas SET cobro_id = 'CP1' WHERE id = ?").bind(cid).execute(&st.db).await.unwrap();
        let (_, _, b) = post(&st, &cobro_url, "application/json", json!({ "canal": "qr" }).to_string()).await;
        let r: Value = serde_json::from_str(&b).unwrap();
        assert_eq!((r["ok"].as_bool(), r["existente"].as_bool()), (Some(true), Some(true)), "{b}");
        assert_eq!(r["url"], format!("/o/{H}/cobros/CP1"));
        let (_, pag) = get(&st, &format!("/o/{H}/agenda")).await;
        assert!(pag.contains(&format!("/o/{H}/cobros/CP1")), "la página enlaza al cobro en curso");

        // Completar y cancelar.
        let (c, h, _) = post(&st, &format!("/o/{H}/agenda/{cid}/completar?vista=semana"), FORM, String::new()).await;
        assert_eq!(c, StatusCode::SEE_OTHER);
        assert_eq!(h["location"], format!("/o/{H}/agenda?dia={hoy}&vista=semana"));
        let (c, _, _) = post(&st, &format!("/o/{H}/agenda/{cid}/cancelar"), FORM, String::new()).await;
        assert_eq!(c, StatusCode::BAD_REQUEST, "una completada ya no se cancela");
        let otra: i64 = sqlx::query_scalar("SELECT id FROM citas WHERE org_id = ? AND estado = 'por_pagar' ORDER BY id LIMIT 1").bind(H).fetch_one(&st.db).await.unwrap();
        let (c, _, _) = post(&st, &format!("/o/{H}/agenda/{otra}/cancelar"), FORM, String::new()).await;
        assert_eq!(c, StatusCode::SEE_OTHER);
        let e: String = sqlx::query_scalar("SELECT estado FROM citas WHERE id = ?").bind(otra).fetch_one(&st.db).await.unwrap();
        assert_eq!(e, "cancelada");

        // Otra organización sin agenda: 404 también en las acciones.
        let (c, _, _) = post(&st, &format!("/o/la-frontera-cocina/agenda/{otra}/cancelar"), FORM, String::new()).await;
        assert_eq!(c, StatusCode::NOT_FOUND);
    }
}
