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
