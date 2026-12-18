//! Series and parallel, taught: lengths that add, and lanes whose widths add.

use super::*;
use dunbrec_core::calc;

/// The most lanes drawn: more would be too crowded to read.
const MOST_DRAWN: usize = 8;

/// The lesson for `values` (at least two), or just the idea.
pub(crate) fn parallel(ui: &mut Ui, values: Option<&[f64]>) {
    if let Some(values) = values.filter(|v| v.len() >= 2 && v.iter().all(|&r| r > 0.0)) {
        let width = ui.available_width().min(CONTENT_WIDTH);
        let half = ((width - 12.0) / 2.0).clamp(280.0, 440.0);
        ui.horizontal_wrapped(|ui| {
            series_picture(ui, values, half);
            parallel_picture(ui, values, half);
        });
        ui.add_space(10.0);
        notes(ui, values);
        ui.add_space(10.0);
    }
    idea_card(
        ui,
        &[
            vec![
                part("In ", PLAIN),
                part("series", OHMS),
                part(
                    " there is one path: the same current goes through every resistor, and their resistances add.",
                    PLAIN,
                ),
            ],
            vec![
                part("In ", PLAIN),
                part("parallel", OHMS),
                part(
                    " there are several paths across the same voltage. Each is another way for current to get through, so the total resistance is less than any one of them.",
                    PLAIN,
                ),
            ],
        ],
        "Series: R = R1 + R2 + …       Parallel: 1/R = 1/R1 + 1/R2 + …",
        "In parallel the current takes the easy way: most goes through the smallest resistor.",
    );
}

/// The resistors end to end, each as long as its resistance, with the same dots through all.
fn series_picture(ui: &mut Ui, values: &[f64], width: f32) {
    let ink = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let total = calc::series(values);
    let (rect, p) = canvas(ui, vec2(width, 150.0));
    let (left, right) = (rect.left() + 10.0, rect.right() - 10.0);
    let y = rect.top() + 56.0;
    label(
        &p,
        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
        Align2::LEFT_TOP,
        "In series: the lengths add up",
        weak,
    );
    let span = right - left;
    let mut x = left;
    for (n, &r) in values.iter().enumerate() {
        let len = (span * (r / total) as f32).max(18.0).min(span);
        let shade = if n % 2 == 0 { 0.9 } else { 0.55 };
        let block = Rect::from_min_max(
            Pos2::new(x, y - 16.0),
            Pos2::new((x + len).min(right), y + 16.0),
        );
        p.rect_filled(block, 3.0, OHMS.gamma_multiply(shade));
        if len > 40.0 {
            label(
                &p,
                block.center(),
                Align2::CENTER_CENTER,
                &format_value(r, "Ω"),
                Color32::WHITE,
            );
        }
        x += len;
    }
    // The same dots all the way along: one path, one current.
    let time = ui.input(|i| i.time) as f32;
    flow(
        &p,
        Pos2::new(left, y + 28.0),
        Pos2::new(right, y + 28.0),
        time * 40.0,
    );
    // A bracket for the total.
    let bottom = y + 52.0;
    p.line_segment(
        [Pos2::new(left, bottom - 6.0), Pos2::new(left, bottom)],
        Stroke::new(1.5_f32, ink),
    );
    p.line_segment(
        [Pos2::new(left, bottom), Pos2::new(right, bottom)],
        Stroke::new(1.5_f32, ink),
    );
    p.line_segment(
        [Pos2::new(right, bottom - 6.0), Pos2::new(right, bottom)],
        Stroke::new(1.5_f32, ink),
    );
    label(
        &p,
        Pos2::new((left + right) / 2.0, bottom + 6.0),
        Align2::CENTER_TOP,
        &format!("Total {}", format_value(total, "Ω")),
        OHMS,
    );
    ui.ctx().request_repaint();
}

/// The resistors side by side as lanes, each as wide as it is easy to get through, with dots going
/// faster through the wider ones; the total is wider than any.
fn parallel_picture(ui: &mut Ui, values: &[f64], width: f32) {
    let ink = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let drawn = values.len().min(MOST_DRAWN);
    let height = 50.0 + 34.0 * (drawn as f32 + 1.0);
    let (rect, p) = canvas(ui, vec2(width, height.max(150.0)));
    label(
        &p,
        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
        Align2::LEFT_TOP,
        "In parallel: the lane widths add up",
        weak,
    );
    let conductance: Vec<f64> = values.iter().map(|r| 1.0 / r).collect();
    let total = calc::parallel(values);
    let all = 1.0 / total;
    let widest = all.max(1e-30);
    let (left, right) = (rect.left() + 120.0, rect.right() - 10.0);
    let time = ui.input(|i| i.time) as f32;
    let lane = |p: &egui::Painter, y: f32, g: f64, color: Color32, name: &str| {
        // The lane is as wide as its conductance, against the total's.
        let thick = (4.0 + 24.0 * (g / widest) as f32).min(28.0);
        let band = Rect::from_min_max(
            Pos2::new(left, y - thick / 2.0),
            Pos2::new(right, y + thick / 2.0),
        );
        p.rect_filled(band, 3.0, color.gamma_multiply(0.45));
        flow(
            p,
            Pos2::new(left, y),
            Pos2::new(right, y),
            time * (14.0 + 90.0 * (g / widest) as f32),
        );
        label(
            p,
            Pos2::new(left - 8.0, y),
            Align2::RIGHT_CENTER,
            name,
            color,
        );
    };
    for (n, (&g, &r)) in conductance.iter().zip(values).enumerate().take(drawn) {
        lane(
            &p,
            rect.top() + 50.0 + 34.0 * n as f32,
            g,
            OHMS,
            &format_value(r, "Ω"),
        );
    }
    if values.len() > drawn {
        label(
            &p,
            Pos2::new(left, rect.top() + 50.0 + 34.0 * drawn as f32 - 12.0),
            Align2::LEFT_CENTER,
            &format!("and {} more", values.len() - drawn),
            weak,
        );
    }
    let y = rect.top() + 50.0 + 34.0 * drawn as f32 + if values.len() > drawn { 14.0 } else { 0.0 };
    p.line_segment(
        [Pos2::new(left, y - 17.0), Pos2::new(right, y - 17.0)],
        Stroke::new(1.0_f32, weak),
    );
    lane(
        &p,
        y + 6.0,
        all,
        ink,
        &format!("Total {}", format_value(total, "Ω")),
    );
    ui.ctx().request_repaint();
}

fn notes(ui: &mut Ui, values: &[f64]) {
    let text = PLAIN;
    let series = calc::series(values);
    let total = calc::parallel(values);
    let biggest = values.iter().copied().fold(f64::MIN, f64::max);
    let smallest = values.iter().copied().fold(f64::MAX, f64::min);
    let share = (1.0 / smallest) / (1.0 / total) * 100.0;
    let ohms = |r: f64| format_value(r, "Ω");
    let with_another = calc::parallel(&[total, smallest]);
    what_if_block(
        ui,
        &[
            vec![
                part("In series the total, ", text),
                part(ohms(series), OHMS),
                part(", is always more than the biggest, ", text),
                part(ohms(biggest), OHMS),
                part(".", text),
            ],
            vec![
                part("In parallel the total, ", text),
                part(ohms(total), OHMS),
                part(", is always less than the smallest, ", text),
                part(ohms(smallest), OHMS),
                part(".", text),
            ],
            vec![
                part("The smallest, ", text),
                part(ohms(smallest), OHMS),
                part(", takes ", text),
                part(format!("{share:.0} %"), AMPS),
                part(
                    " of the current in parallel, because it is the easiest way through.",
                    text,
                ),
            ],
            vec![
                part("Add another ", text),
                part(ohms(smallest), OHMS),
                part(" in parallel and the total falls to ", text),
                part(ohms(with_another), OHMS),
                part(": more paths always make it easier.", text),
            ],
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_resistor_takes_the_biggest_share_of_the_current() {
        let values = [100.0, 220.0, 4700.0];
        let total = calc::parallel(&values);
        let shares: Vec<f64> = values.iter().map(|r| (1.0 / r) / (1.0 / total)).collect();
        assert!((shares.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert!(shares[0] > shares[1] && shares[1] > shares[2]);
    }
}
