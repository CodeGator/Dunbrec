//! Relay tests: when the contacts move, and what the coil does to the rest of
//! the circuit.

use dunbrec_core::{
    ComponentKind as K, DeviceModel, ModelKind, ModelLibrary, NetlistBuilder, RelayForm, Waveform,
};

use crate::{
    Circuit, SimError, Transient, TransientOptions, TransientResult, dc_sweep, linear_steps,
    operating_point, transient,
};

fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}

fn dc(volts: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Dc(volts),
    }
}

/// A single pulse from 0 to `volts`, from `delay` for `width` seconds.
fn pulse(volts: f64, delay: f64, width: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Pulse {
            v1: 0.0,
            v2: volts,
            delay,
            rise: 1e-6,
            fall: 1e-6,
            width,
            period: 10.0,
        },
    }
}

/// A 5 V relay: 70 ohms, 0.1 H, pulls in at 3.75 V and out at 0.5 V, in 7 ms
/// and 5 ms.
fn relay5() -> K {
    K::relay(RelayForm::Spdt, 5.0)
}

fn models() -> ModelLibrary {
    let mut m = ModelLibrary::new();
    let mut diode = DeviceModel::new("D", ModelKind::Diode);
    for (name, value) in [("IS", 7e-9), ("N", 1.9), ("RS", 0.04), ("CJO", 20e-12)] {
        diode.params.insert(name.into(), value);
    }
    m.insert(diode);
    let mut npn = DeviceModel::new("Q", ModelKind::Npn);
    for (name, value) in [
        ("IS", 1e-14),
        ("BF", 200.0),
        ("CJC", 8e-12),
        ("CJE", 25e-12),
    ] {
        npn.params.insert(name.into(), value);
    }
    m.insert(npn);
    m
}

/// The coil driven by `source` on net `coil`; the common contact on 10 V, and
/// a load on each throw, nets `nc` and `no`.
fn driven(source: K) -> NetlistBuilder {
    NetlistBuilder::new()
        .element("V1", source, &["coil", "0"])
        .element("V2", dc(10.0), &["supply", "0"])
        .element("K1", relay5(), &["coil", "0", "supply", "nc", "no"])
        .element("R1", r(1000.0), &["nc", "0"])
        .element("R2", r(1000.0), &["no", "0"])
}

fn run(b: NetlistBuilder, stop: f64) -> TransientResult {
    let circuit = Circuit::from_netlist(&b.build(), &models()).unwrap();
    transient(circuit, TransientOptions::new(stop).with_max_step(1e-4)).unwrap()
}

/// The value of net `node` at time `t`.
fn at(result: &TransientResult, node: &str, t: f64) -> f64 {
    result.at(result.voltage(node).unwrap(), t)
}

/// The first time after `after` that net `node` goes above or below 5 V.
fn changes(result: &TransientResult, node: &str, after: f64, rises: bool) -> Option<f64> {
    let trace = result.voltage(node).unwrap();
    result
        .times
        .iter()
        .zip(trace)
        .find(|&(&t, &v)| t > after && (v > 5.0) == rises)
        .map(|(&t, _)| t)
}

#[test]
fn at_rest_the_common_contact_goes_to_nc() {
    let op = operating_point(&Circuit::from_netlist(&driven(dc(0.0)).build(), &models()).unwrap())
        .unwrap();
    assert!((op.voltage_by_name("nc").unwrap() - 10.0).abs() < 0.01);
    assert!(op.voltage_by_name("no").unwrap().abs() < 0.01);
}

#[test]
fn the_coil_draws_its_current_and_pulls_in_either_way_round() {
    for volts in [5.0, -5.0] {
        let netlist = driven(dc(volts)).build();
        let op = operating_point(&Circuit::from_netlist(&netlist, &models()).unwrap()).unwrap();
        assert!(op.voltage_by_name("no").unwrap() > 9.9, "{volts} V");
        assert!(op.voltage_by_name("nc").unwrap().abs() < 0.01, "{volts} V");
        let current = op.current("K1").unwrap();
        assert!((current - volts / 70.0).abs() < 1e-6, "{current}");
    }
}

#[test]
fn it_needs_its_pull_in_voltage_to_start() {
    // Between drop-out and pull-in at power-up: it stays at rest.
    for (volts, pulled_in) in [(0.4, false), (3.6, false), (3.9, true)] {
        let netlist = driven(dc(volts)).build();
        let op = operating_point(&Circuit::from_netlist(&netlist, &models()).unwrap()).unwrap();
        assert_eq!(
            op.voltage_by_name("no").unwrap() > 5.0,
            pulled_in,
            "{volts} V"
        );
    }
}

#[test]
fn the_contacts_move_after_the_coil_current_rises_and_falls() {
    let result = run(driven(pulse(5.0, 5e-3, 30e-3)), 60e-3);
    // The current reaches three quarters after L/R ln 4 = 1.98 ms, and the
    // contacts take 7 ms more.
    let closes = changes(&result, "no", 0.0, true).unwrap();
    let expected = 5e-3 + 0.1 / 70.0 * 4.0_f64.ln() + 7e-3;
    assert!(
        (closes - expected).abs() < 0.2e-3,
        "{closes} not {expected}"
    );
    // The source then holds the coil at 0 V: the current dies as it rose,
    // to a tenth after L/R ln 10 = 3.29 ms, and the contacts take 5 ms.
    let opens = changes(&result, "no", closes + 1e-4, false).unwrap();
    let expected = 35e-3 + 0.1 / 70.0 * 10.0_f64.ln() + 5e-3;
    assert!((opens - expected).abs() < 0.2e-3, "{opens} not {expected}");
    assert!(at(&result, "nc", 59e-3) > 9.9);
}

#[test]
fn it_holds_between_the_two_voltages() {
    // 5 V pulls it in; dropping to 1 V does not let it go.
    let source = K::VoltageSource {
        waveform: Waveform::Pwl(vec![
            (0.0, 0.0),
            (1e-3, 5.0),
            (20e-3, 5.0),
            (21e-3, 1.0),
            (40e-3, 1.0),
            (41e-3, 0.0),
        ]),
    };
    let result = run(driven(source), 60e-3);
    assert!(at(&result, "no", 39e-3) > 9.9, "held at 1 V");
    assert!(at(&result, "no", 59e-3) < 0.1, "let go at 0 V");
}

#[test]
fn a_pulse_too_short_to_move_the_contacts_does_nothing() {
    // Long enough for the current to pass pull-in, not for the contacts to
    // arrive.
    let result = run(driven(pulse(5.0, 1e-3, 3e-3)), 40e-3);
    assert!(result.voltage("no").unwrap().iter().all(|&v| v < 0.1));
}

#[test]
fn two_short_pulses_do_not_add_up() {
    // The current falls below drop-out between them (by 7.3 ms), before the
    // first could have moved the contacts (at 9 ms).
    let source = K::VoltageSource {
        waveform: Waveform::Pwl(vec![
            (0.0, 0.0),
            (1e-6, 5.0),
            (4e-3, 5.0),
            (4.001e-3, 0.0),
            (8e-3, 0.0),
            (8.001e-3, 5.0),
            (12e-3, 5.0),
            (12.001e-3, 0.0),
        ]),
    };
    let result = run(driven(source), 40e-3);
    assert!(result.voltage("no").unwrap().iter().all(|&v| v < 0.1));
}

#[test]
fn a_break_too_short_to_move_the_contacts_does_not_drop_it() {
    let source = K::VoltageSource {
        waveform: Waveform::Pwl(vec![
            (0.0, 5.0),
            (10e-3, 5.0),
            (10.001e-3, 0.0),
            (13e-3, 0.0),
            (13.001e-3, 5.0),
        ]),
    };
    let result = run(driven(source), 40e-3);
    assert!(result.voltage("no").unwrap().iter().all(|&v| v > 9.9));
}

#[test]
fn both_poles_of_a_dpdt_relay_move_together() {
    let netlist = NetlistBuilder::new()
        .element("V1", dc(12.0), &["coil", "0"])
        .element("V2", dc(10.0), &["a", "0"])
        .element("V3", dc(-10.0), &["b", "0"])
        .element(
            "K1",
            K::relay(RelayForm::Dpdt, 12.0),
            &["coil", "0", "a", "nc1", "no1", "b", "nc2", "no2"],
        )
        .element("R1", r(1000.0), &["nc1", "0"])
        .element("R2", r(1000.0), &["no1", "0"])
        .element("R3", r(1000.0), &["nc2", "0"])
        .element("R4", r(1000.0), &["no2", "0"])
        .build();
    let op = operating_point(&Circuit::from_netlist(&netlist, &models()).unwrap()).unwrap();
    assert!(op.voltage_by_name("no1").unwrap() > 9.9);
    assert!(op.voltage_by_name("no2").unwrap() < -9.9);
    for rest in ["nc1", "nc2"] {
        assert!(op.voltage_by_name(rest).unwrap().abs() < 0.01);
    }
    assert!((op.current("K1").unwrap() - 12.0 / 400.0).abs() < 1e-9);
}

/// A transistor switching the coil from 5 V, with or without a diode across
/// the coil, driven on and off.
fn transistor_driver(diode: bool) -> NetlistBuilder {
    let b = NetlistBuilder::new()
        .element("V1", dc(5.0), &["vcc", "0"])
        .element("V2", pulse(5.0, 2e-3, 20e-3), &["in", "0"])
        .element("RB", r(1000.0), &["in", "base"])
        .element("Q1", npn(), &["c", "base", "0"])
        .element("K1", relay5(), &["vcc", "c", "com", "nc", "no"])
        .element("V3", dc(10.0), &["com", "0"])
        .element("R1", r(1000.0), &["nc", "0"])
        .element("R2", r(1000.0), &["no", "0"]);
    if diode {
        b.element("D1", K::Diode { model: "D".into() }, &["c", "vcc"])
    } else {
        b
    }
}

fn npn() -> K {
    K::Bjt {
        polarity: dunbrec_core::Polarity::N,
        model: "Q".into(),
    }
}

fn highest(result: &TransientResult, node: &str) -> f64 {
    result
        .voltage(node)
        .unwrap()
        .iter()
        .fold(f64::MIN, |a, &b| a.max(b))
}

#[test]
fn switching_the_coil_off_makes_a_spike_that_a_diode_takes() {
    let bare = run(transistor_driver(false), 45e-3);
    let spike = highest(&bare, "c");
    // About 70 mA into a hundred times the coil's 70 ohms.
    assert!(spike > 200.0 && spike < 600.0, "{spike}");

    let guarded = run(transistor_driver(true), 45e-3);
    let peak = highest(&guarded, "c");
    assert!(peak > 5.4 && peak < 6.2, "{peak}");
    for result in [&bare, &guarded] {
        assert!(at(result, "no", 20e-3) > 9.9, "pulled in");
        assert!(at(result, "no", 44e-3) < 0.1, "dropped out");
    }
    // The diode keeps the current going, so it lets go later.
    let off = |r: &TransientResult| changes(r, "no", 22e-3, false).unwrap();
    let later = off(&guarded) - off(&bare);
    assert!(later > 1.5e-3 && later < 4e-3, "{later}");
    // Solved without crawling.
    assert!(guarded.times.len() < 5_000, "{}", guarded.times.len());
    assert!(bare.times.len() < 5_000, "{}", bare.times.len());
}

#[test]
fn a_switch_opening_in_series_with_the_coil_and_its_diode_solves() {
    let switch = |closed| K::Switch {
        closed,
        r_on: 0.01,
        r_off: 1e9,
        momentary: false,
    };
    for diode in [false, true] {
        let mut b = NetlistBuilder::new()
            .element("V1", dc(5.0), &["vcc", "0"])
            .element("S1", switch(true), &["vcc", "top"])
            .element("K1", relay5(), &["top", "0", "com", "nc", "no"]);
        if diode {
            b = b.element("D1", K::Diode { model: "D".into() }, &["0", "top"]);
        }
        let netlist = b.build();
        let circuit = Circuit::from_netlist(&netlist, &models()).unwrap();
        let mut sim = Transient::new(circuit, TransientOptions::free_running(1e-4)).unwrap();
        let relay_in = |sim: &Transient| sim.sample().relays[0].1;
        let mut lowest: f64 = 0.0;
        let mut run_to = |sim: &mut Transient, t: f64| -> Result<(), SimError> {
            let mut steps = 0;
            while sim.time() < t {
                let step = sim.step()?.unwrap();
                let top = netlist.node_by_name("top").unwrap();
                lowest = lowest.min(step.sample.voltages[top.0]);
                steps += 1;
                assert!(steps < 5_000, "crawling at {}", sim.time());
            }
            Ok(())
        };
        run_to(&mut sim, 5e-3).unwrap();
        assert!(relay_in(&sim));
        // The user opens the switch while it runs.
        let index = netlist
            .elements
            .iter()
            .position(|e| e.designator == "S1")
            .unwrap();
        let mut element = netlist.elements[index].clone();
        element.kind = switch(false);
        assert!(sim.update_element(index, &element, &models()).unwrap());
        run_to(&mut sim, 30e-3).unwrap();
        assert!(!relay_in(&sim), "diode: {diode}");
        if diode {
            assert!(lowest > -1.5, "{lowest}");
        } else {
            assert!(lowest < -100.0, "{lowest}");
        }
    }
}

#[test]
fn a_relay_fed_through_its_own_resting_contact_buzzes() {
    let netlist = NetlistBuilder::new()
        .element("V1", dc(5.0), &["vcc", "0"])
        .element("K1", relay5(), &["feed", "0", "vcc", "feed", "no"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &models()).unwrap();
    let mut sim = Transient::new(circuit, TransientOptions::new(0.2).with_max_step(1e-3)).unwrap();
    let (mut moves, mut was) = (0, sim.sample().relays[0].1);
    while let Some(step) = sim.step().unwrap() {
        if step.sample.relays[0].1 != was {
            was = !was;
            moves += 1;
        }
    }
    assert!(moves > 10, "{moves}");
}

#[test]
fn changing_a_relay_while_running_needs_a_restart() {
    let netlist = driven(dc(0.0)).build();
    let circuit = Circuit::from_netlist(&netlist, &models()).unwrap();
    let mut sim = Transient::new(circuit, TransientOptions::free_running(1e-4)).unwrap();
    let index = netlist
        .elements
        .iter()
        .position(|e| e.designator == "K1")
        .unwrap();
    let same = netlist.elements[index].clone();
    assert!(sim.update_element(index, &same, &models()).unwrap());
    let mut other = same;
    other.kind = K::relay(RelayForm::Spdt, 12.0);
    assert!(!sim.update_element(index, &other, &models()).unwrap());
}

#[test]
fn a_dc_sweep_shows_where_it_pulls_in() {
    let points = dc_sweep(
        &driven(dc(0.0)).build(),
        &models(),
        "V1",
        &linear_steps(0.0, 5.0, 11),
    )
    .unwrap();
    let pulled: Vec<bool> = points
        .iter()
        .map(|p| p.voltage_by_name("no").unwrap() > 5.0)
        .collect();
    // 0 to 3.5 V at rest, 4 V and up pulled in.
    assert_eq!(pulled.iter().filter(|&&p| p).count(), 3);
    assert!(pulled[8] && !pulled[7]);
}

#[test]
fn values_that_make_no_relay_are_refused() {
    let with = |change: fn(&mut K)| {
        let mut kind = relay5();
        change(&mut kind);
        let netlist = NetlistBuilder::new()
            .element("V1", dc(5.0), &["a", "0"])
            .element("K1", kind, &["a", "0", "b", "c", "d"])
            .build();
        Circuit::from_netlist(&netlist, &models()).map(|_| ())
    };
    assert!(with(|_| {}).is_ok());
    let bad: [fn(&mut K); 4] = [
        |k| {
            if let K::Relay { drop_out, .. } = k {
                *drop_out = 4.0;
            }
        },
        |k| {
            if let K::Relay {
                coil_resistance, ..
            } = k
            {
                *coil_resistance = 0.0;
            }
        },
        |k| {
            if let K::Relay {
                coil_inductance, ..
            } = k
            {
                *coil_inductance = -1.0;
            }
        },
        |k| {
            if let K::Relay { release_time, .. } = k {
                *release_time = 0.0;
            }
        },
    ];
    for change in bad {
        assert!(matches!(
            with(change),
            Err(SimError::InvalidParameter { .. })
        ));
    }
}
