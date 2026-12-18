//! The theory behind each kind of question, for the "Explain the theory" button: what the idea is,
//! why the answer follows, and what to check.

use super::Kind;

/// One piece of an explanation.
#[derive(Debug, Clone, Copy)]
pub(super) enum Block {
    Heading(&'static str),
    Text(&'static str),
    /// A rule to remember, set apart.
    Formula(&'static str),
    /// A last word: a check, or a warning.
    Tip(&'static str),
}

use Block::{Formula, Heading, Text, Tip};

/// The explanation for a kind of question.
pub(super) fn theory(kind: Kind) -> &'static [Block] {
    match kind {
        Kind::Divider => &[
            Heading("Why a divider divides"),
            Text(
                "There is only one path, so the same current flows through both resistors. Each one drops a voltage equal to that current times its own resistance, so the supply is shared out in proportion to the resistances.",
            ),
            Formula("Out = In × R2 ÷ (R1 + R2)"),
            Text(
                "The bigger resistor takes the bigger share. Two equal resistors halve the voltage; a bottom resistor nine times the top one gives nine tenths.",
            ),
            Heading("Where it is used"),
            Text(
                "Setting a bias voltage, scaling a signal down to what a microcontroller can read, and turning a sensor's changing resistance into a changing voltage.",
            ),
            Tip(
                "A divider only holds its voltage while the output is hardly loaded. The next kind of question, a divider with a load, shows what happens when it is.",
            ),
        ],
        Kind::LoadedDivider => &[
            Heading("A load changes the bottom of the divider"),
            Text(
                "Whatever is joined to the output draws current from it. A load across the bottom resistor is in parallel with it, so the bottom half of the divider is no longer R2 alone but R2 and the load side by side.",
            ),
            Formula("R2 and load together = R2 × Rload ÷ (R2 + Rload)"),
            Text(
                "Two resistors in parallel always make less than either one, so the bottom half gets smaller, and so does its share of the voltage. Then use the ordinary divider rule, with that smaller figure in place of R2.",
            ),
            Heading("How much it matters"),
            Text(
                "A load ten times R2 lowers the output by only a few percent. A load equal to R2 pulls the output down by a third.",
            ),
            Tip(
                "To keep a divider steady, make its resistors much smaller than the load, about ten times, at the cost of wasting more current in the divider itself.",
            ),
        ],
        Kind::SeriesParallel => &[
            Heading("Resistors in series"),
            Text(
                "In a row they carry the same current, and each makes the path harder, so the resistances add.",
            ),
            Formula("R = R1 + R2"),
            Heading("Resistors in parallel"),
            Text(
                "Side by side they have the same voltage across them, and each lets through its own current. More paths mean less resistance overall.",
            ),
            Formula("1 ÷ R = 1 ÷ R1 + 1 ÷ R2"),
            Text("For two of them this is the same as R = R1 × R2 ÷ (R1 + R2)."),
            Heading("A mixture"),
            Text(
                "Work from the far end. Replace each side-by-side group with the single resistor that acts like it, then add up what is in a row.",
            ),
            Tip(
                "A check: the parallel part must be smaller than the smallest resistor in it. If it is bigger, resistances were added where they should not have been.",
            ),
        ],
        Kind::BranchCurrent => &[
            Heading("Take it in steps"),
            Text(
                "First find the total resistance the supply sees, in series and in parallel as before. Then Ohm's law gives the total current. That current flows through the resistor in a row, and its voltage drop is what is left over for the side-by-side pair.",
            ),
            Formula("I = V ÷ R"),
            Text(
                "Once the voltage across the pair is known, each branch is Ohm's law again: that voltage divided by the branch's own resistance.",
            ),
            Heading("A shortcut: the current divider"),
            Text(
                "Branches side by side share the current in inverse proportion to their resistances. The smaller resistance takes the larger share.",
            ),
            Formula("I3 = I total × R2 ÷ (R2 + R3)"),
            Tip("A check: the branch currents must add up to the total."),
        ],
        Kind::LedCurrent => &[
            Heading("An LED is not a resistor"),
            Text(
                "Once the voltage across an LED passes its forward voltage, about 2 V for a red one and 3 V or more for blue and white, it conducts, and the voltage across it hardly changes however much the current does. So nothing limits the current except what is put in series with it.",
            ),
            Text("That is the resistor's job. It takes whatever voltage the LED does not."),
            Formula("I = (Supply − LED voltage) ÷ R"),
            Text(
                "Without the resistor the current is limited only by the supply, and the LED is ruined in a moment. An indicator LED usually runs at 5 to 20 mA.",
            ),
            Tip(
                "A real LED's voltage rises a little with current, so the simulator's answer is a few percent away from the sum.",
            ),
        ],
        Kind::DiodeDrop => &[
            Heading("A diode that is on drops a fixed amount"),
            Text(
                "A silicon diode passes current one way. Once it is conducting it drops about 0.6 to 0.7 V and stays near that however much current flows, so each diode in the path uses up 0.7 V.",
            ),
            Formula("Out = In − 0.7 V × the number of diodes"),
            Text(
                "This is why a diode in series with a supply protects against it being connected the wrong way round, at the price of 0.7 V. It is also how a rectifier's output ends up a little below the peak of its input.",
            ),
            Tip(
                "The drop is only about 0.7 V. It is less at tiny currents and more at large ones, and a Schottky diode drops only 0.2 to 0.4 V.",
            ),
        ],
        Kind::TransistorBias => &[
            Heading("The base-emitter junction is a diode"),
            Text(
                "When a transistor is on, its emitter sits about 0.7 V below its base. That one fact fixes everything else.",
            ),
            Heading("Work it out in order"),
            Formula("1. Vb = Vcc × R2 ÷ (R1 + R2)"),
            Text(
                "The divider sets the base voltage. The base takes very little current, so the divider is hardly loaded.",
            ),
            Formula("2. Ve = Vb − 0.7 V"),
            Formula("3. Ie = Ve ÷ Re"),
            Text(
                "The emitter resistor has the emitter voltage across it, so Ohm's law gives the emitter current. The collector carries almost the same, because the base takes only a small share.",
            ),
            Formula("4. Vc = Vcc − Ic × Rc"),
            Heading("Why the emitter resistor is there"),
            Text(
                "It is feedback. If the current rises, the emitter voltage rises, which cuts the voltage across the base-emitter junction and brings the current back down. That keeps the bias steady although the gain of one transistor differs a lot from the next.",
            ),
            Tip(
                "Check the collector is at least a volt above the emitter. If it is not, the transistor is saturated and these sums do not hold.",
            ),
        ],
        Kind::TransistorSwitch => &[
            Heading("Off, or fully on"),
            Text(
                "Used as a switch, a transistor is either off or driven so hard that it is saturated. A saturated transistor drops only 0.1 to 0.3 V from collector to emitter, so the load gets nearly the whole supply.",
            ),
            Formula("I load = (Supply − Vce sat) ÷ R load"),
            Text(
                "The load, not the transistor, sets the current. The transistor's gain does not come into it, as long as the base is given enough.",
            ),
            Heading("The base resistor"),
            Text(
                "The base-emitter junction is a diode, so it needs a resistor to limit the current. The resistor has what is left of the input once the junction has taken its 0.7 V.",
            ),
            Formula("I base = (Vin − 0.7 V) ÷ R base"),
            Text(
                "A common rule is to give the base at least a tenth of the collector current, which is more than the gain alone would need, so the transistor is certain to saturate.",
            ),
            Tip(
                "Without the base resistor, a voltage source on the base would let a huge current flow.",
            ),
        ],
        Kind::InvertingAmp => &[
            Heading("Negative feedback holds the inputs together"),
            Text(
                "The op-amp's gain on its own is enormous, 100 000 or more. With the output joined back to the − input, it changes its output until its two inputs are at almost the same voltage, a difference of microvolts.",
            ),
            Heading("A virtual ground"),
            Text(
                "Here the + input is at ground, so the − input is held at 0 V as well. It is not connected to ground; the op-amp holds it there. The input resistor then carries Vin ÷ Rin.",
            ),
            Text(
                "The op-amp's input takes almost no current, so all of that current goes on through the feedback resistor to the output, and the output sits that voltage drop below 0 V.",
            ),
            Formula("Vout = −Vin × Rf ÷ Rin"),
            Text("The minus sign is the inversion: a positive input gives a negative output."),
            Tip(
                "An op-amp cannot output more than its supply. Past about two volts short of the rails, the output stops following.",
            ),
        ],
        Kind::OhmsLaw => &[
            Heading("Voltage, current and resistance"),
            Text(
                "Ohm's law ties the three together: for a resistor, the current is proportional to the voltage across it and inversely proportional to its resistance.",
            ),
            Formula("I = V ÷ R"),
            Text("Turned round, V = I × R and R = V ÷ I. Any two of them give the third."),
            Heading("Mind the prefixes"),
            Text(
                "Volts divided by ohms gives amps. With a resistance in kilohms the answer comes out in milliamps: 9 V ÷ 1 kΩ = 9 mA. With megohms, in microamps.",
            ),
            Tip(
                "A quick check: more resistance means less current, and more voltage means more current. If your answer goes the other way, the sum is upside down.",
            ),
        ],
        Kind::Power => &[
            Heading("Power is voltage times current"),
            Text(
                "Every watt a resistor dissipates turns into heat. The power in a part is the voltage across it times the current through it.",
            ),
            Formula("P = V × I"),
            Text(
                "With Ohm's law this is also P = I² × R and P = V² ÷ R. Use whichever suits the figures you have.",
            ),
            Heading("Ratings"),
            Text(
                "A resistor has a power rating, often ¼ W for the small leaded kind, and above it the part overheats. It is wise to keep to about half the rating.",
            ),
            Tip(
                "With two resistors in series, each one's power comes from the current, which is the same in both, and its own resistance. The supply voltage is shared between them, so V² ÷ R with the whole supply would be wrong.",
            ),
        ],
        Kind::ResistorBands => &[
            Heading("What the bands say"),
            Text(
                "Each color stands for a digit: black 0, brown 1, red 2, orange 3, yellow 4, green 5, blue 6, violet 7, grey 8, white 9.",
            ),
            Text(
                "On a four-band resistor, the first two bands are digits, the third is the multiplier and the fourth is the tolerance. A five-band resistor has three digits, then the multiplier and the tolerance.",
            ),
            Formula("Value = digits × multiplier"),
            Text(
                "The multiplier is a power of ten: black ×1, brown ×10, red ×100, orange ×1 000, and so on. Gold is ×0.1 and silver is ×0.01.",
            ),
            Heading("The tolerance"),
            Text(
                "Gold is ±5 %, silver ±10 %, brown ±1 % and red ±2 %. A resistor with no tolerance band is ±20 %.",
            ),
            Tip(
                "Read from the end away from the tolerance band, which is set a little apart from the others. Gold and silver are never the first band.",
            ),
        ],
        Kind::CapacitorCode => &[
            Heading("Two figures and a count of zeros"),
            Text(
                "Small capacitors are too small to print a value on, so they carry a code: two figures and a third digit that says how many zeros follow, in picofarads (pF).",
            ),
            Formula("104 = 10 and four zeros = 100 000 pF = 100 nF = 0.1 µF"),
            Text(
                "Below 100 pF the number is the value itself: 47 is 47 pF. An R stands for a decimal point, so 4R7 is 4.7 pF.",
            ),
            Heading("The letter"),
            Text("A letter after the digits is the tolerance: J is ±5 %, K ±10 % and M ±20 %."),
            Heading("Converting"),
            Text(
                "1000 pF is 1 nF, and 1000 nF is 1 µF. So 104 is 0.1 µF, the most common bypass capacitor, and 105 is 1 µF.",
            ),
            Tip("A 3 as the last digit means ×1 000, so 473 is 47 000 pF, or 47 nF."),
        ],
        Kind::NonInvertingAmp => &[
            Heading("Negative feedback holds the inputs together"),
            Text(
                "The op-amp's gain on its own is enormous. With the output joined back to the − input, it changes its output until the − input is at the same voltage as the + input, which is Vin.",
            ),
            Heading("Two resistors make a divider"),
            Text(
                "The resistor from the − input to ground then has Vin across it, so it carries Vin ÷ Rg. The op-amp's input takes almost nothing, so the same current flows through the feedback resistor. The output is Vin plus the drop across that resistor.",
            ),
            Formula("Vout = Vin × (1 + Rf ÷ Rg)"),
            Text(
                "The gain is never less than 1, and the output is not inverted. The signal goes straight into the op-amp's input, so the source is hardly loaded at all.",
            ),
            Tip(
                "An op-amp cannot output more than its supply. Past about two volts short of the rails, the output stops following.",
            ),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_theory_with_no_stray_spaces() {
        for kind in Kind::ALL {
            let blocks = theory(kind);
            assert!(blocks.len() >= 4, "{kind:?}");
            for block in blocks {
                let (Heading(text) | Text(text) | Formula(text) | Tip(text)) = block;
                assert!(
                    !text.contains("  ") || matches!(block, Formula(_)),
                    "{text}"
                );
            }
        }
    }
}
