//! Transformer tests against the equations of two coupled inductors.

use std::f64::consts::TAU;

use dunbrec_core::{
    ComponentKind as K, DeviceModel, LedColour, ModelKind, ModelLibrary, NetlistBuilder, Waveform,
};
use num_complex::Complex64 as C64;

use crate::{
    Circuit, SimError, SimWarning, Transient, TransientOptions, ac_analysis, operating_point,
    transient,
};

fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}

fn sine(amplitude: f64, frequency: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Sine {
            offset: 0.0,
            amplitude,
            frequency,
            delay: 0.0,
            damping: 0.0,
            phase: 0.0,
        },
    }
}

fn dc(volts: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Dc(volts),
    }
}

/// A transformer with the given values and no centre tap.
fn t(ratio: f64, lp: f64, coupling: f64, rp: f64, rs: f64) -> K {
    K::Transformer {
        ratio,
        primary_inductance: lp,
        coupling,
        primary_resistance: rp,
        secondary_resistance: rs,
        centre_tapped: false,
    }
}

/// A source driving the primary of `kind`, with `load` on its secondary.
fn loaded(source: K, kind: K, load: f64) -> NetlistBuilder {
    NetlistBuilder::new()
        .element("V1", source, &["in", "0"])
        .element("T1", kind, &["in", "0", "out", "0"])
        .element("RL", r(load), &["out", "0"])
}

fn circuit(b: NetlistBuilder) -> Result<Circuit, SimError> {
    Circuit::from_netlist(&b.build(), &ModelLibrary::new())
}

/// The secondary voltage per primary volt, and the primary current, from
/// solving the two winding equations by hand.
fn expected((ratio, lp, k, rp, rs): (f64, f64, f64, f64, f64), load: f64, f: f64) -> (C64, C64) {
    let ls = lp / (ratio * ratio);
    let w = TAU * f;
    let (zp, zs) = (C64::new(rp, w * lp), C64::new(rs + load, w * ls));
    let zm = C64::new(0.0, w * k * (lp * ls).sqrt());
    // 1 = zp·i1 + zm·i2,  0 = zm·i1 + zs·i2,  v_out = -load·i2.
    let det = zp * zs - zm * zm;
    let (i1, i2) = (zs / det, -zm / det);
    (-load * i2, i1)
}

#[test]
fn frequency_response_matches_coupled_inductors() {
    let values = (10.0, 10.0, 0.999, 10.0, 0.1);
    let (ratio, lp, k, rp, rs) = values;
    let netlist = loaded(sine(1.0, 50.0), t(ratio, lp, k, rp, rs), 100.0).build();
    let frequencies = [0.1, 1.0, 50.0, 1e3, 20e3];
    let ac = ac_analysis(&netlist, &ModelLibrary::new(), "V1", &frequencies).unwrap();
    let out = ac.response(ac.node("out").unwrap());
    for (&f, v) in frequencies.iter().zip(out) {
        let exact = expected(values, 100.0, f).0;
        assert!((v - exact).norm() < 1e-9, "{f} Hz: {v} not {exact}");
    }
    // In the middle of its range it steps down by the ratio, a little less
    // for the resistances, and does not invert.
    let middle = expected(values, 100.0, 50.0).0;
    assert!(middle.re > 0.09 && middle.re < 0.1, "{middle}");
    // Far below it, next to nothing gets through; far above, the leakage
    // inductance takes most of it.
    assert!(expected(values, 100.0, 0.1).0.norm() < 0.06);
    assert!(expected(values, 100.0, 200e3).0.norm() < 0.05);
}

#[test]
fn passes_no_dc_and_the_primary_draws_what_its_wire_allows() {
    let op =
        operating_point(&circuit(loaded(dc(5.0), t(10.0, 10.0, 0.999, 10.0, 0.1), 100.0)).unwrap())
            .unwrap();
    assert!(op.voltage_by_name("out").unwrap().abs() < 1e-12);
    assert!((op.current("T1").unwrap() - 0.5).abs() < 1e-9);
    assert!(op.warnings.is_empty(), "{:?}", op.warnings);
}

#[test]
fn a_secondary_with_no_ground_is_tied_down_and_said_so() {
    let b = NetlistBuilder::new()
        .element("V1", dc(1.0), &["in", "0"])
        .element("T1", t(1.0, 1.0, 0.99, 1.0, 1.0), &["in", "0", "a", "b"])
        .element("RL", r(100.0), &["a", "b"]);
    let c = circuit(b).unwrap();
    let [SimWarning::FloatingNodes { nodes }] = c.warnings() else {
        panic!("{:?}", c.warnings());
    };
    assert_eq!(nodes.len(), 2, "{nodes:?}");
    assert!(operating_point(&c).is_ok());
}

#[test]
fn a_source_cannot_drive_a_winding_without_resistance() {
    let shorted = loaded(dc(1.0), t(1.0, 1.0, 0.99, 0.0, 0.0), 100.0);
    assert!(matches!(
        circuit(shorted),
        Err(SimError::VoltageLoop { .. })
    ));
}

#[test]
fn impossible_values_are_refused() {
    for kind in [
        t(0.0, 1.0, 0.99, 1.0, 1.0),
        t(1.0, 0.0, 0.99, 1.0, 1.0),
        t(1.0, 1.0, 0.0, 1.0, 1.0),
        t(1.0, 1.0, 1.1, 1.0, 1.0),
        t(1.0, 1.0, 0.99, -1.0, 1.0),
        t(1.0, 1.0, 0.99, 1.0, f64::NAN),
        t(1e-300, 1.0, 0.99, 1.0, 1.0),
    ] {
        let result = circuit(loaded(dc(1.0), kind.clone(), 100.0));
        assert!(
            matches!(result, Err(SimError::InvalidParameter { .. })),
            "{kind:?}"
        );
    }
}

#[test]
fn a_sine_comes_through_stepped_down_and_in_phase() {
    let values = (10.0, 10.0, 0.999, 10.0, 0.1);
    let (ratio, lp, k, rp, rs) = values;
    let f = 1e3;
    let kind = t(ratio, lp, k, rp, rs);
    let c = circuit(loaded(sine(10.0, f), kind, 1e3)).unwrap();
    let res = transient(c, TransientOptions::new(10e-3).with_max_step(5e-6)).unwrap();
    let out = res.voltage("out").unwrap();
    // After the start (the leakage inductance settles in well under 1 ms).
    let h = expected(values, 1e3, f).0;
    let worst = res
        .times
        .iter()
        .zip(out)
        .filter(|(t, _)| **t > 2e-3)
        .map(|(t, v)| {
            let exact = 10.0 * h.norm() * (TAU * f * t + h.arg()).sin();
            (v - exact).abs()
        })
        .fold(0.0, f64::max);
    assert!(worst < 5e-3, "max error {worst}");
}

#[test]
fn a_step_into_the_primary_fades_out_of_the_secondary() {
    // Tightly coupled and open: the secondary starts at 1/ratio of the step
    // and decays with the primary's L/R of 10 ms, since the changing current
    // that induces it dies away.
    let step = K::VoltageSource {
        waveform: Waveform::Pulse {
            v1: 0.0,
            v2: 10.0,
            delay: 0.0,
            rise: 1e-9,
            fall: 1e-9,
            width: 1e3,
            period: 0.0,
        },
    };
    let c = circuit(loaded(step, t(2.0, 1.0, 1.0, 100.0, 0.0), 1e9)).unwrap();
    let res = transient(c, TransientOptions::new(50e-3)).unwrap();
    let out = res.voltage("out").unwrap();
    for (t, v) in res.times.iter().zip(out).filter(|(t, _)| **t > 1e-6) {
        let exact = 5.0 * (-t / 10e-3).exp();
        assert!((v - exact).abs() < 0.02, "t = {t}: {v} not {exact}");
    }
    let i = res.current("T1").unwrap();
    assert!((i.last().unwrap() - 0.1 * (1.0 - (-5.0f64).exp())).abs() < 2e-4);
}

#[test]
fn the_halves_of_a_centre_tapped_secondary_oppose_about_the_tap() {
    let kind = K::Transformer {
        ratio: 5.0,
        primary_inductance: 10.0,
        coupling: 0.9999,
        primary_resistance: 1.0,
        secondary_resistance: 0.1,
        centre_tapped: true,
    };
    let b = NetlistBuilder::new()
        .element("V1", sine(10.0, 1e3), &["in", "0"])
        .element("T1", kind, &["in", "0", "a", "0", "b"])
        .element("RA", r(10e3), &["a", "0"])
        .element("RB", r(10e3), &["b", "0"]);
    let netlist = b.build();
    let ac = ac_analysis(&netlist, &ModelLibrary::new(), "V1", &[1e3]).unwrap();
    let at = |n: &str| ac.response(ac.node(n).unwrap())[0];
    // The whole secondary is a fifth of the primary, so each half a tenth.
    assert!((at("a") - C64::new(0.1, 0.0)).norm() < 1e-3, "{}", at("a"));
    assert!((at("b") + C64::new(0.1, 0.0)).norm() < 1e-3, "{}", at("b"));
}

/// Full coupling is allowed, and diodes switching off the secondary do not
/// make the steps tiny.
#[test]
fn a_rectifier_on_the_secondary_runs_in_few_steps() {
    // With no capacitance, as with LEDs, only the leakage of the diodes that
    // are off holds the secondary between them.
    let cases = [
        (0.999, Some(2e-12)),
        (1.0, Some(2e-12)),
        (0.999, Some(0.0)),
        (1.0, Some(0.0)),
        (0.999, None),
        (1.0, None),
    ];
    for (coupling, capacitance) in cases {
        let diode = || match capacitance {
            Some(_) => K::Diode { model: "D".into() },
            None => K::Led {
                colour: LedColour::Red,
            },
        };
        let mut models = ModelLibrary::new();
        models.insert(
            DeviceModel::new("D", ModelKind::Diode)
                .with("IS", 1e-14)
                .with("RS", 1.0)
                .with("CJO", capacitance.unwrap_or(0.0)),
        );
        let netlist = NetlistBuilder::new()
            .element("V1", sine(325.0, 50.0), &["in", "0"])
            .element(
                "T1",
                t(20.0, 10.0, coupling, 40.0, 0.2),
                &["in", "0", "a", "b"],
            )
            .element("D1", diode(), &["a", "out"])
            .element("D2", diode(), &["0", "a"])
            .element("D3", diode(), &["b", "out"])
            .element("D4", diode(), &["0", "b"])
            .element(
                "C1",
                K::Capacitor {
                    capacitance: 470e-6,
                    initial_voltage: None,
                },
                &["out", "0"],
            )
            .element("RL", r(1e3), &["out", "0"])
            .build();
        let c = Circuit::from_netlist(&netlist, &models).unwrap();
        let res = transient(c, TransientOptions::new(0.1).with_max_step(200e-6)).unwrap();
        let out = *res.voltage("out").unwrap().last().unwrap();
        let case = format!("coupling {coupling}, {capacitance:?} F");
        // LEDs drop more than silicon diodes do.
        let least = if capacitance.is_some() { 13.5 } else { 10.0 };
        assert!(out > least && out < 15.5, "{case}: {out} V");
        assert!(res.times.len() < 3000, "{case}: {} steps", res.times.len());
    }
}

#[test]
fn values_can_be_changed_while_it_runs() {
    let netlist = loaded(sine(10.0, 1e3), t(10.0, 10.0, 0.999, 10.0, 0.1), 1e3).build();
    let models = ModelLibrary::new();
    let c = Circuit::from_netlist(&netlist, &models).unwrap();
    let options = TransientOptions::new(f64::INFINITY).with_max_step(5e-6);
    let mut sim = Transient::new(c, options).unwrap();
    let mut element = netlist.elements[1].clone();
    element.kind = t(2.0, 10.0, 0.999, 10.0, 0.1);
    assert!(sim.update_element(1, &element, &models).unwrap());
    let out = netlist.nodes.iter().position(|n| n.name == "out").unwrap();
    let mut peak = 0.0_f64;
    while sim.time() < 5e-3 {
        let step = sim.step().unwrap().unwrap();
        if step.sample.time > 2e-3 {
            peak = peak.max(step.sample.voltages[out]);
        }
    }
    assert!((peak - 5.0).abs() < 0.1, "peak {peak}");
}
