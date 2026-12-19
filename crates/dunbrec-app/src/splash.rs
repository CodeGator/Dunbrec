//! The splash screen: a big Northman hefts his axe onto his shoulder and grins, then the name
//! slams down.
//!
//! It is drawn entirely with egui's painter (no image files), so it scales to any window. It
//! has a window of its own, so the program's window can stay hidden until it is over. Call
//! [`Splash::show`] once per frame; while it returns `true` the program should draw nothing.
//! It ends by itself, or on a click or key press.

use egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, vec2};

/// The program's name, in the title.
const NAME: &str = "DUNBREC";
/// What the program is, under the title (drawn letter-spaced); leave it empty for none.
const TAGLINE: &str = "CIRCUIT DESIGN TOOLKIT";
/// A small joke under that, in the Northman's voice; leave it empty for none.
const QUIP: &str = "Back to the breadboard!";

/// The size of the splash window, in points.
const WINDOW: [f32; 2] = [640.0, 380.0];

/// When (in seconds) he hefts the axe.
const T_HEFT: f64 = 1.1;
/// When (in seconds) the grin starts to spread.
const T_GRIN: f64 = 1.9;
/// How long the fade-out at the end lasts.
const FADE: f64 = 0.5;
/// When the whole splash is over.
const TOTAL: f64 = T_GRIN + 4.2 + FADE;

/// The splash screen's state.
#[derive(Debug, Default)]
pub(crate) struct Splash {
    start: Option<f64>,
    done: bool,
}

impl Splash {
    /// A splash that has not started yet; it starts at the first call to [`Splash::show`].
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// A splash that is already over: for tests and screenshot runs, which have none.
    pub(crate) fn skipped() -> Self {
        Self {
            start: None,
            done: true,
        }
    }

    /// Shows the splash in a small window of its own, centred on the monitor, while the
    /// program's window is hidden, and shows the program when it is over. Returns `true` while
    /// it is still showing.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> bool {
        if self.done {
            return false;
        }
        let now = ctx.input(|i| i.time);
        let start = *self.start.get_or_insert(now);
        let t = now - start;
        // The program's window is kept hidden (eframe shows it after its first frame whatever it
        // was built with).
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::Visible(false),
        );
        let size = vec2(WINDOW[0], WINDOW[1]);
        let mut builder = egui::ViewportBuilder::default()
            .with_title("Dunbrec")
            .with_inner_size(size)
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top();
        if let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) {
            builder = builder.with_position(((monitor - size) * 0.5).to_pos2());
        }
        let mut skip = false;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("dunbrec_splash"),
            builder,
            |ctx, _class| {
                skip = ctx.input(|i| {
                    i.pointer.any_click()
                        || i.events
                            .iter()
                            .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
                });
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        let rect = ui.max_rect();
                        let mut painter = ui.painter_at(rect);
                        painter.set_opacity(1.0 - smooth((t - (TOTAL - FADE)) / FADE));
                        draw_scene(&painter, rect, t);
                    });
            },
        );
        if skip || t >= TOTAL {
            self.done = true;
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
            ctx.request_repaint();
            return false;
        }
        ctx.request_repaint();
        true
    }
}

// ---------------------------------------------------------------- helpers

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp2(a: (f32, f32), b: (f32, f32), t: f32) -> (f32, f32) {
    (lerp(a.0, b.0, t), lerp(a.1, b.1, t))
}

fn smooth(x: f64) -> f32 {
    let x = x.clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x)
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

/// A repeatable pseudo-random number in `0..=1`, so the embers are the same every time.
fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    x = ((x >> ((x >> 28) + 4)) ^ x).wrapping_mul(277_803_737);
    (((x >> 22) ^ x) as f32) / (u32::MAX as f32)
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// A soft glow on a line: brightest at `hot_x` on the row `y_hot`, fading sideways (over
/// `spread`) and towards the row `y_far`. A grid of plain triangles, like the sky.
fn glow_band(
    p: &egui::Painter,
    (hot_x, spread): (f32, f32),
    (y_hot, y_far): (f32, f32),
    (r, g, b): (u8, u8, u8),
    alpha: f32,
) {
    let across = [-1.0_f32, -0.6, -0.3, 0.0, 0.3, 0.6, 1.0];
    let weight = [0.0_f32, 0.35, 0.75, 1.0, 0.75, 0.35, 0.0];
    let rows = [(0.0_f32, 1.0_f32), (0.4, 0.5), (1.0, 0.0)];
    let mut mesh = egui::Mesh::default();
    for (along, fade) in rows {
        for (x, w) in across.iter().zip(weight) {
            let a = (alpha * w * fade).clamp(0.0, 1.0);
            let part = |c: u8| (f32::from(c) * a) as u8;
            mesh.colored_vertex(
                Pos2::new(hot_x + x * spread, lerp(y_hot, y_far, along)),
                Color32::from_rgba_premultiplied(part(r), part(g), part(b), (a * 255.0) as u8),
            );
        }
    }
    let cols = across.len() as u32;
    for row in 0..(rows.len() as u32 - 1) {
        for c in 0..cols - 1 {
            let i = row * cols + c;
            mesh.add_triangle(i, i + 1, i + cols);
            mesh.add_triangle(i + 1, i + cols + 1, i + cols);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// A thick line with round ends.
fn limb(p: &egui::Painter, a: Pos2, b: Pos2, w: f32, col: Color32) {
    p.line_segment([a, b], Stroke::new(w, col));
    p.circle_filled(a, w * 0.5, col);
    p.circle_filled(b, w * 0.5, col);
}

// ------------------------------------------------------------------ scene

fn draw_scene(p: &egui::Painter, rect: Rect, t: f64) {
    let w = rect.width();
    let h = rect.height();
    let k = h / 460.0;
    let tf = t as f32;

    // Sky.
    let mut mesh = egui::Mesh::default();
    let top = rgb(8, 10, 12);
    let bot = rgb(34, 26, 22);
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bot);
    mesh.colored_vertex(rect.left_bottom(), bot);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));

    let ground_y = rect.min.y + h * 0.80;

    // Firelight behind him, flickering.
    let flick = 0.8 + 0.2 * (tf * 9.0).sin() + 0.1 * (tf * 23.0).sin();
    let glow_c = Pos2::new(rect.min.x + w * 0.29, ground_y - h * 0.12);
    glow_band(
        p,
        (glow_c.x, 0.42 * w),
        (ground_y, ground_y - 0.8 * h),
        (255, 120, 40),
        0.36 * flick,
    );

    // Pines, two rows.
    for (row, col, scale) in [
        (0u32, rgb(18, 22, 20), 0.8_f32),
        (1u32, rgb(11, 14, 13), 1.15),
    ] {
        let n = 20u32;
        for j in 0..n {
            let x = rect.min.x + w * (j as f32 + hash(j + row * 50)) / n as f32;
            let hgt = h * (0.14 + 0.16 * hash(j + row * 50 + 25)) * scale;
            let hw = hgt * 0.22;
            for tier in 0..3u8 {
                let f = f32::from(tier);
                let y_base = ground_y - hgt * f / 3.4;
                let y_top = ground_y - hgt * (f + 1.5) / 3.4;
                let half = hw * (1.0 - f * 0.22);
                p.add(Shape::convex_polygon(
                    vec![
                        Pos2::new(x - half, y_base),
                        Pos2::new(x + half, y_base),
                        Pos2::new(x, y_top),
                    ],
                    col,
                    Stroke::NONE,
                ));
            }
        }
    }

    // Ground, lit from the left.
    p.rect_filled(
        Rect::from_min_max(Pos2::new(rect.min.x, ground_y), rect.max),
        0.0,
        rgb(34, 27, 24),
    );
    glow_band(
        p,
        (glow_c.x, 0.38 * w),
        (ground_y, ground_y + 0.22 * h),
        (255, 120, 40),
        0.2 * flick,
    );
    p.line_segment(
        [
            Pos2::new(rect.min.x, ground_y),
            Pos2::new(rect.max.x, ground_y),
        ],
        Stroke::new(2.0, rgb(92, 62, 44)),
    );

    // The Northman, shaking for a moment when the axe lands.
    let dt = t - (T_HEFT + 0.22);
    let (mut sx, mut sy) = (0.0_f32, 0.0_f32);
    if (0.0..0.5).contains(&dt) {
        let amp = 5.0 * (-9.0 * dt).exp() as f32 * k;
        sx = (dt * 90.0).sin() as f32 * amp * 0.5;
        sy = (dt * 75.0).cos() as f32 * amp;
    }
    let origin = Pos2::new(rect.min.x + w * 0.29 + sx, ground_y + 6.0 + sy);
    draw_northman(p, origin, h * 0.0046, t);

    // Embers rising.
    for i in 0..110u32 {
        let spd = 0.05 + 0.12 * hash(i * 4 + 2);
        let x = fract(hash(i * 4) + (tf * 0.8 + i as f32).sin() * 0.02 + tf * spd * 0.12);
        let y = 1.0 - fract(hash(i * 4 + 1) + tf * spd);
        let size = (0.8 + 1.6 * hash(i * 4 + 3)) * k;
        let a = (0.3 + 0.6 * hash(i * 4 + 3)) * (0.55 + 0.45 * (tf * 6.0 + i as f32 * 3.1).sin());
        p.circle_filled(
            Pos2::new(rect.min.x + x * w, rect.min.y + y * h),
            size,
            rgba(255, (110.0 + 110.0 * hash(i * 4 + 1)) as u8, 40, a),
        );
    }

    draw_title(p, rect, t);
}

// ------------------------------------------------------------- Northman

fn draw_northman(p: &egui::Painter, o: Pos2, s: f32, t: f64) {
    // Heft: 0 is the axe resting head-down, 1 is the axe on his shoulder. A small wind-up
    // before it, and a bounce after.
    let dh = t - T_HEFT;
    let q: f32 = if dh < -0.25 {
        0.0
    } else if dh < 0.0 {
        -0.07 * ((dh + 0.25) / 0.25 * std::f64::consts::PI).sin() as f32
    } else {
        (1.0 - (-5.0 * dh).exp() * (7.0 * dh).cos()) as f32
    };
    let qc = q.clamp(0.0, 1.0);

    // The grin spreads, and he laughs (without a sound) for a while.
    let dg = t - T_GRIN;
    let g = smooth(dg / 0.5);
    let laugh = g * (-0.4 * (dg - 0.6).max(0.0)).exp() as f32;
    let tf = t as f32;
    let shake = (tf * 21.0).sin() * laugh * 0.9;
    let bob = (tf * 21.0 + 1.2).sin().abs() * laugh * 1.2;
    let breath = (tf * 2.2).sin() * 0.5;

    let at = |x: f32, y: f32| o + vec2(x * s, y * s);

    let fur = rgb(128, 106, 82);
    let fur_light = rgb(170, 148, 118);
    let leather = rgb(98, 70, 46);
    let leather_dark = rgb(62, 44, 30);
    let trousers = rgb(70, 60, 50);
    let skin = rgb(206, 158, 126);
    let skin_dark = rgb(172, 122, 94);
    let beard = rgb(146, 82, 44);
    let beard_dark = rgb(104, 56, 30);
    let hair = rgb(88, 50, 28);
    let steel = rgb(160, 168, 180);
    let wood = rgb(112, 78, 46);
    let iron = rgb(72, 76, 84);
    let brass = rgb(196, 160, 74);

    // Shadow.
    p.add(Shape::ellipse_filled(
        at(0.0, 0.5),
        vec2(26.0 * s, 4.5 * s),
        rgba(0, 0, 0, 0.4),
    ));

    // Legs and fur-wrapped boots.
    for side in [-1.0_f32, 1.0] {
        limb(
            p,
            at(side * 8.0, -50.0),
            at(side * 11.0, -9.0),
            13.0 * s,
            trousers,
        );
        p.rect_filled(
            Rect::from_center_size(at(side * 12.0, -4.5), vec2(17.0 * s, 10.0 * s)),
            2.0,
            leather_dark,
        );
        p.rect_filled(
            Rect::from_center_size(at(side * 11.5, -11.0), vec2(18.0 * s, 5.0 * s)),
            2.0,
            fur,
        );
    }

    // Torso: leather jerkin, belt, straps.
    let sh = shake;
    let top_y = -84.0 - breath;
    p.add(Shape::convex_polygon(
        vec![
            at(-22.0 + sh, top_y),
            at(22.0 + sh, top_y),
            at(16.0, -46.0),
            at(-16.0, -46.0),
        ],
        leather,
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![
            at(-16.0, -46.0),
            at(16.0, -46.0),
            at(17.5, -33.0),
            at(-17.5, -33.0),
        ],
        leather_dark,
        Stroke::NONE,
    ));
    for x in [-10.0_f32, -3.5, 3.5, 10.0] {
        p.line_segment(
            [at(x, -45.0), at(x * 1.08, -33.5)],
            Stroke::new(0.8 * s, rgb(40, 28, 20)),
        );
    }
    p.line_segment(
        [at(-16.0, -47.0), at(16.0, -47.0)],
        Stroke::new(5.0 * s, leather_dark),
    );
    p.rect_filled(
        Rect::from_center_size(at(0.0, -47.0), vec2(7.0 * s, 6.0 * s)),
        1.0,
        brass,
    );
    for y in [-78.0_f32, -73.0, -68.0, -63.0] {
        p.line_segment(
            [at(-2.5 + sh * 0.5, y), at(2.5 + sh * 0.5, y)],
            Stroke::new(0.9 * s, rgb(196, 178, 138)),
        );
    }

    // Left arm hangs, the fist drifting up to his belt as he grins.
    let sh_l = at(-21.0 + sh, -80.0 - breath);
    let hl = lerp2((-28.0, -50.0), (-21.0, -57.0), g);
    let hand_l = at(hl.0, hl.1);
    let mid_l = Pos2::new(
        (sh_l.x + hand_l.x) * 0.5 - 6.0 * s,
        (sh_l.y + hand_l.y) * 0.5 + 1.0 * s,
    );
    limb(p, sh_l, mid_l, 11.0 * s, leather);
    limb(p, mid_l, hand_l, 9.5 * s, skin);
    p.line_segment([mid_l, hand_l], Stroke::new(10.5 * s, leather_dark));
    p.circle_filled(hand_l, 5.2 * s, skin);

    // Right arm and axe: head down at his feet, then up on his shoulder.
    let sh_r = at(21.0 + sh, -80.0 - breath);
    let hr = lerp2((28.0, -58.0), (17.0, -67.0), qc);
    let hand_r = at(hr.0, hr.1);
    let mid_r = Pos2::new(
        (sh_r.x + hand_r.x) * 0.5 + 6.0 * s,
        (sh_r.y + hand_r.y) * 0.5 + 3.0 * s,
    );
    let phi = lerp(3.0, 0.35, q);
    let dir = vec2(phi.sin(), -phi.cos());
    let perp = vec2(-dir.y, dir.x);
    let pt = |u: f32, v: f32| hand_r + dir * (u * s) + perp * (v * s);
    p.line_segment([pt(-10.0, 0.0), pt(66.0, 0.0)], Stroke::new(3.8 * s, wood));
    p.add(Shape::convex_polygon(
        vec![pt(46.0, 2.0), pt(60.0, 2.0), pt(64.0, 22.0), pt(40.0, 14.0)],
        steel,
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![pt(46.0, -2.0), pt(60.0, -2.0), pt(55.0, -9.0)],
        steel,
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![pt(44.0, -3.5), pt(62.0, -3.5), pt(62.0, 3.5), pt(44.0, 3.5)],
        iron,
        Stroke::NONE,
    ));
    p.line_segment(
        [pt(64.0, 22.0), pt(40.0, 14.0)],
        Stroke::new(1.3 * s, rgb(240, 244, 250)),
    );
    limb(p, sh_r, mid_r, 11.0 * s, leather);
    limb(p, mid_r, hand_r, 9.5 * s, skin);
    p.line_segment([mid_r, hand_r], Stroke::new(10.5 * s, leather_dark));
    p.circle_filled(hand_r, 5.2 * s, skin);

    // The glint as the axe lands.
    let dl = t - (T_HEFT + 0.22);
    if (0.05..0.65).contains(&dl) {
        let kk = ((dl - 0.05) / 0.6) as f32;
        let f = (1.0 - kk) * (1.0 - kk);
        let r = 16.0 * s * (0.3 + 0.7 * (kk * 3.0).min(1.0));
        let c = pt(52.0, 18.0);
        let col = rgba(255, 255, 255, f);
        p.line_segment([c - vec2(r, 0.0), c + vec2(r, 0.0)], Stroke::new(1.8, col));
        p.line_segment([c - vec2(0.0, r), c + vec2(0.0, r)], Stroke::new(1.8, col));
        p.circle_filled(c, 3.0 * s * f, col);
    }

    // Fur mantle over the shoulders.
    for j in 0..9u8 {
        let x = -26.0 + f32::from(j) * 6.5;
        let y = -85.0 + (x.abs() * 0.12) - breath;
        let col = if j % 2 == 0 { fur } else { fur_light };
        p.circle_filled(at(x + sh, y), 7.2 * s, col);
    }
    for j in 0..5u8 {
        let x = -12.0 + f32::from(j) * 6.0;
        p.circle_filled(
            at(x + sh, -79.0 - breath),
            5.6 * s,
            if j % 2 == 0 { fur_light } else { fur },
        );
    }

    // ---- Head
    let hx = sh * 0.7;
    let hy = lerp(-93.0, -98.0, qc) - bob + breath * 0.3;
    let hc = at(hx, hy);
    // Hair behind the head.
    p.circle_filled(at(hx, hy - 3.0), 13.0 * s, hair);
    for j in 0..9u8 {
        let a = -2.8 + f32::from(j) * 0.35;
        let base = at(hx + a.cos() * 11.0, hy - 3.0 + a.sin() * 11.0);
        let tip = at(hx + a.cos() * 16.5, hy - 3.0 + a.sin() * 16.5);
        p.line_segment([base, tip], Stroke::new(3.2 * s, hair));
    }
    // Ears, face, ruddy cheeks.
    for side in [-1.0_f32, 1.0] {
        p.circle_filled(at(hx + side * 10.6, hy + 1.0), 2.8 * s, skin_dark);
    }
    p.add(Shape::ellipse_filled(hc, vec2(10.8 * s, 11.8 * s), skin));
    for side in [-1.0_f32, 1.0] {
        p.circle_filled(
            at(hx + side * 6.6, hy + 4.0),
            3.6 * s,
            rgba(200, 80, 70, 0.28),
        );
    }
    // Hair over the top of the head: thick at the temples and across the crown.
    // A strip of triangles in a mesh: thin pieces drawn as polygons get spikes from egui's
    // edge smoothing.
    let hair_cols = 12u32;
    let mut cap = egui::Mesh::default();
    for c in 0..=hair_cols {
        let a = std::f32::consts::PI * c as f32 / hair_cols as f32;
        cap.colored_vertex(at(hx + 11.0 * a.cos(), hy - 12.0 * a.sin()), hair);
        cap.colored_vertex(at(hx + 9.8 * a.cos(), hy - 5.5 - 2.6 * a.sin()), hair);
    }
    for c in 0..hair_cols {
        let i = c * 2;
        cap.add_triangle(i, i + 2, i + 1);
        cap.add_triangle(i + 2, i + 3, i + 1);
    }
    p.add(Shape::mesh(cap));

    // Beard.
    p.add(Shape::convex_polygon(
        vec![
            at(hx - 11.2, hy + 3.0),
            at(hx + 11.2, hy + 3.0),
            at(hx + 12.0, hy + 10.0),
            at(hx + 7.0, hy + 24.0),
            at(hx, hy + 30.0),
            at(hx - 7.0, hy + 24.0),
            at(hx - 12.0, hy + 10.0),
        ],
        beard,
        Stroke::NONE,
    ));
    for x in [-8.0_f32, -4.0, 0.0, 4.0, 8.0] {
        p.line_segment(
            [
                at(hx + x, hy + 13.0),
                at(hx + x * 1.15, hy + 26.0 - x.abs() * 0.5),
            ],
            Stroke::new(0.8 * s, beard_dark),
        );
    }
    // Nose.
    p.add(Shape::ellipse_filled(
        at(hx, hy + 2.6),
        vec2(3.2 * s, 4.0 * s),
        skin_dark,
    ));
    for side in [-1.0_f32, 1.0] {
        p.circle_filled(at(hx + side * 1.3, hy + 5.4), 0.7 * s, rgb(90, 50, 40));
    }
    // Moustache.
    for side in [-1.0_f32, 1.0] {
        limb(
            p,
            at(hx + side * 0.8, hy + 5.4),
            at(hx + side * 8.6, hy + 7.6),
            3.2 * s,
            beard,
        );
    }

    // Mouth: a crooked, rotten grin.
    let my = hy + 9.4;
    let mw = lerp(4.0, 7.6, g);
    let corner = my - 1.4 * g;
    let top_at = |x: f32| corner + 1.2 * g * (1.0 - (x / mw).powi(2));
    let bot_at = |x: f32| corner + (1.2 + 4.6 * g) * (1.0 - (x / mw).powi(2));
    let cols = 14u32;
    for c in 0..cols {
        let x0 = -mw + 2.0 * mw * c as f32 / cols as f32;
        let x1 = -mw + 2.0 * mw * (c + 1) as f32 / cols as f32;
        p.add(Shape::convex_polygon(
            vec![
                at(hx + x0, top_at(x0)),
                at(hx + x1, top_at(x1)),
                at(hx + x1, bot_at(x1)),
                at(hx + x0, bot_at(x0)),
            ],
            rgb(42, 12, 10),
            Stroke::NONE,
        ));
    }
    if g > 0.12 {
        // Mostly cream, one stained, one broken stump: rough, not rotted through.
        let cream_a = rgb(236, 226, 194);
        let cream_b = rgb(224, 210, 170);
        let cream_c = rgb(210, 190, 140);
        let stained = rgb(190, 158, 98);
        let stump = rgb(132, 108, 66);
        let up_col = [cream_a, cream_b, cream_c, cream_a, stump, stained, cream_b];
        let lo_col = [cream_b, cream_c, stained, cream_a, cream_c];
        let edge = Stroke::new(0.4, rgba(96, 72, 48, 0.55));
        // The gum line along the top of the mouth.
        for c in 0..cols {
            let x0 = -mw + 2.0 * mw * c as f32 / cols as f32;
            let x1 = -mw + 2.0 * mw * (c + 1) as f32 / cols as f32;
            p.line_segment(
                [at(hx + x0, top_at(x0) + 0.2), at(hx + x1, top_at(x1) + 0.2)],
                Stroke::new(1.1 * s, rgb(150, 58, 62)),
            );
        }
        // Upper teeth: tall, short, a gap, a buck tooth, a broken stump.
        let up_h = [2.4_f32, 3.2, 0.0, 3.6, 1.2, 3.0, 2.2];
        let up_lean = [0.4_f32, -0.6, 0.0, 0.9, -0.3, -0.8, 0.5];
        let up_w = [1.7_f32, 1.9, 1.7, 2.5, 1.5, 1.8, 1.7];
        for j in 0..7usize {
            if up_h[j] <= 0.0 {
                continue;
            }
            let x = lerp(-mw + 1.5, mw - 1.5, j as f32 / 6.0);
            let yt = top_at(x);
            let th = (up_h[j] * g).min(bot_at(x) - yt - 0.4).max(0.0);
            let hw = up_w[j] * 0.5;
            let l = up_lean[j] * g;
            p.add(Shape::convex_polygon(
                vec![
                    at(hx + x - hw, yt),
                    at(hx + x + hw, yt),
                    at(hx + x + hw * 0.78 + l, yt + th),
                    at(hx + x - hw * 0.78 + l, yt + th),
                ],
                up_col[j],
                edge,
            ));
        }
        // Lower teeth: a few, crooked.
        let lo_h = [1.6_f32, 0.0, 2.0, 1.3, 1.8];
        let lo_lean = [-0.5_f32, 0.0, 0.7, -0.4, 0.6];
        for j in 0..5usize {
            if lo_h[j] <= 0.0 {
                continue;
            }
            let x = lerp(-mw + 2.2, mw - 2.2, j as f32 / 4.0);
            let yb = bot_at(x);
            let th = (lo_h[j] * g).min(yb - top_at(x) - 0.4).max(0.0);
            let l = lo_lean[j] * g;
            p.add(Shape::convex_polygon(
                vec![
                    at(hx + x - 0.8, yb),
                    at(hx + x + 0.8, yb),
                    at(hx + x + 0.62 + l, yb - th),
                    at(hx + x - 0.62 + l, yb - th),
                ],
                lo_col[j],
                edge,
            ));
        }
    }

    // Brows, eyes, a scar, crow's feet.
    let brow_dy = lerp(0.8, -0.6, g);
    for side in [-1.0_f32, 1.0] {
        p.line_segment(
            [
                at(hx + side * 8.6, hy - 3.6 + brow_dy * 0.5),
                at(hx + side * 1.8, hy - 1.6 + brow_dy),
            ],
            Stroke::new(2.8 * s, hair),
        );
        let ry = lerp(1.4, 0.5, g);
        p.add(Shape::ellipse_filled(
            at(hx + side * 4.8, hy - 0.2),
            vec2(1.9 * s, ry * s),
            rgb(240, 232, 214),
        ));
        p.circle_filled(at(hx + side * 4.8, hy - 0.2), 0.7 * s, rgb(20, 16, 14));
        if g > 0.3 {
            for dy in [-0.9_f32, 0.0, 0.9] {
                p.line_segment(
                    [
                        at(hx + side * 7.0, hy - 0.2 + dy),
                        at(hx + side * 9.4, hy - 0.2 + dy * 2.2),
                    ],
                    Stroke::new(0.5 * s, rgba(110, 70, 50, g)),
                );
            }
        }
    }
    p.line_segment(
        [at(hx - 7.4, hy - 6.2), at(hx - 3.4, hy + 3.6)],
        Stroke::new(0.9 * s, rgb(232, 196, 176)),
    );
    for y in [-3.0_f32, 0.0, 2.6] {
        p.line_segment(
            [
                at(hx - 6.0 - (y + 3.0) * 0.1, hy + y - 0.7),
                at(hx - 4.6 - (y + 3.0) * 0.1, hy + y + 0.7),
            ],
            Stroke::new(0.5 * s, rgb(232, 196, 176)),
        );
    }

    // Braids with beads.
    for side in [-1.0_f32, 1.0] {
        for b in 0..7u8 {
            let f = f32::from(b);
            let col = if b % 2 == 0 { beard } else { beard_dark };
            p.circle_filled(
                at(hx + side * (4.5 + f * 0.1), hy + 22.0 + f * 2.5),
                1.9 * s,
                col,
            );
        }
        p.circle_filled(at(hx + side * 5.2, hy + 39.5), 1.5 * s, brass);
    }
}

// ----------------------------------------------------------------- title

fn draw_title(p: &egui::Painter, rect: Rect, t: f64) {
    let k = rect.height() / 460.0;
    let cx = rect.min.x + rect.width() * 0.705;
    let cy = rect.min.y + rect.height() * 0.40;

    let font = FontId::proportional(70.0 * k);
    let spacing = 8.0 * k;
    let widths: Vec<f32> = NAME
        .chars()
        .map(|c| {
            p.layout_no_wrap(c.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + spacing * (widths.len() as f32 - 1.0);
    let mut x = cx - total * 0.5;

    for (i, ch) in NAME.chars().enumerate() {
        let start = T_GRIN + 0.45 + i as f64 * 0.08;
        let f = ((t - start) / 0.4).clamp(0.0, 1.0) as f32;
        if f > 0.0 {
            // The letter drops in and lands with a little bounce.
            let fall = (1.0 - f).powi(2);
            let bounce = if f >= 1.0 {
                0.0
            } else {
                (f * 9.0).sin() * (1.0 - f) * 4.0 * k
            };
            let pos = Pos2::new(x, cy - 42.0 * k - fall * 90.0 * k - bounce);
            let a = f.min(1.0);
            // A heavy look: shadow, then the letter drawn a little thick.
            p.text(
                pos + vec2(3.0, 4.0) * k,
                Align2::LEFT_TOP,
                ch,
                font.clone(),
                rgba(80, 14, 10, 0.8 * a),
            );
            for off in [
                vec2(-0.8, 0.0),
                vec2(0.8, 0.0),
                vec2(0.0, 0.8),
                vec2(0.0, -0.8),
            ] {
                p.text(
                    pos + off * k,
                    Align2::LEFT_TOP,
                    ch,
                    font.clone(),
                    rgba(224, 212, 184, a),
                );
            }
        }
        x += widths[i] + spacing;
    }

    // A rule that grows out from the middle.
    let rk = smooth((t - (T_GRIN + 1.3)) / 0.7);
    if rk > 0.0 {
        let half = total * 0.5 * rk;
        p.line_segment(
            [
                Pos2::new(cx - half, cy + 52.0 * k),
                Pos2::new(cx + half, cy + 52.0 * k),
            ],
            Stroke::new(2.0 * k, rgba(170, 56, 40, 0.9)),
        );
    }

    if !TAGLINE.is_empty() {
        let sk = smooth((t - (T_GRIN + 1.6)) / 0.6);
        if sk > 0.0 {
            p.text(
                Pos2::new(cx, cy + 66.0 * k),
                Align2::CENTER_TOP,
                spaced(TAGLINE),
                FontId::proportional(16.0 * k),
                rgba(210, 196, 170, sk),
            );
        }
    }
    if !QUIP.is_empty() {
        let qk = smooth((t - (T_GRIN + 2.2)) / 0.8);
        if qk > 0.0 {
            p.text(
                Pos2::new(cx, cy + 94.0 * k),
                Align2::CENTER_TOP,
                QUIP,
                FontId::proportional(12.5 * k),
                rgba(170, 150, 124, qk * 0.9),
            );
        }
    }
}

/// The text with a space between its letters, and wider gaps between its words.
fn spaced(text: &str) -> String {
    text.split(' ')
        .map(|word| word.chars().map(String::from).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("   ")
}
