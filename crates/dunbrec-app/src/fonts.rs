//! The fonts of the interface.

use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

/// Signs none of the fonts has, and what to show for each.
const STAND_INS: [(char, &str); 5] = [
    ('✓', "✔"),
    ('✗', "×"),
    ('∥', "||"),
    ('≪', "<<"),
    ('≫', ">>"),
];

/// The ordinary font of Windows, Segoe UI, as Adua uses it, if it is there.
/// It is first, so it draws what it has; egui's own fonts follow, with its
/// fixed-width one also standing in for ordinary text: it has the arrows and
/// other signs that the others lack, which otherwise show as empty boxes.
pub(crate) fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let windows = system_font("segoeui.ttf");
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.push("Hack".to_owned());
        if let Some(bytes) = windows {
            fonts
                .font_data
                .insert("Segoe UI".to_owned(), Arc::new(FontData::from_owned(bytes)));
            family.insert(0, "Segoe UI".to_owned());
        }
    }
    // The ribbon's pictures: Phosphor's, behind Segoe UI.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    fonts
}

/// A font file of Windows, if there is one by that name.
fn system_font(file: &str) -> Option<Vec<u8>> {
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    std::fs::read(std::path::Path::new(&windows).join("Fonts").join(file)).ok()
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
    use crate::RunWithContext as _;
    use egui::FontId;

    #[test]
    fn the_signs_used_about_circuits_can_be_shown() {
        let ctx = egui::Context::default();
        ctx.set_fonts(definitions());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let signs = showable("→←↑↓↔⇒⟶➔≈≤≥≠≪≫±×÷∼∥∝√∞µμΩΔπτ°²³⁻₁₂½⅓⅔—–‑•…✓✔✗");
        // `has_glyph` says no to every sign that only egui's emoji fonts have:
        // since egui 0.36 it compares with the font of the replacement box,
        // which is one of them. These are drawn by those fonts all the same.
        let emoji_font_signs = "✔✅❌⚠";
        let missing: String = ctx.fonts_mut(|f| {
            signs
                .chars()
                .filter(|&c| !emoji_font_signs.contains(c))
                .filter(|&c| !f.has_glyph(&FontId::proportional(14.0), c))
                .collect()
        });
        assert_eq!(missing, "");
    }
}
