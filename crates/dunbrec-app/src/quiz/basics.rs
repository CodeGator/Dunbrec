//! The first questions: Ohm's law, power, and reading the codes printed on parts.

use super::*;
use crate::calculators::color_name;

/// A battery with one resistor across it, or two in series if `pair`; the designators of the
/// resistors.
fn loop_circuit(s: &mut Schematic, volts: f64, first: f64, second: Option<f64>) -> Vec<String> {
    battery(s, volts);
    place(s, K::Ground, 2, 2, Rotation::R0);
    match second {
        None => {
            let a = place(s, r(first), 4, 0, Rotation::R90);
            wire(s, &[(0, -2), (4, -2)]);
            wire(s, &[(0, 2), (4, 2)]);
            vec![designator(s, a)]
        }
        Some(second) => {
            let a = place(s, r(first), 4, -2, Rotation::R0);
            let b = place(s, r(second), 8, 0, Rotation::R90);
            wire(s, &[(0, -2), (2, -2)]);
            wire(s, &[(6, -2), (8, -2)]);
            wire(s, &[(0, 2), (8, 2)]);
            vec![designator(s, a), designator(s, b)]
        }
    }
}

/// The current through a lone resistor.
pub(super) fn ohm_question(rng: &mut Rng) -> Question {
    let v = rng.pick(&[3.3, 5.0, 9.0, 12.0, 24.0]);
    let ohms_ = rng.pick(&[100.0, 220.0, 330.0, 470.0, 1e3, 2.2e3, 4.7e3, 10e3, 47e3]);
    let mut s = Schematic::new();
    let parts = loop_circuit(&mut s, v, ohms_, None);
    let d = &parts[0];
    let i = v / ohms_;
    Question {
        kind: Kind::OhmsLaw,
        prompt: format!("How much current flows through {d}?"),
        unit: "A",
        schematic: s,
        target: Target::Current(d.clone()),
        tolerance: 0.02,
        expected: i,
        working: vec![
            format!("The whole supply, {}, is across {d}.", volts(v)),
            format!(
                "Ohm's law: I = V ÷ R = {} ÷ {} = {}.",
                volts(v),
                ohms(ohms_),
                amps(i)
            ),
        ],
    }
}

/// The power in a resistor: alone, or the second of two in series.
pub(super) fn power_question(rng: &mut Rng) -> Question {
    let (v, r1, r2) = loop {
        let v: f64 = rng.pick(&[3.3, 5.0, 9.0, 12.0]);
        let r1 = rng.pick(&[100.0, 150.0, 220.0, 330.0, 470.0, 680.0, 1e3, 2.2e3]);
        let r2 = rng.pick(&[100.0, 220.0, 330.0, 470.0, 680.0, 1e3, 2.2e3, 4.7e3]);
        let pair = rng.pick(&[true, false]);
        let total = if pair { r1 + r2 } else { r1 };
        let on_it = if pair { r2 } else { r1 };
        let p = (v / total).powi(2) * on_it;
        if (0.004..=1.5).contains(&p) {
            break (v, r1, pair.then_some(r2));
        }
    };
    let mut s = Schematic::new();
    let parts = loop_circuit(&mut s, v, r1, r2);
    let d = parts[parts.len() - 1].clone();
    let on_it = r2.unwrap_or(r1);
    let total = r1 + r2.unwrap_or(0.0);
    let i = v / total;
    let p = i * i * on_it;
    let mut working = Vec::new();
    if let Some(r2) = r2 {
        working.push(format!(
            "The two resistors are in series, {} + {} = {}, so the current is {} ÷ {} = {}.",
            ohms(r1),
            ohms(r2),
            ohms(total),
            volts(v),
            ohms(total),
            amps(i)
        ));
    } else {
        working.push(format!(
            "The whole supply is across {d}, so the current is {} ÷ {} = {}.",
            volts(v),
            ohms(r1),
            amps(i)
        ));
    }
    working.push(format!(
        "Power = I² × R = {} squared × {} = {}.",
        amps(i),
        ohms(on_it),
        format_value(p, "W")
    ));
    working.push(if p > 0.25 {
        "That is more than the ¼ W a small resistor can take: it would overheat.".to_owned()
    } else {
        "That is within the ¼ W rating of a small resistor.".to_owned()
    });
    Question {
        kind: Kind::Power,
        prompt: format!("How much power does {d} dissipate?"),
        unit: "W",
        schematic: s,
        target: Target::Power {
            part: d,
            ohms: on_it,
        },
        tolerance: 0.02,
        expected: p,
        working,
    }
}

/// The index of a color in the picture's colors: 0 to 9, 10 gold, 11 silver.
fn multiplier_color(power: i32) -> usize {
    match power {
        -1 => 10,
        -2 => 11,
        p => p as usize,
    }
}

/// A resistor's bands, to be read.
pub(super) fn resistor_question(rng: &mut Rng) -> Question {
    let five = rng.pick(&[true, false]);
    let figures: &[u32] = if five {
        &[
            100, 110, 121, 133, 147, 162, 178, 196, 215, 237, 261, 287, 316, 348, 383, 422, 464,
            511, 562, 619, 681, 750, 825, 909, 953, 976,
        ]
    } else {
        &[10, 12, 15, 18, 22, 27, 33, 39, 47, 56, 68, 82]
    };
    let figure = rng.pick(figures);
    let power = rng.pick(&[-1, 0, 1, 2, 3, 4, 5]);
    // Gold, silver, brown or red at the end.
    let (tol_color, tol_text) = if five {
        rng.pick(&[(1, "±1 %"), (2, "±2 %")])
    } else {
        rng.pick(&[(10, "±5 %"), (11, "±10 %")])
    };
    let digit_count = if five { 3 } else { 2 };
    let digits: Vec<usize> = figure
        .to_string()
        .chars()
        .map(|c| c.to_digit(10).unwrap_or(0) as usize)
        .collect();
    debug_assert_eq!(digits.len(), digit_count);
    let value = f64::from(figure) * 10f64.powi(power);
    let mut bands = digits.clone();
    bands.push(multiplier_color(power));
    bands.push(tol_color);
    let names: Vec<String> = digits.iter().map(|d| color_name(*d)).collect();
    let spelt: Vec<String> = digits.iter().map(ToString::to_string).collect();
    let all: Vec<String> = bands.iter().map(|b| color_name(*b)).collect();
    let times = if power < 0 {
        "0.1".to_owned()
    } else {
        10u64.pow(power as u32).to_string()
    };
    Question {
        kind: Kind::ResistorBands,
        prompt: "What is this resistor's value?".into(),
        unit: "Ω",
        schematic: Schematic::new(),
        target: Target::Reading {
            value,
            picture: Picture::Resistor {
                bands: bands.clone(),
                has_tolerance: true,
            },
        },
        tolerance: 0.005,
        expected: value,
        working: vec![
            format!(
                "The bands are {}; the last one, {}, is the tolerance, set apart from the rest.",
                all.join(", "),
                all[all.len() - 1]
            ),
            format!(
                "The first {} bands are the digits: {} is {}, so the figure is {figure}.",
                digit_count,
                names.join(" and "),
                spelt.join(" and ")
            ),
            format!(
                "The next band, {}, is the multiplier, ×{times}: {figure} × {times} = {}.",
                all[digit_count],
                ohms(value)
            ),
            format!("{} means {tol_text}.", all[all.len() - 1]),
        ],
    }
}

/// A capacitor's printed code, to be read.
pub(super) fn capacitor_question(rng: &mut Rng) -> Question {
    let digits = rng.pick(&[
        "22", "47", "4R7", "101", "221", "331", "471", "102", "222", "472", "103", "223", "473",
        "104", "224", "474", "105", "225",
    ]);
    let letter = rng.pick(&["", "", "J", "K", "M"]);
    let code = format!("{digits}{letter}");
    let read = calc::read_cap_code(&code).expect("a good code");
    let value = read.farads;
    let mut working = vec![
        format!(
            "The figures are as printed: {digits}, which is {}.",
            read.working
        ),
        format!("In farads that is {}.", format_value(value, "F")),
    ];
    if let Some((letter, text)) = read.tolerance {
        working.push(format!(
            "The letter {letter} after the digits means {text}."
        ));
    }
    Question {
        kind: Kind::CapacitorCode,
        prompt: "What is this capacitor's value?".into(),
        unit: "F",
        schematic: Schematic::new(),
        target: Target::Reading {
            value,
            picture: Picture::Capacitor(code),
        },
        tolerance: 0.005,
        expected: value,
        working,
    }
}
