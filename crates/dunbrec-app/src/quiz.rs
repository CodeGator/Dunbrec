//! Learn > Quizzes: a circuit is drawn, a question is asked about it, and the answer is
//! checked against the simulator. The circuits are made from templates with random part values, so
//! they do not repeat; the answer is never a stored table. The circuit can be probed meanwhile:
//! click a wire or a pin for its voltage, a part for its current.

use dunbrec_core::units::{format_value, parse_eng};
use dunbrec_core::{
    ComponentId, ComponentKind as K, LedColor, Netlist, Point, Rotation, Schematic, Waveform,
    build_netlist, calc,
};
use dunbrec_sim::{Circuit, OperatingPoint, operating_point};
use egui::{Color32, RichText, Ui};

use crate::canvas::{Canvas, Marker, NodeMap, Tool};
use crate::document::Document;
use crate::examples::{place, r, wire};
use crate::leds::Lights;

mod active;
mod theory;

/// The width of the question's column.
const SIDE_WIDTH: f32 = 320.0;

/// The kinds of question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Divider,
    LoadedDivider,
    SeriesParallel,
    BranchCurrent,
    LedCurrent,
    TransistorBias,
    TransistorSwitch,
    DiodeDrop,
    InvertingAmp,
    NonInvertingAmp,
}

impl Kind {
    const ALL: [Kind; 10] = [
        Kind::Divider,
        Kind::LoadedDivider,
        Kind::SeriesParallel,
        Kind::BranchCurrent,
        Kind::LedCurrent,
        Kind::DiodeDrop,
        Kind::TransistorBias,
        Kind::TransistorSwitch,
        Kind::InvertingAmp,
        Kind::NonInvertingAmp,
    ];

    fn name(self) -> &'static str {
        match self {
            Kind::Divider => "Voltage divider",
            Kind::LoadedDivider => "Divider with a load",
            Kind::SeriesParallel => "Series and parallel",
            Kind::BranchCurrent => "Current in a branch",
            Kind::LedCurrent => "LED current",
            Kind::TransistorBias => "Transistor bias",
            Kind::TransistorSwitch => "Transistor switch",
            Kind::DiodeDrop => "Diode drop",
            Kind::InvertingAmp => "Inverting amplifier",
            Kind::NonInvertingAmp => "Non-inverting amplifier",
        }
    }

    /// The name that `--show quiz-<slug>` asks for.
    fn slug(self) -> &'static str {
        match self {
            Kind::Divider => "divider",
            Kind::LoadedDivider => "loaded",
            Kind::SeriesParallel => "series",
            Kind::BranchCurrent => "branch",
            Kind::LedCurrent => "led",
            Kind::TransistorBias => "bias",
            Kind::TransistorSwitch => "switch",
            Kind::DiodeDrop => "diode",
            Kind::InvertingAmp => "inverting",
            Kind::NonInvertingAmp => "noninverting",
        }
    }
}

/// What is measured on the simulated circuit to get the answer.
#[derive(Debug, Clone, PartialEq)]
enum Target {
    /// The voltage at a net label.
    Voltage(&'static str),
    /// The current through a part (designator), either way.
    Current(String),
    /// The resistance a source sees: its voltage over its current.
    Resistance { source: String, volts: f64 },
}

/// One question: the circuit, what to find, and the working.
pub(crate) struct Question {
    pub kind: Kind,
    pub prompt: String,
    /// The unit the answer is in, for the answer box.
    pub unit: &'static str,
    pub schematic: Schematic,
    target: Target,
    /// How far off, as a share, an answer may be and still be right.
    pub tolerance: f64,
    /// The answer worked out by hand, which the tests check the simulator against.
    #[cfg_attr(not(test), allow(dead_code))]
    pub expected: f64,
    pub working: Vec<String>,
}

/// A small random number generator: questions need variety, not security.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.next() >> 33) as usize % items.len()]
    }
}

const RESISTORS: [f64; 14] = [
    220.0, 330.0, 470.0, 680.0, 1e3, 1.5e3, 2.2e3, 3.3e3, 4.7e3, 6.8e3, 10e3, 22e3, 47e3, 100e3,
];
const SUPPLIES: [f64; 6] = [3.3, 5.0, 6.0, 9.0, 10.0, 12.0];

fn volts(v: f64) -> String {
    format_value(v, "V")
}

fn ohms(v: f64) -> String {
    format_value(v, "Ω")
}

fn amps(v: f64) -> String {
    format_value(v, "A")
}

/// The battery at the left; its designator.
fn battery(s: &mut Schematic, volts: f64) -> String {
    battery_at(s, 0, volts)
}

/// A battery with its middle at (x, 0).
fn battery_at(s: &mut Schematic, x: i32, volts: f64) -> String {
    let id = place(
        s,
        K::VoltageSource {
            waveform: Waveform::Dc(volts),
        },
        x,
        0,
        Rotation::R0,
    );
    designator(s, id)
}

fn designator(s: &Schematic, id: ComponentId) -> String {
    s.component(id)
        .map_or_else(String::new, |c| c.designator.clone())
}

/// A divider of two resistors, with a third across the second if `loaded`.
fn divider_question(rng: &mut Rng, loaded: bool) -> Question {
    let mut s = Schematic::new();
    let v = rng.pick(&SUPPLIES);
    let (r1, r2, r3) = (
        rng.pick(&RESISTORS),
        rng.pick(&RESISTORS),
        rng.pick(&RESISTORS),
    );
    battery(&mut s, v);
    let a = place(&mut s, r(r1), 4, -2, Rotation::R0);
    let b = place(&mut s, r(r2), 8, 0, Rotation::R90);
    wire(&mut s, &[(0, -2), (2, -2)]);
    wire(&mut s, &[(6, -2), (8, -2)]);
    s.add_label("VOUT", Point::new(7, -2));
    place(&mut s, K::Ground, 4, 2, Rotation::R0);
    let (da, db) = (designator(&s, a), designator(&s, b));
    if !loaded {
        wire(&mut s, &[(0, 2), (8, 2)]);
        let out = v * r2 / (r1 + r2);
        return Question {
            kind: Kind::Divider,
            prompt: "What is the voltage at VOUT?".into(),
            unit: "V",
            schematic: s,
            target: Target::Voltage("VOUT"),
            tolerance: 0.02,
            expected: out,
            working: vec![
                "The two resistors share the voltage in proportion to their sizes.".into(),
                format!(
                    "Out = In × {db} ÷ ({da} + {db}) = {} × {} ÷ ({} + {}) = {}",
                    volts(v),
                    ohms(r2),
                    ohms(r1),
                    ohms(r2),
                    volts(out)
                ),
            ],
        };
    }
    let c = place(&mut s, r(r3), 12, 0, Rotation::R90);
    wire(&mut s, &[(8, -2), (12, -2)]);
    wire(&mut s, &[(0, 2), (12, 2)]);
    let dc = designator(&s, c);
    let side = calc::parallel(&[r2, r3]);
    let out = v * side / (r1 + side);
    Question {
        kind: Kind::LoadedDivider,
        prompt: "What is the voltage at VOUT?".into(),
        unit: "V",
        schematic: s,
        target: Target::Voltage("VOUT"),
        tolerance: 0.02,
        expected: out,
        working: vec![
            format!(
                "{db} and {dc} are side by side, so together they are {}.",
                ohms(side)
            ),
            format!(
                "Out = In × {} ÷ ({da} + {}) = {} × {} ÷ ({} + {}) = {}",
                ohms(side),
                ohms(side),
                volts(v),
                ohms(side),
                ohms(r1),
                ohms(side),
                volts(out)
            ),
        ],
    }
}

/// One resistor in series with two side by side: the total resistance, or the current in one.
fn branch_question(rng: &mut Rng, total_resistance: bool) -> Question {
    let mut s = Schematic::new();
    let v = rng.pick(&SUPPLIES);
    let (r1, r2, r3) = (
        rng.pick(&RESISTORS),
        rng.pick(&RESISTORS),
        rng.pick(&RESISTORS),
    );
    let source = battery(&mut s, v);
    let a = place(&mut s, r(r1), 4, -2, Rotation::R0);
    let b = place(&mut s, r(r2), 8, 0, Rotation::R90);
    let c = place(&mut s, r(r3), 12, 0, Rotation::R90);
    wire(&mut s, &[(0, -2), (2, -2)]);
    wire(&mut s, &[(6, -2), (12, -2)]);
    wire(&mut s, &[(0, 2), (12, 2)]);
    place(&mut s, K::Ground, 4, 2, Rotation::R0);
    let (da, db, dc) = (designator(&s, a), designator(&s, b), designator(&s, c));
    let side = calc::parallel(&[r2, r3]);
    let total = r1 + side;
    if total_resistance {
        return Question {
            kind: Kind::SeriesParallel,
            prompt: "What resistance does the supply have to push through?".into(),
            unit: "Ω",
            schematic: s,
            target: Target::Resistance { source, volts: v },
            tolerance: 0.02,
            expected: total,
            working: vec![
                format!(
                    "{db} and {dc} side by side: 1 ÷ (1 ÷ {} + 1 ÷ {}) = {}.",
                    ohms(r2),
                    ohms(r3),
                    ohms(side)
                ),
                format!(
                    "Then {da} is in series with that: {} + {} = {}.",
                    ohms(r1),
                    ohms(side),
                    ohms(total)
                ),
            ],
        };
    }
    let supply = v / total;
    let across = supply * side;
    let branch = across / r3;
    Question {
        kind: Kind::BranchCurrent,
        prompt: format!("How much current flows through {dc}?"),
        unit: "A",
        schematic: s,
        target: Target::Current(dc.clone()),
        tolerance: 0.02,
        expected: branch,
        working: vec![
            format!(
                "The whole circuit is {} + {} = {}, so the supply gives {} ÷ {} = {}.",
                ohms(r1),
                ohms(side),
                ohms(total),
                volts(v),
                ohms(total),
                amps(supply)
            ),
            format!(
                "That current makes {} × {} = {} across the pair.",
                amps(supply),
                ohms(side),
                volts(across)
            ),
            format!(
                "{dc} has that voltage across it: {} ÷ {} = {}.",
                volts(across),
                ohms(r3),
                amps(branch)
            ),
        ],
    }
}

/// A red LED with a resistor, for a current of 5 to 20 mA.
fn led_question(rng: &mut Rng) -> Question {
    let want = rng.pick(&[5e-3, 8e-3, 10e-3, 15e-3, 20e-3]);
    let supply = rng.pick(&[5.0, 9.0, 12.0]);
    let resistor = calc::e24_nearest((supply - 2.0) / want);
    let mut s = Schematic::new();
    battery(&mut s, supply);
    let a = place(&mut s, r(resistor), 4, -2, Rotation::R0);
    place(
        &mut s,
        K::Led {
            color: LedColor::Red,
        },
        10,
        -2,
        Rotation::R0,
    );
    wire(&mut s, &[(0, -2), (2, -2)]);
    wire(&mut s, &[(6, -2), (8, -2)]);
    wire(&mut s, &[(12, -2), (14, -2), (14, 2)]);
    wire(&mut s, &[(0, 2), (14, 2)]);
    place(&mut s, K::Ground, 4, 2, Rotation::R0);
    let da = designator(&s, a);
    let through = (supply - 2.0) / resistor;
    Question {
        kind: Kind::LedCurrent,
        prompt: format!("The LED drops about 2 V. About how much current flows through {da}?"),
        unit: "A",
        schematic: s,
        target: Target::Current(da.clone()),
        tolerance: 0.15,
        expected: through,
        working: vec![
            format!(
                "The LED holds about 2 V, so {da} has the rest of the supply: {} − 2 V = {}.",
                volts(supply),
                volts(supply - 2.0)
            ),
            format!(
                "Ohm's law: {} ÷ {} = {}.",
                volts(supply - 2.0),
                ohms(resistor),
                amps(through)
            ),
            "A real LED's drop moves a little with the current, so the simulator's figure differs by a few percent.".into(),
        ],
    }
}

/// Make a question of `kind`.
pub(crate) fn make(kind: Kind, rng: &mut Rng) -> Question {
    match kind {
        Kind::Divider => divider_question(rng, false),
        Kind::LoadedDivider => divider_question(rng, true),
        Kind::SeriesParallel => branch_question(rng, true),
        Kind::BranchCurrent => branch_question(rng, false),
        Kind::LedCurrent => led_question(rng),
        Kind::TransistorBias => active::bias_question(rng),
        Kind::TransistorSwitch => active::switch_question(rng),
        Kind::DiodeDrop => active::diode_question(rng),
        Kind::InvertingAmp => active::opamp_question(rng, true),
        Kind::NonInvertingAmp => active::opamp_question(rng, false),
    }
}

impl Question {
    /// The answer the simulator gives.
    fn simulated(&self, op: &OperatingPoint) -> Option<f64> {
        match &self.target {
            Target::Voltage(label) => op.voltage_by_name(label),
            Target::Current(d) => op.current(d).map(f64::abs),
            Target::Resistance { source, volts } => op.current(source).map(|i| volts / i.abs()),
        }
    }
}

/// The circuit's netlist, and its operating point if it could be solved.
fn solve(s: &Schematic) -> (Netlist, Option<OperatingPoint>) {
    let netlist = build_netlist(s);
    let op = Circuit::from_netlist(&netlist, &s.models)
        .ok()
        .and_then(|c| operating_point(&c).ok());
    (netlist, op)
}

/// What the user's answer came to.
#[derive(Debug, Clone, PartialEq)]
enum Verdict {
    Right,
    /// Off by this share (negative: too low).
    Off(f64),
    Unreadable,
}

/// Mark `typed` against the simulator's `answer`.
fn mark(typed: &str, answer: f64, tolerance: f64) -> Verdict {
    // A unit typed after the number is allowed.
    let text = typed
        .trim()
        .trim_end_matches(['V', 'v', 'A', 'a', 'Ω'])
        .trim_end();
    let Ok(value) = parse_eng(text) else {
        return Verdict::Unreadable;
    };
    let off = (value - answer) / answer;
    if off.abs() <= tolerance {
        Verdict::Right
    } else {
        Verdict::Off(off)
    }
}

/// The theory behind a kind of question.
fn show_theory(ui: &mut Ui, kind: Kind) {
    use theory::Block;
    for block in theory::theory(kind) {
        match block {
            Block::Heading(text) => {
                ui.add_space(6.0);
                ui.label(RichText::new(*text).strong());
            }
            Block::Text(text) => {
                ui.label(*text);
            }
            Block::Formula(text) => {
                egui::Frame::group(ui.style())
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_width((ui.available_width() - 4.0).max(0.0));
                        ui.label(RichText::new(*text).strong());
                    });
            }
            Block::Tip(text) => {
                ui.label(RichText::new(*text).weak().italics());
            }
        }
    }
}

/// A question being worked on.
struct Run {
    question: Question,
    doc: Document,
    canvas: Canvas,
    netlist: Netlist,
    op: Option<OperatingPoint>,
    /// As made, to put back if the drawing is changed.
    original: Schematic,
    markers: Vec<Marker>,
    probes: usize,
    verdict: Option<Verdict>,
    shown: bool,
    /// The theory behind the answer is being read.
    theory: bool,
    frames: u32,
}

impl Run {
    fn new(question: Question) -> Self {
        let original = question.schematic.clone();
        let (netlist, op) = solve(&original);
        Self {
            doc: Document::new(original.clone(), None),
            question,
            canvas: Canvas::default(),
            netlist,
            op,
            original,
            markers: Vec::new(),
            probes: 0,
            verdict: None,
            shown: false,
            theory: false,
            frames: 0,
        }
    }
}

/// The quizzes' state: which kind, the question being worked, and what is typed.
#[derive(Default)]
pub(crate) struct Quizzes {
    /// The tab is open in the central area (it follows the dock's tab).
    pub open: bool,
    /// Questions of one kind only, or any.
    kind: Option<Kind>,
    run: Option<Run>,
    answer: String,
    rng: Option<Rng>,
}

impl Quizzes {
    fn new_question(&mut self) {
        let rng = self.rng.get_or_insert_with(|| {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64);
            Rng::new(nanos)
        });
        let kind = self.kind.unwrap_or_else(|| rng.pick(&Kind::ALL));
        self.run = Some(Run::new(make(kind, rng)));
        self.answer.clear();
    }

    /// Open on a question of the kind `slug` names (see [`Kind::slug`]), for the screenshots. False
    /// if there is no such kind.
    pub(crate) fn demo(&mut self, slug: &str) -> bool {
        let Some(kind) = Kind::ALL.into_iter().find(|k| k.slug() == slug) else {
            return false;
        };
        self.kind = Some(kind);
        self.rng = Some(Rng::new(12345));
        self.new_question();
        self.open = true;
        true
    }

    /// Fill the tab: the question at the left, the circuit to probe beside it.
    pub(crate) fn show_tab(&mut self, ui: &mut Ui) {
        if self.run.is_none() {
            self.new_question();
        }
        crate::calculators::tighten(ui);
        egui::SidePanel::left("quiz_side")
            .resizable(false)
            .exact_width(SIDE_WIDTH)
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.side(ui));
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| self.circuit(ui));
        self.theory_window(ui.ctx());
    }

    /// The theory behind the answer, in a window of its own that can be moved and left open.
    fn theory_window(&mut self, ctx: &egui::Context) {
        let Some(run) = &mut self.run else { return };
        if !run.theory {
            return;
        }
        let kind = run.question.kind;
        let mut open = true;
        egui::Window::new(format!("{}: the theory", kind.name()))
            .id(egui::Id::new("quiz_theory"))
            .open(&mut open)
            .collapsible(false)
            .default_width(440.0)
            .default_height(440.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                crate::calculators::tighten(ui);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| show_theory(ui, kind));
            });
        run.theory = open;
    }

    fn side(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        ui.heading("Quiz");
        ui.horizontal_wrapped(|ui| {
            ui.label("Questions about");
            egui::ComboBox::from_id_salt("quiz_kind")
                .selected_text(self.kind.map_or("anything", Kind::name))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.kind, None, "anything");
                    for k in Kind::ALL {
                        ui.selectable_value(&mut self.kind, Some(k), k.name());
                    }
                });
        });
        if ui.button("New question").clicked() {
            self.new_question();
        }
        ui.add_space(10.0);
        let Some(run) = &mut self.run else { return };
        ui.label(RichText::new(run.question.kind.name()).weak());
        ui.label(RichText::new(&run.question.prompt).strong());
        ui.add_space(8.0);
        let answered = run.verdict == Some(Verdict::Right) || run.shown;
        let mut check = false;
        ui.horizontal(|ui| {
            let edit = ui.add_enabled(
                !answered,
                egui::TextEdit::singleline(&mut self.answer)
                    .hint_text("Your answer")
                    .desired_width(120.0),
            );
            ui.label(run.question.unit);
            check = ui
                .add_enabled(!answered, egui::Button::new("Check"))
                .clicked()
                || (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        });
        ui.label(
            RichText::new("Type 4k7 or 10m as you would on a part.")
                .weak()
                .small(),
        );
        let answer = run.op.as_ref().and_then(|op| run.question.simulated(op));
        if check
            && !self.answer.trim().is_empty()
            && let Some(answer) = answer
        {
            run.verdict = Some(mark(&self.answer, answer, run.question.tolerance));
        }
        ui.add_space(6.0);
        match &run.verdict {
            Some(Verdict::Right) => {
                ui.colored_label(Color32::from_rgb(80, 190, 110), "Right.");
            }
            Some(Verdict::Off(off)) => {
                let way = if *off > 0.0 { "high" } else { "low" };
                ui.colored_label(
                    Color32::from_rgb(230, 150, 60),
                    format!("Not quite: about {:.0} % too {way}.", off.abs() * 100.0),
                );
            }
            Some(Verdict::Unreadable) => {
                ui.colored_label(
                    Color32::from_rgb(230, 150, 60),
                    "That is not a value, such as 4k7 or 10m.",
                );
            }
            None => {}
        }
        if !answered && ui.button("Show the working").clicked() {
            run.shown = true;
        }
        if answered {
            ui.add_space(6.0);
            ui.label(RichText::new("Working").strong());
            for line in &run.question.working {
                ui.label(line);
            }
            ui.add_space(4.0);
            match answer {
                Some(a) => {
                    ui.label(
                        RichText::new(format!(
                            "The simulator says {}.",
                            format_value(a, run.question.unit)
                        ))
                        .strong(),
                    );
                }
                None => {
                    ui.label("The simulator could not solve this circuit.");
                }
            }
        }
        // Whoever has answered, rightly or not, may read why.
        if run.verdict.is_some() || run.shown {
            ui.add_space(6.0);
            if ui.button("Explain the theory").clicked() {
                run.theory = true;
            }
        }
        ui.add_space(10.0);
        ui.separator();
        ui.label(RichText::new("Probe the circuit").strong());
        ui.label(
            RichText::new(
                "Click a wire or a pin to read its voltage, or a part to read the current through it.",
            )
            .weak(),
        );
        ui.label(format!("Readings taken: {}", run.probes));
    }

    fn circuit(&mut self, ui: &mut Ui) {
        let Some(run) = &mut self.run else { return };
        run.canvas.tool = Tool::Probe;
        let lights = Lights::default();
        run.canvas
            .show(ui, &mut run.doc, &run.netlist, &[], &run.markers, &lights);
        // Only to be looked at: put back anything that was changed.
        if run.doc.schematic() != &run.original {
            run.doc = Document::new(run.original.clone(), None);
        }
        run.frames += 1;
        if run.frames == 2 {
            run.canvas.fit(run.doc.schematic());
        }
        if let Some((at, part)) = run.canvas.take_probe_request() {
            let s = run.doc.schematic();
            let reading = run.op.as_ref().and_then(|op| {
                let current = part
                    .and_then(|id| s.component(id))
                    .and_then(|c| op.current(&c.designator))
                    .map(|i| format_value(i.abs(), "A"));
                current.or_else(|| {
                    let map = NodeMap::new(s, &run.netlist);
                    let node = map.node_at(s, &run.netlist, at)?;
                    Some(format_value(op.voltage(node), "V"))
                })
            });
            if let Some(text) = reading {
                run.markers.retain(|m| m.at != at);
                run.markers.push(Marker {
                    at,
                    text,
                    color: Color32::from_rgb(230, 150, 60),
                });
                run.probes += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, share: f64) -> bool {
        (a - b).abs() <= b.abs() * share
    }

    #[test]
    fn every_kind_makes_a_circuit_the_simulator_agrees_with() {
        let mut rng = Rng::new(7);
        for kind in Kind::ALL {
            for _ in 0..40 {
                let q = make(kind, &mut rng);
                assert!(q.schematic.check().is_ok(), "{kind:?}");
                let (netlist, op) = solve(&q.schematic);
                assert!(
                    netlist.diagnostics.is_empty(),
                    "{kind:?}: {:?}",
                    netlist.diagnostics
                );
                let op = op.unwrap_or_else(|| panic!("{kind:?} did not solve"));
                let simulated = q.simulated(&op).expect("a reading");
                assert!(
                    close(simulated, q.expected, q.tolerance),
                    "{kind:?}: simulated {simulated}, by hand {} ({})",
                    q.expected,
                    q.prompt
                );
                assert!(q.working.len() >= 2);
            }
        }
    }

    #[test]
    fn answers_are_marked_with_a_tolerance_and_units_may_be_typed() {
        assert_eq!(mark("3.3", 3.3, 0.02), Verdict::Right);
        assert_eq!(mark("3.3 V", 3.3, 0.02), Verdict::Right);
        assert_eq!(mark("4k7", 4700.0, 0.02), Verdict::Right);
        assert_eq!(mark("10mA", 0.0101, 0.02), Verdict::Right);
        assert!(matches!(mark("5", 3.3, 0.02), Verdict::Off(x) if x > 0.0));
        assert_eq!(mark("abc", 3.3, 0.02), Verdict::Unreadable);
    }

    #[test]
    fn a_pin_gives_its_voltage_and_a_part_its_current() {
        let run = Run::new(make(Kind::Divider, &mut Rng::new(5)));
        let op = run.op.as_ref().expect("solved");
        let s = run.doc.schematic();
        let map = NodeMap::new(s, &run.netlist);
        // The top of the second resistor is VOUT.
        let node = map.node_at(s, &run.netlist, Point::new(8, -2)).unwrap();
        let out = run.question.simulated(op).unwrap();
        assert!(close(op.voltage(node), out, 1e-9));
        assert!(op.current("R1").is_some());
    }

    #[test]
    fn a_new_run_holds_the_circuit_as_made_and_solved() {
        let run = Run::new(make(Kind::Divider, &mut Rng::new(3)));
        assert_eq!(run.doc.schematic(), &run.original);
        assert!(run.op.is_some());
    }
}
