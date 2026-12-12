//! Configuración desde variables de entorno (`.env` en Docker Compose). Ningún secreto llega al
//! navegador: la llave de pey y el secreto del webhook sólo viven en el servidor.

use std::path::PathBuf;

#[derive(Clone)]
pub struct Config {
    /// `PEY_API_KEY`: llave de la API de pey (producción). Vacía = la app arranca pero no puede cobrar.
    pub pey_api_key: String,
    /// `PEY_WEBHOOK_SECRET`: `whsec_...` del portal de pey (Desarrollador → Webhook).
    pub pey_webhook_secret: String,
    /// `PEY_BASE_URL`, por defecto `https://api.pey.mx`.
    pub pey_base_url: String,
    /// `PUBLIC_URL`, p. ej. `https://mistique-frentefrio.online` (enlaces de pago y regreso).
    pub public_url: String,
    /// `DATA_DIR`: base SQLite, comprobantes, grabaciones de voz.
    pub data_dir: PathBuf,
    /// `ASSETS_DIR`: carpeta con `templates/` y `static/`.
    pub assets_dir: PathBuf,
    /// `DESCARGAS_DIR`: binarios de escritorio que se ofrecen en `/descargas` (por defecto `<ASSETS_DIR>/descargas`).
    pub descargas_dir: PathBuf,
    /// `MEDIOS_DIR`: video de la demo que se muestra en la portada (por defecto `<DATA_DIR>/medios`).
    pub medios_dir: PathBuf,
    /// `SESSION_SECRET`: llave HMAC de las cookies de sesión.
    pub session_secret: Vec<u8>,
    /// Acceso del jurado (`DEMO_USUARIO` / `DEMO_CLAVE`): ve y opera todas las organizaciones demo.
    pub demo_usuario: String,
    pub demo_clave: String,
    /// `ADMIN_CLAVE`: dueño. Además de todo lo anterior, entra al estudio de voz y a la configuración.
    pub admin_clave: String,
    /// `TOPE_DEMO`: monto máximo (MXN) que se envía a CoDi cuando la organización está en modo demo.
    pub tope_demo_c: i64,
    /// `LIMITE_PN_DIA`: notificaciones CoDi al celular permitidas por día (protege la cuenta pey).
    pub limite_pn_dia: i64,
    /// `LIMITE_COBROS_HORA`: cobros por sesión por hora.
    pub limite_cobros_hora: i64,
    pub port: u16,
    /// `COOKIE_SECURE=false` sólo para pruebas locales por http.
    pub cookie_secure: bool,
    /// Modo local/escritorio (`MISTIQUE_MODO=local`, lo fija `escritorio::preparar`): acepta el
    /// `Origin` del mismo host por el que llega la petición y limita los intentos de entrada por la
    /// IP real de la conexión.
    pub modo_local: bool,
    /// Modo temporal «SPEI directo» (`SPEI_DIRECTO_CLABE`, `SPEI_DIRECTO_TITULAR`, `SPEI_DIRECTO_BANCO`):
    /// si pey rechaza un cobro porque la llave no tiene CoDi habilitado, el cobro queda pendiente con
    /// instrucciones de transferencia SPEI a esta CLABE. `None` (variable vacía o CLABE inválida) = apagado.
    pub spei_directo: Option<crate::spei::SpeiDirecto>,
}

fn env(k: &str, default: &str) -> String {
    std::env::var(k).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

/// `"1.50"` → 150 centavos.
pub fn parse_centavos(s: &str) -> Option<i64> {
    let s = s.trim().replace([',', '$', ' '], "");
    if s.is_empty() {
        return None;
    }
    let d: rust_decimal::Decimal = s.parse().ok()?;
    if d.is_sign_negative() {
        return None;
    }
    let c = (d * rust_decimal::Decimal::ONE_HUNDRED).round();
    i64::try_from(c.mantissa() / 10i128.pow(c.scale())).ok()
}

impl Config {
    pub fn from_env() -> anyhow::Result<Config> {
        let secret = env("SESSION_SECRET", "");
        let session_secret = if secret.len() >= 32 {
            secret.into_bytes()
        } else {
            tracing::warn!("SESSION_SECRET ausente o corto: se genera uno aleatorio (las sesiones no sobreviven reinicios)");
            use rand::RngCore;
            let mut k = vec![0u8; 32];
            rand::thread_rng().fill_bytes(&mut k);
            k
        };
        Ok(Config {
            pey_api_key: env("PEY_API_KEY", ""),
            pey_webhook_secret: env("PEY_WEBHOOK_SECRET", ""),
            pey_base_url: env("PEY_BASE_URL", "https://api.pey.mx").trim_end_matches('/').to_string(),
            public_url: env("PUBLIC_URL", "http://localhost:8080").trim_end_matches('/').to_string(),
            data_dir: PathBuf::from(env("DATA_DIR", "./data")),
            assets_dir: PathBuf::from(env("ASSETS_DIR", "./crates/mistique")),
            descargas_dir: std::env::var("DESCARGAS_DIR")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(env("ASSETS_DIR", "./crates/mistique")).join("descargas")),
            medios_dir: std::env::var("MEDIOS_DIR")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(env("DATA_DIR", "./data")).join("medios")),
            session_secret,
            demo_usuario: env("DEMO_USUARIO", "jurado"),
            demo_clave: env("DEMO_CLAVE", ""),
            admin_clave: env("ADMIN_CLAVE", ""),
            tope_demo_c: parse_centavos(&env("TOPE_DEMO", "0.01")).unwrap_or(1),
            limite_pn_dia: env("LIMITE_PN_DIA", "60").parse().unwrap_or(60),
            limite_cobros_hora: env("LIMITE_COBROS_HORA", "40").parse().unwrap_or(40),
            port: env("PORT", "8080").parse().unwrap_or(8080),
            cookie_secure: env("COOKIE_SECURE", "true") != "false",
            modo_local: env("MISTIQUE_MODO", "").eq_ignore_ascii_case("local"),
            spei_directo: crate::spei::SpeiDirecto::desde(&env("SPEI_DIRECTO_CLABE", ""), &env("SPEI_DIRECTO_TITULAR", ""), &env("SPEI_DIRECTO_BANCO", "")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::parse_centavos;
    #[test]
    fn centavos() {
        assert_eq!(parse_centavos("1.50"), Some(150));
        assert_eq!(parse_centavos("$1,250"), Some(125000));
        assert_eq!(parse_centavos("0.01"), Some(1));
        assert_eq!(parse_centavos("850"), Some(85000));
        assert_eq!(parse_centavos("-3"), None);
        assert_eq!(parse_centavos("abc"), None);
    }
}
