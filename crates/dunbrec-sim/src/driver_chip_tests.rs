//! The 74HC595, MAX7219, ULN2003 and 74HC4051.

use dunbrec_core::{ComponentKind as K, ModelLibrary, NetlistBuilder, Waveform};

use crate::{Circuit, TransientOptions, TransientResult, operating_point, transient};

fn source(waveform: Waveform) -> K {
    K::VoltageSource { waveform }
}

fn dc(volts: f64) -> K {
    source(Waveform::Dc(volts))
}

fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}

/// The stretches of time a signal is high.
type Spans = Vec<(f64, f64)>;

/// How long each bit takes on the serial lines (s).
const BIT: f64 = 2e-6;

/// A 5 V logic signal that is high between each pair of `times`.
fn highs(times: &[(f64, f64)]) -> Waveform {
    let mut points = vec![(0.0, 0.0)];
    for &(from, to) in times {
        points.extend([
            (from, 0.0),
            (from + 10e-9, 5.0),
            (to, 5.0),
            (to + 10e-9, 0.0),
        ]);
    }
    Waveform::Pwl(points)
}

/// Data and clock for `bits` sent from `start`, each bit set up before its
/// clock rises.
fn serial(bits: &[bool], start: f64) -> (Spans, Spans) {
    let mut data = Vec::new();
    let mut clock = Vec::new();
    for (i, &bit) in bits.iter().enumerate() {
        let t = start + i as f64 * BIT;
        if bit {
            data.push((t + 0.1 * BIT, t + 0.9 * BIT));
        }
        clock.push((t + 0.4 * BIT, t + 0.7 * BIT));
    }
    (data, clock)
}

fn bits(word: u16, count: u32) -> Vec<bool> {
    (0..count).rev().map(|k| word >> k & 1 == 1).collect()
}

fn run(netlist: &dunbrec_core::Netlist, stop: f64) -> TransientResult {
    let circuit = Circuit::from_netlist(netlist, &ModelLibrary::new()).unwrap();
    transient(circuit, TransientOptions::new(stop)).unwrap()
}

/// A node's voltage at the last time point before `t`.
fn at(res: &TransientResult, node: &str, t: f64) -> f64 {
    let i = res.times.partition_point(|&x| x <= t) - 1;
    res.voltage(node).unwrap()[i]
}

// ----- 74HC595 -----

#[test]
fn a_74hc595_shows_what_was_shifted_in_once_latched() {
    // 0b1100_0101, first bit first, as shiftOut with MSBFIRST sends it: the
    // first ends up at QH.
    let (data, clock) = serial(&bits(0b1100_0101, 8), 1e-6);
    let done = 1e-6 + 8.0 * BIT;
    let latch = [(done + 1e-6, done + 2e-6)];
    let enable_off = [(done + 4e-6, done + 8e-6)];
    let outputs = ["qa", "qb", "qc", "qd", "qe", "qf", "qg", "qh"];
    let mut nets = vec!["ser", "rclk", "srclk", "vcc", "oe"];
    nets.extend(outputs);
    nets.push("next");
    let mut b = NetlistBuilder::new()
        .element("VS", source(highs(&data)), &["ser", "0"])
        .element("VC", source(highs(&clock)), &["srclk", "0"])
        .element("VL", source(highs(&latch)), &["rclk", "0"])
        .element("VO", source(highs(&enable_off)), &["oe", "0"])
        .element("VCC", dc(5.0), &["vcc", "0"])
        .element("U1", K::Hc595, &nets);
    for (i, out) in outputs.iter().enumerate() {
        b = b.element(&format!("R{i}"), r(10e3), &[out, "0"]);
    }
    let res = run(
        &b.element("RN", r(10e3), &["next", "0"]).build(),
        done + 10e-6,
    );
    let read = |t: f64| -> Vec<bool> { outputs.iter().map(|n| at(&res, n, t) > 4.0).collect() };
    // Nothing shows before the latch is clocked, but the chain's feed does.
    assert_eq!(read(done), [false; 8]);
    assert!(at(&res, "next", done) > 4.0, "the first bit was a 1");
    // QA holds the last bit sent.
    let wanted = [true, false, true, false, false, false, true, true];
    assert_eq!(read(done + 3e-6), wanted);
    // /OE high lets the outputs go: the resistors take them low.
    assert_eq!(read(done + 6e-6), [false; 8]);
    assert!(at(&res, "next", done + 6e-6) > 4.0);
    assert_eq!(read(done + 9e-6), wanted);
}

#[test]
fn a_74hc595_with_its_clocks_joined_latches_one_behind() {
    let (data, clock) = serial(&[true, true], 1e-6);
    let netlist = NetlistBuilder::new()
        .element("VS", source(highs(&data)), &["ser", "0"])
        .element("VC", source(highs(&clock)), &["clk", "0"])
        .element("VCC", dc(5.0), &["vcc", "0"])
        .element(
            "U1",
            K::Hc595,
            &[
                "ser", "clk", "clk", "vcc", "0", "qa", "qb", "qc", "qd", "qe", "qf", "qg", "qh",
                "next",
            ],
        )
        .element("RA", r(10e3), &["qa", "0"])
        .element("RB", r(10e3), &["qb", "0"])
        .build();
    let res = run(&netlist, 1e-6 + 3.0 * BIT);
    // After two clocks the latch holds what was there after one.
    assert!(at(&res, "qa", 6e-6) > 4.0);
    assert!(at(&res, "qb", 6e-6) < 1.0);
}

// ----- MAX7219 -----

const SEGMENTS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "dp"];

/// A MAX7219 sent `words`, one after another, each latched; every segment
/// has 100 ohms to ground.
fn max7219(words: &[u16], stop: f64) -> TransientResult {
    let mut data = Vec::new();
    let mut clock = Vec::new();
    let mut load = Vec::new();
    let mut t = 1e-6;
    for &word in words {
        let (d, c) = serial(&bits(word, 16), t);
        data.extend(d);
        clock.extend(c);
        t += 16.0 * BIT;
        load.push((t + 0.5e-6, t + 1.5e-6));
        t += 3e-6;
    }
    let mut nets = vec!["din", "load", "clk", "dout"];
    let digits = ["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7"];
    nets.extend(digits);
    nets.extend(SEGMENTS);
    let kind = K::Max7219 {
        segment_current: 0.040,
    };
    let mut b = NetlistBuilder::new()
        .element("VD", source(highs(&data)), &["din", "0"])
        .element("VL", source(highs(&load)), &["load", "0"])
        .element("VC", source(highs(&clock)), &["clk", "0"])
        .element("U1", kind, &nets);
    for s in SEGMENTS {
        b = b.element(&format!("R{s}"), r(100.0), &[s, "0"]);
    }
    for d in digits {
        b = b.element(&format!("R{d}"), r(10e3), &[d, "0"]);
    }
    run(&b.element("RO", r(10e3), &["dout", "0"]).build(), stop)
}

/// The segments lit while `digit` is selected, as letters, from the last
/// millisecond or so of a run.
fn shown(res: &TransientResult, digit: &str, from: f64) -> Option<String> {
    let low = res.voltage(digit).unwrap();
    let i =
        (1..res.times.len()).find(|&i| res.times[i] > from && low[i - 1] < 1.0 && low[i] < 1.0)?;
    Some(
        SEGMENTS
            .iter()
            .filter(|s| res.voltage(s).unwrap()[i] > 3.0)
            .copied()
            .collect(),
    )
}

#[test]
fn a_max7219_is_dark_until_woken() {
    // Digit 0 written, but still shut down.
    let res = max7219(&[0x01ff], 2e-3);
    assert!(
        SEGMENTS
            .iter()
            .all(|s| res.voltage(s).unwrap().iter().all(|v| *v < 0.5))
    );
    assert!(at(&res, "d0", 1.9e-3) > 4.0);
}

#[test]
fn a_max7219_scans_its_digits_with_decoded_and_raw_segments() {
    // Wake, scan two digits, full brightness, decode digit 0 only, then "5."
    // by number and "1" by its segments.
    let words = [0x0c01, 0x0b01, 0x0a0f, 0x0901, 0x0185, 0x0230];
    let res = max7219(&words, 2e-3);
    assert_eq!(shown(&res, "d0", 0.5e-3).unwrap(), "acdfgdp");
    assert_eq!(shown(&res, "d1", 0.5e-3).unwrap(), "bc");
    assert!(shown(&res, "d2", 0.5e-3).is_none(), "not scanned");
    // 40 mA into 100 ohms.
    let peak = res
        .voltage("b")
        .unwrap()
        .iter()
        .fold(0.0_f64, |a, &v| a.max(v));
    assert!((peak - 4.0).abs() < 0.05, "{peak}");
    // Each of the two is selected for nearly half the time.
    let low = res.voltage("d1").unwrap();
    let mut selected = 0.0;
    for i in 1..res.times.len() {
        if res.times[i] > 0.5e-3 && low[i] < 1.0 {
            selected += res.times[i] - res.times[i - 1];
        }
    }
    let share = selected / 1.5e-3;
    assert!((0.4..0.56).contains(&share), "{share}");
}

#[test]
fn a_max7219_passes_what_it_was_sent_on_to_the_next() {
    // A second word pushes the first out of DOUT.
    let res = max7219(&[0x8000, 0x0000], 80e-6);
    assert!(res.voltage("dout").unwrap().iter().any(|v| *v > 4.0));
}

// ----- ULN2003 -----

/// OUT1 and the current into IN1, with `input` volts on IN1 and `load` ohms
/// from OUT1 to 12 V.
fn uln(input: f64, load: f64) -> (f64, f64) {
    let netlist = NetlistBuilder::new()
        .element("VIN", dc(input), &["in", "0"])
        .element("V12", dc(12.0), &["v12", "0"])
        .element("RL", r(load), &["v12", "out"])
        .element(
            "U1",
            K::Uln2003,
            &[
                "in", "n2", "n3", "n4", "n5", "n6", "n7", "0", "v12", "o7", "o6", "o5", "o4", "o3",
                "o2", "out",
            ],
        )
        .build();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let op = operating_point(&circuit).unwrap();
    (
        op.voltage_by_name("out").unwrap(),
        -op.current("VIN").unwrap(),
    )
}

#[test]
fn a_uln2003_switches_its_load_to_ground() {
    // Data sheet: 0.9 V typical at 100 mA, 1.25 V at 350 mA.
    let (low, _) = uln(5.0, 110.0);
    assert!((0.75..1.1).contains(&low), "{low}");
    let (heavy, _) = uln(5.0, 30.0);
    assert!((1.05..1.6).contains(&heavy), "{heavy}");
    // 0.93 mA into the input at 3.85 V.
    let (_, input) = uln(3.85, 1e3);
    assert!((0.75e-3..1.1e-3).contains(&input), "{input}");
    let (off, _) = uln(0.0, 1e3);
    assert!(off > 11.9, "{off}");
}

// ----- 74HC4051 -----

/// The channels carrying 3 V from Z with `address` on S0 to S2 and `enable`
/// volts on /E.
fn mux(address: u8, enable: f64) -> Vec<u8> {
    let s = |bit: u8| dc(f64::from(address >> bit & 1) * 5.0);
    let channels = ["y0", "y1", "y2", "y3", "y4", "y5", "y6", "y7"];
    let mut nets = vec!["z", "s0", "s1", "s2", "e", "vcc", "0", "0"];
    nets.extend(channels);
    let kind = K::Hc4051 { r_on: 80.0 };
    let mut b = NetlistBuilder::new()
        .element("VCC", dc(5.0), &["vcc", "0"])
        .element("VZ", dc(3.0), &["z", "0"])
        .element("V0", s(0), &["s0", "0"])
        .element("V1", s(1), &["s1", "0"])
        .element("V2", s(2), &["s2", "0"])
        .element("VE", dc(enable), &["e", "0"])
        .element("U1", kind, &nets);
    for y in channels {
        b = b.element(&format!("R{y}"), r(10e3), &[y, "0"]);
    }
    let res = run(&b.build(), 1e-6);
    (0..8)
        .filter(|&k| at(&res, channels[usize::from(k)], 1e-6) > 2.9)
        .collect()
}

#[test]
fn a_74hc4051_joins_z_to_the_channel_its_address_names() {
    for address in [0, 3, 5, 7] {
        assert_eq!(mux(address, 0.0), [address]);
    }
    assert!(mux(5, 5.0).is_empty(), "disabled");
}
