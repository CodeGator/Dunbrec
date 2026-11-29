//! The TL072, NE5532 and LM386 models, checked against their data sheets.

use dunbrec_core::{ComponentKind as K, ModelLibrary, Netlist, NetlistBuilder, Waveform};

use crate::{
    Circuit, OperatingPoint, TransientOptions, TransientResult, ac_analysis, operating_point,
    transient,
};

fn dc(v: f64) -> Waveform {
    Waveform::Dc(v)
}

fn v(waveform: Waveform) -> K {
    K::VoltageSource { waveform }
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

fn sine(amplitude: f64, frequency: f64) -> Waveform {
    Waveform::Sine {
        offset: 0.0,
        amplitude,
        frequency,
        delay: 0.0,
        damping: 0.0,
        phase: 0.0,
    }
}

fn solve(netlist: &Netlist) -> OperatingPoint {
    let circuit = Circuit::from_netlist(netlist, &ModelLibrary::new()).unwrap();
    assert!(circuit.warnings().is_empty(), "{:?}", circuit.warnings());
    operating_point(&circuit).unwrap()
}

fn run(netlist: &Netlist, options: TransientOptions) -> TransientResult {
    let circuit = Circuit::from_netlist(netlist, &ModelLibrary::new()).unwrap();
    transient(circuit, options).unwrap()
}

/// Gain from `source` to net `out` at each frequency.
fn gains(netlist: &Netlist, source: &str, frequencies: &[f64]) -> Vec<f64> {
    let result = ac_analysis(netlist, &ModelLibrary::new(), source, frequencies).unwrap();
    let out = result.node("out").unwrap();
    (0..frequencies.len())
        .map(|i| result.voltages[i][out.0].norm())
        .collect()
}

fn decibels(gain: f64) -> f64 {
    20.0 * gain.log10()
}

fn extremes(values: &[f64]) -> (f64, f64) {
    values.iter().fold((f64::MAX, f64::MIN), |(low, high), &v| {
        (low.min(v), high.max(v))
    })
}

fn close(value: f64, wanted: f64, tolerance: f64) -> bool {
    (value - wanted).abs() <= tolerance * wanted.abs()
}

// ----- the op-amps -----

/// Typical data sheet figures at ±15 V.
struct Figures {
    part: &'static str,
    gain: f64,
    bandwidth: f64,
    slew: f64,
    bias: f64,
    supply: f64,
    /// Output swing (V either way) into this load (Ω).
    swing: (f64, f64),
    short_circuit: f64,
}

const OPAMPS: [Figures; 2] = [
    Figures {
        part: "TL072",
        gain: 200e3,
        bandwidth: 3e6,
        slew: 13e6,
        bias: 65e-12,
        supply: 1.4e-3,
        swing: (13.5, 10e3),
        short_circuit: 26e-3,
    },
    Figures {
        part: "NE5532",
        gain: 100e3,
        bandwidth: 10e6,
        slew: 9e6,
        bias: 200e-9,
        supply: 4e-3,
        swing: (13.0, 600.0),
        short_circuit: 38e-3,
    },
];

fn opamp(part: &str) -> K {
    K::OpAmp { part: part.into() }
}

/// ±15 V supplies on nets `vp` and `vn`, and a source `VIN` on net `in`.
fn bench(input: Waveform) -> NetlistBuilder {
    NetlistBuilder::new()
        .element("VP", v(dc(15.0)), &["vp", "0"])
        .element("VN", v(dc(15.0)), &["0", "vn"])
        .element("VIN", v(input), &["in", "0"])
}

#[test]
fn opamp_amplifier_bias_and_supply_current() {
    for f in &OPAMPS {
        // Gain -10: 1 kΩ in, 10 kΩ feedback.
        let netlist = bench(dc(0.5))
            .element("RI", r(1e3), &["in", "inv"])
            .element("RF", r(10e3), &["inv", "out"])
            .element("U1", opamp(f.part), &["0", "inv", "vp", "vn", "out"])
            .build();
        let out = solve(&netlist).voltage_by_name("out").unwrap();
        assert!((out + 5.0).abs() < 0.01, "{}: out = {out}", f.part);

        // A follower resting at 0 V.
        let netlist = bench(dc(0.0))
            .element("U1", opamp(f.part), &["in", "out", "vp", "vn", "out"])
            .build();
        let op = solve(&netlist);
        let bias = -op.current("VIN").unwrap();
        assert!(close(bias, f.bias, 0.3), "{}: bias {bias:e}", f.part);
        let supply = -op.current("VP").unwrap();
        assert!(
            close(supply, f.supply, 0.1),
            "{}: supply {supply:e}",
            f.part
        );
    }
}

#[test]
fn opamp_output_swing_and_current_limit() {
    for f in &OPAMPS {
        for (input, sign) in [(1.0, 1.0), (-1.0, -1.0)] {
            // Open loop, overdriven, into a load and then into a short.
            let drive = |load: f64| {
                let netlist = bench(dc(input))
                    .element("U1", opamp(f.part), &["in", "0", "vp", "vn", "out"])
                    .element("RL", r(load), &["out", "0"])
                    .build();
                sign * solve(&netlist).voltage_by_name("out").unwrap()
            };
            let (volts, load) = f.swing;
            let out = drive(load);
            assert!((out - volts).abs() < 0.4, "{}: swing {out}", f.part);
            let current = drive(1.0) / 1.0;
            assert!(
                close(current, f.short_circuit, 0.1),
                "{}: short-circuit current {current}",
                f.part
            );
        }
    }
}

#[test]
fn opamp_open_loop_gain_and_bandwidth() {
    for f in &OPAMPS {
        // Feedback for DC only: a huge capacitor opens the loop for AC.
        let netlist = bench(dc(0.0))
            .element("U1", opamp(f.part), &["in", "inv", "vp", "vn", "out"])
            .element("RF", r(1e6), &["out", "inv"])
            .element("CF", c(1.0), &["inv", "0"])
            .element("RL", r(2e3), &["out", "0"])
            .build();
        let frequencies = [0.5, 1e3, 1e4, 1e5];
        let gain = gains(&netlist, "VIN", &frequencies);
        assert!(close(gain[0], f.gain, 0.15), "{}: {}", f.part, gain[0]);
        for (frequency, gain) in frequencies.iter().zip(&gain).skip(1) {
            let product = frequency * gain;
            assert!(
                close(product, f.bandwidth, 0.1),
                "{}: {product:e} at {frequency}",
                f.part
            );
        }
    }
}

#[test]
fn opamp_slew_rate() {
    for f in &OPAMPS {
        let step = Waveform::Pulse {
            v1: -5.0,
            v2: 5.0,
            delay: 1e-6,
            rise: 1e-9,
            fall: 1e-9,
            width: 1.0,
            period: 0.0,
        };
        // A resistor limits what the NE5532's input diodes pass of the step.
        let netlist = bench(step)
            .element("RS", r(2e3), &["in", "plus"])
            .element("U1", opamp(f.part), &["plus", "out", "vp", "vn", "out"])
            .element("RL", r(2e3), &["out", "0"])
            .build();
        let result = run(&netlist, TransientOptions::new(5e-6).with_max_step(20e-9));
        let out = result.voltage("out").unwrap();
        let reaches = |level: f64| {
            let i = out.iter().position(|&v| v >= level).unwrap();
            let part = (level - out[i - 1]) / (out[i] - out[i - 1]);
            result.times[i - 1] + part * (result.times[i] - result.times[i - 1])
        };
        let slew = 6.0 / (reaches(3.0) - reaches(-3.0));
        assert!(close(slew, f.slew, 0.15), "{}: slew {slew:e}", f.part);
        assert!((out[out.len() - 1] - 5.0).abs() < 0.01, "{}", f.part);
    }
}

#[test]
fn a_741_cannot_follow_audio_that_the_others_can() {
    // 10 V peak at 20 kHz needs 1.3 V/µs.
    for (part, follows) in [("uA741", false), ("TL072", true), ("NE5532", true)] {
        let netlist = bench(sine(10.0, 20e3))
            .element("U1", opamp(part), &["in", "out", "vp", "vn", "out"])
            .element("RL", r(10e3), &["out", "0"])
            .build();
        let result = run(
            &netlist,
            TransientOptions::new(200e-6).with_max_step(0.2e-6),
        );
        let from = result.times.iter().position(|&t| t > 100e-6).unwrap();
        let (_, peak) = extremes(&result.voltage("out").unwrap()[from..]);
        assert_eq!((peak - 10.0).abs() < 0.1, follows, "{part}: peak {peak}");
    }
}

// ----- the LM386 -----

/// An LM386 on a supply of `volts`, its inputs on nets `plus` and `minus`,
/// its output on `out` and its other pins on `g1`, `g8` and `byp`.
fn lm386(volts: f64, plus: &str, minus: &str) -> NetlistBuilder {
    NetlistBuilder::new()
        .element("VS", v(dc(volts)), &["vs", "0"])
        .element(
            "U1",
            K::Lm386,
            &["g1", minus, plus, "0", "out", "vs", "byp", "g8"],
        )
}

#[test]
fn lm386_rests_at_half_supply_and_draws_its_quiescent_current() {
    // Data sheet: 4 mA typical at 6 V, a little more at 12 V.
    for (volts, current) in [(4.0, 3.5e-3), (6.0, 4e-3), (12.0, 4.8e-3)] {
        let netlist = lm386(volts, "in", "0")
            .element("VIN", v(dc(0.0)), &["in", "0"])
            .build();
        let op = solve(&netlist);
        let out = op.voltage_by_name("out").unwrap();
        assert!((out - volts / 2.0).abs() < 0.15, "{volts} V: out {out}");
        let drawn = -op.current("VS").unwrap();
        assert!(close(drawn, current, 0.12), "{volts} V: {drawn:e}");
        // 250 nA flows out of an input.
        let bias = op.current("VIN").unwrap();
        assert!(close(bias, 250e-9, 0.05), "bias {bias:e}");
    }
    // 50 kΩ to ground at the input.
    let netlist = lm386(6.0, "in", "0")
        .element("VIN", v(dc(0.1)), &["in", "0"])
        .build();
    let taken = -solve(&netlist).current("VIN").unwrap();
    assert!(close(taken, 0.1 / 50e3 - 250e-9, 0.02), "{taken:e}");
}

#[test]
fn lm386_gain_and_bandwidth() {
    let frequencies = [1e3, 65e3, 300e3];
    // 26 dB as it comes, still within 3 dB at 300 kHz.
    let open = lm386(6.0, "in", "0")
        .element("VIN", v(dc(0.0)), &["in", "0"])
        .build();
    let gain: Vec<f64> = gains(&open, "VIN", &frequencies)
        .into_iter()
        .map(decibels)
        .collect();
    assert!((gain[0] - 26.0).abs() < 0.8, "{gain:?}");
    assert!((gain[0] - gain[2] - 3.0).abs() < 1.0, "{gain:?}");
    // 46 dB with 10 µF between pins 1 and 8, and less bandwidth.
    let raised = lm386(6.0, "in", "0")
        .element("VIN", v(dc(0.0)), &["in", "0"])
        .element("CG", c(10e-6), &["g1", "g8"])
        .build();
    let gain: Vec<f64> = gains(&raised, "VIN", &frequencies)
        .into_iter()
        .map(decibels)
        .collect();
    assert!((gain[0] - 46.0).abs() < 0.8, "{gain:?}");
    assert!((gain[0] - gain[1] - 3.0).abs() < 1.0, "{gain:?}");
    // A resistor in series with the capacitor sets a gain between. The
    // chip's resistors give 2 × 15 kΩ / (150 Ω + 1.35 kΩ ∥ 1.2 kΩ) = 38,
    // 31.6 dB (the data sheet calls this circuit "gain = 50").
    let between = lm386(6.0, "in", "0")
        .element("VIN", v(dc(0.0)), &["in", "0"])
        .element("CG", c(10e-6), &["g1", "mid"])
        .element("RG", r(1.2e3), &["mid", "g8"])
        .build();
    let gain = decibels(gains(&between, "VIN", &[1e3])[0]);
    assert!((gain - 31.6).abs() < 0.8, "{gain}");
    // The inverting input has the same gain.
    let inverting = lm386(6.0, "0", "in")
        .element("VIN", v(dc(0.0)), &["in", "0"])
        .build();
    let gain = decibels(gains(&inverting, "VIN", &[1e3])[0]);
    assert!((gain - 26.0).abs() < 0.8, "{gain}");
}

#[test]
fn lm386_output_swing_under_load() {
    // Peak-to-peak output from the data sheet's curves (figure 6-3).
    let curves = [
        (6.0, [(1e9, 5.0), (16.0, 4.5), (8.0, 4.0), (4.0, 2.9)]),
        (9.0, [(1e9, 7.8), (16.0, 7.3), (8.0, 6.0), (4.0, 3.5)]),
        (12.0, [(1e9, 10.0), (16.0, 9.7), (8.0, 6.6), (4.0, 3.7)]),
    ];
    for (volts, points) in curves {
        for (load, swing) in points {
            // Overdriven each way, the load returned to half the supply.
            let [high, low] = [0.5, -0.5].map(|input| {
                let netlist = lm386(volts, "in", "0")
                    .element("VIN", v(dc(input)), &["in", "0"])
                    .element("VM", v(dc(volts / 2.0)), &["mid", "0"])
                    .element("RL", r(load), &["out", "mid"])
                    .build();
                solve(&netlist).voltage_by_name("out").unwrap()
            });
            assert!(
                close(high - low, swing, 0.15),
                "{volts} V, {load} Ω: {} for {swing}",
                high - low
            );
        }
    }
}

#[test]
fn lm386_bypass_capacitor_keeps_supply_noise_out() {
    let reaching = |bypass: bool| {
        let mut b = lm386(6.0, "0", "0");
        if bypass {
            b = b.element("CB", c(10e-6), &["byp", "0"]);
        }
        decibels(gains(&b.build(), "VS", &[1e3])[0])
    };
    // Figure 6-2: about 6 dB of rejection without, tens of decibels with.
    let (without, with) = (reaching(false), reaching(true));
    assert!((without + 6.0).abs() < 1.0, "{without}");
    assert!(with < -35.0, "{with}");
}

#[test]
fn lm386_drives_a_speaker_as_its_supply_comes_up() {
    // The supply rises from nothing, as from a rectifier.
    let supply = Waveform::Pulse {
        v1: 0.0,
        v2: 9.0,
        delay: 0.0,
        rise: 2e-3,
        fall: 1e-3,
        width: 10.0,
        period: 0.0,
    };
    let netlist = NetlistBuilder::new()
        .element("VIN", v(sine(0.1, 1e3)), &["in", "0"])
        .element("VS", v(supply), &["vs", "0"])
        .element(
            "U1",
            K::Lm386,
            &["g1", "0", "in", "0", "out", "vs", "byp", "g8"],
        )
        .element("CO", c(220e-6), &["out", "speaker"])
        .element("RL", r(8.0), &["speaker", "0"])
        .build();
    let result = run(&netlist, TransientOptions::new(40e-3).with_max_step(10e-6));
    let from = result.times.iter().position(|&t| t > 30e-3).unwrap();
    // 0.1 V peak times the gain of 21, evenly about zero.
    let (low, high) = extremes(&result.voltage("speaker").unwrap()[from..]);
    assert!(close(high - low, 4.2, 0.1), "{low} to {high}");
    assert!((high + low).abs() < 0.2, "{low} to {high}");
    // The load's current is drawn from the supply: far above the 4 mA of
    // rest at the peaks.
    let drawn: Vec<f64> = result.current("VS").unwrap()[from..]
        .iter()
        .map(|i| -i)
        .collect();
    let (_, most) = extremes(&drawn);
    assert!(most > 0.2, "{most}");
}
