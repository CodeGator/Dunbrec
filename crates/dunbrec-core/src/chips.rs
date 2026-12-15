//! The circuits inside some chips, from which both the simulator's model and
//! the SPICE subcircuit are made, so the two cannot differ.
//!
//! They are Dunbrec's own, built from the figures in the makers' data sheets,
//! and hold none of the makers' model files. (The uA741 is older: its model is
//! the published Boyle one, in [`crate::schematic`] and in the simulator.)

use std::fmt::Write;

use crate::models::{DeviceModel, ModelKind};
use crate::schematic::{ComponentKind, ConnectorForm, Plug, Polarity, RegulatorPart, Waveform};

/// One element of a chip's circuit. Its nodes are the chip's ports, `"0"`
/// (ground) or internal nets. The name starts with the SPICE type letter.
#[derive(Debug, Clone)]
pub struct ChipElement {
    pub name: &'static str,
    pub kind: ComponentKind,
    pub nodes: Vec<&'static str>,
}

/// The circuit inside a chip.
#[derive(Debug, Clone)]
pub struct ChipCircuit {
    /// Name of its SPICE subcircuit.
    pub name: &'static str,
    /// The comment above the subcircuit.
    pub title: &'static str,
    /// The nets that are the chip's pins, in
    /// [`ComponentKind::pins`](crate::schematic::ComponentKind::pins) order.
    pub ports: &'static [&'static str],
    pub elements: Vec<ChipElement>,
    pub models: Vec<DeviceModel>,
}

impl ChipCircuit {
    fn add(&mut self, name: &'static str, kind: ComponentKind, nodes: &[&'static str]) {
        assert_eq!(nodes.len(), kind.pins().len(), "{name}: wrong node count");
        self.elements.push(ChipElement {
            name,
            kind,
            nodes: nodes.to_vec(),
        });
    }

    fn r(&mut self, name: &'static str, a: &'static str, b: &'static str, ohms: f64) {
        self.add(name, ComponentKind::Resistor { resistance: ohms }, &[a, b]);
    }

    fn c(&mut self, name: &'static str, a: &'static str, b: &'static str, farads: f64) {
        let kind = ComponentKind::Capacitor {
            capacitance: farads,
            initial_voltage: None,
        };
        self.add(name, kind, &[a, b]);
    }

    /// DC voltage source: V(p) - V(n) = volts.
    fn v(&mut self, name: &'static str, p: &'static str, n: &'static str, volts: f64) {
        let waveform = Waveform::Dc(volts);
        self.add(name, ComponentKind::VoltageSource { waveform }, &[p, n]);
    }

    /// DC current source, drawing `amps` from `from` and giving it to `to`.
    fn i(&mut self, name: &'static str, from: &'static str, to: &'static str, amps: f64) {
        let waveform = Waveform::Dc(amps);
        self.add(name, ComponentKind::CurrentSource { waveform }, &[from, to]);
    }

    fn diode(
        &mut self,
        name: &'static str,
        anode: &'static str,
        cathode: &'static str,
        model: &str,
    ) {
        let model = model.to_string();
        self.add(name, ComponentKind::Diode { model }, &[anode, cathode]);
    }

    fn bjt(
        &mut self,
        name: &'static str,
        polarity: Polarity,
        [c, b, e]: [&'static str; 3],
        model: &str,
    ) {
        let kind = ComponentKind::Bjt {
            polarity,
            model: model.to_string(),
        };
        self.add(name, kind, &[c, b, e]);
    }

    /// The circuit as a SPICE `.subckt` with its models.
    pub fn spice(&self) -> String {
        use ComponentKind as K;
        let mut text = format!(
            "* {}\n.subckt {} {}\n",
            self.title,
            self.name,
            self.ports.join(" ")
        );
        for e in &self.elements {
            let (name, n) = (e.name, &e.nodes);
            let _ = match &e.kind {
                K::Resistor { resistance: v } => {
                    writeln!(text, "{name} {} {} {v:e}", n[0], n[1])
                }
                K::Capacitor { capacitance: v, .. } => {
                    writeln!(text, "{name} {} {} {v:e}", n[0], n[1])
                }
                K::VoltageSource {
                    waveform: Waveform::Dc(v),
                }
                | K::CurrentSource {
                    waveform: Waveform::Dc(v),
                } => writeln!(text, "{name} {} {} DC {v:e}", n[0], n[1]),
                K::Diode { model } => writeln!(text, "{name} {} {} {model}", n[0], n[1]),
                K::Bjt { model, .. } => {
                    let off = self
                        .models
                        .iter()
                        .any(|m| m.name == *model && m.params.contains_key("OFF"));
                    let off = if off { " OFF" } else { "" };
                    writeln!(text, "{name} {} {} {} {model}{off}", n[0], n[1], n[2])
                }
                K::Vcvs { gain: v }
                | K::Vccs {
                    transconductance: v,
                } => writeln!(text, "{name} {} {} {} {} {v:e}", n[0], n[1], n[2], n[3]),
                // SPICE senses a current in a voltage source.
                K::Cccs { gain: v } | K::Ccvs { transresistance: v } => writeln!(
                    text,
                    "V{name}_S {} {} DC 0\n{name} {} {} V{name}_S {v:e}",
                    n[2], n[3], n[0], n[1]
                ),
                other => unreachable!("{name}: no chip holds {other:?}"),
            };
        }
        for model in &self.models {
            let kind = match model.kind {
                ModelKind::Diode => "D",
                ModelKind::Npn => "NPN",
                ModelKind::Pnp => "PNP",
                other => unreachable!("{}: no chip holds {other:?}", model.name),
            };
            let params: Vec<String> = model
                .params
                .iter()
                .filter(|(k, _)| k.as_str() != "OFF")
                .map(|(k, v)| format!("{k}={v:e}"))
                .collect();
            let _ = writeln!(text, ".model {} {kind}({})", model.name, params.join(" "));
        }
        let _ = writeln!(text, ".ends {}", self.name);
        text
    }
}

// ----- op-amps -----

/// Pins of a single op-amp, as its circuits name them.
const OPAMP_PORTS: &[&str] = &["inp", "inn", "vp", "vn", "out"];

/// What a data sheet says of one amplifier, typically, at 25 °C and ±15 V (the
/// LM358's at 5 V and 15 V).
struct OpAmpFigures {
    name: &'static str,
    title: &'static str,
    diode_model: &'static str,
    transistor_model: &'static str,
    /// Gain-bandwidth product (Hz).
    bandwidth: f64,
    /// Slew rate (V/s).
    slew: f64,
    /// Open-loop voltage gain at DC.
    gain: f64,
    /// Input bias current (A).
    bias: f64,
    /// Supply current with no load (A).
    supply: f64,
    /// How far short of either supply the output stops (V).
    headroom: f64,
    /// For an amplifier made for a single supply: its inputs are PNP, and work
    /// down to the negative supply, and its output comes this close to it (V),
    /// with the model of the diode that holds it there.
    to_ground: Option<(f64, &'static str)>,
    /// Common-mode rejection (dB).
    rejection: f64,
    /// Output short-circuit current (A).
    short_circuit: f64,
    /// The two parts of the open-loop output resistance (Ω).
    output: (f64, f64),
    /// Differential input resistance (Ω), where the transistors' own is too
    /// high.
    input_resistance: Option<f64>,
    /// Diodes across the inputs, which hold them within a diode drop.
    input_diodes: bool,
}

/// TI SLOS080 (TL072C) for all but the short-circuit current, which it gives
/// only for the TL072H.
const TL072: OpAmpFigures = OpAmpFigures {
    name: "TL072",
    title: "TL072 operational amplifier, one of two (Dunbrec's model)",
    diode_model: "DTL072",
    transistor_model: "QTL072",
    bandwidth: 3e6,
    slew: 13e6,
    gain: 200e3,
    bias: 65e-12,
    supply: 1.4e-3,
    headroom: 1.5,
    to_ground: None,
    rejection: 100.0,
    short_circuit: 26e-3,
    output: (50.0, 75.0),
    input_resistance: None,
    input_diodes: false,
};

/// TI SLOS075. Bandwidth and slew rate are the long-published 10 MHz and
/// 9 V/µs of its description; its 2025 tables give 12 MHz and 5 V/µs.
const NE5532: OpAmpFigures = OpAmpFigures {
    name: "NE5532",
    title: "NE5532 operational amplifier, one of two (Dunbrec's model)",
    diode_model: "DNE5532",
    transistor_model: "QNE5532",
    bandwidth: 10e6,
    slew: 9e6,
    gain: 100e3,
    bias: 200e-9,
    supply: 4e-3,
    headroom: 2.0,
    to_ground: None,
    rejection: 100.0,
    short_circuit: 38e-3,
    output: (25.0, 25.0),
    input_resistance: Some(520e3),
    input_diodes: true,
};

/// TI SLOS068 (LM358). The output sinks as much as it sources, at any voltage:
/// the real one sinks very little within half a volt of the negative supply.
const LM358: OpAmpFigures = OpAmpFigures {
    name: "LM358",
    title: "LM358 operational amplifier, one of two (Dunbrec's model)",
    diode_model: "DLM358",
    transistor_model: "QLM358",
    bandwidth: 0.7e6,
    slew: 0.3e6,
    gain: 100e3,
    bias: 20e-9,
    supply: 500e-6,
    headroom: 1.5,
    to_ground: Some((0.005, "DLM358L")),
    rejection: 80.0,
    short_circuit: 40e-3,
    output: (150.0, 150.0),
    input_resistance: None,
    input_diodes: false,
};

/// The circuit of an op-amp other than the uA741, by part name. Chips with
/// the same amplifiers share one.
pub fn opamp_circuit(part: &str) -> Option<ChipCircuit> {
    match part.to_ascii_lowercase().as_str() {
        "tl072" | "tl071" | "tl074" => Some(boyle(&TL072)),
        "ne5532" | "ne5532a" | "sa5532" => Some(boyle(&NE5532)),
        "lm358" | "lm358a" | "lm158" | "lm258" | "lm2904" | "lm324" => Some(boyle(&LM358)),
        _ => None,
    }
}

/// A macromodel after Boyle et al. (IEEE JSSC, 1974), sized from `f`: an input
/// pair of transistors, whose tail current sets the slew rate, a gain stage
/// whose capacitor sets the bandwidth, and clamps for the output voltage and
/// current. Its net names are those of the published form.
fn boyle(f: &OpAmpFigures) -> ChipCircuit {
    use ComponentKind as K;
    /// kT/q at 27 °C (V).
    const VT: f64 = 0.025852;
    /// The compensation capacitor (F).
    const C2: f64 = 15e-12;
    /// The gain stage's resistance (Ω).
    const R2: f64 = 100e3;
    /// Gain of the clamps' feedback.
    const CLAMP: f64 = 10e6;
    /// Forward drop of a clamp diode at the currents it carries (V).
    const DROP: f64 = 0.6;

    let tail = f.slew * C2;
    let rc = 1.0 / (std::f64::consts::TAU * f.bandwidth * C2);
    let degeneration = rc - VT / (tail / 2.0);
    // A second pole, for about 20° of extra phase at the bandwidth.
    let c1 = C2 * 20f64.to_radians().tan() / 2.0;
    let ga = 1.0 / rc;
    let feedback = f.gain * rc / f.output.1;
    let swing = f.headroom + DROP;
    // A sharper diode, a tenth of the others' drop, lets the output come
    // right down to the negative supply.
    let low_swing = f.to_ground.map_or(swing, |(short, _)| short + DROP / 10.0);
    let limit = f.short_circuit * 1e3 - DROP;

    let (d, q) = (f.diode_model, f.transistor_model);
    let (polarity, kind) = match f.to_ground {
        None => (Polarity::N, ModelKind::Npn),
        Some(_) => (Polarity::P, ModelKind::Pnp),
    };
    let mut c = ChipCircuit {
        name: f.name,
        title: f.title,
        ports: OPAMP_PORTS,
        elements: Vec::new(),
        models: vec![
            DeviceModel::new(d, ModelKind::Diode)
                .with("IS", 800e-18)
                .with("RS", 1.0),
            DeviceModel::new(q, kind)
                .with("IS", 800e-18)
                .with("BF", tail / 2.0 / f.bias),
        ],
    };
    if let Some((_, name)) = f.to_ground {
        let low = DeviceModel::new(name, ModelKind::Diode)
            .with("IS", 800e-18)
            .with("N", 0.1);
        c.models.push(low);
    }
    // Input stage. The pair hangs from the positive supply when it is PNP,
    // and so reaches down to the negative one.
    c.bjt("Q1", polarity, ["11", "inn", "13"], q);
    c.bjt("Q2", polarity, ["12", "inp", "14"], q);
    let loads = if polarity == Polarity::N { "vp" } else { "vn" };
    c.r("RC1", loads, "11", rc);
    c.r("RC2", loads, "12", rc);
    c.c("C1", "11", "12", c1);
    c.r("RE1", "13", "10", degeneration);
    c.r("RE2", "14", "10", degeneration);
    match polarity {
        Polarity::N => c.i("IEE", "10", "vn", tail),
        Polarity::P => c.i("IEE", "vp", "10", tail),
    }
    c.r("REE", "10", "99", 200.0 / tail);
    c.r("RP", "vp", "vn", 30.0 / (f.supply - tail));
    if let Some(ohms) = f.input_resistance {
        c.r("RIN", "inp", "inn", ohms);
    }
    if f.input_diodes {
        c.diode("DIN1", "inp", "inn", d);
        c.diode("DIN2", "inn", "inp", d);
    }
    // Mid-supply reference: V(99) is halfway between the supplies.
    let half = || K::Vcvs { gain: 0.5 };
    c.add("EGND1", half(), &["99", "egnd", "vp", "0"]);
    c.add("EGND2", half(), &["egnd", "0", "vn", "0"]);
    // Gain stage with Miller compensation.
    let gm = |transconductance| K::Vccs { transconductance };
    c.add("GA", gm(ga), &["6", "0", "11", "12"]);
    // Common-mode rejection.
    let common = ga * 10f64.powf(-f.rejection / 20.0);
    c.add("GCM", gm(common), &["0", "6", "10", "99"]);
    c.r("R2", "6", "9", R2);
    c.c("C2", "6", "7", C2);
    // The output follows the current in R2, less what the clamps take.
    let f_ = |gain| K::Cccs { gain };
    c.add("FB_VB", f_(feedback), &["7", "99", "9", "0"]);
    c.v("VC", "vp", "vcs", swing);
    c.add("FB_VC", f_(-CLAMP), &["7", "99", "vcs", "53"]);
    c.v("VE", "54", "ves", low_swing);
    c.add("FB_VE", f_(CLAMP), &["7", "99", "ves", "vn"]);
    c.v("VLP", "91", "vlps", limit);
    c.add("FB_VLP", f_(CLAMP), &["7", "99", "vlps", "0"]);
    c.v("VLN", "0", "vlns", limit);
    c.add("FB_VLN", f_(-CLAMP), &["7", "99", "vlns", "92"]);
    c.r("RO2", "7", "99", f.output.1);
    // Output: current limit and clamps to the supplies.
    c.add(
        "HLIM",
        K::Ccvs {
            transresistance: 1e3,
        },
        &["90", "0", "7", "8"],
    );
    c.r("RO1", "8", "out", f.output.0);
    c.diode("DC", "out", "53", d);
    let low = f.to_ground.map_or(d, |(_, name)| name);
    c.diode("DE", "54", "out", low);
    c.diode("DLP", "90", "91", d);
    c.diode("DLN", "92", "90", d);
    c.diode("DP", "vn", "vp", d);
    c
}

// ----- the LM386 -----

/// Pins of the LM386 in package order (pin 1 to pin 8), as its circuit names
/// them: `com` is its ground pin.
const LM386_PORTS: &[&str] = &["g1", "inn", "inp", "com", "out", "vs", "byp", "g8"];

/// The LM386 audio power amplifier, from its data sheet (TI SNAS545).
///
/// The gain-setting resistors (1.35 kΩ between pins 1 and 8, 150 Ω beside
/// them, 15 kΩ from the output to pin 1, 15 kΩ twice from the supply through
/// the bypass pin) are the chip's own, so what is wired to pins 1, 5, 7 and 8
/// acts as on the real one. The input transistors are voltage followers with
/// an emitter resistance; the difference of their currents drives one gain
/// stage; the output stage is a pair of followers on the supply, with a
/// current limit.
pub fn lm386_circuit() -> ChipCircuit {
    use ComponentKind as K;
    /// Emitter resistance of an input transistor (Ω). With it the bandwidth
    /// falls at high gain as the data sheet's curves do.
    const EMITTER: f64 = 500.0;
    let mut c = ChipCircuit {
        name: "LM386",
        title: "LM386 audio power amplifier (Dunbrec's model)",
        ports: LM386_PORTS,
        elements: Vec::new(),
        models: vec![
            DeviceModel::new("DLM386", ModelKind::Diode)
                .with("IS", 1e-14)
                .with("RS", 20.0),
            DeviceModel::new("QLM386N", ModelKind::Npn)
                .with("IS", 1e-13)
                .with("BF", 500.0),
            DeviceModel::new("QLM386P", ModelKind::Pnp)
                .with("IS", 1e-13)
                .with("BF", 500.0),
            DeviceModel::new("QLM386LN", ModelKind::Npn)
                .with("IS", 1e-14)
                .with("BF", 100.0),
            DeviceModel::new("QLM386LP", ModelKind::Pnp)
                .with("IS", 1e-14)
                .with("BF", 100.0),
        ],
    };
    // Inputs: 50 kΩ to ground, and the bias current flowing out of the pins.
    c.r("RINP", "inp", "com", 50e3);
    c.r("RINN", "inn", "com", 50e3);
    c.i("IBP", "com", "inp", 250e-9);
    c.i("IBN", "com", "inn", 250e-9);
    // The followers, and what flows into each emitter.
    let follow = || K::Vcvs { gain: 1.0 };
    c.add("EP", follow(), &["fp", "com", "inp", "com"]);
    c.add("EN", follow(), &["fm", "com", "inn", "com"]);
    c.r("REP", "sp", "fp", EMITTER);
    c.r("REN", "sm", "fm", EMITTER);
    // The gain pins and the bias chain.
    c.r("R135", "g1", "g8", 1.35e3);
    c.r("R150", "g8", "em", 150.0);
    c.r("RSB", "vs", "byp", 15e3);
    c.r("RBE", "byp", "em", 15e3);
    c.r("RF", "out", "g1", 15e3);
    // Gain stage: the output rises while the inverting side takes more
    // current. The capacitor sets the bandwidth, 300 kHz at a gain of 20.
    let gain = || K::Cccs { gain: 4.71 };
    c.add("FM", gain(), &["com", "g", "em", "sm"]);
    c.add("FP", gain(), &["g", "com", "g1", "sp"]);
    c.r("RG", "g", "com", 10e6);
    c.c("CG", "g", "com", 100e-12);
    // It stays within what the output can reach.
    c.v("VHI", "vs", "hi", 1.3);
    c.v("VLO", "lo", "com", 1.3);
    c.diode("DHI", "g", "hi", "DLM386");
    c.diode("DLO", "lo", "g", "DLM386");
    // Output stage. Each 1.6 Ω senses the current for a limiter.
    c.add("EDRV", follow(), &["drv", "com", "g", "com"]);
    c.v("VBN", "upper", "drv", 0.58);
    c.v("VBP", "drv", "lower", 0.58);
    c.r("RBN", "upper", "bn", 100.0);
    c.r("RBP", "lower", "bp", 100.0);
    c.bjt("QN", Polarity::N, ["vs", "bn", "en"], "QLM386N");
    c.bjt("QP", Polarity::P, ["com", "bp", "ep"], "QLM386P");
    c.r("RON", "en", "out", 1.6);
    c.r("ROP", "ep", "out", 1.6);
    c.bjt("QLN", Polarity::N, ["bn", "en", "out"], "QLM386LN");
    c.bjt("QLP", Polarity::P, ["bp", "ep", "out"], "QLM386LP");
    // The chip's own supply current: 4 mA at 6 V, rising with the supply.
    c.r("RQ", "vs", "com", 6.8e3);
    c.i("IQ", "vs", "com", 2.2e-3);
    c.diode("DS", "com", "vs", "DLM386");
    c
}

// ----- the voltage regulators -----

/// Pins of the 7805 in package order, as its circuit names them: `com` is
/// its ground pin.
const LM7805_PORTS: &[&str] = &["in", "com", "out"];
/// Pins of the LM317 in package order.
const LM317_PORTS: &[&str] = &["adj", "out", "in"];

/// What sets one series regulator apart from the other.
struct RegulatorFigures {
    name: &'static str,
    title: &'static str,
    ports: &'static [&'static str],
    /// The pin the output is held above.
    reference_pin: &'static str,
    /// How far above it (V). A few millivolts more than the output, which the
    /// error amplifier falls short by.
    reference: f64,
    /// Where the chip's own supply current goes.
    quiescent_to: &'static str,
    /// The resistor that sets that current (Ω).
    quiescent_resistor: f64,
    /// Current out of the adjustment pin (A).
    adjust_current: Option<f64>,
    /// How far the error amplifier's output stops short of the input (V),
    /// which with the pass transistor's drop makes the dropout voltage.
    headroom: f64,
    /// The resistor that senses the load current for the limiter (Ω).
    sense: f64,
    /// Resistance that makes the output sag with load (Ω).
    output_resistance: f64,
    /// The chip's own divider from its output to its reference pin (Ω), for a
    /// fixed regulator.
    divider: Option<f64>,
    /// Input to output voltage above which the current limit folds back (V),
    /// and the resistor that sets how fast (Ω).
    foldback: (f64, f64),
    /// Names of its models: diode, zener, the limiter's diode, and the pass
    /// and small transistors.
    models: [&'static str; 5],
}

/// TI SNOSBT0 (LM340 / LM7805).
const LM7805: RegulatorFigures = RegulatorFigures {
    name: "LM7805",
    title: "LM7805 5 V regulator (Dunbrec's model)",
    ports: LM7805_PORTS,
    reference_pin: "com",
    reference: 5.006,
    headroom: 1.5,
    sense: 0.3,
    quiescent_to: "com",
    quiescent_resistor: 118.0,
    adjust_current: None,
    output_resistance: 0.007,
    divider: Some(5e3),
    foldback: (9.0, 48e3),
    models: ["D7805", "Z7805", "DL7805", "QP7805", "QS7805"],
};

/// TI SLVS044 (LM317).
const LM317: RegulatorFigures = RegulatorFigures {
    name: "LM317",
    title: "LM317 adjustable regulator (Dunbrec's model)",
    ports: LM317_PORTS,
    reference_pin: "adj",
    reference: 1.252,
    headroom: 1.5,
    sense: 0.3,
    quiescent_to: "out",
    quiescent_resistor: 140.0,
    adjust_current: Some(50e-6),
    // The divider on the output multiplies what this takes away.
    output_resistance: 0.0008,
    divider: None,
    foldback: (12.5, 46e3),
    models: ["D317", "Z317", "DL317", "QP317", "QS317"],
};

/// The LM7805 5 V regulator. Ports: its pins 1 to 3, IN, GND and OUT.
pub fn lm7805_circuit() -> ChipCircuit {
    regulator(&LM7805)
}

/// The LM317 adjustable regulator, which holds its output 1.25 V above its
/// adjustment pin. Ports: its pins 1 to 3, ADJ, OUT and IN.
pub fn lm317_circuit() -> ChipCircuit {
    regulator(&LM317)
}

/// A fixed positive regulator of the 78 series other than the 7805, which it
/// is like but for its reference and its divider. The few millivolts over are
/// what the error amplifier falls short by.
const fn series_78(
    name: &'static str,
    title: &'static str,
    reference: f64,
    divider: f64,
    models: [&'static str; 5],
) -> RegulatorFigures {
    RegulatorFigures {
        name,
        title,
        reference,
        divider: Some(divider),
        models,
        ..LM7805
    }
}

const LM7812: RegulatorFigures = series_78(
    "LM7812",
    "LM7812 12 V regulator (Dunbrec's model)",
    12.013,
    12e3,
    ["D7812", "Z7812", "DL7812", "QP7812", "QS7812"],
);
const LM7815: RegulatorFigures = series_78(
    "LM7815",
    "LM7815 15 V regulator (Dunbrec's model)",
    15.016,
    15e3,
    ["D7815", "Z7815", "DL7815", "QP7815", "QS7815"],
);

/// TI SNVS135 (LM1117-3.3): a low-dropout regulator, about 1.2 V at 800 mA,
/// with its own current limit of about 1.5 A and 5 mA of supply current.
const LM1117_3V3: RegulatorFigures = RegulatorFigures {
    name: "LM1117_3V3",
    title: "LM1117 3.3 V low-dropout regulator (Dunbrec's model)",
    ports: &["gnd", "out", "in"],
    reference_pin: "gnd",
    reference: 3.304,
    headroom: 0.8,
    sense: 0.45,
    quiescent_to: "gnd",
    quiescent_resistor: 118.0,
    divider: Some(3.3e3),
    models: ["D1117", "Z1117", "DL1117", "QP1117", "QS1117"],
    ..LM7805
};

/// One of the regulators that [`RegulatorPart`] names.
///
/// A negative one is a positive one with every voltage and current turned
/// about, with its pins in the order of its own package.
pub fn regulator_circuit(part: RegulatorPart) -> ChipCircuit {
    use RegulatorPart as P;
    let positive = |name, title, ports, figures: RegulatorFigures| RegulatorFigures {
        name,
        title,
        ports,
        ..figures
    };
    const PORTS_79: &[&str] = &["com", "in", "out"];
    const PORTS_337: &[&str] = &["adj", "in", "out"];
    match part {
        P::Lm1117x33 => regulator(&LM1117_3V3),
        P::Lm7812 => regulator(&LM7812),
        P::Lm7815 => regulator(&LM7815),
        P::Lm7905 => mirrored(regulator(&positive(
            "LM7905",
            "LM7905 -5 V regulator (Dunbrec's model)",
            PORTS_79,
            LM7805,
        ))),
        P::Lm7912 => mirrored(regulator(&positive(
            "LM7912",
            "LM7912 -12 V regulator (Dunbrec's model)",
            PORTS_79,
            LM7812,
        ))),
        P::Lm7915 => mirrored(regulator(&positive(
            "LM7915",
            "LM7915 -15 V regulator (Dunbrec's model)",
            PORTS_79,
            LM7815,
        ))),
        P::Lm337 => mirrored(regulator(&positive(
            "LM337",
            "LM337 negative adjustable regulator (Dunbrec's model)",
            PORTS_337,
            LM317,
        ))),
    }
}

/// The circuit that works as `c` does with every voltage and current the
/// other way: resistors, capacitors and controlled sources stay as they are,
/// fixed sources and diodes turn round and transistors change polarity.
fn mirrored(mut c: ChipCircuit) -> ChipCircuit {
    use ComponentKind as K;
    for e in &mut c.elements {
        match &mut e.kind {
            K::VoltageSource {
                waveform: Waveform::Dc(v),
            }
            | K::CurrentSource {
                waveform: Waveform::Dc(v),
            } => *v = -*v,
            K::Diode { .. } => e.nodes.swap(0, 1),
            K::Bjt { polarity, .. } => *polarity = Polarity::P,
            _ => {}
        }
    }
    for m in &mut c.models {
        if m.kind == ModelKind::Npn {
            m.kind = ModelKind::Pnp;
        }
    }
    c
}

/// What a connector does to the circuit: nothing, or what is plugged into it.
/// A supply is a current source across its own resistance, which is a voltage
/// source behind it without a net between the two. Ports: the pins.
pub fn connector_circuit(form: ConnectorForm, plug: Plug) -> ChipCircuit {
    let pins = ComponentKind::Connector { form, plug }.pins().len();
    let ports: &'static [&'static str] = match pins {
        2 => &["p1", "p2"],
        3 => &["p1", "p2", "p3"],
        _ => &[],
    };
    let mut c = ChipCircuit {
        name: "CONNECTOR",
        title: "A connector",
        ports,
        elements: Vec::new(),
        models: Vec::new(),
    };
    match plug {
        Plug::Supply { volts, ohms, .. } if pins >= 2 => {
            c.r("R1", "p1", "p2", ohms);
            c.i("I1", "p2", "p1", volts / ohms);
        }
        Plug::Load { ohms } if pins >= 2 => c.r("R1", "p1", "p2", ohms),
        Plug::Split { volts, ohms, .. } if pins >= 3 => {
            c.r("R1", "p1", "p2", ohms);
            c.i("I1", "p2", "p1", volts / ohms);
            c.r("R2", "p2", "p3", ohms);
            c.i("I2", "p3", "p2", volts / ohms);
        }
        _ => {}
    }
    // The jack's switch is closed only with nothing plugged in.
    if form == ConnectorForm::BarrelJack && plug == Plug::Nothing {
        c.r("RSW", "p3", "p2", 0.01);
    }
    c
}

/// A series regulator: an error amplifier holds the output at the reference
/// by driving a pass transistor from the input. The drive cannot come closer
/// to the input than a transistor needs, which makes the dropout voltage; nor
/// go far above the output, which limits the current, sooner when much
/// voltage stands across the chip.
fn regulator(f: &RegulatorFigures) -> ChipCircuit {
    use ComponentKind as K;
    let [d, z, limit, pass, small] = f.models;
    let com = f.reference_pin;
    let (above, folding) = f.foldback;
    let mut c = ChipCircuit {
        name: f.name,
        title: f.title,
        ports: f.ports,
        elements: Vec::new(),
        models: vec![
            DeviceModel::new(d, ModelKind::Diode)
                .with("IS", 1e-14)
                .with("RS", 20.0),
            DeviceModel::new(z, ModelKind::Diode)
                .with("IS", 1e-14)
                .with("BV", above)
                .with("RS", 10.0),
            DeviceModel::new(limit, ModelKind::Diode)
                .with("IS", 1e-14)
                .with("RS", 1.0),
            DeviceModel::new(pass, ModelKind::Npn)
                .with("IS", 1e-13)
                .with("BF", 20e3),
            DeviceModel::new(small, ModelKind::Npn)
                .with("IS", 1e-14)
                .with("BF", 1e3),
        ],
    };
    // The error amplifier: a gain of 1000, falling from 1 kHz and level
    // again from 3 kHz, which keeps it steady with any output capacitor.
    c.v("VREF", "ref", com, f.reference);
    let transconductance = 1e-3;
    c.add(
        "GERR",
        K::Vccs { transconductance },
        &[com, "g", "ref", "e2"],
    );
    c.r("RG", "g", com, 1e6);
    c.r("RZ", "g", "z", 330e3);
    c.c("CZ", "z", com, 160e-12);
    // Its output stops short of the input, and not far below the reference
    // pin.
    let copy = || K::Vcvs { gain: 1.0 };
    c.add("EIN", copy(), &["cin", com, "in", com]);
    c.v("VHI", "cin", "hi", f.headroom);
    c.diode("DHI", "g", "hi", d);
    c.v("VLO", com, "lo", 2.0);
    c.diode("DLO", "lo", "g", d);
    // The base drive. What it takes comes from the input, not through the
    // reference pin.
    c.add("EDRV", copy(), &["drv", com, "g", com]);
    c.add("FDRV", K::Cccs { gain: 1.0 }, &["in", com, "drv", "bs"]);
    c.r("RB", "bs", "b", 1e3);
    // The pass transistor, the resistor that senses its current, and the one
    // behind the sensed output that makes the load regulation.
    c.bjt("QPASS", Polarity::N, ["in", "b", "e1"], pass);
    c.r("RSENSE", "e1", "e2", f.sense);
    c.r("ROUT", "e2", "out", f.output_resistance);
    // The current limit: the base is held no further above the output than
    // 0.74 V and a diode drop, which about 2.2 A uses up in the transistor
    // and the sense resistor.
    c.v("VLIM", "ls", "e2", 0.74);
    c.r("RLIM", "ls", "lk", 1e3);
    c.add("ELIM", copy(), &["lim", "e2", "lk", "e2"]);
    c.diode("DLIM", "b", "lim", limit);
    // Folding back: past the zener's voltage across the chip, a current
    // lowers that limit.
    c.r("RFB", "in", "fz", folding);
    c.diode("DZ", "fa", "fz", z);
    c.add("FFB", K::Cccs { gain: 1.0 }, &["lk", "e2", "fa", "e2"]);
    if let Some(ohms) = f.divider {
        c.r("RDIV", "out", com, ohms);
    }
    // The chip's own supply current: a current sink, off with no input.
    let sink = f.quiescent_to;
    c.r("RQB", "in", "qb", 220e3);
    c.diode("DQ1", "qb", "qm", d);
    c.diode("DQ2", "qm", sink, d);
    c.bjt("QQ", Polarity::N, ["in", "qb", "qe"], small);
    c.r("RQE", "qe", sink, f.quiescent_resistor);
    if let Some(amps) = f.adjust_current {
        c.i("IADJ", "in", com, amps);
    }
    c
}

/// The ULN2003: seven channels, each a Darlington pair behind 2.7 kΩ, with
/// the resistors that hold it off, a diode from its output to COM and one
/// from ground to its output. About 0.9 V is left across it at 100 mA and
/// 1.2 V at 350 mA. Ports: its pins in package order, IN1 to IN7, ground,
/// COM and OUT7 to OUT1.
pub fn uln2003_circuit() -> ChipCircuit {
    // Per channel: its elements, its input, two bases and output, then the
    // resistance in its output and the collectors behind it.
    #[rustfmt::skip]
    const CHANNELS: [[&str; 13]; 7] = [
    ["RB1", "R1_1", "R2_1", "Q1_1", "Q2_1", "DC_1", "DS_1", "in1", "b1", "m1", "out1", "RS1", "c1"],
    ["RB2", "R1_2", "R2_2", "Q1_2", "Q2_2", "DC_2", "DS_2", "in2", "b2", "m2", "out2", "RS2", "c2"],
    ["RB3", "R1_3", "R2_3", "Q1_3", "Q2_3", "DC_3", "DS_3", "in3", "b3", "m3", "out3", "RS3", "c3"],
    ["RB4", "R1_4", "R2_4", "Q1_4", "Q2_4", "DC_4", "DS_4", "in4", "b4", "m4", "out4", "RS4", "c4"],
    ["RB5", "R1_5", "R2_5", "Q1_5", "Q2_5", "DC_5", "DS_5", "in5", "b5", "m5", "out5", "RS5", "c5"],
    ["RB6", "R1_6", "R2_6", "Q1_6", "Q2_6", "DC_6", "DS_6", "in6", "b6", "m6", "out6", "RS6", "c6"],
    ["RB7", "R1_7", "R2_7", "Q1_7", "Q2_7", "DC_7", "DS_7", "in7", "b7", "m7", "out7", "RS7", "c7"],
    ];
    let mut c = ChipCircuit {
        name: "ULN2003",
        title: "ULN2003 Darlington array (Dunbrec's model)",
        ports: &[
            "in1", "in2", "in3", "in4", "in5", "in6", "in7", "e", "vc", "out7", "out6", "out5",
            "out4", "out3", "out2", "out1",
        ],
        elements: Vec::new(),
        models: vec![
            DeviceModel::new("DULN", ModelKind::Diode)
                .with("IS", 1e-14)
                .with("RS", 0.5),
            DeviceModel::new("QULN1", ModelKind::Npn)
                .with("IS", 1e-14)
                .with("BF", 100.0),
            DeviceModel::new("QULN2", ModelKind::Npn)
                .with("IS", 2e-15)
                .with("BF", 100.0),
        ],
    };
    for [
        rb,
        r1,
        r2,
        q1,
        q2,
        clamp,
        substrate,
        input,
        base,
        middle,
        out,
        rs,
        inner,
    ] in CHANNELS
    {
        c.r(rb, input, base, 2.7e3);
        c.r(rs, out, inner, 1.0);
        c.bjt(q1, Polarity::N, [inner, base, middle], "QULN1");
        c.bjt(q2, Polarity::N, [inner, middle, "e"], "QULN2");
        c.r(r1, base, middle, 7.2e3);
        c.r(r2, middle, "e", 3e3);
        c.diode(clamp, out, "vc", "DULN");
        c.diode(substrate, "e", out, "DULN");
    }
    c
}

/// A silicon controlled rectifier as the two transistors it is made of: an
/// NPN whose collector drives the base of a PNP, which in turn feeds the
/// NPN's base, so that once on each holds the other on. The gate is the NPN's
/// base, behind a small resistor, and the resistor from there to the cathode
/// sets how much current it takes to start (about 0.7 V over it, and the
/// current that holds it on is the same again). About 1 V is left across it
/// when on. Ports: A, K, G.
pub fn scr_circuit() -> ChipCircuit {
    let mut c = ChipCircuit {
        name: "SCR",
        title: "Silicon controlled rectifier (Dunbrec's model)",
        ports: &["a", "k", "g"],
        elements: Vec::new(),
        models: vec![
            DeviceModel::new("QSCRN", ModelKind::Npn)
                .with("IS", 1e-14)
                .with("BF", 100.0)
                .with("OFF", 1.0)
                .with("CJE", 20e-12)
                .with("CJC", 20e-12)
                .with("TF", 0.3e-6)
                .with("RC", 0.05),
            DeviceModel::new("QSCRP", ModelKind::Pnp)
                .with("IS", 1e-14)
                .with("BF", 30.0)
                .with("OFF", 1.0)
                .with("CJE", 20e-12)
                .with("CJC", 20e-12)
                .with("TF", 0.3e-6)
                .with("RC", 0.05),
        ],
    };
    c.r("RG", "g", "b", 50.0);
    c.r("RGK", "b", "k", 1e3);
    c.bjt("QN", Polarity::N, ["m", "b", "k"], "QSCRN");
    c.bjt("QP", Polarity::P, ["b", "m", "a"], "QSCRP");
    c
}

/// A triac as two SCRs back to back, each the pair of transistors of
/// [`scr_circuit`]. The first conducts from MT2 to MT1 and is started by a
/// current into G; the second conducts from MT1 to MT2 and is started by a
/// current out of G, into the base of its PNP. So it triggers with G of the
/// same sign as MT2 (both ways round), and not in the other two quadrants.
/// Ports: MT1, MT2, G.
pub fn triac_circuit() -> ChipCircuit {
    let mut c = ChipCircuit {
        name: "TRIAC",
        title: "Triac of two SCRs back to back (Dunbrec's model)",
        ports: &["mt1", "mt2", "g"],
        elements: Vec::new(),
        models: scr_circuit().models,
    };
    // MT2 to MT1.
    c.r("RG1", "g", "b1", 50.0);
    c.r("RGK1", "b1", "mt1", 1e3);
    c.bjt("QN1", Polarity::N, ["m1", "b1", "mt1"], "QSCRN");
    c.bjt("QP1", Polarity::P, ["b1", "m1", "mt2"], "QSCRP");
    // MT1 to MT2, started through the PNP's base.
    c.r("RG2", "g", "m2", 50.0);
    c.bjt("QN2", Polarity::N, ["m2", "b2", "mt2"], "QSCRN");
    c.bjt("QP2", Polarity::P, ["b2", "m2", "mt1"], "QSCRP");
    c
}

/// A bridge rectifier: four rectifier diodes, as in a 1 A part such as the
/// DB107. Ports: AC1, AC2, +, -.
pub fn bridge_circuit() -> ChipCircuit {
    let mut c = ChipCircuit {
        name: "BRIDGE",
        title: "Bridge rectifier of four 1 A diodes (Dunbrec's model)",
        ports: &["ac1", "ac2", "plus", "minus"],
        elements: Vec::new(),
        models: vec![crate::parts::rectifier("DBRIDGE", 1000.0)],
    };
    c.diode("D1", "ac1", "plus", "DBRIDGE");
    c.diode("D2", "ac2", "plus", "DBRIDGE");
    c.diode("D3", "minus", "ac1", "DBRIDGE");
    c.diode("D4", "minus", "ac2", "DBRIDGE");
    c
}

/// The TL431 adjustable shunt regulator: it pulls current from its cathode to
/// its anode, as much as it takes to hold REF at 2.495 V. An amplifier with a
/// gain of 1000 compares REF with that reference and drives an NPN
/// transistor, which stands behind about 2 V of its own, as the real chip's
/// output stage does. REF takes about 2 uA. Ports: REF, A, K.
pub fn tl431_circuit() -> ChipCircuit {
    let mut c = ChipCircuit {
        name: "TL431",
        title: "TL431 adjustable shunt regulator (Dunbrec's model)",
        ports: &["ref", "a", "k"],
        elements: Vec::new(),
        models: vec![
            DeviceModel::new("DTL431", ModelKind::Diode)
                .with("IS", 1e-14)
                .with("RS", 1.0),
            DeviceModel::new("QTL431", ModelKind::Npn)
                .with("IS", 1e-14)
                .with("BF", 100.0)
                .with("RC", 0.2),
        ],
    };
    c.r("RREF", "ref", "a", 1.25e6);
    c.v("VREF", "x", "a", 2.495);
    c.add(
        "EERR",
        ComponentKind::Vcvs { gain: 1000.0 },
        &["g", "a", "ref", "x"],
    );
    // The base takes what the amplifier gives, and goes no lower than a
    // diode drop below the anode.
    c.r("RB", "g", "b", 100.0);
    c.diode("DCLAMP", "a", "b", "DTL431");
    // The output stage needs about 2 V across it before it takes current.
    c.v("VSER", "k", "m", 1.3);
    c.diode("DSER", "m", "c", "DTL431");
    c.bjt("QOUT", Polarity::N, ["c", "b", "a"], "QTL431");
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subcircuits_name_every_element_once() {
        let circuits = [
            opamp_circuit("TL072").unwrap(),
            opamp_circuit("NE5532").unwrap(),
            opamp_circuit("LM358").unwrap(),
            lm386_circuit(),
            lm7805_circuit(),
            lm317_circuit(),
            regulator_circuit(RegulatorPart::Lm7812),
            regulator_circuit(RegulatorPart::Lm7915),
            regulator_circuit(RegulatorPart::Lm337),
            regulator_circuit(RegulatorPart::Lm1117x33),
        ];
        for c in &circuits {
            let text = c.spice();
            let mut names: Vec<&str> = text
                .lines()
                .filter(|l| !l.starts_with(['*', '.']))
                .filter_map(|l| l.split_whitespace().next())
                .collect();
            let all = names.len();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), all, "{text}");
            // Every port is used.
            for port in c.ports {
                assert!(
                    c.elements.iter().any(|e| e.nodes.contains(port)),
                    "{}: {port}",
                    c.name
                );
            }
            assert!(text.contains(&format!(".subckt {} ", c.name)), "{text}");
        }
    }

    #[test]
    fn opamp_sizes_are_possible() {
        for part in ["TL072", "NE5532", "LM358"] {
            for e in opamp_circuit(part).unwrap().elements {
                if let ComponentKind::Resistor { resistance } = e.kind {
                    assert!(resistance > 0.0, "{part} {}: {resistance}", e.name);
                }
            }
        }
    }
}
