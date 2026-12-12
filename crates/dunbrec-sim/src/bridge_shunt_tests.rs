//! The TIP120, the bridge rectifier and the TL431.

use dunbrec_core::{ComponentKind as K, ModelLibrary, NetlistBuilder, Polarity, Waveform};

use crate::{Circuit, OperatingPoint, operating_point};

fn dc(volts: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Dc(volts),
    }
}

fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}

fn amps(a: f64) -> K {
    K::CurrentSource {
        waveform: Waveform::Dc(a),
    }
}

fn solve(netlist: &dunbrec_core::Netlist, model: &str) -> OperatingPoint {
    let mut models = ModelLibrary::new();
    if !model.is_empty() {
        models.insert(dunbrec_core::parts::standard_model(model).unwrap());
    }
    let circuit = Circuit::from_netlist(netlist, &models).unwrap();
    operating_point(&circuit).unwrap()
}

// ----- TIP120 -----

/// A TIP120 with `base` amps into its base and 12 V behind `load` ohms on its
/// collector: (V(collector), V(base)).
fn tip120(base: f64, load: f64) -> (f64, f64) {
    let netlist = NetlistBuilder::new()
        .element("VC", dc(12.0), &["top", "0"])
        .element("RL", r(load), &["top", "c"])
        .element("IB", amps(base), &["0", "b"])
        .element(
            "Q1",
            K::Bjt {
                polarity: Polarity::N,
                model: "TIP120".into(),
            },
            &["c", "b", "0"],
        )
        .build();
    let op = solve(&netlist, "TIP120");
    (
        op.voltage_by_name("c").unwrap(),
        op.voltage_by_name("b").unwrap(),
    )
}

#[test]
fn a_tip120_has_the_gain_of_a_darlington() {
    // 0.5 mA in: about 0.75 A out of a 12 V supply through 4 ohms.
    let (c, _) = tip120(0.5e-3, 4.0);
    let collector = (12.0 - c) / 4.0;
    let gain = collector / 0.5e-3;
    assert!((1000.0..2500.0).contains(&gain), "{gain}");
}

#[test]
fn a_tip120_needs_two_junctions_to_turn_on_and_saturates_near_a_volt_and_a_half() {
    // 12 mA in, 3 A wanted: it is saturated, and its base is well above
    // the 0.7 V of a single transistor.
    let (c, b) = tip120(12e-3, 3.0);
    assert!((0.8..2.2).contains(&c), "collector {c}");
    assert!((1.6..2.7).contains(&b), "base {b}");
    // With a tenth of a milliamp the base is still over a volt.
    let (_, b) = tip120(0.1e-3, 3.0);
    assert!((1.2..2.0).contains(&b), "base {b}");
}

// ----- the bridge rectifier -----

/// 10 V (either way round) across AC1 and AC2, a 1 kΩ load across + and -:
/// what the load gets.
fn bridge_output(source: f64) -> f64 {
    let netlist = NetlistBuilder::new()
        .element("VS", dc(source), &["ac1", "0"])
        .element("BR1", K::BridgeRectifier, &["ac1", "0", "plus", "minus"])
        .element("RL", r(1e3), &["plus", "minus"])
        .build();
    let op = solve(&netlist, "");
    op.voltage_by_name("plus").unwrap() - op.voltage_by_name("minus").unwrap()
}

#[test]
fn a_bridge_rectifier_gives_the_same_output_whichever_way_the_input_goes() {
    let forward = bridge_output(10.0);
    let backward = bridge_output(-10.0);
    // Two diodes of about 0.6 V each at 8 mA.
    assert!((8.0..9.2).contains(&forward), "{forward}");
    assert!((forward - backward).abs() < 1e-6, "{forward} {backward}");
}

// ----- the TL431 -----

/// A TL431 fed from `supply` volts through 1 kΩ, with `top` ohms from K to
/// REF and `bottom` from REF to A: what K sits at.
fn shunt(supply: f64, top: f64, bottom: f64) -> f64 {
    let netlist = NetlistBuilder::new()
        .element("VS", dc(supply), &["s", "0"])
        .element("RS", r(1e3), &["s", "k"])
        .element("RT", r(top), &["k", "ref"])
        .element("RB", r(bottom), &["ref", "0"])
        .element("U1", K::Tl431, &["ref", "0", "k"])
        .build();
    solve(&netlist, "").voltage_by_name("k").unwrap()
}

#[test]
fn a_tl431_holds_k_at_the_reference_times_its_divider() {
    // Equal resistors: twice 2.495 V.
    let k = shunt(12.0, 10e3, 10e3);
    assert!((4.95..5.05).contains(&k), "{k}");
    // 2.495 V times (1 + 30 / 10): about 10 V.
    let k = shunt(15.0, 30e3, 10e3);
    assert!((9.9..10.1).contains(&k), "{k}");
    // Joined straight to K it holds 2.5 V.
    let k = shunt(5.0, 1.0, 1e12);
    assert!((2.45..2.6).contains(&k), "{k}");
}

#[test]
fn a_tl431_ignores_the_supply_once_it_is_regulating() {
    let low = shunt(9.0, 10e3, 10e3);
    let high = shunt(18.0, 10e3, 10e3);
    // Nine volts more supply moves K by less than 20 mV.
    assert!((high - low).abs() < 0.02, "{low} {high}");
}

#[test]
fn a_tl431_does_not_conduct_below_its_reference() {
    // REF held at 2 V: nothing flows, and K rises to the supply.
    let netlist = NetlistBuilder::new()
        .element("VS", dc(12.0), &["s", "0"])
        .element("RS", r(1e3), &["s", "k"])
        .element("VR", dc(2.0), &["ref", "0"])
        .element("U1", K::Tl431, &["ref", "0", "k"])
        .build();
    let k = solve(&netlist, "").voltage_by_name("k").unwrap();
    assert!(k > 11.9, "{k}");
    // REF held at 3 V: it is pulled down to what its output stage needs.
    let netlist = NetlistBuilder::new()
        .element("VS", dc(12.0), &["s", "0"])
        .element("RS", r(1e3), &["s", "k"])
        .element("VR", dc(3.0), &["ref", "0"])
        .element("U1", K::Tl431, &["ref", "0", "k"])
        .build();
    let k = solve(&netlist, "").voltage_by_name("k").unwrap();
    assert!((1.5..2.6).contains(&k), "{k}");
}
