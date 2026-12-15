//! What the parts list needs to become a bill of materials: a link to look
//! each part up at a supplier, and the prices the user has typed in, with the
//! cost they add up to.
//!
//! Dunbrec does not fetch prices: it is used offline, and a price shown from a
//! stale table would be worse than none. The user types a unit price once;
//! it is remembered by what the part is ("Resistor|10 kΩ"), so the next circuit
//! with that part is priced already.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A shop whose search page a part is looked up at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum Supplier {
    #[default]
    Mouser,
    DigiKey,
    Lcsc,
    Farnell,
}

impl Supplier {
    pub(crate) const ALL: [Supplier; 4] = [
        Supplier::Mouser,
        Supplier::DigiKey,
        Supplier::Lcsc,
        Supplier::Farnell,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Supplier::Mouser => "Mouser",
            Supplier::DigiKey => "Digi-Key",
            Supplier::Lcsc => "LCSC",
            Supplier::Farnell => "Farnell",
        }
    }

    /// The supplier's search page for `text`.
    pub(crate) fn search_url(self, text: &str) -> String {
        let q = percent_encode(text);
        match self {
            Supplier::Mouser => format!("https://www.mouser.com/c/?q={q}"),
            Supplier::DigiKey => format!("https://www.digikey.com/en/products/result?keywords={q}"),
            Supplier::Lcsc => format!("https://www.lcsc.com/search?q={q}"),
            Supplier::Farnell => format!("https://uk.farnell.com/search?st={q}"),
        }
    }
}

/// `text` as it can stand in a URL's query.
fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What to look a part up by: its part number if it has one ("TL072",
/// "2N3904"), else what it is and its value ("Resistor 10 kΩ").
pub(crate) fn search_text(description: &str, value: &str) -> String {
    let has = |f: fn(&char) -> bool| value.chars().any(|c| f(&c));
    let part_number = !value.is_empty()
        && !value.contains(char::is_whitespace)
        && has(char::is_ascii_digit)
        && has(char::is_ascii_alphabetic);
    if part_number {
        return value.to_string();
    }
    let value = if value == "generic" { "" } else { value };
    format!("{description} {value}").trim().to_string()
}

/// The user's choices for costing: kept in the settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Costing {
    pub supplier: Supplier,
    /// Written before an amount of money: "$", "£", "EUR ".
    pub currency: String,
    /// Unit price by `key` of a list line.
    pub prices: BTreeMap<String, f64>,
}

impl Default for Costing {
    fn default() -> Self {
        Costing {
            supplier: Supplier::default(),
            currency: "$".to_string(),
            prices: BTreeMap::new(),
        }
    }
}

impl Costing {
    /// `amount` written as money: "$0.35", "$12.40".
    pub(crate) fn money(&self, amount: f64) -> String {
        format!("{}{amount:.2}", self.currency)
    }

    /// A unit price written as money, with more places where it needs them
    /// ("$0.0035"); parts are often a fraction of a cent each in bulk.
    pub(crate) fn unit_money(&self, price: f64) -> String {
        if ((price * 100.0).round() / 100.0 - price).abs() < 1e-9 {
            self.money(price)
        } else {
            format!("{}{price:.4}", self.currency)
        }
    }

    /// The price typed in `text`, with or without the currency symbol; `None`
    /// if it is not a price.
    pub(crate) fn parse_price(&self, text: &str) -> Option<f64> {
        let t = text.trim();
        let t = t.strip_prefix(self.currency.trim()).unwrap_or(t).trim();
        t.parse::<f64>().ok().filter(|p| p.is_finite() && *p >= 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_numbers_are_looked_up_alone_and_values_with_what_they_are() {
        assert_eq!(search_text("Operational amplifier", "TL072"), "TL072");
        assert_eq!(search_text("Diode", "1N4148"), "1N4148");
        assert_eq!(search_text("Resistor", "10 kΩ"), "Resistor 10 kΩ");
        assert_eq!(search_text("Diode", "generic"), "Diode");
        assert_eq!(search_text("Switch", ""), "Switch");
    }

    #[test]
    fn a_search_link_is_safe_to_follow() {
        let url = Supplier::Mouser.search_url("Resistor 10 kΩ&x=1#");
        assert_eq!(
            url,
            "https://www.mouser.com/c/?q=Resistor%2010%20k%CE%A9%26x%3D1%23"
        );
        for s in Supplier::ALL {
            assert!(s.search_url("a b").starts_with("https://"));
            assert!(s.search_url("a b").ends_with("a%20b"));
        }
    }

    #[test]
    fn prices_are_read_with_or_without_the_currency() {
        let c = Costing::default();
        assert_eq!(c.parse_price("0.35"), Some(0.35));
        assert_eq!(c.parse_price(" $1.5 "), Some(1.5));
        assert_eq!(c.parse_price("free"), None);
        assert_eq!(c.parse_price("-1"), None);
        assert_eq!(c.parse_price("inf"), None);
        assert_eq!(c.money(12.4), "$12.40");
    }
}
