//! The LM358, LM393 and TLC555 models, checked against their data sheets.

use dunbrec_core::{ComponentKind as K, ModelLibrary, Netlist, NetlistBuilder, Waveform};

use crate::{Circuit, TransientOptions, ac_analysis, operating_point, transient};

fn v(volts: f64) -> K {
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

/// A square step or ramp: `points` of (time, volts).
fn pwl(points: &[(f64, f64)]) -> K {
    K::VoltageSource {
        waveform: Waveform::Pwl(points.to_vec()),
    }
}

/// A supply of `volts` on net `vcc`.
fn supply(volts: f64) -> NetlistBuilder {
    NetlistBuilder::new().element("VCC", v(volts), &["vcc", "0"])
}

fn circuit(netlist: &Netlist) -> Circuit {
    let circuit = Circuit::from_netlist(netlist, &ModelLibrary::new()).unwrap();
    assert!(circuit.warnings().is_empty(), "{:?}", circuit.warnings());
    circuit
}

fn voltage(netlist: &Netlist, net: &str) -> f64 {
    operating_point(&circuit(netlist))
        .unwrap()
        .voltage_by_name(net)
        .unwrap()
}

/// The current the supply `VCC` gives.
fn supply_current(netlist: &Netlist) -> f64 {
    let op = operating_point(&circuit(netlist)).unwrap();
    -op.current("VCC").unwrap()
}

/// Times at which `trace` crosses `level` going up.
fn rising_crossings(times: &[f64], trace: &[f64], level: f64) -> Vec<f64> {
    (1..trace.len())
        .filter(|&i| trace[i - 1] < level && trace[i] >= level)
        .map(|i| {
            let f = (level - trace[i - 1]) / (trace[i] - trace[i - 1]);
            times[i - 1] + f * (times[i] - times[i - 1])
        })
        .collect()
}

// ----- the LM358 -----

fn lm358() -> K {
    K::OpAmp {
        part: "LM358".into(),
    }
}

/// A follower on a single supply, loaded to ground.
fn follower(supply_volts: f64, input: f64) -> Netlist {
    supply(supply_volts)
        .element("VIN", v(input), &["in", "0"])
        .element("U1", lm358(), &["in", "out", "vcc", "0", "out"])
        .element("RL", r(10e3), &["out", "0"])
        .build()
}

#[test]
fn lm358_follows_right_down_to_ground() {
    for input in [0.05, 0.2, 1.0, 3.0] {
        let out = voltage(&follower(5.0, input), "out");
        assert!((out - input).abs() < 5e-3, "{input} V: out = {out}");
    }
    // Data sheet: 5 mV typical, 20 mV at most, into 10 kΩ.
    let out = voltage(&follower(5.0, 0.0), "out");
    assert!((-1e-3..20e-3).contains(&out), "out = {out}");
}

#[test]
fn lm358_stops_1_5_volts_below_the_supply() {
    for supply_volts in [5.0, 12.0] {
        let out = voltage(&follower(supply_volts, supply_volts), "out");
        let short = supply_volts - out;
        assert!((1.2..1.8).contains(&short), "{supply_volts} V: out = {out}");
    }
}

#[test]
fn lm358_gain_bandwidth_and_bias() {
    // Gain 100, halfway up a 15 V supply.
    let netlist = supply(15.0)
        .element("VIN", v(0.05), &["in", "0"])
        .element("U1", lm358(), &["in", "inv", "vcc", "0", "out"])
        .element("RF", r(99e3), &["out", "inv"])
        .element("RI", r(1e3), &["inv", "0"])
        .build();
    let out = voltage(&netlist, "out");
    assert!((out - 5.0).abs() < 0.25, "out = {out}");
    // 0.7 MHz of gain-bandwidth puts the corner near 7 kHz.
    let result = ac_analysis(&netlist, &ModelLibrary::new(), "VIN", &[100.0, 7e3]).unwrap();
    let node = result.node("out").unwrap();
    let [low, corner] = [0, 1].map(|i| result.voltages[i][node.0].norm());
    assert!((low - 100.0).abs() < 2.0, "gain = {low}");
    assert!(
        (0.6..0.8).contains(&(corner / low)),
        "corner = {}",
        corner / low
    );

    // 20 nA flows out of an input: across 1 MΩ to ground, 20 mV.
    let netlist = supply(5.0)
        .element("RIN", r(1e6), &["in", "0"])
        .element("U1", lm358(), &["in", "out", "vcc", "0", "out"])
        .element("RL", r(10e3), &["out", "0"])
        .build();
    let input = voltage(&netlist, "in");
    assert!((15e-3..25e-3).contains(&input), "in = {input}");
}

#[test]
fn lm358_slews_at_0_3_volts_per_microsecond() {
    let netlist = supply(15.0)
        .element(
            "VIN",
            pwl(&[(0.0, 1.0), (10e-6, 1.0), (10.01e-6, 6.0)]),
            &["in", "0"],
        )
        .element("U1", lm358(), &["in", "out", "vcc", "0", "out"])
        .element("RL", r(10e3), &["out", "0"])
        .build();
    let run = transient(
        circuit(&netlist),
        TransientOptions::new(60e-6).with_max_step(0.1e-6),
    )
    .unwrap();
    let out = run.voltage("out").unwrap();
    let at = |level| rising_crossings(&run.times, out, level)[0];
    let slew = 3.0 / (at(5.0) - at(2.0));
    assert!((0.25e6..0.35e6).contains(&slew), "slew = {slew:.3e}");
}

// ----- the LM393 -----

/// A comparator on 5 V with `plus` and `minus` on its inputs and 5.1 kΩ
/// pulling its output up.
fn comparator(plus: f64, minus: f64) -> Netlist {
    supply(5.0)
        .element("VP", v(plus), &["p", "0"])
        .element("VM", v(minus), &["m", "0"])
        .element("U1", K::Lm393, &["p", "m", "vcc", "0", "out"])
        .element("RL", r(5.1e3), &["vcc", "out"])
        .build()
}

#[test]
fn lm393_pulls_down_or_lets_go() {
    // in+ below in-: the transistor conducts, about 36 mV at 1 mA.
    let low = voltage(&comparator(1.0, 2.0), "out");
    assert!((0.02..0.1).contains(&low), "low = {low}");
    // in+ above: it lets go, and the pull-up takes the output to the supply.
    let high = voltage(&comparator(2.0, 1.0), "out");
    assert!(high > 4.99, "high = {high}");
    // With no pull-up there is nothing to make it high.
    let netlist = supply(5.0)
        .element("VP", v(2.0), &["p", "0"])
        .element("U1", K::Lm393, &["p", "0", "vcc", "0", "out"])
        .element("RL", r(10e3), &["out", "0"])
        .build();
    assert!(voltage(&netlist, "out").abs() < 0.01);
    // Data sheet: 0.8 mA typical for the two in the chip.
    let current = supply_current(&netlist);
    assert!((0.3e-3..0.5e-3).contains(&current), "ICC = {current}");
}

#[test]
fn lm393_without_supply_does_nothing() {
    let netlist = NetlistBuilder::new()
        .element("VP", v(1.0), &["p", "0"])
        .element("VM", v(2.0), &["m", "0"])
        .element("VPULL", v(5.0), &["pull", "0"])
        .element("U1", K::Lm393, &["p", "m", "vcc", "0", "out"])
        .element("RV", r(1e3), &["vcc", "0"])
        .element("RL", r(5.1e3), &["pull", "out"])
        .build();
    assert!(voltage(&netlist, "out") > 4.9);
}

#[test]
fn lm393_answers_in_a_third_of_a_microsecond() {
    // in+ steps from below the 1.4 V reference to above it, and back.
    let netlist = supply(5.0)
        .element(
            "VP",
            pwl(&[
                (0.0, 0.0),
                (5e-6, 0.0),
                (5.001e-6, 3.0),
                (10e-6, 3.0),
                (10.001e-6, 0.0),
            ]),
            &["p", "0"],
        )
        .element("VM", v(1.4), &["m", "0"])
        .element("U1", K::Lm393, &["p", "m", "vcc", "0", "out"])
        .element("RL", r(5.1e3), &["vcc", "out"])
        .build();
    let run = transient(
        circuit(&netlist),
        TransientOptions::new(15e-6).with_max_step(0.05e-6),
    )
    .unwrap();
    let out = run.voltage("out").unwrap();
    let up = rising_crossings(&run.times, out, 1.4)[0];
    let delay = up - 5e-6;
    assert!((0.25e-6..0.45e-6).contains(&delay), "delay = {delay:.3e}");
}

// ----- the TLC555 -----

/// An astable TLC555 on `volts`, driving `load` Ω to ground.
fn astable(volts: f64, ra: f64, rb: f64, ct: f64) -> Netlist {
    let pins = ["0", "tim", "out", "vcc", "ctl", "tim", "dis", "vcc"];
    // Empty at the start, as the 555 tests have it.
    let empty = K::Capacitor {
        capacitance: ct,
        initial_voltage: Some(0.0),
    };
    supply(volts)
        .element("RA", r(ra), &["vcc", "dis"])
        .element("RB", r(rb), &["dis", "tim"])
        .element("CT", empty, &["tim", "0"])
        .element("CC", c(10e-9), &["ctl", "0"])
        .element("U1", K::Tlc555, &pins)
        .element("RL", r(100e3), &["out", "0"])
        .build()
}

#[test]
fn tlc555_oscillates_with_a_swing_from_ground_to_supply() {
    // It runs from 2 V, where the bipolar chip does not.
    for volts in [2.0, 5.0, 12.0] {
        let (ra, rb, ct) = (10e3, 47e3, 10e-9);
        let period = std::f64::consts::LN_2 * (ra + 2.0 * rb) * ct;
        let netlist = astable(volts, ra, rb, ct);
        let run = transient(
            circuit(&netlist),
            TransientOptions::new(8.0 * period).with_max_step(period / 50.0),
        )
        .unwrap();
        let out = run.voltage("out").unwrap();
        let rises = rising_crossings(&run.times, out, volts / 2.0);
        assert!(rises.len() > 4, "{volts} V: {} rises", rises.len());
        let measured = (rises[rises.len() - 1] - rises[1]) / (rises.len() - 2) as f64;
        assert!(
            (measured / period - 1.0).abs() < 0.02,
            "{volts} V: period {measured:.4e}, formula {period:.4e}"
        );
        let settled = run.times.iter().position(|&t| t > period).unwrap();
        let high = out[settled..].iter().fold(f64::MIN, |a, &b| a.max(b));
        let low = out[settled..].iter().fold(f64::MAX, |a, &b| a.min(b));
        assert!(high > volts - 0.02, "{volts} V: high = {high}");
        assert!(low < 0.02, "{volts} V: low = {low}");
    }
}

#[test]
fn tlc555_output_levels_and_supply_current() {
    // Triggered, so the output is high: 4.8 V at 1 mA by the data sheet
    // (4.1 V at least).
    let pins = ["0", "0", "out", "vcc", "ctl", "0", "dis", "vcc"];
    let netlist = supply(5.0)
        .element("U1", K::Tlc555, &pins)
        .element("RD", r(1e6), &["dis", "0"])
        .element("RL", r(4.8e3), &["out", "0"])
        .build();
    let high = voltage(&netlist, "out");
    assert!((4.75..4.95).contains(&high), "high = {high}");
    // CTRL sits at two thirds of the supply.
    let control = voltage(&netlist, "ctl");
    assert!((control - 10.0 / 3.0).abs() < 0.01, "CTRL = {control}");

    // Reset, so the output is low: 0.21 V at 8 mA (0.4 V at most).
    let pins = ["0", "0", "out", "0", "ctl", "0", "dis", "vcc"];
    let netlist = supply(5.0)
        .element("U1", K::Tlc555, &pins)
        .element("RD", r(1e6), &["dis", "0"])
        .element("RL", r(600.0), &["vcc", "out"])
        .build();
    let low = voltage(&netlist, "out");
    assert!((0.05..0.3).contains(&low), "low = {low}");

    // 180 µA typical at 5 V, 350 µA at most; the bipolar chip takes mA.
    let pins = ["0", "vcc", "out", "vcc", "ctl", "0", "dis", "vcc"];
    let netlist = supply(5.0)
        .element("U1", K::Tlc555, &pins)
        .element("RD", r(1e9), &["dis", "0"])
        .element("RO", r(1e9), &["out", "0"])
        .build();
    let current = supply_current(&netlist);
    assert!((120e-6..250e-6).contains(&current), "IDD = {current}");
}
