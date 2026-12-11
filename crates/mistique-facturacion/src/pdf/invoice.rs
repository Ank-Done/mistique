//! `pdf_invoice.build_invoice_pdf`: the invoice / payment receipt PDF (CFDI-ready layout,
//! Mistique identity) on the core reportlab-like canvas. The reportlab tables are drawn by hand
//! with the same column widths, paddings, colors, fonts and texts.
//!
//! Moved from ankin-panel (FINANCE §12 I-1): the panel and finance print the same document.
//! Entry points: [`invoice_pdf`] (async, blocking thread) and [`build`].

use crate::pdf::{self, Color, Font, MM, Pdf, PdfAssets, palette};
use crate::dinero::format_decimal_2;
use chrono::NaiveDateTime;
use rust_decimal::Decimal;

use crate::dinero::capitalize;

/// The data printed on an invoice (a snapshot of the `invoices` row).
#[derive(Debug, Clone)]
pub struct InvoiceDoc {
    pub folio: String,
    pub issued_at: Option<NaiveDateTime>,
    pub business_name: String,
    pub buyer_name: String,
    pub buyer_email: String,
    pub buyer_rfc: String,
    pub seller_name: String,
    pub seller_email: String,
    pub seller_rfc: String,
    pub concept: String,
    pub method: String,
    pub amount: Decimal,
    /// *Importe con letra* (`crate::letra::amount_es`); empty = not printed.
    pub amount_words: String,
    /// CoDi reference printed under the total (Banxico IDC / pey transaction id); empty = none.
    pub payment_ref: String,
}

const PAGE: (f32, f32) = pdf::LETTER;
const DEFAULT_BUSINESS: &str = "Mistique";

/// `_money(value)`: `$1,234.50` (no currency suffix, like the Python PDF).
pub fn pdf_money(amount: Decimal) -> String {
    format!("${}", format_decimal_2(amount))
}

/// `build_invoice_pdf(invoice)`: the PDF bytes, built in a blocking thread (printpdf
/// documents are not `Send`).
pub async fn invoice_pdf(doc: InvoiceDoc, assets: PdfAssets) -> anyhow::Result<Vec<u8>> {
    build_async(doc, assets).await
}

/// Builds the PDF in a blocking thread (printpdf documents are not `Send`).
pub async fn build_async(doc: InvoiceDoc, assets: PdfAssets) -> anyhow::Result<Vec<u8>> {
    tokio::task::spawn_blocking(move || build(&doc, &assets))
        .await
        .map_err(|e| anyhow::anyhow!("pdf task: {e}"))?
}

/// Word wrap at `width` points (long words are split by characters).
fn wrap(p: &Pdf, text: &str, font: Font, size: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if p.string_width(&candidate, font, size) <= width {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            if p.string_width(word, font, size) <= width {
                line = word.to_string();
            } else {
                for ch in word.chars() {
                    let mut next = line.clone();
                    next.push(ch);
                    if !line.is_empty() && p.string_width(&next, font, size) > width {
                        lines.push(std::mem::take(&mut line));
                        line.push(ch);
                    } else {
                        line = next;
                    }
                }
            }
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Baseline of the first line of a paragraph whose block starts at `top`.
fn first_baseline(top: f32, size: f32) -> f32 {
    top - size * 0.86
}

struct PartyBox<'a> {
    title: &'a str,
    name: &'a str,
    email: &'a str,
    rfc: &'a str,
    accent: Color,
}

/// Draws a party box with its top edge at `top`; returns its height.
fn party(p: &Pdf, x: f32, top: f32, b: &PartyBox<'_>) -> f32 {
    let width = 80.0 * MM;
    let inner = width - 20.0;
    let name = if b.name.trim().is_empty() {
        "—"
    } else {
        b.name
    };
    let rfc = if b.rfc.trim().is_empty() {
        "RFC: (no proporcionado)".to_string()
    } else {
        format!("RFC: {}", b.rfc)
    };
    let email = if b.email.trim().is_empty() {
        "—"
    } else {
        b.email
    };
    let name_font = pdf::pick_font(name, Font::Helvetica);
    let rows: Vec<(Vec<String>, Font, f32, Color)> = vec![
        (
            vec![b.title.to_string()],
            Font::HelveticaBold,
            9.0,
            b.accent,
        ),
        (
            wrap(p, name, name_font, 10.0, inner),
            name_font,
            10.0,
            palette::dark(),
        ),
        (
            wrap(p, &rfc, Font::Helvetica, 8.0, inner),
            Font::Helvetica,
            8.0,
            palette::grey(),
        ),
        (
            wrap(p, email, Font::Helvetica, 8.0, inner),
            Font::Helvetica,
            8.0,
            palette::grey(),
        ),
    ];
    let last = rows.len() - 1;
    let heights: Vec<f32> = rows
        .iter()
        .enumerate()
        .map(|(i, (lines, ..))| {
            let pad_top = if i == 0 { 8.0 } else { 3.0 };
            let pad_bottom = if i == last { 8.0 } else { 3.0 };
            pad_top + lines.len() as f32 * 13.0 + pad_bottom
        })
        .collect();
    let height: f32 = heights.iter().sum();
    p.rect(
        x,
        top - height,
        width,
        height,
        Some(palette::light()),
        Some((palette::line(), 0.6)),
    );
    p.line(x, top, x + width, top, b.accent, 2.2);
    let mut y = top;
    for (i, ((lines, font, size, color), h)) in rows.iter().zip(&heights).enumerate() {
        let pad_top = if i == 0 { 8.0 } else { 3.0 };
        let mut base = first_baseline(y - pad_top, 13.0) + (13.0 - size) * 0.3;
        for line in lines {
            p.text(x + 10.0, base, line, *font, *size, *color);
            base -= 13.0;
        }
        y -= h;
    }
    height
}

/// `build_invoice_pdf(...)` → the PDF bytes.
pub fn build(d: &InvoiceDoc, assets: &PdfAssets) -> anyhow::Result<Vec<u8>> {
    let p = Pdf::new(&format!("Factura {}", d.folio), PAGE, assets)?;
    let (page_w, page_h) = PAGE;
    let left = 18.0 * MM;
    let frame_w = page_w - 2.0 * left;
    let business = if d.business_name.trim().is_empty() {
        DEFAULT_BUSINESS
    } else {
        d.business_name.as_str()
    };
    let fecha = d
        .issued_at
        .map(|t| t.format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default();
    let white = Color::WHITE;

    // ---- Encabezado (banda oscura estilo terminal) ----
    let head_w = 174.0 * MM;
    let x0 = left + (frame_w - head_w) / 2.0;
    let pad = 14.0;
    let brand_font = pdf::pick_font(business, Font::HelveticaBold);
    let brand_lines = wrap(&p, business, brand_font, 20.0, 110.0 * MM - 2.0 * pad);
    let left_h = brand_lines.len() as f32 * 22.0 + 13.0;
    let right_h = 26.0;
    let row_h = left_h.max(right_h) + 2.0 * pad;
    let top = page_h - 16.0 * MM;
    p.rect(x0, top - row_h, head_w, row_h, Some(palette::dark()), None);
    // Filete de marca: azul que se transforma en carmesí.
    let split = x0 + head_w * 0.62;
    p.line(x0, top - row_h, split, top - row_h, palette::cyan(), 3.0);
    p.line(split, top - row_h, x0 + head_w, top - row_h, palette::crimson(), 3.0);
    p.rect(x0, top - row_h, 4.0, row_h, Some(palette::cyan()), None);
    let block_top = top - pad - (row_h - 2.0 * pad - left_h) / 2.0;
    let mut base = first_baseline(block_top, 20.0);
    for line in &brand_lines {
        p.text(x0 + pad, base, line, brand_font, 20.0, white);
        base -= 22.0;
    }
    let sub_top = block_top - brand_lines.len() as f32 * 22.0;
    p.text(
        x0 + pad,
        first_baseline(sub_top, 13.0) + 1.0,
        "Comprobante de pago \u{a0}·\u{a0} CFDI-ready",
        Font::Helvetica,
        9.0,
        palette::light(),
    );
    let right_top = top - pad - (row_h - 2.0 * pad - right_h) / 2.0;
    let rx = x0 + head_w - pad;
    p.text_right(
        rx,
        first_baseline(right_top, 12.0),
        &format!("FOLIO {}", d.folio),
        Font::HelveticaBold,
        12.0,
        palette::crimson_light(),
    );
    p.text_right(
        rx,
        first_baseline(right_top, 12.0) - 13.0,
        &fecha,
        Font::Helvetica,
        8.0,
        palette::light(),
    );
    let mut y = top - row_h - 10.0;

    // ---- Emisor / Receptor ----
    let table_w = 168.0 * MM;
    let x1 = left + (frame_w - table_w) / 2.0;
    let boxes_top = y - 3.0;
    let h1 = party(
        &p,
        x1,
        boxes_top,
        &PartyBox {
            title: "VENDEDOR (EMISOR)",
            name: &d.seller_name,
            email: &d.seller_email,
            rfc: &d.seller_rfc,
            accent: palette::cyan(),
        },
    );
    let h2 = party(
        &p,
        x1 + 84.0 * MM + 6.0,
        boxes_top,
        &PartyBox {
            title: "COMPRADOR (RECEPTOR)",
            name: &d.buyer_name,
            email: &d.buyer_email,
            rfc: &d.buyer_rfc,
            accent: palette::green(),
        },
    );
    y = boxes_top - h1.max(h2) - 3.0 - 12.0;

    // ---- Detalle ----
    let (c1, c2, c3) = (104.0 * MM, 34.0 * MM, 30.0 * MM);
    let concept = if d.concept.trim().is_empty() {
        "Servicio"
    } else {
        d.concept.as_str()
    };
    let concept_font = pdf::pick_font(concept, Font::Helvetica);
    let concept_lines = wrap(&p, concept, concept_font, 10.0, c1 - 20.0);
    let metodo = capitalize(&d.method);
    let metodo = if metodo.is_empty() {
        "—".to_string()
    } else {
        metodo
    };
    let amount = pdf_money(d.amount);
    let head_h = 31.0;
    let data_h = 18.0 + concept_lines.len() as f32 * 13.0;
    p.rect(x1, y - head_h, table_w, head_h, Some(palette::dark()), None);
    p.rect(x1, y - head_h - data_h, table_w, data_h, Some(white), None);
    let hb = y - head_h / 2.0 - 7.5 * 0.35;
    p.text(x1 + 10.0, hb, "CONCEPTO", Font::Helvetica, 7.5, white);
    p.text_center(
        x1 + c1 + c2 / 2.0,
        hb,
        "MÉTODO DE PAGO",
        Font::Helvetica,
        7.5,
        white,
    );
    p.text_right(
        x1 + c1 + c2 + c3 - 10.0,
        hb,
        "IMPORTE",
        Font::Helvetica,
        7.5,
        white,
    );
    let data_top = y - head_h;
    let mid = data_top - data_h / 2.0 - 10.0 * 0.35;
    let mut cb = data_top - 9.0 - (data_h - 18.0 - concept_lines.len() as f32 * 13.0) / 2.0;
    cb = first_baseline(cb, 13.0) + 1.0;
    for line in &concept_lines {
        p.text(x1 + 10.0, cb, line, concept_font, 10.0, palette::dark());
        cb -= 13.0;
    }
    p.text_center(
        x1 + c1 + c2 / 2.0,
        mid,
        &metodo,
        Font::Helvetica,
        10.0,
        palette::dark(),
    );
    p.text_right(
        x1 + c1 + c2 + c3 - 10.0,
        mid,
        &amount,
        Font::Helvetica,
        10.0,
        palette::dark(),
    );
    let bottom = data_top - data_h;
    p.line(x1, data_top, x1 + table_w, data_top, palette::line(), 0.4);
    p.line(x1 + c1, y, x1 + c1, bottom, palette::line(), 0.4);
    p.line(x1 + c1 + c2, y, x1 + c1 + c2, bottom, palette::line(), 0.4);
    p.rect(
        x1,
        bottom,
        table_w,
        head_h + data_h,
        None,
        Some((palette::line(), 0.6)),
    );
    y = bottom;

    // ---- Total ----
    let (t1, t2) = (138.0 * MM, 30.0 * MM);
    let total_h = 29.0;
    p.rect(
        x1,
        y - total_h,
        table_w,
        total_h,
        Some(palette::panel()),
        None,
    );
    let tb = y - total_h / 2.0 - 13.0 * 0.32;
    p.text_right(
        x1 + t1 - 10.0,
        tb,
        "TOTAL (MXN)",
        Font::HelveticaBold,
        10.0,
        white,
    );
    p.text_right(
        x1 + t1 + t2 - 10.0,
        tb,
        &amount,
        Font::HelveticaBold,
        13.0,
        white,
    );
    y -= total_h + 10.0;

    // ---- Importe con letra y referencia CoDi (Mistique) ----
    if !d.amount_words.trim().is_empty() {
        let txt = format!("IMPORTE CON LETRA: {}", d.amount_words);
        let mut lb = first_baseline(y, 13.0);
        for line in wrap(&p, &txt, Font::HelveticaBold, 8.5, table_w) {
            p.text(x1, lb, &line, Font::HelveticaBold, 8.5, palette::dark());
            lb -= 12.0;
        }
        y = lb - 2.0;
    }
    if !d.payment_ref.trim().is_empty() {
        let txt = format!("Referencia de pago CoDi: {}", d.payment_ref);
        p.text(x1, first_baseline(y, 13.0), &txt, Font::Courier, 8.0, palette::grey());
        y -= 16.0;
    }
    y -= 6.0;

    // ---- Nota y prompt ----
    p.line(left, y, left + frame_w, y, palette::line(), 0.6);
    y -= 6.0 + 0.6;
    let nota = format!(
        "Comprobante interno emitido por {business}. Documento con formato CFDI-ready: incluye los datos fiscales \
         necesarios para su posterior timbrado ante el SAT a través de un PAC. Este comprobante por sí solo no \
         constituye un CFDI timbrado."
    );
    let mut nb = first_baseline(y, 13.0);
    for line in wrap(&p, &nota, Font::Helvetica, 8.0, frame_w) {
        p.text(left, nb, &line, Font::Helvetica, 8.0, palette::grey());
        nb -= 13.0;
    }
    let prompt = format!(
        "mistique:~$ factura --folio {} --estado PAGADA --via codi",
        d.folio
    );
    p.text(
        left,
        nb - 4.0,
        &prompt,
        Font::Courier,
        8.0,
        palette::green(),
    );
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(concept: &str) -> InvoiceDoc {
        InvoiceDoc {
            folio: "ACA-000123".into(),
            issued_at: NaiveDateTime::parse_from_str("2026-12-08 10:30:00", "%Y-%m-%d %H:%M:%S")
                .ok(),
            business_name: "Hospital Demo".into(),
            buyer_name: "Ana López Pérez".into(),
            buyer_email: "ana@example.test".into(),
            buyer_rfc: String::new(),
            seller_name: "Frank".into(),
            seller_email: String::new(),
            seller_rfc: "XAXX010101000".into(),
            concept: concept.into(),
            method: "efectivo".into(),
            amount: Decimal::new(150050, 2),
            amount_words: "MIL QUINIENTOS PESOS 50/100 M.N.".into(),
            payment_ref: "AB12CD34EF".into(),
        }
    }

    #[test]
    fn builds_a_pdf() {
        let long = "De inicio de redes, a IoT — 8 sesión(es) · Generación Julio 2026 ".repeat(5);
        for c in [
            "De inicio de redes, a IoT — 8 sesión(es) · Generación Julio 2026",
            "",
            long.as_str(),
        ] {
            let bytes = build(&doc(c), &PdfAssets::default()).expect("pdf");
            assert!(bytes.starts_with(b"%PDF"));
            assert!(bytes.len() > 1000);
        }
        assert_eq!(pdf_money(Decimal::new(123456789, 2)), "$1,234,567.89");
    }
}
