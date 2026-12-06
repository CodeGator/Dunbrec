//! The look of the interface: colours, corners, spacing and scrolling. It is
//! meant to match Adua, the other CodeGator program, whose dark theme this is
//! taken from; the light theme has the same shapes and blue, in light colours.
//! Spacing between items is left as egui has it, which suits the denser panels
//! here.

use egui::{Color32, Context, CornerRadius, Margin, Shadow, Stroke, Style, Theme, vec2};

/// The blue of selections and of the main button of a dialog (Adua's).
const BLUE: Color32 = Color32::from_rgb(55, 100, 180);

/// Colours that differ between the themes.
struct Palette {
    /// Behind the panels.
    panel: Color32,
    /// Popups and message boxes: apart from the panels behind them.
    window: Color32,
    window_edge: Color32,
    /// Text boxes and other hollows.
    hollow: Color32,
    /// A button at rest, under the pointer, and pressed.
    button: [Color32; 3],
    text: Color32,
    text_open: Color32,
    text_weak: Color32,
    /// The shadow of a popup (opacity).
    shadow: u8,
}

const DARK: Palette = Palette {
    panel: Color32::from_rgb(36, 38, 43),
    window: Color32::from_rgb(58, 62, 71),
    window_edge: Color32::from_rgb(104, 110, 124),
    hollow: Color32::from_rgb(26, 28, 32),
    button: [
        Color32::from_rgb(84, 90, 103),
        Color32::from_rgb(100, 107, 122),
        Color32::from_rgb(72, 78, 90),
    ],
    text: Color32::from_gray(228),
    text_open: Color32::WHITE,
    text_weak: Color32::from_gray(178),
    shadow: 110,
};

const LIGHT: Palette = Palette {
    panel: Color32::from_rgb(238, 240, 244),
    window: Color32::from_rgb(250, 251, 253),
    window_edge: Color32::from_rgb(165, 172, 186),
    hollow: Color32::from_rgb(255, 255, 255),
    button: [
        Color32::from_rgb(222, 226, 234),
        Color32::from_rgb(208, 214, 226),
        Color32::from_rgb(194, 201, 216),
    ],
    text: Color32::from_gray(36),
    text_open: Color32::BLACK,
    text_weak: Color32::from_gray(100),
    shadow: 60,
};

/// Give both themes the look, and set how fast the wheel scrolls.
pub(crate) fn apply(ctx: &Context) {
    // egui's 40 points a notch feels sluggish.
    ctx.options_mut(|o| o.input_options.line_scroll_speed = 80.0);
    ctx.style_mut_of(Theme::Dark, |s| style(s, &DARK));
    ctx.style_mut_of(Theme::Light, |s| style(s, &LIGHT));
}

fn style(s: &mut Style, p: &Palette) {
    s.spacing.button_padding = vec2(8.0, 4.0);
    s.spacing.window_margin = Margin::same(14);
    // Taller buttons make the lists of a drop-down longer: they should still
    // show whole rather than need scrolling (the speeds are nine).
    s.spacing.combo_height = 360.0;

    let v = &mut s.visuals;
    v.panel_fill = p.panel;
    v.window_fill = p.window;
    v.window_stroke = Stroke::new(1.0_f32, p.window_edge);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.window_shadow = Shadow {
        offset: [0, 6],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(p.shadow),
    };
    v.popup_shadow = v.window_shadow;
    v.extreme_bg_color = p.hollow;
    v.weak_text_color = Some(p.text_weak);
    v.selection.bg_fill = BLUE;
    v.selection.stroke.color = Color32::WHITE;

    v.widgets.noninteractive.fg_stroke.color = p.text;
    v.widgets.open.fg_stroke.color = p.text_open;
    for (widget, fill) in [
        (&mut v.widgets.inactive, p.button[0]),
        (&mut v.widgets.hovered, p.button[1]),
        (&mut v.widgets.active, p.button[2]),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_themes_get_the_look_and_a_button_answers_the_pointer() {
        let ctx = Context::default();
        apply(&ctx);
        for (theme, palette) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
            let s = ctx.style_of(theme);
            assert_eq!(s.visuals.panel_fill, palette.panel);
            assert_eq!(s.visuals.selection.bg_fill, BLUE);
            assert_eq!(s.spacing.button_padding, vec2(8.0, 4.0));
            // The same shapes in both.
            assert_eq!(s.visuals.window_corner_radius, CornerRadius::same(8));
            let w = &s.visuals.widgets;
            assert_eq!(w.hovered.bg_fill, palette.button[1]);
            assert_ne!(w.inactive.bg_fill, w.hovered.bg_fill);
        }
        assert_eq!(ctx.options(|o| o.input_options.line_scroll_speed), 80.0);
    }

    #[test]
    fn dark_buttons_get_lighter_under_the_pointer_and_light_ones_darker() {
        let luma = |c: Color32| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
        assert!(luma(DARK.button[1]) > luma(DARK.button[0]));
        assert!(luma(LIGHT.button[1]) < luma(LIGHT.button[0]));
    }
}
