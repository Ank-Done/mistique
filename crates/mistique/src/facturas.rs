//! Comprobantes CFDI-ready: se emiten solos cuando un pago CoDi se confirma. El PDF lo dibuja el
//! motor de facturación reutilizado (`mistique-facturacion`, pre-existente, declarado).

use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use mistique_facturacion::{InvoiceDoc, PdfAssets, importe_con_letra, invoice_pdf};
use serde::Serialize;
use sqlx::FromRow;

use crate::auth::Sesion;
use crate::cobros::Cobro;
use crate::state::AppState;
use crate::util;
use crate::web::{self, AppError, Pagina};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Factura {
    pub id: i64,
    pub org_id: String,
    pub folio: String,
    pub cobro_id: Option<String>,
    pub cliente_nombre: String,
    pub cliente_rfc: String,
    pub cliente_email: String,
    pub concepto: String,
    pub monto_c: i64,
    pub referencia: String,
    pub emitida: String,
}

fn prefijo(org_id: &str) -> String {
    org_id.split('-').filter_map(|p| p.chars().next()).take(3).collect::<String>().to_uppercase()
}

/// Emite el comprobante de un cobro pagado (uno por pago para QR multipago).
pub async fn emitir_por_cobro(st: &AppState, c: &Cobro, transaction_id: &str) -> anyhow::Result<()> {
    let cliente: Option<(String, String, String)> = match c.cliente_id {
        Some(id) => sqlx::query_as("SELECT nombre, rfc, email FROM clientes WHERE id = ?").bind(id).fetch_optional(&st.db).await?,
        None => None,
    };
    let (nombre, rfc, email) = cliente.unwrap_or_default();
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) + 1 FROM facturas WHERE org_id = ?").bind(&c.org_id).fetch_one(&st.db).await?;
    let folio = format!("{}-{:06}", prefijo(&c.org_id), n);
    let monto: i64 = sqlx::query_scalar("SELECT monto_c FROM pagos WHERE transaction_id = ?")
        .bind(transaction_id)
        .fetch_optional(&st.db)
        .await?
        .unwrap_or(c.monto_cobrado_c);
    // El comprobante ampara el concepto completo; en modo demo se cobra el tope por CoDi.
    let importe = if c.monto_c > 0 { c.monto_c } else { monto };
    // Referencia del comprobante: la de pey, o la de la transferencia en el modo temporal SPEI directo.
    let referencia = if c.metodo == crate::spei::METODO {
        format!(
            "SPEI ref. {} · {}{}",
            c.num_ref,
            if c.spei_rastreo.is_empty() { "sin clave de rastreo".to_string() } else { format!("rastreo {}", c.spei_rastreo) },
            if c.spei_cep == "verificado" { " · CEP Banxico verificado" } else { "" }
        )
    } else {
        format!("{} · {}", if c.pey_id.is_empty() { "—" } else { &c.pey_id }, transaction_id)
    };
    sqlx::query("INSERT INTO facturas (org_id, folio, cobro_id, cliente_nombre, cliente_rfc, cliente_email, concepto, monto_c, referencia, emitida) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(&c.org_id)
        .bind(&folio)
        .bind(&c.id)
        .bind(if nombre.is_empty() { "Público en general".to_string() } else { nombre })
        .bind(if rfc.is_empty() { "XAXX010101000".to_string() } else { rfc })
        .bind(email)
        .bind(&c.concepto)
        .bind(importe)
        .bind(referencia)
        .bind(util::ahora_iso())
        .execute(&st.db)
        .await?;
    st.bitacora(&c.org_id, "factura", &format!("🧾 Comprobante {folio} emitido por {}", util::pesos(importe)), Some(&c.id), None).await;
    Ok(())
}

/// `GET /o/{org}/facturas`
pub async fn lista(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    let facturas = sqlx::query_as::<_, Factura>("SELECT * FROM facturas WHERE org_id = ? ORDER BY id DESC LIMIT 200")
        .bind(&org)
        .fetch_all(&st.db)
        .await?;
    let total: i64 = facturas.iter().map(|f| f.monto_c).sum();
    web::render(&st, &s, Pagina::org(&o, "facturas"), "facturas.html", minijinja::context! { facturas, total })
}

/// `GET /o/{org}/facturas/{folio}.pdf`
pub async fn pdf(State(st): State<AppState>, _s: Sesion, Path((org, archivo)): Path<(String, String)>) -> Result<Response, AppError> {
    let folio = archivo.trim_end_matches(".pdf");
    let f = sqlx::query_as::<_, Factura>("SELECT * FROM facturas WHERE org_id = ? AND folio = ?")
        .bind(&org)
        .bind(folio)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NoEncontrado)?;
    let o = web::org(&st, &org).await?;
    let metodo: Option<String> = match &f.cobro_id {
        Some(id) => sqlx::query_scalar("SELECT metodo FROM cobros WHERE id = ?").bind(id).fetch_optional(&st.db).await?,
        None => None,
    };
    let monto = util::decimal(f.monto_c);
    let doc = InvoiceDoc {
        folio: f.folio.clone(),
        issued_at: chrono::NaiveDateTime::parse_from_str(&f.emitida, "%Y-%m-%d %H:%M:%S").ok(),
        business_name: o.nombre.clone(),
        buyer_name: f.cliente_nombre.clone(),
        buyer_email: f.cliente_email.clone(),
        buyer_rfc: f.cliente_rfc.clone(),
        seller_name: if o.razon_social.is_empty() { o.nombre.clone() } else { o.razon_social.clone() },
        seller_email: String::new(),
        seller_rfc: o.rfc.clone(),
        concept: f.concepto.clone(),
        method: if metodo.as_deref() == Some(crate::spei::METODO) { "Transferencia SPEI directa".into() } else { "CoDi (transferencia SPEI)".into() },
        amount: monto,
        amount_words: importe_con_letra(monto, "MXN"),
        payment_ref: f.referencia.clone(),
    };
    let assets = PdfAssets::load(&st.cfg.assets_dir);
    let bytes = invoice_pdf(doc, assets).await.map_err(|e| AppError::Interno(e.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (header::CONTENT_DISPOSITION, format!("inline; filename=\"{}.pdf\"", f.folio)),
        ],
        bytes,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    #[test]
    fn prefijos() {
        assert_eq!(super::prefijo("hospital-san-rafael"), "HSR");
        assert_eq!(super::prefijo("colegio-aurora"), "CA");
    }
}
