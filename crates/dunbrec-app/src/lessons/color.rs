//! The resistor color code, taught: a resistor of three, four or five bands with each band
//! labelled by what it says.

use super::*;

/// The color a band is drawn in (as `calculators::swatch`: 0 to 9, then gold and silver).
fn swatch(index: usize) -> Color32 {
    crate::calculators::swatch(index)
}

/// One band: its color index (0 to 9, 10 gold, 11 silver), what it is, and what it says.
pub(crate) type Band<'a> = (usize, &'a str, String);

/// A resistor with its bands, and under each band what it is and what it says. The tolerance
/// band, if there is one, is the last of `bands` and stands apart from the others.
pub(crate) fn color_resistor(ui: &mut Ui, bands: &[Band<'_>], has_tolerance: bool) {
    let ink = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let width = ui.available_width().min(CONTENT_WIDTH).clamp(220.0, 260.0);
    let (rect, p) = canvas(ui, vec2(width, 90.0));
    let y = rect.top() + 18.0;
    p.line_segment(
        [
            Pos2::new(rect.left() + 6.0, y),
            Pos2::new(rect.right() - 6.0, y),
        ],
        Stroke::new(3.0_f32, ink),
    );
    let body = Rect::from_center_size(Pos2::new(rect.center().x, y), vec2(width * 0.8, 24.0));
    p.rect_filled(body, 8.0, Color32::from_rgb(222, 190, 140));
    // Room for every band, a gap before the tolerance, and an edge at each end.
    let gap = if has_tolerance { 0.6 } else { 0.0 };
    let step = body.width() / (bands.len() as f32 + 1.0 + gap);
    // Where the bands are close, the captions are short.
    let short = step < 44.0;
    for (k, (color, name, value)) in bands.iter().enumerate() {
        let name = match (short, *name) {
            (true, "1st digit") => "1st",
            (true, "2nd digit") => "2nd",
            (true, "3rd digit") => "3rd",
            (true, "Multiplier") => "Mult.",
            (true, "Tolerance") => "Tol.",
            (_, name) => name,
        };
        let apart = if has_tolerance && k + 1 == bands.len() {
            gap * step
        } else {
            0.0
        };
        let x = body.left() + step * (1.0 + k as f32) + apart;
        let band = Rect::from_min_max(
            Pos2::new(x - 4.0, body.top()),
            Pos2::new(x + 4.0, body.bottom()),
        );
        p.rect_filled(band, 0.0, swatch(*color));
        // An outline, so that a white band shows against the body.
        p.rect_stroke(
            band,
            0.0,
            Stroke::new(1.0_f32, weak),
            egui::StrokeKind::Inside,
        );
        // Without captions, as in a quiz, the bands are all there is.
        if name.is_empty() && value.is_empty() {
            continue;
        }
        let drop = body.bottom() + 4.0;
        p.line_segment(
            [Pos2::new(x, body.bottom()), Pos2::new(x, drop + 2.0)],
            Stroke::new(1.0_f32, weak),
        );
        label(&p, Pos2::new(x, drop + 4.0), Align2::CENTER_TOP, name, weak);
        label(
            &p,
            Pos2::new(x, drop + 20.0),
            Align2::CENTER_TOP,
            value,
            ink,
        );
    }
}
