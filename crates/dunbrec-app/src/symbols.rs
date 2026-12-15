//! Schematic symbols as data: lines, circles, filled shapes and short texts
//! in the component's local grid coordinates (y grows downwards on screen).
//! Pin positions come from `dunbrec_core` (`ComponentKind::pins`); every
//! symbol has a lead ending exactly on each pin.

use dunbrec_core::Chip;
use dunbrec_core::{
    CommonPin, Component, ComponentKind, ConnectorForm, GateOp, Polarity, RelayForm, Rotation,
    SwitchForm, Waveform,
};
use egui::{Pos2, Rect, pos2};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Prim {
    /// Open polyline.
    Line(Vec<Pos2>),
    Circle {
        center: Pos2,
        radius: f32,
    },
    /// Filled convex polygon (arrow heads, diode triangles).
    Filled(Vec<Pos2>),
    /// Small fixed text such as "+" or "E", `size` in grid units.
    Text {
        pos: Pos2,
        text: &'static str,
        size: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Symbol {
    pub prims: Vec<Prim>,
    /// Where the designator/value text goes, in local coordinates.
    pub label_anchor: Pos2,
}

fn line(points: &[(f32, f32)]) -> Prim {
    Prim::Line(points.iter().map(|&(x, y)| pos2(x, y)).collect())
}

fn filled(points: &[(f32, f32)]) -> Prim {
    Prim::Filled(points.iter().map(|&(x, y)| pos2(x, y)).collect())
}

fn text(x: f32, y: f32, text: &'static str, size: f32) -> Prim {
    Prim::Text {
        pos: pos2(x, y),
        text,
        size,
    }
}

/// Polyline approximating a circular arc (angles in radians, screen
/// orientation: positive angles turn clockwise because y points down).
fn arc(center: (f32, f32), radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    const STEPS: usize = 10;
    (0..=STEPS)
        .map(|i| {
            let a = from + (to - from) * i as f32 / STEPS as f32;
            pos2(center.0 + radius * a.cos(), center.1 + radius * a.sin())
        })
        .collect()
}

/// A single-throw contact centred on row `y`: leads, contact dots and the
/// blade, closed or raised. Returns where the blade is at the middle, for
/// drawing a linkage between poles.
fn switch_pole(prims: &mut Vec<Prim>, y: f32, closed: bool) -> f32 {
    prims.push(line(&[(-2.0, y), (-1.0, y)]));
    prims.push(line(&[(1.0, y), (2.0, y)]));
    for x in [-1.0, 1.0] {
        prims.push(Prim::Circle {
            center: pos2(x, y),
            radius: 0.12,
        });
    }
    if closed {
        prims.push(line(&[(-1.0, y), (1.0, y - 0.12)]));
        y - 0.06
    } else {
        prims.push(line(&[(-1.0, y), (0.85, y - 0.75)]));
        y - 0.4
    }
}

/// A changeover contact: common on the left at row `y`, two throws on the
/// right at rows `up` and `down`, the blade on the second when `thrown`.
/// Returns where the blade is at the middle.
fn changeover_pole(prims: &mut Vec<Prim>, y: f32, up: f32, down: f32, thrown: bool) -> f32 {
    prims.push(line(&[(-2.0, y), (-1.0, y)]));
    prims.push(line(&[(1.0, up), (2.0, up)]));
    prims.push(line(&[(1.0, down), (2.0, down)]));
    for (x, yy) in [(-1.0, y), (1.0, up), (1.0, down)] {
        prims.push(Prim::Circle {
            center: pos2(x, yy),
            radius: 0.12,
        });
    }
    let target = if thrown { down } else { up };
    let tip_y = y + (target - y) * 0.92;
    prims.push(line(&[(-1.0, y), (0.88, tip_y)]));
    y + (tip_y - y) * 0.53
}

/// The corners of a relay coil's box, from its top left to its bottom right.
pub(crate) const RELAY_COIL: [(f32, f32); 2] = [(-4.0, -1.2), (-2.0, 1.2)];
/// How far apart a relay's contacts are drawn.
const RELAY_POLE_SPACING: f32 = 8.0;

/// A relay: the coil on the left, and to its right each contact, its common
/// end at the bottom and its blade towards NC at the top left, or towards NO
/// at the top right while `pulled_in`. A broken line shows the coil moving
/// them.
pub(crate) fn relay(form: RelayForm, pulled_in: bool) -> Symbol {
    let mut p = Vec::new();
    let [(left, top), (right, bottom)] = RELAY_COIL;
    p.push(rect(left, top, right, bottom));
    p.push(line(&[(-3.0, -3.0), (-3.0, top)]));
    p.push(line(&[(-3.0, bottom), (-3.0, 3.0)]));
    p.push(text(-2.2, -2.4, "A1", 0.55));
    p.push(text(-2.2, 2.4, "A2", 0.55));
    let poles = match form {
        RelayForm::Spdt => 1,
        RelayForm::Dpdt => 2,
    };
    // Where the linkage has got to, on its way from the coil.
    let mut from = right;
    for pole in 0..poles {
        let x = 2.0 + RELAY_POLE_SPACING * pole as f32;
        p.push(line(&[(x, 3.0), (x, 1.0)]));
        for side in [-1.0, 1.0] {
            let throw = x + 2.0 * side;
            p.push(line(&[(throw, -3.0), (throw, -1.0)]));
        }
        for (cx, cy) in [(x, 1.0), (x - 2.0, -1.0), (x + 2.0, -1.0)] {
            p.push(Prim::Circle {
                center: pos2(cx, cy),
                radius: 0.12,
            });
        }
        let side = if pulled_in { 1.0 } else { -1.0 };
        p.push(line(&[(x, 1.0), (x + 1.88 * side, -0.88)]));
        // Dashes as far as the middle of the blade.
        let to = x + 0.94 * side;
        while from + 0.15 < to {
            p.push(line(&[(from + 0.15, 0.08), ((from + 0.5).min(to), 0.08)]));
            from += 0.6;
        }
        from = to;
        p.push(text(x - 1.2, -2.2, "NC", 0.5));
        p.push(text(x + 2.8, -2.2, "NO", 0.5));
        p.push(text(x + 0.75, 2.3, "C", 0.5));
    }
    Symbol {
        prims: p,
        label_anchor: pos2(-4.6, 0.0),
    }
}

/// A regular polygon close enough to a circle to fill as a dot.
fn dot_points(x: f32, y: f32, radius: f32) -> Vec<(f32, f32)> {
    (0..12)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 12.0;
            (x + radius * a.cos(), y + radius * a.sin())
        })
        .collect()
}

fn resistor_body(prims: &mut Vec<Prim>) {
    prims.push(line(&[(-2.0, 0.0), (-1.2, 0.0)]));
    prims.push(line(&[(1.2, 0.0), (2.0, 0.0)]));
    let mut zig = vec![pos2(-1.2, 0.0)];
    for i in 0..6 {
        let x = -1.2 + 0.2 * (2 * i + 1) as f32;
        zig.push(pos2(x, if i % 2 == 0 { -0.45 } else { 0.45 }));
    }
    zig.push(pos2(1.2, 0.0));
    prims.push(Prim::Line(zig));
}

/// The corners of an LED's triangle, closed.
pub(crate) const LED_BODY: [(f32, f32); 4] = [(-0.8, -0.8), (-0.8, 0.8), (0.8, 0.0), (-0.8, -0.8)];

/// The lit area of LED `segment` (from 0) of a bar display.
pub(crate) fn bar_segment(segment: usize) -> Rect {
    let row = -9.0 + 2.0 * segment as f32;
    Rect::from_min_max(pos2(-1.6, row - 0.6), pos2(1.6, row + 0.6))
}

/// The lit area of LED `segment` (from 0) of a display, as a convex outline,
/// widened all round by `grow`. A digit keeps the right way round when its
/// part is `mirrored`: only its pins change sides.
pub(crate) fn segment_area(
    kind: &ComponentKind,
    segment: usize,
    grow: f32,
    mirrored: bool,
) -> Vec<Pos2> {
    if kind.digit_count() == 0 {
        let r = bar_segment(segment).expand(grow);
        return vec![
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
        ];
    }
    // The digit's middle, half width and half height, a segment's half
    // thickness, and the gap left where two meet.
    let (digit, segment) = (segment / 8, segment % 8);
    let middle = match kind.digit_count() {
        1 => -0.4,
        _ => -11.3 + 7.0 * digit as f32,
    };
    const WIDE: f32 = 1.7;
    const HIGH: f32 = 4.6;
    const THICK: f32 = 0.42;
    const GAP: f32 = 0.12;
    let (left, right) = (middle - WIDE, middle + WIDE);
    // A level segment from one point to another, or an upright one.
    let (from, to) = match segment {
        0 => ((left, -HIGH), (right, -HIGH)),
        1 => ((right, -HIGH), (right, 0.0)),
        2 => ((right, 0.0), (right, HIGH)),
        3 => ((left, HIGH), (right, HIGH)),
        4 => ((left, 0.0), (left, HIGH)),
        5 => ((left, -HIGH), (left, 0.0)),
        6 => ((left, 0.0), (right, 0.0)),
        // The decimal point.
        _ => ((right + 1.5, HIGH), (right + 1.5, HIGH)),
    };
    let mut points: Vec<Pos2> = if from == to {
        dot_points(from.0, from.1, 0.5 + grow)
            .into_iter()
            .map(|(x, y)| pos2(x, y))
            .collect()
    } else {
        let level = from.1 == to.1;
        let length = if level { to.0 - from.0 } else { to.1 - from.1 };
        let (thick, start, end) = (THICK + grow, GAP - grow, length - GAP + grow);
        // Along the segment and across it: a long hexagon.
        [
            (start, 0.0),
            (start + thick, -thick),
            (end - thick, -thick),
            (end, 0.0),
            (end - thick, thick),
            (start + thick, thick),
        ]
        .into_iter()
        .map(|(along, across)| {
            if level {
                pos2(from.0 + along, from.1 + across)
            } else {
                pos2(from.0 - across, from.1 + along)
            }
        })
        .collect()
    };
    if mirrored {
        points.iter_mut().for_each(|p| p.x = -p.x);
    }
    points
}

/// What a display says of the side of the supply its common pins go to.
fn common_mark(common: CommonPin) -> &'static str {
    match common {
        CommonPin::Cathode => "common −",
        CommonPin::Anode => "common +",
    }
}

/// A transformer's winding down the column `x`, its four humps bulging
/// towards the core in the middle, with leads out to the pins.
fn winding(prims: &mut Vec<Prim>, x: f32) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let side = x.signum();
    for y in [-2.0, 2.0] {
        prims.push(line(&[(3.0 * side, y), (x, y)]));
    }
    // From the top of each hump to the bottom of it, by way of the middle.
    let (from, to) = match side < 0.0 {
        true => (-FRAC_PI_2, FRAC_PI_2),
        false => (PI * 1.5, FRAC_PI_2),
    };
    for hump in 0..4 {
        let y = -1.5 + hump as f32;
        prims.push(Prim::Line(arc((x, y), 0.5, from, to)));
    }
}

fn source_circle(prims: &mut Vec<Prim>) {
    prims.push(Prim::Circle {
        center: pos2(0.0, 0.0),
        radius: 1.2,
    });
    prims.push(line(&[(0.0, -2.0), (0.0, -1.2)]));
    prims.push(line(&[(0.0, 1.2), (0.0, 2.0)]));
}

/// Arrow along a straight line ending at `tip`.
fn arrow_head(from: (f32, f32), tip: (f32, f32), size: f32) -> Prim {
    let (dx, dy) = (tip.0 - from.0, tip.1 - from.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (ux, uy) = (dx / len, dy / len);
    let back = (tip.0 - ux * size, tip.1 - uy * size);
    let (px, py) = (-uy * size * 0.5, ux * size * 0.5);
    filled(&[tip, (back.0 + px, back.1 + py), (back.0 - px, back.1 - py)])
}

/// Symbol for a part; zener diodes are recognised by name (`Z…`) or as
/// library parts with a breakdown voltage. Use [`symbol_styled`] when the
/// schematic's own model is known.
pub(crate) fn symbol(kind: &ComponentKind) -> Symbol {
    let zener = match kind {
        ComponentKind::Diode { model } => {
            model.to_ascii_uppercase().starts_with('Z')
                || dunbrec_core::parts::standard_model(model)
                    .is_some_and(|m| m.params.contains_key("BV"))
        }
        _ => false,
    };
    symbol_styled(kind, zener)
}

/// Quadratic Bézier curve sampled as a polyline.
fn bezier(p0: (f32, f32), c: (f32, f32), p1: (f32, f32)) -> Vec<Pos2> {
    const STEPS: usize = 12;
    (0..=STEPS)
        .map(|i| {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            pos2(
                u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0,
                u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1,
            )
        })
        .collect()
}

/// Closed rectangle outline.
fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Prim {
    line(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)])
}

/// Inversion bubble whose right edge touches `x_tip`.
fn bubble(x_tip: f32) -> Prim {
    Prim::Circle {
        center: pos2(x_tip - 0.25, 0.0),
        radius: 0.25,
    }
}

/// A 2-input gate in the distinctive-shape style.
fn gate_symbol(p: &mut Vec<Prim>, op: GateOp) {
    let inverted = matches!(op, GateOp::Nand | GateOp::Nor | GateOp::Xnor);
    let tip = 1.5;
    match op {
        GateOp::And | GateOp::Nand => {
            p.push(line(&[(0.0, -1.5), (-1.5, -1.5), (-1.5, 1.5), (0.0, 1.5)]));
            p.push(Prim::Line(arc(
                (0.0, 0.0),
                1.5,
                -std::f32::consts::FRAC_PI_2,
                std::f32::consts::FRAC_PI_2,
            )));
            p.push(line(&[(-3.0, -1.0), (-1.5, -1.0)]));
            p.push(line(&[(-3.0, 1.0), (-1.5, 1.0)]));
        }
        _ => {
            // OR family: concave back, curved sides meeting at the tip.
            p.push(Prim::Line(bezier((-1.5, -1.5), (-0.7, 0.0), (-1.5, 1.5))));
            p.push(Prim::Line(bezier((-1.5, -1.5), (0.6, -1.5), (tip, 0.0))));
            p.push(Prim::Line(bezier((-1.5, 1.5), (0.6, 1.5), (tip, 0.0))));
            if matches!(op, GateOp::Xor | GateOp::Xnor) {
                p.push(Prim::Line(bezier((-1.9, -1.5), (-1.1, 0.0), (-1.9, 1.5))));
            }
            // Inputs end on the back curve (x ≈ -1.1 at y = ±1).
            p.push(line(&[(-3.0, -1.0), (-1.13, -1.0)]));
            p.push(line(&[(-3.0, 1.0), (-1.13, 1.0)]));
        }
    }
    if inverted {
        p.push(bubble(tip + 0.5));
        p.push(line(&[(tip + 0.5, 0.0), (3.0, 0.0)]));
    } else {
        p.push(line(&[(tip, 0.0), (3.0, 0.0)]));
    }
}

/// Clock-input triangle on the left edge of a box at `x`, centred on `y`.
fn clock_mark(x: f32, y: f32) -> Prim {
    line(&[(x, y - 0.4), (x + 0.5, y), (x, y + 0.4)])
}

pub(crate) fn symbol_styled(kind: &ComponentKind, zener: bool) -> Symbol {
    let mut p = Vec::new();
    // Where the label goes, unless a part says otherwise.
    let default_label = pos2(0.0, -1.3);
    let label_anchor = match kind {
        ComponentKind::Ground => ground(&mut p),
        ComponentKind::Junction => junction(&mut p),
        ComponentKind::Resistor { .. } => {
            resistor_body(&mut p);
            default_label
        }
        ComponentKind::Potentiometer { .. } => potentiometer(&mut p),
        ComponentKind::Lamp { .. } => lamp(&mut p),
        ComponentKind::Buzzer { .. } => buzzer(&mut p),
        ComponentKind::DcMotor { .. } => motor(&mut p),
        ComponentKind::Ldr { .. } => ldr(&mut p),
        ComponentKind::Thermistor { .. } => thermistor(&mut p),
        ComponentKind::Fuse { .. } => fuse(&mut p),
        ComponentKind::Capacitor { .. } => {
            capacitor_plates(&mut p);
            default_label
        }
        ComponentKind::VariableCapacitor { .. } => variable_capacitor(&mut p),
        ComponentKind::Antenna { .. } => antenna(&mut p),
        ComponentKind::Earphone { .. } => earphone(&mut p),
        ComponentKind::Inductor { .. } => inductor(&mut p),
        ComponentKind::Transformer { centre_tapped, .. } => transformer(&mut p, *centre_tapped),
        ComponentKind::OptoCoupler { .. } => opto_coupler(&mut p),
        ComponentKind::VoltageSource { waveform } => voltage_source(&mut p, waveform),
        ComponentKind::CurrentSource { .. } => current_source(&mut p),
        ComponentKind::Diode { .. } => diode(&mut p, zener),
        ComponentKind::Scr => scr(&mut p),
        ComponentKind::Triac => triac(&mut p),
        ComponentKind::BridgeRectifier => bridge(&mut p),
        ComponentKind::Tl431 => tl431(&mut p),
        ComponentKind::Led { .. } => led(&mut p),
        ComponentKind::LedBar { .. } => led_bar(&mut p),
        // The digit itself is drawn from `segment_area`.
        ComponentKind::SevenSegment { common, .. } => seven_segment(&mut p, kind, *common),
        ComponentKind::RgbLed { common } => rgb_led(&mut p, kind, *common),
        ComponentKind::DipSwitch { ways, closed, .. } => dip_switch(&mut p, *ways, *closed),
        ComponentKind::FourDigit { common, .. } => four_digit(&mut p, kind, *common),
        ComponentKind::Bjt { polarity, .. } => bjt(&mut p, *polarity),
        ComponentKind::Mosfet { polarity, .. } => mosfet(&mut p, *polarity),
        ComponentKind::Jfet { polarity, .. } => jfet(&mut p, *polarity),
        ComponentKind::Switch {
            closed,
            momentary: false,
            ..
        } => {
            switch_pole(&mut p, 0.0, *closed);
            default_label
        }
        ComponentKind::Switch { closed, .. } => push_button(&mut p, *closed),
        ComponentKind::MultiSwitch { form, thrown, .. } => multi_switch(&mut p, *form, *thrown),
        ComponentKind::Relay { form, .. } => return relay(*form, false),
        ComponentKind::Gate { op, .. } => gate(&mut p, *op),
        ComponentKind::Inverter { .. } => inverter(&mut p),
        ComponentKind::DFlipFlop { .. } => d_flip_flop(&mut p),
        ComponentKind::Counter4 { .. } => counter(&mut p),
        ComponentKind::Clock { .. } => clock(&mut p),
        ComponentKind::LogicSwitch { high } => logic_switch(&mut p, *high),
        ComponentKind::LogicLed => logic_led(&mut p),
        ComponentKind::Mcu { .. } => microcontroller(&mut p, kind),
        ComponentKind::OpAmp { .. } => op_amp(&mut p),
        ComponentKind::Lm393 => comparator(&mut p),
        ComponentKind::Microphone { .. } => microphone(&mut p),
        ComponentKind::Speaker { .. } => speaker(&mut p),
        ComponentKind::Lm7805 | ComponentKind::Lm317 | ComponentKind::Regulator { .. } => {
            regulator(&mut p, kind)
        }
        ComponentKind::Electrolytic { .. } => electrolytic(&mut p),
        ComponentKind::Connector { form, .. } => connector(&mut p, kind, *form),
        ComponentKind::Lm386 => lm386(&mut p, kind),
        ComponentKind::Timer555 | ComponentKind::Tlc555 => timer_555(&mut p, kind),
        ComponentKind::Cd4066 { .. } => cd4066(&mut p, kind),
        ComponentKind::Hc4051 { .. } => chip_box(&mut p, kind, "4051"),
        ComponentKind::Uln2003 => chip_box(&mut p, kind, "ULN"),
        ComponentKind::Max7219 { .. } => chip_box(&mut p, kind, "MAX"),
        ComponentKind::Hc595 => chip_box(&mut p, kind, "595"),
        ComponentKind::Subcircuit(part) => {
            chip_box(&mut p, kind, dunbrec_core::subcircuit::intern(&part.name))
        }
        ComponentKind::LogicIc { part } => chip_box(&mut p, kind, part.marking()),
        ComponentKind::Vcvs { .. }
        | ComponentKind::Vccs { .. }
        | ComponentKind::Ccvs { .. }
        | ComponentKind::Cccs { .. } => controlled_source(&mut p, kind),
    };
    Symbol {
        prims: p,
        label_anchor,
    }
}

/// Ground.
fn ground(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(0.0, 0.0), (0.0, 0.6)]));
    p.push(line(&[(-0.8, 0.6), (0.8, 0.6)]));
    p.push(line(&[(-0.5, 0.9), (0.5, 0.9)]));
    p.push(line(&[(-0.2, 1.2), (0.2, 1.2)]));
    pos2(1.0, 0.6)
}

/// A junction of wires.
fn junction(p: &mut Vec<Prim>) -> Pos2 {
    // A dot. The zero-length line is the lead that ends on the pin.
    p.push(line(&[(0.0, 0.0), (0.0, 0.0)]));
    p.push(filled(&dot_points(0.0, 0.0, 0.22)));
    pos2(0.0, -0.8)
}

/// A potentiometer.
fn potentiometer(p: &mut Vec<Prim>) -> Pos2 {
    resistor_body(p);
    p.push(line(&[(0.0, -2.0), (0.0, -0.7)]));
    p.push(arrow_head((0.0, -2.0), (0.0, -0.5), 0.4));
    pos2(0.0, 1.3)
}

/// A circle between the two leads, with `mark` drawn in it.
fn round_body(p: &mut Vec<Prim>, radius: f32) {
    p.push(line(&[(-2.0, 0.0), (-radius, 0.0)]));
    p.push(line(&[(radius, 0.0), (2.0, 0.0)]));
    let circle: Vec<(f32, f32)> = (0..=24)
        .map(|k| {
            let a = k as f32 * std::f32::consts::TAU / 24.0;
            (radius * a.cos(), radius * a.sin())
        })
        .collect();
    p.push(line(&circle));
}

/// A lamp: a circle crossed by an X.
fn lamp(p: &mut Vec<Prim>) -> Pos2 {
    round_body(p, 1.3);
    let d = 1.3 * std::f32::consts::FRAC_1_SQRT_2;
    p.push(line(&[(-d, -d), (d, d)]));
    p.push(line(&[(-d, d), (d, -d)]));
    pos2(0.0, -2.0)
}

/// A motor: a circle marked M.
fn motor(p: &mut Vec<Prim>) -> Pos2 {
    round_body(p, 1.4);
    p.push(text(0.0, 0.0, "M", 1.1));
    pos2(0.0, -2.1)
}

/// A buzzer: a half-circle case on a base, with sound waves.
fn buzzer(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(-2.0, 0.0), (-1.2, 0.0)]));
    p.push(line(&[(1.2, 0.0), (2.0, 0.0)]));
    p.push(line(&[
        (-1.2, 0.0),
        (-1.2, 0.8),
        (-0.6, 1.2),
        (0.6, 1.2),
        (1.2, 0.8),
        (1.2, 0.0),
    ]));
    p.push(line(&[(-1.2, 0.0), (1.2, 0.0)]));
    p.push(text(0.0, 0.5, "+", 0.6));
    pos2(0.0, -1.3)
}

/// A light-dependent resistor: a resistor in a circle, with two arrows of
/// light coming in.
fn ldr(p: &mut Vec<Prim>) -> Pos2 {
    resistor_body(p);
    let circle: Vec<(f32, f32)> = (0..=24)
        .map(|k| {
            let a = k as f32 * std::f32::consts::TAU / 24.0;
            (1.7 * a.cos(), 1.7 * a.sin())
        })
        .collect();
    p.push(line(&circle));
    for x in [-1.9, -0.9] {
        let (from, to) = ((x - 1.0, -2.6), (x + 0.2, -1.4));
        p.push(line(&[from, to]));
        p.push(arrow_head(from, to, 0.45));
    }
    pos2(0.0, 2.3)
}

/// A thermistor: a resistor crossed by a bent line, marked t.
fn thermistor(p: &mut Vec<Prim>) -> Pos2 {
    resistor_body(p);
    p.push(line(&[(-1.6, 1.3), (-1.0, 1.3), (1.0, -1.3), (1.6, -1.3)]));
    p.push(text(2.2, -1.5, "t°", 0.6));
    pos2(0.0, 1.9)
}

/// A fuse: a box with a wire through it.
fn fuse(p: &mut Vec<Prim>) -> Pos2 {
    p.push(rect(-1.2, -0.5, 1.2, 0.5));
    p.push(line(&[(-2.0, 0.0), (2.0, 0.0)]));
    pos2(0.0, 1.1)
}

/// The leads and plates of a capacitor.
fn capacitor_plates(p: &mut Vec<Prim>) {
    p.push(line(&[(-2.0, 0.0), (-0.25, 0.0)]));
    p.push(line(&[(0.25, 0.0), (2.0, 0.0)]));
    p.push(line(&[(-0.25, -0.9), (-0.25, 0.9)]));
    p.push(line(&[(0.25, -0.9), (0.25, 0.9)]));
}

/// An electrolytic capacitor: an open plate marked +, and a filled one.
fn electrolytic(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(-2.0, 0.0), (-0.35, 0.0)]));
    p.push(line(&[(0.35, 0.0), (2.0, 0.0)]));
    p.push(line(&[(-0.35, -0.9), (-0.35, 0.9)]));
    p.push(filled(&[
        (0.1, -0.9),
        (0.45, -0.9),
        (0.45, 0.9),
        (0.1, 0.9),
    ]));
    p.push(text(-1.1, -0.7, "+", 0.8));
    pos2(0.0, -1.6)
}

/// A connector: a box with its pins leaving it to the right.
fn connector(p: &mut Vec<Prim>, kind: &ComponentKind, form: ConnectorForm) -> Pos2 {
    let pins = kind.pins();
    let ys = pins.iter().map(|pin| pin.offset.y as f32);
    let top = ys.clone().fold(0.0_f32, f32::min) - 1.0;
    let bottom = ys.fold(0.0_f32, f32::max) + 1.0;
    p.push(rect(-3.0, top, 1.5, bottom));
    for pin in pins {
        let y = pin.offset.y as f32;
        p.push(line(&[(1.5, y), (pin.offset.x as f32, y)]));
        p.push(text(0.4, y, pin.name, 0.55));
    }
    let mark = match form {
        ConnectorForm::Battery => "BAT",
        ConnectorForm::BarrelJack => "DC",
        ConnectorForm::UsbPower => "USB",
        ConnectorForm::Terminal2 | ConnectorForm::Terminal3 | ConnectorForm::Header { .. } => "",
    };
    p.push(text(-1.7, 0.0, mark, 0.7));
    pos2(-0.7, top - 0.8)
}

/// A variable capacitor.
fn variable_capacitor(p: &mut Vec<Prim>) -> Pos2 {
    capacitor_plates(p);
    // The arrow through it: it can be turned.
    p.push(line(&[(-1.1, 1.1), (1.1, -1.1)]));
    p.push(arrow_head((-1.1, 1.1), (1.2, -1.2), 0.45));
    pos2(0.0, -1.6)
}

/// An aerial.
fn antenna(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(0.0, 2.0), (0.0, -2.0)]));
    p.push(line(&[
        (-1.3, -2.0),
        (0.0, -0.4),
        (1.3, -2.0),
        (-1.3, -2.0),
    ]));
    pos2(1.5, -1.0)
}

/// A crystal earphone.
fn earphone(p: &mut Vec<Prim>) -> Pos2 {
    // The case, and the spout that goes into the ear.
    p.push(Prim::Circle {
        center: pos2(0.0, 0.0),
        radius: 1.5,
    });
    p.push(line(&[(1.45, -0.4), (2.5, -0.4), (2.5, 0.4), (1.45, 0.4)]));
    // The leads meet the circle where y is 1 from its middle.
    for y in [-1.0, 1.0] {
        p.push(line(&[(-3.0, y), (-1.12, y)]));
    }
    pos2(0.0, -2.6)
}

/// A coil.
fn inductor(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(-2.0, 0.0), (-1.2, 0.0)]));
    p.push(line(&[(1.2, 0.0), (2.0, 0.0)]));
    for i in 0..4 {
        let cx = -0.9 + 0.6 * i as f32;
        p.push(Prim::Line(arc(
            (cx, 0.0),
            0.3,
            std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
        )));
    }
    pos2(0.0, -0.9)
}

/// A transformer.
fn transformer(p: &mut Vec<Prim>, centre_tapped: bool) -> Pos2 {
    for side in [-1.0, 1.0] {
        winding(p, side);
        // The core.
        p.push(line(&[(0.2 * side, -2.0), (0.2 * side, 2.0)]));
        // The dots that mark the ends in phase.
        p.push(filled(&dot_points(1.5 * side, -1.45, 0.2)));
    }
    if centre_tapped {
        p.push(line(&[(3.0, 0.0), (1.0, 0.0)]));
    }
    pos2(0.0, -2.9)
}

/// An LED and a phototransistor facing each other in one package.
fn opto_coupler(p: &mut Vec<Prim>) -> Pos2 {
    p.push(rect(-2.2, -3.0, 2.2, 3.0));
    // The LED, anode up.
    p.push(line(&[(-3.0, -2.0), (-1.3, -2.0), (-1.3, -0.6)]));
    p.push(line(&[(-3.0, 2.0), (-1.3, 2.0), (-1.3, 0.6)]));
    p.push(filled(&[(-1.85, -0.6), (-0.75, -0.6), (-1.3, 0.4)]));
    p.push(line(&[(-1.85, 0.6), (-0.75, 0.6)]));
    p.push(line(&[(-1.3, 0.4), (-1.3, 0.6)]));
    // Its light.
    for y in [-0.4, 0.4] {
        let (from, to) = ((-0.5, y - 0.25), (0.4, y + 0.1));
        p.push(line(&[from, to]));
        p.push(arrow_head(from, to, 0.35));
    }
    // The phototransistor, with no base pin.
    p.push(line(&[(0.8, -0.9), (0.8, 0.9)]));
    p.push(line(&[(0.8, -0.35), (1.6, -1.1), (1.6, -2.0), (3.0, -2.0)]));
    p.push(line(&[(0.8, 0.35), (1.6, 1.1), (1.6, 2.0), (3.0, 2.0)]));
    p.push(arrow_head((0.8, 0.35), (1.55, 1.05), 0.45));
    pos2(0.0, 4.0)
}

/// A voltage source, marked with the shape of its voltage.
fn voltage_source(p: &mut Vec<Prim>, waveform: &Waveform) -> Pos2 {
    source_circle(p);
    match waveform {
        Waveform::Sine { .. } => {
            let wave: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let x = -0.7 + 1.4 * i as f32 / 16.0;
                    pos2(x, -0.4 * (std::f32::consts::TAU * i as f32 / 16.0).sin())
                })
                .collect();
            p.push(Prim::Line(wave));
            p.push(text(0.0, -0.75, "+", 0.6));
        }
        Waveform::Pulse { .. } => {
            p.push(line(&[
                (-0.7, 0.3),
                (-0.3, 0.3),
                (-0.3, -0.3),
                (0.3, -0.3),
                (0.3, 0.3),
                (0.7, 0.3),
            ]));
            p.push(text(0.0, -0.75, "+", 0.6));
        }
        _ => {
            p.push(text(0.0, -0.5, "+", 0.9));
            p.push(text(0.0, 0.5, "−", 0.9));
        }
    }
    pos2(1.5, 0.0)
}

/// A current source.
fn current_source(p: &mut Vec<Prim>) -> Pos2 {
    source_circle(p);
    // Arrow from "in" (bottom) to "out" (top).
    p.push(line(&[(0.0, 0.7), (0.0, -0.3)]));
    p.push(arrow_head((0.0, 0.7), (0.0, -0.75), 0.5));
    pos2(1.5, 0.0)
}

/// A diode or zener diode.
fn diode(p: &mut Vec<Prim>, zener: bool) -> Pos2 {
    p.push(line(&[(-2.0, 0.0), (-0.6, 0.0)]));
    p.push(line(&[(0.6, 0.0), (2.0, 0.0)]));
    p.push(filled(&[(-0.6, -0.6), (-0.6, 0.6), (0.6, 0.0)]));
    if zener {
        p.push(line(&[
            (0.35, -0.75),
            (0.6, -0.6),
            (0.6, 0.6),
            (0.85, 0.75),
        ]));
    } else {
        p.push(line(&[(0.6, -0.6), (0.6, 0.6)]));
    }
    pos2(0.0, -1.1)
}

/// An SCR: a diode with a gate coming in at its cathode.
fn scr(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(-2.0, 0.0), (-0.6, 0.0)]));
    p.push(line(&[(0.6, 0.0), (2.0, 0.0)]));
    p.push(filled(&[(-0.6, -0.6), (-0.6, 0.6), (0.6, 0.0)]));
    p.push(line(&[(0.6, -0.6), (0.6, 0.6)]));
    p.push(line(&[(0.6, 0.6), (1.0, 1.0), (1.0, 2.0)]));
    pos2(0.0, -1.1)
}

/// A triac: two diodes back to back between MT1 and MT2, with a gate coming
/// in at MT1's side.
fn triac(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(-2.0, 0.0), (-1.2, 0.0)]));
    p.push(line(&[(1.2, 0.0), (2.0, 0.0)]));
    // One pointing right, one left, sharing the same two bars.
    p.push(filled(&[(-1.2, -0.6), (-1.2, 0.6), (0.0, 0.0)]));
    p.push(filled(&[(1.2, -0.6), (1.2, 0.6), (0.0, 0.0)]));
    p.push(line(&[(0.0, -0.6), (0.0, 0.6)]));
    p.push(line(&[(0.0, 0.6), (1.0, 1.0), (1.0, 2.0)]));
    pos2(0.0, -1.1)
}

/// A bridge rectifier: four diodes round a diamond, each pointing the way
/// current goes, from the AC pins to + and from - to the AC pins.
fn bridge(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(-3.0, 0.0), (-2.0, 0.0)]));
    p.push(line(&[(2.0, 0.0), (3.0, 0.0)]));
    p.push(line(&[(0.0, -3.0), (0.0, -2.0)]));
    p.push(line(&[(0.0, 2.0), (0.0, 3.0)]));
    let diode = |p: &mut Vec<Prim>, from: (f32, f32), to: (f32, f32)| {
        p.push(line(&[from, to]));
        let (mx, my) = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let len = dx.hypot(dy);
        let (dx, dy) = (dx / len, dy / len);
        // Along the edge, and across it.
        let (nx, ny) = (-dy, dx);
        let (tip, back) = (
            (mx + dx * 0.4, my + dy * 0.4),
            (mx - dx * 0.4, my - dy * 0.4),
        );
        p.push(filled(&[
            tip,
            (back.0 + nx * 0.45, back.1 + ny * 0.45),
            (back.0 - nx * 0.45, back.1 - ny * 0.45),
        ]));
        p.push(line(&[
            (tip.0 + nx * 0.45, tip.1 + ny * 0.45),
            (tip.0 - nx * 0.45, tip.1 - ny * 0.45),
        ]));
    };
    diode(p, (-2.0, 0.0), (0.0, -2.0));
    diode(p, (2.0, 0.0), (0.0, -2.0));
    diode(p, (0.0, 2.0), (-2.0, 0.0));
    diode(p, (0.0, 2.0), (2.0, 0.0));
    p.push(text(0.8, -2.6, "+", 0.6));
    p.push(text(0.8, 2.6, "−", 0.6));
    pos2(0.0, -3.8)
}

/// A TL431: a zener-like diode with its reference taken off the cathode.
fn tl431(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(0.0, -2.0), (0.0, -0.7)]));
    p.push(line(&[(0.0, 0.7), (0.0, 2.0)]));
    p.push(filled(&[(-0.8, 0.7), (0.8, 0.7), (0.0, -0.7)]));
    p.push(line(&[(-0.8, -0.7), (0.8, -0.7)]));
    p.push(line(&[(-2.0, 0.0), (-1.2, 0.0), (-0.8, -0.7)]));
    pos2(1.6, 0.0)
}

/// An LED.
fn led(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(-2.0, 0.0), (-0.8, 0.0)]));
    p.push(line(&[(0.8, 0.0), (2.0, 0.0)]));
    // An open triangle: the canvas fills it with the LED's colour.
    p.push(line(&LED_BODY));
    p.push(line(&[(0.8, -0.8), (0.8, 0.8)]));
    for (from, to) in [((0.0, -1.1), (0.7, -1.8)), ((0.8, -0.9), (1.5, -1.6))] {
        p.push(line(&[from, to]));
        p.push(arrow_head(from, to, 0.45));
    }
    pos2(0.0, 1.5)
}

/// A bar of ten LEDs.
fn led_bar(p: &mut Vec<Prim>) -> Pos2 {
    p.push(rect(-3.0, -10.8, 3.0, 10.0));
    const NUMBERS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
    for (k, number) in NUMBERS.into_iter().enumerate() {
        let bar = bar_segment(k);
        let y = bar.center().y;
        p.push(line(&[(-4.0, y), (bar.left(), y)]));
        p.push(line(&[(4.0, y), (bar.right(), y)]));
        p.push(rect(bar.left(), bar.top(), bar.right(), bar.bottom()));
        p.push(text(-2.35, y - 0.45, number, 0.6));
    }
    // Which side is which.
    p.push(text(-2.3, -10.2, "A", 0.7));
    p.push(text(2.3, -10.2, "K", 0.7));
    pos2(0.0, 10.5)
}

/// A 7-segment display.
fn seven_segment(p: &mut Vec<Prim>, kind: &ComponentKind, common: CommonPin) -> Pos2 {
    p.push(rect(-5.0, -8.5, 5.0, 8.5));
    for pin in kind.pins() {
        let (x, y) = (pin.offset.x as f32, pin.offset.y as f32);
        let side = x.signum();
        p.push(line(&[(x, y), (side * 5.0, y)]));
        p.push(text(side * 4.15, y, pin.name, 0.6));
    }
    p.push(text(0.0, 7.0, common_mark(common), 0.8));
    pos2(0.0, 9.0)
}

/// An RGB LED: a box with its pins' names, and what its common pin is.
fn rgb_led(p: &mut Vec<Prim>, kind: &ComponentKind, common: CommonPin) -> Pos2 {
    p.push(rect(-2.2, -4.2, 2.2, 4.2));
    for pin in kind.pins() {
        let (x, y) = (pin.offset.x as f32, pin.offset.y as f32);
        let side = x.signum();
        p.push(line(&[(x, y), (side * 2.2, y)]));
        p.push(text(side * 1.1, y, pin.name, 0.55));
    }
    p.push(text(0.0, -3.2, "RGB", 0.6));
    p.push(text(0.0, 3.4, common_mark(common), 0.45));
    pos2(0.0, -5.0)
}

/// A 4-digit display.
fn four_digit(p: &mut Vec<Prim>, kind: &ComponentKind, common: CommonPin) -> Pos2 {
    p.push(rect(-16.0, -8.5, 16.0, 8.5));
    for pin in kind.pins() {
        let (x, y) = (pin.offset.x as f32, pin.offset.y as f32);
        if x < -16.0 {
            p.push(line(&[(x, y), (-16.0, y)]));
            p.push(text(-15.15, y, pin.name, 0.6));
        } else {
            // A digit's common pin, under it.
            p.push(line(&[(x, y), (x, 8.5)]));
            p.push(text(x, 7.7, pin.name, 0.6));
        }
    }
    p.push(text(0.0, -7.0, common_mark(common), 0.8));
    pos2(16.5, 0.0)
}

/// A bipolar transistor.
fn bjt(p: &mut Vec<Prim>, polarity: Polarity) -> Pos2 {
    p.push(Prim::Circle {
        center: pos2(0.2, 0.0),
        radius: 1.3,
    });
    p.push(line(&[(-2.0, 0.0), (-0.5, 0.0)]));
    p.push(line(&[(-0.5, -0.8), (-0.5, 0.8)]));
    p.push(line(&[
        (-0.5, -0.35),
        (0.8, -1.0),
        (0.8, -2.0),
        (2.0, -2.0),
    ]));
    p.push(line(&[(-0.5, 0.35), (0.8, 1.0), (0.8, 2.0), (2.0, 2.0)]));
    p.push(match polarity {
        Polarity::N => arrow_head((-0.5, 0.35), (0.8, 1.0), 0.45),
        Polarity::P => arrow_head((0.8, 1.0), (-0.45, 0.38), 0.45),
    });
    pos2(-1.0, -1.3)
}

/// A MOSFET.
fn mosfet(p: &mut Vec<Prim>, polarity: Polarity) -> Pos2 {
    p.push(line(&[(-2.0, 0.0), (-0.8, 0.0)]));
    p.push(line(&[(-0.8, -0.8), (-0.8, 0.8)]));
    for (a, b) in [(-0.9, -0.4), (-0.25, 0.25), (0.4, 0.9)] {
        p.push(line(&[(-0.4, a), (-0.4, b)]));
    }
    p.push(line(&[
        (-0.4, -0.65),
        (0.8, -0.65),
        (0.8, -2.0),
        (2.0, -2.0),
    ]));
    p.push(line(&[(-0.4, 0.65), (0.8, 0.65), (0.8, 2.0), (2.0, 2.0)]));
    p.push(line(&[(-0.4, 0.0), (0.8, 0.0), (0.8, 0.65)]));
    p.push(match polarity {
        Polarity::N => arrow_head((0.8, 0.0), (-0.35, 0.0), 0.45),
        Polarity::P => arrow_head((-0.4, 0.0), (0.75, 0.0), 0.45),
    });
    pos2(-1.2, -1.3)
}

/// A junction FET: the channel is a bar, the gate an arrow into it, which
/// points in for an N-channel part and out for a P-channel one.
fn jfet(p: &mut Vec<Prim>, polarity: Polarity) -> Pos2 {
    p.push(line(&[(-2.0, 0.0), (-0.4, 0.0)]));
    p.push(line(&[(-0.4, -1.1), (-0.4, 1.1)]));
    p.push(line(&[(-0.4, -0.8), (0.8, -0.8), (0.8, -2.0), (2.0, -2.0)]));
    p.push(line(&[(-0.4, 0.8), (0.8, 0.8), (0.8, 2.0), (2.0, 2.0)]));
    p.push(match polarity {
        Polarity::N => arrow_head((-1.3, 0.0), (-0.45, 0.0), 0.45),
        Polarity::P => arrow_head((-0.45, 0.0), (-1.3, 0.0), 0.45),
    });
    pos2(-1.2, -1.3)
}

/// A push button.
fn push_button(p: &mut Vec<Prim>, closed: bool) -> Pos2 {
    // Push button: a bar over the contacts, pushed down by a plunger.
    p.push(line(&[(-2.0, 0.0), (-1.0, 0.0)]));
    p.push(line(&[(1.0, 0.0), (2.0, 0.0)]));
    for x in [-1.0, 1.0] {
        p.push(Prim::Circle {
            center: pos2(x, 0.0),
            radius: 0.12,
        });
    }
    let bar = if closed { -0.25 } else { -0.8 };
    p.push(line(&[(-1.0, bar), (1.0, bar)]));
    p.push(line(&[(0.0, bar), (0.0, bar - 0.7)]));
    p.push(line(&[(-0.5, bar - 0.7), (0.5, bar - 0.7)]));
    pos2(0.0, -2.2)
}

/// A switch with more than one contact.
fn multi_switch(p: &mut Vec<Prim>, form: SwitchForm, thrown: bool) -> Pos2 {
    match form {
        SwitchForm::Spdt => {
            changeover_pole(p, 0.0, -1.0, 1.0, thrown);
            pos2(0.0, -2.0)
        }
        SwitchForm::Dpst => {
            let a = switch_pole(p, -1.0, thrown);
            let b = switch_pole(p, 1.0, thrown);
            p.push(line(&[(0.0, a), (0.0, b)]));
            pos2(0.0, -2.2)
        }
        SwitchForm::Dpdt => {
            let a = changeover_pole(p, -2.0, -3.0, -1.0, thrown);
            let b = changeover_pole(p, 2.0, 1.0, 3.0, thrown);
            p.push(line(&[(0.0, a), (0.0, b)]));
            pos2(0.0, -4.0)
        }
    }
}

/// A logic gate.
fn gate(p: &mut Vec<Prim>, op: GateOp) -> Pos2 {
    gate_symbol(p, op);
    pos2(0.0, -2.2)
}

/// An inverter.
fn inverter(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(-1.5, -1.2), (1.2, 0.0), (-1.5, 1.2), (-1.5, -1.2)]));
    p.push(bubble(1.7));
    p.push(line(&[(-3.0, 0.0), (-1.5, 0.0)]));
    p.push(line(&[(1.7, 0.0), (3.0, 0.0)]));
    pos2(0.0, -1.8)
}

/// A D flip-flop.
fn d_flip_flop(p: &mut Vec<Prim>) -> Pos2 {
    p.push(rect(-2.0, -2.5, 2.0, 2.5));
    p.push(line(&[(-3.0, -1.0), (-2.0, -1.0)]));
    p.push(line(&[(-3.0, 1.0), (-2.0, 1.0)]));
    p.push(line(&[(2.0, -1.0), (3.0, -1.0)]));
    p.push(line(&[(2.0, 1.0), (3.0, 1.0)]));
    p.push(clock_mark(-2.0, 1.0));
    p.push(text(-1.4, -1.0, "D", 0.7));
    p.push(text(1.3, -1.0, "Q", 0.7));
    p.push(text(1.3, 1.0, "Q̅", 0.7));
    pos2(0.0, -3.1)
}

/// A 4-bit counter.
fn counter(p: &mut Vec<Prim>) -> Pos2 {
    p.push(rect(-2.0, -4.0, 2.0, 4.0));
    p.push(line(&[(-3.0, 0.0), (-2.0, 0.0)]));
    p.push(clock_mark(-2.0, 0.0));
    for (y, name) in [(-3.0, "Q0"), (-1.0, "Q1"), (1.0, "Q2"), (3.0, "Q3")] {
        p.push(line(&[(2.0, y), (3.0, y)]));
        p.push(text(1.2, y, name, 0.6));
    }
    p.push(text(-0.6, -3.2, "CTR", 0.6));
    pos2(0.0, -4.6)
}

/// A logic clock.
fn clock(p: &mut Vec<Prim>) -> Pos2 {
    p.push(rect(-1.5, -1.0, 1.5, 1.0));
    p.push(line(&[
        (-1.1, 0.5),
        (-0.55, 0.5),
        (-0.55, -0.5),
        (0.0, -0.5),
        (0.0, 0.5),
        (0.55, 0.5),
        (0.55, -0.5),
        (1.1, -0.5),
    ]));
    p.push(line(&[(1.5, 0.0), (3.0, 0.0)]));
    pos2(0.0, -1.6)
}

/// A logic switch.
fn logic_switch(p: &mut Vec<Prim>, high: bool) -> Pos2 {
    p.push(rect(-1.5, -1.0, 1.5, 1.0));
    p.push(text(0.0, 0.0, if high { "1" } else { "0" }, 1.4));
    p.push(line(&[(1.5, 0.0), (3.0, 0.0)]));
    pos2(0.0, -1.6)
}

/// A logic LED.
fn logic_led(p: &mut Vec<Prim>) -> Pos2 {
    p.push(line(&[(-3.0, 0.0), (-1.0, 0.0)]));
    p.push(Prim::Circle {
        center: pos2(0.0, 0.0),
        radius: 1.0,
    });
    for (dx, dy) in [(0.9, -0.9), (1.3, -0.4)] {
        p.push(line(&[(dx, dy - 0.3), (dx + 0.5, dy - 0.8)]));
    }
    pos2(0.0, 1.6)
}

/// A microcontroller of the ATmega328P family.
fn microcontroller(p: &mut Vec<Prim>, kind: &ComponentKind) -> Pos2 {
    p.push(rect(-4.0, -10.0, 4.0, 10.0));
    // Pin-1 notch.
    p.push(Prim::Line(arc(
        (0.0, -10.0),
        0.6,
        0.0,
        std::f32::consts::PI,
    )));
    for pin in kind.pins() {
        let (x, y) = (pin.offset.x as f32, pin.offset.y as f32);
        let (edge, tx) = if x < 0.0 { (-4.0, -3.0) } else { (4.0, 3.0) };
        p.push(line(&[(x, y), (edge, y)]));
        p.push(text(tx, y, pin.name, 0.6));
    }
    p.push(text(0.0, -0.5, "ATmega", 0.6));
    let number = match kind {
        ComponentKind::Mcu {
            chip: Chip::Atmega168,
            ..
        } => "168",
        _ => "328P",
    };
    p.push(text(0.0, 0.5, number, 0.6));
    pos2(0.0, -10.9)
}

/// An op-amp.
fn op_amp(p: &mut Vec<Prim>) -> Pos2 {
    // Triangle pointing right; inverting input on top.
    p.push(line(&[(-2.0, -2.5), (2.0, 0.0), (-2.0, 2.5), (-2.0, -2.5)]));
    p.push(line(&[(-3.0, -1.0), (-2.0, -1.0)]));
    p.push(line(&[(-3.0, 1.0), (-2.0, 1.0)]));
    p.push(line(&[(2.0, 0.0), (3.0, 0.0)]));
    // Supply leads meet the slanted edges (y = ±1.25 at x = 0).
    p.push(line(&[(0.0, -3.0), (0.0, -1.25)]));
    p.push(line(&[(0.0, 3.0), (0.0, 1.25)]));
    p.push(text(-1.45, -1.0, "−", 0.8));
    p.push(text(-1.45, 1.0, "+", 0.8));
    p.push(text(0.45, -2.2, "V+", 0.5));
    p.push(text(0.45, 2.2, "V−", 0.5));
    pos2(2.1, -2.3)
}

/// A comparator whose output only pulls down: the op-amp's triangle, marked
/// with the sign for an open collector, a diamond with a line under it.
fn comparator(p: &mut Vec<Prim>) -> Pos2 {
    let label_at = op_amp(p);
    p.push(line(&[
        (0.5, -0.35),
        (0.85, 0.0),
        (0.5, 0.35),
        (0.15, 0.0),
        (0.5, -0.35),
    ]));
    p.push(line(&[(0.15, 0.55), (0.85, 0.55)]));
    label_at
}

/// An electret microphone.
fn microphone(p: &mut Vec<Prim>) -> Pos2 {
    // The capsule, and the flat diaphragm on the side it hears from.
    p.push(Prim::Circle {
        center: pos2(0.0, 0.0),
        radius: 1.5,
    });
    p.push(line(&[(-1.5, -1.6), (-1.5, 1.6)]));
    // The leads meet the circle where y is 1 from its middle.
    for y in [-1.0, 1.0] {
        p.push(line(&[(1.12, y), (3.0, y)]));
    }
    p.push(text(2.4, -1.8, "+", 0.7));
    p.push(text(2.4, 1.8, "−", 0.7));
    pos2(0.0, -3.2)
}

/// A loudspeaker.
fn speaker(p: &mut Vec<Prim>) -> Pos2 {
    // The magnet and coil as a box, and the cone opening to the right.
    p.push(rect(-1.5, -1.5, -0.2, 1.5));
    p.push(line(&[(-0.2, -1.5), (1.4, -3.0), (1.4, 3.0), (-0.2, 1.5)]));
    for (y, sign) in [(-1.0, "+"), (1.0, "−")] {
        p.push(line(&[(-3.0, y), (-1.5, y)]));
        p.push(text(-2.4, y + y * 0.8, sign, 0.7));
    }
    pos2(0.0, -4.0)
}

/// A voltage regulator.
fn regulator(p: &mut Vec<Prim>, kind: &ComponentKind) -> Pos2 {
    // A box: input left, output right, the reference pin below.
    p.push(rect(-3.5, -2.0, 3.5, 2.0));
    for pin in kind.pins() {
        let (x, y) = (pin.offset.x as f32, pin.offset.y as f32);
        let (edge, name_at) = if x < 0.0 {
            ((-3.5, y), (-2.5, y))
        } else if x > 0.0 {
            ((3.5, y), (2.4, y))
        } else {
            ((x, 2.0), (x, 1.4))
        };
        p.push(line(&[(x, y), edge]));
        p.push(text(name_at.0, name_at.1, pin.name, 0.6));
    }
    let name = match kind {
        ComponentKind::Regulator { part } => part.marking(),
        ComponentKind::Lm7805 => "7805",
        _ => "317",
    };
    p.push(text(0.0, -0.6, name, 0.9));
    pos2(0.0, -3.0)
}

/// The LM386 amplifier.
fn lm386(p: &mut Vec<Prim>, kind: &ComponentKind) -> Pos2 {
    // A larger triangle: inputs left, the supply and gain pins above,
    // ground and bypass below.
    p.push(line(&[(-3.0, -4.0), (3.0, 0.0), (-3.0, 4.0), (-3.0, -4.0)]));
    p.push(line(&[(3.0, 0.0), (5.0, 0.0)]));
    for pin in kind.pins() {
        let (x, y) = (pin.offset.x as f32, pin.offset.y as f32);
        // How far the slanted edges are from the middle at this x.
        let edge = 4.0 * (3.0 - x) / 6.0;
        if x <= -5.0 {
            p.push(line(&[(x, y), (-3.0, y)]));
        } else if y != 0.0 {
            p.push(line(&[(x, y), (x, edge * y.signum())]));
            let name = match pin.name {
                "G1" => "1",
                "G8" => "8",
                other => other,
            };
            p.push(text(x + 0.7, y * 0.85, name, 0.5));
        }
    }
    p.push(text(-2.4, -2.0, "−", 0.8));
    p.push(text(-2.4, 2.0, "+", 0.8));
    p.push(text(-1.0, 0.0, "386", 0.8));
    pos2(3.6, -3.0)
}

/// The 555 timer.
fn timer_555(p: &mut Vec<Prim>, kind: &ComponentKind) -> Pos2 {
    p.push(rect(-3.0, -4.0, 3.0, 4.0));
    for pin in kind.pins() {
        let (x, y) = (pin.offset.x as f32, pin.offset.y as f32);
        // Lead from the pin to the box edge, name just inside.
        let (edge, name_at) = if x <= -5.0 {
            ((-3.0, y), (-2.0, y))
        } else if x >= 5.0 {
            ((3.0, y), (2.15, y))
        } else if y < 0.0 {
            ((x, -4.0), (x, -3.45))
        } else {
            ((x, 4.0), (x, 3.45))
        };
        p.push(line(&[(x, y), edge]));
        p.push(text(name_at.0, name_at.1, pin.name, 0.5));
    }
    p.push(text(0.2, 0.0, "555", 0.9));
    if matches!(kind, ComponentKind::Tlc555) {
        p.push(text(0.2, 1.2, "CMOS", 0.5));
    }
    pos2(2.6, -5.0)
}

/// The CD4066.
fn cd4066(p: &mut Vec<Prim>, kind: &ComponentKind) -> Pos2 {
    p.push(rect(-3.0, -7.0, 3.0, 7.0));
    for pin in kind.pins() {
        let (x, y) = (pin.offset.x as f32, pin.offset.y as f32);
        let left = x < 0.0;
        p.push(line(&[(x, y), (if left { -3.0 } else { 3.0 }, y)]));
        p.push(text(if left { -2.0 } else { 2.0 }, y, pin.name, 0.5));
    }
    p.push(text(0.0, 0.0, "4066", 0.9));
    pos2(0.0, -8.0)
}

/// A chip as a box with its pins named inside, down the left and right.
fn chip_box(p: &mut Vec<Prim>, kind: &ComponentKind, mark: &'static str) -> Pos2 {
    let pins = kind.pins();
    let ys = pins.iter().map(|pin| pin.offset.y as f32);
    let top = ys.clone().fold(0.0_f32, f32::min) - 1.0;
    let bottom = ys.fold(0.0_f32, f32::max) + 1.0;
    let reach = pins.iter().map(|pin| pin.offset.x.abs()).max().unwrap_or(5) as f32;
    let half = reach - 2.0;
    p.push(rect(-half, top, half, bottom));
    for pin in pins {
        let (x, y) = (pin.offset.x as f32, pin.offset.y as f32);
        let side = x.signum();
        p.push(line(&[(x, y), (side * half, y)]));
        p.push(text(side * (half - 0.9), y, pin.name, 0.5));
    }
    p.push(text(0.0, 0.0, mark, 0.8));
    pos2(0.0, top - 0.8)
}

/// A controlled source, marked with its SPICE letter.
fn controlled_source(p: &mut Vec<Prim>, kind: &ComponentKind) -> Pos2 {
    let letter = match kind {
        ComponentKind::Vcvs { .. } => "E",
        ComponentKind::Vccs { .. } => "G",
        ComponentKind::Ccvs { .. } => "H",
        _ => "F",
    };
    p.push(line(&[
        (2.0, -1.0),
        (2.9, 0.0),
        (2.0, 1.0),
        (1.1, 0.0),
        (2.0, -1.0),
    ]));
    p.push(line(&[(2.0, -2.0), (2.0, -1.0)]));
    p.push(line(&[(2.0, 1.0), (2.0, 2.0)]));
    p.push(text(2.0, 0.0, letter, 0.7));
    p.push(line(&[(-2.0, -2.0), (-1.0, -2.0)]));
    p.push(line(&[(-2.0, 2.0), (-1.0, 2.0)]));
    p.push(text(-0.7, -2.0, "+", 0.6));
    p.push(text(-0.7, 2.0, "−", 0.6));
    p.push(text(2.45, -1.5, "+", 0.6));
    pos2(0.2, 0.0)
}

/// A point of the schematic in a component's own coordinates: the opposite
/// of [`to_schematic`].
pub(crate) fn from_schematic(c: &Component, p: Pos2) -> Pos2 {
    let (x, y) = (p.x - c.position.x as f32, p.y - c.position.y as f32);
    let (x, y) = match c.rotation {
        Rotation::R0 => (x, y),
        Rotation::R90 => (y, -x),
        Rotation::R180 => (-x, -y),
        Rotation::R270 => (-y, x),
    };
    pos2(if c.mirrored { -x } else { x }, y)
}

/// Which switch of a DIP switch is at `p` (in the component's own
/// coordinates), if any: the rows are two apart.
pub(crate) fn dip_lever_at(ways: u8, p: Pos2) -> Option<usize> {
    let n = f32::from(ways);
    let row = ((p.y + n - 1.0) / 2.0).round();
    let centre = 2.0 * row - (n - 1.0);
    ((0.0..n).contains(&row) && p.x.abs() <= 4.5 && (p.y - centre).abs() <= 1.0)
        .then_some(row as usize)
}

/// A DIP switch: a row for each switch, its blade down when open and across
/// when closed, between the pins' numbers.
fn dip_switch(p: &mut Vec<Prim>, ways: u8, closed: u8) -> Pos2 {
    let n = i32::from(ways);
    let top = -(n as f32);
    p.push(rect(-2.6, top, 2.6, n as f32));
    for k in 0..n {
        let y = (2 * k - (n - 1)) as f32;
        p.push(line(&[(-4.0, y), (-2.6, y)]));
        p.push(line(&[(2.6, y), (4.0, y)]));
        p.push(line(&[(-1.8, y), (-1.4, y)]));
        p.push(line(&[(1.4, y), (1.8, y)]));
        if closed >> k & 1 == 1 {
            p.push(line(&[(-1.6, y), (1.6, y)]));
        } else {
            p.push(line(&[(-1.6, y), (1.4, y - 0.9)]));
        }
    }
    p.push(text(0.0, top - 0.7, "DIP", 0.6));
    pos2(0.0, top - 1.6)
}

/// Apply a component's mirror, rotation and position to a local point.
pub(crate) fn to_schematic(c: &Component, p: Pos2) -> Pos2 {
    let x = if c.mirrored { -p.x } else { p.x };
    let (x, y) = match c.rotation {
        Rotation::R0 => (x, p.y),
        Rotation::R90 => (-p.y, x),
        Rotation::R180 => (-x, -p.y),
        Rotation::R270 => (p.y, -x),
    };
    pos2(c.position.x as f32 + x, c.position.y as f32 + y)
}

/// Local bounding box of a symbol, including its pins.
pub(crate) fn local_bounds(kind: &ComponentKind) -> Rect {
    let mut r = Rect::NOTHING;
    for prim in symbol(kind).prims {
        match prim {
            Prim::Line(pts) | Prim::Filled(pts) => pts.iter().for_each(|p| r.extend_with(*p)),
            Prim::Circle { center, radius } => {
                r = r.union(Rect::from_center_size(
                    center,
                    egui::vec2(radius, radius) * 2.0,
                ));
            }
            Prim::Text { pos, size, .. } => {
                r = r.union(Rect::from_center_size(pos, egui::vec2(size, size)));
            }
        }
    }
    for pin in kind.pins() {
        r.extend_with(pos2(pin.offset.x as f32, pin.offset.y as f32));
    }
    r
}

/// Bounding box of a placed component in schematic coordinates.
pub(crate) fn bounds(c: &Component) -> Rect {
    let local = local_bounds(&c.kind);
    let corners = [
        local.left_top(),
        local.right_top(),
        local.left_bottom(),
        local.right_bottom(),
    ];
    Rect::from_points(&corners.map(|p| to_schematic(c, p)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_point_on_a_dip_switch_finds_its_switch_however_it_is_turned() {
        use dunbrec_core::{ComponentKind as K, Rotation, Schematic};
        for (rotation, mirrored) in [
            (Rotation::R0, false),
            (Rotation::R90, false),
            (Rotation::R180, true),
            (Rotation::R270, true),
        ] {
            let mut s = Schematic::new();
            let id = s.add_component(
                K::DipSwitch {
                    ways: 8,
                    closed: 0,
                    r_on: 0.01,
                    r_off: 1e9,
                },
                dunbrec_core::Point::new(30, 40),
            );
            let c = s.component_mut(id).unwrap();
            c.rotation = rotation;
            c.mirrored = mirrored;
            let c = s.component(id).unwrap();
            for k in 0..8usize {
                let local = pos2(0.5, (2 * k) as f32 - 7.0);
                let there = to_schematic(c, local);
                let back = from_schematic(c, there);
                assert!((back - local).length() < 1e-4, "{rotation:?}");
                assert_eq!(dip_lever_at(8, back), Some(k));
            }
            assert_eq!(dip_lever_at(8, pos2(0.0, 12.0)), None);
            assert_eq!(dip_lever_at(8, pos2(9.0, 0.0)), None);
        }
    }

    use super::*;
    use crate::library::palette;
    use dunbrec_core::{ComponentId, Point};

    /// Every pin must coincide with the end of a drawn lead, or the wire
    /// would visibly stop short of the symbol.
    #[test]
    fn every_pin_has_a_lead() {
        let parts = palette().iter().map(|e| (e.name, (e.make)()));
        // The junction is a tool, not a listed part.
        for (name, kind) in parts.chain([("Junction", ComponentKind::Junction)]) {
            let ends: Vec<Pos2> = symbol(&kind)
                .prims
                .iter()
                .filter_map(|p| match p {
                    Prim::Line(pts) => Some([pts[0], pts[pts.len() - 1]]),
                    _ => None,
                })
                .flatten()
                .collect();
            for pin in kind.pins() {
                let target = pos2(pin.offset.x as f32, pin.offset.y as f32);
                assert!(
                    ends.iter().any(|e| e.distance(target) < 1e-4),
                    "{}: pin {} has no lead",
                    name,
                    pin.name
                );
            }
        }
    }

    #[test]
    fn a_transformer_has_its_windings_either_side_of_the_core() {
        for tapped in [false, true] {
            let kind = ComponentKind::transformer(tapped);
            let bounds = local_bounds(&kind);
            assert_eq!((bounds.left(), bounds.right()), (-3.0, 3.0));
            // Nothing of a winding reaches into the core.
            for prim in symbol(&kind).prims {
                let Prim::Line(points) = prim else { continue };
                if points.iter().any(|p| p.x.abs() > 0.3) {
                    assert!(points.iter().all(|p| p.x.abs() > 0.4), "{points:?}");
                }
            }
        }
    }

    #[test]
    fn transform_matches_core_pin_positions() {
        for rotation in [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270] {
            for mirrored in [false, true] {
                let c = Component {
                    id: ComponentId(0),
                    designator: "Q1".into(),
                    kind: ComponentKind::Bjt {
                        polarity: Polarity::N,
                        model: "Q".into(),
                    },
                    position: Point::new(5, -3),
                    rotation,
                    mirrored,
                };
                for (pin, core) in c.pin_positions() {
                    let ours = to_schematic(&c, pos2(pin.offset.x as f32, pin.offset.y as f32));
                    assert_eq!((ours.x as i32, ours.y as i32), (core.x, core.y));
                }
            }
        }
    }

    #[test]
    fn bounds_contain_pins() {
        for entry in palette() {
            let kind = (entry.make)();
            let b = local_bounds(&kind);
            for pin in kind.pins() {
                assert!(
                    b.expand(1e-4)
                        .contains(pos2(pin.offset.x as f32, pin.offset.y as f32))
                );
            }
        }
    }
}
