//! Módulo `egresos`: nómina, transferencias, servicios externos (laboratorio, imagenología
//! subrogada) y proveedores. Mistique registra, programa y concilia; la dispersión la hace la
//! banca empresarial del negocio con el layout que exportamos (la API de pey no tiene pagos de
//! salida y Mistique nunca transmite dinero).

use axum::Router;
use axum::extract::{Form, Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use minijinja::context;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use super::cargos::{fecha_valida, nombre_periodo, periodo_valido};
use crate::auth::Sesion;
use crate::config::parse_centavos;
use crate::state::AppState;
use crate::util::{self, pesos};
use crate::web::{self, AppError, Org, Pagina};

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/o/{org}/egresos", get(lista).post(crear))
        .route("/o/{org}/egresos/nomina", post(nomina))
        .route("/o/{org}/egresos/layout.csv", get(layout))
        .route("/o/{org}/egresos/{id}/pagado", post(pagado))
        .route("/o/{org}/egresos/{id}/clabe", post(clabe))
}

/// (tipo, título, ícono) en el orden en que se muestran.
const TIPOS: [(&str, &str, &str); 4] = [
    ("nomina", "Nómina", "💼"),
    ("servicio_externo", "Servicios externos", "✚"),
    ("transferencia", "Transferencias", "⇄"),
    ("proveedor", "Proveedores", "▣"),
];

fn titulo_tipo(o: &Org, tipo: &str) -> &'static str {
    match (o.giro.as_str(), tipo) {
        ("hospital", "servicio_externo") => "Servicios externos subrogados",
        ("escuela", "nomina") => "Nómina docente",
        _ => TIPOS.iter().find(|t| t.0 == tipo).map(|t| t.1).unwrap_or("Otros"),
    }
}

// ---------------------------------------------------------------------------------------------
// CLABE
// ---------------------------------------------------------------------------------------------

/// CLABE de 18 dígitos con dígito verificador correcto (pesos 3, 7, 1 módulo 10).
pub(crate) fn clabe_valida(c: &str) -> bool {
    if c.len() != 18 || !c.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let d: Vec<u32> = c.bytes().map(|b| u32::from(b - b'0')).collect();
    let suma: u32 = d[..17].iter().zip([3u32, 7, 1].iter().cycle()).map(|(x, w)| (x * w) % 10).sum();
    (10 - suma % 10) % 10 == d[17]
}

/// Banco por los primeros 3 dígitos de la CLABE (los más comunes).
fn banco(c: &str) -> &'static str {
    match c.get(..3).unwrap_or("") {
        "002" => "Banamex",
        "012" => "BBVA",
        "014" => "Santander",
        "021" => "HSBC",
        "030" => "BanBajío",
        "036" => "Inbursa",
        "044" => "Scotiabank",
        "058" => "Banregio",
        "072" => "Banorte",
        "127" => "Banco Azteca",
        "137" => "BanCoppel",
        "138" => "Ualá",
        "646" => "STP",
        "638" => "Nu México",
        "722" => "Mercado Pago",
        _ => "Banco",
    }
}

fn limpiar_clabe(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

// ---------------------------------------------------------------------------------------------
// Lista
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
pub struct Filtro {
    #[serde(default)]
    mes: String,
    #[serde(default)]
    hecho: String,
    #[serde(default)]
    n: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
struct Egreso {
    id: i64,
    tipo: String,
    beneficiario: String,
    clabe: String,
    concepto: String,
    monto_c: i64,
    fecha: String,
    estado: String,
    referencia: String,
    personal_id: Option<i64>,
}

#[derive(Debug, Serialize)]
struct EgresoVista {
    #[serde(flatten)]
    e: Egreso,
    banco: &'static str,
    clabe_ok: bool,
}

#[derive(Debug, Serialize)]
struct Grupo {
    tipo: &'static str,
    titulo: &'static str,
    icono: &'static str,
    total_c: i64,
    programado_c: i64,
    filas: Vec<EgresoVista>,
}

#[derive(Debug, Serialize, FromRow)]
struct Kpis {
    total: i64,
    nomina: i64,
    externos: i64,
    pagado: i64,
    programado: i64,
    n_programados: i64,
    sin_clabe: i64,
}

/// Ingresos CoDi del mes: suma de cobros pagados (`monto_c`) de la organización.
pub(crate) async fn ingresos_codi(st: &AppState, org: &str, mes: &str) -> Result<(i64, i64), AppError> {
    Ok(sqlx::query_as(
        "SELECT COALESCE(SUM(monto_c), 0), COUNT(*) FROM cobros WHERE org_id = ? AND estado = 'pagado' AND substr(pagado_en, 1, 7) = ?",
    )
    .bind(org)
    .bind(mes)
    .fetch_one(&st.db)
    .await?)
}

fn titulo_modulo(o: &Org) -> &'static str {
    o.giro().modulos.iter().find(|m| m.id == "egresos").map(|m| m.titulo).unwrap_or("Egresos")
}

/// `GET /o/{org}/egresos?mes=YYYY-MM`
async fn lista(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, Query(f): Query<Filtro>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "egresos").await?;
    let hoy = util::hoy();
    let mes_actual = hoy[..7].to_string();
    let mes = if periodo_valido(&f.mes) { f.mes.clone() } else { mes_actual.clone() };
    let egresos = sqlx::query_as::<_, Egreso>(
        "SELECT id, tipo, beneficiario, clabe, concepto, monto_c, fecha, estado, referencia, personal_id
         FROM egresos WHERE org_id = ? AND substr(fecha, 1, 7) = ? ORDER BY fecha, beneficiario, id",
    )
    .bind(&o.id)
    .bind(&mes)
    .fetch_all(&st.db)
    .await?;
    let mut grupos: Vec<Grupo> = Vec::new();
    for (tipo, _, icono) in TIPOS {
        let filas: Vec<EgresoVista> = egresos
            .iter()
            .filter(|e| e.tipo == tipo)
            .map(|e| EgresoVista { banco: banco(&e.clabe), clabe_ok: clabe_valida(&e.clabe), e: e.clone() })
            .collect();
        if filas.is_empty() {
            continue;
        }
        grupos.push(Grupo {
            tipo,
            titulo: titulo_tipo(&o, tipo),
            icono,
            total_c: filas.iter().map(|f| f.e.monto_c).sum(),
            programado_c: filas.iter().filter(|f| f.e.estado == "programado").map(|f| f.e.monto_c).sum(),
            filas,
        });
    }
    let k = sqlx::query_as::<_, Kpis>(
        "SELECT
            COALESCE(SUM(monto_c), 0) AS total,
            COALESCE(SUM(CASE WHEN tipo = 'nomina' THEN monto_c END), 0) AS nomina,
            COALESCE(SUM(CASE WHEN tipo = 'servicio_externo' THEN monto_c END), 0) AS externos,
            COALESCE(SUM(CASE WHEN estado = 'pagado' THEN monto_c END), 0) AS pagado,
            COALESCE(SUM(CASE WHEN estado = 'programado' THEN monto_c END), 0) AS programado,
            COALESCE(SUM(CASE WHEN estado = 'programado' THEN 1 ELSE 0 END), 0) AS n_programados,
            COALESCE(SUM(CASE WHEN estado = 'programado' AND length(clabe) <> 18 THEN 1 ELSE 0 END), 0) AS sin_clabe
         FROM egresos WHERE org_id = ? AND substr(fecha, 1, 7) = ?",
    )
    .bind(&o.id)
    .bind(&mes)
    .fetch_one(&st.db)
    .await?;
    let (ingresos, n_ingresos) = ingresos_codi(&st, &o.id, &mes).await?;
    let flujo = ingresos - k.pagado;
    // Barras de comparación ingresos vs. egresos pagados.
    let mayor = ingresos.max(k.pagado).max(1);
    let barra_ing = ingresos * 100 / mayor;
    let barra_egr = k.pagado * 100 / mayor;
    let n_personal: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM personal WHERE org_id = ? AND activo = 1 AND salario_c > 0")
        .bind(&o.id)
        .fetch_one(&st.db)
        .await?;
    let beneficiarios: Vec<String> = sqlx::query_scalar("SELECT DISTINCT beneficiario FROM egresos WHERE org_id = ? AND tipo <> 'nomina' ORDER BY beneficiario LIMIT 40")
        .bind(&o.id)
        .fetch_all(&st.db)
        .await?;
    let quincena = if mes == mes_actual && hoy[8..].parse::<u32>().unwrap_or(1) > 15 { 2 } else { 1 };
    let n: i64 = f.n.parse().unwrap_or(0);
    let aviso = match f.hecho.as_str() {
        "nomina" if n > 0 => format!("Nómina programada para {n} persona(s). Descarga el layout y súbelo a tu banca empresarial."),
        "nomina" => "Esa quincena ya estaba programada; no se duplicó a nadie.".to_string(),
        "nuevo" => "Egreso programado.".to_string(),
        "pagado" => "Pago registrado con su clave de rastreo SPEI: queda conciliado.".to_string(),
        "clabe" => "CLABE guardada.".to_string(),
        _ => String::new(),
    };
    let externos_ayuda = if o.giro == "hospital" { "Laboratorio, imagenología subrogada, ambulancias" } else { "Servicios contratados a terceros" };
    web::render(
        &st,
        &s,
        Pagina::org(&o, "egresos"),
        "egresos.html",
        context! {
            titulo => titulo_modulo(&o),
            grupos, k, ingresos, n_ingresos, flujo, barra_ing, barra_egr, mes, hoy, quincena, n_personal,
            beneficiarios, aviso, externos_ayuda,
            nombre_mes => nombre_periodo(&mes),
            es_actual => mes == mes_actual,
            fecha_defecto => if mes == mes_actual { hoy.clone() } else { format!("{mes}-01") },
        },
    )
}

// ---------------------------------------------------------------------------------------------
// Nómina quincenal
// ---------------------------------------------------------------------------------------------

/// Último día del mes `YYYY-MM`.
fn ultimo_dia(mes: &str) -> Option<String> {
    let d = chrono::NaiveDate::parse_from_str(&format!("{mes}-01"), "%Y-%m-%d").ok()?;
    let fin = d.checked_add_months(chrono::Months::new(1))?.pred_opt()?;
    Some(fin.format("%Y-%m-%d").to_string())
}

/// Programa la nómina de una quincena: un egreso por persona activa (salario mensual / 2).
/// Idempotente por (persona, fecha). Devuelve (nuevos, total de la quincena, fecha).
pub(crate) async fn generar_nomina(st: &AppState, org: &str, mes: &str, quincena: u8) -> Result<(u64, i64, String), AppError> {
    if !periodo_valido(mes) {
        return Err(AppError::Solicitud("El mes debe tener el formato AAAA-MM".into()));
    }
    let fecha = match quincena {
        1 => format!("{mes}-15"),
        2 => ultimo_dia(mes).ok_or_else(|| AppError::Solicitud("Mes inválido".into()))?,
        _ => return Err(AppError::Solicitud("La quincena debe ser 1 o 2".into())),
    };
    let concepto = format!("Nómina {quincena}.ª quincena de {}", nombre_periodo(mes));
    let r = sqlx::query(
        "INSERT INTO egresos (org_id, tipo, beneficiario, clabe, concepto, monto_c, fecha, personal_id, creado)
         SELECT p.org_id, 'nomina', p.nombre, p.clabe, ?1, p.salario_c / 2, ?2, p.id, ?3
         FROM personal p
         WHERE p.org_id = ?4 AND p.activo = 1 AND p.salario_c > 0
           AND NOT EXISTS (SELECT 1 FROM egresos e WHERE e.org_id = p.org_id AND e.personal_id = p.id AND e.fecha = ?2 AND e.tipo = 'nomina')
         ORDER BY p.id",
    )
    .bind(&concepto)
    .bind(&fecha)
    .bind(util::ahora_iso())
    .bind(org)
    .execute(&st.db)
    .await?;
    let total: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(monto_c), 0) FROM egresos WHERE org_id = ? AND tipo = 'nomina' AND fecha = ?")
        .bind(org)
        .bind(&fecha)
        .fetch_one(&st.db)
        .await?;
    Ok((r.rows_affected(), total, fecha))
}

#[derive(Debug, Deserialize)]
pub struct NominaForm {
    #[serde(default)]
    mes: String,
    #[serde(default)]
    quincena: String,
}

/// `POST /o/{org}/egresos/nomina`
async fn nomina(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Form(f): Form<NominaForm>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "egresos").await?;
    let mes = if f.mes.trim().is_empty() { util::hoy()[..7].to_string() } else { f.mes.trim().to_string() };
    let q: u8 = f.quincena.trim().parse().unwrap_or(1);
    let (n, total, fecha) = generar_nomina(&st, &o.id, &mes, q).await?;
    if n > 0 {
        st.bitacora(
            &o.id,
            "egreso",
            &format!("💼 Nómina de la {q}.ª quincena de {} programada: {n} persona(s) · {} (pago {})", nombre_periodo(&mes), pesos(total), &fecha[8..]),
            None,
            None,
        )
        .await;
    }
    Ok(Redirect::to(&format!("/o/{}/egresos?mes={mes}&hecho=nomina&n={n}", o.id)).into_response())
}

// ---------------------------------------------------------------------------------------------
// Alta, pago y CLABE
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct EgresoForm {
    #[serde(default)]
    tipo: String,
    #[serde(default)]
    beneficiario: String,
    #[serde(default)]
    clabe: String,
    #[serde(default)]
    concepto: String,
    #[serde(default)]
    monto: String,
    #[serde(default)]
    fecha: String,
}

/// `POST /o/{org}/egresos` — transferencia, servicio externo, proveedor (o nómina extraordinaria).
async fn crear(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Form(f): Form<EgresoForm>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "egresos").await?;
    let tipo = f.tipo.trim();
    if !TIPOS.iter().any(|t| t.0 == tipo) {
        return Err(AppError::Solicitud("Elige el tipo de egreso".into()));
    }
    let beneficiario = f.beneficiario.trim();
    if beneficiario.is_empty() || beneficiario.chars().count() > 80 {
        return Err(AppError::Solicitud("Escribe el beneficiario (máximo 80 caracteres)".into()));
    }
    let concepto = f.concepto.trim();
    if concepto.is_empty() || concepto.chars().count() > 120 {
        return Err(AppError::Solicitud("Escribe el concepto (máximo 120 caracteres)".into()));
    }
    let monto = parse_centavos(&f.monto).filter(|m| *m > 0 && *m <= 10_000_000_000).ok_or_else(|| AppError::Solicitud("Escribe un monto válido".into()))?;
    let clabe = limpiar_clabe(&f.clabe);
    if !clabe.is_empty() && !clabe_valida(&clabe) {
        return Err(AppError::Solicitud("La CLABE no es válida: deben ser 18 dígitos con dígito verificador correcto".into()));
    }
    let fecha = if f.fecha.trim().is_empty() { util::hoy() } else { f.fecha.trim().to_string() };
    if !fecha_valida(&fecha) {
        return Err(AppError::Solicitud("La fecha no es válida".into()));
    }
    sqlx::query("INSERT INTO egresos (org_id, tipo, beneficiario, clabe, concepto, monto_c, fecha, creado) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(&o.id)
        .bind(tipo)
        .bind(beneficiario)
        .bind(&clabe)
        .bind(concepto)
        .bind(monto)
        .bind(&fecha)
        .bind(util::ahora_iso())
        .execute(&st.db)
        .await?;
    st.bitacora(&o.id, "egreso", &format!("🗓 Egreso programado: {beneficiario} · {} ({})", pesos(monto), titulo_tipo(&o, tipo).to_lowercase()), None, None)
        .await;
    Ok(Redirect::to(&format!("/o/{}/egresos?mes={}&hecho=nuevo", o.id, &fecha[..7])).into_response())
}

#[derive(Debug, Deserialize)]
pub struct PagadoForm {
    #[serde(default)]
    referencia: String,
}

/// Clave de rastreo SPEI: alfanumérica, hasta 30 caracteres.
fn rastreo_valido(r: &str) -> bool {
    !r.is_empty() && r.len() <= 30 && r.chars().all(|c| c.is_ascii_alphanumeric())
}

/// `POST /o/{org}/egresos/{id}/pagado` — registra la clave de rastreo SPEI que dio el banco.
async fn pagado(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>, Form(f): Form<PagadoForm>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "egresos").await?;
    let referencia: String = f.referencia.trim().to_uppercase();
    if !rastreo_valido(&referencia) {
        return Err(AppError::Solicitud("Escribe la clave de rastreo SPEI (letras y números, máximo 30)".into()));
    }
    let e = sqlx::query_as::<_, Egreso>(
        "SELECT id, tipo, beneficiario, clabe, concepto, monto_c, fecha, estado, referencia, personal_id FROM egresos WHERE id = ? AND org_id = ?",
    )
    .bind(id)
    .bind(&o.id)
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::NoEncontrado)?;
    let r = sqlx::query("UPDATE egresos SET estado = 'pagado', referencia = ? WHERE id = ? AND org_id = ? AND estado = 'programado'")
        .bind(&referencia)
        .bind(id)
        .bind(&o.id)
        .execute(&st.db)
        .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::Solicitud("Este egreso ya estaba marcado como pagado".into()));
    }
    st.bitacora(&o.id, "egreso", &format!("🏦 Pago SPEI registrado: {} · {} · rastreo {referencia}", e.beneficiario, pesos(e.monto_c)), None, None).await;
    Ok(Redirect::to(&format!("/o/{}/egresos?mes={}&hecho=pagado", o.id, &e.fecha[..7.min(e.fecha.len())])).into_response())
}

#[derive(Debug, Deserialize)]
pub struct ClabeForm {
    #[serde(default)]
    clabe: String,
}

/// `POST /o/{org}/egresos/{id}/clabe` — completa la CLABE (y la guarda en la ficha del empleado).
async fn clabe(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, i64)>, Form(f): Form<ClabeForm>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "egresos").await?;
    let c = limpiar_clabe(&f.clabe);
    if !clabe_valida(&c) {
        return Err(AppError::Solicitud("La CLABE no es válida: deben ser 18 dígitos con dígito verificador correcto".into()));
    }
    let e: (Option<i64>, String) = sqlx::query_as("SELECT personal_id, fecha FROM egresos WHERE id = ? AND org_id = ? AND estado = 'programado'")
        .bind(id)
        .bind(&o.id)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NoEncontrado)?;
    sqlx::query("UPDATE egresos SET clabe = ? WHERE id = ? AND org_id = ?").bind(&c).bind(id).bind(&o.id).execute(&st.db).await?;
    if let Some(pid) = e.0 {
        sqlx::query("UPDATE personal SET clabe = ? WHERE id = ? AND org_id = ?").bind(&c).bind(pid).bind(&o.id).execute(&st.db).await?;
        // Las demás quincenas programadas de esa persona sin CLABE también la toman.
        sqlx::query("UPDATE egresos SET clabe = ? WHERE org_id = ? AND personal_id = ? AND estado = 'programado' AND clabe = ''")
            .bind(&c)
            .bind(&o.id)
            .bind(pid)
            .execute(&st.db)
            .await?;
    }
    Ok(Redirect::to(&format!("/o/{}/egresos?mes={}&hecho=clabe", o.id, &e.1[..7.min(e.1.len())])).into_response())
}

// ---------------------------------------------------------------------------------------------
// Layout de dispersión (CSV para la banca empresarial)
// ---------------------------------------------------------------------------------------------

/// Texto apto para layouts bancarios: ASCII sin acentos, espacios simples, longitud máxima.
fn ascii_banco(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let r = match c {
            'á' | 'à' | 'ä' | 'â' | 'ª' => "a",
            'Á' | 'À' | 'Ä' | 'Â' => "A",
            'é' | 'è' | 'ë' | 'ê' => "e",
            'É' | 'È' | 'Ë' | 'Ê' => "E",
            'í' | 'ì' | 'ï' | 'î' => "i",
            'Í' | 'Ì' | 'Ï' | 'Î' => "I",
            'ó' | 'ò' | 'ö' | 'ô' | 'º' | '°' => "o",
            'Ó' | 'Ò' | 'Ö' | 'Ô' => "O",
            'ú' | 'ù' | 'ü' | 'û' => "u",
            'Ú' | 'Ù' | 'Ü' | 'Û' => "U",
            'ñ' => "n",
            'Ñ' => "N",
            '·' | '–' | '—' => "-",
            c if c.is_ascii() && !c.is_ascii_control() => {
                out.push(c);
                continue;
            }
            _ => " ",
        };
        out.push_str(r);
    }
    let limpio = out.split_whitespace().collect::<Vec<_>>().join(" ");
    limpio.chars().take(max).collect::<String>().trim().to_string()
}

fn csv_campo(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// CSV con los egresos programados del mes: beneficiario, CLABE, monto, concepto, referencia.
pub(crate) async fn layout_csv(st: &AppState, org: &str, mes: &str) -> Result<(String, usize), AppError> {
    let filas = sqlx::query_as::<_, Egreso>(
        "SELECT id, tipo, beneficiario, clabe, concepto, monto_c, fecha, estado, referencia, personal_id
         FROM egresos WHERE org_id = ? AND estado = 'programado' AND substr(fecha, 1, 7) = ?
         ORDER BY CASE tipo WHEN 'nomina' THEN 0 WHEN 'servicio_externo' THEN 1 WHEN 'transferencia' THEN 2 ELSE 3 END, fecha, beneficiario, id",
    )
    .bind(org)
    .bind(mes)
    .fetch_all(&st.db)
    .await?;
    let mut csv = String::from("beneficiario,clabe,monto,concepto,referencia\r\n");
    for e in &filas {
        // Referencia numérica SPEI (hasta 7 dígitos): el folio del egreso en Mistique.
        let referencia = format!("{:07}", e.id.rem_euclid(10_000_000));
        let monto = format!("{}.{:02}", e.monto_c / 100, e.monto_c % 100);
        let linea = [ascii_banco(&e.beneficiario, 40), e.clabe.clone(), monto, ascii_banco(&e.concepto, 40), referencia];
        csv.push_str(&linea.iter().map(|c| csv_campo(c)).collect::<Vec<_>>().join(","));
        csv.push_str("\r\n");
    }
    Ok((csv, filas.len()))
}

/// `GET /o/{org}/egresos/layout.csv?mes=YYYY-MM`
async fn layout(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, Query(f): Query<Filtro>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "egresos").await?;
    let mes = if periodo_valido(&f.mes) { f.mes } else { util::hoy()[..7].to_string() };
    let (csv, _) = layout_csv(&st, &o.id, &mes).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"dispersion-{}-{mes}.csv\"", o.id)),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        csv,
    )
        .into_response())
}

// ---------------------------------------------------------------------------------------------
// Pruebas
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    async fn pedir(st: &AppState, metodo: &str, uri: &str, cuerpo: String) -> (StatusCode, String, String, String) {
        let (cookie, csrf) = crate::pruebas::cookie(st, "jurado");
        let req = Request::builder()
            .method(metodo)
            .uri(uri)
            .header(header::COOKIE, cookie)
            .header("x-csrf", csrf)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(cuerpo))
            .unwrap();
        let r = crate::app(st.clone()).oneshot(req).await.unwrap();
        let code = r.status();
        let h = |k: header::HeaderName| r.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let (loc, tipo) = (h(header::LOCATION), h(header::CONTENT_TYPE));
        let b = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        (code, String::from_utf8_lossy(&b).to_string(), loc, tipo)
    }

    #[test]
    fn clabe_y_texto_bancario() {
        assert!(clabe_valida("032180000118359719"));
        assert!(clabe_valida("002010077777777771"));
        assert!(!clabe_valida("002010077777777772"));
        assert!(!clabe_valida("12345"));
        assert_eq!(banco("002010077777777771"), "Banamex");
        assert_eq!(ascii_banco("Laboratorio Clínico Delta · Ñandú", 40), "Laboratorio Clinico Delta - Nandu");
        assert_eq!(ascii_banco("Nómina 1.ª quincena de diciembre 2026", 40), "Nomina 1.a quincena de diciembre 2026");
        assert_eq!(csv_campo("a,b"), "\"a,b\"");
        assert_eq!(ultimo_dia("2028-02").as_deref(), Some("2028-02-29"));
        assert_eq!(ultimo_dia("2026-12").as_deref(), Some("2026-12-31"));
        assert!(rastreo_valido("MBAN01002612100001") && !rastreo_valido("con espacio"));
    }

    #[tokio::test]
    async fn pagina_por_giro() {
        let st = crate::pruebas::estado().await;
        let (c, html, _, _) = pedir(&st, "GET", "/o/hospital-valle-alto/egresos", String::new()).await;
        assert_eq!(c, StatusCode::OK, "{html}");
        assert!(html.contains("Nómina y pagos") && html.contains("Laboratorio Clínico Delta") && html.contains("banca empresarial"), "{html}");
        let (c, html, _, _) = pedir(&st, "GET", "/o/colegio-aurora/egresos?mes=2031-02", String::new()).await;
        assert_eq!(c, StatusCode::OK, "{html}");
        assert!(html.contains("Nómina docente"));
        // El gimnasio no tiene egresos en su forma.
        let (c, _, _, _) = pedir(&st, "GET", "/o/pulso-estudio/egresos", String::new()).await;
        assert_eq!(c, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn nomina_quincenal_idempotente() {
        let st = crate::pruebas::estado().await;
        let org = "hospital-valle-alto";
        let (c, _, loc, _) = pedir(&st, "POST", &format!("/o/{org}/egresos/nomina"), "mes=2031-02&quincena=2".into()).await;
        assert_eq!(c, StatusCode::SEE_OTHER);
        assert!(loc.contains("mes=2031-02&hecho=nomina&n=6"), "{loc}");
        let (_, _, loc, _) = pedir(&st, "POST", &format!("/o/{org}/egresos/nomina"), "mes=2031-02&quincena=2".into()).await;
        assert!(loc.contains("n=0"), "{loc}");
        let (_, _, loc, _) = pedir(&st, "POST", &format!("/o/{org}/egresos/nomina"), "mes=2031-02&quincena=1".into()).await;
        assert!(loc.contains("n=6"), "{loc}");
        let filas: Vec<(String, i64, String)> =
            sqlx::query_as("SELECT beneficiario, monto_c, fecha FROM egresos WHERE org_id = ? AND tipo = 'nomina' ORDER BY fecha, personal_id").bind(org).fetch_all(&st.db).await.unwrap();
        assert_eq!(filas.len(), 12);
        assert_eq!(filas[0], ("Dra. Mariana Ríos".to_string(), 2_400_000, "2031-02-15".to_string()));
        assert_eq!(filas[11].2, "2031-02-28");
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bitacora WHERE org_id = ? AND tipo = 'egreso'").bind(org).fetch_one(&st.db).await.unwrap();
        assert_eq!(n, 2);
    }

    #[tokio::test]
    async fn layout_csv_pago_y_flujo() {
        let st = crate::pruebas::estado().await;
        let org = "hospital-valle-alto";
        let mes = util::hoy()[..7].to_string();
        let (c, csv, _, tipo) = pedir(&st, "GET", &format!("/o/{org}/egresos/layout.csv?mes={mes}"), String::new()).await;
        assert_eq!(c, StatusCode::OK);
        assert!(tipo.starts_with("text/csv"), "{tipo}");
        let lineas: Vec<&str> = csv.lines().collect();
        assert_eq!(lineas[0], "beneficiario,clabe,monto,concepto,referencia");
        assert_eq!(lineas.len(), 5, "{csv}");
        assert!(csv.contains("Laboratorio Clinico Delta (demo),,18450.00,Estudios de laboratorio de la semana,"), "{csv}");
        // CLABE inválida rechazada; válida guardada y exportada.
        let id: i64 = sqlx::query_scalar("SELECT id FROM egresos WHERE org_id = ? AND beneficiario LIKE 'Laboratorio%'").bind(org).fetch_one(&st.db).await.unwrap();
        let (c, _, _, _) = pedir(&st, "POST", &format!("/o/{org}/egresos/{id}/clabe"), "clabe=032180000118359710".into()).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
        let (c, _, _, _) = pedir(&st, "POST", &format!("/o/{org}/egresos/{id}/clabe"), "clabe=0321+8000+0118+359719".into()).await;
        assert_eq!(c, StatusCode::SEE_OTHER);
        let (_, csv, _, _) = pedir(&st, "GET", &format!("/o/{org}/egresos/layout.csv?mes={mes}"), String::new()).await;
        assert!(csv.contains(&format!("Laboratorio Clinico Delta (demo),032180000118359719,18450.00,Estudios de laboratorio de la semana,{id:07}")), "{csv}");
        // Marcar pagado: sale del layout, queda la clave de rastreo, se escribe la bitácora.
        let (c, _, _, _) = pedir(&st, "POST", &format!("/o/{org}/egresos/{id}/pagado"), "referencia=".into()).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
        let (c, _, loc, _) = pedir(&st, "POST", &format!("/o/{org}/egresos/{id}/pagado"), "referencia=mban0100261210".into()).await;
        assert_eq!(c, StatusCode::SEE_OTHER, "{loc}");
        let (c, _, _, _) = pedir(&st, "POST", &format!("/o/{org}/egresos/{id}/pagado"), "referencia=OTRA".into()).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
        let (estado, rref): (String, String) = sqlx::query_as("SELECT estado, referencia FROM egresos WHERE id = ?").bind(id).fetch_one(&st.db).await.unwrap();
        assert_eq!((estado.as_str(), rref.as_str()), ("pagado", "MBAN0100261210"));
        let (_, csv, _, _) = pedir(&st, "GET", &format!("/o/{org}/egresos/layout.csv?mes={mes}"), String::new()).await;
        assert_eq!(csv.lines().count(), 4);
        assert!(!csv.contains("Laboratorio"));
        let b: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bitacora WHERE org_id = ? AND tipo = 'egreso' AND mensaje LIKE '%rastreo MBAN0100261210%'")
            .bind(org)
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(b, 1);
        // Flujo neto = ingresos CoDi del mes − egresos pagados.
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, estado, pagado_en, creado) VALUES ('P1', ?, 'qr', 2000000, 1, 'Consulta', 'pagado', ?, ?)")
            .bind(org)
            .bind(util::ahora_iso())
            .bind(util::ahora_iso())
            .execute(&st.db)
            .await
            .unwrap();
        assert_eq!(ingresos_codi(&st, org, &mes).await.unwrap(), (2_000_000, 1));
        let (_, html, _, _) = pedir(&st, "GET", &format!("/o/{org}/egresos?mes={mes}"), String::new()).await;
        assert!(html.contains(&pesos(2_000_000 - 1_845_000)), "flujo neto en la página");
    }

    #[tokio::test]
    async fn alta_de_servicio_externo() {
        let st = crate::pruebas::estado().await;
        let org = "hospital-valle-alto";
        let cuerpo = "tipo=servicio_externo&beneficiario=Imagen+Norte&clabe=002010077777777771&concepto=Resonancia+subrogada&monto=3500&fecha=2031-03-02";
        let (c, _, loc, _) = pedir(&st, "POST", &format!("/o/{org}/egresos"), cuerpo.into()).await;
        assert_eq!(c, StatusCode::SEE_OTHER, "{loc}");
        assert!(loc.contains("mes=2031-03"));
        let (c, _, _, _) = pedir(&st, "POST", &format!("/o/{org}/egresos"), "tipo=otro&beneficiario=x&concepto=y&monto=1".into()).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
        let (c, _, _, _) = pedir(&st, "POST", &format!("/o/{org}/egresos"), "tipo=proveedor&beneficiario=x&concepto=y&monto=1&clabe=123".into()).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
    }
}
