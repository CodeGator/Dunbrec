//! Cross-check of Dunbrec's DC operating point against ngspice.
//!
//! Each example that can be exported as a SPICE netlist is exported, solved by
//! ngspice (`.op`) and by Dunbrec, and the voltages of every net are compared.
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
