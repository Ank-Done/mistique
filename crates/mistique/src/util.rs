//! Utilidades: hora de CDMX, dinero, QR en SVG.

use chrono::{DateTime, Utc};
use chrono_tz::America::Mexico_City;
use qrcode::QrCode;
use qrcode::render::svg;

/// Hora local de CDMX `YYYY-MM-DD HH:MM:SS`.
pub fn ahora_iso() -> String {
    Utc::now().with_timezone(&Mexico_City).format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn hoy() -> String {
    Utc::now().with_timezone(&Mexico_City).format("%Y-%m-%d").to_string()
}

pub fn unix_a_iso(ts: i64) -> String {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .map(|d| d.with_timezone(&Mexico_City).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(ahora_iso)
}

/// 12345 → `"$123.45"`.
pub fn pesos(c: i64) -> String {
    let neg = c < 0;
    let c = c.unsigned_abs();
    let ent = (c / 100).to_string();
    let mut g = String::new();
    for (i, ch) in ent.chars().enumerate() {
        if i > 0 && (ent.len() - i).is_multiple_of(3) {
            g.push(',');
        }
        g.push(ch);
    }
    format!("{}${}.{:02}", if neg { "-" } else { "" }, g, c % 100)
}

pub fn centavos_a_f64(c: i64) -> f64 {
    c as f64 / 100.0
}

pub fn decimal(c: i64) -> rust_decimal::Decimal {
    rust_decimal::Decimal::new(c, 2)
}

/// SVG del QR CoDi (se genera en Rust, el navegador sólo lo pinta).
pub fn qr_svg(contenido: &str) -> String {
    match QrCode::new(contenido.as_bytes()) {
        Ok(code) => code
            .render::<svg::Color<'_>>()
            .min_dimensions(260, 260)
            .quiet_zone(true)
            .dark_color(svg::Color("#0B0B14"))
            .light_color(svg::Color("#FFFFFF"))
            .build(),
        Err(_) => String::new(),
    }
}

/// Solo dígitos, exactamente 10 (formato que exige CoDi para notificaciones).
pub fn telefono_mx(s: &str) -> Option<String> {
    let d: String = s.chars().filter(char::is_ascii_digit).collect();
    let d = d.strip_prefix("52").filter(|x| x.len() == 10).map(str::to_string).unwrap_or(d);
    (d.len() == 10).then_some(d)
}

/// Escapa texto para HTML (para fragmentos generados fuera de plantillas).
pub fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formatos() {
        assert_eq!(pesos(123456), "$1,234.56");
        assert_eq!(pesos(1), "$0.01");
        assert_eq!(pesos(-50000), "-$500.00");
        assert_eq!(telefono_mx("+52 55 1234 5678").as_deref(), Some("5512345678"));
        assert_eq!(telefono_mx("55-1234-567"), None);
        assert!(qr_svg("{\"TYP\":1}").contains("<svg"));
    }
}
