//! Modo temporal «SPEI directo» (`SPEI_DIRECTO_CLABE`): mientras pey no habilita CoDi en la llave,
//! un cobro que pey rechaza por eso queda pendiente con instrucciones de transferencia SPEI a una
//! CLABE configurada, con una referencia numérica de 7 dígitos única por cobro. El pago se confirma
//! en caja («Recibí la transferencia») y, si Banxico lo reporta, se marca «Verificado con CEP de
//! Banxico». No es CoDi y la interfaz no lo llama así. Sin la variable, nada de esto se activa.

use std::time::Duration;

use chrono::NaiveDate;
use rand::Rng;
use serde_json::{Value, json};

use crate::cobros::{self, Cobro};
use crate::config::parse_centavos;
use crate::modulos::conectores::{INSTITUCIONES, banco_de_clabe, institucion};
use crate::modulos::egresos::clabe_valida;
use crate::pey::{PeyError, concepto_codi};
use crate::state::AppState;
use crate::util;

/// Valor de `cobros.metodo` para estos cobros (los de pey llevan `codi`).
pub const METODO: &str = "spei_directo";
pub const ETIQUETA: &str = "Pago por transferencia SPEI (temporal)";
pub const URL_CEP: &str = "https://www.banxico.org.mx/cep/";

/// Cuenta que recibe las transferencias (variables `SPEI_DIRECTO_*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeiDirecto {
    pub clabe: String,
    pub titular: String,
    pub banco: String,
}

impl SpeiDirecto {
    /// `None` = apagado. Una CLABE con dígito verificador incorrecto se ignora con una advertencia
    /// (nunca se muestran instrucciones de pago hacia una cuenta mal escrita).
    pub fn desde(clabe: &str, titular: &str, banco: &str) -> Option<SpeiDirecto> {
        let c: String = clabe.chars().filter(|ch| !ch.is_whitespace() && *ch != '-').collect();
        if c.is_empty() {
            return None;
        }
        if !clabe_valida(&c) {
            tracing::warn!("SPEI_DIRECTO_CLABE no es una CLABE válida (18 dígitos con dígito verificador): se ignora y el modo SPEI directo queda apagado");
            return None;
        }
        let banco = if banco.trim().is_empty() { banco_de_clabe(&c).unwrap_or("").to_string() } else { banco.trim().to_string() };
        Some(SpeiDirecto { clabe: c, titular: titular.trim().to_string(), banco })
    }

    /// Clave de la institución receptora en el catálogo del CEP (p. ej. CLABE `072…` → 40072).
    fn clave_receptor(&self) -> Option<u32> {
        let codigo: u32 = self.clabe.get(..3)?.parse().ok()?;
        INSTITUCIONES.iter().find(|(k, _)| k % 1000 == codigo).map(|(k, _)| *k)
    }
}

/// ¿pey rechazó el cobro porque la llave no tiene CoDi / métodos de pago habilitados (o no hay llave)?
/// Sólo en esos casos se ofrece la transferencia; un error de red o de datos sigue siendo un error.
pub fn pey_sin_codi(e: &PeyError) -> bool {
    match e {
        PeyError::SinLlave => true,
        PeyError::Api { tipo, mensaje, .. } => {
            let m = format!("{tipo} {mensaje}").to_lowercase();
            m.contains("enabled") && (m.contains("codi") || m.contains("payment method"))
        }
        PeyError::Red(_) => false,
    }
}

/// Referencia numérica de 7 dígitos que ningún otro cobro tiene.
pub async fn referencia(db: &sqlx::SqlitePool) -> anyhow::Result<String> {
    for _ in 0..64 {
        let r = rand::thread_rng().gen_range(1_000_000..=9_999_999).to_string();
        let usada: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cobros WHERE num_ref = ?").bind(&r).fetch_one(db).await?;
        if usada == 0 {
            return Ok(r);
        }
    }
    anyhow::bail!("no se pudo generar una referencia SPEI única")
}

/// Clave de rastreo: hasta 30 letras y números. `Err` con el mensaje para quien la capturó.
pub fn limpiar_rastreo(s: &str) -> Result<String, String> {
    let r: String = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
    if r.len() > 30 || !r.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("La clave de rastreo tiene hasta 30 letras y números.".into());
    }
    Ok(r)
}

/// Variable `spei` de `cobro.html` y `pantalla.html` (la usa `_pago_spei.html`). `None` si el cobro
/// es de pey. `confirmable`: muestra a caja el formulario «Recibí la transferencia».
pub fn contexto(st: &AppState, c: &Cobro, confirmable: bool) -> Option<minijinja::Value> {
    if c.metodo != METODO {
        return None;
    }
    let cuenta = st.cfg.spei_directo.as_ref();
    let mut bancos: Vec<(u32, &str)> = if confirmable { INSTITUCIONES.to_vec() } else { vec![] };
    bancos.sort_by_key(|(_, n)| n.to_lowercase());
    let monto = util::pesos(c.monto_cobrado_c);
    Some(minijinja::context! {
        etiqueta => ETIQUETA,
        activo => cuenta.is_some(),
        clabe => cuenta.map(|s| s.clabe.clone()).unwrap_or_default(),
        titular => cuenta.map(|s| s.titular.clone()).unwrap_or_default(),
        banco => cuenta.map(|s| s.banco.clone()).unwrap_or_default(),
        monto => monto,
        monto_plano => monto.replace(['$', ','], ""),
        concepto => concepto_codi(&c.concepto),
        referencia => c.num_ref.clone(),
        pendiente => c.estado == "pendiente",
        pagado => c.estado == "pagado",
        confirmable => confirmable,
        rastreo => c.spei_rastreo.clone(),
        cep_verificado => c.spei_cep == "verificado",
        url_cep => URL_CEP,
        bancos => bancos,
        hoy => util::hoy(),
    })
}

// =============================================================================================
// CEP de Banxico (comprobante electrónico de pago SPEI)
// =============================================================================================

/// Resultado de consultar el CEP. Sólo `Verificado` cuenta como comprobación; lo demás deja la
/// verificación manual (enlace al CEP) y nunca se presenta como verificado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cep {
    /// Banxico entregó el CEP y coincide con la CLABE y el monto. Trae la clave de rastreo del CEP.
    Verificado { rastreo: String },
    /// Banxico respondió «operación no encontrada» (datos distintos o aún no liquidada).
    NoEncontrado,
    /// Sin respuesta utilizable (red, formato inesperado o CEP que no coincide con el cobro).
    SinRespuesta(String),
}

pub struct ConsultaCep<'a> {
    pub fecha: NaiveDate,
    /// Vacía = se busca por la referencia numérica.
    pub rastreo: &'a str,
    pub referencia: &'a str,
    /// Claves de institución del catálogo del CEP (p. ej. 40012).
    pub emisor: u32,
    pub receptor: u32,
    pub clabe: &'a str,
    pub monto_c: i64,
}

fn atributo<'a>(xml: &'a str, nombre: &str) -> Option<&'a str> {
    let marca = format!(" {nombre}=\"");
    let i = xml.find(&marca)? + marca.len();
    let fin = xml[i..].find('"')?;
    Some(&xml[i..i + fin])
}

/// Valida el XML del CEP contra el cobro: cuenta beneficiaria, monto y (si se capturó) clave de
/// rastreo. Devuelve la clave de rastreo del CEP sólo si todo coincide.
pub fn cep_coincide(xml: &str, clabe: &str, monto_c: i64, rastreo: &str) -> Option<String> {
    let raiz = &xml[xml.find("<SPEI_Tercero")?..];
    let cabeza = &raiz[..raiz.find('>')?];
    let b = &raiz[raiz.find("<Beneficiario")?..];
    let beneficiario = &b[..b.find('>')?];
    let rastreo_cep = atributo(cabeza, "claveRastreo")?.trim();
    if rastreo_cep.is_empty() || atributo(beneficiario, "Cuenta")?.trim() != clabe {
        return None;
    }
    if parse_centavos(atributo(beneficiario, "MontoPago")?) != Some(monto_c) {
        return None;
    }
    if !rastreo.is_empty() && !rastreo_cep.eq_ignore_ascii_case(rastreo) {
        return None;
    }
    Some(rastreo_cep.to_ascii_uppercase())
}

fn galletas(resp: &reqwest::Response, acumuladas: &mut Vec<String>) {
    for v in resp.headers().get_all(reqwest::header::SET_COOKIE) {
        if let Some(par) = v.to_str().ok().and_then(|s| s.split(';').next()).map(str::trim).filter(|p| p.contains('=')) {
            let nombre = par.split('=').next().unwrap_or_default();
            acumuladas.retain(|g| g.split('=').next() != Some(nombre));
            acumuladas.push(par.to_string());
        }
    }
}

/// Consulta el CEP como lo hace el formulario público: `POST valida.do` y, si la operación existe,
/// descarga el XML del comprobante (`descarga.do?formato=XML`) con la misma sesión.
pub async fn consultar_cep(q: &ConsultaCep<'_>) -> Cep {
    let sin = |m: &str| Cep::SinRespuesta(m.to_string());
    let Ok(http) = reqwest::Client::builder().timeout(Duration::from_secs(20)).user_agent("Mozilla/5.0 (compatible; Mistique)").build() else {
        return sin("No se pudo preparar la consulta al CEP.");
    };
    let mut sesion: Vec<String> = vec![];
    match http.get(URL_CEP).send().await {
        Ok(r) => galletas(&r, &mut sesion),
        Err(_) => return sin("Banxico no respondió. Verifica en el sitio del CEP."),
    }
    let monto = format!("{}.{:02}", q.monto_c / 100, q.monto_c % 100);
    let (tipo, criterio) = if q.rastreo.is_empty() { ("R", q.referencia) } else { ("T", q.rastreo) };
    let forma = [
        ("tipoCriterio", tipo.to_string()),
        ("fecha", q.fecha.format("%d-%m-%Y").to_string()),
        ("criterio", criterio.to_string()),
        ("emisor", q.emisor.to_string()),
        ("receptor", q.receptor.to_string()),
        ("cuenta", q.clabe.to_string()),
        ("receptorParticipante", "0".to_string()),
        ("monto", monto),
        ("captcha", "c".to_string()),
        ("tipoConsulta", "1".to_string()),
    ];
    let resp = match http.post(format!("{URL_CEP}valida.do")).header(reqwest::header::COOKIE, sesion.join("; ")).form(&forma).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => return sin("Banxico no respondió a la consulta. Verifica en el sitio del CEP."),
    };
    galletas(&resp, &mut sesion);
    let html = resp.text().await.unwrap_or_default().to_lowercase();
    if html.contains("no encontrada") {
        return Cep::NoEncontrado;
    }
    let xml = match http.get(format!("{URL_CEP}descarga.do?formato=XML")).header(reqwest::header::COOKIE, sesion.join("; ")).send().await {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        _ => return sin("Banxico no entregó el comprobante. Verifica en el sitio del CEP."),
    };
    match cep_coincide(&xml, q.clabe, q.monto_c, q.rastreo) {
        Some(rastreo) => Cep::Verificado { rastreo },
        None => sin("El comprobante de Banxico no coincide con este cobro (cuenta, monto o clave de rastreo). Verifica en el sitio del CEP."),
    }
}

// =============================================================================================
// Confirmación en caja (`POST /o/{org}/cobros/{id}/conciliar` de un cobro SPEI)
// =============================================================================================

/// Datos que captura caja al confirmar. `accion`: `recibi` (marca pagado) | `cep` (sólo si Banxico
/// lo comprueba). `emisor`: clave del banco de quien pagó; con él se intenta el CEP.
#[derive(Debug, Default, serde::Deserialize)]
pub struct Confirmacion {
    #[serde(default)]
    pub accion: String,
    #[serde(default)]
    pub rastreo: String,
    #[serde(default)]
    pub emisor: String,
    #[serde(default)]
    pub fecha: String,
}

async fn intentar_cep(st: &AppState, c: &Cobro, f: &Confirmacion, rastreo: &str) -> Option<Cep> {
    let cuenta = st.cfg.spei_directo.as_ref()?;
    let emisor: u32 = f.emisor.trim().parse().ok().filter(|k| institucion(*k).is_some())?;
    let receptor = cuenta.clave_receptor()?;
    let hoy = chrono::Utc::now().with_timezone(&chrono_tz::America::Mexico_City).date_naive();
    let fecha = NaiveDate::parse_from_str(f.fecha.trim(), "%Y-%m-%d").ok().filter(|d| *d <= hoy).unwrap_or(hoy);
    if !st.permitir("cep:global", 120, 3600) {
        return Some(Cep::SinRespuesta("Demasiadas consultas al CEP en esta hora. Verifica en el sitio del CEP.".into()));
    }
    Some(consultar_cep(&ConsultaCep { fecha, rastreo, referencia: &c.num_ref, emisor, receptor, clabe: &cuenta.clabe, monto_c: c.monto_cobrado_c }).await)
}

/// Respuesta JSON `{ok, error | (nuevos, verificado, mensaje)}` para la pantalla del cobro.
pub async fn confirmar(st: &AppState, c: &Cobro, f: &Confirmacion) -> Value {
    let falla = |m: &str| json!({ "ok": false, "error": m, "cep": URL_CEP });
    if !matches!(f.accion.as_str(), "recibi" | "cep") {
        return falla("Este cobro es por transferencia SPEI (temporal): pey no lo reporta. Confírmalo con «Recibí la transferencia».");
    }
    if c.estado != "pendiente" && c.estado != "pagado" {
        return falla("Este cobro ya no admite pagos.");
    }
    let rastreo = match limpiar_rastreo(&f.rastreo) {
        Ok(r) => r,
        Err(m) => return falla(&m),
    };
    let cep = intentar_cep(st, c, f, &rastreo).await;
    if f.accion == "cep" {
        match &cep {
            None => return falla("Elige el banco desde el que se hizo la transferencia para consultar el CEP de Banxico."),
            Some(Cep::NoEncontrado) => {
                return falla("Banxico todavía no reporta esa transferencia (CEP: operación no encontrada). Revisa fecha, banco y clave de rastreo, o intenta en unos minutos.");
            }
            Some(Cep::SinRespuesta(m)) => return falla(m),
            Some(Cep::Verificado { .. }) => {}
        }
    }
    let (verificado, rastreo) = match cep {
        Some(Cep::Verificado { rastreo }) => (true, rastreo),
        _ => (false, rastreo),
    };
    if c.estado == "pagado" {
        // Ya estaba confirmado en caja: sólo se añade la comprobación de Banxico.
        if verificado {
            let r = sqlx::query("UPDATE cobros SET spei_cep = 'verificado', spei_rastreo = CASE WHEN spei_rastreo = '' THEN ? ELSE spei_rastreo END WHERE id = ?")
                .bind(&rastreo)
                .bind(&c.id)
                .execute(&st.db)
                .await;
            if r.is_err() {
                return falla("No se pudo guardar la verificación.");
            }
            st.bitacora(&c.org_id, "pago", &format!("Transferencia SPEI verificada con CEP de Banxico: {}", c.concepto), Some(&c.id), None).await;
        }
        return json!({ "ok": true, "nuevos": 0, "verificado": verificado, "mensaje": if verificado { "Verificado con CEP de Banxico" } else { "El cobro ya estaba pagado" } });
    }
    match cobros::confirmar_spei(st, c, &rastreo, verificado).await {
        Ok(_) => json!({
            "ok": true,
            "nuevos": 1,
            "verificado": verificado,
            "mensaje": if verificado { "Pago registrado · Verificado con CEP de Banxico" } else { "Pago registrado (confirmado en caja)" },
        }),
        Err(e) => match e.downcast_ref::<cobros::ErrorCobro>() {
            Some(m) => falla(&m.0),
            None => {
                tracing::error!("confirmación SPEI {}: {e:#}", c.id);
                falla("No se pudo registrar el pago.")
            }
        },
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// CLABE de ejemplo (ficticia) con dígito verificador correcto.
    pub const CLABE_EJEMPLO: &str = "072180000000000013";

    #[test]
    fn clabe_valida_enciende_e_invalida_se_ignora() {
        let s = SpeiDirecto::desde(" 072 180 00000000001 3 ", " Titular de Ejemplo ", "").expect("válida");
        assert_eq!(s.clabe, CLABE_EJEMPLO);
        assert_eq!(s.titular, "Titular de Ejemplo");
        assert_eq!(s.banco, "BANORTE", "el banco se deduce de los 3 primeros dígitos");
        assert_eq!(s.clave_receptor(), Some(40072));
        assert_eq!(SpeiDirecto::desde(CLABE_EJEMPLO, "", "Banorte").unwrap().banco, "Banorte");
        // Vacía = apagado; dígito verificador incorrecto, longitud o letras = se ignora.
        assert_eq!(SpeiDirecto::desde("", "X", ""), None);
        assert_eq!(SpeiDirecto::desde("072180000000000010", "X", ""), None);
        assert_eq!(SpeiDirecto::desde("0721800000000000", "X", ""), None);
        assert_eq!(SpeiDirecto::desde("07218000000000001A", "X", ""), None);
    }

    #[test]
    fn solo_los_rechazos_por_codi_no_habilitado_abren_la_transferencia() {
        let api = |m: &str| PeyError::Api { status: 403, tipo: "FORBIDDEN".into(), mensaje: m.into() };
        assert!(pey_sin_codi(&PeyError::SinLlave));
        assert!(pey_sin_codi(&api("API key does not have CoDi enabled")));
        assert!(pey_sin_codi(&api("no payment methods enabled")));
        assert!(!pey_sin_codi(&api("amount must be greater than 0")));
        assert!(!pey_sin_codi(&PeyError::Red("timeout".into())));
    }

    #[test]
    fn el_cep_solo_verifica_si_coinciden_cuenta_monto_y_rastreo() {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><SPEI_Tercero FechaOperacion="2026-12-12" Hora="10:15:02" ClaveSPEI="40072" sello="abc" numeroCertificado="1" cadenaCDA="x" claveRastreo="MBAN01002612120000000001"><Beneficiario BancoReceptor="BANORTE" Nombre="TITULAR DE EJEMPLO" TipoCuenta="40" Cuenta="{CLABE_EJEMPLO}" RFC="ND" Concepto="Consulta" IVA="0.00" MontoPago="850.00"/><Ordenante BancoEmisor="BBVA MEXICO" Nombre="CLIENTE" TipoCuenta="40" Cuenta="012180000000000000" RFC="ND"/></SPEI_Tercero>"#
        );
        assert_eq!(cep_coincide(&xml, CLABE_EJEMPLO, 85000, "").as_deref(), Some("MBAN01002612120000000001"));
        assert_eq!(cep_coincide(&xml, CLABE_EJEMPLO, 85000, "mban01002612120000000001").as_deref(), Some("MBAN01002612120000000001"));
        assert_eq!(cep_coincide(&xml, CLABE_EJEMPLO, 85001, ""), None, "otro monto");
        assert_eq!(cep_coincide(&xml, "012180000000000000", 85000, ""), None, "la cuenta del ordenante no cuenta");
        assert_eq!(cep_coincide(&xml, CLABE_EJEMPLO, 85000, "OTRA"), None, "otra clave de rastreo");
        assert_eq!(cep_coincide("<html>Operación no encontrada</html>", CLABE_EJEMPLO, 85000, ""), None);
        assert_eq!(limpiar_rastreo(" mban 0100 ").as_deref(), Ok("MBAN0100"));
        assert!(limpiar_rastreo("clave-con-guion").is_err());
    }
}

/// Flujo completo del modo temporal: creación con pey sin CoDi, confirmación en caja y apagado.
#[cfg(test)]
mod flujo {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    use super::tests::CLABE_EJEMPLO;
    use super::*;
    use crate::cobros::CobroNuevo;

    fn config_encendida() -> crate::config::Config {
        let mut cfg = crate::pruebas::config();
        cfg.spei_directo = SpeiDirecto::desde(CLABE_EJEMPLO, "Titular de Ejemplo", "");
        assert!(cfg.spei_directo.is_some());
        cfg
    }

    /// pey de mentira: responde a `POST /codi/qr` con el estado y el cuerpo dados.
    async fn pey_falso(status: u16, cuerpo: Value) -> String {
        let app = axum::Router::new().route(
            "/codi/qr",
            axum::routing::post(move || {
                let cuerpo = cuerpo.clone();
                async move { (StatusCode::from_u16(status).unwrap(), axum::Json(cuerpo)) }
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        url
    }

    async fn con_pey(status: u16, cuerpo: Value, spei: bool) -> AppState {
        let mut cfg = if spei { config_encendida() } else { crate::pruebas::config() };
        cfg.pey_base_url = pey_falso(status, cuerpo).await;
        cfg.pey_api_key = "llave-de-prueba".into();
        crate::pruebas::estado_con(cfg).await
    }

    fn nuevo(org: &str) -> CobroNuevo {
        CobroNuevo { org_id: org.into(), canal: "qr".into(), monto_c: 85000, concepto: "Consulta general".into(), quien: "t".into(), ..Default::default() }
    }

    async fn pedir(st: &AppState, req: axum::http::request::Builder, cuerpo: Body) -> (StatusCode, String, Option<String>) {
        let (cookie, csrf) = crate::pruebas::cookie(st, "jurado");
        let r = crate::app(st.clone()).oneshot(req.header("cookie", cookie).header("x-csrf", csrf).body(cuerpo).unwrap()).await.unwrap();
        let s = r.status();
        let destino = r.headers().get("location").and_then(|v| v.to_str().ok()).map(str::to_string);
        let b = axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap();
        (s, String::from_utf8_lossy(&b).to_string(), destino)
    }

    async fn confirmar_http(st: &AppState, c: &Cobro, cuerpo: Value) -> Value {
        let req = Request::post(format!("/o/{}/cobros/{}/conciliar", c.org_id, c.id)).header("content-type", "application/json");
        let (s, b, _) = pedir(st, req, Body::from(cuerpo.to_string())).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        serde_json::from_str(&b).unwrap()
    }

    #[tokio::test]
    async fn encendido_y_pey_sin_codi_deja_el_cobro_con_instrucciones_spei() {
        let st = con_pey(403, json!({ "error": { "type": "FORBIDDEN", "message": "API key does not have CoDi enabled" } }), true).await;
        let c = cobros::crear(&st, nuevo("hospital-valle-alto")).await.expect("el cobro no falla");
        assert_eq!((c.estado.as_str(), c.metodo.as_str(), c.error.as_str()), ("pendiente", METODO, ""));
        assert!(c.pey_id.is_empty() && c.qr_string.is_empty());
        assert!(c.num_ref.len() == 7 && c.num_ref.bytes().all(|b| b.is_ascii_digit()), "referencia de 7 dígitos: {}", c.num_ref);
        let otro = cobros::crear(&st, nuevo("hospital-valle-alto")).await.unwrap();
        assert_ne!(c.num_ref, otro.num_ref, "referencia única por cobro");
        let bit: String = sqlx::query_scalar("SELECT mensaje FROM bitacora WHERE tipo = 'cobro' ORDER BY id DESC LIMIT 1").fetch_one(&st.db).await.unwrap();
        assert!(bit.contains("transferencia SPEI (temporal)") && !bit.contains("CoDi"), "{bit}");

        // Caja: instrucciones con CLABE, beneficiario, banco, monto, referencia y la confirmación.
        let (s, b, _) = pedir(&st, Request::get(format!("/o/hospital-valle-alto/cobros/{}", c.id)), Body::empty()).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        for esperado in [ETIQUETA, CLABE_EJEMPLO, "Titular de Ejemplo", "BANORTE", c.num_ref.as_str(), "Recibí la transferencia", "CEP de Banxico"] {
            assert!(b.contains(esperado), "falta «{esperado}» en la pantalla del cobro");
        }
        // Pantalla del cliente: mismas instrucciones, sin el formulario de caja.
        let (s, b, _) = pedir(&st, Request::get(format!("/pantalla/{}", c.id)), Body::empty()).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert!(b.contains(ETIQUETA) && b.contains(CLABE_EJEMPLO) && b.contains(&c.num_ref));
        assert!(!b.contains("spei-confirmar\""), "el cliente no confirma su propio pago");

        // Un rechazo de pey por otra causa sigue siendo un error, y el monto libre no usa transferencia.
        let st = con_pey(400, json!({ "error": { "type": "VALIDATION", "message": "concept is too long" } }), true).await;
        let e = cobros::crear(&st, nuevo("hospital-valle-alto")).await.unwrap_err();
        assert!(e.to_string().contains("pey rechazó"), "{e}");
        let st = con_pey(403, json!({ "error": { "type": "FORBIDDEN", "message": "no payment methods enabled" } }), true).await;
        assert!(cobros::crear(&st, CobroNuevo { monto_c: 0, ..nuevo("hospital-valle-alto") }).await.is_err());
        assert_eq!(cobros::crear(&st, nuevo("hospital-valle-alto")).await.unwrap().metodo, METODO);
    }

    #[tokio::test]
    async fn encendido_pero_pey_funciona_se_usa_pey() {
        let st = con_pey(200, json!({ "id": "IDC123", "qrString": "{\"TYP\":20}" }), true).await;
        let c = cobros::crear(&st, nuevo("hospital-valle-alto")).await.unwrap();
        assert_eq!((c.metodo.as_str(), c.pey_id.as_str(), c.estado.as_str()), ("codi", "IDC123", "pendiente"));
        assert!(contexto(&st, &c, true).is_none());
        let (_, b, _) = pedir(&st, Request::get(format!("/o/hospital-valle-alto/cobros/{}", c.id)), Body::empty()).await;
        assert!(!b.contains(ETIQUETA) && !b.contains(CLABE_EJEMPLO));
    }

    #[tokio::test]
    async fn sin_llave_y_encendido_la_caja_lleva_a_las_instrucciones() {
        let st = crate::pruebas::estado_con(config_encendida()).await;
        let req = Request::post("/o/pulso-estudio/caja").header("content-type", "application/x-www-form-urlencoded");
        let (s, b, destino) = pedir(&st, req, Body::from("canal=qr&monto=690&concepto=Membres%C3%ADa")).await;
        assert_eq!(s, StatusCode::SEE_OTHER, "{b}");
        let (s, b, _) = pedir(&st, Request::get(destino.unwrap()), Body::empty()).await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains(ETIQUETA) && b.contains(CLABE_EJEMPLO));
    }

    #[tokio::test]
    async fn confirmar_en_caja_dispara_la_reaccion_del_giro_y_el_comprobante() {
        let st = crate::pruebas::estado_con(config_encendida()).await;
        sqlx::query("UPDATE citas SET estado = 'por_pagar' WHERE id = 1").execute(&st.db).await.unwrap();
        let c = cobros::crear(&st, CobroNuevo { origen_tipo: "cita".into(), origen_id: Some(1), ..nuevo("hospital-valle-alto") }).await.unwrap();
        assert_eq!(c.metodo, METODO);
        let mut eventos = st.eventos.subscribe();

        // El botón viejo «Consultar a pey» no marca nada; una clave de rastreo mal escrita tampoco.
        let r = confirmar_http(&st, &c, json!({})).await;
        assert_eq!(r["ok"], false);
        let r = confirmar_http(&st, &c, json!({ "accion": "recibi", "rastreo": "no-válida!" })).await;
        assert_eq!(r["ok"], false);
        // Sin banco emisor no hay consulta al CEP: «Verificar» no registra el pago.
        let r = confirmar_http(&st, &c, json!({ "accion": "cep", "rastreo": "MBAN01002612120000000001" })).await;
        assert_eq!(r["ok"], false);
        assert_eq!(cobros::obtener(&st, &c.id).await.unwrap().unwrap().estado, "pendiente");

        let r = confirmar_http(&st, &c, json!({ "accion": "recibi", "rastreo": "mban01002612120000000001" })).await;
        assert_eq!((r["ok"].clone(), r["nuevos"].clone(), r["verificado"].clone()), (json!(true), json!(1), json!(false)), "{r}");

        let pagado = cobros::obtener(&st, &c.id).await.unwrap().unwrap();
        assert_eq!((pagado.estado.as_str(), pagado.spei_rastreo.as_str(), pagado.spei_cep.as_str()), ("pagado", "MBAN01002612120000000001", ""));
        let cita: String = sqlx::query_scalar("SELECT estado FROM citas WHERE id = 1").fetch_one(&st.db).await.unwrap();
        assert_eq!(cita, "confirmada", "misma reacción del giro que un webhook");
        let (fuente, monto): (String, i64) = sqlx::query_as("SELECT fuente, monto_c FROM pagos WHERE cobro_id = ?").bind(&c.id).fetch_one(&st.db).await.unwrap();
        assert_eq!((fuente.as_str(), monto), ("spei_manual", c.monto_cobrado_c));
        let (folio, referencia): (String, String) = sqlx::query_as("SELECT folio, referencia FROM facturas WHERE cobro_id = ?").bind(&c.id).fetch_one(&st.db).await.unwrap();
        assert!(referencia.starts_with(&format!("SPEI ref. {}", c.num_ref)) && referencia.contains("MBAN01002612120000000001"), "{referencia}");
        let (s, b, _) = pedir(&st, Request::get(format!("/o/hospital-valle-alto/facturas/{folio}.pdf")), Body::empty()).await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.starts_with("%PDF"));
        // Evento en vivo del pago, distinguible de CoDi.
        let mut vio_pago = false;
        while let Ok(ev) = eventos.try_recv() {
            if ev.tipo == "pago" && ev.cobro_id.as_deref() == Some(c.id.as_str()) {
                assert!(ev.mensaje.contains("Transferencia SPEI recibida") && ev.mensaje.contains("confirmada en caja") && !ev.mensaje.contains("CoDi"), "{}", ev.mensaje);
                vio_pago = true;
            }
        }
        assert!(vio_pago, "se publicó el evento SSE del pago");
        let (_, b, _) = pedir(&st, Request::get(format!("/o/hospital-valle-alto/cobros/{}/estado", c.id)), Body::empty()).await;
        assert!(b.contains("\"pagado\"") && b.contains(&folio));

        // Idempotente, y la misma transferencia no salda otro cobro.
        let r = confirmar_http(&st, &pagado, json!({ "accion": "recibi" })).await;
        assert_eq!((r["ok"].clone(), r["nuevos"].clone()), (json!(true), json!(0)));
        let otro = cobros::crear(&st, nuevo("hospital-valle-alto")).await.unwrap();
        let r = confirmar_http(&st, &otro, json!({ "accion": "recibi", "rastreo": "MBAN01002612120000000001" })).await;
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("ya está registrada"));
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pagos").fetch_one(&st.db).await.unwrap();
        assert_eq!(n, 1);
        // Sin clave de rastreo también se puede confirmar.
        let r = confirmar_http(&st, &otro, json!({ "accion": "recibi" })).await;
        assert_eq!(r["ok"], true, "{r}");
    }

    #[tokio::test]
    async fn apagado_todo_queda_como_antes() {
        // Sin llave: error legible, cobro en error, método CoDi.
        let st = crate::pruebas::estado().await;
        assert!(st.cfg.spei_directo.is_none());
        let e = cobros::crear(&st, nuevo("hospital-valle-alto")).await.unwrap_err();
        assert!(e.to_string().contains("llave de pey"), "{e}");
        let (estado, metodo): (String, String) = sqlx::query_as("SELECT estado, metodo FROM cobros ORDER BY creado DESC LIMIT 1").fetch_one(&st.db).await.unwrap();
        assert_eq!((estado.as_str(), metodo.as_str()), ("error", "codi"));
        // pey sin CoDi: el mismo rechazo de siempre.
        let st = con_pey(403, json!({ "error": { "type": "FORBIDDEN", "message": "API key does not have CoDi enabled" } }), false).await;
        let e = cobros::crear(&st, nuevo("hospital-valle-alto")).await.unwrap_err();
        assert!(e.to_string().contains("CoDi enabled"), "{e}");
        let c = cobros::obtener(&st, &sqlx::query_scalar::<_, String>("SELECT id FROM cobros ORDER BY creado DESC LIMIT 1").fetch_one(&st.db).await.unwrap()).await.unwrap().unwrap();
        assert_eq!((c.estado.as_str(), c.metodo.as_str()), ("error", "codi"));
        // Y un cobro de pey no se puede marcar como transferencia.
        assert!(cobros::confirmar_spei(&st, &c, "", false).await.is_err());
        let (s, b, _) = pedir(&st, Request::get(format!("/o/hospital-valle-alto/cobros/{}", c.id)), Body::empty()).await;
        assert_eq!(s, StatusCode::OK);
        assert!(!b.contains(ETIQUETA));
    }

    #[test]
    fn clabe_invalida_en_la_configuracion_deja_el_modo_apagado() {
        let mut cfg = crate::pruebas::config();
        cfg.spei_directo = SpeiDirecto::desde("072180000000000010", "Titular", "Banorte");
        assert!(cfg.spei_directo.is_none());
    }
}

/// Prueba en vivo contra Banxico (no corre por defecto): `cargo test -p mistique cep_en_vivo -- --ignored`.
#[cfg(test)]
mod en_vivo {
    use super::*;

    #[tokio::test]
    #[ignore = "consulta el sitio real del CEP de Banxico"]
    async fn cep_en_vivo_responde_operacion_no_encontrada() {
        let hoy = chrono::Utc::now().with_timezone(&chrono_tz::America::Mexico_City).date_naive();
        let q = ConsultaCep { fecha: hoy, rastreo: "MISTIQUEPRUEBA0000000001", referencia: "1234567", emisor: 40012, receptor: 40072, clabe: tests::CLABE_EJEMPLO, monto_c: 100 };
        assert_eq!(consultar_cep(&q).await, Cep::NoEncontrado);
        let q = ConsultaCep { rastreo: "", ..q };
        assert_eq!(consultar_cep(&q).await, Cep::NoEncontrado);
    }
}
