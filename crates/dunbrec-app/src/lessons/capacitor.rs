//! The capacitor code, shown on a small ceramic disc with its marking.

use super::*;

/// A ceramic disc capacitor with `marking` printed on it, and two leads.
pub(crate) fn capacitor_disc(ui: &mut Ui, marking: &str) {
    let ink = ui.visuals().text_color();
    let (rect, p) = canvas(ui, vec2(130.0, 96.0));
    let centre = Pos2::new(rect.left() + 65.0, rect.top() + 36.0);
    let lead = Stroke::new(2.0_f32, ink);
    for dx in [-14.0, 14.0] {
        p.line_segment(
            [
                centre + vec2(dx, 26.0),
                Pos2::new(centre.x + dx, rect.bottom() - 2.0),
            ],
            lead,
        );
    }
    p.circle_filled(centre, 34.0, Color32::from_rgb(214, 150, 70));
    p.circle_stroke(centre, 34.0, Stroke::new(1.0_f32, ink));
    p.text(
        centre,
        Align2::CENTER_CENTER,
        marking.trim(),
        egui::FontId::monospace(17.0),
        Color32::from_rgb(40, 20, 0),
    );
}
