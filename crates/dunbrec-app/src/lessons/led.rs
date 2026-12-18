//! The LED resistor, taught: an LED's curve is nearly upright, so the resistor's load line is
//! what sets the current.

use super::*;

/// The figures of an LED with its resistor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LedFigures {
    pub supply: f64,
    /// The LED's drop at the wanted current (V).
    pub forward: f64,
    /// The current the LED is meant to have (A).
    pub wanted: f64,
    /// The resistor used (Ω).
    pub ohms: f64,
    /// The current that resistor gives (A).
    pub amps: f64,
}

/// How many volts it takes to multiply an LED's current by e (about 2.7): small, which is why the
/// curve is nearly upright.
const SLOPE: f64 = 0.08;

impl LedFigures {
    /// The LED's current at `volts` across it: `wanted` at its drop, and growing steeply above.
    fn through(&self, volts: f64) -> f64 {
        self.wanted * ((volts - self.forward) / SLOPE).min(300.0).exp()
    }

    /// The current when `supply` drives the LED through `ohms`: where the LED's curve meets the
    /// resistor's line.
    fn solve(&self, supply: f64, ohms: f64) -> (f64, f64) {
        let (mut low, mut high) = (0.0, supply.max(0.0));
        for _ in 0..80 {
            let mid = (low + high) / 2.0;
            if self.through(mid) > (supply - mid) / ohms {
                high = mid;
            } else {
                low = mid;
            }
        }
        let volts = (low + high) / 2.0;
        (volts, (supply - volts) / ohms)
    }
}

/// The LED lesson: the figures if there are any, and the idea always.
pub(crate) fn led(ui: &mut Ui, shown: Option<LedFigures>) {
    if let Some(f) = shown {
        let width = ui.available_width().min(CONTENT_WIDTH);
        let half = ((width - 12.0) / 2.0).clamp(260.0, 440.0);
        ui.horizontal_wrapped(|ui| {
            loop_picture(ui, f, half);
            curve_picture(ui, f, half);
        });
        ui.add_space(10.0);
        notes(ui, f);
        ui.add_space(10.0);
    }
    idea_card(
        ui,
        &[
            vec![
                part(
                    "An LED is not like a resistor: below its drop almost no ",
                    PLAIN,
                ),
                part("current", AMPS),
                part(" flows, and just above it the current soars.", PLAIN),
            ],
            vec![
                part("So the ", PLAIN),
                part("resistor", OHMS),
                part(
                    " takes what is left of the supply, and it is the resistor that sets the current.",
                    PLAIN,
                ),
            ],
        ],
        "R = (Supply − LED drop) ÷ Current",
        "Choose the next standard value up, so the LED never gets more than you asked for.",
    );
}

/// The supply, the resistor and the LED, with dots going round and the LED glowing.
fn loop_picture(ui: &mut Ui, f: LedFigures, width: f32) {
    let ink = ui.visuals().text_color();
    let wire = Stroke::new(2.0_f32, ink);
    let (rect, p) = canvas(ui, vec2(width, 250.0));
    let (x0, x1) = (rect.left() + 50.0, rect.right() - 60.0);
    let (y0, y1) = (rect.top() + 56.0, rect.bottom() - 52.0);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    // The LED's glow follows its current.
    let bright = (f.amps / 0.020).clamp(0.0, 1.5) as f32;
    p.circle_filled(
        Pos2::new(x1, cy),
        14.0 + 16.0 * bright,
        Color32::from_rgba_unmultiplied(255, 60, 60, (170.0 * bright.min(1.0)) as u8),
    );
    for (a, b) in [
        (Pos2::new(x0, cy - 10.0), Pos2::new(x0, y0)),
        (Pos2::new(x0, y0), Pos2::new(cx - 42.0, y0)),
        (Pos2::new(cx + 42.0, y0), Pos2::new(x1, y0)),
        (Pos2::new(x1, y0), Pos2::new(x1, cy - 16.0)),
        (Pos2::new(x1, cy + 16.0), Pos2::new(x1, y1)),
        (Pos2::new(x1, y1), Pos2::new(x0, y1)),
        (Pos2::new(x0, y1), Pos2::new(x0, cy + 10.0)),
    ] {
        p.line_segment([a, b], wire);
    }
    zigzag(&p, Pos2::new(cx - 42.0, y0), Pos2::new(cx + 42.0, y0), wire);
    // The battery.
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
        Pos2::new(x0 + 28.0, cy),
        Align2::LEFT_CENTER,
        &format_value(f.supply, "V"),
        VOLTS,
    );
    label(
        &p,
        Pos2::new(cx, y0 - 34.0),
        Align2::CENTER_BOTTOM,
        &format_value(f.ohms, "Ω"),
        OHMS,
    );
    // The LED, pointing down, with its current under the loop.
    let tri = vec![
        Pos2::new(x1 - 12.0, cy - 14.0),
        Pos2::new(x1 + 12.0, cy - 14.0),
        Pos2::new(x1, cy + 12.0),
    ];
    p.add(egui::Shape::convex_polygon(tri, Color32::TRANSPARENT, wire));
    p.line_segment(
        [
            Pos2::new(x1 - 12.0, cy + 12.0),
            Pos2::new(x1 + 12.0, cy + 12.0),
        ],
        wire,
    );
    label(
        &p,
        Pos2::new(x1 + 22.0, cy),
        Align2::LEFT_CENTER,
        "LED",
        faint(ui),
    );
    label(
        &p,
        Pos2::new(cx, y1 + 14.0),
        Align2::CENTER_TOP,
        &format_value(f.amps, "A"),
        AMPS,
    );
    let path = [
        Pos2::new(x0, cy),
        Pos2::new(x0, y0),
        Pos2::new(x1, y0),
        Pos2::new(x1, y1),
        Pos2::new(x0, y1),
        Pos2::new(x0, cy),
    ];
    let time = ui.input(|i| i.time) as f32;
    let phase = time * loops_per_second(f.amps);
    for k in 0..28 {
        let at = along(&path, k as f32 / 28.0 + phase);
        let hidden = ((at.x - x0).abs() < 1.0 && (at.y - cy).abs() < 12.0)
            || ((at.x - x1).abs() < 1.0 && (at.y - cy).abs() < 16.0);
        if !hidden {
            dot(&p, at, AMPS);
        }
    }
    p.arrow(
        Pos2::new(cx - 18.0, y1),
        vec2(36.0, 0.0),
        Stroke::new(1.6_f32, AMPS),
    );
    ui.ctx().request_repaint();
}

fn faint(ui: &Ui) -> Color32 {
    ui.visuals().weak_text_color()
}

/// The LED's curve and the resistor's line, which cross where the circuit actually runs.
fn curve_picture(ui: &mut Ui, f: LedFigures, width: f32) {
    let ink = ui.visuals().text_color();
    let weak = faint(ui);
    let (rect, p) = canvas(ui, vec2(width, 250.0));
    let plot = Rect::from_min_max(rect.min + vec2(80.0, 34.0), rect.max - vec2(14.0, 54.0));
    p.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.0_f32, weak),
        egui::StrokeKind::Inside,
    );
    let v_max = f.supply;
    let i_max = f.supply / f.ohms * 1.15;
    let x_of = |v: f64| plot.left() + plot.width() * (v / v_max) as f32;
    let y_of = |i: f64| plot.bottom() - plot.height() * (i / i_max).min(1.0) as f32;
    // The resistor's line: all the supply across it at no current, none across it at the most.
    p.line_segment(
        [
            Pos2::new(x_of(0.0), y_of(f.supply / f.ohms)),
            Pos2::new(x_of(f.supply), y_of(0.0)),
        ],
        Stroke::new(2.5_f32, OHMS),
    );
    // The LED's curve, which leaves the plot almost straight up.
    let curve: Vec<Pos2> = (0..=240)
        .map(|k| {
            let v = v_max * f64::from(k) / 240.0;
            Pos2::new(x_of(v), y_of(f.through(v)))
        })
        .collect();
    p.add(egui::Shape::line(curve, Stroke::new(3.0_f32, WATTS)));
    let (volts, amps) = f.solve(f.supply, f.ohms);
    let at = Pos2::new(x_of(volts), y_of(amps));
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
        &format_value(volts, "V"),
        VOLTS,
    );
    label(
        &p,
        Pos2::new(plot.left() - 6.0, at.y),
        Align2::RIGHT_CENTER,
        &format_value(amps, "A"),
        AMPS,
    );
    label(
        &p,
        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
        Align2::LEFT_TOP,
        "Current against the voltage across the LED",
        weak,
    );
    label(
        &p,
        Pos2::new(plot.right() - 6.0, plot.top() + 6.0),
        Align2::RIGHT_TOP,
        "LED",
        WATTS,
    );
    label(
        &p,
        Pos2::new(plot.left() + 8.0, plot.top() + 6.0),
        Align2::LEFT_TOP,
        "Resistor's line",
        OHMS,
    );
    label(
        &p,
        Pos2::new(plot.center().x, rect.bottom() - 2.0),
        Align2::CENTER_BOTTOM,
        "Voltage across the LED",
        weak,
    );
}

fn notes(ui: &mut Ui, f: LedFigures) {
    let text = PLAIN;
    let amps = |a: f64| format_value(a, "A");
    let (_, now) = f.solve(f.supply, f.ohms);
    let (_, higher) = f.solve(f.supply + 0.1, f.ohms);
    let (_, halved) = f.solve(f.supply, f.ohms / 2.0);
    let (_, doubled) = f.solve(f.supply, f.ohms * 2.0);
    let jump = ((0.1) / SLOPE).exp();
    what_if_block(
        ui,
        &[
            vec![
                part("The supply is 0.1 V higher: the current rises from ", text),
                part(amps(now), AMPS),
                part(" to ", text),
                part(amps(higher), AMPS),
                part(". With no resistor it would be multiplied by ", text),
                part(format!("{jump:.1}"), WATTS),
                part(
                    " for that same 0.1 V, and a few volts more would destroy the LED.",
                    text,
                ),
            ],
            vec![
                part("Halve the resistor: the current rises to ", text),
                part(amps(halved), AMPS),
                part(", and the LED is brighter and hotter.", text),
            ],
            vec![
                part("Double the resistor: the current falls to ", text),
                part(amps(doubled), AMPS),
                part(", and the LED is dimmer.", text),
            ],
            vec![
                part("The resistor gives off ", text),
                part(format_value(now * now * f.ohms, "W"), WATTS),
                part(" as heat, and the LED about ", text),
                part(format_value(now * f.forward, "W"), WATTS),
                part(".", text),
            ],
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figures() -> LedFigures {
        LedFigures {
            supply: 5.0,
            forward: 2.0,
            wanted: 0.020,
            ohms: 150.0,
            amps: 0.020,
        }
    }

    #[test]
    fn the_circuit_settles_where_the_curve_meets_the_resistors_line() {
        let f = figures();
        let (volts, amps) = f.solve(5.0, 150.0);
        // The LED's own current at that voltage is what the resistor passes.
        assert!((f.through(volts) - amps).abs() < 1e-6);
        assert!((amps - 0.020).abs() < 1e-3, "{amps}");
        assert!((volts - 2.0).abs() < 0.05);
    }

    #[test]
    fn a_smaller_resistor_means_more_current_and_a_little_more_voltage() {
        let f = figures();
        let (v1, i1) = f.solve(5.0, 150.0);
        let (v2, i2) = f.solve(5.0, 75.0);
        assert!(i2 > i1 && v2 > v1);
    }
}
