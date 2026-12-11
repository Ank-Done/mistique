//! *Cantidad con letra* for printed receipts: `amount_es(1500.50, "MXN")` =
//! "MIL QUINIENTOS PESOS 50/100 M.N." (Mexican invoice style; numbers before a noun use the
//! apocopated forms UN / VEINTIÚN).

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

const UNITS: [&str; 30] = [
    "CERO",
    "UN",
    "DOS",
    "TRES",
    "CUATRO",
    "CINCO",
    "SEIS",
    "SIETE",
    "OCHO",
    "NUEVE",
    "DIEZ",
    "ONCE",
    "DOCE",
    "TRECE",
    "CATORCE",
    "QUINCE",
    "DIECISÉIS",
    "DIECISIETE",
    "DIECIOCHO",
    "DIECINUEVE",
    "VEINTE",
    "VEINTIÚN",
    "VEINTIDÓS",
    "VEINTITRÉS",
    "VEINTICUATRO",
    "VEINTICINCO",
    "VEINTISÉIS",
    "VEINTISIETE",
    "VEINTIOCHO",
    "VEINTINUEVE",
];
const TENS: [&str; 10] = [
    "",
    "",
    "",
    "TREINTA",
    "CUARENTA",
    "CINCUENTA",
    "SESENTA",
    "SETENTA",
    "OCHENTA",
    "NOVENTA",
];
const HUNDREDS: [&str; 10] = [
    "",
    "CIENTO",
    "DOSCIENTOS",
    "TRESCIENTOS",
    "CUATROCIENTOS",
    "QUINIENTOS",
    "SEISCIENTOS",
    "SETECIENTOS",
    "OCHOCIENTOS",
    "NOVECIENTOS",
];

/// 1…999 (apocopated: 1 → UN, 21 → VEINTIÚN, 101 → CIENTO UN).
fn below_thousand(n: u64) -> String {
    if n == 100 {
        return "CIEN".into();
    }
    let h = (n / 100) as usize;
    let rest = n % 100;
    let mut parts: Vec<String> = Vec::new();
    if h > 0 {
        parts.push(HUNDREDS[h].into());
    }
    if rest > 0 {
        if rest < 30 {
            parts.push(UNITS[rest as usize].into());
        } else {
            let t = (rest / 10) as usize;
            let u = (rest % 10) as usize;
            if u == 0 {
                parts.push(TENS[t].into());
            } else {
                parts.push(format!("{} Y {}", TENS[t], UNITS[u]));
            }
        }
    }
    parts.join(" ")
}

/// The integer part in words (0 → CERO). Supports up to 999,999,999,999.
pub fn integer_es(n: u64) -> String {
    if n == 0 {
        return "CERO".into();
    }
    let millions = n / 1_000_000;
    let thousands = (n / 1_000) % 1_000;
    let units = n % 1_000;
    let mut parts: Vec<String> = Vec::new();
    if millions > 0 {
        if millions == 1 {
            parts.push("UN MILLÓN".into());
        } else {
            parts.push(format!("{} MILLONES", integer_es(millions)));
        }
    }
    if thousands > 0 {
        if thousands == 1 {
            parts.push("MIL".into());
        } else {
            parts.push(format!("{} MIL", below_thousand(thousands)));
        }
    }
    if units > 0 {
        parts.push(below_thousand(units));
    }
    parts.join(" ")
}

/// Currency names (singular, plural) for the known codes.
fn currency_name(code: &str) -> Option<(&'static str, &'static str)> {
    match code {
        "MXN" => Some(("PESO", "PESOS")),
        "USD" => Some(("DÓLAR", "DÓLARES")),
        "EUR" => Some(("EURO", "EUROS")),
        "CAD" => Some(("DÓLAR CANADIENSE", "DÓLARES CANADIENSES")),
        "GBP" => Some(("LIBRA", "LIBRAS")),
        "JPY" => Some(("YEN", "YENES")),
        _ => None,
    }
}

/// `amount_es(1500.50, "MXN")` = "MIL QUINIENTOS PESOS 50/100 M.N."; "DOCE DÓLARES 00/100 USD";
/// unknown currencies: "DOCE XYZ 00/100". Negative amounts are written as positive.
pub fn amount_es(amount: Decimal, currency: &str) -> String {
    let code = currency.trim().to_ascii_uppercase();
    let a = amount
        .abs()
        .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    let int = a.trunc().to_u64().unwrap_or(0);
    let cents = ((a - a.trunc()) * Decimal::ONE_HUNDRED)
        .trunc()
        .to_u64()
        .unwrap_or(0);
    let words = integer_es(int);
    let exact_million = int >= 1_000_000 && int.is_multiple_of(1_000_000);
    match currency_name(&code) {
        Some((one, many)) => {
            let noun = if int == 1 { one } else { many };
            let de = if exact_million { "DE " } else { "" };
            let suffix = if code == "MXN" {
                "M.N.".to_string()
            } else {
                code.clone()
            };
            format!("{words} {de}{noun} {cents:02}/100 {suffix}")
        }
        None => format!("{words} {code} {cents:02}/100"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn spec_examples() {
        assert_eq!(amount_es(dec!(0.50), "MXN"), "CERO PESOS 50/100 M.N.");
        assert_eq!(amount_es(dec!(1), "MXN"), "UN PESO 00/100 M.N.");
        assert_eq!(amount_es(dec!(21), "MXN"), "VEINTIÚN PESOS 00/100 M.N.");
        assert_eq!(amount_es(dec!(100), "MXN"), "CIEN PESOS 00/100 M.N.");
        assert_eq!(amount_es(dec!(101), "MXN"), "CIENTO UN PESOS 00/100 M.N.");
        assert_eq!(amount_es(dec!(1000), "MXN"), "MIL PESOS 00/100 M.N.");
        assert_eq!(
            amount_es(dec!(1500.50), "MXN"),
            "MIL QUINIENTOS PESOS 50/100 M.N."
        );
        assert_eq!(
            amount_es(dec!(21000), "MXN"),
            "VEINTIÚN MIL PESOS 00/100 M.N."
        );
        assert_eq!(
            amount_es(dec!(1000000), "MXN"),
            "UN MILLÓN DE PESOS 00/100 M.N."
        );
        assert_eq!(
            amount_es(dec!(2500000), "MXN"),
            "DOS MILLONES QUINIENTOS MIL PESOS 00/100 M.N."
        );
        assert_eq!(
            amount_es(dec!(9999999.99), "MXN"),
            "NUEVE MILLONES NOVECIENTOS NOVENTA Y NUEVE MIL NOVECIENTOS NOVENTA Y NUEVE PESOS 99/100 M.N."
        );
        assert_eq!(amount_es(dec!(12), "USD"), "DOCE DÓLARES 00/100 USD");
        assert_eq!(amount_es(dec!(12), "XYZ"), "DOCE XYZ 00/100");
        assert_eq!(amount_es(dec!(31), "MXN"), "TREINTA Y UN PESOS 00/100 M.N.");
        assert_eq!(
            amount_es(dec!(-217.79), "MXN"),
            "DOSCIENTOS DIECISIETE PESOS 79/100 M.N."
        );
    }
}
