//! Money amounts, stored as whole cents to stay exact.

use std::fmt;

use rusqlite::types::{FromSql, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use serde::{Deserialize, Serialize};

/// An amount in cents (hundredths of the currency unit). Never a float.
///
/// Serialized as a plain integer, so JSON and SQL carry `65050` for
/// 650,50 €. Field names say so with a `_cents` suffix.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Cents(pub u64);

impl Cents {
    pub const ZERO: Cents = Cents(0);

    /// Whole currency units, e.g. `650` → 650,00.
    pub fn from_units(units: u64) -> Option<Self> {
        units.checked_mul(100).map(Cents)
    }

    pub fn units(self) -> u64 {
        self.0 / 100
    }

    pub fn fraction(self) -> u64 {
        self.0 % 100
    }

    pub fn checked_add(self, other: Cents) -> Option<Cents> {
        self.0.checked_add(other.0).map(Cents)
    }

    /// Parses `650`, `650,5`, `650.50`, `1 250,00` or `1_250`.
    /// At most two decimals; no sign, no thousands separator other than
    /// spaces and underscores.
    pub fn parse(raw: &str) -> Option<Self> {
        let clean: String = raw
            .chars()
            .filter(|c| !matches!(c, ' ' | '_' | '\u{a0}' | '\u{202f}'))
            .collect();
        let (units, fraction) = match clean.split_once([',', '.']) {
            Some((units, fraction)) => (units, fraction),
            None => (clean.as_str(), ""),
        };
        let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
        if units.is_empty() || !digits(units) || !digits(fraction) || fraction.len() > 2 {
            return None;
        }
        let fraction: u64 = format!("{fraction:0<2}").parse().ok()?;
        Cents::from_units(units.parse().ok()?)?.checked_add(Cents(fraction))
    }

    /// `1 250,50` (narrow no-break spaces), or `1 250` when `currency` has
    /// no subunit.
    pub fn format(self, currency: &str) -> String {
        let units = group_digits(self.units());
        if has_subunit(currency) {
            format!("{units},{:02}", self.fraction())
        } else {
            units
        }
    }
}

impl fmt::Display for Cents {
    /// Plain `1250.50`, for logs and machine-readable output.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:02}", self.units(), self.fraction())
    }
}

impl ToSql for Cents {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        self.0.to_sql()
    }
}

impl FromSql for Cents {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        u64::column_result(value).map(Cents)
    }
}

/// `350000` → `350 000`, grouped with narrow no-break spaces as in French.
pub fn group_digits(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 * 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(ch);
    }
    out
}

/// Whether amounts in `currency` are written with cents.
/// The CFA francs have no subunit in use.
pub fn has_subunit(currency: &str) -> bool {
    !matches!(
        currency.trim().to_uppercase().as_str(),
        "FCFA" | "XAF" | "XOF" | "CFA"
    )
}

/// Symbol printed after amounts: `EUR` → `€`. Unknown codes are kept as is.
pub fn currency_symbol(currency: &str) -> String {
    match currency.trim().to_uppercase().as_str() {
        "EUR" | "EURO" | "EUROS" | "€" => "€".into(),
        "USD" | "$" => "$".into(),
        "GBP" | "£" => "£".into(),
        "CHF" => "CHF".into(),
        _ => currency.trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_french_and_english_amounts() {
        assert_eq!(Cents::parse("650"), Some(Cents(65_000)));
        assert_eq!(Cents::parse("650,5"), Some(Cents(65_050)));
        assert_eq!(Cents::parse("650.05"), Some(Cents(65_005)));
        assert_eq!(Cents::parse("1 250,00"), Some(Cents(125_000)));
        assert_eq!(Cents::parse("1\u{202f}250"), Some(Cents(125_000)));
        assert_eq!(Cents::parse("0,99"), Some(Cents(99)));
        for invalid in ["", ",50", "6,505", "-5", "1,2,3", "abc", "12€"] {
            assert_eq!(Cents::parse(invalid), None, "{invalid:?}");
        }
        assert_eq!(Cents::parse("184467440737095517"), None, "overflow");
    }

    #[test]
    fn formats_by_currency() {
        assert_eq!(Cents(125_050).format("EUR"), "1\u{202f}250,50");
        assert_eq!(Cents(65_000).format("EUR"), "650,00");
        assert_eq!(Cents(35_000_000).format("FCFA"), "350\u{202f}000");
        assert_eq!(Cents(125_050).to_string(), "1250.50");
    }

    #[test]
    fn maps_currency_symbols() {
        assert_eq!(currency_symbol("EUR"), "€");
        assert_eq!(currency_symbol("euros"), "€");
        assert_eq!(currency_symbol("FCFA"), "FCFA");
    }
}
