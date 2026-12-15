//! Part search that understands what is asked for: "5V regulator, 1A" finds
//! the parts that regulate to about 5 V and can carry 1 A, not only parts whose
//! name contains those letters.
//!
//! A query is split into words and quantities. A quantity is a number with a
//! unit (`5V`, `3.3 v`, `500mA`, `1A`); everything else is a word, and every
//! word must match (see `library::palette_groups`). A quantity is checked
//! against what is known about each part (`facts`); a part with nothing known
//! about the quantity asked for is left out.

/// Words that carry no meaning in a query.
const FILLER: [&str; 9] = ["a", "an", "the", "for", "with", "of", "to", "and", "that"];

/// How close a fixed voltage must be to count as the one asked for.
const VOLTAGE_TOLERANCE: f64 = 0.10;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Ask {
    Volts(f64),
    Amps(f64),
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Query {
    /// Lower-case words, filler removed.
    pub words: Vec<String>,
    pub asks: Vec<Ask>,
}

impl Query {
    pub(crate) fn parse(text: &str) -> Query {
        let lower = text.to_lowercase();
        let tokens: Vec<&str> = lower
            .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .filter(|t| !t.is_empty())
            .collect();
        let mut query = Query::default();
        let mut i = 0;
        while i < tokens.len() {
            let token = tokens[i];
            if let Some(ask) = quantity(token) {
                query.asks.push(ask);
            } else if let (Some(n), Some(unit)) = (number(token), tokens.get(i + 1))
                && let Some(ask) = with_unit(n, unit)
            {
                // "5 v", "500 ma".
                query.asks.push(ask);
                i += 1;
            } else if !FILLER.contains(&token) {
                query.words.push(token.to_string());
            }
            i += 1;
        }
        query
    }

    /// Whether the query asks for nothing at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.words.is_empty() && self.asks.is_empty()
    }
}

fn number(token: &str) -> Option<f64> {
    token
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && token.chars().any(|c| c.is_ascii_digit()))
}

/// "5v", "-12v", "1.5a", "500ma": a number run into its unit.
fn quantity(token: &str) -> Option<Ask> {
    let at = token.find(|c: char| c.is_ascii_alphabetic())?;
    let (digits, unit) = token.split_at(at);
    with_unit(number(digits)?, unit)
}

fn with_unit(n: f64, unit: &str) -> Option<Ask> {
    match unit {
        "v" | "volt" | "volts" => Some(Ask::Volts(n)),
        "a" | "amp" | "amps" => Some(Ask::Amps(n)),
        "ma" => Some(Ask::Amps(n / 1e3)),
        _ => None,
    }
}

/// The voltage a part is made for.
#[derive(Debug, Clone, Copy)]
enum Volts {
    /// It gives or drops this voltage (negative for a negative regulator).
    Fixed(f64),
    /// It can be set to any voltage from the first to the second.
    Adjustable(f64, f64),
    /// It stands up to this much, either way.
    Rating(f64),
}

/// What is known of a part, from its data sheet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Facts {
    volts: Volts,
    /// What it carries (A); none if it is not a power part.
    amps: Option<f64>,
}

const fn facts(volts: Volts, amps: Option<f64>) -> Option<Facts> {
    Some(Facts { volts, amps })
}

/// What is known of the palette part called `name`.
pub(crate) fn facts_of(name: &str) -> Option<Facts> {
    use Volts::{Adjustable, Fixed, Rating};
    match name {
        "7805 regulator (5 V)" => facts(Fixed(5.0), Some(1.5)),
        "LM1117 regulator (3.3 V, low dropout)" => facts(Fixed(3.3), Some(0.8)),
        "7812 regulator (12 V)" => facts(Fixed(12.0), Some(1.5)),
        "7815 regulator (15 V)" => facts(Fixed(15.0), Some(1.5)),
        "7905 regulator (-5 V)" => facts(Fixed(-5.0), Some(1.5)),
        "7912 regulator (-12 V)" => facts(Fixed(-12.0), Some(1.5)),
        "7915 regulator (-15 V)" => facts(Fixed(-15.0), Some(1.5)),
        "LM317 adjustable regulator" => facts(Adjustable(1.25, 37.0), Some(1.5)),
        "LM337 negative adjustable regulator" => facts(Adjustable(-37.0, -1.25), Some(1.5)),
        "TL431 shunt regulator" => facts(Adjustable(2.5, 36.0), Some(0.1)),
        "Zener diode" => facts(Fixed(5.1), None),
        "1N750 4.7 V zener" => facts(Fixed(4.7), None),
        "2N3904 NPN" => facts(Rating(40.0), Some(0.2)),
        "2N3906 PNP" => facts(Rating(40.0), Some(0.2)),
        "BC547B NPN" | "BC557B PNP" => facts(Rating(45.0), Some(0.1)),
        "TIP120 power Darlington" => facts(Rating(60.0), Some(5.0)),
        "2N7000 N-MOSFET" => facts(Rating(60.0), Some(0.2)),
        "IRF540N power MOSFET" => facts(Rating(100.0), Some(33.0)),
        "ULN2003 Darlington array" => facts(Rating(50.0), Some(0.5)),
        "1N4148 diode" => facts(Rating(100.0), Some(0.2)),
        "1N914 diode" => facts(Rating(100.0), Some(0.2)),
        "1N4001 rectifier" => facts(Rating(50.0), Some(1.0)),
        "1N4007 rectifier" => facts(Rating(1000.0), Some(1.0)),
        "1N5819 Schottky diode" => facts(Rating(40.0), Some(1.0)),
        _ => None,
    }
}

impl Facts {
    /// Words the facts add to a part's other names ("negative regulator").
    pub(crate) fn words(&self) -> &'static str {
        match self.volts {
            Volts::Fixed(v) if v < 0.0 => "negative",
            Volts::Adjustable(lo, _) if lo < 0.0 => "negative",
            Volts::Fixed(_) | Volts::Adjustable(..) => "positive",
            Volts::Rating(_) => "",
        }
    }

    /// How badly the part fits what is asked: `None` if it does not, else a
    /// number that is smaller for a closer fit (so a 1.5 A part is listed
    /// before a 5 A one for "1A").
    fn misfit(&self, ask: Ask) -> Option<f64> {
        match ask {
            Ask::Volts(v) => match self.volts {
                Volts::Fixed(f) => {
                    let off = (f - v).abs();
                    (off <= VOLTAGE_TOLERANCE * f.abs()).then_some(off)
                }
                Volts::Adjustable(lo, hi) => (lo..=hi).contains(&v).then_some(1.0),
                Volts::Rating(max) => (v.abs() <= max).then(|| max / v.abs().max(1e-3)),
            },
            Ask::Amps(a) => {
                let max = self.amps?;
                (a.abs() <= max).then(|| max / a.abs().max(1e-6))
            }
        }
    }

    /// The sum of the misfits over everything asked, or `None` if any is not
    /// met.
    pub(crate) fn misfit_of(&self, asks: &[Ask]) -> Option<f64> {
        asks.iter().map(|&a| self.misfit(a)).sum::<Option<f64>>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_are_told_from_words() {
        let q = Query::parse("5V regulator, 1A");
        assert_eq!(q.words, ["regulator"]);
        assert_eq!(q.asks, [Ask::Volts(5.0), Ask::Amps(1.0)]);
        let q = Query::parse("a 3.3 v regulator for 500 mA");
        assert_eq!(q.words, ["regulator"]);
        assert_eq!(q.asks, [Ask::Volts(3.3), Ask::Amps(0.5)]);
        // Part numbers stay words.
        let q = Query::parse("7805 2n3904 555");
        assert_eq!(q.words, ["7805", "2n3904", "555"]);
        assert!(q.asks.is_empty());
        assert!(Query::parse("  , ").is_empty());
        assert_eq!(Query::parse("-12v").asks, [Ask::Volts(-12.0)]);
    }

    #[test]
    fn a_fixed_voltage_must_be_close_and_a_rating_must_be_enough() {
        let reg = facts_of("7805 regulator (5 V)").unwrap();
        assert!(reg.misfit_of(&[Ask::Volts(5.0), Ask::Amps(1.0)]).is_some());
        assert!(reg.misfit_of(&[Ask::Volts(5.0), Ask::Amps(2.0)]).is_none());
        assert!(reg.misfit_of(&[Ask::Volts(12.0)]).is_none());
        assert!(reg.misfit_of(&[Ask::Volts(-5.0)]).is_none());
        let lm317 = facts_of("LM317 adjustable regulator").unwrap();
        assert!(lm317.misfit_of(&[Ask::Volts(9.0)]).is_some());
        assert!(lm317.misfit_of(&[Ask::Volts(0.5)]).is_none());
        // A part with no current known is not found by a current.
        let zener = facts_of("Zener diode").unwrap();
        assert!(zener.misfit_of(&[Ask::Amps(0.1)]).is_none());
        assert!(zener.misfit_of(&[Ask::Volts(5.0)]).is_some());
    }
}
