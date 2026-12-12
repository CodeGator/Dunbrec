//! The 74HC165, 74HC138, CD4511, 74HC151, 74HC157 and 74HC14.

use dunbrec_core::{
    ComponentKind as K, LogicIc, ModelLibrary, NetlistBuilder, PinDomain, Waveform,
};

use crate::{Circuit, TransientOptions, TransientResult, transient};

fn source(waveform: Waveform) -> K {
    K::VoltageSource { waveform }
}

/// A 5 V signal that is high between each pair of `times`.
fn highs(times: &[(f64, f64)]) -> Waveform {
    let mut points = vec![(0.0, 0.0)];
    for &(from, to) in times {
        points.extend([
            (from, 0.0),
            (from + 10e-9, 5.0),
            (to, 5.0),
            (to + 10e-9, 0.0),
        ]);
    }
    Waveform::Pwl(points)
}

fn level(high: bool) -> Waveform {
    Waveform::Dc(if high { 5.0 } else { 0.0 })
}

/// A chip with `drive` on each input pin in order, and a resistor on each
/// output, run to `stop`.
fn run(part: LogicIc, drive: &[Waveform], stop: f64) -> TransientResult {
    let pins = part.pins();
    let nets: Vec<String> = (0..pins.len()).map(|i| format!("p{i}")).collect();
    let refs: Vec<&str> = nets.iter().map(String::as_str).collect();
    let mut b = NetlistBuilder::new().element("U1", K::LogicIc { part }, &refs);
    let mut inputs = drive.iter();
    for (i, pin) in pins.iter().enumerate() {
        if pin.domain == PinDomain::DigitalIn {
            let w = inputs.next().expect("a level for every input").clone();
            b = b.element(&format!("V{i}"), source(w), &[&nets[i], "0"]);
        } else {
            b = b.element(
                &format!("R{i}"),
                K::Resistor { resistance: 10e3 },
                &[&nets[i], "0"],
            );
        }
    }
    assert!(inputs.next().is_none(), "a level too many");
    let circuit = Circuit::from_netlist(&b.build(), &ModelLibrary::new()).unwrap();
    transient(circuit, TransientOptions::new(stop)).unwrap()
}

/// The outputs of `part`, high or low, at time `t`.
fn outputs(res: &TransientResult, part: LogicIc, t: f64) -> Vec<bool> {
    let i = res.times.partition_point(|&x| x <= t) - 1;
    part.pins()
        .iter()
        .enumerate()
        .filter(|(_, pin)| pin.domain == PinDomain::DigitalOut)
        .map(|(k, _)| res.voltage(&format!("p{k}")).unwrap()[i] > 2.5)
        .collect()
}

/// What the outputs show with steady inputs.
fn settled(part: LogicIc, inputs: &[bool]) -> Vec<bool> {
    let drive: Vec<_> = inputs.iter().map(|&b| level(b)).collect();
    outputs(&run(part, &drive, 1e-6), part, 1e-6)
}

fn bits_of(word: usize, count: usize) -> Vec<bool> {
    (0..count).map(|k| word >> k & 1 == 1).collect()
}

#[test]
fn a_74hc138_lowers_only_the_output_the_address_names() {
    for address in 0..8 {
        // [A0, A1, A2, /E1, /E2, E3]
        let mut inputs = bits_of(address, 3);
        inputs.extend([false, false, true]);
        let out = settled(LogicIc::Hc138, &inputs);
        let wanted: Vec<bool> = (0..8).map(|k| k != address).collect();
        assert_eq!(out, wanted, "address {address}");
    }
}

#[test]
fn a_74hc138_needs_all_three_enables() {
    for (e1, e2, e3) in [
        (true, false, true),
        (false, true, true),
        (false, false, false),
    ] {
        let out = settled(LogicIc::Hc138, &[true, false, true, e1, e2, e3]);
        assert_eq!(out, [true; 8], "/E1 {e1}, /E2 {e2}, E3 {e3}");
    }
}

/// Segments a to g.
fn segments(letters: &str) -> Vec<bool> {
    "abcdefg".chars().map(|c| letters.contains(c)).collect()
}

#[test]
fn a_cd4511_lights_the_segments_of_its_code() {
    let shown = [
        "abcdef", "bc", "abdeg", "abcdg", "bcfg", "acdfg", "cdefg", "abc", "abcdefg", "abcfg",
    ];
    for (digit, letters) in shown.iter().enumerate() {
        // [A, B, C, D, /LT, /BI, LE]
        let mut inputs = bits_of(digit, 4);
        inputs.extend([true, true, false]);
        assert_eq!(
            settled(LogicIc::Cd4511, &inputs),
            segments(letters),
            "digit {digit}"
        );
    }
    for code in 10..16 {
        let mut inputs = bits_of(code, 4);
        inputs.extend([true, true, false]);
        assert_eq!(
            settled(LogicIc::Cd4511, &inputs),
            segments(""),
            "code {code}"
        );
    }
}

#[test]
fn a_cd4511_lamp_test_and_blanking() {
    // Code 1, with /LT low and then /BI low.
    assert_eq!(
        settled(
            LogicIc::Cd4511,
            &[true, false, false, false, false, true, false]
        ),
        segments("abcdefg")
    );
    assert_eq!(
        settled(
            LogicIc::Cd4511,
            &[true, false, false, false, true, false, false]
        ),
        segments("")
    );
}

#[test]
fn a_cd4511_holds_its_code_while_le_is_high() {
    // A is high until 2 µs, so the code is 1, then 0; LE goes high at 1 µs.
    let drive = [
        highs(&[(0.0, 2e-6)]),
        level(false),
        level(false),
        level(false),
        level(true),
        level(true),
        highs(&[(1e-6, 10e-6)]),
    ];
    let res = run(LogicIc::Cd4511, &drive, 4e-6);
    assert_eq!(outputs(&res, LogicIc::Cd4511, 0.8e-6), segments("bc"));
    // Held at 1 although A has gone low.
    assert_eq!(outputs(&res, LogicIc::Cd4511, 3.5e-6), segments("bc"));
    // The same wiring without the latch follows the code to 0.
    let mut drive = drive;
    drive[6] = level(false);
    let res = run(LogicIc::Cd4511, &drive, 4e-6);
    assert_eq!(outputs(&res, LogicIc::Cd4511, 3.5e-6), segments("abcdef"));
}

#[test]
fn a_74hc151_passes_the_data_input_that_is_selected() {
    for select in 0..8 {
        // [S0, S1, S2, /E, D0 to D7]: only the chosen input is high.
        let mut inputs = bits_of(select, 3);
        inputs.push(false);
        inputs.extend((0..8).map(|k| k == select));
        assert_eq!(
            settled(LogicIc::Hc151, &inputs),
            [true, false],
            "input {select}"
        );
        // And with everything but that input high, the other way.
        let mut inputs = bits_of(select, 3);
        inputs.push(false);
        inputs.extend((0..8).map(|k| k != select));
        assert_eq!(settled(LogicIc::Hc151, &inputs), [false, true]);
    }
    // Disabled: Y low whatever the data.
    let mut inputs = vec![false, false, false, true];
    inputs.extend([true; 8]);
    assert_eq!(settled(LogicIc::Hc151, &inputs), [false, true]);
}

#[test]
fn a_74hc157_picks_a_or_b_for_each_of_its_four_outputs() {
    // [S, /E, 1A, 1B, 2A, 2B, 3A, 3B, 4A, 4B]: the A inputs high, the B low.
    let a_high = |select: bool, enable_off: bool| {
        let mut inputs = vec![select, enable_off];
        for _ in 0..4 {
            inputs.extend([true, false]);
        }
        settled(LogicIc::Hc157, &inputs)
    };
    assert_eq!(a_high(false, false), [true; 4]);
    assert_eq!(a_high(true, false), [false; 4]);
    assert_eq!(a_high(false, true), [false; 4]);
    // Each output has its own inputs.
    let out = settled(
        LogicIc::Hc157,
        &[
            true, false, true, false, false, true, true, false, false, true,
        ],
    );
    assert_eq!(out, [false, true, false, true]);
}

#[test]
fn a_74hc14_inverts_each_of_its_six_inputs() {
    let inputs = [true, false, true, false, false, true];
    let out = settled(LogicIc::Hc14, &inputs);
    assert_eq!(out, inputs.map(|b| !b));
}

#[test]
fn a_74hc14_turns_over_at_different_voltages_up_and_down() {
    // A ramp up to 5 V in 5 µs and down again. At 2.0 V an input has not yet
    // read high on the way up, and has not yet let go on the way down.
    let ramp = Waveform::Pwl(vec![(0.0, 0.0), (5e-6, 5.0), (10e-6, 0.0)]);
    let mut drive = vec![ramp];
    drive.extend((0..5).map(|_| level(false)));
    let res = run(LogicIc::Hc14, &drive, 10e-6);
    assert!(outputs(&res, LogicIc::Hc14, 1.9e-6)[0], "2.0 V going up");
    assert!(!outputs(&res, LogicIc::Hc14, 3.0e-6)[0], "3.0 V going up");
    assert!(!outputs(&res, LogicIc::Hc14, 8.1e-6)[0], "2.0 V going down");
    assert!(outputs(&res, LogicIc::Hc14, 9.0e-6)[0], "1.0 V going down");
}

#[test]
fn a_74hc165_loads_in_parallel_and_shifts_out_the_last_stage_first() {
    let word = 0b1010_0110_usize;
    // [/PL, CP, /CE, DS, D0 to D7]: /PL low until 1 µs, then 8 clocks.
    let clocks: Vec<(f64, f64)> = (0..8)
        .map(|i| {
            let t = 2e-6 + f64::from(i) * 2e-6;
            (t, t + 1e-6)
        })
        .collect();
    let mut drive = vec![
        highs(&[(1e-6, 30e-6)]),
        highs(&clocks),
        level(false),
        level(false),
    ];
    drive.extend(bits_of(word, 8).into_iter().map(level));
    let res = run(LogicIc::Hc165, &drive, 20e-6);
    // Loaded: Q7 is D7, and /Q7 is its complement.
    assert_eq!(outputs(&res, LogicIc::Hc165, 0.9e-6), [true, false]);
    // Each clock moves the next bit down to Q7, then zeros follow.
    for step in 0..8 {
        let t = 2e-6 + f64::from(step) * 2e-6 + 1.9e-6;
        let q7 = outputs(&res, LogicIc::Hc165, t)[0];
        assert_eq!(
            q7,
            word << (step + 1) >> 7 & 1 == 1,
            "after clock {}",
            step + 1
        );
    }
}

#[test]
fn a_74hc165_does_not_shift_while_loading_or_while_the_clock_is_held() {
    // /PL low throughout: the clock changes nothing.
    let mut drive = vec![
        level(false),
        highs(&[(2e-6, 3e-6)]),
        level(false),
        level(true),
    ];
    drive.extend(bits_of(0b1000_0000, 8).into_iter().map(level));
    let res = run(LogicIc::Hc165, &drive, 6e-6);
    assert_eq!(outputs(&res, LogicIc::Hc165, 5e-6), [true, false]);
    // /CE high holds the clock off.
    let mut drive = vec![
        highs(&[(0.5e-6, 10e-6)]),
        highs(&[(2e-6, 3e-6)]),
        level(true),
        level(false),
    ];
    drive.extend(bits_of(0b1000_0000, 8).into_iter().map(level));
    let res = run(LogicIc::Hc165, &drive, 6e-6);
    assert_eq!(outputs(&res, LogicIc::Hc165, 5e-6), [true, false]);
}
