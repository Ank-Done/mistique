//! Card-processor fee estimate, reused from Ankin (`ankin-finance::fees`). Mistique uses it to show
//! what a business saves when it charges by CoDi (0 % fee) instead of card.
//! Rates come from `data/finance.json` (`stripe_fee`), defaults = typical Mexican card pricing.

use std::path::Path;
use std::sync::OnceLock;

use rust_decimal::{Decimal, RoundingStrategy};
use serde::Serialize;

/// Stripe Mexico domestic card pricing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeeRates {
    pub pct: Decimal,
    pub fixed_mxn: Decimal,
    pub intl_extra_pct: Decimal,
    pub iva: Decimal,
}

impl Default for FeeRates {
    fn default() -> Self {
        FeeRates {
            pct: Decimal::new(36, 3),
            fixed_mxn: Decimal::new(300, 2),
            intl_extra_pct: Decimal::new(5, 3),
            iva: Decimal::new(16, 2),
        }
    }
}

static RATES: OnceLock<FeeRates> = OnceLock::new();

/// Loads `web/data/finance.json` once (missing or invalid values keep the defaults).
pub fn init(web_dir: &Path) {
    let path = web_dir.join("data").join("finance.json");
    let mut rates = FeeRates::default();
    if let Ok(text) = std::fs::read_to_string(&path)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let get = |k: &str| {
            v.get("stripe_fee")
                .and_then(|f| f.get(k))
                .and_then(|x| x.as_str())
                .and_then(|s| s.parse::<Decimal>().ok())
        };
        if let Some(x) = get("pct") {
            rates.pct = x;
        }
        if let Some(x) = get("fixed_mxn") {
            rates.fixed_mxn = x;
        }
        if let Some(x) = get("intl_extra_pct") {
            rates.intl_extra_pct = x;
        }
        if let Some(x) = get("iva") {
            rates.iva = x;
        }
    }
    let _ = RATES.set(rates);
}

pub fn rates() -> FeeRates {
    RATES.get().copied().unwrap_or_default()
}

/// What Stripe keeps of a charge and what reaches the bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FeeEstimate {
    pub gross: Decimal,
    pub fee: Decimal,
    pub iva: Decimal,
    pub total: Decimal,
    pub net: Decimal,
    /// Effective percentage (2 decimals).
    pub pct: Decimal,
}

fn cents(d: Decimal) -> Decimal {
    d.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// `estimate(gross, intl)` with the configured rates.
pub fn estimate(gross: Decimal, intl: bool) -> FeeEstimate {
    estimate_with(&rates(), gross, intl)
}

pub fn estimate_with(r: &FeeRates, gross: Decimal, intl: bool) -> FeeEstimate {
    let pct = r.pct
        + if intl {
            r.intl_extra_pct
        } else {
            Decimal::ZERO
        };
    let fee = cents(gross * pct + r.fixed_mxn);
    let iva = cents(fee * r.iva);
    let total = fee + iva;
    let net = cents(gross - total);
    // Python `quantize(_CENTS)` uses the context rounding (half-even).
    let eff = if gross.is_zero() {
        Decimal::ZERO
    } else {
        (total / gross * Decimal::ONE_HUNDRED)
            .round_dp_with_strategy(2, RoundingStrategy::MidpointNearestEven)
    };
    FeeEstimate {
        gross,
        fee,
        iva,
        total,
        net,
        pct: eff,
    }
}

/// How much to charge so that `net` reaches the bank.
pub fn gross_for_net(net: Decimal, intl: bool) -> Decimal {
    gross_for_net_with(&rates(), net, intl)
}

pub fn gross_for_net_with(r: &FeeRates, net: Decimal, intl: bool) -> Decimal {
    let pct = r.pct
        + if intl {
            r.intl_extra_pct
        } else {
            Decimal::ZERO
        };
    let factor = Decimal::ONE - pct * (Decimal::ONE + r.iva);
    let fixed = r.fixed_mxn * (Decimal::ONE + r.iva);
    if factor <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    cents((net + fixed) / factor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn check(
        gross: Decimal,
        fee: Decimal,
        iva: Decimal,
        total: Decimal,
        net: Decimal,
        pct: Decimal,
    ) {
        let e = estimate_with(&FeeRates::default(), gross, false);
        assert_eq!(
            (e.fee, e.iva, e.total, e.net, e.pct),
            (fee, iva, total, net, pct),
            "{gross}"
        );
    }

    #[test]
    fn python_examples() {
        check(
            dec!(1290),
            dec!(49.44),
            dec!(7.91),
            dec!(57.35),
            dec!(1232.65),
            dec!(4.45),
        );
        check(
            dec!(599),
            dec!(24.56),
            dec!(3.93),
            dec!(28.49),
            dec!(570.51),
            dec!(4.76),
        );
        check(
            dec!(18900),
            dec!(683.40),
            dec!(109.34),
            dec!(792.74),
            dec!(18107.26),
            dec!(4.19),
        );
        assert_eq!(
            gross_for_net_with(&FeeRates::default(), dec!(1290), false),
            dec!(1349.85)
        );
    }

    #[test]
    fn international_adds_half_a_point() {
        let r = FeeRates::default();
        let d = estimate_with(&r, dec!(1000), false);
        let i = estimate_with(&r, dec!(1000), true);
        assert_eq!(d.fee, dec!(39.00));
        assert_eq!(i.fee, dec!(44.00));
        assert!(
            gross_for_net_with(&r, dec!(1000), true) > gross_for_net_with(&r, dec!(1000), false)
        );
    }
}
