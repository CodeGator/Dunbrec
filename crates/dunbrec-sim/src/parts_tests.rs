//! The library part models, simulated under the test conditions of their
//! datasheets and checked against the guaranteed limits.

use dunbrec_core::{
    ComponentKind as K, ModelLibrary, Netlist, NetlistBuilder, Polarity, Waveform, parts,
};

use crate::{Circuit, DcSweeper, Transient, TransientOptions, ac_analysis, operating_point};

fn library() -> ModelLibrary {
    let mut lib = ModelLibrary::new();
    for p in parts::standard_parts() {
        lib.insert(p.model);
    }
    lib
}

fn dc(v: f64) -> Waveform {
    Waveform::Dc(v)
}

fn bjt(model: &str, pnp: bool) -> K {
    K::Bjt {
        polarity: if pnp { Polarity::P } else { Polarity::N },
        model: model.into(),
    }
}

/// Fixed VCE, base current source: for hFE measurements.
fn hfe_fixture(model: &str, pnp: bool) -> Netlist {
    NetlistBuilder::new()
        .element("VCE", K::VoltageSource { waveform: dc(0.0) }, &["c", "0"])
        .element("IB", K::CurrentSource { waveform: dc(0.0) }, &["0", "b"])
        .element("Q", bjt(model, pnp), &["c", "b", "0"])
        .build()
}

/// Base current giving collector current `ic` at `vce` (magnitudes; signs
/// are flipped for PNP), found by bisection in log space.
fn base_current_for(model: &str, pnp: bool, ic: f64, vce: f64) -> (f64, f64) {
    let lib = library();
    let s = if pnp { -1.0 } else { 1.0 };
    let mut sw = DcSweeper::new(&hfe_fixture(model, pnp), &lib).unwrap();
    sw.set_source("VCE", s * vce).unwrap();
    let mut collector = |ib: f64| {
        sw.set_source("IB", s * ib).unwrap();
        s * sw.solve().unwrap().current("Q").unwrap()
    };
    let (mut lo, mut hi) = (1e-9_f64, 10e-3_f64);
    for _ in 0..80 {
        let mid = (lo * hi).sqrt();
        if collector(mid) < ic {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let ib = (lo * hi).sqrt();
    (ib, collector(ib))
}

fn hfe(model: &str, pnp: bool, ic: f64, vce: f64) -> f64 {
    let (ib, got) = base_current_for(model, pnp, ic, vce);
    assert!((got - ic).abs() / ic < 1e-6);
    ic / ib
}

/// (VCE(sat), VBE(sat)) with the base and collector driven by currents.
fn saturation(model: &str, pnp: bool, ic: f64, ib: f64) -> (f64, f64) {
    let s = if pnp { -1.0 } else { 1.0 };
    let netlist = NetlistBuilder::new()
        .element(
            "IC",
            K::CurrentSource {
                waveform: dc(s * ic),
            },
            &["0", "c"],
        )
        .element(
            "IB",
            K::CurrentSource {
                waveform: dc(s * ib),
            },
            &["0", "b"],
        )
        .element("Q", bjt(model, pnp), &["c", "b", "0"])
        .build();
    let op = DcSweeper::new(&netlist, &library())
        .unwrap()
        .solve()
        .unwrap();
    (
        s * op.voltage_by_name("c").unwrap(),
        s * op.voltage_by_name("b").unwrap(),
    )
}

#[test]
fn q2n3904_meets_datasheet() {
    // hFE limits (onsemi 2N3904 datasheet, VCE = 1 V).
    for (ic, min, max) in [
        (0.1e-3, 40.0, f64::INFINITY),
        (1e-3, 70.0, f64::INFINITY),
        (10e-3, 100.0, 300.0),
        (50e-3, 60.0, f64::INFINITY),
        (100e-3, 30.0, f64::INFINITY),
    ] {
        let h = hfe("2N3904", false, ic, 1.0);
        assert!(h >= min && h <= max, "hFE {h:.1} at IC = {ic}");
    }
    let (vce, vbe) = saturation("2N3904", false, 10e-3, 1e-3);
    assert!(vce <= 0.2, "VCE(sat) {vce}");
    assert!((0.65..=0.85).contains(&vbe), "VBE(sat) {vbe}");
    let (vce, vbe) = saturation("2N3904", false, 50e-3, 5e-3);
    assert!(vce <= 0.3, "VCE(sat) {vce} at 50 mA");
    assert!(vbe <= 0.95, "VBE(sat) {vbe} at 50 mA");
}

#[test]
fn q2n3906_meets_datasheet() {
    for (ic, min, max) in [
        (0.1e-3, 60.0, f64::INFINITY),
        (1e-3, 80.0, f64::INFINITY),
        (10e-3, 100.0, 300.0),
        (50e-3, 60.0, f64::INFINITY),
        (100e-3, 30.0, f64::INFINITY),
    ] {
        let h = hfe("2N3906", true, ic, 1.0);
        assert!(h >= min && h <= max, "hFE {h:.1} at IC = -{ic}");
    }
    let (vce, vbe) = saturation("2N3906", true, 10e-3, 1e-3);
    assert!(vce <= 0.25, "VCE(sat) {vce}");
    assert!((0.65..=0.85).contains(&vbe), "VBE(sat) {vbe}");
    let (vce, vbe) = saturation("2N3906", true, 50e-3, 5e-3);
    assert!(vce <= 0.4, "VCE(sat) {vce} at 50 mA");
    assert!(vbe <= 0.95, "VBE(sat) {vbe} at 50 mA");
}

#[test]
fn q2n3904_transition_frequency() {
    // fT ≥ 300 MHz at IC = 10 mA, VCE = 20 V, f = 100 MHz: |β(f)|·f.
    let (ib, _) = base_current_for("2N3904", false, 10e-3, 20.0);
    let netlist = NetlistBuilder::new()
        .element(
            "VCE",
            K::VoltageSource { waveform: dc(20.0) },
            &["supply", "0"],
        )
        .element("RS", K::Resistor { resistance: 1.0 }, &["supply", "c"])
        .element("IB", K::CurrentSource { waveform: dc(ib) }, &["0", "b"])
        .element("Q", bjt("2N3904", false), &["c", "b", "0"])
        .build();
    let f = 100e6;
    let res = ac_analysis(&netlist, &library(), "IB", &[f]).unwrap();
    // Unit AC base current; the collector current shows across the 1 Ω.
    let ic = res.response(res.node("c").unwrap())[0].norm();
    let ft = ic * f;
    assert!(ft >= 300e6, "fT = {:.0} MHz", ft / 1e6);
}

#[test]
fn d1n4148_meets_datasheet() {
    switching_diode_meets_datasheet("1N4148");
}

#[test]
fn d1n914_meets_datasheet() {
    switching_diode_meets_datasheet("1N914");
    let lib = library();
    // IR ≤ 5 µA at VR = 75 V (Vishay 1N914).
    let rev = NetlistBuilder::new()
        .element("VR", K::VoltageSource { waveform: dc(75.0) }, &["k", "0"])
        .element(
            "D",
            K::Diode {
                model: "1N914".into(),
            },
            &["0", "k"],
        )
        .build();
    let ir = DcSweeper::new(&rev, &lib)
        .unwrap()
        .solve()
        .unwrap()
        .current("D")
        .unwrap()
        .abs();
    assert!(ir <= 5e-6, "IR {ir} at 75 V");
    // CD ≤ 4 pF at VR = 0, 1 MHz: a unit AC current into the unbiased diode.
    let cap = NetlistBuilder::new()
        .element("IB", K::CurrentSource { waveform: dc(0.0) }, &["0", "a"])
        .element(
            "D",
            K::Diode {
                model: "1N914".into(),
            },
            &["a", "0"],
        )
        .build();
    let f = 1e6;
    let res = ac_analysis(&cap, &lib, "IB", &[f]).unwrap();
    let z = res.response(res.node("a").unwrap())[0].norm();
    let farads = 1.0 / (2.0 * std::f64::consts::PI * f * z);
    assert!(farads <= 4.05e-12, "CD {:.2} pF", farads * 1e12);
    // trr ≤ 4 ns (VR = 6 V, RL = 100 Ω, IF = 10 mA, iR = 1 mA).
    let trr = reverse_recovery_time("1N914");
    assert!(trr <= 4e-9, "trr {:.2} ns", trr * 1e9);
}

/// VF and leakage limits shared by the 1N914 and 1N4148 datasheets.
fn switching_diode_meets_datasheet(model: &str) {
    let lib = library();
    let diode = K::Diode {
        model: model.into(),
    };
    // VF ≤ 1 V at IF = 10 mA.
    let fwd = NetlistBuilder::new()
        .element(
            "IF",
            K::CurrentSource {
                waveform: dc(10e-3),
            },
            &["0", "a"],
        )
        .element("D", diode.clone(), &["a", "0"])
        .build();
    let vf = DcSweeper::new(&fwd, &lib)
        .unwrap()
        .solve()
        .unwrap()
        .voltage_by_name("a")
        .unwrap();
    assert!((0.6..=1.0).contains(&vf), "VF {vf}");
    // IR ≤ 25 nA at VR = 20 V.
    let rev = NetlistBuilder::new()
        .element("VR", K::VoltageSource { waveform: dc(20.0) }, &["k", "0"])
        .element("D", diode, &["0", "k"])
        .build();
    let ir = DcSweeper::new(&rev, &lib)
        .unwrap()
        .solve()
        .unwrap()
        .current("D")
        .unwrap()
        .abs();
    assert!(ir <= 25e-9, "IR {ir}");
}

#[test]
fn d1n750_zener_voltage() {
    // VZ = 4.7 V ± 5 % at IZT = 20 mA.
    let netlist = NetlistBuilder::new()
        .element(
            "IZ",
            K::CurrentSource {
                waveform: dc(20e-3),
            },
            &["0", "k"],
        )
        .element(
            "D",
            K::Diode {
                model: "1N750".into(),
            },
            &["0", "k"],
        )
        .build();
    let vz = DcSweeper::new(&netlist, &library())
        .unwrap()
        .solve()
        .unwrap()
        .voltage_by_name("k")
        .unwrap();
    assert!((4.465..=4.935).contains(&vz), "VZ {vz}");
}

/// Reverse recovery time under the 1N914 datasheet's test conditions:
/// forward current 10 mA, then switched to VR = 6 V through RL = 100 Ω; the
/// time from the switching edge until the reverse current has fallen to
/// 1 mA.
fn reverse_recovery_time(model: &str) -> f64 {
    use crate::{TransientOptions, transient};
    let edge = 20e-9;
    let netlist = NetlistBuilder::new()
        .element(
            "V1",
            K::VoltageSource {
                waveform: Waveform::Pulse {
                    // Chosen so the forward current settles at 10 mA.
                    v1: 1.72,
                    v2: -6.0,
                    delay: edge,
                    rise: 0.1e-9,
                    fall: 0.1e-9,
                    width: 1e3,
                    period: 0.0,
                },
            },
            &["in", "0"],
        )
        .element("RL", K::Resistor { resistance: 100.0 }, &["in", "a"])
        .element(
            "D",
            K::Diode {
                model: model.into(),
            },
            &["a", "0"],
        )
        .build();
    let circuit = crate::Circuit::from_netlist(&netlist, &library()).unwrap();
    let res = transient(
        circuit,
        TransientOptions::new(edge + 100e-9).with_max_step(0.05e-9),
    )
    .unwrap();
    let i = res.current("D").unwrap();
    let forward = res.at(i, edge * 0.9);
    assert!(
        (forward - 10e-3).abs() < 0.5e-3,
        "forward current {forward} A, not the 10 mA the test calls for"
    );
    let after: Vec<(f64, f64)> = res
        .times
        .iter()
        .zip(i)
        .filter(|(t, _)| **t > edge)
        .map(|(t, i)| (*t, *i))
        .collect();
    let back = after
        .iter()
        .skip_while(|p| p.1 > -1e-3)
        .find(|p| p.1 > -1e-3)
        .expect("the reverse current never recovered");
    back.0 - edge
}

/// A bar display whose LED 3 is fed from 5 V through 220 ohms and LED 8
/// through 1 kilohm, cathodes grounded; the other eight are not connected.
fn two_lit_bars() -> Netlist {
    let mut b = NetlistBuilder::new()
        .element("V1", K::VoltageSource { waveform: dc(5.0) }, &["s", "0"])
        .element("R1", K::Resistor { resistance: 220.0 }, &["s", "a3"])
        .element("R2", K::Resistor { resistance: 1e3 }, &["s", "a8"]);
    let nets: Vec<String> = (1..=10)
        .map(|n| match n {
            3 | 8 => format!("a{n}"),
            _ => format!("unused_a{n}"),
        })
        .chain((1..=10).map(|n| match n {
            3 | 8 => "0".to_string(),
            _ => format!("unused_k{n}"),
        }))
        .collect();
    let nets: Vec<&str> = nets.iter().map(String::as_str).collect();
    let colour = dunbrec_core::LedColour::Red;
    b.push("DS1", K::LedBar { colour }, &nets);
    let mut netlist = b.build();
    // Nets a drawing leaves unconnected carry no label.
    for node in &mut netlist.nodes {
        node.labelled = !node.name.starts_with("unused");
    }
    netlist
}

#[test]
fn each_led_of_a_bar_display_carries_its_own_current() {
    let netlist = two_lit_bars();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let op = operating_point(&circuit).unwrap();
    // Nothing is said about the LEDs left unconnected.
    assert!(op.warnings.is_empty(), "{:?}", op.warnings);
    let lit = |name: &str| op.current(name).unwrap();
    assert!((0.012..0.016).contains(&lit("DS1.3")), "{}", lit("DS1.3"));
    assert!((0.0025..0.0035).contains(&lit("DS1.8")), "{}", lit("DS1.8"));
    for n in [1, 2, 4, 5, 6, 7, 9, 10] {
        assert!(lit(&format!("DS1.{n}")).abs() < 1e-6, "LED {n}");
    }
    assert_eq!(op.current("DS1"), None);

    // A running circuit reports the same, by segment.
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let mut sim = Transient::new(circuit, TransientOptions::new(1e-3)).unwrap();
    sim.step().unwrap();
    let sample = sim.sample();
    let (element, currents) = &sample.lamps[0];
    assert_eq!(netlist.elements[*element].designator, "DS1");
    assert_eq!(currents.len(), 10);
    assert!((currents[2] - lit("DS1.3")).abs() < 1e-5);
    assert!((currents[7] - lit("DS1.8")).abs() < 1e-5);
}

#[test]
fn a_digit_lights_the_segments_its_common_pin_allows() {
    use dunbrec_core::{CommonPin, LedColour};
    for common in CommonPin::ALL {
        // Segments b and c, and the point, each through 220 ohms to the far
        // side of the supply from the common pin; segment a to the same side.
        let (own, shared) = match common {
            CommonPin::Cathode => ("s", "0"),
            CommonPin::Anode => ("0", "s"),
        };
        let mut b = NetlistBuilder::new()
            .element("V1", K::VoltageSource { waveform: dc(5.0) }, &["s", "0"])
            .element("Ra", K::Resistor { resistance: 220.0 }, &[shared, "a"])
            .element("Rb", K::Resistor { resistance: 220.0 }, &[own, "b"])
            .element("Rc", K::Resistor { resistance: 220.0 }, &[own, "c"])
            .element("Rp", K::Resistor { resistance: 1e3 }, &[own, "p"]);
        let colour = LedColour::Red;
        b.push(
            "DS1",
            K::SevenSegment { colour, common },
            &["a", "b", "c", "d", "e", "f", "g", "p", shared],
        );
        let netlist = b.build();
        let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
        let op = operating_point(&circuit).unwrap();
        let lit = |name: &str| op.current(&format!("DS1.{name}")).unwrap();
        for name in ["b", "c"] {
            assert!(
                (0.012..0.016).contains(&lit(name)),
                "{common:?} {name}: {}",
                lit(name)
            );
        }
        assert!(
            (0.0025..0.0035).contains(&lit("dp")),
            "{common:?}: {}",
            lit("dp")
        );
        for name in ["a", "d", "e", "f", "g"] {
            assert!(lit(name).abs() < 1e-6, "{common:?} {name}: {}", lit(name));
        }
    }
}

#[test]
fn an_rgb_led_lights_each_colour_as_its_own_led_does() {
    use dunbrec_core::{CommonPin, LedColour};
    for common in CommonPin::ALL {
        // Red and blue driven through 220 ohms, green left off.
        let (own, shared) = match common {
            CommonPin::Cathode => ("s", "0"),
            CommonPin::Anode => ("0", "s"),
        };
        let netlist = NetlistBuilder::new()
            .element("V1", K::VoltageSource { waveform: dc(5.0) }, &["s", "0"])
            .element("Rr", K::Resistor { resistance: 220.0 }, &[own, "r"])
            .element("Rb", K::Resistor { resistance: 220.0 }, &[own, "b"])
            .element("LED1", K::RgbLed { common }, &["r", "g", "b", shared])
            .build();
        let kind = &netlist
            .elements
            .iter()
            .find(|e| e.designator == "LED1")
            .unwrap()
            .kind;
        assert_eq!(
            [0, 1, 2].map(|k| kind.segment_colour(k)),
            [LedColour::Red, LedColour::Green, LedColour::Blue].map(Some)
        );
        let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
        let op = operating_point(&circuit).unwrap();
        let lit = |name: &str| op.current(&format!("LED1.{name}")).unwrap();
        // (5 - 1.9) / 220 for red, (5 - 3.0) / 220 for blue.
        assert!(
            (0.012..0.016).contains(&lit("R")),
            "{common:?}: {}",
            lit("R")
        );
        assert!(
            (0.007..0.011).contains(&lit("B")),
            "{common:?}: {}",
            lit("B")
        );
        assert!(lit("G").abs() < 1e-6, "{common:?}: {}", lit("G"));
    }
}

#[test]
fn each_switch_of_a_dip_switch_joins_its_own_pair_of_pins() {
    // 4-way, the first and third closed. Pins 1 to 4 are fed from 5 V through
    // 1 kΩ; pins 8 to 5 are the far ends, each with 1 kΩ to ground.
    let mut b =
        NetlistBuilder::new().element("V1", K::VoltageSource { waveform: dc(5.0) }, &["s", "0"]);
    for (k, (near, far)) in [("a", "e"), ("b", "f"), ("c", "g"), ("d", "h")]
        .into_iter()
        .enumerate()
    {
        b = b
            .element(
                &format!("Rn{k}"),
                K::Resistor { resistance: 1e3 },
                &["s", near],
            )
            .element(
                &format!("Rf{k}"),
                K::Resistor { resistance: 1e3 },
                &[far, "0"],
            );
    }
    let netlist = b
        .element(
            "SW1",
            K::DipSwitch {
                ways: 4,
                closed: 0b0101,
                r_on: 0.01,
                r_off: 1e9,
            },
            &["a", "b", "c", "d", "e", "f", "g", "h"],
        )
        .build();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let op = operating_point(&circuit).unwrap();
    // Pin 1 (a) to pin 8 (e), pin 3 (c) to pin 6 (g).
    for (net, closed) in [("e", true), ("f", false), ("g", true), ("h", false)] {
        let v = op.voltage_by_name(net).unwrap();
        if closed {
            assert!((v - 2.5).abs() < 0.01, "{net}: {v}");
        } else {
            assert!(v.abs() < 0.01, "{net}: {v}");
        }
    }
}

#[test]
fn only_the_digit_whose_common_pin_is_selected_lights() {
    use dunbrec_core::{CommonPin, LedColour};
    for common in CommonPin::ALL {
        // Segment b driven, digit 3 selected and the other digits held off.
        let (own, shared) = match common {
            CommonPin::Cathode => ("s", "0"),
            CommonPin::Anode => ("0", "s"),
        };
        let mut b = NetlistBuilder::new()
            .element("V1", K::VoltageSource { waveform: dc(5.0) }, &["s", "0"])
            .element("Rb", K::Resistor { resistance: 220.0 }, &[own, "b"]);
        let colour = LedColour::Red;
        b.push(
            "DS1",
            K::FourDigit { colour, common },
            &[
                "a", "b", "c", "d", "e", "f", "g", "p", own, own, shared, own,
            ],
        );
        let netlist = b.build();
        let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
        let op = operating_point(&circuit).unwrap();
        assert_eq!(
            op.currents().filter(|(n, _)| n.starts_with("DS1.")).count(),
            32
        );
        for (name, i) in op.currents().filter(|(n, _)| n.starts_with("DS1.")) {
            if name == "DS1.3b" {
                assert!((0.012..0.016).contains(&i), "{common:?} {name}: {i}");
            } else {
                assert!(i.abs() < 1e-6, "{common:?} {name}: {i}");
            }
        }
    }
}

/// An LED solves for its series resistance itself. A diode with the same
/// model, which has an internal node for it, must agree in every circuit.
#[test]
fn an_led_matches_the_same_diode_with_an_internal_node() {
    use dunbrec_core::LedColour;
    // The currents through two in series, fed from `source` through `ohms`.
    let currents = |part: K, model: &ModelLibrary, source: K, ohms: f64| {
        let netlist = NetlistBuilder::new()
            .element("S1", source, &["s", "0"])
            .element("R1", K::Resistor { resistance: ohms }, &["s", "a"])
            .element("D1", part.clone(), &["a", "b"])
            .element("D2", part, &["b", "0"])
            .build();
        let circuit = Circuit::from_netlist(&netlist, model).unwrap();
        let op = operating_point(&circuit).unwrap();
        (
            op.current("D1").unwrap(),
            op.voltage_by_name("a").unwrap(),
            circuit.node_count(),
        )
    };
    for colour in LedColour::ALL {
        let mut lib = ModelLibrary::new();
        lib.insert(colour.model());
        let diode = K::Diode {
            model: colour.model().name,
        };
        let voltage = |v: f64| K::VoltageSource { waveform: dc(v) };
        // Current out of the source's first pin, into the LEDs.
        let current = |i: f64| K::CurrentSource { waveform: dc(-i) };
        let mut cases = Vec::new();
        for v in [-20.0, -5.0, -0.1, 0.0, 0.5, 3.0, 4.0, 5.0, 9.0, 100.0] {
            cases.extend([1e-3, 220.0, 1e5].map(|ohms| (voltage(v), ohms)));
        }
        cases.extend([1e-9, 1e-6, 0.01, 0.5, 5.0].map(|i| (current(i), 10.0)));
        for (source, ohms) in cases {
            let led = currents(K::Led { colour }, &lib, source.clone(), ohms);
            let plain = currents(diode.clone(), &lib, source.clone(), ohms);
            let close = |a: f64, b: f64, floor: f64| (a - b).abs() <= 1e-5 * b.abs() + floor;
            assert!(
                close(led.0, plain.0, 1e-10) && close(led.1, plain.1, 1e-4),
                "{colour:?} {source:?} {ohms}: {led:?} against {plain:?}"
            );
            // Two nodes fewer, one for each of the pair.
            assert_eq!(led.2 + 2, plain.2);
        }
    }
}

/// Through a whole alternating cycle, the same agreement while running.
#[test]
fn a_running_led_follows_an_alternating_supply() {
    use dunbrec_core::LedColour;
    let colour = LedColour::Blue;
    let mut lib = ModelLibrary::new();
    lib.insert(colour.model());
    let run = |part: K| {
        let waveform = Waveform::Sine {
            offset: 0.0,
            amplitude: 6.0,
            frequency: 1e3,
            delay: 0.0,
            damping: 0.0,
            phase: 0.0,
        };
        let netlist = NetlistBuilder::new()
            .element("V1", K::VoltageSource { waveform }, &["s", "0"])
            .element("R1", K::Resistor { resistance: 150.0 }, &["s", "a"])
            .element("D1", part, &["a", "0"])
            .build();
        let circuit = Circuit::from_netlist(&netlist, &lib).unwrap();
        let mut options = TransientOptions::new(1e-3);
        options.max_step = Some(5e-6);
        let mut sim = Transient::new(circuit, options).unwrap();
        // The current at the first step past each twentieth of the cycle,
        // and the supply then.
        let mut seen = Vec::new();
        while let Some(step) = sim.step().unwrap() {
            let sample = step.sample;
            if sample.time >= seen.len() as f64 * 5e-5 {
                let supply = 6.0 * (std::f64::consts::TAU * 1e3 * sample.time).sin();
                seen.push((supply, sample.currents[2]));
            }
        }
        seen
    };
    let led = run(K::Led { colour });
    assert!(led.iter().any(|&(_, i)| i > 0.01) && led.iter().any(|&(_, i)| i.abs() < 1e-9));
    // Each current is what the diode with an internal node passes from the
    // same supply held steady.
    for (supply, i) in led {
        let netlist = NetlistBuilder::new()
            .element(
                "V1",
                K::VoltageSource {
                    waveform: dc(supply),
                },
                &["s", "0"],
            )
            .element("R1", K::Resistor { resistance: 150.0 }, &["s", "a"])
            .element(
                "D1",
                K::Diode {
                    model: colour.model().name,
                },
                &["a", "0"],
            )
            .build();
        let circuit = Circuit::from_netlist(&netlist, &lib).unwrap();
        let steady = operating_point(&circuit).unwrap().current("D1").unwrap();
        assert!(
            (i - steady).abs() <= 1e-4 * steady.abs() + 1e-9,
            "{supply} V: {i} against {steady}"
        );
    }
}

#[test]
fn each_colour_of_led_drops_its_own_voltage() {
    use dunbrec_core::LedColour;
    for colour in LedColour::ALL {
        let led = K::Led { colour };
        // Driven with 10 mA: the voltage the colour is described by.
        let fed = NetlistBuilder::new()
            .element(
                "I1",
                K::CurrentSource {
                    waveform: dc(0.010),
                },
                &["0", "a"],
            )
            .element("LED1", led.clone(), &["a", "0"])
            .build();
        let mut sweep = DcSweeper::new(&fed, &ModelLibrary::new()).unwrap();
        let v = sweep.solve().unwrap().voltage_by_name("a").unwrap();
        assert!(
            (v - colour.forward_voltage()).abs() < 0.02,
            "{colour:?}: {v}"
        );

        // From 5 V through its usual resistor, a comfortable current; with
        // the supply reversed, none.
        let driven = NetlistBuilder::new()
            .element("V1", K::VoltageSource { waveform: dc(0.0) }, &["s", "0"])
            .element(
                "R1",
                K::Resistor {
                    resistance: colour.resistor_from_5v(),
                },
                &["s", "a"],
            )
            .element("LED1", led, &["a", "0"])
            .build();
        let mut sweep = DcSweeper::new(&driven, &ModelLibrary::new()).unwrap();
        sweep.set_source("V1", 5.0).unwrap();
        let on = sweep.solve().unwrap().current("LED1").unwrap();
        assert!((0.010..0.018).contains(&on), "{colour:?}: {on}");
        sweep.set_source("V1", -5.0).unwrap();
        let off = sweep.solve().unwrap().current("LED1").unwrap();
        assert!(off.abs() < 1e-6, "{colour:?}: {off}");
    }
}

#[test]
fn d1n34a_is_a_germanium_diode() {
    // Data sheet: at least 5 mA at 1 V, little leakage at -10 V; and a
    // germanium diode conducts from about a quarter of a volt.
    let diode = || K::Diode {
        model: "1N34A".into(),
    };
    let current = |volts: f64| {
        let netlist = NetlistBuilder::new()
            .element(
                "V",
                K::VoltageSource {
                    waveform: dc(volts),
                },
                &["a", "0"],
            )
            .element("D", diode(), &["a", "0"])
            .build();
        DcSweeper::new(&netlist, &library())
            .unwrap()
            .solve()
            .unwrap()
            .current("D")
            .unwrap()
    };
    assert!(current(1.0) >= 5e-3, "{}", current(1.0));
    assert!(current(-10.0).abs() <= 30e-6, "{}", current(-10.0));
    assert!(current(0.25) > 100e-6, "{}", current(0.25));
    assert!(current(0.1) < 100e-6, "{}", current(0.1));
}

#[test]
fn a_fuse_carries_its_rating_and_opens_for_good_when_it_blows() {
    // 5 V through a 1 Ω fuse into a load: 5 A at 10 Ω would be 0.5 A. The
    // fuse is rated 1 A, so a 10 Ω load is carried and a 1 Ω one is not.
    for (load, blows) in [(10.0, false), (1.0, true)] {
        let netlist = NetlistBuilder::new()
            .element("V1", K::VoltageSource { waveform: dc(5.0) }, &["s", "0"])
            .element(
                "FU1",
                K::Fuse {
                    rating: 1.0,
                    r_on: 0.05,
                },
                &["s", "a"],
            )
            .element("R1", K::Resistor { resistance: load }, &["a", "0"])
            .build();
        let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
        let mut sim = Transient::new(circuit, TransientOptions::new(0.5)).unwrap();
        let mut last = None;
        while let Some(step) = sim.step().unwrap() {
            last = Some(step.sample);
        }
        let net = netlist.nodes.iter().position(|n| n.name == "a").unwrap();
        let v = last.unwrap().voltages[net];
        if blows {
            assert!(v.abs() < 1e-3, "{v}");
        } else {
            assert!(v > 4.0, "{v}");
        }
    }
}

fn jfet(model: &str, p_channel: bool) -> K {
    K::Jfet {
        polarity: if p_channel { Polarity::P } else { Polarity::N },
        model: model.into(),
    }
}

/// The drain current of a JFET with its gate at `vg` and its drain at `vd`,
/// source at ground (N) or at 10 V (P), as the source supply gives it.
fn jfet_drain_current(model: &str, p_channel: bool, vg: f64, vd: f64) -> f64 {
    let rail = if p_channel { 10.0 } else { 0.0 };
    let netlist = NetlistBuilder::new()
        .element("VS", K::VoltageSource { waveform: dc(rail) }, &["s", "0"])
        .element(
            "VG",
            K::VoltageSource {
                waveform: dc(rail + vg),
            },
            &["g", "0"],
        )
        .element(
            "VD",
            K::VoltageSource {
                waveform: dc(rail + vd),
            },
            &["d", "0"],
        )
        .element("J1", jfet(model, p_channel), &["d", "g", "s"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &library()).unwrap();
    let op = operating_point(&circuit).unwrap();
    // Into the drain pin, in the N-channel direction.
    op.current("J1").unwrap() * if p_channel { -1.0 } else { 1.0 }
}

#[test]
fn a_jfet_passes_its_idss_with_the_gate_at_the_source_and_pinches_off() {
    // The 2N5457 fit has 3 mA at zero gate voltage, before channel-length
    // modulation, and pinches off near -2 V.
    let idss = jfet_drain_current("2N5457", false, 0.0, 10.0);
    assert!((0.0028..0.0036).contains(&idss), "{idss}");
    let half = jfet_drain_current("2N5457", false, -1.0, 10.0);
    assert!((0.0006..0.0009).contains(&half), "{half}");
    assert!(jfet_drain_current("2N5457", false, -2.5, 10.0).abs() < 1e-9);
    // The gate hardly draws anything while it is reverse biased.
    let netlist = NetlistBuilder::new()
        .element("VG", K::VoltageSource { waveform: dc(-1.0) }, &["g", "0"])
        .element("VD", K::VoltageSource { waveform: dc(10.0) }, &["d", "0"])
        .element("J1", jfet("2N5457", false), &["d", "g", "0"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &library()).unwrap();
    let op = operating_point(&circuit).unwrap();
    assert!(op.current("VG").unwrap().abs() < 1e-9);
}

#[test]
fn a_p_channel_jfet_is_the_mirror_of_an_n_channel_one() {
    let n = jfet_drain_current("2N5457", false, 0.0, 10.0);
    let p = jfet_drain_current("2N5460", true, 0.0, -10.0);
    assert!((p - n).abs() < 1e-9, "{p} against {n}");
    assert!(jfet_drain_current("2N5460", true, 2.5, -10.0).abs() < 1e-9);
}

#[test]
fn a_jfet_is_a_resistor_below_pinch_off_and_a_current_source_above_it() {
    // J111 with the gate at the source: Rds is small near zero drain volts.
    let low = jfet_drain_current("J111", false, 0.0, 0.1);
    let r = 0.1 / low;
    assert!((20.0..150.0).contains(&r), "{r} ohms");
    // In saturation more drain voltage gives almost no more current.
    let a = jfet_drain_current("J111", false, 0.0, 6.0);
    let b = jfet_drain_current("J111", false, 0.0, 12.0);
    assert!(b > a && b < a * 1.2, "{a} then {b}");
}

#[test]
fn a_jfet_gate_forward_biased_conducts_like_a_diode() {
    let netlist = NetlistBuilder::new()
        .element("V1", K::VoltageSource { waveform: dc(5.0) }, &["v", "0"])
        .element("R1", K::Resistor { resistance: 1e3 }, &["v", "g"])
        .element("J1", jfet("2N5457", false), &["0", "g", "0"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &library()).unwrap();
    let op = operating_point(&circuit).unwrap();
    let i = op.current("R1").unwrap();
    assert!((3.5e-3..4.6e-3).contains(&i), "{i}");
}

#[test]
fn a_self_biased_jfet_stage_settles_where_the_source_resistor_pinches_it() {
    // 12 V supply, 2.2 k drain load, 470 Ω in the source, gate to ground
    // through 1 M: the source rises until the gate is far enough below it
    // for the current that makes that rise, Id = beta (Id Rs - 2)².
    let netlist = NetlistBuilder::new()
        .element("V1", K::VoltageSource { waveform: dc(12.0) }, &["v", "0"])
        .element("RD", K::Resistor { resistance: 2200.0 }, &["v", "d"])
        .element("RS", K::Resistor { resistance: 470.0 }, &["s", "0"])
        .element("RG", K::Resistor { resistance: 1e6 }, &["g", "0"])
        .element("J1", jfet("2N5457", false), &["d", "g", "s"])
        .build();
    let circuit = Circuit::from_netlist(&netlist, &library()).unwrap();
    let op = operating_point(&circuit).unwrap();
    let id = op.current("RS").unwrap();
    let vs = id * 470.0;
    // beta (vs + vto)^2 = id with vgs = -vs.
    let beta = 0.75e-3;
    let expected = beta * (vs - 2.0).powi(2) * (1.0 + 0.01 * 8.0);
    assert!(
        (id - expected).abs() < 0.05 * expected,
        "{id} vs {expected}"
    );
    assert!((0.0008..0.0016).contains(&id), "{id}");
}
