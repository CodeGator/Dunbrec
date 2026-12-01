//! Radio parts: the antenna, tuning and detecting.

use dunbrec_core::{
    ComponentKind as K, ModelLibrary, NetlistBuilder, STATIONS, Station, Waveform,
    parts::standard_model,
};

use crate::{
    Circuit, SimError, Transient, TransientOptions, TransientResult, ac_analysis, dc_sweep,
    operating_point, transient,
};

fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}

fn c(farads: f64) -> K {
    K::Capacitor {
        capacitance: farads,
        initial_voltage: None,
    }
}

fn coil(inductance: f64, resistance: f64) -> K {
    K::Inductor {
        inductance,
        initial_current: None,
        resistance,
    }
}

fn dc(volts: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Dc(volts),
    }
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

fn models() -> ModelLibrary {
    let mut m = ModelLibrary::new();
    for name in ["1N34A", "1N4148"] {
        m.insert(standard_model(name).unwrap());
    }
    m
}

fn build(b: NetlistBuilder) -> Circuit {
    Circuit::from_netlist(&b.build(), &models()).unwrap()
}

fn run(b: NetlistBuilder, stop: f64, max_step: f64) -> TransientResult {
    let options = TransientOptions::new(stop).with_max_step(max_step);
    transient(build(b), options).unwrap()
}

/// The least and most of net `node` from `after` on.
fn swing(result: &TransientResult, node: &str, after: f64) -> (f64, f64) {
    result
        .times
        .iter()
        .zip(result.voltage(node).unwrap())
        .filter(|(t, _)| **t > after)
        .fold((f64::MAX, f64::MIN), |(a, b), (_, &v)| (a.min(v), b.max(v)))
}

#[test]
fn a_coils_wire_resistance_limits_a_steady_current() {
    let b = NetlistBuilder::new()
        .element("V1", dc(5.0), &["a", "0"])
        .element("R1", r(40.0), &["a", "b"])
        .element("L1", coil(1e-3, 10.0), &["b", "0"]);
    let op = operating_point(&build(b)).unwrap();
    assert!((op.current("L1").unwrap() - 0.1).abs() < 1e-9);
    assert!((op.voltage_by_name("b").unwrap() - 1.0).abs() < 1e-9);
}

#[test]
fn a_coil_with_resistance_rises_with_its_time_constant() {
    // 1 mH and 10 ohms across 1 V: 100 mA × (1 - e^(-t / 100 µs)).
    let b = NetlistBuilder::new()
        .element(
            "V1",
            K::VoltageSource {
                waveform: Waveform::Pwl(vec![(0.0, 0.0), (1e-9, 1.0)]),
            },
            &["a", "0"],
        )
        .element("L1", coil(1e-3, 10.0), &["a", "0"]);
    let result = run(b, 300e-6, 1e-6);
    for t in [50e-6, 100e-6, 250e-6] {
        let current = result.at(result.current("L1").unwrap(), t);
        let exact = 0.1 * (1.0 - (-t / 100e-6_f64).exp());
        assert!((current - exact).abs() < 2e-4, "{t}: {current} not {exact}");
    }
}

#[test]
fn wire_resistance_sets_how_sharply_a_circuit_tunes() {
    // 240 µH and 105.5 pF resonate at 1 MHz, fed through 1 Mohm so as to
    // load it little.
    let tank = |resistance: f64| {
        let netlist = NetlistBuilder::new()
            .element("V1", sine(1.0, 1e6), &["in", "0"])
            .element("R1", r(1e6), &["in", "tank"])
            .element("L1", coil(240e-6, resistance), &["tank", "0"])
            .element("C1", c(105.54e-12), &["tank", "0"])
            .build();
        let frequencies = [0.99e6, 1e6, 1.01e6];
        let ac = ac_analysis(&netlist, &models(), "V1", &frequencies).unwrap();
        let out = ac.response(ac.node("tank").unwrap());
        [out[0].norm(), out[1].norm(), out[2].norm()]
    };
    let (sharp, broad) = (tank(5.0), tank(50.0));
    for response in [sharp, broad] {
        assert!(response[1] > response[0] && response[1] > response[2]);
    }
    // Q = 2π f L / R: about 300 and 30, less what the source takes.
    assert!(sharp[1] / sharp[0] > 3.5, "{sharp:?}");
    assert!(broad[1] / broad[0] < 1.5, "{broad:?}");
}

#[test]
fn a_variable_capacitor_goes_from_its_least_to_its_most() {
    let kind = |setting| K::VariableCapacitor {
        minimum: 15e-12,
        maximum: 365e-12,
        setting,
    };
    for (setting, farads) in [(0.0, 15e-12), (0.5, 190e-12), (1.0, 365e-12)] {
        assert!((kind(setting).variable_capacitance().unwrap() - farads).abs() < 1e-18);
        // Against 10 kohms: half the voltage squared at its corner.
        let netlist = NetlistBuilder::new()
            .element("V1", sine(1.0, 1e6), &["in", "0"])
            .element("R1", r(10e3), &["in", "out"])
            .element("C1", kind(setting), &["out", "0"])
            .build();
        let corner = 1.0 / (std::f64::consts::TAU * 10e3 * farads);
        let ac = ac_analysis(&netlist, &models(), "V1", &[corner]).unwrap();
        let out = ac.response(ac.node("out").unwrap())[0].norm();
        assert!(
            (out - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-6,
            "{out}"
        );
    }
}

#[test]
fn a_variable_capacitor_can_be_turned_while_running() {
    let netlist = NetlistBuilder::new()
        .element("V1", sine(1.0, 100e3), &["in", "0"])
        .element("R1", r(10e3), &["in", "out"])
        .element("C1", K::variable_capacitor(), &["out", "0"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &models()).unwrap();
    let mut sim = Transient::new(circuit, TransientOptions::free_running(100e-9)).unwrap();
    let out = netlist.node_by_name("out").unwrap().0;
    let peak = |sim: &mut Transient, from: f64, to: f64| {
        let mut most: f64 = 0.0;
        while sim.time() < to {
            let sample = sim.step().unwrap().unwrap().sample;
            if sample.time > from {
                most = most.max(sample.voltages[out]);
            }
        }
        most
    };
    let before = peak(&mut sim, 50e-6, 100e-6);
    let mut turned = netlist.elements[2].clone();
    if let K::VariableCapacitor { setting, .. } = &mut turned.kind {
        *setting = 1.0;
    }
    assert!(sim.update_element(2, &turned, &models()).unwrap());
    let after = peak(&mut sim, 150e-6, 200e-6);
    // More capacitance takes more of the signal: 0.64 falls to 0.40.
    assert!((before - 0.642).abs() < 0.02, "{before}");
    assert!((after - 0.399).abs() < 0.02, "{after}");
}

fn one_station(frequency: f64, amplitude: f64, tone: f64, depth: f64) -> K {
    K::Antenna {
        stations: vec![Station {
            frequency,
            amplitude,
            tone,
            depth,
        }],
    }
}

#[test]
fn an_antenna_sends_its_stations_through_its_capacitance() {
    // Into 10 Mohm, beside its own leak of 10 Mohm, 200 pF passes all but
    // everything at 1 MHz.
    let b = NetlistBuilder::new()
        .element("ANT1", one_station(1e6, 1.0, 10e3, 0.5), &["a"])
        .element("R1", r(10e6), &["a", "0"]);
    let result = run(b, 200e-6, 1e-6);
    let station = Station {
        frequency: 1e6,
        amplitude: 1.0,
        tone: 10e3,
        depth: 0.5,
    };
    let trace = result.voltage("a").unwrap();
    for (&t, &v) in result.times.iter().zip(trace).filter(|(t, _)| **t > 100e-6) {
        assert!((v - station.value_at(t)).abs() < 0.03, "{t}: {v}");
    }
    // Strongest a quarter of the way through the tone, weakest at three.
    assert!((swing(&result, "a", 120e-6).1 - 1.5).abs() < 0.03);
    let weak = result
        .times
        .iter()
        .zip(trace)
        .filter(|(t, _)| (**t - 175e-6).abs() < 3e-6)
        .fold(0.0_f64, |a, (_, v)| a.max(v.abs()));
    assert!((weak - 0.5).abs() < 0.03, "{weak}");
}

#[test]
fn an_antenna_alone_on_a_capacitor_does_not_float() {
    let b = NetlistBuilder::new()
        .element("ANT1", K::antenna(), &["a"])
        .element("C1", c(47e-12), &["a", "b"])
        .element("R1", r(1e3), &["b", "0"]);
    let circuit = build(b);
    assert!(circuit.warnings().is_empty(), "{:?}", circuit.warnings());
    let op = operating_point(&circuit).unwrap();
    assert!(op.voltage_by_name("a").unwrap().abs() < 1e-9);
}

#[test]
fn an_antenna_can_drive_a_frequency_response() {
    // Across a short, its 200 pF and 25 ohms: 1.26 mA a volt at 1 MHz.
    let netlist = NetlistBuilder::new()
        .element("ANT1", K::antenna(), &["a"])
        .element("R1", r(1.0), &["a", "0"])
        .build();
    let ac = ac_analysis(&netlist, &models(), "ANT1", &[1e6]).unwrap();
    let across = ac.response(ac.node("a").unwrap())[0].norm();
    assert!((across - 1.2566e-3).abs() < 2e-5, "{across}");
    // A DC sweep may not step it: it has no steady value.
    assert!(dc_sweep(&netlist, &models(), "ANT1", &[1.0]).is_err());
}

#[test]
fn an_antenna_asks_for_steps_fine_enough_for_its_highest_station() {
    let b = NetlistBuilder::new()
        .element("ANT1", K::antenna(), &["a"])
        .element("R1", r(1e3), &["a", "0"]);
    let result = run(b, 10e-6, 1e-6);
    let highest = STATIONS[2].frequency;
    let longest = result
        .times
        .windows(2)
        .fold(0.0_f64, |a, w| a.max(w[1] - w[0]));
    assert!(longest <= 1.25 / (30.0 * highest), "{longest}");
}

#[test]
fn stations_that_make_no_sense_are_refused() {
    for (frequency, amplitude, tone, depth) in [
        (0.0, 1.0, 1e3, 0.5),
        (1e6, -1.0, 1e3, 0.5),
        (1e6, 1.0, 0.0, 0.5),
        (1e6, 1.0, 1e3, 1.5),
    ] {
        let netlist = NetlistBuilder::new()
            .element(
                "ANT1",
                one_station(frequency, amplitude, tone, depth),
                &["a"],
            )
            .element("R1", r(1e3), &["a", "0"])
            .build();
        assert!(matches!(
            Circuit::from_netlist(&netlist, &models()),
            Err(SimError::InvalidParameter { .. })
        ));
    }
}

/// An AM signal of `amplitude` volts, 80 % modulated at 5 kHz, through a
/// diode into 5 nF and 47 kohms. Returns the swing of the audio.
fn detected(diode: &str, amplitude: f64) -> f64 {
    let b = NetlistBuilder::new()
        .element("ANT1", one_station(1e6, amplitude, 5e3, 0.8), &["a"])
        .element("L1", coil(240e-6, 5.0), &["a", "0"])
        .element("C1", c(105.54e-12), &["a", "0"])
        .element(
            "D1",
            K::Diode {
                model: diode.into(),
            },
            &["a", "audio"],
        )
        .element("C2", c(1e-9), &["audio", "0"])
        .element("R1", r(47e3), &["audio", "0"]);
    let result = run(b, 1e-3, 1e-6);
    let (low, high) = swing(&result, "audio", 0.6e-3);
    high - low
}

#[test]
fn a_germanium_diode_detects_what_a_silicon_one_misses() {
    let (germanium, silicon) = (detected("1N34A", 0.3), detected("1N4148", 0.3));
    println!("germanium {germanium} V, silicon {silicon} V");
    assert!(germanium > 0.05, "{germanium}");
    assert!(germanium > 2.5 * silicon, "{germanium} and {silicon}");
}

#[test]
fn an_earphone_is_a_capacitor_with_next_to_no_leak() {
    let b = NetlistBuilder::new()
        .element("V1", dc(5.0), &["a", "0"])
        .element("R1", r(1e3), &["a", "b"])
        .element("EP1", K::Earphone { capacitance: 20e-9 }, &["b", "0"]);
    let op = operating_point(&build(b)).unwrap();
    // 5 V across 10 Mohm.
    assert!((op.current("EP1").unwrap()).abs() < 1e-6);
    assert!((op.voltage_by_name("b").unwrap() - 4.9995).abs() < 1e-3);
}
