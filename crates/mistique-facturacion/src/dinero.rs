//! Formato de montos (de `ankin-core::util` / `ankin-core::text`).

use rust_decimal::Decimal;

fn group_thousands(int_part: &str) -> String {
    let (sign, digits) = match int_part.strip_prefix('-') {
        Some(d) => ("-", d),
        None => ("", int_part),
    };
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    format!("{sign}{out}")
}

/// `1234.5` → `"1,234.50"`.
pub fn format_decimal_2(d: Decimal) -> String {
    let rounded = d.round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointNearestEven);
    let s = format!("{rounded:.2}");
    let (int_part, frac) = s.split_once('.').unwrap_or((&s, "00"));
    format!("{}.{}", group_thousands(int_part), frac)
}

/// `"$1,234.50"`.
pub fn money(d: Decimal) -> String {
    format!("${}", format_decimal_2(d))
}

/// First letter upper case, the rest lower case.
pub fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(format_decimal_2(Decimal::new(123456789, 2)), "1,234,567.89");
        assert_eq!(money(Decimal::new(5, 1)), "$0.50");
        assert_eq!(format_decimal_2(Decimal::new(-100000, 2)), "-1,000.00");
    }
}
