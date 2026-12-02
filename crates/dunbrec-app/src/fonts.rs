//! The fonts of the interface.

use egui::{FontDefinitions, FontFamily};

/// Signs none of the fonts has, and what to show for each.
const STAND_INS: [(char, &str); 5] = [
    ('✓', "✔"),
    ('✗', "×"),
    ('∥', "||"),
    ('≪', "<<"),
    ('≫', ">>"),
];

/// egui's own fonts, with its fixed-width one also standing in for ordinary
/// text: it has the arrows and other signs that the ordinary one lacks, which
/// otherwise show as empty boxes.
pub(crate) fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.push("Hack".to_owned());
    }
    fonts
}

/// `text` with every sign that cannot be drawn replaced by one that can.
pub(crate) fn showable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match STAND_INS.iter().find(|(sign, _)| *sign == c) {
            Some((_, instead)) => out.push_str(instead),
            None => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::FontId;

    #[test]
    fn the_signs_used_about_circuits_can_be_shown() {
        let ctx = egui::Context::default();
        ctx.set_fonts(definitions());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let signs = showable("→←↑↓↔⇒⟶➔≈≤≥≠≪≫±×÷∼∥∝√∞µμΩΔπτ°²³⁻₁₂½⅓⅔—–‑•…✓✔✗✅❌⚠");
        let missing: String = ctx.fonts_mut(|f| {
            signs
                .chars()
                .filter(|&c| !f.has_glyph(&FontId::proportional(14.0), c))
                .collect()
        });
        assert_eq!(missing, "");
    }
}
