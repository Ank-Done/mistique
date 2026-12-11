//! Webhooks de pey (Standard Webhooks, https://www.standardwebhooks.com):
//! firma = base64(HMAC-SHA256(secreto, "{webhook-id}.{webhook-timestamp}.{cuerpo}")), con el
//! secreto en base64 después de `whsec_`. La cabecera `webhook-signature` trae una o más firmas
//! `v1,<base64>` separadas por espacios. Se rechaza un timestamp con más de 5 minutos de diferencia.
//!
//! Eventos: `codi.qr.payment_received`, `codi.pn.payment_received`, `payment_link.status_updated`.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::cobros::{self, PagoRecibido};
use crate::state::AppState;

const TOLERANCIA_SEG: i64 = 300;

#[derive(Debug, PartialEq, Eq)]
pub enum FirmaError {
    SinSecreto,
    Cabeceras,
    Timestamp,
    Firma,
}

fn llave(secreto: &str) -> Option<Vec<u8>> {
    let s = secreto.trim();
    let s = s.strip_prefix("whsec_").unwrap_or(s);
    B64.decode(s).ok().or_else(|| Some(s.as_bytes().to_vec()))
}

/// Firma de Standard Webhooks (expuesta para pruebas y para el simulador de webhooks).
pub fn firmar(secreto: &str, id: &str, ts: i64, cuerpo: &[u8]) -> String {
    let key = llave(secreto).unwrap_or_default();
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("hmac key");
    mac.update(id.as_bytes());
    mac.update(b".");
    mac.update(ts.to_string().as_bytes());
    mac.update(b".");
    mac.update(cuerpo);
    format!("v1,{}", B64.encode(mac.finalize().into_bytes()))
}

pub fn verificar(secreto: &str, headers: &HeaderMap, cuerpo: &[u8], ahora: i64) -> Result<String, FirmaError> {
    if secreto.trim().is_empty() {
        return Err(FirmaError::SinSecreto);
    }
    let h = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
    let (Some(id), Some(ts), Some(firmas)) = (h("webhook-id"), h("webhook-timestamp"), h("webhook-signature")) else {
        return Err(FirmaError::Cabeceras);
    };
    let ts: i64 = ts.trim().parse().map_err(|_| FirmaError::Timestamp)?;
    if (ahora - ts).abs() > TOLERANCIA_SEG {
        return Err(FirmaError::Timestamp);
    }
    let esperada = firmar(secreto, &id, ts, cuerpo);
    let esperada = esperada.as_bytes();
    let ok = firmas.split(' ').any(|f| {
        let f = f.trim();
        f.len() == esperada.len() && bool::from(f.as_bytes().ct_eq(esperada))
    });
    if ok { Ok(id) } else { Err(FirmaError::Firma) }
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn monto_c(v: &Value) -> i64 {
    v.get("amount")
        .and_then(|a| a.as_f64().or_else(|| a.as_str().and_then(|x| x.parse().ok())))
        .map(|a| (a * 100.0).round() as i64)
        .unwrap_or(0)
}

/// Traduce el payload de pey a pagos de Mistique.
pub fn pagos_de_evento(ev: &Value) -> Vec<PagoRecibido> {
    let tipo = s(ev, "type");
    let fecha = ev.get("datePaid").and_then(Value::as_i64);
    match tipo.as_str() {
        "codi.qr.payment_received" => vec![PagoRecibido {
            pey_id: s(ev, "codiQrId"),
            transaction_id: s(ev, "transactionId"),
            monto_c: monto_c(ev),
            pagado_unix: fecha,
            canal: "qr",
            raw: ev.clone(),
        }],
        "codi.pn.payment_received" => vec![PagoRecibido {
            pey_id: s(ev, "transactionId"),
            transaction_id: s(ev, "transactionId"),
            monto_c: monto_c(ev),
            pagado_unix: fecha,
            canal: "pn",
            raw: ev.clone(),
        }],
        "payment_link.status_updated" => {
            let link = s(ev, "paymentLinkId");
            ev.get("transactions")
                .and_then(Value::as_array)
                .map(|txs| {
                    txs.iter()
                        .map(|t| PagoRecibido {
                            pey_id: link.clone(),
                            transaction_id: s(t, "transactionId"),
                            monto_c: monto_c(t),
                            pagado_unix: t.get("datePaid").and_then(Value::as_i64),
                            canal: "link",
                            raw: t.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        _ => vec![],
    }
}

/// `POST /webhooks/pey`
pub async fn recibir(State(st): State<AppState>, headers: HeaderMap, cuerpo: Bytes) -> StatusCode {
    let ahora = chrono::Utc::now().timestamp();
    let id = match verificar(&st.cfg.pey_webhook_secret, &headers, &cuerpo, ahora) {
        Ok(id) => id,
        Err(e) => {
            tracing::warn!(?e, "webhook pey rechazado");
            return StatusCode::UNAUTHORIZED;
        }
    };
    let Ok(ev) = serde_json::from_slice::<Value>(&cuerpo) else {
        return StatusCode::BAD_REQUEST;
    };
    let tipo = s(&ev, "type");
    // Idempotencia: el mismo webhook-id sólo se procesa una vez.
    let nuevo = sqlx::query("INSERT OR IGNORE INTO webhook_eventos (webhook_id, tipo, payload) VALUES (?, ?, ?)")
        .bind(&id)
        .bind(&tipo)
        .bind(String::from_utf8_lossy(&cuerpo).to_string())
        .execute(&st.db)
        .await
        .map(|r| r.rows_affected() == 1)
        .unwrap_or(false);
    if !nuevo {
        return StatusCode::OK;
    }
    for p in pagos_de_evento(&ev) {
        if let Err(e) = cobros::registrar_pago(&st, p, "webhook").await {
            tracing::error!("webhook {id}: {e:#}");
            return StatusCode::INTERNAL_SERVER_ERROR;
        }
    }
    StatusCode::OK
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    const SECRETO: &str = "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw";

    fn headers(id: &str, ts: i64, firma: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("webhook-id", HeaderValue::from_str(id).unwrap());
        h.insert("webhook-timestamp", HeaderValue::from_str(&ts.to_string()).unwrap());
        h.insert("webhook-signature", HeaderValue::from_str(firma).unwrap());
        h
    }

    #[test]
    fn vector_oficial_standard_webhooks() {
        // Vector de prueba publicado por Standard Webhooks.
        let cuerpo = br#"{"test": 2432232314}"#;
        let firma = firmar(SECRETO, "msg_p5jXN8AQM9LWM0D4loKWxJek", 1614265330, cuerpo);
        assert_eq!(firma, "v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE=");
    }

    #[test]
    fn acepta_firma_valida_y_rechaza_alterada() {
        let cuerpo = br#"{"type":"codi.qr.payment_received","amount":0.01}"#;
        let ts = 1_790_000_000;
        let f = firmar(SECRETO, "wh_1", ts, cuerpo);
        assert_eq!(verificar(SECRETO, &headers("wh_1", ts, &f), cuerpo, ts + 10), Ok("wh_1".into()));
        // Varias firmas separadas por espacio (rotación de secreto).
        let multi = format!("v1,AAAA {f}");
        assert!(verificar(SECRETO, &headers("wh_1", ts, &multi), cuerpo, ts).is_ok());
        assert_eq!(
            verificar(SECRETO, &headers("wh_1", ts, &f), br#"{"amount":1000}"#, ts),
            Err(FirmaError::Firma)
        );
        assert_eq!(verificar(SECRETO, &headers("wh_1", ts, &f), cuerpo, ts + 3600), Err(FirmaError::Timestamp));
        assert_eq!(verificar("", &headers("wh_1", ts, &f), cuerpo, ts), Err(FirmaError::SinSecreto));
    }

    #[test]
    fn traduce_eventos() {
        let ev: Value = serde_json::json!({
            "amount": 150, "codiQrId": "35a13c183a", "concept": "(dev) Order 345",
            "datePaid": 1790724818, "numRef": "34567",
            "transactionId": "01M3QR8H0RH0XBCKYYD242YXNV", "type": "codi.qr.payment_received"
        });
        let p = pagos_de_evento(&ev);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].pey_id, "35a13c183a");
        assert_eq!(p[0].monto_c, 15000);
        let link: Value = serde_json::json!({
            "type": "payment_link.status_updated", "paymentLinkId": "L1", "status": "PAID",
            "transactions": [{"transactionId": "T1", "amount": 0.01, "datePaid": 1}, {"transactionId": "T2", "amount": 2}]
        });
        let p = pagos_de_evento(&link);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].monto_c, 1);
        assert_eq!(p[1].pey_id, "L1");
    }
}
