//! Cross-check of Dunbrec's results against ngspice: the DC operating point
//! (voltages and currents), small-signal (AC) responses and transients.
//!
//! Each example that can be exported as a SPICE netlist is exported, solved by
//! ngspice and by Dunbrec, and the two sets of results are compared.
//! ngspice is a development reference only: it is never shipped, and these
//! tests do nothing when it is not installed.
//!
//! Where ngspice is looked for: the `NGSPICE` environment variable (the
//! program itself, or the folder holding `ngspice_con`), then the `PATH`.

use crate::examples::examples;
use dunbrec_core::{Schematic, build_netlist};
use dunbrec_io::spice_export::export;
use dunbrec_sim::{Circuit, operating_point};
use std::path::PathBuf;
use std::process::Command;

/// ngspice's own default relative tolerance is 0.1 %; so is ours.
const RELATIVE: f64 = 1e-3;
/// Voltages this close are the same: ngspice's `vntol` is 1 µV.
const ABSOLUTE: f64 = 1e-6;

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "ngspice_con.exe"
    } else {
        "ngspice"
    }
}

fn find_ngspice() -> Option<PathBuf> {
    if let Some(given) = std::env::var_os("NGSPICE").map(PathBuf::from) {
        let inside = given.join(exe_name());
        return [given, inside].into_iter().find(|p| p.is_file());
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(exe_name()))
        .find(|p| p.is_file())
}

/// The voltage of every net ngspice reports for the netlist, by lower-case
/// name, from the table `.op` prints.
fn ngspice_voltages(
    program: &PathBuf,
    netlist: &str,
    tag: &str,
) -> Result<Vec<(String, f64)>, String> {
    let file =
        std::env::temp_dir().join(format!("dunbrec-ngspice-{}-{tag}.cir", std::process::id()));
    std::fs::write(&file, netlist).map_err(|e| e.to_string())?;
    let output = Command::new(program).arg("-b").arg(&file).output();
    let _ = std::fs::remove_file(&file);
    let output = output.map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut lines = text.lines();
    if !lines.any(|l| l.trim_start().starts_with("Node") && l.contains("Voltage")) {
        return Err(format!("no voltage table in ngspice's output:\n{text}"));
    }
    let mut out = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.starts_with("----") {
            continue;
        }
        if line.is_empty() {
            break;
        }
        let mut words = line.split_whitespace();
        if let (Some(name), Some(value), None) = (words.next(), words.next(), words.next())
            && let Ok(v) = value.parse::<f64>()
        {
            out.push((name.to_ascii_lowercase(), v));
        }
    }
    Ok(out)
}

/// How far Dunbrec and ngspice may differ for one circuit.
#[derive(Clone, Copy)]
struct Tolerance {
    relative: f64,
    absolute: f64,
}

const STANDARD: Tolerance = Tolerance {
    relative: RELATIVE,
    absolute: ABSOLUTE,
};

/// Circuits known to differ more, and why. Each entry is a finding, not a
/// loosened check: remove it when the cause is fixed.
fn tolerance_for(name: &str) -> Tolerance {
    match name {
        // Every source is 0 V here, so the regulator is off and its nodes
        // sit at leakage levels set by tiny differences in how the two
        // programs treat exponentials: a few millivolts, with nothing
        // meaningful in them. `regulator_at_12_volts` checks it powered.
        "Regulated power supply" => Tolerance {
            relative: STANDARD.relative,
            absolute: 0.02,
        },
        _ => STANDARD,
    }
}

fn agree(ours: f64, theirs: f64, tolerance: Tolerance) -> bool {
    (ours - theirs).abs() <= tolerance.absolute + tolerance.relative * ours.abs().max(theirs.abs())
}

/// Compare one schematic; the differences, as lines of text.
fn compare(program: &PathBuf, name: &str, s: &Schematic) -> Result<Vec<String>, String> {
    let netlist = export(s, name, &[".op".to_string()]).map_err(|e| format!("{e:?}"))?;
    let theirs = ngspice_voltages(program, &netlist, &name.replace(' ', "_"))?;
    let nl = build_netlist(s);
    let circuit = Circuit::from_netlist(&nl, &s.models).map_err(|e| format!("{e:?}"))?;
    let op = operating_point(&circuit).map_err(|e| format!("{e:?}"))?;
    // The names the exporter gave the nets, by node number.
    let spice_names = dunbrec_io::spice_export::net_names(&nl);
    let mut problems = Vec::new();
    let mut matched = 0;
    for (node, spice) in nl.nodes.iter().zip(&spice_names) {
        let (Some(v), Some((_, t))) = (
            op.voltage_by_name(&node.name),
            theirs.iter().find(|(n, _)| n.eq_ignore_ascii_case(spice)),
        ) else {
            continue;
        };
        matched += 1;
        if !agree(v, *t, tolerance_for(name)) {
            problems.push(format!(
                "{name}: {}: Dunbrec {v:.6}, ngspice {t:.6}",
                node.name
            ));
        }
    }
    if matched == 0 {
        problems.push(format!("{name}: no net names in common"));
    }
    Ok(problems)
}

/// Add `kind` at `x` with a net label on each pin, in pin order.
fn part(s: &mut Schematic, kind: dunbrec_core::ComponentKind, x: i32, labels: &[&str]) {
    let id = s.add_component(kind, dunbrec_core::Point::new(x, 0));
    let pins: Vec<_> = s
        .component(id)
        .unwrap()
        .pin_positions()
        .map(|(_, p)| p)
        .collect();
    for (label, at) in labels.iter().zip(pins) {
        s.add_label(*label, at);
    }
}

/// A 7805 fed 12 V DC into 50 Ω, so it is really regulating.
fn regulator_at_12_volts() -> Schematic {
    use dunbrec_core::{ComponentKind as K, Point, Waveform};
    let mut s = Schematic::new();
    let source = K::VoltageSource {
        waveform: Waveform::Dc(12.0),
    };
    part(&mut s, source, 0, &["VIN", "GND"]);
    part(&mut s, K::Lm7805, 10, &["VIN", "GND", "VOUT"]);
    part(
        &mut s,
        K::Resistor { resistance: 50.0 },
        20,
        &["VOUT", "GND"],
    );
    s.add_component(K::Ground, Point::new(30, 30));
    s.add_label("GND", Point::new(30, 30));
    s
}

/// An LM358 on a single 5 V supply, amplifying 0.2 V by 11 into 10 kΩ.
fn lm358_on_5_volts() -> Schematic {
    use dunbrec_core::{ComponentKind as K, Point, Waveform};
    let mut s = Schematic::new();
    let source = |volts| K::VoltageSource {
        waveform: Waveform::Dc(volts),
    };
    let r = |ohms| K::Resistor { resistance: ohms };
    let amplifier = K::OpAmp {
        part: "LM358".into(),
    };
    part(&mut s, source(5.0), 0, &["VCC", "GND"]);
    part(&mut s, source(0.2), 10, &["VIN", "GND"]);
    part(&mut s, amplifier, 20, &["VIN", "INV", "VCC", "GND", "VOUT"]);
    part(&mut s, r(10e3), 30, &["VOUT", "INV"]);
    part(&mut s, r(1e3), 40, &["INV", "GND"]);
    part(&mut s, r(10e3), 50, &["VOUT", "GND"]);
    s.add_component(K::Ground, Point::new(60, 60));
    s.add_label("GND", Point::new(60, 60));
    s
}

#[test]
fn lm358_matches_ngspice() {
    let Some(program) = find_ngspice() else {
        eprintln!("ngspice not found (set NGSPICE): skipping");
        return;
    };
    let problems = compare(&program, "LM358 on 5 V", &lm358_on_5_volts()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
}

/// A battery and a split supply plugged into connectors, each into loads,
/// and a 7915 off the negative side.
fn connectors_and_a_negative_regulator() -> Schematic {
    use dunbrec_core::{ComponentKind as K, ConnectorForm, Plug, Point, RegulatorPart};
    let mut s = Schematic::new();
    let battery = K::Connector {
        form: ConnectorForm::Battery,
        plug: Plug::Supply {
            volts: 9.0,
            ohms: 2.0,
            rating: 0.5,
        },
    };
    let split = K::Connector {
        form: ConnectorForm::Terminal3,
        plug: Plug::Split {
            volts: 18.0,
            ohms: 0.1,
            rating: 1.0,
        },
    };
    let regulator = K::Regulator {
        part: RegulatorPart::Lm7915,
    };
    let r = |resistance| K::Resistor { resistance };
    part(&mut s, battery, 0, &["VBAT", "GND"]);
    part(&mut s, r(100.0), 10, &["VBAT", "GND"]);
    part(&mut s, split, 20, &["VPOS", "GND", "VNEG"]);
    part(&mut s, r(1e3), 30, &["VPOS", "GND"]);
    part(&mut s, regulator, 40, &["GND", "VNEG", "VOUT"]);
    part(&mut s, r(150.0), 55, &["VOUT", "GND"]);
    s.add_component(K::Ground, Point::new(70, 30));
    s.add_label("GND", Point::new(70, 30));
    s
}

#[test]
fn connectors_match_ngspice() {
    let Some(program) = find_ngspice() else {
        eprintln!("ngspice not found (set NGSPICE): skipping");
        return;
    };
    let s = connectors_and_a_negative_regulator();
    let problems = compare(&program, "connectors", &s).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn regulator_at_12_volts_matches_ngspice() {
    let Some(program) = find_ngspice() else {
        eprintln!("ngspice not found (set NGSPICE): skipping");
        return;
    };
    let problems = compare(&program, "7805 at 12 V", &regulator_at_12_volts()).unwrap();
    assert!(
        problems.is_empty(),
        "
{}",
        problems.join(
            "
"
        )
    );
}

#[test]
fn examples_match_ngspice() {
    let Some(program) = find_ngspice() else {
        eprintln!("ngspice not found (set NGSPICE): skipping");
        return;
    };
    let mut problems = Vec::new();
    let mut skipped = Vec::new();
    let mut compared = 0;
    for ex in examples() {
        let s = (ex.build)();
        match compare(&program, ex.name, &s) {
            Ok(p) => {
                compared += 1;
                problems.extend(p);
            }
            Err(e) => skipped.push(format!("{}: {}", ex.name, e.lines().next().unwrap_or(""))),
        }
    }
    eprintln!(
        "compared {compared} examples; skipped:\n  {}",
        skipped.join("\n  ")
    );
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
#[ignore = "prints a netlist and both solutions for one example"]
fn show_example() {
    let name = std::env::var("EXAMPLE").unwrap();
    let program = find_ngspice().unwrap();
    let ex = examples().iter().find(|e| e.name == name).unwrap();
    let s = (ex.build)();
    let netlist = export(&s, ex.name, &[".op".to_string()]).unwrap();
    println!("{netlist}");
    println!(
        "ngspice: {:?}",
        ngspice_voltages(&program, &netlist, "show")
    );
    let nl = build_netlist(&s);
    let circuit = Circuit::from_netlist(&nl, &s.models).unwrap();
    let op = operating_point(&circuit).unwrap();
    println!("dunbrec: {:?}", op.voltages().collect::<Vec<_>>());
}

// ---------------------------------------------------------------------------
// Transient analysis

/// The largest RMS difference, as a share of a net's peak-to-peak swing.
const TRANSIENT_RELATIVE: f64 = 5e-3;
/// A net that swings less than this (V) is compared against this instead, so
/// a flat net's rounding noise does not count as a difference.
const SWING_FLOOR: f64 = 1e-3;
/// Samples of the common time grid both results are resampled onto.
const GRID_POINTS: usize = 2000;
/// Most time steps either program is asked to take.
const MAX_STEPS: f64 = 200_000.0;

/// The longest time to simulate and the largest step for a schematic, from
/// the sources in it: five periods of the slowest signal, 200 steps to each
/// period of the fastest (100 for a radio carrier), and a hundred to each edge
/// of a pulse. A circuit can switch within a small part of an edge, and
/// where ngspice's points are further apart than that, the straight line
/// between them is a poor stand-in for the switching (this showed up as a
/// 3 % difference on a CMOS inverter that was not there).
fn timing(s: &Schematic) -> (f64, f64) {
    use dunbrec_core::{ComponentKind as K, Waveform};
    // (slowest, fastest) frequency in the circuit, and whether a carrier.
    let mut slow = f64::INFINITY;
    let mut fast = 0.0f64;
    let mut carrier = false;
    let mut edge = f64::INFINITY;
    for c in &s.components {
        match &c.kind {
            K::VoltageSource {
                waveform: Waveform::Sine { frequency, .. },
            } if *frequency > 0.0 => {
                slow = slow.min(*frequency);
                fast = fast.max(*frequency);
            }
            K::VoltageSource {
                waveform:
                    Waveform::Pulse {
                        period, rise, fall, ..
                    },
            } if *period > 0.0 => {
                slow = slow.min(1.0 / period);
                fast = fast.max(1.0 / period);
                for e in [rise, fall] {
                    if *e > 0.0 {
                        edge = edge.min(*e);
                    }
                }
            }
            K::Antenna { stations } => {
                for st in stations {
                    slow = slow.min(st.tone);
                    fast = fast.max(st.frequency);
                    carrier = true;
                }
            }
            _ => {}
        }
    }
    if !slow.is_finite() || fast <= 0.0 {
        // Nothing changes: a short run, which should stay flat.
        return (1e-3, 1e-5);
    }
    let per_period = if carrier { 100.0 } else { 200.0 };
    let mut stop = 5.0 / slow;
    let step = (1.0 / (fast * per_period)).min(edge / 100.0);
    if stop / step > MAX_STEPS {
        stop = step * MAX_STEPS;
    }
    (stop, step)
}

/// What ngspice's `.tran` gave: the time of each row, and each net's
/// voltage, by lower-case net name.
fn ngspice_transient(
    program: &PathBuf,
    netlist_text: &str,
    nets: &[String],
    tag: &str,
) -> Result<(Vec<f64>, Vec<Vec<f64>>), String> {
    let dir = std::env::temp_dir();
    let stem = format!("dunbrec-ngspice-{}-{tag}", std::process::id());
    let (cir, out) = (format!("{stem}.cir"), format!("{stem}.out"));
    std::fs::write(dir.join(&cir), netlist_text).map_err(|e| e.to_string())?;
    let run = Command::new(program)
        .current_dir(&dir)
        .args(["-b", &cir])
        .output();
    let data = std::fs::read_to_string(dir.join(&out));
    let _ = std::fs::remove_file(dir.join(&cir));
    let _ = std::fs::remove_file(dir.join(&out));
    let run = run.map_err(|e| e.to_string())?;
    let data = data.map_err(|_| {
        format!(
            "ngspice wrote no results:\n{}",
            String::from_utf8_lossy(&run.stdout)
                .lines()
                .filter(|l| l.contains("rror") || l.contains("arning"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    })?;
    // Rows of (time, value) pairs, one pair for each net asked for.
    let mut times = Vec::new();
    let mut values = vec![Vec::new(); nets.len()];
    for line in data.lines() {
        let numbers: Vec<f64> = line
            .split_whitespace()
            .filter_map(|w| w.parse().ok())
            .collect();
        if numbers.len() != 2 * nets.len() {
            continue;
        }
        times.push(numbers[0]);
        for (k, series) in values.iter_mut().enumerate() {
            series.push(numbers[2 * k + 1]);
        }
    }
    if times.len() < 2 {
        return Err("ngspice gave no time points".into());
    }
    Ok((times, values))
}

/// Linear interpolation of a series at time `t`.
fn interpolate(times: &[f64], values: &[f64], t: f64) -> f64 {
    let i = times.partition_point(|&s| s < t);
    if i == 0 {
        return values[0];
    }
    if i >= times.len() {
        return values[values.len() - 1];
    }
    let (t0, t1) = (times[i - 1], times[i]);
    let a = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
    values[i - 1] + a * (values[i] - values[i - 1])
}

/// Compare the two programs' time-domain results for one schematic. One line
/// of text for each net that differs by more than `limit`; the largest
/// difference seen and the largest swing of any net, for the report (a swing
/// near zero would mean nothing was really compared).
fn compare_transient(
    program: &PathBuf,
    name: &str,
    s: &Schematic,
    limit: f64,
) -> Result<(Vec<String>, f64, f64), String> {
    use dunbrec_sim::{TransientOptions, transient};
    let (stop, step) = timing(s);
    let tag = format!("{}-tran", name.replace(' ', "_"));
    let nl = build_netlist(s);
    // `.tran` with a largest step, and the results written to a file.
    let spice_names = dunbrec_io::spice_export::net_names(&nl);
    let nets: Vec<(usize, &String)> = spice_names
        .iter()
        .enumerate()
        .filter(|(i, _)| !dunbrec_core::NodeId(*i).is_ground())
        .collect();
    let columns: Vec<String> = nets.iter().map(|(_, n)| format!("v({n})")).collect();
    let out = format!("dunbrec-ngspice-{}-{tag}.out", std::process::id());
    let directives = vec![
        format!(".tran {step:e} {stop:e} 0 {step:e}"),
        ".control".to_string(),
        "run".to_string(),
        format!("wrdata {out} {}", columns.join(" ")),
        ".endc".to_string(),
    ];
    let text = export(s, name, &directives).map_err(|e| format!("{e:?}"))?;
    let names: Vec<String> = nets.iter().map(|(_, n)| (*n).clone()).collect();
    let (times, theirs) = ngspice_transient(program, &text, &names, &tag)?;

    let circuit = Circuit::from_netlist(&nl, &s.models).map_err(|e| format!("{e:?}"))?;
    let options = TransientOptions::new(stop).with_max_step(step);
    let ours = transient(circuit, options).map_err(|e| format!("{e:?}"))?;

    // Both onto one grid, up to the shorter run.
    let end = stop
        .min(*times.last().unwrap())
        .min(*ours.times.last().unwrap());
    let grid: Vec<f64> = (0..=GRID_POINTS)
        .map(|k| end * k as f64 / GRID_POINTS as f64)
        .collect();
    let mut problems = Vec::new();
    let mut worst = 0.0f64;
    let mut biggest_swing = 0.0f64;
    let mut compared = 0;
    for ((index, _), series) in nets.iter().zip(&theirs) {
        let Some(mine) = ours.voltage(&nl.nodes[*index].name) else {
            continue;
        };
        compared += 1;
        let a: Vec<f64> = grid.iter().map(|&t| ours.at(mine, t)).collect();
        let b: Vec<f64> = grid
            .iter()
            .map(|&t| interpolate(&times, series, t))
            .collect();
        let swing =
            b.iter().cloned().fold(f64::MIN, f64::max) - b.iter().cloned().fold(f64::MAX, f64::min);
        let rms =
            (a.iter().zip(&b).map(|(x, y)| (x - y).powi(2)).sum::<f64>() / a.len() as f64).sqrt();
        let share = rms / swing.max(SWING_FLOOR);
        worst = worst.max(share);
        biggest_swing = biggest_swing.max(swing);
        if share > limit {
            problems.push(format!(
                "{name}: {}: RMS difference {:.2} % of {:.4} V swing",
                nl.nodes[*index].name,
                100.0 * share,
                swing
            ));
        }
    }
    if compared == 0 {
        problems.push(format!("{name}: no net names in common"));
    }
    Ok((problems, worst, biggest_swing))
}

/// Examples whose sources are all steady would show nothing in time, so each
/// is also run with one source replaced by a changing one: (example, the
/// source's designator, what it does instead).
fn driven_variants() -> Vec<(String, Schematic)> {
    use dunbrec_core::{ComponentKind as K, Waveform};
    let cases = [
        // The coil's 5 V switching on and off, a few times, at about the
        // speed the relay moves.
        (
            "Relay driver",
            "V1",
            Waveform::Pulse {
                v1: 0.0,
                v2: 5.0,
                delay: 0.0,
                rise: 1e-4,
                fall: 1e-4,
                width: 20e-3,
                period: 40e-3,
            },
        ),
        // The input swinging between the supplies.
        (
            "CMOS inverter",
            "V2",
            Waveform::Pulse {
                v1: 0.0,
                v2: 5.0,
                delay: 0.0,
                rise: 1e-5,
                fall: 1e-5,
                width: 0.5e-3,
                period: 1e-3,
            },
        ),
        // 12 V with 4 V swings on it: into and out of the zener's knee.
        (
            "Zener regulator",
            "V1",
            Waveform::Sine {
                offset: 12.0,
                amplitude: 4.0,
                frequency: 1e3,
                delay: 0.0,
                damping: 0.0,
                phase: 0.0,
            },
        ),
    ];
    let mut out = Vec::new();
    for (example, designator, waveform) in cases {
        let mut s = (examples().iter().find(|e| e.name == example).unwrap().build)();
        let source = s
            .components
            .iter_mut()
            .find(|c| c.designator == designator)
            .unwrap_or_else(|| panic!("{example} has no {designator}"));
        source.kind = K::VoltageSource { waveform };
        out.push((format!("{example} (driven)"), s));
    }
    out
}

#[test]
#[ignore = "slow: runs every example through both programs; needs ngspice"]
fn transients_match_ngspice() {
    let Some(program) = find_ngspice() else {
        eprintln!("ngspice not found (set NGSPICE): skipping");
        return;
    };
    let mut problems = Vec::new();
    let mut skipped = Vec::new();
    let mut cases: Vec<(String, Schematic)> = examples()
        .iter()
        .map(|ex| (ex.name.to_string(), (ex.build)()))
        .collect();
    cases.extend(driven_variants());
    for (name, s) in &cases {
        match compare_transient(&program, name, s, TRANSIENT_RELATIVE) {
            Ok((p, worst, swing)) => {
                eprintln!(
                    "{:<32} worst net {:.3} %  (largest swing {:.3} V)",
                    name,
                    100.0 * worst,
                    swing
                );
                problems.extend(p);
            }
            Err(e) => skipped.push(format!("{name}: {}", e.lines().next().unwrap_or(""))),
        }
    }
    eprintln!("skipped:\n  {}", skipped.join("\n  "));
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

// ---------------------------------------------------------------------------
// Currents at the DC operating point

/// Currents this close are the same (A): well above ngspice's `abstol` of
/// 1 pA and the leakage across a junction, well below anything of interest.
const CURRENT_ABSOLUTE: f64 = 1e-9;

/// What the exporter calls the element of the part `designator`, in lower
/// case: it starts with SPICE's letter for it.
fn spice_element(letter: char, designator: &str) -> String {
    let d: String = designator
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '_' || c == '.' => c.to_ascii_lowercase(),
            _ => '_',
        })
        .collect();
    if d.starts_with(letter) {
        d
    } else {
        format!("{letter}{d}")
    }
}

/// ngspice's own tolerance is loose enough that a current read from a steep
/// junction is still 0.3 % out, so it is asked to settle further.
const SETTLE: &str = "option reltol=1e-6";

/// For each current Dunbrec lists for `element` that ngspice can give too:
/// Dunbrec's name for it, and the ngspice vectors that add up to it. Nothing
/// for capacitors (no current at DC) and for chips, which are subcircuits.
fn current_vectors(element: &dunbrec_core::Element) -> Vec<(String, Vec<String>)> {
    use dunbrec_core::ComponentKind as K;
    let d = element.designator.as_str();
    let one = |vector: String| vec![(d.to_string(), vec![vector])];
    let resistor = |suffix: &str| format!("@{}{suffix}[i]", spice_element('r', d));
    let diode = |suffix: &str| format!("@{}{suffix}[id]", spice_element('d', d));
    match &element.kind {
        K::Resistor { .. } | K::Switch { .. } | K::Speaker { .. } => one(resistor("")),
        K::Potentiometer { .. } => one(resistor("_a")),
        K::MultiSwitch { .. } => one(resistor("_1")),
        // The coil's wire, and the losses beside it.
        K::Relay { .. } => vec![(d.to_string(), vec![resistor(""), resistor("_loss")])],
        K::Inductor { .. } => one(format!("{}#branch", spice_element('l', d))),
        K::VoltageSource { .. } => one(format!("{}#branch", spice_element('v', d))),
        K::CurrentSource { .. } | K::Microphone { .. } => {
            one(format!("@{}[current]", spice_element('i', d)))
        }
        K::Transformer { .. } => {
            let first = element.kind.windings()[0].name.to_ascii_lowercase();
            one(format!("l{}_{first}#branch", d.to_ascii_lowercase()))
        }
        K::Diode { .. } | K::Led { .. } => one(diode("")),
        K::Bjt { .. } => one(format!("@{}[ic]", spice_element('q', d))),
        K::Mosfet { .. } => one(format!("@{}[id]", spice_element('m', d))),
        kind => {
            let segments = kind.led_segments().map_or(0, |s| s.1.len());
            (0..segments)
                .map(|i| {
                    let segment = kind.segment_name(i);
                    (
                        dunbrec_sim::lamp_name(d, segment),
                        vec![diode(&format!("_{}", segment.to_ascii_lowercase()))],
                    )
                })
                .collect()
        }
    }
}

/// The currents compared and the differences found for one schematic.
fn compare_currents(
    program: &PathBuf,
    name: &str,
    s: &Schematic,
) -> Result<(usize, Vec<String>), String> {
    let nl = build_netlist(s);
    let wanted: Vec<(String, Vec<String>)> = nl.elements.iter().flat_map(current_vectors).collect();
    let mut directives = vec![
        ".control".to_string(),
        "set numdgt=12".to_string(),
        SETTLE.to_string(),
        "op".to_string(),
    ];
    directives.extend(
        wanted
            .iter()
            .flat_map(|(_, vectors)| vectors)
            .map(|v| format!("print {v}")),
    );
    directives.push(".endc".to_string());
    let netlist = export(s, name, &directives).map_err(|e| format!("{e:?}"))?;
    let tag = format!("{}-current", name.replace(' ', "_"));
    let file =
        std::env::temp_dir().join(format!("dunbrec-ngspice-{}-{tag}.cir", std::process::id()));
    std::fs::write(&file, &netlist).map_err(|e| e.to_string())?;
    let output = Command::new(program).arg("-b").arg(&file).output();
    let _ = std::fs::remove_file(&file);
    let text = String::from_utf8_lossy(&output.map_err(|e| e.to_string())?.stdout).into_owned();
    // Lines of the form `@r1[i] = 1.0e-03`.
    let theirs = |vector: &str| {
        text.lines().find_map(|line| {
            let (left, right) = line.split_once('=')?;
            (left.trim().eq_ignore_ascii_case(vector)).then(|| right.trim().parse::<f64>().ok())?
        })
    };
    let circuit = Circuit::from_netlist(&nl, &s.models).map_err(|e| format!("{e:?}"))?;
    let op = operating_point(&circuit).map_err(|e| format!("{e:?}"))?;
    let tolerance = Tolerance {
        relative: RELATIVE,
        absolute: CURRENT_ABSOLUTE,
    };
    let mut problems = Vec::new();
    let mut compared = 0;
    for (ours_name, vectors) in &wanted {
        let ours = op
            .current(ours_name)
            .ok_or_else(|| format!("Dunbrec lists no current for {ours_name}"))?;
        let Some(parts) = vectors
            .iter()
            .map(|v| theirs(v))
            .collect::<Option<Vec<_>>>()
        else {
            problems.push(format!("{name}: {ours_name}: ngspice gave no {vectors:?}"));
            continue;
        };
        let reversed = nl.elements.iter().any(|e| {
            e.designator == *ours_name
                && matches!(
                    e.kind,
                    dunbrec_core::ComponentKind::Mosfet {
                        polarity: dunbrec_core::Polarity::P,
                        ..
                    }
                )
        });
        // ngspice gives a P-channel MOSFET's current the other way round.
        let their: f64 = parts.iter().sum::<f64>() * if reversed { -1.0 } else { 1.0 };
        compared += 1;
        if !agree(ours, their, tolerance) {
            problems.push(format!(
                "{name}: I({ours_name}): Dunbrec {ours:.6e}, ngspice {their:.6e}"
            ));
        }
    }
    Ok((compared, problems))
}

/// Every example that can be exported, the powered 7805 and the LM358.
fn exportable() -> Vec<(String, Schematic)> {
    let mut cases: Vec<(String, Schematic)> = examples()
        .iter()
        .map(|ex| (ex.name.to_string(), (ex.build)()))
        .filter(|(name, s)| export(s, name, &[]).is_ok())
        .collect();
    cases.push(("7805 at 12 V".to_string(), regulator_at_12_volts()));
    cases.push(("LM358 on 5 V".to_string(), lm358_on_5_volts()));
    cases
}

#[test]
fn currents_match_ngspice() {
    let Some(program) = find_ngspice() else {
        eprintln!("ngspice not found (set NGSPICE): skipping");
        return;
    };
    let mut problems = Vec::new();
    for (name, s) in exportable() {
        let (compared, found) = compare_currents(&program, &name, &s).unwrap();
        eprintln!("{name:<32} {compared} currents, {} differ", found.len());
        problems.extend(found);
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

// ---------------------------------------------------------------------------
// AC analysis

/// Gains this close are the same, in volts for each volt (or amp) put in: a
/// millionth is 120 dB down.
const AC_ABSOLUTE: f64 = 1e-6;
/// The largest difference, as a share of the larger of the two responses.
const AC_RELATIVE: f64 = 2e-3;
const AC_FROM: f64 = 1.0;
const AC_TO: f64 = 1e7;
const AC_PER_DECADE: usize = 10;

/// The worst difference between the two programs' responses to the source
/// `source`, over every net and frequency: as a share of the response, with
/// where it was. `None` if no net responds at all.
fn compare_ac(
    program: &PathBuf,
    name: &str,
    s: &Schematic,
    source: &str,
) -> Result<Option<(f64, String)>, String> {
    use dunbrec_sim::{ac_analysis, log_frequencies};
    let nl = build_netlist(s);
    let spice_names = dunbrec_io::spice_export::net_names(&nl);
    let nets: Vec<(usize, &String)> = spice_names
        .iter()
        .enumerate()
        .filter(|(i, _)| !dunbrec_core::NodeId(*i).is_ground())
        .collect();
    let columns: Vec<String> = nets.iter().map(|(_, n)| format!("v({n})")).collect();
    let tag = format!("{}-{source}-ac", name.replace(' ', "_"));
    let out = format!("dunbrec-ngspice-{}-{tag}.out", std::process::id());
    let directives = vec![
        ".control".to_string(),
        "set numdgt=12".to_string(),
        SETTLE.to_string(),
        format!("ac dec {AC_PER_DECADE} {AC_FROM:e} {AC_TO:e}"),
        format!("wrdata {out} {}", columns.join(" ")),
        ".endc".to_string(),
    ];
    let netlist = export(s, name, &directives).map_err(|e| format!("{e:?}"))?;
    // Drive the one source: `AC 1` at the end of its line.
    let element = nl
        .elements
        .iter()
        .find(|e| e.designator == source)
        .ok_or_else(|| format!("no {source}"))?;
    let letter = match element.kind {
        dunbrec_core::ComponentKind::VoltageSource { .. } => 'v',
        _ => 'i',
    };
    let wanted = spice_element(letter, source);
    let netlist: String = netlist
        .lines()
        .map(|line| {
            let first = line.split_whitespace().next().unwrap_or("");
            if first.eq_ignore_ascii_case(&wanted) {
                format!("{line} AC 1\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect();

    let dir = std::env::temp_dir();
    let cir = format!("dunbrec-ngspice-{}-{tag}.cir", std::process::id());
    std::fs::write(dir.join(&cir), netlist).map_err(|e| e.to_string())?;
    let run = Command::new(program)
        .current_dir(&dir)
        .args(["-b", &cir])
        .output();
    let data = std::fs::read_to_string(dir.join(&out));
    let _ = std::fs::remove_file(dir.join(&cir));
    let _ = std::fs::remove_file(dir.join(&out));
    run.map_err(|e| e.to_string())?;
    let data = data.map_err(|e| format!("ngspice wrote no results: {e}"))?;
    // Rows of (frequency, real, imaginary), three for each net asked for.
    let rows: Vec<Vec<f64>> = data
        .lines()
        .map(|line| {
            line.split_whitespace()
                .filter_map(|w| w.parse().ok())
                .collect::<Vec<f64>>()
        })
        .filter(|row| row.len() == 3 * nets.len())
        .collect();

    let frequencies = log_frequencies(AC_FROM, AC_TO, AC_PER_DECADE);
    if rows.len() != frequencies.len() {
        return Err(format!(
            "ngspice gave {} frequencies, not {}",
            rows.len(),
            frequencies.len()
        ));
    }
    let ours = ac_analysis(&nl, &s.models, source, &frequencies).map_err(|e| e.to_string())?;
    let mut worst: Option<(f64, String)> = None;
    for (column, (index, _)) in nets.iter().enumerate() {
        let Some(node) = ours.node(&nl.nodes[*index].name) else {
            continue;
        };
        for ((row, a), f) in rows.iter().zip(ours.response(node)).zip(&frequencies) {
            if (row[3 * column] / f - 1.0).abs() > 1e-6 {
                return Err(format!("frequencies differ: {} and {f}", row[3 * column]));
            }
            let (re, im) = (row[3 * column + 1], row[3 * column + 2]);
            let size = a.norm().max(re.hypot(im));
            if size <= AC_ABSOLUTE {
                continue;
            }
            let apart = (a.re - re).hypot(a.im - im);
            let share = (apart - AC_ABSOLUTE).max(0.0) / size;
            if worst.as_ref().is_none_or(|(w, _)| share > *w) {
                let at = format!(
                    "{} at {f:.4e} Hz: Dunbrec {:.6e}, ngspice {:.6e}",
                    nl.nodes[*index].name,
                    a.norm(),
                    re.hypot(im)
                );
                worst = Some((share, at));
            }
        }
    }
    Ok(worst)
}

#[test]
fn ac_responses_match_ngspice() {
    use dunbrec_core::ComponentKind as K;
    let Some(program) = find_ngspice() else {
        eprintln!("ngspice not found (set NGSPICE): skipping");
        return;
    };
    let mut problems = Vec::new();
    let mut responding = 0;
    for (name, s) in exportable() {
        let sources: Vec<String> = build_netlist(&s)
            .elements
            .iter()
            .filter(|e| matches!(e.kind, K::VoltageSource { .. } | K::CurrentSource { .. }))
            .map(|e| e.designator.clone())
            .collect();
        for source in sources {
            match compare_ac(&program, &name, &s, &source) {
                Ok(Some((share, at))) => {
                    responding += 1;
                    eprintln!("{name:<32} {source}: worst {:.4} % ({at})", 100.0 * share);
                    if share > AC_RELATIVE {
                        problems.push(format!("{name} from {source}: {at}"));
                    }
                }
                Ok(None) => eprintln!("{name:<32} {source}: no net responds"),
                Err(e) => problems.push(format!("{name} from {source}: {e}")),
            }
        }
    }
    assert!(responding > 10, "only {responding} comparisons");
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

// ---------------------------------------------------------------------------
// Netlists from elsewhere

/// A MOSFET amplifier as someone else might write it: `size` after the
/// model's name on the MOSFET, `model` among the model's parameters, and the
/// line `options`. The capacitances are per metre of width, as SPICE has them.
fn foreign_amplifier(size: &str, model: &str, options: &str) -> String {
    format!(
        "foreign amplifier\n\
         V1 vdd 0 DC 5\n\
         V2 in 0 DC 2\n\
         RG in g 10k\n\
         RD vdd d 1k\n\
         M1 d g 0 0 MN {size}\n\
         .model MN NMOS(VTO=1 KP=2m CGSO=2e-7 CGDO=1e-7 CBD=5p {model})\n\
         {options}\n"
    )
}

/// However such a netlist states a MOSFET's size, or leaves it out, what
/// Dunbrec imports behaves as ngspice has the netlist itself.
#[test]
fn imported_mosfet_sizes_match_ngspice() {
    use dunbrec_sim::{ac_analysis, log_frequencies};
    let Some(program) = find_ngspice() else {
        eprintln!("ngspice not found (set NGSPICE): skipping");
        return;
    };
    let frequencies = log_frequencies(AC_FROM, AC_TO, AC_PER_DECADE);
    for (tag, size, model, options) in [
        ("both", "W=100u L=10u", "", ""),
        ("neither", "", "", ""),
        ("width", "W=100u", "", ""),
        ("length", "L=10u", "", ""),
        ("model", "", "W=100u L=10u", ""),
        ("options", "", "", ".options defw=100u defl=10u"),
    ] {
        let text = foreign_amplifier(size, model, options);

        // ngspice, on the netlist as written.
        let out = format!("dunbrec-ngspice-{}-{tag}.out", std::process::id());
        let cir = format!("dunbrec-ngspice-{}-{tag}.cir", std::process::id());
        let dir = std::env::temp_dir();
        let deck = format!(
            "{}.control\n\
             set numdgt=12\n\
             {SETTLE}\n\
             op\n\
             print v(d)\n\
             ac dec {AC_PER_DECADE} {AC_FROM:e} {AC_TO:e}\n\
             wrdata {out} v(d)\n\
             .endc\n\
             .end\n",
            text.replace("V2 in 0 DC 2", "V2 in 0 DC 2 AC 1")
        );
        std::fs::write(dir.join(&cir), deck).unwrap();
        let run = Command::new(&program)
            .current_dir(&dir)
            .args(["-b", &cir])
            .output()
            .unwrap();
        let data = std::fs::read_to_string(dir.join(&out)).unwrap();
        let _ = std::fs::remove_file(dir.join(&cir));
        let _ = std::fs::remove_file(dir.join(&out));
        let their_dc: f64 = String::from_utf8_lossy(&run.stdout)
            .lines()
            .find_map(|l| l.strip_prefix("v(d) = ")?.trim().parse().ok())
            .expect("v(d)");
        let their_ac: Vec<(f64, f64)> = data
            .lines()
            .filter_map(|l| {
                let n: Vec<f64> = l
                    .split_whitespace()
                    .filter_map(|w| w.parse().ok())
                    .collect();
                (n.len() == 3).then(|| (n[1], n[2]))
            })
            .collect();
        assert_eq!(their_ac.len(), frequencies.len());

        // Dunbrec, on what it imports.
        let s = dunbrec_io::spice::import(&text).unwrap().to_schematic();
        let nl = build_netlist(&s);
        let circuit = Circuit::from_netlist(&nl, &s.models).unwrap();
        let drain = nl
            .nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("d"))
            .expect("net d");
        let name = &nl.nodes[drain].name;
        let our_dc = operating_point(&circuit)
            .unwrap()
            .voltage_by_name(name)
            .unwrap();
        let ac = ac_analysis(&nl, &s.models, "V2", &frequencies).unwrap();
        let ours = ac.response(ac.node(name).unwrap());

        assert!(
            agree(our_dc, their_dc, STANDARD),
            "{tag}: v(d) Dunbrec {our_dc}, ngspice {their_dc}"
        );
        for ((a, &(re, im)), f) in ours.iter().zip(&their_ac).zip(&frequencies) {
            let apart = (a.re - re).hypot(a.im - im);
            let size = a.norm().max(re.hypot(im));
            assert!(
                apart <= AC_ABSOLUTE + AC_RELATIVE * size,
                "{tag} at {f:.4e} Hz: Dunbrec {a}, ngspice {re}{im:+}i"
            );
        }
    }
}
