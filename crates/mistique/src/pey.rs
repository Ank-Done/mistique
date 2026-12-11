//! Cliente de la API CoDi de pey (https://docs.pey.mx, versión 2026-10-20). Sólo producción:
//! pey no tiene sandbox; las pruebas se hacen con montos de $0.01.
//!
//! Endpoints usados:
//! - `POST /codi/qr`            → QR CoDi (mostrador, mesa, pantalla).
//! - `POST /codi/pn`            → notificación CoDi al celular del cliente (cobro a distancia).
//! - `POST /payment-link/create`→ enlace de pago (WhatsApp, correo).
//! - `GET  /payment-link/{id}`, `GET /transaction/{id}`, `GET /transaction/codi/qr/{idc}` → conciliación.
//! - `POST /bank-account`, `GET /bank-account/{id}` → CLABE propia de cada negocio.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone)]
pub struct Pey {
    http: reqwest::Client,
    base: String,
    key: String,
}

#[derive(Debug)]
pub enum PeyError {
    SinLlave,
    Api { status: u16, tipo: String, mensaje: String },
    Red(String),
}

impl std::fmt::Display for PeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PeyError::SinLlave => write!(f, "Falta PEY_API_KEY en el servidor"),
            PeyError::Api { status, tipo, mensaje } => write!(f, "pey {status} {tipo}: {mensaje}"),
            PeyError::Red(e) => write!(f, "Sin conexión con pey: {e}"),
        }
    }
}

impl std::error::Error for PeyError {}

pub type PeyResult<T> = Result<T, PeyError>;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrCreado {
    /// IDC asignado por Banxico.
    pub id: String,
    pub qr_string: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PnCreada {
    pub transaction_id: String,
    pub codi_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LinkCreado {
    pub id: String,
    pub url: String,
}

/// Transacción de pey (`GET /transaction/...`).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaccion {
    pub id: String,
    pub status: String,
    #[serde(default)]
    pub amount: f64,
    #[serde(default)]
    pub date_paid: Option<Value>,
    #[serde(default)]
    pub payable_id: Option<String>,
    #[serde(default)]
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagina<T> {
    pub items: Vec<T>,
    #[serde(default)]
    pub next_token: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkEstado {
    pub id: String,
    pub status: String,
    #[serde(default)]
    pub transactions: Vec<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuentaBanco {
    pub id: String,
    pub codi_status: String,
    #[serde(default)]
    pub error_message: Option<String>,
}

/// Parámetros comunes de un cobro CoDi.
#[derive(Debug, Clone)]
pub struct NuevoCobro<'a> {
    pub monto: f64,
    pub concepto: &'a str,
    pub num_ref: &'a str,
    pub expiracion_seg: i64,
    pub bank_account_id: Option<&'a str>,
    pub metadata: Value,
}

/// CoDi limita el concepto del QR a 40 caracteres.
pub fn concepto_codi(s: &str) -> String {
    let limpio: String = s.chars().filter(|c| !c.is_control()).collect();
    limpio.chars().take(40).collect::<String>().trim().to_string()
}

impl Pey {
    pub fn new(base: &str, key: &str) -> Pey {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(25))
            .user_agent("mistique/1.0")
            .build()
            .expect("reqwest client");
        Pey { http, base: base.to_string(), key: key.to_string() }
    }

    pub fn configurado(&self) -> bool {
        !self.key.is_empty()
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> PeyResult<Value> {
        if self.key.is_empty() {
            return Err(PeyError::SinLlave);
        }
        let resp = req
            .bearer_auth(&self.key)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| PeyError::Red(e.without_url().to_string()))?;
        let status = resp.status().as_u16();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            return Ok(body);
        }
        let err = body.get("error");
        Err(PeyError::Api {
            status,
            tipo: err.and_then(|e| e.get("type")).and_then(Value::as_str).unwrap_or("ERROR").to_string(),
            mensaje: err
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("respuesta inesperada")
                .to_string(),
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn cuerpo(c: &NuevoCobro<'_>) -> serde_json::Map<String, Value> {
        let mut b = serde_json::Map::new();
        b.insert("amount".into(), json!(c.monto));
        let concepto = concepto_codi(c.concepto);
        if !concepto.is_empty() {
            b.insert("concept".into(), json!(concepto));
        }
        b.insert("numRef".into(), json!(c.num_ref));
        if let Some(id) = c.bank_account_id.filter(|s| !s.is_empty()) {
            b.insert("bankAccountId".into(), json!(id));
        }
        if c.metadata.is_object() {
            b.insert("metadata".into(), c.metadata.clone());
        }
        b
    }

    /// `POST /codi/qr`. `monto = 0` deja que quien paga escriba el monto (propinas, donativos).
    pub async fn crear_qr(&self, c: &NuevoCobro<'_>) -> PeyResult<QrCreado> {
        let mut b = Self::cuerpo(c);
        b.insert("expiration".into(), json!(c.expiracion_seg));
        let v = self.send(self.http.post(self.url("/codi/qr")).json(&b)).await?;
        serde_json::from_value(v).map_err(|e| PeyError::Red(format!("respuesta QR: {e}")))
    }

    /// `POST /codi/pn`: llega una notificación al banco del celular indicado.
    pub async fn crear_pn(&self, c: &NuevoCobro<'_>, telefono: &str) -> PeyResult<PnCreada> {
        let mut b = Self::cuerpo(c);
        b.insert("phoneNumber".into(), json!(telefono));
        b.insert("expiration".into(), json!(c.expiracion_seg.max(360)));
        let v = self.send(self.http.post(self.url("/codi/pn")).json(&b)).await?;
        serde_json::from_value(v).map_err(|e| PeyError::Red(format!("respuesta PN: {e}")))
    }

    /// `POST /payment-link/create`.
    pub async fn crear_link(
        &self,
        monto: f64,
        referencia: &str,
        success_url: &str,
        back_url: &str,
        metadata: Value,
    ) -> PeyResult<LinkCreado> {
        let b = json!({
            "amount": monto,
            "successUrl": success_url,
            "backUrl": back_url,
            "clientReferenceId": referencia,
            "metadata": metadata,
        });
        let v = self.send(self.http.post(self.url("/payment-link/create")).json(&b)).await?;
        serde_json::from_value(v).map_err(|e| PeyError::Red(format!("respuesta link: {e}")))
    }

    pub async fn transaccion(&self, id: &str) -> PeyResult<Transaccion> {
        let v = self.send(self.http.get(self.url(&format!("/transaction/{}", urlencoding::encode(id))))).await?;
        serde_json::from_value(v).map_err(|e| PeyError::Red(format!("transacción: {e}")))
    }

    /// Pagos recibidos por un QR (más recientes primero, 20 por página).
    pub async fn transacciones_qr(&self, idc: &str) -> PeyResult<Pagina<Transaccion>> {
        let v = self
            .send(self.http.get(self.url(&format!("/transaction/codi/qr/{}", urlencoding::encode(idc)))))
            .await?;
        serde_json::from_value(v).map_err(|e| PeyError::Red(format!("transacciones QR: {e}")))
    }

    pub async fn link(&self, id: &str) -> PeyResult<LinkEstado> {
        let v = self.send(self.http.get(self.url(&format!("/payment-link/{}", urlencoding::encode(id))))).await?;
        serde_json::from_value(v).map_err(|e| PeyError::Red(format!("link: {e}")))
    }

    /// `POST /bank-account`: registra la CLABE del negocio (activación hasta 5 días hábiles).
    pub async fn registrar_cuenta(
        &self,
        alias: &str,
        nombre: &str,
        clabe: &str,
        persona_moral: bool,
        rfc: &str,
    ) -> PeyResult<CuentaBanco> {
        let mut b = json!({
            "alias": alias,
            "name": nombre,
            "clabe": clabe,
            "entity": if persona_moral { "BUSINESS" } else { "PERSON" },
        });
        if rfc.len() == 12 || rfc.len() == 13 {
            b["taxId"] = json!(rfc);
        }
        let v = self.send(self.http.post(self.url("/bank-account")).json(&b)).await?;
        serde_json::from_value(v).map_err(|e| PeyError::Red(format!("cuenta: {e}")))
    }

    pub async fn cuenta(&self, id: &str) -> PeyResult<CuentaBanco> {
        let v = self.send(self.http.get(self.url(&format!("/bank-account/{}", urlencoding::encode(id))))).await?;
        serde_json::from_value(v).map_err(|e| PeyError::Red(format!("cuenta: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concepto_se_recorta_a_40() {
        let c = concepto_codi("Consulta de especialidad en cardiología pediátrica con estudios");
        assert!(c.chars().count() <= 40);
        assert_eq!(concepto_codi("  Taco\n "), "Taco");
    }
    #[test]
    fn sin_llave_no_llama() {
        let p = Pey::new("https://api.pey.mx", "");
        assert!(!p.configurado());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let r = rt.block_on(p.crear_qr(&NuevoCobro {
            monto: 1.0,
            concepto: "x",
            num_ref: "0",
            expiracion_seg: 0,
            bank_account_id: None,
            metadata: Value::Null,
        }));
        assert!(matches!(r, Err(PeyError::SinLlave)));
    }
}
