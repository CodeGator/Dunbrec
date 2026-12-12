//! The light-dependent resistor and the thermistor.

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

/// 5 V across `top` ohms and then `sensor` to ground, at `celsius`: what the
/// middle is at.
fn middle(top: f64, sensor: K, celsius: f64) -> f64 {
    let netlist = NetlistBuilder::new()
        .element("VS", dc(5.0), &["s", "0"])
        .element("R1", r(top), &["s", "m"])
        .element("X1", sensor, &["m", "0"])
        .build();
    let circuit = Circuit::from_netlist_at(&netlist, &ModelLibrary::new(), celsius).unwrap();
    operating_point(&circuit)
        .unwrap()
        .voltage_by_name("m")
        .unwrap()
}

#[test]
fn an_ldr_falls_in_resistance_as_the_light_rises() {
    // 20 kΩ at 10 lux against 10 kΩ: two thirds of 5 V.
    let dim = middle(10e3, K::Ldr { lux: 10.0 }, 27.0);
    assert!((dim - 5.0 * 2.0 / 3.0).abs() < 1e-6, "{dim}");
    // 1000 lux is about 0.8 kΩ.
    let bright = middle(10e3, K::Ldr { lux: 1000.0 }, 27.0);
    assert!((0.3..0.45).contains(&bright), "{bright}");
    // In the dark it is 2 MΩ, and the middle sits near the top.
    let dark = middle(10e3, K::Ldr { lux: 0.1 }, 27.0);
    assert!(dark > 4.9, "{dark}");
    let steps: Vec<f64> = [1.0, 10.0, 100.0, 1000.0]
        .into_iter()
        .map(|lux| middle(10e3, K::Ldr { lux }, 27.0))
        .collect();
    assert!(steps.windows(2).all(|w| w[0] > w[1]), "{steps:?}");
}

#[test]
fn a_thermistor_follows_the_temperature_of_the_circuit() {
    let ntc = || K::Thermistor {
        r25: 10e3,
        beta: 3950.0,
    };
    // 10 kΩ against 10 kΩ at 25 °C: half.
    let room = middle(10e3, ntc(), 25.0);
    assert!((room - 2.5).abs() < 1e-6, "{room}");
    // 3.6 kΩ at 50 °C, 32 kΩ at 0 °C.
    let warm = middle(10e3, ntc(), 50.0);
    assert!((1.25..1.4).contains(&warm), "{warm}");
    let cold = middle(10e3, ntc(), 0.0);
    assert!((3.7..3.9).contains(&cold), "{cold}");
}

#[test]
fn the_temperature_saved_with_the_circuit_reaches_the_thermistor() {
    let mut netlist = NetlistBuilder::new()
        .element("VS", dc(5.0), &["s", "0"])
        .element("R1", r(10e3), &["s", "m"])
        .element(
            "X1",
            K::Thermistor {
                r25: 10e3,
                beta: 3950.0,
            },
            &["m", "0"],
        )
        .build();
    netlist.temperature = Some(50.0);
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let v = operating_point(&circuit)
        .unwrap()
        .voltage_by_name("m")
        .unwrap();
    assert!((1.25..1.4).contains(&v), "{v}");
}

/// 5 V through `kind` and a 1 Ω sense resistor: the voltage across the sense
/// resistor is the current in amps.
fn current_through(kind: K) -> f64 {
    let netlist = NetlistBuilder::new()
        .element("VS", dc(5.0), &["s", "0"])
        .element("X1", kind, &["s", "m"])
        .element("R1", r(1.0), &["m", "0"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    operating_point(&circuit)
        .unwrap()
        .voltage_by_name("m")
        .unwrap()
}

#[test]
fn a_lamp_is_a_resistor_of_its_hot_resistance() {
    // 6 V at 0.2 A is 30 Ω: 5 V over 31 Ω.
    let i = current_through(K::Lamp {
        voltage: 6.0,
        current: 0.2,
    });
    assert!((i - 5.0 / 31.0).abs() < 1e-9, "{i}");
}

#[test]
fn a_buzzer_draws_thirty_milliamps_at_its_rating() {
    let i = current_through(K::Buzzer { voltage: 5.0 });
    assert!((i - 5.0 / (5.0 / 0.03 + 1.0)).abs() < 1e-9, "{i}");
}

#[test]
fn a_motor_is_its_winding_at_rest_and_slows_the_current_at_first() {
    let motor = K::DcMotor {
        resistance: 9.0,
        inductance: 10e-3,
    };
    // Steady: 5 V over 10 Ω.
    let i = current_through(motor.clone());
    assert!((i - 0.5).abs() < 1e-9, "{i}");
    // The winding's inductance holds the current back for a moment.
    let netlist = NetlistBuilder::new()
        .element(
            "VS",
            K::VoltageSource {
                waveform: Waveform::Pulse {
                    v1: 0.0,
                    v2: 5.0,
                    delay: 0.0,
                    rise: 1e-6,
                    fall: 1e-6,
                    width: 1.0,
                    period: 2.0,
                },
            },
            &["s", "0"],
        )
        .element("M1", motor, &["s", "m"])
        .element("R1", r(1.0), &["m", "0"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let options = crate::TransientOptions::new(10e-3).with_max_step(1e-5);
    let result = crate::transient(circuit, options).unwrap();
    let trace = result.voltage("m").unwrap();
    let at = |t: f64| result.at(trace, t);
    assert!(at(0.1e-3) < 0.1, "{}", at(0.1e-3));
    assert!(at(9e-3) > 0.45, "{}", at(9e-3));
}
