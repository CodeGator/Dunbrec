//! Questions about diodes, transistors and op-amps.

use dunbrec_core::Polarity;

use super::*;
use crate::examples::supply;

/// An NPN transistor.
fn npn() -> K {
    K::Bjt {
        polarity: Polarity::N,
        model: "2N3904".into(),
    }
}

/// A DC source `volts` at (x, y): + above, - below.
fn dc_source(s: &mut Schematic, volts: f64, x: i32, y: i32) -> String {
    let id = place(
        s,
        K::VoltageSource {
            waveform: Waveform::Dc(volts),
        },
        x,
        y,
        Rotation::R0,
    );
    designator(s, id)
}

/// A transistor biased by a divider, with a resistor in its collector and another in its emitter:
/// the voltage at the emitter or the collector, or the collector current.
pub(super) fn bias_question(rng: &mut Rng) -> Question {
    let (vcc, r1, r2, re, rc, ve) = loop {
        let vcc = rng.pick(&[9.0, 12.0]);
        let (r1, r2) = rng.pick(&[
            (47e3, 10e3),
            (33e3, 10e3),
            (22e3, 10e3),
            (22e3, 4.7e3),
            (10e3, 4.7e3),
        ]);
        let re = rng.pick(&[470.0, 1e3, 2.2e3]);
        let rc = rng.pick(&[1e3, 2.2e3, 4.7e3]);
        let ve = vcc * r2 / (r1 + r2) - 0.7;
        // Well away from cut-off, and from saturation.
        if ve >= 0.8 && vcc - ve / re * rc >= ve + 1.5 {
            break (vcc, r1, r2, re, rc, ve);
        }
    };
    let mut s = Schematic::new();
    battery(&mut s, vcc);
    wire(&mut s, &[(0, -2), (0, -10), (10, -10)]);
    wire(&mut s, &[(0, 2), (0, 10), (10, 10)]);
    place(&mut s, K::Ground, 2, 10, Rotation::R0);
    let a = place(&mut s, r(r1), 4, -8, Rotation::R90);
    let b = place(&mut s, r(r2), 4, 4, Rotation::R90);
    wire(&mut s, &[(4, -6), (4, 2)]);
    wire(&mut s, &[(4, 6), (4, 10)]);
    wire(&mut s, &[(4, 0), (6, 0)]);
    place(&mut s, npn(), 8, 0, Rotation::R0);
    let c = place(&mut s, r(rc), 10, -8, Rotation::R90);
    wire(&mut s, &[(10, -6), (10, -2)]);
    s.add_label("VC", Point::new(10, -4));
    let e = place(&mut s, r(re), 10, 6, Rotation::R90);
    wire(&mut s, &[(10, 2), (10, 4)]);
    wire(&mut s, &[(10, 8), (10, 10)]);
    s.add_label("VE", Point::new(10, 3));
    let (da, db, dc, de) = (
        designator(&s, a),
        designator(&s, b),
        designator(&s, c),
        designator(&s, e),
    );
    let vb = vcc * r2 / (r1 + r2);
    let ie = ve / re;
    let vc = vcc - ie * rc;
    let mut working = vec![
        format!(
            "The divider sets the base: {} × {} ÷ ({} + {}) = {}.",
            volts(vcc),
            ohms(r2),
            ohms(r1),
            ohms(r2),
            volts(vb)
        ),
        format!(
            "The emitter sits one diode drop below the base: {} − 0.7 V = {}.",
            volts(vb),
            volts(ve)
        ),
        format!(
            "The emitter current is {} ÷ {} = {}, and the collector carries almost the same.",
            volts(ve),
            ohms(re),
            amps(ie)
        ),
    ];
    let (prompt, target, unit, expected) = match rng.pick(&[0, 1, 2]) {
        0 => (
            "What is the voltage at VE?".to_owned(),
            Target::Voltage("VE"),
            "V",
            ve,
        ),
        1 => (
            format!("How much current flows through {dc}?"),
            Target::Current(dc),
            "A",
            ie,
        ),
        _ => {
            working.push(format!(
                "{dc} drops {} × {} = {}, which leaves {} at the collector.",
                amps(ie),
                ohms(rc),
                volts(ie * rc),
                volts(vc)
            ));
            (
                "What is the voltage at VC?".to_owned(),
                Target::Voltage("VC"),
                "V",
                vc,
            )
        }
    };
    let _ = (da, db, de);
    Question {
        kind: Kind::TransistorBias,
        prompt: format!(
            "The base-emitter drop is 0.7 V and the base takes almost no current. {prompt}"
        ),
        unit,
        schematic: s,
        target,
        tolerance: 0.1,
        expected,
        working,
    }
}

/// A transistor switching a load on, hard: the current in the load, or into the base.
pub(super) fn switch_question(rng: &mut Rng) -> Question {
    let (vcc, vin, rc, rb) = loop {
        let vcc = rng.pick(&[5.0, 9.0, 12.0]);
        let vin = rng.pick(&[3.3, 5.0]);
        let rc = rng.pick(&[470.0, 680.0, 1e3, 1.5e3, 2.2e3]);
        let ic = (vcc - 0.2) / rc;
        // About six times the current needed to turn it fully on.
        let rb = calc::e24_nearest((vin - 0.7) / (ic / 6.0));
        let ib = (vin - 0.7) / rb;
        if ic / ib <= 10.0 && rb >= 100.0 {
            break (vcc, vin, rc, rb);
        }
    };
    let mut s = Schematic::new();
    let source = battery_at(&mut s, -12, vcc);
    wire(&mut s, &[(-12, -2), (-12, -10), (8, -10)]);
    wire(&mut s, &[(-12, 2), (-12, 10), (8, 10)]);
    place(&mut s, K::Ground, -8, 10, Rotation::R0);
    dc_source(&mut s, vin, -4, 4);
    wire(&mut s, &[(-4, 2), (-4, 0), (-2, 0)]);
    wire(&mut s, &[(-4, 6), (-4, 10)]);
    let b = place(&mut s, r(rb), 0, 0, Rotation::R0);
    wire(&mut s, &[(2, 0), (4, 0)]);
    place(&mut s, npn(), 6, 0, Rotation::R0);
    let c = place(&mut s, r(rc), 8, -6, Rotation::R90);
    wire(&mut s, &[(8, -8), (8, -10)]);
    wire(&mut s, &[(8, -4), (8, -2)]);
    wire(&mut s, &[(8, 2), (8, 10)]);
    s.add_label("VC", Point::new(8, -3));
    let _ = source;
    let (db, dc) = (designator(&s, b), designator(&s, c));
    let ic = (vcc - 0.2) / rc;
    let ib = (vin - 0.7) / rb;
    if rng.pick(&[true, false]) {
        Question {
            kind: Kind::TransistorSwitch,
            prompt: format!(
                "The transistor is switched fully on, and drops about 0.2 V from collector to emitter. How much current flows through {dc}?"
            ),
            unit: "A",
            schematic: s,
            target: Target::Current(dc.clone()),
            tolerance: 0.1,
            expected: ic,
            working: vec![
                format!(
                    "Fully on, the transistor is nearly a closed switch, so {dc} has almost all of the supply: {} − 0.2 V = {}.",
                    volts(vcc),
                    volts(vcc - 0.2)
                ),
                format!(
                    "Ohm's law: {} ÷ {} = {}.",
                    volts(vcc - 0.2),
                    ohms(rc),
                    amps(ic)
                ),
                format!(
                    "The base is given {}, about {} times less than that, which is plenty to hold it on.",
                    amps(ib),
                    (ic / ib).round()
                ),
            ],
        }
    } else {
        Question {
            kind: Kind::TransistorSwitch,
            prompt: format!(
                "The base-emitter drop is 0.7 V. How much current flows through {db}, into the base?"
            ),
            unit: "A",
            schematic: s,
            target: Target::Current(db.clone()),
            tolerance: 0.1,
            expected: ib,
            working: vec![
                format!(
                    "The base-emitter junction is a diode, so {db} has what is left of the input: {} − 0.7 V = {}.",
                    volts(vin),
                    volts(vin - 0.7)
                ),
                format!(
                    "Ohm's law: {} ÷ {} = {}.",
                    volts(vin - 0.7),
                    ohms(rb),
                    amps(ib)
                ),
            ],
        }
    }
}

/// One or two diodes in series with a load: the voltage the load gets.
pub(super) fn diode_question(rng: &mut Rng) -> Question {
    let vin = rng.pick(&[5.0, 6.0, 9.0, 12.0]);
    let load = rng.pick(&[220.0, 330.0, 470.0, 680.0, 1e3, 2.2e3]);
    let count = rng.pick(&[1, 2]);
    let mut s = Schematic::new();
    battery(&mut s, vin);
    wire(&mut s, &[(0, -2), (2, -2)]);
    let mut x = 4;
    for _ in 0..count {
        place(
            &mut s,
            K::Diode {
                model: "1N4148".into(),
            },
            x,
            -2,
            Rotation::R0,
        );
        x += 4;
    }
    // The wires between the diodes, and on to the load.
    for k in 1..=count {
        let from = 2 + 4 * k;
        wire(
            &mut s,
            &[(from, -2), (from + if k == count { 2 } else { 0 }, -2)],
        );
    }
    let end = 2 + 4 * count + 2;
    place(&mut s, r(load), end, 0, Rotation::R90);
    wire(&mut s, &[(0, 2), (end, 2)]);
    place(&mut s, K::Ground, 4, 2, Rotation::R0);
    s.add_label("VOUT", Point::new(end - 1, -2));
    let drop = 0.7 * f64::from(count);
    let out = vin - drop;
    let each = if count == 1 {
        "The diode"
    } else {
        "Each diode"
    };
    Question {
        kind: Kind::DiodeDrop,
        prompt: "Each diode drops about 0.7 V. What is the voltage at VOUT?".to_string(),
        unit: "V",
        schematic: s,
        target: Target::Voltage("VOUT"),
        tolerance: 0.06,
        expected: out,
        working: vec![
            format!(
                "{each} takes about 0.7 V of the supply, {} in all.",
                volts(drop)
            ),
            format!(
                "The load gets what is left: {} − {} = {}.",
                volts(vin),
                volts(drop),
                volts(out)
            ),
        ],
    }
}

/// An op-amp with its feedback: the output for a small DC input.
pub(super) fn opamp_question(rng: &mut Rng, inverting: bool) -> Question {
    let (vin, rin, rf) = loop {
        let vin = rng.pick(&[0.2, 0.3, 0.5, 1.0]);
        let rin = rng.pick(&[1e3, 2.2e3, 4.7e3, 10e3]);
        let rf = rng.pick(&[2.2e3, 4.7e3, 10e3, 22e3, 47e3, 100e3]);
        let gain = if inverting { rf / rin } else { 1.0 + rf / rin };
        if (1.5..=40.0).contains(&gain) && vin * gain <= 8.0 {
            break (vin, rin, rf);
        }
    };
    let mut s = Schematic::new();
    place(
        &mut s,
        K::OpAmp {
            part: "uA741".into(),
        },
        0,
        0,
        Rotation::R0,
    );
    // Supplies by name, on short stubs at the op-amp's V+ and V-.
    wire(&mut s, &[(0, -3), (0, -4)]);
    wire(&mut s, &[(0, 3), (0, 4)]);
    s.add_label("+12V", Point::new(0, -4));
    s.add_label("-12V", Point::new(0, 4));
    supply(&mut s, 12, 12.0, false, "+12V");
    supply(&mut s, 19, 12.0, true, "-12V");
    // The load, and the output.
    place(&mut s, r(10e3), 6, 3, Rotation::R90);
    place(&mut s, K::Ground, 6, 6, Rotation::R0);
    wire(&mut s, &[(3, 0), (6, 0), (6, 1)]);
    wire(&mut s, &[(6, 5), (6, 6)]);
    s.add_label("VOUT", Point::new(4, 0));
    let (ra, rb);
    if inverting {
        dc_source(&mut s, vin, -12, 1);
        place(&mut s, K::Ground, -12, 4, Rotation::R0);
        ra = place(&mut s, r(rin), -7, -1, Rotation::R0);
        rb = place(&mut s, r(rf), 0, -6, Rotation::R0);
        place(&mut s, K::Ground, -3, 2, Rotation::R0);
        wire(&mut s, &[(-12, -1), (-9, -1)]);
        wire(&mut s, &[(-12, 3), (-12, 4)]);
        wire(&mut s, &[(-5, -1), (-3, -1)]);
        wire(&mut s, &[(-3, 1), (-3, 2)]);
        wire(&mut s, &[(-4, -1), (-4, -6), (-2, -6)]);
        wire(&mut s, &[(2, -6), (5, -6), (5, 0)]);
        s.add_label("VIN", Point::new(-10, -1));
    } else {
        // The input to + from below; the resistor to ground hangs from the - input's wire out
        // at the left, clear of it.
        dc_source(&mut s, vin, -8, 3);
        place(&mut s, K::Ground, -8, 6, Rotation::R0);
        wire(&mut s, &[(-8, 5), (-8, 6)]);
        wire(&mut s, &[(-8, 1), (-3, 1)]);
        ra = place(&mut s, r(rin), -12, 1, Rotation::R90);
        rb = place(&mut s, r(rf), 0, -6, Rotation::R0);
        wire(&mut s, &[(-12, -1), (-3, -1)]);
        wire(&mut s, &[(-12, 3), (-12, 4)]);
        place(&mut s, K::Ground, -12, 4, Rotation::R0);
        wire(&mut s, &[(-4, -1), (-4, -6), (-2, -6)]);
        wire(&mut s, &[(2, -6), (5, -6), (5, 0)]);
        s.add_label("VIN", Point::new(-6, 1));
    }
    let (da, db) = (designator(&s, ra), designator(&s, rb));
    if inverting {
        let gain = rf / rin;
        Question {
            kind: Kind::InvertingAmp,
            prompt: "The op-amp is ideal enough that its two inputs sit at the same voltage. What is the voltage at VOUT?".into(),
            unit: "V",
            schematic: s,
            target: Target::Voltage("VOUT"),
            tolerance: 0.03,
            expected: -vin * gain,
            working: vec![
                format!(
                    "The + input is at ground, so the − input is too. {da} then carries {} ÷ {} = {} from the input.",
                    volts(vin),
                    ohms(rin),
                    amps(vin / rin)
                ),
                format!(
                    "That current has nowhere to go but through {db}, which drops {} × {} = {}, so the output is that far below ground.",
                    amps(vin / rin),
                    ohms(rf),
                    volts(vin * gain)
                ),
                format!(
                    "In short, the gain is −{db} ÷ {da} = −{}, and the output is {}.",
                    ohms(rf).replace(" Ω", "") + " ÷ " + &ohms(rin),
                    volts(-vin * gain)
                ),
            ],
        }
    } else {
        let gain = 1.0 + rf / rin;
        Question {
            kind: Kind::NonInvertingAmp,
            prompt: "The op-amp is ideal enough that its two inputs sit at the same voltage. What is the voltage at VOUT?".into(),
            unit: "V",
            schematic: s,
            target: Target::Voltage("VOUT"),
            tolerance: 0.03,
            expected: vin * gain,
            working: vec![
                format!(
                    "The − input follows the + input, so it is at {}, and {da} to ground carries {} ÷ {} = {}.",
                    volts(vin),
                    volts(vin),
                    ohms(rin),
                    amps(vin / rin)
                ),
                format!(
                    "The same current flows through {db}, which drops {} × {} = {}, on top of the {} already there.",
                    amps(vin / rin),
                    ohms(rf),
                    volts(vin * rf / rin),
                    volts(vin)
                ),
                format!(
                    "In short, the gain is 1 + {db} ÷ {da} = {}, and the output is {}.",
                    format!("{:.3}", gain).trim_end_matches('0').trim_end_matches('.'),
                    volts(vin * gain)
                ),
            ],
        }
    }
}
