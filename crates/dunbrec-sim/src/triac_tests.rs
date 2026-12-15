//! The triac.

use dunbrec_core::{ComponentKind as K, ModelLibrary, NetlistBuilder, Waveform};

use crate::{Circuit, operating_point};

fn dc(volts: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Dc(volts),
    }
}

fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}

/// The voltage at MT2, with `supply` volts behind 100 Ω and `gate` volts
/// behind 1 kΩ on the gate; MT1 is at ground.
fn mt2(supply: f64, gate: f64) -> f64 {
    let netlist = NetlistBuilder::new()
        .element("VS", dc(supply), &["s", "0"])
        .element("RL", r(100.0), &["s", "a"])
        .element("VG", dc(gate), &["vg", "0"])
        .element("RG", r(1e3), &["vg", "g"])
        .element("Q1", K::Triac, &["0", "a", "g"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let op = operating_point(&circuit).unwrap();
    op.voltage_by_name("a").unwrap()
}

#[test]
fn a_triac_blocks_both_ways_until_the_gate_is_driven() {
    assert!(mt2(12.0, 0.0) > 11.9);
    assert!(mt2(-12.0, 0.0) < -11.9);
}

#[test]
fn a_triac_turns_on_in_the_first_and_third_quadrants() {
    // MT2 and G both positive.
    let on = mt2(12.0, 5.0);
    assert!((0.7..1.6).contains(&on), "{on}");
    // Both negative.
    let on = mt2(-12.0, -5.0);
    assert!((-1.6..-0.7).contains(&on), "{on}");
}

#[test]
fn a_triac_stays_on_without_the_gate_until_the_current_stops() {
    use crate::{TransientOptions, transient};
    // A 1 kHz, 12 V sine across a triac and a load, with the gate pulsed
    // (from a pulse source, through 1 kΩ) in the first half cycle only.
    let gate = Waveform::Pwl(vec![
        (0.0, 0.0),
        (50e-6, 0.0),
        (50.1e-6, 5.0),
        (100e-6, 5.0),
        (100.1e-6, 0.0),
    ]);
    let mains = Waveform::Sine {
        offset: 0.0,
        amplitude: 12.0,
        frequency: 1e3,
        damping: 0.0,
        delay: 0.0,
        phase: 0.0,
    };
    let netlist = NetlistBuilder::new()
        .element("VS", K::VoltageSource { waveform: mains }, &["s", "0"])
        .element("RL", r(100.0), &["s", "a"])
        .element("VG", K::VoltageSource { waveform: gate }, &["vg", "0"])
        .element("RG", r(1e3), &["vg", "g"])
        .element("Q1", K::Triac, &["0", "a", "g"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let res = transient(circuit, TransientOptions::new(2e-3).with_max_step(2e-6)).unwrap();
    let at = |t: f64| {
        let i = res.times.iter().position(|&x| x >= t).unwrap();
        res.voltage("a").unwrap()[i]
    };
    // On at the crest of the first half cycle (250 µs), with no gate.
    assert!(at(250e-6).abs() < 2.0, "{}", at(250e-6));
    // Off in the second half cycle: it blocks the negative crest.
    assert!(at(750e-6) < -11.0, "{}", at(750e-6));
}
