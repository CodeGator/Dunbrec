//! The teaching pictures beside the calculators: what the sum means, drawn so that changing a figure
//! changes the picture. Ohm's law first: an animated loop whose dots flow at the speed of the
//! current, a graph whose slope is the resistance, and a few "what if" lines.

use dunbrec_core::calc::{self, Ohm};
use dunbrec_core::units::format_value;
use egui::{Align2, Color32, Pos2, Rect, RichText, Stroke, Ui, vec2};

use crate::calculators::{CONTENT_WIDTH, canvas, dot, ground, label, zigzag};

mod capacitor;
mod color;
mod led;
mod parallel;
mod rc;

pub(crate) use capacitor::capacitor_disc;
pub(crate) use color::{Band, color_resistor};
pub(crate) use led::{LedFigures, led};
pub(crate) use parallel::parallel;
pub(crate) use rc::{TimeFigures, time_notes, time_row};

/// A piece of a line of text, and the color it is drawn in. [`PLAIN`] is the ordinary text color.
type Part = (String, Color32);

/// Stands for the theme's own text color in a [`Part`].
const PLAIN: Color32 = Color32::PLACEHOLDER;

fn part(text: impl Into<String>, color: Color32) -> Part {
    (text.into(), color)
}

/// One line made of colored pieces.
fn rich_line(ui: &mut Ui, parts: &[Part]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (text, color) in parts {
            let color = if *color == PLAIN {
                ui.visuals().text_color()
            } else {
                *color
            };
            ui.label(RichText::new(text.as_str()).color(color));
        }
    });
}

/// "What if…" and its lines.
fn what_if_block(ui: &mut Ui, lines: &[Vec<Part>]) {
    ui.label(RichText::new("What if…").strong());
    for line in lines {
        rich_line(ui, line);
    }
}

/// "The idea": a few lines, the formulas large, and a closing remark.
fn idea_card(ui: &mut Ui, lines: &[Vec<Part>], formula: &str, closing: &str) {
    egui::Frame::group(ui.style())
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 4.0).max(0.0));
            ui.label(RichText::new("The idea").strong());
            ui.add_space(4.0);
            for line in lines {
                rich_line(ui, line);
            }
            ui.add_space(6.0);
            ui.label(RichText::new(formula).size(18.0).strong());
            ui.label(RichText::new(closing).weak());
        });
}

/// What each quantity is drawn in, wherever it appears.
const VOLTS: Color32 = Color32::from_rgb(60, 120, 225);
const AMPS: Color32 = Color32::from_rgb(235, 135, 30);
const OHMS: Color32 = Color32::from_rgb(55, 160, 95);
const WATTS: Color32 = Color32::from_rgb(205, 70, 70);

/// The smallest of 1, 2, 5 and 10 times a power of ten that is not below `x`.
fn nice_ceiling(x: f64) -> f64 {
    let decade = 10f64.powf(x.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * decade)
        .find(|&c| c >= x * (1.0 - 1e-9))
        .unwrap_or(10.0 * decade)
}

/// How fast the dots go round, in loops a second: slow for microamps, brisk for an amp.
fn loops_per_second(amps: f64) -> f32 {
    let scale = (amps.abs().max(1e-12).log10().clamp(-6.0, 0.0) + 6.0) / 6.0;
    (0.04 + 0.22 * scale) as f32
}

/// The point `along` (0 to 1) round the closed path of `corners`.
fn along(corners: &[Pos2], along: f32) -> Pos2 {
    let lengths: Vec<f32> = corners.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let mut left = along.rem_euclid(1.0) * lengths.iter().sum::<f32>();
    for (w, len) in corners.windows(2).zip(&lengths) {
        if left <= *len {
            return w[0] + (w[1] - w[0]) * (left / len);
        }
        left -= len;
    }
    corners[0]
}

/// Ohm's law, taught: the figures if there are any, and the idea always.
pub(crate) fn ohm(ui: &mut Ui, shown: Option<Ohm>) {
    if let Some(o) = shown {
        let width = ui.available_width().min(CONTENT_WIDTH);
        let half = ((width - 12.0) / 2.0).clamp(260.0, 440.0);
        ui.horizontal_wrapped(|ui| {
            loop_picture(ui, o, half);
            graph_picture(ui, o, half);
        });
        ui.add_space(10.0);
        what_if(ui, o);
        ui.add_space(10.0);
    }
    idea(ui);
}

/// The battery, resistor and wire, with dots flowing at the current's pace.
fn loop_picture(ui: &mut Ui, o: Ohm, width: f32) {
    let ink = ui.visuals().text_color();
    let wire = Stroke::new(2.0_f32, ink);
    let (rect, p) = canvas(ui, vec2(width, 240.0));
    let (x0, x1) = (rect.left() + 50.0, rect.right() - 50.0);
    let (y0, y1) = (rect.top() + 56.0, rect.bottom() - 52.0);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    // The resistor glows with the heat it gives off.
    let heat = ((o.watts.abs().max(1e-9).log10() + 3.0) / 3.5).clamp(0.0, 1.0) as f32;
    p.circle_filled(
        Pos2::new(cx, y0),
        26.0 + 14.0 * heat,
        Color32::from_rgba_unmultiplied(230, 70, 40, (200.0 * heat) as u8),
    );
    // The wire, broken for the battery and the resistor.
    for (a, b) in [
        (Pos2::new(x0, cy - 10.0), Pos2::new(x0, y0)),
        (Pos2::new(x0, y0), Pos2::new(cx - 42.0, y0)),
        (Pos2::new(cx + 42.0, y0), Pos2::new(x1, y0)),
        (Pos2::new(x1, y0), Pos2::new(x1, y1)),
        (Pos2::new(x1, y1), Pos2::new(x0, y1)),
        (Pos2::new(x0, y1), Pos2::new(x0, cy + 10.0)),
    ] {
        p.line_segment([a, b], wire);
    }
    zigzag(&p, Pos2::new(cx - 42.0, y0), Pos2::new(cx + 42.0, y0), wire);
    // The battery: the long plate is the positive side.
    p.line_segment(
        [
            Pos2::new(x0 - 16.0, cy - 10.0),
            Pos2::new(x0 + 16.0, cy - 10.0),
        ],
        Stroke::new(3.0_f32, VOLTS),
    );
    p.line_segment(
        [
            Pos2::new(x0 - 8.0, cy + 10.0),
            Pos2::new(x0 + 8.0, cy + 10.0),
        ],
        Stroke::new(3.0_f32, VOLTS),
    );
    label(
        &p,
        Pos2::new(x0 - 24.0, cy - 10.0),
        Align2::RIGHT_CENTER,
        "+",
        VOLTS,
    );
    label(
        &p,
        Pos2::new(x0 + 28.0, cy),
        Align2::LEFT_CENTER,
        &format_value(o.volts, "V"),
        VOLTS,
    );
    label(
        &p,
        Pos2::new(cx, y0 - 34.0),
        Align2::CENTER_BOTTOM,
        &format_value(o.ohms, "Ω"),
        OHMS,
    );
    label(
        &p,
        Pos2::new(cx, y1 + 14.0),
        Align2::CENTER_TOP,
        &format_value(o.amps, "A"),
        AMPS,
    );
    // The dots: charge going round, from the battery's + side, through the resistor.
    let path = [
        Pos2::new(x0, cy),
        Pos2::new(x0, y0),
        Pos2::new(x1, y0),
        Pos2::new(x1, y1),
        Pos2::new(x0, y1),
        Pos2::new(x0, cy),
    ];
    let time = ui.input(|i| i.time) as f32;
    let phase = time * loops_per_second(o.amps) * if o.amps < 0.0 { -1.0 } else { 1.0 };
    let count = 28;
    for k in 0..count {
        let at = along(&path, k as f32 / count as f32 + phase);
        let in_battery = (at.x - x0).abs() < 1.0 && (at.y - cy).abs() < 12.0;
        if !in_battery {
            dot(&p, at, AMPS);
        }
    }
    // An arrow for the direction of conventional current.
    p.arrow(
        Pos2::new(cx - 18.0, y1),
        vec2(36.0, 0.0),
        Stroke::new(1.6_f32, AMPS),
    );
    ui.ctx().request_repaint();
}

/// Current against voltage: a line through the origin whose slope is 1/R.
fn graph_picture(ui: &mut Ui, o: Ohm, width: f32) {
    let ink = ui.visuals().text_color();
    let faint = ui.visuals().weak_text_color();
    let (rect, p) = canvas(ui, vec2(width, 240.0));
    let plot = Rect::from_min_max(rect.min + vec2(84.0, 34.0), rect.max - vec2(14.0, 54.0));
    p.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.0_f32, faint),
        egui::StrokeKind::Inside,
    );
    let v_max = nice_ceiling(o.volts.abs().max(1e-12) * 2.0);
    let i_max = nice_ceiling(o.amps.abs().max(1e-15) * 2.0);
    let (v, i) = (o.volts.abs(), o.amps.abs());
    let x_of = |x: f64| plot.left() + plot.width() * (x / v_max) as f32;
    let y_of = |y: f64| plot.bottom() - plot.height() * (y / i_max) as f32;
    // The line for a resistance, cut off where it leaves the plot.
    let line = |ohms: f64, stroke: Stroke| {
        let end_v = v_max.min(i_max * ohms);
        p.line_segment(
            [
                Pos2::new(x_of(0.0), y_of(0.0)),
                Pos2::new(x_of(end_v), y_of(end_v / ohms)),
            ],
            stroke,
        );
    };
    line(o.ohms * 2.0, Stroke::new(1.2_f32, faint));
    line(o.ohms / 2.0, Stroke::new(1.2_f32, faint));
    line(o.ohms, Stroke::new(3.0_f32, OHMS));
    // Where this circuit is, with its voltage and current read off the axes.
    let at = Pos2::new(x_of(v), y_of(i));
    p.line_segment(
        [at, Pos2::new(at.x, plot.bottom())],
        Stroke::new(1.2_f32, VOLTS),
    );
    p.line_segment(
        [at, Pos2::new(plot.left(), at.y)],
        Stroke::new(1.2_f32, AMPS),
    );
    dot(&p, at, ink);
    label(
        &p,
        Pos2::new(at.x, plot.bottom() + 6.0),
        Align2::CENTER_TOP,
        &format_value(v, "V"),
        VOLTS,
    );
    label(
        &p,
        Pos2::new(plot.left() - 6.0, at.y),
        Align2::RIGHT_CENTER,
        &format_value(i, "A"),
        AMPS,
    );
    label(
        &p,
        Pos2::new(plot.center().x, rect.bottom() - 2.0),
        Align2::CENTER_BOTTOM,
        "Voltage across it",
        faint,
    );
    label(
        &p,
        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
        Align2::LEFT_TOP,
        "Current through it",
        faint,
    );
    label(
        &p,
        Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
        Align2::RIGHT_TOP,
        "Steeper line: less resistance",
        faint,
    );
}

/// Changes to the figures, and what they do to the rest.
fn what_if(ui: &mut Ui, o: Ohm) {
    if o.volts == 0.0 || o.amps == 0.0 {
        return;
    }
    let line = |ui: &mut Ui, parts: &[(&str, Color32)]| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (text, color) in parts {
                ui.label(RichText::new(*text).color(*color));
            }
        });
    };
    let text = ui.visuals().text_color();
    ui.label(RichText::new("What if…").strong());
    line(
        ui,
        &[
            ("Double the voltage: ", text),
            (&format_value(o.amps * 2.0, "A"), AMPS),
            (" flows (twice as much), but the resistor gives off ", text),
            (&format_value(o.watts * 4.0, "W"), WATTS),
            (", four times as much.", text),
        ],
    );
    line(
        ui,
        &[
            ("Double the resistance: ", text),
            (&format_value(o.amps / 2.0, "A"), AMPS),
            (" flows (half as much), and the power halves to ", text),
            (&format_value(o.watts / 2.0, "W"), WATTS),
            (".", text),
        ],
    );
    line(
        ui,
        &[
            ("Halve the resistance: ", text),
            (&format_value(o.amps * 2.0, "A"), AMPS),
            (" flows (twice as much), and the power doubles to ", text),
            (&format_value(o.watts * 2.0, "W"), WATTS),
            (".", text),
        ],
    );
}

/// What the three quantities are, in words.
fn idea(ui: &mut Ui) {
    egui::Frame::group(ui.style())
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 4.0).max(0.0));
            ui.label(RichText::new("The idea").strong());
            ui.add_space(4.0);
            let text = ui.visuals().text_color();
            for parts in [
                [
                    ("Voltage", VOLTS),
                    (
                        " is the push that moves charge, like the pressure in a pipe.",
                        text,
                    ),
                ],
                [
                    ("Current", AMPS),
                    (
                        " is how much charge flows past each second, like the flow of water.",
                        text,
                    ),
                ],
                [
                    ("Resistance", OHMS),
                    (" is how hard the path makes it, like a narrow pipe.", text),
                ],
                [
                    ("Power", WATTS),
                    (
                        " is the work done, which turns to heat in a resistor.",
                        text,
                    ),
                ],
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (t, c) in parts {
                        ui.label(RichText::new(t).color(c).strong());
                    }
                });
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("I = V ÷ R        V = I × R        P = V × I")
                    .size(18.0)
                    .strong(),
            );
            ui.label(
                RichText::new("Push harder and more flows. Make the path harder and less flows.")
                    .weak(),
            );
        });
}

/// The figures of a voltage divider: the input, the two resistors, the load across the second, and
/// the output they give.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DividerFigures {
    pub vin: f64,
    pub r1: f64,
    pub r2: f64,
    pub load: Option<f64>,
    pub out: f64,
}

impl DividerFigures {
    /// The output with `load` across the second resistor (none for no load).
    fn out_with(&self, load: Option<f64>) -> f64 {
        calc::divider(self.vin, self.r1, self.r2, load).map_or(0.0, |d| d.out)
    }
}

/// The voltage divider, taught: the figures if there are any, and the idea always.
pub(crate) fn divider(ui: &mut Ui, shown: Option<DividerFigures>) {
    if let Some(d) = shown {
        let width = ui.available_width().min(CONTENT_WIDTH);
        let half = ((width - 12.0) / 2.0).clamp(260.0, 440.0);
        ui.horizontal_wrapped(|ui| {
            divider_ladder(ui, d, half);
            sag_graph(ui, d, half);
        });
        ui.add_space(10.0);
        divider_what_if(ui, d);
        ui.add_space(10.0);
    }
    divider_idea(ui);
}

/// How far apart the flowing dots are, and how fast they go: the same everywhere in one wire.
const GAP: f32 = 18.0;
fn pixels_per_second(amps: f64) -> f32 {
    let scale = (amps.abs().max(1e-12).log10().clamp(-6.0, 0.0) + 6.0) / 6.0;
    (24.0 + 110.0 * scale) as f32
}

/// Dots flowing along a straight stretch from `a` to `b`.
fn flow(p: &egui::Painter, a: Pos2, b: Pos2, offset: f32) {
    let len = (b - a).length();
    if len < 1.0 {
        return;
    }
    let dir = (b - a) / len;
    let mut at = offset.rem_euclid(GAP);
    while at < len {
        dot(p, a + dir * at, AMPS);
        at += GAP;
    }
}

/// A name with its value under it, so that a label takes little width.
fn named(p: &egui::Painter, at: Pos2, align: Align2, name: &str, value: &str, color: Color32) {
    label(p, at + vec2(0.0, -8.0), align, name, color);
    label(p, at + vec2(0.0, 8.0), align, value, color);
}

/// The two resistors one above the other, drawn longer for more resistance, beside a bar of the
/// voltage that shows where each one takes its share. The same dots flow through both.
fn divider_ladder(ui: &mut Ui, d: DividerFigures, width: f32) {
    let ink = ui.visuals().text_color();
    let faint = ui.visuals().weak_text_color();
    let wire = Stroke::new(2.0_f32, ink);
    let (rect, p) = canvas(ui, vec2(width, 290.0));
    let (top, bottom) = (rect.top() + 40.0, rect.bottom() - 46.0);
    let height = bottom - top;
    let x = rect.left() + width * 0.46;
    let low = d.load.map_or(d.r2, |l| calc::parallel(&[d.r2, l]));
    // The top resistor's share of the height is its share of the resistance.
    let node = top + (height * (d.r1 / (d.r1 + low)) as f32).clamp(48.0, height - 48.0);
    // The voltage bar, from ground up to the input.
    let bar = Rect::from_min_max(
        Pos2::new(rect.left() + 28.0, top),
        Pos2::new(rect.left() + 56.0, bottom),
    );
    let level = bottom - height * (d.out / d.vin.max(1e-12)) as f32;
    let upper = Rect::from_min_max(Pos2::new(bar.left(), top), Pos2::new(bar.right(), level));
    let lower = Rect::from_min_max(Pos2::new(bar.left(), level), Pos2::new(bar.right(), bottom));
    p.rect_filled(upper, 0.0, VOLTS.gamma_multiply(0.35));
    p.rect_filled(lower, 0.0, VOLTS);
    p.rect_stroke(
        bar,
        0.0,
        Stroke::new(1.0_f32, faint),
        egui::StrokeKind::Inside,
    );
    label(
        &p,
        Pos2::new(bar.center().x, top - 6.0),
        Align2::CENTER_BOTTOM,
        &format_value(d.vin, "V"),
        VOLTS,
    );
    label(
        &p,
        Pos2::new(bar.center().x, bottom + 6.0),
        Align2::CENTER_TOP,
        "0 V",
        faint,
    );
    // A line from the output's level on the bar to the node it describes.
    p.line_segment(
        [Pos2::new(bar.right(), level), Pos2::new(x, node)],
        Stroke::new(1.0_f32, VOLTS),
    );
    // The path down to ground, with its resistors.
    p.line_segment([Pos2::new(x, top - 12.0), Pos2::new(x, top)], wire);
    zigzag(&p, Pos2::new(x, top), Pos2::new(x, node), wire);
    named(
        &p,
        Pos2::new(x + 16.0, (top + node) / 2.0),
        Align2::LEFT_CENTER,
        "R1",
        &format_value(d.r1, "Ω"),
        OHMS,
    );
    let time = ui.input(|i| i.time) as f32;
    let current = d.vin / (d.r1 + low);
    let speed = pixels_per_second(current);
    flow(
        &p,
        Pos2::new(x - 9.0, top - 12.0),
        Pos2::new(x - 9.0, top),
        time * speed,
    );
    flow(
        &p,
        Pos2::new(x + 9.0, top),
        Pos2::new(x + 9.0, node),
        time * speed,
    );
    dot(&p, Pos2::new(x, node), ink);
    label(
        &p,
        Pos2::new(x - 10.0, node - 6.0),
        Align2::RIGHT_BOTTOM,
        &format!("Out {}", format_value(d.out, "V")),
        VOLTS,
    );
    if let Some(load) = d.load {
        // The load beside R2: the current divides between them.
        let x2 = x + 96.0;
        p.line_segment([Pos2::new(x, node), Pos2::new(x2, node)], wire);
        p.line_segment([Pos2::new(x, bottom), Pos2::new(x2, bottom)], wire);
        zigzag(&p, Pos2::new(x, node), Pos2::new(x, bottom), wire);
        zigzag(&p, Pos2::new(x2, node), Pos2::new(x2, bottom), wire);
        let middle = (node + bottom) / 2.0;
        named(
            &p,
            Pos2::new(x + 48.0, middle),
            Align2::CENTER_CENTER,
            "R2",
            &format_value(d.r2, "Ω"),
            OHMS,
        );
        named(
            &p,
            Pos2::new(x2 + 16.0, middle),
            Align2::LEFT_CENTER,
            "Load",
            &format_value(load, "Ω"),
            OHMS,
        );
        flow(
            &p,
            Pos2::new(x + 9.0, node),
            Pos2::new(x + 9.0, bottom),
            time * pixels_per_second(d.out / d.r2),
        );
        flow(
            &p,
            Pos2::new(x2 + 9.0, node),
            Pos2::new(x2 + 9.0, bottom),
            time * pixels_per_second(d.out / load),
        );
    } else {
        zigzag(&p, Pos2::new(x, node), Pos2::new(x, bottom), wire);
        named(
            &p,
            Pos2::new(x + 16.0, (node + bottom) / 2.0),
            Align2::LEFT_CENTER,
            "R2",
            &format_value(d.r2, "Ω"),
            OHMS,
        );
        flow(
            &p,
            Pos2::new(x + 9.0, node),
            Pos2::new(x + 9.0, bottom),
            time * speed,
        );
    }
    ground(&p, Pos2::new(x, bottom), wire);
    ui.ctx().request_repaint();
}

/// The output against the load's resistance: the load pulls the output down as it gets heavier.
fn sag_graph(ui: &mut Ui, d: DividerFigures, width: f32) {
    let ink = ui.visuals().text_color();
    let faint = ui.visuals().weak_text_color();
    let (rect, p) = canvas(ui, vec2(width, 290.0));
    let plot = Rect::from_min_max(rect.min + vec2(70.0, 34.0), rect.max - vec2(14.0, 66.0));
    p.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.0_f32, faint),
        egui::StrokeKind::Inside,
    );
    // Three decades of load, from a tenth of R2 to a hundred times it.
    let first = (d.r2 / 10.0).log10();
    let x_of = |load: f64| plot.left() + plot.width() * ((load.log10() - first) / 3.0) as f32;
    let y_of = |volts: f64| plot.bottom() - plot.height() * (volts / d.vin.max(1e-12)) as f32;
    for k in 0..=3 {
        let load = 10f64.powf(first + f64::from(k));
        let at = x_of(load);
        p.line_segment(
            [Pos2::new(at, plot.top()), Pos2::new(at, plot.bottom())],
            Stroke::new(0.5_f32, faint),
        );
        let align = if k == 3 {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        label(
            &p,
            Pos2::new(at, plot.bottom() + 6.0),
            align,
            &format_value(load, "Ω"),
            faint,
        );
    }
    let free = d.out_with(None);
    let dashed = y_of(free);
    p.line_segment(
        [
            Pos2::new(plot.left(), dashed),
            Pos2::new(plot.right(), dashed),
        ],
        Stroke::new(1.2_f32, faint),
    );
    label(
        &p,
        Pos2::new(plot.right() - 4.0, dashed - 4.0),
        Align2::RIGHT_BOTTOM,
        &format!("No load: {}", format_value(free, "V")),
        faint,
    );
    let curve: Vec<Pos2> = (0..=160)
        .map(|k| {
            let load = 10f64.powf(first + 3.0 * f64::from(k) / 160.0);
            Pos2::new(x_of(load), y_of(d.out_with(Some(load))))
        })
        .collect();
    p.add(egui::Shape::line(curve, Stroke::new(3.0_f32, VOLTS)));
    if let Some(load) = d.load
        && (first..=first + 3.0).contains(&load.log10())
    {
        let at = Pos2::new(x_of(load), y_of(d.out));
        dot(&p, at, ink);
        label(
            &p,
            at + vec2(8.0, 10.0),
            Align2::LEFT_TOP,
            &format!("Yours: {}", format_value(d.out, "V")),
            ink,
        );
    }
    label(
        &p,
        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
        Align2::LEFT_TOP,
        "Output against the load",
        faint,
    );
    label(
        &p,
        Pos2::new(plot.center().x, rect.bottom() - 2.0),
        Align2::CENTER_BOTTOM,
        "Load resistance: a lighter load is to the right",
        faint,
    );
    label(
        &p,
        Pos2::new(plot.left() - 6.0, plot.top()),
        Align2::RIGHT_TOP,
        &format_value(d.vin, "V"),
        faint,
    );
    label(
        &p,
        Pos2::new(plot.left() - 6.0, plot.bottom()),
        Align2::RIGHT_BOTTOM,
        "0 V",
        faint,
    );
}

fn divider_what_if(ui: &mut Ui, d: DividerFigures) {
    let text = ui.visuals().text_color();
    let line = |ui: &mut Ui, parts: &[(&str, Color32)]| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (t, c) in parts {
                ui.label(RichText::new(*t).color(*c));
            }
        });
    };
    let volts = |v: f64| format_value(v, "V");
    ui.label(RichText::new("What if…").strong());
    let doubled = calc::divider(d.vin, d.r1, d.r2 * 2.0, d.load).map_or(0.0, |x| x.out);
    line(
        ui,
        &[
            ("Double R2: the output rises to ", text),
            (&volts(doubled), VOLTS),
            (".", text),
        ],
    );
    let swapped = calc::divider(d.vin, d.r2, d.r1, d.load).map_or(0.0, |x| x.out);
    line(
        ui,
        &[
            ("Swap R1 and R2: the output becomes ", text),
            (&volts(swapped), VOLTS),
            (".", text),
        ],
    );
    let free = d.out_with(None);
    match d.load {
        Some(_) => line(
            ui,
            &[
                ("Take the load away: the output rises from ", text),
                (&volts(d.out), VOLTS),
                (" to ", text),
                (&volts(free), VOLTS),
                (".", text),
            ],
        ),
        None => {
            let same = d.out_with(Some(d.r2));
            line(
                ui,
                &[
                    ("Connect a load as big as R2: the output drops from ", text),
                    (&volts(free), VOLTS),
                    (" to ", text),
                    (&volts(same), VOLTS),
                    (".", text),
                ],
            );
        }
    }
    let light = d.out_with(Some(d.r2 * 10.0));
    let sag = if free > 0.0 {
        (free - light) / free * 100.0
    } else {
        0.0
    };
    line(
        ui,
        &[
            ("A load ten times R2 costs only about ", text),
            (&format!("{sag:.0} %"), WATTS),
            (
                " of the output. That is why a divider should feed something much bigger than its lower resistor.",
                text,
            ),
        ],
    );
}

fn divider_idea(ui: &mut Ui) {
    egui::Frame::group(ui.style())
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 4.0).max(0.0));
            ui.label(RichText::new("The idea").strong());
            ui.add_space(4.0);
            let text = ui.visuals().text_color();
            for parts in [
                [
                    ("Two resistors in a row carry the ", text),
                    ("same current", AMPS),
                ],
                [
                    ("Each takes a share of the voltage as big as its share of the ", text),
                    ("resistance", OHMS),
                ],
                [
                    ("The point between them gives the share left for the lower one: ", text),
                    ("the output", VOLTS),
                ],
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (t, c) in parts {
                        ui.label(RichText::new(t).color(c));
                    }
                });
            }
            ui.add_space(6.0);
            ui.label(RichText::new("Out = In × R2 ÷ (R1 + R2)").size(18.0).strong());
            ui.label(
                RichText::new("Anything connected to the output is in parallel with R2, so it pulls the output down.")
                    .weak(),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_end_at_round_numbers() {
        assert_eq!(nice_ceiling(10.0), 10.0);
        assert_eq!(nice_ceiling(10.1), 20.0);
        assert_eq!(nice_ceiling(0.03), 0.05);
        assert_eq!(nice_ceiling(3.0), 5.0);
        assert_eq!(nice_ceiling(7.0), 10.0);
    }

    #[test]
    fn the_dots_go_faster_for_more_current() {
        assert!(loops_per_second(1e-3) > loops_per_second(1e-5));
        assert!(loops_per_second(5.0) <= 0.26 + 1e-6);
        assert!(loops_per_second(1e-12) >= 0.04);
    }

    #[test]
    fn a_point_on_the_path_is_found_by_the_share_of_its_length() {
        let square = [
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 0.0),
            Pos2::new(10.0, 10.0),
            Pos2::new(0.0, 10.0),
            Pos2::new(0.0, 0.0),
        ];
        assert_eq!(along(&square, 0.0), Pos2::new(0.0, 0.0));
        assert_eq!(along(&square, 0.125), Pos2::new(5.0, 0.0));
        assert_eq!(along(&square, 0.375), Pos2::new(10.0, 5.0));
        assert_eq!(along(&square, 1.125), Pos2::new(5.0, 0.0));
    }

    #[test]
    fn the_divider_lesson_reads_its_outputs_from_the_core() {
        let d = DividerFigures {
            vin: 10.0,
            r1: 1e3,
            r2: 1e3,
            load: None,
            out: 5.0,
        };
        assert!((d.out_with(None) - 5.0).abs() < 1e-9);
        assert!((d.out_with(Some(1e3)) - 10.0 / 3.0).abs() < 1e-9);
        // The dots are as far apart in every wire, and go no slower than a crawl.
        assert!(pixels_per_second(1e-3) > pixels_per_second(1e-5));
        assert!(pixels_per_second(1e-12) >= 24.0);
    }
}
