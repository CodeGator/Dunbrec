//! The 7805 and LM317 models, checked against their data sheets.

use dunbrec_core::{ComponentKind as K, ModelLibrary, Netlist, NetlistBuilder, Waveform};

use crate::{Circuit, OperatingPoint, TransientOptions, ac_analysis, operating_point, transient};

fn dc(volts: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Dc(volts),
    }
}

fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}

fn c(farads: f64) -> K {
    K::Capacitor {
        capacitance: farads,
        initial_voltage: None,
    }
}

fn solve(netlist: &Netlist) -> OperatingPoint {
    let circuit = Circuit::from_netlist(netlist, &ModelLibrary::new()).unwrap();
    assert!(circuit.warnings().is_empty(), "{:?}", circuit.warnings());
    operating_point(&circuit).unwrap()
}

/// A 7805 fed `volts` from source `VIN`, with its output on net `out`.
fn fixed(volts: f64) -> NetlistBuilder {
    NetlistBuilder::new()
        .element("VIN", dc(volts), &["in", "0"])
        .element("U1", K::Lm7805, &["in", "pin2", "out"])
        // Measures the ground pin's current. ("gnd" would be ground itself.)
        .element("VG", dc(0.0), &["pin2", "0"])
}

/// An LM317 fed `volts`, set by `r1` from its output to its adjustment pin
/// and `r2` from there to ground.
fn adjustable(volts: f64, r1: f64, r2: f64) -> NetlistBuilder {
    NetlistBuilder::new()
        .element("VIN", dc(volts), &["in", "0"])
        .element("U1", K::Lm317, &["adj", "out", "in"])
        .element("R1", r(r1), &["out", "adj"])
        .element("R2", r(r2), &["adj", "0"])
}

/// The output with `load` ohms from it to ground.
fn loaded(b: NetlistBuilder, load: f64) -> f64 {
    let netlist = b.element("RL", r(load), &["out", "0"]).build();
    solve(&netlist).voltage_by_name("out").unwrap()
}

// ----- the 7805 -----

#[test]
fn a_7805_holds_5_volts_over_its_loads_and_inputs() {
    // 5 mA to 1.5 A: the data sheet's load regulation is 10 mV typical.
    let light = loaded(fixed(10.0), 1e3);
    let heavy = loaded(fixed(10.0), 3.33);
    for out in [light, heavy] {
        assert!((out - 5.0).abs() < 0.05, "{light} {heavy}");
    }
    assert!((light - heavy).abs() < 0.025, "{light} {heavy}");
    // 7.5 to 25 V in: a few millivolts.
    let (low, high) = (loaded(fixed(7.5), 10.0), loaded(fixed(25.0), 10.0));
    assert!((low - high).abs() < 0.015, "{low} {high}");
    // With nothing on it at all.
    let open = solve(&fixed(12.0).build()).voltage_by_name("out").unwrap();
    assert!((open - 5.0).abs() < 0.1, "{open}");
}

#[test]
fn a_7805_drops_out_about_2_volts_below_its_input() {
    // Data sheet: 2 V at 1 A, about 1.5 V with a light load.
    for (load, dropout) in [(500.0, 1.45), (10.0, 1.75), (5.0, 1.9)] {
        let out = loaded(fixed(5.5), load);
        assert!(
            (5.5 - out - dropout).abs() < 0.3,
            "{load} ohms: out {out}, drop {}",
            5.5 - out
        );
    }
    // With no input there is no output.
    assert!(loaded(fixed(0.0), 100.0).abs() < 0.05);
}

#[test]
fn a_7805_draws_its_quiescent_current_and_limits_its_output() {
    for (volts, current) in [(10.0, 5.0e-3), (35.0, 5.5e-3)] {
        let netlist = fixed(volts).element("RL", r(1e3), &["out", "0"]).build();
        // What comes out of the ground pin.
        let ground = solve(&netlist).current("VG").unwrap();
        assert!((ground - current).abs() < 0.8e-3, "{volts} V: {ground}");
    }
    // Into a short: about 2.2 A with little across the chip, much less with
    // 30 V across it (data sheet, figure 10).
    let short = |volts: f64| loaded(fixed(volts), 0.01) / 0.01;
    let (near, far) = (short(10.0), short(30.0));
    assert!((1.8..2.6).contains(&near), "{near}");
    assert!((0.5..1.4).contains(&far), "{far}");
}

#[test]
fn a_7805_keeps_ripple_out() {
    let netlist = fixed(10.0).element("RL", r(10.0), &["out", "0"]).build();
    let result = ac_analysis(&netlist, &ModelLibrary::new(), "VIN", &[120.0]).unwrap();
    let out = result.node("out").unwrap();
    let rejection = -20.0 * result.voltages[0][out.0].norm().log10();
    // Data sheet: 80 dB typical, 62 dB at least.
    assert!(rejection > 60.0, "{rejection} dB");
}

// ----- the LM317 -----

#[test]
fn an_lm317_is_set_by_its_two_resistors() {
    // 1.25 V × (1 + 720 / 240) + 50 µA × 720 = 5.04 V.
    for (r2, wanted) in [(240.0, 2.51), (720.0, 5.04), (2.2e3, 12.82)] {
        let netlist = adjustable(18.0, 240.0, r2)
            .element("RL", r(100.0), &["out", "0"])
            .build();
        let op = solve(&netlist);
        let out = op.voltage_by_name("out").unwrap();
        let adjust = op.voltage_by_name("adj").unwrap();
        assert!((out - wanted).abs() < 0.08, "{r2}: out {out}");
        assert!(
            (out - adjust - 1.25).abs() < 0.015,
            "{r2}: {}",
            out - adjust
        );
        // What flows in R2 beyond R1's current leaves the adjustment pin.
        let pin = adjust / r2 - (out - adjust) / 240.0;
        assert!((pin - 50e-6).abs() < 3e-6, "{r2}: {pin}");
    }
    // From 10 mA to 1.5 A the output barely moves.
    let at = |load| loaded(adjustable(10.0, 240.0, 720.0), load);
    let (light, heavy) = (at(500.0), at(3.4));
    assert!((light - heavy).abs() < 0.02, "{light} {heavy}");
}

#[test]
fn an_lm317_needs_its_minimum_load() {
    // 1 kΩ from OUT to ADJ draws 1.25 mA, under the 3.5 mA the chip passes
    // to its output: the output climbs.
    let idle = solve(&adjustable(15.0, 1e3, 3e3).build());
    let out = idle.voltage_by_name("out").unwrap();
    assert!(out > 8.0, "{out}");
    // A load that takes it brings the output to where it was set.
    let held = loaded(adjustable(15.0, 1e3, 3e3), 1e3);
    assert!((held - 5.16).abs() < 0.1, "{held}");
}

#[test]
fn an_lm317_drops_out_and_limits_its_current() {
    // Data sheet, figure 6-18, at 25 °C: 1.5 V at 20 mA, 2 V at 1 A.
    for (load, dropout) in [(250.0, 1.5), (5.6, 2.0)] {
        // Set far above what the input allows.
        let out = loaded(adjustable(8.0, 240.0, 2.2e3), load);
        assert!(
            (8.0 - out - dropout).abs() < 0.35,
            "{load} ohms: drop {}",
            8.0 - out
        );
    }
    // Figure 6-16: about 2.2 A up to 13 V across the chip, 0.4 A at 40 V.
    let short = |volts: f64| loaded(adjustable(volts, 240.0, 720.0), 0.01) / 0.01;
    let (near, far) = (short(10.0), short(40.0));
    assert!((1.8..2.6).contains(&near), "{near}");
    assert!((0.2..0.8).contains(&far), "{far}");
}

#[test]
fn a_capacitor_on_the_adjustment_pin_keeps_more_ripple_out() {
    let rejection = |capacitor: bool| {
        let mut b = adjustable(15.0, 240.0, 1.68e3).element("RL", r(20.0), &["out", "0"]);
        if capacitor {
            b = b.element("CA", c(10e-6), &["adj", "0"]);
        }
        let result = ac_analysis(&b.build(), &ModelLibrary::new(), "VIN", &[120.0]).unwrap();
        let out = result.node("out").unwrap();
        -20.0 * result.voltages[0][out.0].norm().log10()
    };
    let (without, with) = (rejection(false), rejection(true));
    assert!(without > 50.0, "{without} dB");
    assert!(with > without - 1.0, "{without} {with}");
}

// ----- both, at work -----

/// Both regulators, each set for about 5 V.
fn both(input: Waveform) -> [(&'static str, NetlistBuilder); 2] {
    let source = || K::VoltageSource {
        waveform: input.clone(),
    };
    [
        (
            "7805",
            NetlistBuilder::new()
                .element("VIN", source(), &["in", "0"])
                .element("U1", K::Lm7805, &["in", "0", "out"]),
        ),
        (
            "LM317",
            NetlistBuilder::new()
                .element("VIN", source(), &["in", "0"])
                .element("U1", K::Lm317, &["adj", "out", "in"])
                .element("R1", r(240.0), &["out", "adj"])
                .element("R2", r(720.0), &["adj", "0"]),
        ),
    ]
}

#[test]
fn regulators_settle_with_any_output_capacitor() {
    // A load switched on and off by a current source.
    let pulse = Waveform::Pulse {
        v1: 0.0,
        v2: 0.8,
        delay: 2e-3,
        rise: 1e-6,
        fall: 1e-6,
        width: 4e-3,
        period: 0.0,
    };
    for capacitor in [0.0, 100e-9, 10e-6, 1000e-6] {
        for (name, b) in both(Waveform::Dc(10.0)) {
            let load = K::CurrentSource {
                waveform: pulse.clone(),
            };
            let mut b = b
                .element("IL", load, &["out", "0"])
                .element("RL", r(500.0), &["out", "0"]);
            if capacitor > 0.0 {
                b = b.element("CO", c(capacitor), &["out", "0"]);
            }
            let circuit = Circuit::from_netlist(&b.build(), &ModelLibrary::new()).unwrap();
            let options = TransientOptions::new(10e-3).with_max_step(20e-6);
            let result = transient(circuit, options).unwrap();
            let out = result.voltage("out").unwrap();
            // Settled, both with the load and after it, with no ringing left.
            for (from, to) in [(4.5e-3, 5.9e-3), (8.5e-3, 10e-3)] {
                for (t, v) in result.times.iter().zip(out) {
                    if (from..to).contains(t) {
                        assert!((v - 5.02).abs() < 0.08, "{name}, {capacitor} F: {v} at {t}");
                    }
                }
            }
        }
    }
}

#[test]
fn regulators_come_up_on_a_rippling_supply() {
    // A rectifier's smoothed output: from nothing to 12 V, then 100 Hz ripple.
    let supply = Waveform::Pwl(
        (0..60)
            .map(|n| {
                let t = f64::from(n) * 1e-3;
                let ripple = if n % 10 == 0 {
                    12.0
                } else {
                    12.0 - f64::from(n % 10) * 0.25
                };
                (t, if n == 0 { 0.0 } else { ripple })
            })
            .collect(),
    );
    for (name, b) in both(supply) {
        let netlist = b
            .element("CI", c(330e-9), &["in", "0"])
            .element("CO", c(100e-9), &["out", "0"])
            .element("RL", r(50.0), &["out", "0"])
            .build();
        let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
        let result = transient(circuit, TransientOptions::new(60e-3).with_max_step(50e-6)).unwrap();
        for (t, v) in result.times.iter().zip(result.voltage("out").unwrap()) {
            if *t > 5e-3 {
                assert!((v - 5.02).abs() < 0.08, "{name}: {v} at {t}");
            }
        }
    }
}
