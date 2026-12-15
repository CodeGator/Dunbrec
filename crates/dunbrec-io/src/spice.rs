//! SPICE netlist import.
//!
//! Supported: R, C, L (with `IC=`), V and I sources (DC, SIN, PULSE, PWL),
//! D, Q, M (level 1), E, F, G, H, `.model`, `.subckt`/`X` (flattened),
//! continuation lines and comments. A subcircuit may be defined after its
//! use. One that is, unchanged, the model Dunbrec exports for one of its chips
//! becomes that chip again, not the parts inside it. Inductors coupled by `K` lines become a
//! transformer, where they make one Dunbrec has: two windings, or a primary
//! and a centre-tapped secondary. Analysis commands are kept as text.
//! Anything else is skipped with a warning rather than failing the import.
//!
//! The result is a list of [`Part`]s plus models, which [`draw`] turns into a
//! schematic.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use dunbrec_core::{
    ComponentKind as K, DeviceModel, ModelKind, ModelLibrary, Polarity, Rotation, Schematic,
    Waveform,
    schematic::{chip_subckt, opamp_subckt},
    subcircuit::{Subcircuit, SubcircuitElement},
    units::parse_spice,
};
use thiserror::Error;

use crate::layout::Part;
use crate::tidy::draw;

/// The most parts an import makes: far more than can usefully be drawn.
const MAX_PARTS: usize = 5000;

/// The most lines read in expanding subcircuits, all instances together. This
/// stops subcircuits that call each other many times over but make few parts,
/// or none.
const MAX_EXPANDED_LINES: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Error)]
#[error("line {line}: {message}")]
pub struct SpiceError {
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpiceImport {
    pub title: String,
    pub parts: Vec<Part>,
    pub models: ModelLibrary,
    /// Analysis and other dot commands, as written (e.g. `.tran 1u 1m`).
    pub directives: Vec<String>,
    /// Things that were skipped or approximated.
    pub warnings: Vec<String>,
}

impl SpiceImport {
    /// The parts as a schematic, and whether they are drawn with wires (see
    /// [`draw`]). A source drawing's own arrangement is not kept.
    pub fn draw(&self) -> (Schematic, bool) {
        draw(&self.parts, self.models.clone())
    }

    /// The parts as a schematic.
    pub fn to_schematic(&self) -> Schematic {
        self.draw().0
    }
}

/// A logical line: continuation lines joined, comments removed.
#[derive(Debug, Clone)]
struct Line {
    number: usize,
    text: String,
}

fn logical_lines(text: &str) -> (String, Vec<Line>) {
    let mut lines = text.lines().enumerate();
    let title = lines
        .next()
        .map(|(_, t)| t.trim().to_string())
        .unwrap_or_default();
    let mut out: Vec<Line> = Vec::new();
    for (i, raw) in lines {
        let mut t = raw.trim_end().to_string();
        for marker in [";", " $ ", "\t$ ", "//"] {
            if let Some(pos) = t.find(marker) {
                t.truncate(pos);
            }
        }
        let trimmed = t.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('+')
            && let Some(last) = out.last_mut()
        {
            last.text.push(' ');
            last.text.push_str(rest.trim());
            continue;
        }
        out.push(Line {
            number: i + 1,
            text: trimmed.to_string(),
        });
    }
    (title, out)
}

/// Split a line into tokens: parentheses and commas separate tokens, and
/// `name = value` becomes `name=value`.
fn tokens(text: &str) -> Vec<String> {
    let spaced: String = text
        .chars()
        .map(|c| if matches!(c, '(' | ')' | ',') { ' ' } else { c })
        .collect();
    let raw: Vec<&str> = spaced.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let t = raw[i];
        if t == "=" && !out.is_empty() && i + 1 < raw.len() {
            let last = out.pop().expect("checked non-empty");
            out.push(format!("{last}={}", raw[i + 1]));
            i += 2;
        } else if let (Some(stripped), true) = (t.strip_suffix('='), i + 1 < raw.len()) {
            out.push(format!("{stripped}={}", raw[i + 1]));
            i += 2;
        } else if t.starts_with('=') && !out.is_empty() {
            let last = out.pop().expect("checked non-empty");
            out.push(format!("{last}{t}"));
            i += 1;
        } else {
            out.push(t.to_string());
            i += 1;
        }
    }
    out
}

struct Subckt {
    ports: Vec<String>,
    body: Vec<Line>,
    /// The chip this is Dunbrec's own model of.
    chip: Option<K>,
}

/// Where the subcircuit that starts at `lines[start]` ends: the number of its
/// `.ends` line, or of lines if it has none.
fn block_end(lines: &[Line], start: usize) -> usize {
    let mut level = 0;
    for (i, line) in lines.iter().enumerate().skip(start) {
        let u = line.text.to_ascii_uppercase();
        if u.starts_with(".SUBCKT") {
            level += 1;
        } else if u.starts_with(".ENDS") {
            level -= 1;
            if level == 0 {
                return i;
            }
        }
    }
    lines.len()
}

/// The ports a `.subckt` line (as tokens) names.
fn ports(t: &[String]) -> Vec<String> {
    t.iter()
        .skip(2)
        .take_while(|p| !p.contains('=') && !p.eq_ignore_ascii_case("params:"))
        .map(|p| p.to_ascii_lowercase())
        .collect()
}

/// The words of a subcircuit, by which two are compared: layout, comments and
/// case make no difference.
fn words(ports: &[String], body: &[Line]) -> Vec<Vec<String>> {
    std::iter::once(ports.to_vec())
        .chain(body.iter().map(|l| {
            tokens(&l.text)
                .iter()
                .map(|t| t.to_ascii_lowercase())
                .collect()
        }))
        .collect()
}

/// A model's name, its words and the part it is.
type Chip = (&'static str, Vec<Vec<String>>, K);

/// The chips with a model of Dunbrec's own.
static CHIPS: LazyLock<Vec<Chip>> = LazyLock::new(|| {
    let opamps = dunbrec_core::schematic::OPAMP_PARTS.iter().map(|&part| {
        let model = opamp_subckt(part).expect("a built-in op-amp");
        (model, K::OpAmp { part: part.into() })
    });
    let regulators = dunbrec_core::RegulatorPart::ALL.map(|part| K::Regulator { part });
    let others = [
        K::Lm386,
        K::Lm7805,
        K::Lm317,
        K::Uln2003,
        K::Scr,
        K::Triac,
        K::BridgeRectifier,
        K::Tl431,
    ]
    .into_iter()
    .chain(regulators)
    .map(|kind| {
        let model = chip_subckt(&kind).expect("a chip with a model");
        (model, kind)
    });
    opamps
        .chain(others)
        .map(|((name, text), kind)| {
            // The first line of a netlist is its title.
            let (_, lines) = logical_lines(&format!("\n{text}"));
            let end = block_end(&lines, 0);
            let words = words(&ports(&tokens(&lines[0].text)), &lines[1..end]);
            (name, words, kind)
        })
        .collect()
});

/// The chip that the subcircuit of this name is Dunbrec's own model of, if it
/// is one, unchanged.
fn built_in(name: &str, ports: &[String], body: &[Line]) -> Option<K> {
    CHIPS
        .iter()
        .find(|(chip, ..)| chip.eq_ignore_ascii_case(name))
        .filter(|(_, ours, _)| *ours == words(ports, body))
        .map(|(.., kind)| kind.clone())
}

/// The lines whose `.model` commands are the circuit's: all but those inside
/// one of Dunbrec's own chip models, which the chip brings with it.
fn outside_chips(lines: &[Line]) -> Vec<&Line> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let t = tokens(&lines[i].text);
        if t.len() >= 2 && t[0].eq_ignore_ascii_case(".subckt") {
            let end = block_end(lines, i);
            if built_in(&t[1], &ports(&t), &lines[i + 1..end]).is_some() {
                i = end + 1;
                continue;
            }
        }
        out.push(&lines[i]);
        i += 1;
    }
    out
}

/// The name of a chip part read from the instance `instance`: "U1" for the
/// `XU1` that the export writes for it.
fn chip_designator(instance: &str) -> &str {
    instance
        .strip_prefix(['X', 'x'])
        .filter(|rest| rest.starts_with(['U', 'u']))
        .unwrap_or(instance)
}

/// The most inductors one `K` line is read as coupling.
const MAX_COUPLED: usize = 8;

/// A `K` line: inductors that share a magnetic field.
struct Coupling {
    /// The line's own name, and the subcircuit instance it is in.
    name: String,
    prefix: String,
    inductors: Vec<String>,
    k: f64,
    line: usize,
}

/// An element in progress (F/H sources are resolved at the end).
struct Pending {
    designator: String,
    kind: K,
    nets: Vec<String>,
}

struct Importer {
    subckts: HashMap<String, Subckt>,
    parts: Vec<Pending>,
    /// F/H elements: (index into parts, controlling source name).
    current_controlled: Vec<(usize, String)>,
    /// MOSFET instance W/L: (part index, model, W, L).
    mos_geometry: Vec<(usize, String, Option<f64>, Option<f64>)>,
    couplings: Vec<Coupling>,
    models: ModelLibrary,
    directives: Vec<String>,
    warnings: Vec<String>,
    /// Lines of subcircuit bodies expanded so far.
    expanded: usize,
}

fn value(token: &str, line: usize, what: &str) -> Result<f64, SpiceError> {
    if token.contains('{') {
        return Err(SpiceError {
            line,
            message: format!(
                "{what} '{token}' uses a parameter expression, which is not supported"
            ),
        });
    }
    parse_spice(token).map_err(|e| SpiceError {
        line,
        message: format!("{what}: {e}"),
    })
}

fn is_keyword(t: &str) -> bool {
    matches!(
        t.to_ascii_uppercase().as_str(),
        "DC" | "AC" | "SIN" | "PULSE" | "PWL" | "EXP" | "SFFM" | "AM" | "DISTOF1" | "DISTOF2"
    )
}

impl Importer {
    fn warn(&mut self, line: usize, msg: impl Into<String>) {
        self.warnings.push(format!("line {line}: {}", msg.into()));
    }

    /// Parse a source's value specification (everything after the nodes).
    fn source(&mut self, args: &[String], line: usize) -> Result<Waveform, SpiceError> {
        let mut dc: Option<f64> = None;
        let mut wave: Option<Waveform> = None;
        let mut i = 0;
        while i < args.len() {
            let kw = args[i].to_ascii_uppercase();
            // Collect the numbers following a keyword.
            let numbers = |from: usize| -> Vec<&String> {
                args[from..].iter().take_while(|t| !is_keyword(t)).collect()
            };
            match kw.as_str() {
                "DC" => {
                    if let Some(t) = args.get(i + 1) {
                        dc = Some(value(t, line, "DC value")?);
                    }
                    i += 2;
                }
                "AC" => {
                    // Small-signal magnitude/phase: used by AC analysis later.
                    i += 1 + numbers(i + 1).len();
                }
                "SIN" => {
                    let n = numbers(i + 1);
                    let v: Vec<f64> = n
                        .iter()
                        .map(|t| value(t, line, "SIN parameter"))
                        .collect::<Result<_, _>>()?;
                    if v.len() < 3 {
                        return Err(SpiceError {
                            line,
                            message: "SIN needs at least offset, amplitude and frequency".into(),
                        });
                    }
                    let get = |k: usize| v.get(k).copied().unwrap_or(0.0);
                    wave = Some(Waveform::Sine {
                        offset: v[0],
                        amplitude: v[1],
                        frequency: v[2],
                        delay: get(3),
                        damping: get(4),
                        phase: get(5),
                    });
                    i += 1 + n.len();
                }
                "PULSE" => {
                    let n = numbers(i + 1);
                    let v: Vec<f64> = n
                        .iter()
                        .map(|t| value(t, line, "PULSE parameter"))
                        .collect::<Result<_, _>>()?;
                    if v.len() < 2 {
                        return Err(SpiceError {
                            line,
                            message: "PULSE needs at least the two levels".into(),
                        });
                    }
                    let get = |k: usize, d: f64| v.get(k).copied().unwrap_or(d);
                    if v.len() < 7 {
                        self.warn(line, "PULSE with missing timing values: defaults used");
                    }
                    wave = Some(Waveform::Pulse {
                        v1: v[0],
                        v2: v[1],
                        delay: get(2, 0.0),
                        rise: get(3, 0.0),
                        fall: get(4, 0.0),
                        width: get(5, 1e30),
                        period: get(6, 0.0),
                    });
                    i += 1 + n.len();
                }
                "PWL" => {
                    let n = numbers(i + 1);
                    let v: Vec<f64> = n
                        .iter()
                        .map(|t| value(t, line, "PWL point"))
                        .collect::<Result<_, _>>()?;
                    if v.len() < 2 || !v.len().is_multiple_of(2) {
                        return Err(SpiceError {
                            line,
                            message: "PWL needs time/value pairs".into(),
                        });
                    }
                    wave = Some(Waveform::Pwl(v.chunks(2).map(|p| (p[0], p[1])).collect()));
                    i += 1 + n.len();
                }
                "EXP" | "SFFM" | "AM" | "DISTOF1" | "DISTOF2" => {
                    self.warn(
                        line,
                        format!("{kw} sources are not supported yet; using the DC value"),
                    );
                    i += 1 + numbers(i + 1).len();
                }
                _ if args[i].contains('=') => {
                    self.warn(
                        line,
                        format!("source option '{}' is not supported; ignored", args[i]),
                    );
                    i += 1;
                }
                _ => {
                    if dc.is_none() && wave.is_none() {
                        dc = Some(value(&args[i], line, "source value")?);
                    } else {
                        self.warn(line, format!("ignored '{}'", args[i]));
                    }
                    i += 1;
                }
            }
        }
        Ok(wave.unwrap_or(Waveform::Dc(dc.unwrap_or(0.0))))
    }

    fn model(&mut self, t: &[String], line: usize) {
        if t.len() < 3 {
            self.warn(line, ".model needs a name and a type");
            return;
        }
        let Some(kind) = ModelKind::from_spice_name(&t[2]) else {
            self.warn(
                line,
                format!(
                    "model type '{}' is not supported; model {} skipped",
                    t[2], t[1]
                ),
            );
            return;
        };
        let mut m = DeviceModel::new(t[1].clone(), kind);
        for p in &t[3..] {
            let Some((name, v)) = p.split_once('=') else {
                self.warn(line, format!("model {}: ignored '{p}'", t[1]));
                continue;
            };
            match parse_spice(v) {
                Ok(v) => m.set(name, v),
                Err(_) => self.warn(line, format!("model {}: ignored {name}={v}", t[1])),
            }
        }
        if matches!(kind, ModelKind::Nmos | ModelKind::Pmos) && m.get_or("LEVEL", 1.0) != 1.0 {
            self.warn(
                line,
                format!(
                    "model {}: only MOSFET level 1 is supported; level-1 equations used",
                    t[1]
                ),
            );
        }
        self.models.insert(m);
    }

    /// Note the subcircuits defined in `lines`, so that they may be used
    /// before their definitions.
    fn define(&mut self, lines: &[Line]) {
        let mut i = 0;
        while i < lines.len() {
            let t = tokens(&lines[i].text);
            if !t.first().is_some_and(|f| f.eq_ignore_ascii_case(".subckt")) {
                i += 1;
                continue;
            }
            let (number, end) = (lines[i].number, block_end(lines, i));
            let body = &lines[i + 1..end];
            i = end + 1;
            if t.len() < 2 {
                self.warn(number, ".subckt without a name");
                continue;
            }
            if t[2..].iter().any(|p| p.contains('=')) {
                self.warn(
                    number,
                    format!("subcircuit {} parameters are not supported", t[1]),
                );
            }
            let ports = ports(&t);
            let chip = built_in(&t[1], &ports, body);
            let body = body.to_vec();
            self.subckts
                .insert(t[1].to_ascii_lowercase(), Subckt { ports, body, chip });
        }
    }

    /// Process element and command lines, expanding subcircuit instances.
    /// `prefix` and `ports` map names inside a subcircuit instance.
    fn lines(
        &mut self,
        lines: &[Line],
        prefix: &str,
        ports: &HashMap<String, String>,
        depth: usize,
    ) -> Result<(), SpiceError> {
        let net = |n: &str| -> String {
            if n == "0" || n.eq_ignore_ascii_case("gnd") {
                "0".into()
            } else if let Some(mapped) = ports.get(&n.to_ascii_lowercase()) {
                mapped.clone()
            } else if prefix.is_empty() {
                n.to_string()
            } else {
                format!("{prefix}.{n}")
            }
        };
        let name = |n: &str| -> String {
            if prefix.is_empty() {
                n.to_string()
            } else {
                format!("{prefix}.{n}")
            }
        };

        self.define(lines);
        let mut i = 0;
        while i < lines.len() {
            let Line { number, text } = &lines[i];
            let number = *number;
            i += 1;
            let t = tokens(text);
            let Some(first) = t.first() else { continue };
            let upper = first.to_ascii_uppercase();

            if upper.starts_with('.') {
                match upper.as_str() {
                    // Read before everything else, by `import`.
                    ".MODEL" => {}
                    // Noted already, by `define`.
                    ".SUBCKT" => i = block_end(lines, i - 1) + 1,
                    ".CONTROL" => {
                        while i < lines.len()
                            && !lines[i].text.to_ascii_uppercase().starts_with(".ENDC")
                        {
                            i += 1;
                        }
                        i += 1;
                        self.warn(number, "ngspice .control block skipped");
                    }
                    ".END" | ".ENDS" => {}
                    ".INCLUDE" | ".INC" | ".LIB" => {
                        self.warn(
                            number,
                            format!("{first} is not supported: referenced files were not read"),
                        );
                    }
                    ".PARAM" | ".IC" | ".NODESET" | ".FUNC" | ".GLOBAL" => {
                        self.warn(number, format!("{first} is not supported and was ignored"));
                    }
                    _ => {
                        if prefix.is_empty() {
                            self.directives.push(text.clone());
                        }
                    }
                }
                continue;
            }

            let letter = upper.chars().next().expect("non-empty token");
            let need = |n: usize| -> Result<(), SpiceError> {
                if t.len() < n {
                    Err(SpiceError {
                        line: number,
                        message: format!("{first}: expected at least {} fields", n),
                    })
                } else {
                    Ok(())
                }
            };
            let designator = name(first);
            // Optional KEY=VALUE parameters after the positional fields.
            let param = |key: &str| -> Option<&str> {
                t.iter().find_map(|x| {
                    x.split_once('=')
                        .filter(|(k, _)| k.eq_ignore_ascii_case(key))
                        .map(|(_, v)| v)
                })
            };

            // `E1 a b POLY(2) …`: read as a plain source it would be wrong.
            if matches!(letter, 'E' | 'F' | 'G' | 'H')
                && t.get(3).is_some_and(|w| w.eq_ignore_ascii_case("poly"))
            {
                self.warn(
                    number,
                    format!("{first}: POLY sources are not supported; skipped"),
                );
                continue;
            }

            let (kind, nets): (K, Vec<String>) = match letter {
                'R' => {
                    need(4)?;
                    let r = value(&t[3], number, "resistance")?;
                    (K::Resistor { resistance: r }, vec![net(&t[1]), net(&t[2])])
                }
                'C' => {
                    need(4)?;
                    let c = value(&t[3], number, "capacitance")?;
                    let ic = param("IC").map(|v| value(v, number, "IC")).transpose()?;
                    (
                        K::Capacitor {
                            capacitance: c,
                            initial_voltage: ic,
                        },
                        vec![net(&t[1]), net(&t[2])],
                    )
                }
                'L' => {
                    need(4)?;
                    let l = value(&t[3], number, "inductance")?;
                    let ic = param("IC").map(|v| value(v, number, "IC")).transpose()?;
                    (
                        K::Inductor {
                            inductance: l,
                            initial_current: ic,
                            resistance: 0.0,
                        },
                        vec![net(&t[1]), net(&t[2])],
                    )
                }
                'V' | 'I' => {
                    need(3)?;
                    let waveform = self.source(&t[3..], number)?;
                    let kind = if letter == 'V' {
                        K::VoltageSource { waveform }
                    } else {
                        K::CurrentSource { waveform }
                    };
                    (kind, vec![net(&t[1]), net(&t[2])])
                }
                'D' => {
                    need(4)?;
                    (
                        K::Diode {
                            model: t[3].clone(),
                        },
                        vec![net(&t[1]), net(&t[2])],
                    )
                }
                'Q' => {
                    need(5)?;
                    // Q c b e [substrate] model
                    let has_substrate =
                        t.len() >= 6 && !t[5].contains('=') && parse_spice(&t[5]).is_err();
                    let model = if has_substrate { &t[5] } else { &t[4] };
                    if has_substrate {
                        self.warn(number, format!("{first}: substrate node ignored"));
                    }
                    let polarity = match self.models.get(model).map(|m| m.kind) {
                        Some(ModelKind::Pnp) => Polarity::P,
                        _ => Polarity::N,
                    };
                    (
                        K::Bjt {
                            polarity,
                            model: model.clone(),
                        },
                        vec![net(&t[1]), net(&t[2]), net(&t[3])],
                    )
                }
                'J' => {
                    need(5)?;
                    // J d g s model [area]
                    let model = t[4].clone();
                    let polarity = match self.models.get(&model).map(|m| m.kind) {
                        Some(ModelKind::Pjf) => Polarity::P,
                        _ => Polarity::N,
                    };
                    (
                        K::Jfet { polarity, model },
                        vec![net(&t[1]), net(&t[2]), net(&t[3])],
                    )
                }
                'M' => {
                    need(6)?;
                    // M d g s b model [W= L=]
                    if net(&t[4]) != net(&t[3]) {
                        self.warn(
                            number,
                            format!(
                                "{first}: body is not tied to source; Dunbrec ties it to the source"
                            ),
                        );
                    }
                    let model = t[5].clone();
                    let w = param("W").map(|v| value(v, number, "W")).transpose()?;
                    let l = param("L").map(|v| value(v, number, "L")).transpose()?;
                    self.mos_geometry
                        .push((self.parts.len(), model.clone(), w, l));
                    let polarity = match self.models.get(&model).map(|m| m.kind) {
                        Some(ModelKind::Pmos) => Polarity::P,
                        _ => Polarity::N,
                    };
                    (
                        K::Mosfet { polarity, model },
                        vec![net(&t[1]), net(&t[2]), net(&t[3])],
                    )
                }
                'E' | 'G' => {
                    need(6)?;
                    let g = value(&t[5], number, "gain")?;
                    let kind = if letter == 'E' {
                        K::Vcvs { gain: g }
                    } else {
                        K::Vccs {
                            transconductance: g,
                        }
                    };
                    (kind, vec![net(&t[1]), net(&t[2]), net(&t[3]), net(&t[4])])
                }
                'F' | 'H' => {
                    need(5)?;
                    let g = value(&t[4], number, "gain")?;
                    let kind = if letter == 'F' {
                        K::Cccs { gain: g }
                    } else {
                        K::Ccvs { transresistance: g }
                    };
                    self.current_controlled
                        .push((self.parts.len(), name(&t[3])));
                    // Control nets are filled in when the source is resolved.
                    (
                        kind,
                        vec![net(&t[1]), net(&t[2]), String::new(), String::new()],
                    )
                }
                'K' => {
                    need(4)?;
                    let inductors = &t[1..t.len() - 1];
                    let Ok(k) = parse_spice(&t[t.len() - 1]) else {
                        self.warn(
                            number,
                            format!("{first}: magnetic core models are not supported; skipped"),
                        );
                        continue;
                    };
                    if inductors.len() > MAX_COUPLED || !(k != 0.0 && k.abs() <= 1.0) {
                        self.warn(
                            number,
                            format!(
                                "{first}: a coupling joins a few inductors, by up to 1; skipped"
                            ),
                        );
                        continue;
                    }
                    self.couplings.push(Coupling {
                        name: first.clone(),
                        prefix: prefix.to_string(),
                        inductors: inductors.iter().map(|l| name(l)).collect(),
                        k,
                        line: number,
                    });
                    continue;
                }
                'X' => {
                    need(2)?;
                    if depth > 20 {
                        return Err(SpiceError {
                            line: number,
                            message: "subcircuits nested too deeply (recursive definition?)".into(),
                        });
                    }
                    let args: Vec<&String> =
                        t[1..].iter().take_while(|a| !a.contains('=')).collect();
                    let Some((sub_name, nodes)) = args.split_last() else {
                        return Err(SpiceError {
                            line: number,
                            message: format!("{first}: the subcircuit's name is missing"),
                        });
                    };
                    let sub_name = sub_name.to_ascii_lowercase();
                    let Some(sub) = self.subckts.get(&sub_name) else {
                        return Err(SpiceError {
                            line: number,
                            message: format!("subcircuit '{sub_name}' is not defined"),
                        });
                    };
                    let actual: Vec<String> = nodes.iter().map(|a| net(a)).collect();
                    if actual.len() != sub.ports.len() {
                        return Err(SpiceError {
                            line: number,
                            message: format!(
                                "{first}: subcircuit {sub_name} has {} ports, {} given",
                                sub.ports.len(),
                                actual.len()
                            ),
                        });
                    }
                    if let Some(chip) = &sub.chip {
                        (chip.clone(), actual)
                    } else {
                        let map: HashMap<String, String> =
                            sub.ports.iter().cloned().zip(actual).collect();
                        // Counted before the body is copied, and as at least
                        // one line, so that empty subcircuits count too.
                        self.expanded += sub.body.len().max(1);
                        if self.expanded > MAX_EXPANDED_LINES {
                            return Err(SpiceError {
                                line: number,
                                message: "the subcircuits expand to more than Dunbrec can import"
                                    .into(),
                            });
                        }
                        let body = sub.body.clone();
                        self.lines(&body, &designator, &map, depth + 1)?;
                        continue;
                    }
                }
                _ => {
                    self.warn(
                        number,
                        format!("element type '{letter}' ({first}) is not supported; skipped"),
                    );
                    continue;
                }
            };
            if self.parts.len() == MAX_PARTS {
                return Err(SpiceError {
                    line: number,
                    message: format!(
                        "the circuit has more than {MAX_PARTS} parts, the most Dunbrec imports"
                    ),
                });
            }
            // Only a chip of ours comes this far from an `X` line.
            let designator = if letter == 'X' {
                name(chip_designator(first))
            } else {
                designator
            };
            self.parts.push(Pending {
                designator,
                kind,
                nets,
            });
        }
        Ok(())
    }

    /// Give each F/H a current sensor in series with its controlling
    /// voltage source.
    fn resolve_current_controlled(&mut self) -> Result<(), SpiceError> {
        for (index, source) in std::mem::take(&mut self.current_controlled) {
            let found = self.parts.iter().position(|p| {
                p.designator.eq_ignore_ascii_case(&source)
                    && matches!(p.kind, K::VoltageSource { .. })
            });
            let Some(v) = found else {
                return Err(SpiceError {
                    line: 0,
                    message: format!(
                        "{} is controlled by '{source}', which is not a voltage source",
                        self.parts[index].designator
                    ),
                });
            };
            // V(n+) ... V(n-)  becomes  V(n+) ... sense node, sensor → n-.
            let sense = format!("{}#sense", self.parts[index].designator);
            let original = std::mem::replace(&mut self.parts[v].nets[1], sense.clone());
            self.parts[index].nets[2] = sense;
            self.parts[index].nets[3] = original;
        }
        Ok(())
    }

    /// Replace inductors coupled by `K` lines with transformers. Coupled
    /// inductors that make none are left as they are, with a warning.
    fn make_transformers(&mut self) {
        let couplings = std::mem::take(&mut self.couplings);
        if couplings.is_empty() {
            return;
        }
        let inductors: HashMap<String, usize> = self
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| matches!(p.kind, K::Inductor { .. }))
            .map(|(i, p)| (p.designator.to_ascii_lowercase(), i))
            .collect();
        // Which coupled set each inductor is in, and the couplings of pairs.
        let mut sets = Sets((0..self.parts.len()).collect());
        let mut pairs: Pairs = HashMap::new();
        for (which, c) in couplings.iter().enumerate() {
            let found: Vec<usize> = c
                .inductors
                .iter()
                .filter_map(|l| inductors.get(&l.to_ascii_lowercase()).copied())
                .collect();
            if found.len() != c.inductors.len() {
                let text = format!(
                    "{}: it couples something that is not an inductor; skipped",
                    c.name
                );
                self.warn(c.line, text);
                continue;
            }
            for (n, &a) in found.iter().enumerate() {
                for &b in &found[n + 1..] {
                    if a != b {
                        sets.join(a, b);
                        pairs.insert((a.min(b), a.max(b)), (c.k, which));
                    }
                }
            }
        }
        let mut coupled: Vec<usize> = pairs.keys().flat_map(|&(a, b)| [a, b]).collect();
        coupled.sort_unstable();
        coupled.dedup();
        // In the order of each set's first inductor, so names come out the
        // same every time.
        let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut first_of: HashMap<usize, usize> = HashMap::new();
        for i in coupled {
            let first = *first_of.entry(sets.find(i)).or_insert(i);
            members.entry(first).or_default().push(i);
        }

        let mut taken: HashSet<String> = self
            .parts
            .iter()
            .map(|p| p.designator.to_ascii_lowercase())
            .collect();
        // What takes each coupled inductor's place: a transformer, or nothing.
        let mut replaced: HashMap<usize, Option<Pending>> = HashMap::new();
        for coils in members.into_values() {
            // The first `K` line that couples any two of them.
            let which = coils
                .iter()
                .enumerate()
                .flat_map(|(n, &a)| coils[n + 1..].iter().map(move |&b| (a, b)))
                .filter_map(|pair| pairs.get(&pair))
                .map(|&(_, which)| which)
                .min()
                .expect("a set has a coupling");
            let c = &couplings[which];
            let Some((kind, nets)) = transformer(&self.parts, &coils, &pairs) else {
                let names: Vec<&str> = coils
                    .iter()
                    .map(|&i| self.parts[i].designator.as_str())
                    .collect();
                let text = format!(
                    "{}: coupled inductors {} do not make a transformer Dunbrec has (two \
                     windings, or a primary and a centre-tapped secondary); imported uncoupled",
                    c.name,
                    names.join(", ")
                );
                self.warn(c.line, text);
                continue;
            };
            let has_current = |&i: &usize| {
                matches!(
                    self.parts[i].kind,
                    K::Inductor {
                        initial_current: Some(_),
                        ..
                    }
                )
            };
            if coils.iter().any(has_current) {
                let text = format!("{}: initial winding currents are not kept", c.name);
                self.warn(c.line, text);
            }
            let designator = transformer_name(c, &mut taken);
            for &i in &coils {
                replaced.insert(i, None);
            }
            replaced.insert(
                coils[0],
                Some(Pending {
                    designator,
                    kind,
                    nets,
                }),
            );
        }
        self.parts = std::mem::take(&mut self.parts)
            .into_iter()
            .enumerate()
            .filter_map(|(i, part)| replaced.remove(&i).unwrap_or(Some(part)))
            .collect();
    }

    /// Give every MOSFET the size SPICE would: what its line states, else
    /// what its model gives, else `default`. Dunbrec takes a size its model
    /// does not give to be 1. Where the lines state nothing the size goes on
    /// the model itself; one that states another size gets a copy.
    fn apply_mos_geometry(&mut self, default: [f64; 2]) {
        const SIZE: [&str; 2] = ["W", "L"];
        let geometry = std::mem::take(&mut self.mos_geometry);
        let originals = self.models.clone();
        let wanted = |base: &DeviceModel, stated: [Option<f64>; 2]| {
            [0, 1].map(|i| {
                stated[i]
                    .or_else(|| base.params.get(SIZE[i]).copied())
                    .unwrap_or(default[i])
            })
        };
        let size_of = |m: &DeviceModel| SIZE.map(|p| m.get_or(p, 1.0));
        let resize = |m: &mut DeviceModel, size: [f64; 2]| {
            for (p, v) in SIZE.into_iter().zip(size) {
                if m.get_or(p, 1.0) != v {
                    m.set(p, v);
                }
            }
        };
        for (_, model, w, l) in &geometry {
            if w.is_none()
                && l.is_none()
                && let Some(base) = originals.get(model)
            {
                let mut sized = base.clone();
                resize(&mut sized, wanted(base, [None, None]));
                self.models.insert(sized);
            }
        }
        for (index, model, w, l) in geometry {
            if w.is_none() && l.is_none() {
                continue;
            }
            let (Some(base), Some(now)) = (originals.get(&model), self.models.get(&model)) else {
                continue;
            };
            let size = wanted(base, [w, l]);
            if size == size_of(now) {
                continue;
            }
            let mut sized = base.clone();
            sized.name = format!("{model}_{}", self.parts[index].designator);
            resize(&mut sized, size);
            if let K::Mosfet { model, .. } = &mut self.parts[index].kind {
                model.clone_from(&sized.name);
            }
            self.models.insert(sized);
        }
    }
}

/// Disjoint sets of part numbers.
struct Sets(Vec<usize>);

impl Sets {
    fn find(&mut self, mut x: usize) -> usize {
        while self.0[x] != x {
            self.0[x] = self.0[self.0[x]];
            x = self.0[x];
        }
        x
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[b] = a;
    }
}

/// For each pair of coupled parts, the lower number first: the coupling, and
/// which `K` line gave it.
type Pairs = HashMap<(usize, usize), (f64, usize)>;

/// The transformer that the inductors `coils` (in the order read) make with
/// the couplings of their `pairs`, and the net of each of its pins.
fn transformer(parts: &[Pending], coils: &[usize], pairs: &Pairs) -> Option<(K, Vec<String>)> {
    let inductance = |i: usize| match parts[i].kind {
        K::Inductor { inductance, .. } if inductance > 0.0 && inductance.is_finite() => {
            Some(inductance)
        }
        _ => None,
    };
    let coupling = |a: usize, b: usize| pairs.get(&(a.min(b), a.max(b))).map(|&(k, _)| k);
    let net = |i: usize, end: usize| parts[i].nets[end].clone();
    let make = |primary: f64, secondary: f64, k: f64, centre_tapped| K::Transformer {
        ratio: (primary / secondary).sqrt(),
        primary_inductance: primary,
        coupling: k.abs(),
        primary_resistance: 0.0,
        secondary_resistance: 0.0,
        centre_tapped,
    };
    match *coils {
        [p, s] => {
            let k = coupling(p, s)?;
            // A negative coupling is a winding connected the other way round.
            let [top, bottom] = if k < 0.0 { [1, 0] } else { [0, 1] };
            let kind = make(inductance(p)?, inductance(s)?, k, false);
            let nets = vec![net(p, 0), net(p, 1), net(s, top), net(s, bottom)];
            Some((kind, nets))
        }
        [x, y, z] => {
            let k = coupling(x, y)?;
            let alike = |other: Option<f64>| other.is_some_and(|o| (o - k).abs() <= 1e-9);
            if k < 0.0 || !alike(coupling(x, z)) || !alike(coupling(y, z)) {
                return None;
            }
            // Two equal windings in series, end to start, are the halves of
            // the secondary; the other is the primary.
            [(x, y, z), (y, x, z), (z, x, y)]
                .into_iter()
                .find_map(|(p, a, b)| {
                    let (half, other) = (inductance(a)?, inductance(b)?);
                    if (half - other).abs() > 1e-6 * half {
                        return None;
                    }
                    let (s1, s2) = [(a, b), (b, a)]
                        .into_iter()
                        .find(|&(s1, s2)| parts[s1].nets[1] == parts[s2].nets[0])?;
                    // Each half has half the turns of the whole.
                    let kind = make(inductance(p)?, 4.0 * half, k, true);
                    let nets = vec![net(p, 0), net(p, 1), net(s1, 0), net(s1, 1), net(s2, 1)];
                    Some((kind, nets))
                })
        }
        _ => None,
    }
}

/// A designator for the transformer a `K` line makes, from the line's name:
/// "T1" for `KT1`, `K1` or `KT1_2`. Adds it to those `taken`.
fn transformer_name(c: &Coupling, taken: &mut HashSet<String>) -> String {
    let mut stem = &c.name[1..];
    if let Some((before, number)) = stem.rsplit_once('_')
        && !before.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        stem = before;
    }
    let t = if stem.starts_with(['t', 'T']) {
        ""
    } else {
        "T"
    };
    let dot = if c.prefix.is_empty() { "" } else { "." };
    let wanted = format!("{}{dot}{t}{stem}", c.prefix);
    let mut name = wanted.clone();
    let mut again = 1;
    while !taken.insert(name.to_ascii_lowercase()) {
        again += 1;
        name = format!("{wanted}_{again}");
    }
    name
}

/// The width and length (m) SPICE gives a MOSFET whose line and model state
/// none: 100 µm, or what `.options defw=` and `defl=` say. In a netlist
/// Dunbrec exported it is 1: those it writes now state every size, and older
/// ones left out the size where Dunbrec meant 1.
fn default_mos_size(text: &str, lines: &[Line]) -> [f64; 2] {
    if text
        .lines()
        .nth(1)
        .is_some_and(|l| l.starts_with("* Exported by Dunbrec "))
    {
        return [1.0, 1.0];
    }
    let mut size = [1e-4, 1e-4];
    for line in outside_chips(lines) {
        let t = tokens(&line.text);
        if !t.first().is_some_and(|f| {
            f.eq_ignore_ascii_case(".options") || f.eq_ignore_ascii_case(".option")
        }) {
            continue;
        }
        for (key, value) in t.iter().filter_map(|word| word.split_once('=')) {
            let at = ["defw", "defl"]
                .iter()
                .position(|k| key.eq_ignore_ascii_case(k));
            if let (Some(at), Ok(v)) = (at, parse_spice(value)) {
                size[at] = v;
            }
        }
    }
    size
}

/// Read a SPICE netlist.
///
/// # Errors
///
/// If an element is short of fields or has a value that cannot be read, a
/// subcircuit is not defined or is used with the wrong number of nodes, or the
/// netlist is larger than Dunbrec imports. Lines that are only unsupported are
/// warnings instead.
pub fn import(text: &str) -> Result<SpiceImport, SpiceError> {
    let (title, lines) = logical_lines(text);
    let mut imp = Importer {
        subckts: HashMap::new(),
        parts: Vec::new(),
        current_controlled: Vec::new(),
        mos_geometry: Vec::new(),
        couplings: Vec::new(),
        models: ModelLibrary::new(),
        directives: Vec::new(),
        warnings: Vec::new(),
        expanded: 0,
    };
    // Models may follow the elements that use them: read them first.
    for line in outside_chips(&lines) {
        let t = tokens(&line.text);
        if t.first().is_some_and(|f| f.eq_ignore_ascii_case(".model")) {
            imp.model(&t, line.number);
        }
    }
    imp.lines(&lines, "", &HashMap::new(), 0)?;
    imp.resolve_current_controlled()?;
    imp.apply_mos_geometry(default_mos_size(text, &lines));
    // Last, as it takes parts out, and the steps above count them.
    imp.make_transformers();

    // Polarity of transistors whose model appeared after them was guessed
    // as N; fix it now all models are known.
    for p in &mut imp.parts {
        match &mut p.kind {
            K::Bjt { polarity, model } => {
                if let Some(m) = imp.models.get(model) {
                    *polarity = if m.kind == ModelKind::Pnp {
                        Polarity::P
                    } else {
                        Polarity::N
                    };
                }
            }
            K::Mosfet { polarity, model } => {
                if let Some(m) = imp.models.get(model) {
                    *polarity = if m.kind == ModelKind::Pmos {
                        Polarity::P
                    } else {
                        Polarity::N
                    };
                }
            }
            K::Jfet { polarity, model } => {
                if let Some(m) = imp.models.get(model) {
                    *polarity = if m.kind == ModelKind::Pjf {
                        Polarity::P
                    } else {
                        Polarity::N
                    };
                }
            }
            _ => {}
        }
    }

    let parts = imp
        .parts
        .into_iter()
        .map(|p| Part {
            designator: p.designator,
            kind: p.kind,
            nets: p.nets,
            position: None,
            rotation: Rotation::R0,
        })
        .collect();
    Ok(SpiceImport {
        title,
        parts,
        models: imp.models,
        directives: imp.directives,
        warnings: imp.warnings,
    })
}

/// The text with a title line, which a model file that starts with its
/// `.subckt` does not have.
fn titled(text: &str) -> std::borrow::Cow<'_, str> {
    let first = text.lines().next().unwrap_or("").trim_start();
    if first.to_ascii_lowercase().starts_with(".subckt") {
        format!("model file\n{text}").into()
    } else {
        text.into()
    }
}

/// The subcircuits a SPICE file defines, by name as written, with how many
/// pins each has. Those inside another are not listed: they are its own.
#[must_use]
pub fn subcircuit_names(text: &str) -> Vec<(String, usize)> {
    let (_, lines) = logical_lines(&titled(text));
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let t = tokens(&lines[i].text);
        if t.len() >= 2 && t[0].eq_ignore_ascii_case(".subckt") {
            out.push((t[1].clone(), ports(&t).len()));
            i = block_end(&lines, i) + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// A subcircuit of a SPICE file as a part: the one called `name`, or the first
/// if none is asked for. Subcircuits inside it are flattened into it.
///
/// # Errors
///
/// If there is no such subcircuit, an element of it cannot be read, or it is
/// too large to be a part.
pub fn import_subcircuit(text: &str, name: Option<&str>) -> Result<Subcircuit, SpiceError> {
    let (_, lines) = logical_lines(&titled(text));
    let fail = |message: String| SpiceError { line: 0, message };
    let mut imp = Importer {
        subckts: HashMap::new(),
        parts: Vec::new(),
        current_controlled: Vec::new(),
        mos_geometry: Vec::new(),
        couplings: Vec::new(),
        models: ModelLibrary::new(),
        directives: Vec::new(),
        warnings: Vec::new(),
        expanded: 0,
    };
    for line in outside_chips(&lines) {
        let t = tokens(&line.text);
        if t.first().is_some_and(|f| f.eq_ignore_ascii_case(".model")) {
            imp.model(&t, line.number);
        }
    }
    imp.define(&lines);
    let wanted = match name {
        Some(n) => n.to_string(),
        None => subcircuit_names(text)
            .into_iter()
            .next()
            .map(|(n, _)| n)
            .ok_or_else(|| fail("the file defines no subcircuit".into()))?,
    };
    let key = wanted.to_ascii_lowercase();
    let sub = imp
        .subckts
        .get(&key)
        .ok_or_else(|| fail(format!("the file defines no subcircuit '{wanted}'")))?;
    let (ports, body) = (sub.ports.clone(), sub.body.clone());
    let identity: HashMap<String, String> = ports.iter().map(|p| (p.clone(), p.clone())).collect();
    imp.lines(&body, "", &identity, 0)?;
    imp.resolve_current_controlled()?;
    imp.make_transformers();

    // Polarity of transistors whose model appeared after them was guessed as
    // N: fix it now the models are known.
    for p in &mut imp.parts {
        match &mut p.kind {
            K::Bjt { polarity, model } => {
                if let Some(m) = imp.models.get(model) {
                    *polarity = if m.kind == ModelKind::Pnp {
                        Polarity::P
                    } else {
                        Polarity::N
                    };
                }
            }
            K::Mosfet { polarity, model } => {
                if let Some(m) = imp.models.get(model) {
                    *polarity = if m.kind == ModelKind::Pmos {
                        Polarity::P
                    } else {
                        Polarity::N
                    };
                }
            }
            K::Jfet { polarity, model } => {
                if let Some(m) = imp.models.get(model) {
                    *polarity = if m.kind == ModelKind::Pjf {
                        Polarity::P
                    } else {
                        Polarity::N
                    };
                }
            }
            _ => {}
        }
    }
    let net = |n: &str| {
        if n == "0" {
            n.to_string()
        } else {
            n.to_ascii_lowercase()
        }
    };
    let elements: Vec<SubcircuitElement> = imp
        .parts
        .iter()
        .map(|p| SubcircuitElement {
            name: p.designator.clone(),
            kind: p.kind.clone(),
            nodes: p.nets.iter().map(|n| net(n)).collect(),
        })
        .collect();
    // The models its elements use.
    let mut models = ModelLibrary::new();
    for e in &elements {
        if let Some(m) = e.kind.model_name().and_then(|n| imp.models.get(n)) {
            models.insert(m.clone());
        }
    }
    let spice = block_text(&imp.subckts, &lines, &key);
    let part = Subcircuit::new(wanted, ports, elements, models, spice);
    part.check().map_err(|why| fail(why.to_string()))?;
    Ok(part)
}

/// The definition of the subcircuit `key` as text, with those it uses first.
fn block_text(subckts: &HashMap<String, Subckt>, lines: &[Line], key: &str) -> String {
    fn visit(
        subckts: &HashMap<String, Subckt>,
        names: &HashMap<String, String>,
        key: &str,
        done: &mut Vec<String>,
        out: &mut String,
    ) {
        if done.iter().any(|d| d == key) {
            return;
        }
        done.push(key.to_string());
        let Some(sub) = subckts.get(key) else { return };
        // Those it calls: the last word of an X line.
        for line in &sub.body {
            let t = tokens(&line.text);
            if t.first().is_some_and(|f| f.starts_with(['X', 'x']))
                && let Some(called) = t[1..].iter().take_while(|a| !a.contains('=')).last()
            {
                visit(subckts, names, &called.to_ascii_lowercase(), done, out);
            }
        }
        let name = names.get(key).map_or(key, String::as_str);
        out.push_str(&format!(".subckt {name} {}\n", sub.ports.join(" ")));
        for line in &sub.body {
            out.push_str(&line.text);
            out.push('\n');
        }
        out.push_str(&format!(".ends {name}\n"));
    }
    // Names as written, which the map's keys have lost.
    let names: HashMap<String, String> = lines
        .iter()
        .map(|l| tokens(&l.text))
        .filter(|t| t.len() >= 2 && t[0].eq_ignore_ascii_case(".subckt"))
        .map(|t| (t[1].to_ascii_lowercase(), t[1].clone()))
        .collect();
    let mut out = String::new();
    visit(subckts, &names, key, &mut Vec::new(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::build_netlist;

    #[test]
    fn poly_sources_are_skipped_with_a_warning() {
        let back = import(
            "poly
             R1 a 0 1k
             E1 b 0 POLY(2) (a,0) (c,0) 0 .5 .5
             G1 b 0 poly(1) a 0 0 1m
             F1 b 0 POLY(2) v1 v2 0 1 1
             H1 b 0 POLY(1) v1 0 1k
",
        )
        .unwrap();
        assert_eq!(back.parts.len(), 1);
        assert_eq!(back.warnings.len(), 4, "{:?}", back.warnings);
        assert!(back.warnings[0].starts_with("line 3: E1: POLY"));
    }

    #[test]
    fn subcircuits_may_follow_their_use() {
        let back = import(
            "later\n\
             X1 a 0 outer\n\
             .subckt outer p n\n\
             X2 p n inner\n\
             .subckt inner p n\n\
             R1 p n 1k\n\
             .ends\n\
             .ends\n",
        )
        .unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.parts.len(), 1);
        assert_eq!(back.parts[0].designator, "X1.X2.R1");
        assert_eq!(back.parts[0].nets, vec!["a", "0"]);
    }

    #[test]
    fn only_an_unchanged_chip_model_becomes_the_chip() {
        let model = chip_subckt(&K::Lm7805).unwrap().1;
        let deck = |model: &str| format!("chip\nXU1 in 0 out LM7805\n{model}");
        // Case and spacing make no difference.
        let shouted = import(&deck(&model.to_uppercase().replace(' ', "  "))).unwrap();
        assert_eq!(shouted.parts.len(), 1);
        assert_eq!(shouted.parts[0].kind, K::Lm7805);
        assert_eq!(shouted.parts[0].designator, "U1");
        // With a resistor of its own added, it is read as it is written.
        let edited = model.replace(".ends", "RMINE out 0 1k\n.ends");
        let back = import(&deck(&edited)).unwrap();
        assert!(back.parts.len() > 1);
        assert!(back.parts.iter().any(|p| p.designator == "XU1.RMINE"));
        assert!(!back.models.is_empty());
    }

    fn part<'a>(imp: &'a SpiceImport, des: &str) -> &'a Part {
        imp.parts
            .iter()
            .find(|p| p.designator == des)
            .unwrap_or_else(|| panic!("no {des}"))
    }

    #[test]
    fn basic_elements_and_values() {
        let imp = import(
            "Voltage divider\n\
             * a comment\n\
             V1 in 0 DC 10\n\
             R1 in out 4k7 ; inline comment\n\
             R2 out 0\n\
             + 10MEG\n\
             C1 out 0 1u IC=2.5\n\
             L1 out 0 1m\n\
             .tran 1u 1m\n\
             .end\n",
        )
        .unwrap();
        assert_eq!(imp.title, "Voltage divider");
        assert_eq!(part(&imp, "R1").kind, K::Resistor { resistance: 4700.0 });
        assert_eq!(part(&imp, "R2").kind, K::Resistor { resistance: 10e6 });
        assert_eq!(part(&imp, "R1").nets, vec!["in", "out"]);
        assert_eq!(
            part(&imp, "C1").kind,
            K::Capacitor {
                capacitance: 1e-6,
                initial_voltage: Some(2.5)
            }
        );
        assert_eq!(
            part(&imp, "V1").kind,
            K::VoltageSource {
                waveform: Waveform::Dc(10.0)
            }
        );
        assert_eq!(imp.directives, vec![".tran 1u 1m"]);
        assert!(imp.warnings.is_empty(), "{:?}", imp.warnings);
    }

    #[test]
    fn source_waveforms() {
        let imp = import(
            "sources\n\
             V1 a 0 SIN(0 1 1k)\n\
             V2 b 0 PULSE(0 5 1u 10n 10n 0.5m 1m)\n\
             V3 c 0 PWL(0 0 1m 5 2m 0)\n\
             V4 d 0 DC 3 AC 1\n\
             I1 0 e 2m\n\
             V5 f 0 dc=1.5\n",
        )
        .unwrap();
        assert!(matches!(
            part(&imp, "V1").kind,
            K::VoltageSource { waveform: Waveform::Sine { amplitude, frequency, .. } } if amplitude == 1.0 && frequency == 1e3
        ));
        assert!(matches!(
            part(&imp, "V2").kind,
            K::VoltageSource { waveform: Waveform::Pulse { v2, period, .. } } if v2 == 5.0 && period == 1e-3
        ));
        assert_eq!(
            part(&imp, "V3").kind,
            K::VoltageSource {
                waveform: Waveform::Pwl(vec![(0.0, 0.0), (1e-3, 5.0), (2e-3, 0.0)])
            }
        );
        assert_eq!(
            part(&imp, "V4").kind,
            K::VoltageSource {
                waveform: Waveform::Dc(3.0)
            }
        );
        assert_eq!(
            part(&imp, "I1").kind,
            K::CurrentSource {
                waveform: Waveform::Dc(2e-3)
            }
        );
        assert_eq!(part(&imp, "I1").nets, vec!["0", "e"]);
        // "dc=1.5" is not standard SPICE: reported, not silently misread.
        assert_eq!(
            part(&imp, "V5").kind,
            K::VoltageSource {
                waveform: Waveform::Dc(0.0)
            }
        );
        assert_eq!(imp.warnings.len(), 1, "{:?}", imp.warnings);
    }

    #[test]
    fn models_semiconductors_and_late_models() {
        let imp = import(
            "amp\n\
             Q1 c b e QP\n\
             M1 d g s s MN W=10u L=2u\n\
             D1 a k DX\n\
             .model QP PNP(IS=1e-14 BF=150)\n\
             .model MN NMOS (VTO = 1.5 KP=2e-5)\n\
             .model DX D IS=2.52n RS=.568\n",
        )
        .unwrap();
        assert_eq!(
            part(&imp, "Q1").kind,
            K::Bjt {
                polarity: Polarity::P,
                model: "QP".into()
            }
        );
        assert_eq!(imp.models.get("qp").unwrap().get_or("BF", 0.0), 150.0);
        assert_eq!(imp.models.get("MN").unwrap().get_or("VTO", 0.0), 1.5);
        assert_eq!(imp.models.get("DX").unwrap().get_or("RS", 0.0), 0.568);
        // The MOSFET got its own sized copy of the model.
        let K::Mosfet { model, polarity } = &part(&imp, "M1").kind else {
            panic!()
        };
        assert_eq!(*polarity, Polarity::N);
        let sized = imp.models.get(model).unwrap();
        assert_eq!(sized.get_or("W", 0.0), 10e-6);
        assert_eq!(sized.get_or("KP", 0.0), 2e-5);
    }

    #[test]
    fn a_mosfet_with_no_size_gets_the_one_spice_would_give() {
        // The size each MOSFET of `deck` ends up with, and its model's name.
        let sizes = |deck: &str| -> Vec<(String, f64, f64)> {
            let imp = import(deck).unwrap();
            imp.parts
                .iter()
                .filter_map(|p| match &p.kind {
                    K::Mosfet { model, .. } => {
                        let m = imp.models.get(model).unwrap();
                        Some((model.clone(), m.get_or("W", 1.0), m.get_or("L", 1.0)))
                    }
                    _ => None,
                })
                .collect()
        };
        let size = |model: &str, w: f64, l: f64| (model.to_string(), w, l);
        let plain = "t\nM1 d g 0 0 MN\n.model MN NMOS(KP=1m)\n";
        assert_eq!(sizes(plain), [size("MN", 1e-4, 1e-4)]);
        // What the line leaves out comes from the model, then from 100 um.
        let partly = "t\nM1 d g 0 0 MN\nM2 d g 0 0 MN W=20u\n\
                      .model MN NMOS(KP=1m L=5u)\n";
        assert_eq!(
            sizes(partly),
            [size("MN", 1e-4, 5e-6), size("MN_M2", 20e-6, 5e-6)]
        );
        // The netlist's own defaults.
        let options = "t\nM1 d g 0 0 MN\n.options defw=30u defl=3u\n\
                       .model MN NMOS(KP=1m)\n";
        assert_eq!(sizes(options), [size("MN", 30e-6, 3e-6)]);
        // An export of Dunbrec's from before it stated every size meant 1.
        let old = "t\n* Exported by Dunbrec 0.11.0\nM1 d g 0 0 MN\n\
                   .model MN NMOS(KP=1m)\n";
        assert_eq!(sizes(old), [size("MN", 1.0, 1.0)]);
    }

    #[test]
    fn subcircuits_are_flattened() {
        let imp = import(
            "subckt test\n\
             .subckt divider top mid\n\
             R1 top mid 1k\n\
             R2 mid 0 1k\n\
             .ends divider\n\
             V1 in 0 10\n\
             X1 in a divider\n\
             X2 a b divider\n",
        )
        .unwrap();
        assert_eq!(part(&imp, "X1.R1").nets, vec!["in", "a"]);
        assert_eq!(part(&imp, "X1.R2").nets, vec!["a", "0"]);
        assert_eq!(part(&imp, "X2.R1").nets, vec!["a", "b"]);
        assert_eq!(imp.parts.len(), 5);
    }

    #[test]
    fn current_controlled_sources_get_a_sensor() {
        let imp = import(
            "cccs\n\
             V1 in 0 1\n\
             VSENSE in s 0\n\
             R1 s 0 1k\n\
             F1 x 0 VSENSE 2\n\
             RL x 0 1k\n",
        )
        .unwrap();
        // VSENSE now ends at the sensor node; F1 senses from there to s.
        assert_eq!(part(&imp, "VSENSE").nets, vec!["in", "F1#sense"]);
        assert_eq!(part(&imp, "F1").nets, vec!["x", "0", "F1#sense", "s"]);

        // And it simulates as SPICE would: Vx = -2 V.
        let s = imp.to_schematic();
        let netlist = build_netlist(&s);
        assert!(netlist.diagnostics.is_empty(), "{:?}", netlist.diagnostics);
        let c = dunbrec_sim::Circuit::from_netlist(&netlist, &s.models).unwrap();
        let op = dunbrec_sim::operating_point(&c).unwrap();
        assert!((op.voltage_by_name("x").unwrap() + 2.0).abs() < 1e-9);
    }

    #[test]
    fn unsupported_things_warn_and_errors_have_line_numbers() {
        let imp = import(
            "warnings\n\
             .include models.lib\n\
             .param rval=1k\n\
             B1 a 0 V=1\n\
             R1 a 0 1k\n\
             .control\n\
             run\n\
             .endc\n",
        )
        .unwrap();
        assert_eq!(imp.parts.len(), 1);
        assert_eq!(imp.warnings.len(), 4, "{:?}", imp.warnings);

        let err = import("bad\nR1 a 0 {rval}\n").unwrap_err();
        assert_eq!(err.line, 2);
        let err = import("bad\nR1 a 0\n").unwrap_err();
        assert!(err.message.contains("expected"));
        let err = import("bad\nX1 a b nosuch\n").unwrap_err();
        assert!(err.message.contains("not defined"));
    }

    /// Subcircuits `levels` deep, each using the one below twice, over a
    /// bottom one holding `leaf`.
    fn doubling(levels: usize, leaf: &str) -> String {
        let mut text = format!("doubling\n.subckt s0 a b\n{leaf}.ends\n");
        for n in 1..=levels {
            let below = n - 1;
            text += &format!(".subckt s{n} a b\nX1 a b s{below}\nX2 a b s{below}\n.ends\n");
        }
        text + &format!("X1 in 0 s{levels}\n")
    }

    #[test]
    fn the_number_of_parts_is_limited() {
        let flat = |parts: usize| {
            let lines: String = (0..parts).map(|n| format!("R{n} a 0 1k\n")).collect();
            import(&format!("flat\n{lines}"))
        };
        assert_eq!(flat(MAX_PARTS).unwrap().parts.len(), MAX_PARTS);
        let err = flat(MAX_PARTS + 1).unwrap_err();
        assert_eq!(err.line, MAX_PARTS + 2);
        assert!(err.message.contains("more than 5000 parts"), "{err}");
        // A few levels are a few parts; many are too many.
        assert_eq!(import(&doubling(3, "R1 a b 1k\n")).unwrap().parts.len(), 8);
        let err = import(&doubling(20, "R1 a b 1k\n")).unwrap_err();
        assert!(err.message.contains("parts"), "{err}");
    }

    #[test]
    fn subcircuits_that_expand_without_end_are_refused() {
        // They make no parts at all, so only the expanding can be limited.
        for leaf in ["", "* nothing\n.param x=1\n"] {
            let err = import(&doubling(20, leaf)).unwrap_err();
            assert!(err.message.contains("expand"), "{err}");
        }
        assert!(import(&doubling(8, "")).unwrap().parts.is_empty());
    }

    #[test]
    fn a_subcircuit_use_with_no_name_is_refused() {
        let err = import("t\nX1 a=1\n").unwrap_err();
        assert_eq!(err.line, 2);
        assert!(err.message.contains("name is missing"), "{err}");
    }

    #[test]
    fn coupled_inductors_become_transformers() {
        let imp = import(
            "transformers\n\
             K1 LP LS 0.99\n\
             LP in 0 1\n\
             LS a b 10m\n\
             R1 a b 1k\n\
             L3 in c 4\n\
             L4 d e 1\n\
             KT7 L3 L4 -1\n\
             .subckt tapped p s1 ct s2\n\
             LA s1 ct 1\n\
             LB ct s2 1\n\
             LC p 0 16\n\
             KT1_1 LC LA 0.9\n\
             KT1_2 LC LB 0.9\n\
             KT1_3 LA LB 0.9\n\
             .ends\n\
             X1 in x y z tapped\n",
        )
        .unwrap();
        assert!(imp.warnings.is_empty(), "{:?}", imp.warnings);
        let names: Vec<&str> = imp.parts.iter().map(|p| p.designator.as_str()).collect();
        assert_eq!(names, ["T1", "R1", "T7", "X1.T1"]);
        let values = |name: &str| match part(&imp, name).kind {
            K::Transformer {
                ratio,
                primary_inductance,
                coupling,
                centre_tapped,
                ..
            } => (ratio, primary_inductance, coupling, centre_tapped),
            ref other => panic!("{other:?}"),
        };
        assert_eq!(values("T1"), (10.0, 1.0, 0.99, false));
        assert_eq!(part(&imp, "T1").nets, ["in", "0", "a", "b"]);
        // A negative coupling turns the secondary round.
        assert_eq!(values("T7"), (2.0, 4.0, 1.0, false));
        assert_eq!(part(&imp, "T7").nets, ["in", "c", "e", "d"]);
        assert_eq!(values("X1.T1"), (2.0, 16.0, 0.9, true));
        assert_eq!(part(&imp, "X1.T1").nets, ["in", "0", "x", "y", "z"]);
    }

    #[test]
    fn couplings_that_make_no_transformer_are_reported() {
        let coils = "L1 a 0 1\nL2 b 0 1\nL3 c 0 1\nR1 a 0 1\n";
        for couplings in [
            // Three windings that are not a tapped secondary, or only chained.
            "K1 L1 L2 L3 0.9\n",
            "K1 L1 L2 0.9\nK2 L2 L3 0.9\n",
            // Not inductors, too much, none at all, and a core model.
            "K1 L1 R1 0.9\n",
            "K1 L1 L2 1.5\n",
            "K1 L1 L2 0\n",
            "K1 L1 L2 core\n",
        ] {
            let imp = import(&format!("t\n{coils}{couplings}")).unwrap();
            assert_eq!(imp.parts.len(), 4, "{couplings}: {:?}", imp.parts);
            assert_eq!(imp.warnings.len(), 1, "{couplings}: {:?}", imp.warnings);
        }
    }

    #[test]
    fn imported_circuit_simulates() {
        let imp = import(
            "diode clamp\n\
             V1 in 0 5\n\
             R1 in a 1k\n\
             D1 a 0 D1N\n\
             .model D1N D(IS=1e-14)\n",
        )
        .unwrap();
        let s = imp.to_schematic();
        let netlist = build_netlist(&s);
        assert!(netlist.diagnostics.is_empty(), "{:?}", netlist.diagnostics);
        let c = dunbrec_sim::Circuit::from_netlist(&netlist, &s.models).unwrap();
        let op = dunbrec_sim::operating_point(&c).unwrap();
        let va = op.voltage_by_name("a").unwrap();
        assert!(va > 0.6 && va < 0.75, "{va}");
    }
}
