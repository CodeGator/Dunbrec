//! The SCR.

use dunbrec_core::{ComponentKind as K, ModelLibrary, NetlistBuilder, Waveform};

use crate::{Circuit, TransientOptions, operating_point, transient};

fn dc(volts: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Dc(volts),
    }
}

fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}

/// The voltage at the SCR's anode, with `supply` volts behind 100 Ω and
/// `gate` volts behind 1 kΩ on the gate.
fn anode(supply: f64, gate: f64) -> f64 {
    let netlist = NetlistBuilder::new()
        .element("VS", dc(supply), &["s", "0"])
        .element("RL", r(100.0), &["s", "a"])
        .element("VG", dc(gate), &["vg", "0"])
        .element("RG", r(1e3), &["vg", "g"])
        .element("Q1", K::Scr, &["a", "0", "g"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let op = operating_point(&circuit).unwrap();
    op.voltage_by_name("a").unwrap()
}

#[test]
fn an_scr_blocks_until_the_gate_is_driven() {
    // Off: nothing flows, and the anode sits at the supply.
    let off = anode(12.0, 0.0);
    assert!(off > 11.9, "{off}");
    // Backwards, it blocks too.
    let back = anode(-12.0, 0.0);
    assert!(back < -11.9, "{back}");
    // Driven with 5 V behind 1 kΩ it is on, with about a volt across it.
    let on = anode(12.0, 5.0);
    assert!((0.7..1.6).contains(&on), "{on}");
    // A gate voltage below what its junction needs does nothing.
    let low = anode(12.0, 0.4);
    assert!(low > 11.9, "{low}");
}

#[test]
fn an_scr_stays_on_when_the_gate_is_released_until_the_current_stops() {
    // The gate is pulsed from 10 µs to 20 µs. The supply is 12 V, dropping to
    // nothing from 60 µs to 110 µs, which is below the holding current.
    let gate = Waveform::Pwl(vec![
        (0.0, 0.0),
        (10e-6, 0.0),
        (10.1e-6, 5.0),
        (20e-6, 5.0),
        (20.1e-6, 0.0),
    ]);
    let supply = Waveform::Pwl(vec![
        (0.0, 12.0),
        (60e-6, 12.0),
        (60.1e-6, 0.0),
        (110e-6, 0.0),
        (130e-6, 12.0),
    ]);
    let netlist = NetlistBuilder::new()
        .element("VS", K::VoltageSource { waveform: supply }, &["s", "0"])
        .element("RL", r(100.0), &["s", "a"])
        .element("VG", K::VoltageSource { waveform: gate }, &["vg", "0"])
        .element("RG", r(1e3), &["vg", "g"])
        .element("Q1", K::Scr, &["a", "0", "g"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let options = TransientOptions::new(160e-6).with_max_step(0.1e-6);
    let res = transient(circuit, options).unwrap();
    let at = |t: f64| {
        let i = res.times.iter().position(|&x| x >= t).unwrap();
        res.voltage("a").unwrap()[i]
    };
    assert!(at(5e-6) > 11.9, "off before the pulse: {}", at(5e-6));
    assert!(at(15e-6) < 2.0, "on during the pulse: {}", at(15e-6));
    assert!(at(40e-6) < 2.0, "still on without the gate: {}", at(40e-6));
    assert!(
        at(150e-6) > 11.9,
        "off after the current stopped: {}",
        at(150e-6)
    );
}
