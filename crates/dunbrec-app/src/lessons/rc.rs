//! RC and RL, taught: a tank filling through a narrow tap, and the curve it follows.

use super::*;

/// The figures of a resistor with a capacitor or an inductor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TimeFigures {
    pub ohms: f64,
    /// The capacitance (F) or the inductance (H).
    pub value: f64,
    pub inductor: bool,
    pub tau: f64,
    pub cutoff: f64,
}

/// The share of the way there after `taus` time constants.
fn filled(taus: f64) -> f64 {
    1.0 - (-taus).exp()
}

/// Seconds the animation takes to go from empty to five time constants, and to rest after.
const RUN: f64 = 6.0;
const REST: f64 = 1.5;

/// The tank and the curve, side by side.
pub(crate) fn time_row(ui: &mut Ui, f: TimeFigures) {
    let width = ui.available_width().min(CONTENT_WIDTH);
    let tank = 180.0_f32;
    let rest = (width - tank - 18.0).clamp(260.0, 600.0);
    // Where the animation is, as a number of time constants.
    let now = ui.input(|i| i.time) % (RUN + REST);
    let taus = 5.0 * (now / RUN).min(1.0);
    ui.horizontal_wrapped(|ui| {
        tank_picture(ui, f, taus, tank);
        curve_picture(ui, f, taus, rest);
    });
    ui.ctx().request_repaint();
}

fn tank_picture(ui: &mut Ui, f: TimeFigures, taus: f64, width: f32) {
    let ink = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let color = if f.inductor { AMPS } else { VOLTS };
    let (rect, p) = canvas(ui, vec2(width, 280.0));
    let tank = Rect::from_min_max(
        Pos2::new(rect.center().x - 38.0, rect.top() + 96.0),
        Pos2::new(rect.center().x + 38.0, rect.bottom() - 30.0),
    );
    let level = filled(taus) as f32;
    let water = Rect::from_min_max(
        Pos2::new(tank.left(), tank.bottom() - tank.height() * level),
        tank.right_bottom(),
    );
    p.rect_filled(water, 0.0, color.gamma_multiply(0.7));
    p.rect_stroke(
        tank,
        0.0,
        Stroke::new(2.0_f32, ink),
        egui::StrokeKind::Inside,
    );
    // The tap: a resistor feeding the tank from a supply, which is the full level.
    let x = tank.center().x;
    p.line_segment(
        [
            Pos2::new(x, rect.top() + 8.0),
            Pos2::new(x, rect.top() + 24.0),
        ],
        Stroke::new(2.0_f32, ink),
    );
    zigzag(
        &p,
        Pos2::new(x, rect.top() + 24.0),
        Pos2::new(x, rect.top() + 72.0),
        Stroke::new(2.0_f32, ink),
    );
    p.line_segment(
        [Pos2::new(x, rect.top() + 72.0), Pos2::new(x, tank.top())],
        Stroke::new(2.0_f32, ink),
    );
    // Drops fall while it is filling, fewer as it fills.
    let time = ui.input(|i| i.time) as f32;
    if level < 0.98 {
        let pace = 0.4 + 1.6 * (1.0 - level);
        for k in 0..3 {
            let y = rect.top()
                + 76.0
                + ((time * 40.0 * pace + 20.0 * k as f32) % 60.0)
                    .min(tank.top() - rect.top() - 76.0);
            dot(&p, Pos2::new(x, y.min(tank.top() - 2.0)), color);
        }
    }
    label(
        &p,
        Pos2::new(x + 30.0, rect.top() + 48.0),
        Align2::LEFT_CENTER,
        &format_value(f.ohms, "Ω"),
        OHMS,
    );
    let name = if f.inductor {
        "Inductor current"
    } else {
        "Capacitor voltage"
    };
    label(
        &p,
        Pos2::new(x, tank.bottom() + 6.0),
        Align2::CENTER_TOP,
        name,
        weak,
    );
    label(
        &p,
        Pos2::new(tank.center().x, (water.top() + tank.bottom()) / 2.0),
        Align2::CENTER_CENTER,
        &format!("{:.0} %", level * 100.0),
        Color32::WHITE,
    );
}

fn curve_picture(ui: &mut Ui, f: TimeFigures, taus: f64, width: f32) {
    let ink = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let color = if f.inductor { AMPS } else { VOLTS };
    let (rect, p) = canvas(ui, vec2(width, 280.0));
    let plot = Rect::from_min_max(rect.min + vec2(50.0, 30.0), rect.max - vec2(40.0, 52.0));
    p.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.0_f32, weak),
        egui::StrokeKind::Inside,
    );
    let x_of = |t: f64| plot.left() + plot.width() * (t / 5.0) as f32;
    let y_of = |share: f64| plot.bottom() - plot.height() * share as f32;
    for share in [0.0, 0.5, 1.0] {
        let y = y_of(share);
        p.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(0.5_f32, weak),
        );
        label(
            &p,
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            &format!("{:.0} %", share * 100.0),
            weak,
        );
    }
    for k in 1..=5 {
        let x = x_of(f64::from(k));
        p.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(0.5_f32, weak),
        );
        label(
            &p,
            Pos2::new(x, plot.bottom() + 6.0),
            Align2::CENTER_TOP,
            &format!("{k}τ"),
            weak,
        );
        label(
            &p,
            Pos2::new(x, plot.bottom() + 22.0),
            Align2::CENTER_TOP,
            &format_value(f.tau * f64::from(k), "s"),
            weak,
        );
        let here = Pos2::new(x, y_of(filled(f64::from(k))));
        dot(&p, here, weak);
        label(
            &p,
            here + vec2(4.0, 8.0),
            Align2::LEFT_TOP,
            &format!("{:.0} %", filled(f64::from(k)) * 100.0),
            weak,
        );
    }
    // The whole curve faintly, and the part reached so far boldly.
    let points = |upto: f64| -> Vec<Pos2> {
        (0..=200)
            .map(|k| {
                let t = upto * f64::from(k) / 200.0;
                Pos2::new(x_of(t), y_of(filled(t)))
            })
            .collect()
    };
    p.add(egui::Shape::line(
        points(5.0),
        Stroke::new(1.5_f32, color.gamma_multiply(0.35)),
    ));
    p.add(egui::Shape::line(points(taus), Stroke::new(3.0_f32, color)));
    dot(&p, Pos2::new(x_of(taus), y_of(filled(taus))), ink);
    label(
        &p,
        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
        Align2::LEFT_TOP,
        "Share of the way to full, against time",
        weak,
    );
}

/// What changes the speed, and the idea behind it.
pub(crate) fn time_notes(ui: &mut Ui, shown: Option<TimeFigures>) {
    if let Some(f) = shown {
        let text = PLAIN;
        let secs = |s: f64| format_value(s, "s");
        let hertz = |h: f64| format_value(h, "Hz");
        let other = if f.inductor {
            "inductance"
        } else {
            "capacitance"
        };
        // More resistance slows a capacitor, but speeds an inductor, whose τ is L ÷ R.
        let by_resistance = if f.inductor { f.tau / 2.0 } else { f.tau * 2.0 };
        what_if_block(
            ui,
            &[
                vec![
                    part("Double the resistance: τ becomes ", text),
                    part(secs(by_resistance), VOLTS),
                    part(" and the cutoff becomes ", text),
                    part(hertz(1.0 / (std::f64::consts::TAU * by_resistance)), WATTS),
                    part(
                        if f.inductor {
                            " (more resistance makes an inductor settle faster)."
                        } else {
                            "."
                        },
                        text,
                    ),
                ],
                vec![
                    part(format!("Double the {other}: τ doubles to "), text),
                    part(secs(f.tau * 2.0), VOLTS),
                    part(" and the cutoff halves to ", text),
                    part(hertz(f.cutoff / 2.0), WATTS),
                    part(".", text),
                ],
                vec![
                    part("After ", text),
                    part(secs(f.tau), VOLTS),
                    part(" it is 63 % of the way; after ", text),
                    part(secs(f.tau * 5.0), VOLTS),
                    part(" it is 99 % there, which is as good as done.", text),
                ],
            ],
        );
        ui.add_space(10.0);
    }
    idea_card(
        ui,
        &[
            vec![part(
                "A capacitor charges through a resistor like a tank filling through a narrow tap: quickly at first, then more slowly as it fills.",
                PLAIN,
            )],
            vec![
                part("The ", PLAIN),
                part("time constant", OHMS),
                part(
                    " τ is how long it takes to get 63 % of the way. An inductor does the same with its current, since a current cannot jump.",
                    PLAIN,
                ),
            ],
        ],
        "τ = R × C        τ = L ÷ R        cutoff = 1 ÷ (2π τ)",
        "More capacitance or more inductance makes a slower circuit with a lower cutoff.",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_filled_after_whole_time_constants() {
        assert!((filled(0.0)).abs() < 1e-12);
        assert!((filled(1.0) - 0.632_120_558_8).abs() < 1e-9);
        assert!((filled(5.0) - 0.993_262_053).abs() < 1e-9);
    }
}
