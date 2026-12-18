//! Hints, each stronger than the last: where to look, then the rule to use, then the first step
//! worked with this question's numbers. The answer is not among them.

use super::{Kind, Question};

/// How many hints there are for every question.
pub(super) const COUNT: usize = 3;

/// A nudge, and the rule, for a kind of question.
fn nudge(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Divider => (
            "The same current flows through both resistors. What does that say about how the supply is shared?",
            "The output is the supply times the bottom resistor's share of the total: In × R2 ÷ (R1 + R2).",
        ),
        Kind::LoadedDivider => (
            "The load is joined across the bottom resistor. Are the two in series, or side by side?",
            "Combine the bottom resistor and the load as a pair side by side, R2 × Rload ÷ (R2 + Rload), then use the divider rule with that in place of R2.",
        ),
        Kind::SeriesParallel => (
            "Start at the end away from the supply. Which resistors are side by side?",
            "Side by side: 1 ÷ (1 ÷ Ra + 1 ÷ Rb). Then add the resistor that is in series with that pair.",
        ),
        Kind::BranchCurrent => (
            "Find what the whole circuit asks of the supply first, then the voltage left across the side-by-side pair.",
            "Total current = Supply ÷ (R1 + the pair). Across the pair = that current × the pair's resistance. A branch's current = that voltage ÷ its own resistance.",
        ),
        Kind::LedCurrent => (
            "The LED holds its own voltage steady. What voltage is left for the resistor?",
            "I = (Supply − LED voltage) ÷ R.",
        ),
        Kind::DiodeDrop => (
            "Each diode that is conducting uses up a fixed amount of voltage. How many are in the path?",
            "Out = In − 0.7 V × the number of diodes.",
        ),
        Kind::TransistorBias => (
            "Start at the base, which the divider sets. The emitter is a diode drop below it.",
            "Vb = Vcc × R2 ÷ (R1 + R2). Ve = Vb − 0.7 V. Ie = Ve ÷ Re, and the collector carries about the same. Vc = Vcc − Ic × Rc.",
        ),
        Kind::TransistorSwitch => (
            "Which resistor are you asked about, and what voltage is across it? Ohm's law does the rest.",
            "The load: (Supply − 0.2 V) ÷ R load. The base: (Vin − 0.7 V) ÷ R base.",
        ),
        Kind::InvertingAmp => (
            "The op-amp holds its − input at the same voltage as its + input. What voltage is that here?",
            "The current in is Vin ÷ Rin, and all of it goes through Rf: Vout = −Vin × Rf ÷ Rin.",
        ),
        Kind::OhmsLaw => (
            "Which two of voltage, current and resistance do you know? Ohm's law ties all three together.",
            "I = V ÷ R. With the resistance in kilohms the current comes out in milliamps.",
        ),
        Kind::Power => (
            "Power is what turns into heat. It depends on the current through the resistor and the voltage across it. Which of those do you have to work out first?",
            "Power = V × I, which with Ohm's law is also I² × R or V² ÷ R. Use the current through, and the voltage across, this resistor alone.",
        ),
        Kind::ResistorBands => (
            "The colors stand for digits: black 0, brown 1, red 2, orange 3, yellow 4, green 5, blue 6, violet 7, grey 8, white 9. The band set apart from the others, at the end, is the tolerance.",
            "The first two bands (three on a five-band resistor) are digits. The next is the multiplier, a power of ten (gold is ×0.1, silver ×0.01). Value = digits × multiplier.",
        ),
        Kind::CapacitorCode => (
            "The digits give a value in picofarads: the first two are the figures, and the third says how many zeros follow. A letter after them is the tolerance.",
            "Value = the first two digits × 10 to the power of the third, in pF. 1000 pF is 1 nF and 1000 nF is 1 µF. An R stands for a decimal point, 4R7 being 4.7 pF.",
        ),
        Kind::NonInvertingAmp => (
            "The op-amp holds its − input at the same voltage as its + input, which is Vin. Look at the resistor from the − input to ground.",
            "Vout = Vin × (1 + Rf ÷ Rg).",
        ),
    }
}

/// The hint numbered `n` (from 0) for `question`: a nudge, the rule, then the first step of the
/// working.
pub(super) fn hint(question: &Question, n: usize) -> Option<String> {
    let (first, rule) = nudge(question.kind);
    match n {
        0 => Some(first.to_owned()),
        1 => Some(rule.to_owned()),
        2 => question.working.first().cloned(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Rng, make};
    use super::*;

    #[test]
    fn every_kind_has_three_hints() {
        let mut rng = Rng::new(11);
        for kind in Kind::ALL {
            let q = make(kind, &mut rng);
            for n in 0..COUNT {
                let hint = hint(&q, n).unwrap_or_else(|| panic!("{kind:?} hint {n}"));
                assert!(!hint.is_empty());
            }
            assert!(hint(&q, COUNT).is_none());
        }
    }
}
