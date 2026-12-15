//! SPICE netlist export, readable by ngspice and other SPICE simulators.
//!
//! Dunbrec parts with no direct SPICE element are converted:
//! * a potentiometer becomes two resistors meeting at the wiper;
//! * a switch becomes a resistor of its present on/off resistance;
//! * a relay becomes the resistances and inductance of its coil, and its
//!   contacts resistors as at rest: they do not move;
//! * an antenna becomes sine sources for the carrier and sidebands of each
//!   station, with the resistance and capacitance of its wire;
//! * a variable capacitor becomes a capacitor as it is set;
//! * a transformer becomes an inductor for each winding, with a resistor in
//!   series for its wire, and `K` lines coupling them;
//! * a current-controlled source (F/H) gets a 0 V sensing source for its
//!   control port, which SPICE needs to measure the current.
//!
//! MOSFET `W`/`L` are written on the instance line, where SPICE expects
//! them: those of the Dunbrec model, or 1 where it has none.

use std::fmt::Write;

use dunbrec_core::{
    ComponentKind as K, LedColour, ModelKind, Netlist, NodeId, RelayForm, Schematic, Severity,
    Station, SwitchForm, Waveform, build_netlist, units::format_ratio,
};
use dunbrec_core::{ConnectorForm, OPTO_BETA, Plug, opto_models};
use thiserror::Error;

/// Smallest resistance of a potentiometer segment (matches the simulator).
const POT_MIN_SEGMENT: f64 = 1e-3;

#[derive(Debug, Clone, PartialEq, Error)]
pub enum ExportError {
    #[error("the schematic has problems that must be fixed before exporting: {0:?}")]
    Netlist(Vec<String>),
    #[error(
        "logic parts, microcontrollers, 555 timers and comparators cannot be written as a \
         plain SPICE netlist: {}",
        .0.join(", ")
    )]
    Digital(Vec<String>),
}

/// Free text for a title or a comment: one line, whatever it holds.
fn one_line(text: &str) -> String {
    text.replace(char::is_control, " ")
}

/// A SPICE-safe identifier.
fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Element name starting with the SPICE type letter.
fn element_name(letter: char, designator: &str) -> String {
    let d = sanitize(designator);
    if d.to_ascii_uppercase().starts_with(letter) {
        d
    } else {
        format!("{letter}{d}")
    }
}

/// Shortest exact representation, which SPICE reads back unchanged.
fn num(v: f64) -> String {
    format!("{v:e}")
}

fn waveform(w: &Waveform) -> String {
    match w {
        Waveform::Dc(v) => format!("DC {}", num(*v)),
        Waveform::Sine {
            offset,
            amplitude,
            frequency,
            delay,
            damping,
            phase,
        } => format!(
            "SIN({} {} {} {} {} {})",
            num(*offset),
            num(*amplitude),
            num(*frequency),
            num(*delay),
            num(*damping),
            num(*phase)
        ),
        Waveform::Pulse {
            v1,
            v2,
            delay,
            rise,
            fall,
            width,
            period,
        } => format!(
            "PULSE({} {} {} {} {} {} {})",
            num(*v1),
            num(*v2),
            num(*delay),
            num(*rise),
            num(*fall),
            num(*width),
            num(*period)
        ),
        Waveform::Pwl(points) => {
            let pts: Vec<String> = points
                .iter()
                .map(|(t, v)| format!("{} {}", num(*t), num(*v)))
                .collect();
            format!("PWL({})", pts.join(" "))
        }
    }
}

/// The SPICE name of every net, by node number. SPICE ignores case and
/// cannot read the characters `sanitize` replaces, so two nets that come out
/// the same (`+15V` and `-15V`, say) get a number added to the later one:
/// otherwise they would be one net in the exported circuit.
pub fn net_names(netlist: &Netlist) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(netlist.nodes.len());
    for (i, node) in netlist.nodes.iter().enumerate() {
        let base = if NodeId(i).is_ground() {
            "0".to_string()
        } else {
            sanitize(&node.name)
        };
        let mut name = base.clone();
        let mut next = 2;
        while names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            name = format!("{base}_{next}");
            next += 1;
        }
        names.push(name);
    }
    names
}

/// `wanted`, or if the circuit has a net of that name (SPICE ignores case),
/// one like it that it has not.
fn unused_net(names: &[String], mut wanted: String) -> String {
    while names.iter().any(|n| n.eq_ignore_ascii_case(&wanted)) {
        wanted.push('_');
    }
    wanted
}

/// Export `schematic` as a SPICE netlist. `directives` (e.g. `.tran 1u 1m`)
/// are added before `.end`.
///
/// # Errors
///
/// If the schematic has problems that stop it being simulated, or holds parts
/// that plain SPICE cannot express.
pub fn export(
    schematic: &Schematic,
    title: &str,
    directives: &[String],
) -> Result<String, ExportError> {
    let netlist = build_netlist(schematic);
    let errors: Vec<String> = netlist
        .diagnostics
        .iter()
        .filter(|d| d.severity() == Severity::Error)
        .map(|d| format!("{d:?}"))
        .collect();
    if !errors.is_empty() {
        return Err(ExportError::Netlist(errors));
    }
    let digital: Vec<String> = netlist
        .elements
        .iter()
        .filter(|e| {
            e.kind.is_digital()
                || matches!(
                    e.kind,
                    K::Timer555 | K::Tlc555 | K::Lm393 | K::Cd4066 { .. } | K::Hc4051 { .. }
                )
        })
        .map(|e| e.designator.clone())
        .collect();
    if !digital.is_empty() {
        return Err(ExportError::Digital(digital));
    }
    Ok(write_netlist(&netlist, schematic, title, directives))
}

fn write_netlist(
    netlist: &Netlist,
    schematic: &Schematic,
    title: &str,
    directives: &[String],
) -> String {
    let names = net_names(netlist);
    let node = |n: NodeId| -> String {
        if n.is_ground() {
            "0".into()
        } else {
            names[n.0].clone()
        }
    };
    let mut out = String::new();
    let title = if title.is_empty() {
        "Dunbrec export"
    } else {
        title
    };
    let _ = writeln!(out, "{}", one_line(title));
    let _ = writeln!(out, "* Exported by Dunbrec {}", env!("CARGO_PKG_VERSION"));
    // Subcircuits the netlist uses, written once each after the elements.
    let mut subckts: Vec<String> = Vec::new();

    for e in &netlist.elements {
        let n: Vec<String> = e.nodes.iter().map(|&id| node(id)).collect();
        let d = &one_line(&e.designator);
        let line = match &e.kind {
            K::Ground | K::Junction => continue,
            // Rejected by `export` before writing.
            K::Gate { .. }
            | K::Inverter { .. }
            | K::DFlipFlop { .. }
            | K::Counter4 { .. }
            | K::Clock { .. }
            | K::LogicSwitch { .. }
            | K::LogicLed
            | K::Mcu { .. }
            | K::Timer555
            | K::Tlc555
            | K::Lm393
            | K::Cd4066 { .. }
            | K::Hc4051 { .. }
            | K::Hc595
            | K::LogicIc { .. }
            | K::Max7219 { .. } => continue,
            K::OpAmp { part } => match dunbrec_core::schematic::opamp_subckt(part) {
                Some((name, text)) => {
                    if !subckts.iter().any(|t| t == text) {
                        subckts.push(text.to_string());
                    }
                    format!("{} {} {name}", element_name('X', d), n.join(" "))
                }
                None => format!("* {d}: no SPICE model for op-amp '{}'", one_line(part)),
            },
            K::Electrolytic {
                capacitance,
                initial_voltage,
                ..
            } => {
                let ic = initial_voltage.map_or(String::new(), |v| format!(" IC={}", num(v)));
                format!(
                    "{} {} {} {}{ic}",
                    element_name('C', d),
                    n[0],
                    n[1],
                    num(*capacitance)
                )
            }
            &K::Connector { form, plug } => connector(d, &n, form, plug),
            K::Lm386
            | K::Lm7805
            | K::Lm317
            | K::Regulator { .. }
            | K::Uln2003
            | K::Scr
            | K::Triac
            | K::BridgeRectifier
            | K::Tl431 => {
                let (name, text) =
                    dunbrec_core::schematic::chip_subckt(&e.kind).expect("a chip with a model");
                if !subckts.iter().any(|t| t == text) {
                    subckts.push(text.to_string());
                }
                format!("{} {} {name}", element_name('X', d), n.join(" "))
            }
            K::Subcircuit(part) => {
                let mut text = part.spice.clone();
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                for m in part.models.iter() {
                    write_model(&mut text, m);
                }
                if !subckts.contains(&text) {
                    subckts.push(text);
                }
                format!(
                    "{} {} {}",
                    element_name('X', d),
                    n.join(" "),
                    sanitize(&part.name)
                )
            }
            K::Resistor { resistance } => {
                format!(
                    "{} {} {} {}",
                    element_name('R', d),
                    n[0],
                    n[1],
                    num(*resistance)
                )
            }
            K::Ldr { lux } => {
                let ohms = e.kind.sensor_resistance(0.0).unwrap_or_default();
                format!(
                    "* light-dependent resistor {d}, at {} lux
{} {} {} {}",
                    num(*lux),
                    element_name('R', d),
                    n[0],
                    n[1],
                    num(ohms)
                )
            }
            K::Lamp { .. } | K::Buzzer { .. } => {
                let ohms = e.kind.load_resistance().unwrap_or_default();
                format!(
                    "* {d}, a load of fixed resistance
{} {} {} {}",
                    element_name('R', d),
                    n[0],
                    n[1],
                    num(ohms)
                )
            }
            &K::DcMotor {
                resistance,
                inductance,
            } => {
                let inner = unused_net(&names, format!("{}_x", sanitize(d)));
                format!(
                    "* motor {d}, held still
{} {} {inner} {}
{} {inner} {} {}",
                    element_name('R', d),
                    n[0],
                    num(resistance),
                    element_name('L', d),
                    n[1],
                    num(inductance)
                )
            }
            &K::Fuse { rating, r_on } => format!(
                "* fuse {d}, {} A, as its resistance while whole
{} {} {} {}",
                num(rating),
                element_name('R', d),
                n[0],
                n[1],
                num(r_on)
            ),
            K::Thermistor { .. } => {
                let celsius = netlist.temperature.unwrap_or(27.0);
                let ohms = e.kind.sensor_resistance(celsius).unwrap_or_default();
                format!(
                    "* thermistor {d}, at {} degrees C
{} {} {} {}",
                    num(celsius),
                    element_name('R', d),
                    n[0],
                    n[1],
                    num(ohms)
                )
            }
            K::Capacitor {
                capacitance,
                initial_voltage,
            } => {
                let ic = initial_voltage.map_or(String::new(), |v| format!(" IC={}", num(v)));
                format!(
                    "{} {} {} {}{ic}",
                    element_name('C', d),
                    n[0],
                    n[1],
                    num(*capacitance)
                )
            }
            K::Inductor {
                inductance,
                initial_current,
                resistance,
            } => inductor(d, &n, &names, *inductance, *initial_current, *resistance),
            K::VariableCapacitor { .. } => {
                let now = e.kind.variable_capacitance().unwrap_or_default();
                format!(
                    "* variable capacitor {d}, as it is set\n{} {} {} {}",
                    element_name('C', d),
                    n[0],
                    n[1],
                    num(now)
                )
            }
            &K::Earphone { capacitance } => earphone(d, &n, capacitance),
            K::Antenna { stations } => antenna(d, &n, &names, stations),
            K::Transformer {
                ratio, coupling, ..
            } => transformer(d, &n, &names, &e.kind, *ratio, *coupling),
            &K::Relay {
                form,
                coil_resistance,
                coil_inductance,
                ..
            } => relay(d, &n, &names, form, coil_resistance, coil_inductance),
            // SPICE has no microphone: its current is written as a source,
            // which does not fall away when starved of voltage.
            K::Microphone {
                amplitude,
                frequency,
            } => format!(
                "* {d}: a microphone, written as the current it draws when powered\n{} {} {} SIN({} {} {})",
                element_name('I', d),
                n[0],
                n[1],
                num(dunbrec_core::MICROPHONE_CURRENT),
                num(*amplitude),
                num(*frequency)
            ),
            K::Speaker { impedance } => speaker(d, &n, &names, *impedance),
            K::VoltageSource { waveform: w } => {
                format!("{} {} {} {}", element_name('V', d), n[0], n[1], waveform(w))
            }
            K::CurrentSource { waveform: w } => {
                format!("{} {} {} {}", element_name('I', d), n[0], n[1], waveform(w))
            }
            K::Diode { model } => format!(
                "{} {} {} {}",
                element_name('D', d),
                n[0],
                n[1],
                sanitize(model)
            ),
            K::Led { colour } => format!(
                "{} {} {} {}",
                element_name('D', d),
                n[0],
                n[1],
                colour.model().name
            ),
            K::LedBar { .. } | K::SevenSegment { .. } | K::FourDigit { .. } | K::RgbLed { .. } => {
                display(d, &n, &e.kind)
            }
            K::Bjt { model, .. } => {
                format!(
                    "{} {} {} {} {}",
                    element_name('Q', d),
                    n[0],
                    n[1],
                    n[2],
                    sanitize(model)
                )
            }
            K::Mosfet { model, .. } => mosfet(d, &n, schematic, model),
            K::Jfet { model, .. } => format!(
                "{} {} {} {} {}",
                element_name('J', d),
                n[0],
                n[1],
                n[2],
                sanitize(model)
            ),
            &K::OptoCoupler { ratio } => opto(d, &n, &names, ratio),
            K::MultiSwitch {
                form,
                thrown,
                r_on,
                r_off,
            } => multi_switch(d, &n, *form, *thrown, *r_on, *r_off),
            K::Switch {
                closed,
                r_on,
                r_off,
                ..
            } => switch(d, &n, *closed, *r_on, *r_off),
            K::DipSwitch {
                ways,
                closed,
                r_on,
                r_off,
            } => dip_switch(d, &n, *ways, *closed, *r_on, *r_off),
            K::Potentiometer { resistance, wiper } => potentiometer(d, &n, *resistance, *wiper),
            K::Vcvs { gain } => format!(
                "{} {} {} {} {} {}",
                element_name('E', d),
                n[0],
                n[1],
                n[2],
                n[3],
                num(*gain)
            ),
            K::Vccs { transconductance } => format!(
                "{} {} {} {} {} {}",
                element_name('G', d),
                n[0],
                n[1],
                n[2],
                n[3],
                num(*transconductance)
            ),
            K::Cccs { gain }
            | K::Ccvs {
                transresistance: gain,
            } => current_controlled(d, &n, &e.kind, *gain),
        };
        let _ = writeln!(out, "{line}");
    }

    for text in subckts {
        out.push_str(&text);
    }

    write_models(&mut out, netlist, schematic);
    for d in directives {
        let _ = writeln!(out, "{d}");
    }
    out.push_str(".end\n");
    out
}

/// A `.model` line for each model of the schematic, and for each LED colour
/// in use.
fn write_models(out: &mut String, netlist: &Netlist, schematic: &Schematic) {
    // LEDs carry their own models: each colour in use is written once.
    let leds = LedColour::ALL
        .into_iter()
        .filter(|&c| {
            netlist.elements.iter().any(|e| {
                e.kind == K::Led { colour: c }
                    || e.kind.led_segments().is_some_and(|(_, segments)| {
                        (0..segments.len()).any(|k| e.kind.segment_colour(k) == Some(c))
                    })
            })
        })
        .map(LedColour::model);
    let mut leds: Vec<_> = leds.collect();
    // So do opto-couplers.
    if netlist
        .elements
        .iter()
        .any(|e| matches!(e.kind, K::OptoCoupler { .. }))
    {
        leds.extend(opto_models());
    }
    for m in schematic.models.iter().chain(&leds) {
        write_model(out, m);
    }
}

/// The `.model` line of `m`.
fn write_model(out: &mut String, m: &dunbrec_core::DeviceModel) {
    let params: Vec<String> = m
        .params
        .iter()
        .filter(|(k, _)| {
            !(matches!(m.kind, ModelKind::Nmos | ModelKind::Pmos) && (*k == "W" || *k == "L"))
        })
        .map(|(k, v)| format!("{}={}", sanitize(k), num(*v)))
        .collect();
    let _ = writeln!(
        out,
        ".model {} {}({})",
        sanitize(&m.name),
        m.kind.spice_name(),
        params.join(" ")
    );
}

/// An opto-coupler as its LED, a 0 V source that reads the LED's current, a
/// current of that many times as much into the phototransistor's base, and
/// the phototransistor.
fn opto(d: &str, n: &[String], names: &[String], ratio: f64) -> String {
    let name = sanitize(d);
    let [led, transistor] = opto_models();
    let after = unused_net(names, format!("{name}_a"));
    let base = unused_net(names, format!("{name}_b"));
    let [a, k, c, e] = [&n[0], &n[1], &n[2], &n[3]];
    format!(
        "* opto-coupler {d}, current transfer ratio {} %\n\
         V{name}_led {a} {after} DC 0\n\
         D{name} {after} {k} {}\n\
         F{name} {c} {base} V{name}_led {}\n\
         Q{name} {c} {base} {e} {}",
        ratio * 100.0,
        led.name,
        num(ratio / (OPTO_BETA + 1.0)),
        transistor.name
    )
}

/// A coil, after the resistance of its wire if it has any.
fn inductor(
    d: &str,
    n: &[String],
    names: &[String],
    inductance: f64,
    initial_current: Option<f64>,
    resistance: f64,
) -> String {
    let ic = initial_current.map_or(String::new(), |i| format!(" IC={}", num(i)));
    let name = element_name('L', d);
    let (mut text, mut from) = (String::new(), n[0].clone());
    if resistance > 0.0 {
        // The wire's resistance, then the coil.
        let inner = unused_net(names, format!("{}_x", sanitize(d)));
        let r = num(resistance);
        let _ = writeln!(text, "R{name}_wire {from} {inner} {r}");
        from = inner;
    }
    let _ = write!(text, "{name} {from} {} {}{ic}", n[1], num(inductance));
    text
}

/// A crystal earphone: a capacitor and its leak.
fn earphone(d: &str, n: &[String], capacitance: f64) -> String {
    let name = element_name('C', d);
    format!(
        "* crystal earphone {d}\n{name} {} {} {}\nR{}_leak {} {} {}",
        n[0],
        n[1],
        num(capacitance),
        sanitize(d),
        n[0],
        n[1],
        num(dunbrec_core::EARPHONE_LEAK)
    )
}

/// Each station is its carrier and two sidebands, as sources in series from
/// ground: what amplitude modulation is.
fn antenna(d: &str, n: &[String], names: &[String], stations: &[Station]) -> String {
    let name = sanitize(d);
    let mut text = format!("* antenna {d}: its stations as sine sources");
    let mut from = "0".to_string();
    let mut number = 0;
    for station in stations {
        let side = station.amplitude * station.depth / 2.0;
        for (amplitude, frequency, phase) in [
            (station.amplitude, station.frequency, 0.0),
            (side, station.frequency - station.tone, 90.0),
            (side, station.frequency + station.tone, -90.0),
        ] {
            number += 1;
            let to = unused_net(names, format!("{name}_{number}"));
            let _ = write!(
                text,
                "\nV{name}_{number} {to} {from} SIN(0 {} {} 0 0 {})",
                num(amplitude),
                num(frequency),
                num(phase)
            );
            from = to;
        }
    }
    let middle = unused_net(names, format!("{name}_x"));
    let r = num(dunbrec_core::ANTENNA_RESISTANCE);
    let c = num(dunbrec_core::ANTENNA_CAPACITANCE);
    let leak = num(dunbrec_core::ANTENNA_LEAK);
    let _ = write!(text, "\nR{name} {from} {middle} {r}");
    let _ = write!(text, "\nC{name} {middle} {} {c}", n[0]);
    let _ = write!(text, "\nR{name}_leak {} 0 {leak}", n[0]);
    text
}

/// A transformer: its coils, and how they are coupled.
fn transformer(
    d: &str,
    n: &[String],
    names: &[String],
    kind: &K,
    ratio: f64,
    coupling: f64,
) -> String {
    let name = sanitize(d);
    let mut text = format!("* transformer {d} ({})", format_ratio(ratio));
    let mut coils = Vec::new();
    for w in kind.windings() {
        let coil = format!("L{name}_{}", w.name);
        let (mut from, mut to) = (n[w.pins.0].clone(), n[w.pins.1].clone());
        if w.resistance > 0.0 {
            // A net between the wire's resistance and its coil.
            // The resistance is at the winding's outer end, so
            // that two halves meet at their tap, coil to coil.
            let inner = unused_net(names, format!("{name}_{}x", w.name));
            let outer = if w.name == "S2" { &mut to } else { &mut from };
            let end = std::mem::replace(outer, inner.clone());
            let r = num(w.resistance);
            let _ = write!(text, "\nR{name}_{} {end} {inner} {r}", w.name);
        }
        let l = num(w.inductance);
        let _ = write!(text, "\n{coil} {from} {to} {l}");
        coils.push(coil);
    }
    let mut pair = 0;
    for (i, a) in coils.iter().enumerate() {
        for b in &coils[i + 1..] {
            pair += 1;
            let number = match coils.len() {
                2 => String::new(),
                _ => format!("_{pair}"),
            };
            let _ = write!(text, "\nK{name}{number} {a} {b} {}", num(coupling));
        }
    }
    text
}

/// A relay: its coil, and its contacts at rest.
fn relay(
    d: &str,
    n: &[String],
    names: &[String],
    form: RelayForm,
    coil_resistance: f64,
    coil_inductance: f64,
) -> String {
    let inner = unused_net(names, format!("{}_x", sanitize(d)));
    let name = element_name('R', d);
    let (wire, loss) = dunbrec_core::relay_coil_resistances(coil_resistance);
    let mut text =
        format!("* relay {d}: its coil, and its contacts at rest (they do not move here)");
    let _ = write!(text, "\n{name} {} {inner} {}", n[0], num(wire));
    let coil = element_name('L', d);
    let _ = write!(text, "\n{coil} {inner} {} {}", n[1], num(coil_inductance));
    let _ = write!(text, "\n{name}_loss {} {} {}", n[0], n[1], num(loss));
    for (i, (a, b, when)) in form.contacts().enumerate() {
        let r = if when {
            dunbrec_core::RELAY_R_OFF
        } else {
            dunbrec_core::RELAY_R_ON
        };
        let _ = write!(text, "\n{name}_{} {} {} {}", i + 1, n[a], n[b], num(r));
    }
    text
}

/// A connector: what is plugged into it, if anything, as plain elements.
fn connector(d: &str, n: &[String], form: ConnectorForm, plug: Plug) -> String {
    let circuit = dunbrec_core::connector_circuit(form, plug);
    let node = |port: &str| {
        let i = circuit.ports.iter().position(|p| *p == port);
        i.map_or("0", |i| n[i].as_str())
    };
    let mut lines = vec![format!("* {d}: a connector")];
    for e in &circuit.elements {
        let name = format!(
            "{}_{}",
            element_name(e.name.chars().next().unwrap_or('R'), d),
            e.name
        );
        let value = match &e.kind {
            K::Resistor { resistance } => num(*resistance),
            K::CurrentSource {
                waveform: Waveform::Dc(amps),
            } => format!("DC {}", num(*amps)),
            _ => continue,
        };
        lines.push(format!(
            "{name} {} {} {value}",
            node(e.nodes[0]),
            node(e.nodes[1])
        ));
    }
    lines.join(
        "
",
    )
}

/// A loudspeaker, as its coil's resistance and inductance.
fn speaker(d: &str, n: &[String], names: &[String], impedance: f64) -> String {
    let inner = unused_net(names, format!("{}_x", sanitize(d)));
    format!(
        "{} {} {inner} {}\n{} {inner} {} {}",
        element_name('R', d),
        n[0],
        num(impedance),
        element_name('L', d),
        n[1],
        num(impedance * dunbrec_core::SPEAKER_COIL)
    )
}

/// A display, written as its LEDs, one diode each.
fn display(d: &str, n: &[String], kind: &K) -> String {
    let name = element_name('D', d);
    let segments = kind.led_segments().map_or(&[][..], |s| s.1);
    let lines: Vec<String> = segments
        .iter()
        .enumerate()
        .map(|(i, &(a, k))| {
            let segment = kind.segment_name(i);
            let model = kind
                .segment_colour(i)
                .map_or_else(String::new, |c| c.model().name);
            format!("{name}_{segment} {} {} {model}", n[a], n[k])
        })
        .collect();
    lines.join("\n")
}

/// A MOSFET, with its size and its body tied to its source. The size is
/// always written: Dunbrec takes one the model does not give to be 1, and
/// SPICE would take 100 µm, which all but removes `CGSO` and `CGDO`.
fn mosfet(d: &str, n: &[String], schematic: &Schematic, model: &str) -> String {
    let m = schematic.models.get(model);
    let [w, l] = ["W", "L"].map(|p| num(m.map_or(1.0, |m| m.get_or(p, 1.0))));
    // Body tied to source.
    format!(
        "{} {} {} {} {} {} W={w} L={l}",
        element_name('M', d),
        n[0],
        n[1],
        n[2],
        n[2],
        sanitize(model)
    )
}

/// A switch with more than one contact, as the resistance of each.
fn multi_switch(
    d: &str,
    n: &[String],
    form: SwitchForm,
    thrown: bool,
    r_on: f64,
    r_off: f64,
) -> String {
    let name = element_name('R', d);
    let mut text = format!(
        "* {} switch {d} ({})",
        form.name(),
        if thrown { "thrown" } else { "rest" }
    );
    for (i, &(a, b, when)) in form.contacts().iter().enumerate() {
        let r = if thrown == when { r_on } else { r_off };
        let _ = write!(text, "\n{name}_{} {} {} {}", i + 1, n[a], n[b], num(r));
    }
    text
}

/// A DIP switch, as the resistance each of its switches has now.
fn dip_switch(d: &str, n: &[String], ways: u8, closed: u8, r_on: f64, r_off: f64) -> String {
    let name = element_name('R', d);
    let ways = usize::from(ways);
    let mut text = format!("* DIP switch {d}");
    for k in 0..ways.min(n.len() / 2) {
        let r = if closed >> k & 1 == 1 { r_on } else { r_off };
        let _ = write!(
            text,
            "
{name}_{} {} {} {}",
            k + 1,
            n[k],
            n[ways + k],
            num(r)
        );
    }
    text
}

/// A switch, as the resistance it has now.
fn switch(d: &str, n: &[String], closed: bool, r_on: f64, r_off: f64) -> String {
    let (r, state) = if closed {
        (r_on, "closed")
    } else {
        (r_off, "open")
    };
    format!(
        "* switch {d} ({state})\n{} {} {} {}",
        element_name('R', d),
        n[0],
        n[1],
        num(r)
    )
}

/// A potentiometer, as its two halves.
fn potentiometer(d: &str, n: &[String], resistance: f64, wiper: f64) -> String {
    let r_aw = (resistance * wiper).max(POT_MIN_SEGMENT);
    let r_wb = (resistance * (1.0 - wiper)).max(POT_MIN_SEGMENT);
    let name = element_name('R', d);
    format!(
        "* potentiometer {d} at {:.0}%\n{name}_A {} {} {}\n{name}_B {} {} {}",
        wiper * 100.0,
        n[0],
        n[2],
        num(r_aw),
        n[2],
        n[1],
        num(r_wb)
    )
}

/// A current-controlled source, with the 0 V source that senses the current.
fn current_controlled(d: &str, n: &[String], kind: &K, gain: f64) -> String {
    let letter = if matches!(kind, K::Cccs { .. }) {
        'F'
    } else {
        'H'
    };
    let name = element_name(letter, d);
    let sense = format!("V{}_SENSE", sanitize(d));
    format!(
        "{sense} {} {} DC 0\n{name} {} {} {sense} {}",
        n[2],
        n[3],
        n[0],
        n[1],
        num(gain)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spice::import;
    use dunbrec_core::Point;

    #[test]
    fn leds_are_diodes_with_a_model_for_each_colour_used() {
        let mut s = lone_part(
            K::Led {
                colour: LedColour::Red,
            },
            &["a", "k"],
        );
        for (x, colour) in [(10, LedColour::Red), (30, LedColour::Blue)] {
            let at = Point::new(x, 0);
            s.add_component(K::Led { colour }, at);
            s.add_label("a", at + Point::new(-2, 0));
            s.add_label("k", at + Point::new(2, 0));
        }
        let text = export(&s, "leds", &[]).unwrap();
        assert!(text.contains("DLED1 0 k DUNBREC_LED_RED"), "{text}");
        assert_eq!(text.matches(".model DUNBREC_LED_RED D(").count(), 1);
        assert_eq!(text.matches(".model DUNBREC_LED_BLUE D(").count(), 1);
        assert!(!text.contains("DUNBREC_LED_GREEN"));
        // What is written can be read back, as diodes.
        let back = import(&text).unwrap();
        let diodes = back
            .parts
            .iter()
            .filter(|part| matches!(part.kind, K::Diode { .. }))
            .count();
        assert_eq!(diodes, 3);
    }

    #[test]
    fn a_bar_display_is_written_as_its_ten_leds() {
        let names: Vec<String> = (1..=10)
            .map(|n| format!("a{n}"))
            .chain((1..=10).map(|n| format!("k{n}")))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let colour = LedColour::Yellow;
        let text = export(&lone_part(K::LedBar { colour }, &names), "bar", &[]).unwrap();
        assert!(text.contains("DS1_1 0 k1 DUNBREC_LED_YELLOW"), "{text}");
        assert!(text.contains("DS1_10 a10 k10 DUNBREC_LED_YELLOW"), "{text}");
        assert_eq!(text.matches(".model DUNBREC_LED_YELLOW D(").count(), 1);
        assert_eq!(import(&text).unwrap().parts.len(), 10);
    }

    #[test]
    fn a_digit_is_written_with_its_common_pin_on_the_right_side_of_each_led() {
        use dunbrec_core::CommonPin;
        let names = ["a", "b", "c", "d", "e", "f", "g", "dp", "com"];
        let colour = LedColour::Red;
        let written = |common| {
            let kind = K::SevenSegment { colour, common };
            export(&lone_part(kind, &names), "digit", &[]).unwrap()
        };
        let text = written(CommonPin::Cathode);
        assert!(text.contains("DS1_b b com DUNBREC_LED_RED"), "{text}");
        assert!(text.contains("DS1_dp dp com DUNBREC_LED_RED"), "{text}");
        assert_eq!(import(&text).unwrap().parts.len(), 8);
        let text = written(CommonPin::Anode);
        assert!(text.contains("DS1_b com b DUNBREC_LED_RED"), "{text}");
    }

    #[test]
    fn an_rgb_led_is_written_as_a_red_a_green_and_a_blue_led() {
        use dunbrec_core::CommonPin;
        let names = ["r", "g", "b", "com"];
        let written =
            |common| export(&lone_part(K::RgbLed { common }, &names), "rgb", &[]).unwrap();
        let text = written(CommonPin::Cathode);
        assert!(text.contains("DLED1_R 0 com DUNBREC_LED_RED"), "{text}");
        assert!(text.contains("DLED1_G g com DUNBREC_LED_GREEN"), "{text}");
        assert!(text.contains("DLED1_B b com DUNBREC_LED_BLUE"), "{text}");
        for colour in ["RED", "GREEN", "BLUE"] {
            assert_eq!(
                text.matches(&format!(".model DUNBREC_LED_{colour} D("))
                    .count(),
                1
            );
        }
        assert_eq!(import(&text).unwrap().parts.len(), 3);
        let text = written(CommonPin::Anode);
        assert!(text.contains("DLED1_B com b DUNBREC_LED_BLUE"), "{text}");
    }

    #[test]
    fn a_dip_switch_is_written_as_a_resistance_for_each_switch() {
        let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let kind = K::DipSwitch {
            ways: 4,
            closed: 0b0010,
            r_on: 0.01,
            r_off: 1e9,
        };
        let text = export(&lone_part(kind, &names), "dip", &[]).unwrap();
        assert!(text.contains("RSW1_1 0 e 1e9"), "{text}");
        assert!(text.contains("RSW1_2 b f 1e-2"), "{text}");
        assert!(text.contains("RSW1_4 d h 1e9"), "{text}");
    }

    #[test]
    fn text_from_a_circuit_stays_on_its_own_line() {
        use dunbrec_core::{DeviceModel, SwitchForm};

        // A name that tries to start new lines of its own.
        let bad = |name: &str| format!("{name}\n.control\r.control");

        // Every part whose name or text is written outside an element line.
        let kinds = [
            K::Potentiometer {
                resistance: 1e3,
                wiper: 0.5,
            },
            K::Switch {
                closed: true,
                r_on: 1e-3,
                r_off: 1e9,
                momentary: false,
            },
            K::MultiSwitch {
                form: SwitchForm::Spdt,
                thrown: false,
                r_on: 1e-3,
                r_off: 1e9,
            },
            K::transformer(false),
            K::relay(dunbrec_core::RelayForm::Spdt, 5.0),
            K::Microphone {
                amplitude: 1e-4,
                frequency: 1e3,
            },
            K::OpAmp { part: bad("UA999") },
        ];
        let mut s = Schematic::new();
        for (number, kind) in kinds.into_iter().enumerate() {
            // Side by side, so that no two parts touch.
            let id = s.add_component(kind, Point::new(20 * number as i32, 0));
            s.component_mut(id).unwrap().designator = bad(&format!("P{number}"));
        }
        s.add_component(K::Ground, Point::new(0, 40));
        let mut model = DeviceModel::new("DX", ModelKind::Diode);
        model.set(&bad("IS"), 1.0);
        s.models.insert(model);

        let out = export(&s, &bad("title"), &[]).unwrap();

        // The test only counts if each of those places was really written.
        for place in [
            "potentiometer",
            "transformer",
            "switch",
            "microphone",
            "relay",
            "no SPICE model",
            ".model DX",
        ] {
            assert!(out.contains(place), "{place} is missing:\n{out}");
        }
        // SPICE ignores case, and either character may end a line.
        for line in out.split(['\r', '\n']) {
            assert!(
                !line.to_ascii_lowercase().starts_with(".control"),
                "a line got in:\n{out}"
            );
        }
    }

    /// A part with every pin on its own labelled net, plus a ground.
    fn lone_part(kind: K, names: &[&str]) -> Schematic {
        let mut s = Schematic::new();
        let id = s.add_component(kind, Point::new(0, 0));
        let pins: Vec<Point> = s
            .component(id)
            .unwrap()
            .pin_positions()
            .map(|(_, p)| p)
            .collect();
        for (name, p) in names.iter().zip(pins) {
            s.add_label(*name, p);
        }
        s.add_component(K::Ground, Point::new(20, 20));
        s.add_label(names[0], Point::new(20, 20));
        s
    }

    #[test]
    fn nets_whose_names_clash_in_spice_stay_apart() {
        // `+15V` and `-15V` both become `_15V`: they must not be one net.
        let s = lone_part(
            K::OpAmp {
                part: "uA741".into(),
            },
            &["gnd", "inv", "+15V", "-15V", "out"],
        );
        let text = export(&s, "supplies", &[]).unwrap();
        let line = text.lines().find(|l| l.starts_with("XU1")).unwrap();
        let nodes: Vec<&str> = line.split_whitespace().skip(1).take(5).collect();
        assert_eq!(nodes[2], "_15V", "{line}");
        assert_eq!(nodes[3], "_15V_2", "{line}");
    }

    #[test]
    fn opamps_export_as_subcircuits() {
        let mut s = lone_part(
            K::OpAmp {
                part: "uA741".into(),
            },
            &["gnd", "inv", "vp", "vn", "out"],
        );
        // A second 741 shares the one definition.
        let id = s.add_component(
            K::OpAmp {
                part: "uA741".into(),
            },
            Point::new(0, 10),
        );
        let pins: Vec<Point> = s
            .component(id)
            .unwrap()
            .pin_positions()
            .map(|(_, p)| p)
            .collect();
        for (name, p) in ["gnd", "inv", "vp", "vn", "out2"].iter().zip(pins) {
            s.add_label(*name, p);
        }
        let text = export(&s, "op-amps", &[]).unwrap();
        assert!(
            text.contains(
                "XU1 0 inv vp vn out UA741
"
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "XU2 0 inv vp vn out2 UA741
"
            ),
            "{text}"
        );
        assert_eq!(text.matches(".subckt UA741 1 2 3 4 5").count(), 1, "{text}");
        assert!(text.contains(".ends UA741"));
    }

    /// A schematic of parts joined by the names of their pins' nets.
    fn bench(parts: Vec<(K, Vec<&str>)>) -> Schematic {
        let mut s = Schematic::new();
        for (i, (kind, nets)) in parts.into_iter().enumerate() {
            let at = Point::new(0, 30 * i as i32);
            let id = s.add_component(kind, at);
            let pins: Vec<Point> = s
                .component(id)
                .unwrap()
                .pin_positions()
                .map(|(_, p)| p)
                .collect();
            assert_eq!(pins.len(), nets.len());
            for (name, p) in nets.into_iter().zip(pins) {
                s.add_label(name, p);
            }
        }
        // Net "gnd" is ground.
        s.add_component(K::Ground, Point::new(40, 0));
        s.add_label("gnd", Point::new(40, 0));
        s
    }

    /// The DC voltage of net `out`, and its AC gain from V1 at each frequency.
    fn measured(s: &Schematic, frequencies: &[f64]) -> (f64, Vec<f64>) {
        let netlist = build_netlist(s);
        let circuit = dunbrec_sim::Circuit::from_netlist(&netlist, &s.models).unwrap();
        let op = dunbrec_sim::operating_point(&circuit).unwrap();
        let ac = dunbrec_sim::ac_analysis(&netlist, &s.models, "V1", frequencies).unwrap();
        let out = ac.node("out").unwrap();
        (
            op.voltage_by_name("out").unwrap(),
            (0..frequencies.len())
                .map(|i| ac.voltages[i][out.0].norm())
                .collect(),
        )
    }

    #[test]
    fn exported_chips_behave_as_the_built_in_ones() {
        use dunbrec_core::Waveform;
        let source = |volts| K::VoltageSource {
            waveform: Waveform::Dc(volts),
        };
        let r = |resistance| K::Resistor { resistance };
        let amplifier = |part: &str| {
            bench(vec![
                (source(0.1), vec!["in", "gnd"]),
                (source(15.0), vec!["vp", "gnd"]),
                (source(15.0), vec!["gnd", "vn"]),
                (r(1e3), vec!["in", "inv"]),
                (r(10e3), vec!["inv", "out"]),
                (r(600.0), vec!["out", "gnd"]),
                (
                    K::OpAmp { part: part.into() },
                    vec!["gnd", "inv", "vp", "vn", "out"],
                ),
            ])
        };
        let power = bench(vec![
            (source(0.05), vec!["in", "gnd"]),
            (source(9.0), vec!["vs", "gnd"]),
            (
                K::Lm386,
                vec!["g1", "gnd", "in", "gnd", "out", "vs", "byp", "g8"],
            ),
            (
                K::Capacitor {
                    capacitance: 10e-6,
                    initial_voltage: None,
                },
                vec!["g1", "g8"],
            ),
            (r(1e3), vec!["out", "gnd"]),
        ]);
        // The supply is V1, so that its ripple is what is measured.
        let fixed = bench(vec![
            (source(9.0), vec!["in", "gnd"]),
            (K::Lm7805, vec!["in", "gnd", "out"]),
            (r(100.0), vec!["out", "gnd"]),
        ]);
        let adjustable = bench(vec![
            (source(12.0), vec!["in", "gnd"]),
            (K::Lm317, vec!["adj", "out", "in"]),
            (r(240.0), vec!["out", "adj"]),
            (r(720.0), vec!["adj", "gnd"]),
            (r(100.0), vec!["out", "gnd"]),
        ]);
        for (name, original) in [
            ("UA741", amplifier("uA741")),
            ("TL072", amplifier("TL072")),
            ("NE5532", amplifier("NE5532")),
            ("LM358", amplifier("LM358")),
            ("LM386", power),
            ("LM7805", fixed),
            ("LM317", adjustable),
        ] {
            let text = export(&original, name, &[]).unwrap();
            assert!(text.contains(&format!(".subckt {name} ")), "{text}");
            let back = import(&text).unwrap();
            assert!(back.warnings.is_empty(), "{name}: {:?}", back.warnings);
            // The chip comes back as itself, and its models stay inside it.
            let before = build_netlist(&original);
            assert_eq!(back.parts.len(), before.elements.len(), "{name}");
            for e in &before.elements {
                if matches!(e.kind, K::OpAmp { .. } | K::Lm386 | K::Lm7805 | K::Lm317) {
                    let part = back.parts.iter().find(|p| p.designator == e.designator);
                    assert_eq!(part.map(|p| &p.kind), Some(&e.kind), "{name}");
                }
            }
            assert_eq!(back.models, original.models, "{name}");
            let frequencies = [1e3, 1e5, 1e6];
            let (volts, gain) = measured(&original, &frequencies);
            let (volts_back, gain_back) = measured(&back.to_schematic(), &frequencies);
            assert!(
                (volts - volts_back).abs() < 1e-3,
                "{name}: {volts} and {volts_back}"
            );
            for (a, b) in gain.iter().zip(&gain_back) {
                assert!((a - b).abs() < 1e-3 * a, "{name}: {gain:?} {gain_back:?}");
            }
        }
    }

    #[test]
    fn a_microphone_is_written_as_a_current_source() {
        let kind = K::Microphone {
            amplitude: 10e-6,
            frequency: 1e3,
        };
        let text = export(&lone_part(kind, &["a", "b"]), "mic", &[]).unwrap();
        assert!(text.contains("IMK1 0 b SIN(4e-4 1e-5 1e3)\n"), "{text}");
        assert_eq!(import(&text).unwrap().parts.len(), 1);
    }

    #[test]
    fn a_speaker_is_written_as_its_coil() {
        let kind = K::Speaker { impedance: 8.0 };
        let text = export(&lone_part(kind, &["a", "b"]), "speaker", &[]).unwrap();
        // The first pin's net is the helper's ground.
        assert!(text.contains("RLS1 0 LS1_x 8e0\n"), "{text}");
        assert!(text.contains("LS1 LS1_x b 2e-4\n"), "{text}");
        assert_eq!(import(&text).unwrap().parts.len(), 2);
    }

    #[test]
    fn radio_parts_are_written_and_an_antenna_keeps_its_signal() {
        let antenna = K::Antenna {
            stations: vec![dunbrec_core::Station {
                frequency: 1e6,
                amplitude: 0.5,
                tone: 1e3,
                depth: 0.8,
            }],
        };
        let text = export(&lone_part(antenna, &["a"]), "antenna", &[]).unwrap();
        for line in [
            "VANT1_1 ANT1_1 0 SIN(0 5e-1 1e6 0 0 0e0)\n",
            "VANT1_2 ANT1_2 ANT1_1 SIN(0 2e-1 9.99e5 0 0 9e1)\n",
            "VANT1_3 ANT1_3 ANT1_2 SIN(0 2e-1 1.001e6 0 0 -9e1)\n",
            "RANT1 ANT1_3 ANT1_x 2.5e1\n",
            "CANT1 ANT1_x 0 2e-10\n",
        ] {
            assert!(text.contains(line), "{line:?} in:\n{text}");
        }
        // Read back, the three sources add up to the station.
        let back = import(&text).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        let sources: Vec<_> = back
            .parts
            .iter()
            .filter_map(|p| match &p.kind {
                K::VoltageSource { waveform } => Some(waveform),
                _ => None,
            })
            .collect();
        let station = dunbrec_core::Station {
            frequency: 1e6,
            amplitude: 0.5,
            tone: 1e3,
            depth: 0.8,
        };
        for n in 0..500 {
            let t = f64::from(n) * 3.7e-6;
            let sum: f64 = sources.iter().map(|w| w.value_at(t)).sum();
            assert!((sum - station.value_at(t)).abs() < 1e-6, "{t}: {sum}");
        }

        let coil = K::Inductor {
            inductance: 240e-6,
            initial_current: None,
            resistance: 5.0,
        };
        let text = export(&lone_part(coil, &["a", "b"]), "coil", &[]).unwrap();
        assert!(
            text.contains("RL1_wire 0 L1_x 5e0\nL1 L1_x b 2.4e-4\n"),
            "{text}"
        );
        let varcap = lone_part(K::variable_capacitor(), &["a", "b"]);
        let text = export(&varcap, "c", &[]).unwrap();
        assert!(text.contains("C1 0 b 1.9e-10\n"), "{text}");
        let earphone = K::Earphone { capacitance: 5e-9 };
        let text = export(&lone_part(earphone, &["a", "b"]), "e", &[]).unwrap();
        assert!(
            text.contains("CEP1 0 b 5e-9\nREP1_leak 0 b 1e7\n"),
            "{text}"
        );
    }

    #[test]
    fn a_relay_is_written_as_its_coil_and_its_contacts_at_rest() {
        let kind = K::relay(dunbrec_core::RelayForm::Spdt, 5.0);
        let names = ["a", "b", "com", "nc", "no"];
        let text = export(&lone_part(kind, &names), "relay", &[]).unwrap();
        // The first pin's net is the helper's ground. The wire and the losses
        // across the coil come to its 70 ohms.
        assert!(text.contains("RK1 0 K1_x 7.0707070707070"), "{text}");
        assert!(text.contains("LK1 K1_x b 1e-1\n"), "{text}");
        assert!(text.contains("RK1_loss 0 b 7e3\n"), "{text}");
        assert!(text.contains("RK1_1 com nc 5e-2\n"), "{text}");
        assert!(text.contains("RK1_2 com no 1e9\n"), "{text}");
        assert_eq!(import(&text).unwrap().parts.len(), 5);
    }

    #[test]
    fn analog_switch_chips_are_not_exported() {
        let s = lone_part(
            K::Cd4066 { r_on: 180.0 },
            &[
                "a1", "a2", "b2", "b1", "cb", "0", "0", "c1", "c2", "d2", "d1", "cd", "ca", "vdd",
            ],
        );
        match export(&s, "", &[]) {
            Err(ExportError::Digital(parts)) => assert_eq!(parts, vec!["U1".to_string()]),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn timers_are_not_exported() {
        let s = lone_part(
            K::Timer555,
            &["gnd", "trig", "out", "reset", "ctrl", "thr", "dis", "vcc"],
        );
        match export(&s, "", &[]) {
            Err(ExportError::Digital(parts)) => assert_eq!(parts, vec!["U1".to_string()]),
            other => panic!("{other:?}"),
        }
    }

    const DECK: &str = "round trip\n\
        V1 vcc 0 DC 12\n\
        VIN sig 0 SIN(0 10m 1k)\n\
        R1 vcc b 47k\n\
        R2 b 0 10k\n\
        RC vcc c 4.7k\n\
        RE e 0 1k\n\
        C1 sig b 10u\n\
        C2 e 0 100u IC=1.2\n\
        Q1 c b e QN\n\
        D1 c vcc DX\n\
        E1 x 0 c 0 2\n\
        RX x 0 1k\n\
        .model QN NPN(IS=1e-14 BF=200 VAF=100)\n\
        .model DX D(IS=2.52e-9)\n\
        .tran 10u 5m\n";

    /// Import → schematic → export → import gives the same parts.
    #[test]
    fn round_trip_through_a_schematic() {
        let first = import(DECK).unwrap();
        let schematic = first.to_schematic();
        let text = export(&schematic, &first.title, &first.directives).unwrap();
        let second = import(&text).unwrap();
        assert!(second.warnings.is_empty(), "{:?}\n{text}", second.warnings);
        assert_eq!(second.directives, vec![".tran 10u 5m"]);
        for p in &first.parts {
            let q = second
                .parts
                .iter()
                .find(|q| q.designator == p.designator)
                .unwrap_or_else(|| panic!("{} missing in:\n{text}", p.designator));
            assert_eq!(q.kind, p.kind, "{}", p.designator);
            assert_eq!(q.nets, p.nets, "{}", p.designator);
        }
        assert_eq!(second.models, first.models);
    }

    #[test]
    fn a_mosfet_is_always_written_with_its_size() {
        let first = import(
            "size\n\
             V1 d 0 5\n\
             M1 d g 0 0 MN W=1 L=1\n\
             R1 g 0 1k\n\
             .model MN NMOS(KP=0.1 CGDO=10p)\n",
        )
        .unwrap();
        let text = export(&first.to_schematic(), "size", &[]).unwrap();
        // Dunbrec takes a size the model does not give to be 1; SPICE
        // would take 100 um.
        assert!(text.contains("M1 d g 0 0 MN W=1e0 L=1e0"), "{text}");
        // Read back, it is still the one model, not a sized copy of it.
        let second = import(&text).unwrap();
        let m1 = second.parts.iter().find(|p| p.designator == "M1").unwrap();
        assert!(
            matches!(&m1.kind, K::Mosfet { model, .. } if model == "MN"),
            "{:?}",
            m1.kind
        );
        assert_eq!(second.models, first.models);
    }

    #[test]
    fn dunbrec_only_parts_are_converted() {
        use crate::layout::{Part, layout};
        use dunbrec_core::{ModelLibrary, Rotation};
        let part = |d: &str, kind, nets: &[&str]| Part {
            designator: d.into(),
            kind,
            nets: nets.iter().map(|s| s.to_string()).collect(),
            position: None,
            rotation: Rotation::R0,
        };
        let s = layout(
            &[
                part(
                    "V1",
                    K::VoltageSource {
                        waveform: Waveform::Dc(10.0),
                    },
                    &["top", "0"],
                ),
                part(
                    "RV1",
                    K::Potentiometer {
                        resistance: 10e3,
                        wiper: 0.25,
                    },
                    &["top", "0", "w"],
                ),
                part(
                    "S1",
                    K::Switch {
                        closed: true,
                        r_on: 0.01,
                        r_off: 1e9,
                        momentary: false,
                    },
                    &["w", "out"],
                ),
                part("RL", K::Resistor { resistance: 1e3 }, &["out", "0"]),
                part("F1", K::Cccs { gain: 3.0 }, &["y", "0", "out", "z"]),
                part("RZ", K::Resistor { resistance: 1.0 }, &["z", "0"]),
                part("RY", K::Resistor { resistance: 1.0 }, &["y", "0"]),
            ],
            ModelLibrary::new(),
        );
        let text = export(&s, "conversions", &[]).unwrap();
        assert!(text.contains("RV1_A top w 2.5e3"), "{text}");
        assert!(text.contains("RV1_B w 0 7.5e3"), "{text}");
        assert!(text.contains("RS1 w out 1e-2"), "{text}");
        assert!(text.contains("VF1_SENSE out z DC 0"), "{text}");
        assert!(text.contains("F1 y 0 VF1_SENSE 3e0"), "{text}");
        // And SPICE (our importer) reads it back.
        let back = import(&text).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    }

    #[test]
    fn a_transformer_is_written_as_coupled_inductors_and_read_back() {
        for centre_tapped in [false, true] {
            let kind = K::transformer(centre_tapped);
            let names: &[&str] = match centre_tapped {
                false => &["gnd", "low", "a", "b"],
                // A net with the name the export would give one of its own.
                true => &["gnd", "low", "a", "T1_Px", "b"],
            };
            let text = export(&lone_part(kind.clone(), names), "t", &[]).unwrap();
            if centre_tapped {
                assert!(
                    text.contains("RT1_P 0 T1_Px_ 1e1\nLT1_P T1_Px_ low 1e1"),
                    "{text}"
                );
                assert!(text.contains("LT1_S1 T1_S1x T1_Px 2.5e-2"), "{text}");
                assert!(text.contains("LT1_S2 T1_Px T1_S2x 2.5e-2"), "{text}");
                assert!(text.contains("KT1_3 LT1_S1 LT1_S2 9.99e-1"), "{text}");
            } else {
                assert!(text.contains("LT1_S T1_Sx b 1e-1"), "{text}");
                assert!(text.contains("KT1 LT1_P LT1_S 9.99e-1"), "{text}");
            }
            // Read back, it is the same transformer, with its wire's
            // resistance as resistors of their own.
            let back = import(&text).unwrap();
            assert!(back.warnings.is_empty(), "{:?}\n{text}", back.warnings);
            let t = back.parts.iter().find(|p| p.designator == "T1").unwrap();
            let mut expected = kind.clone();
            if let K::Transformer {
                primary_resistance,
                secondary_resistance,
                ..
            } = &mut expected
            {
                (*primary_resistance, *secondary_resistance) = (0.0, 0.0);
            }
            assert_eq!(t.kind, expected, "{text}");
            let windings = kind.windings().len();
            assert_eq!(back.parts.len(), 1 + windings, "{text}");
        }
    }

    #[test]
    fn schematic_errors_block_export() {
        let mut s = Schematic::new();
        s.add_component(
            K::Resistor { resistance: 1.0 },
            dunbrec_core::Point::default(),
        );
        assert!(matches!(export(&s, "x", &[]), Err(ExportError::Netlist(_))));
    }
}
