//! Buses on the canvas: naming taps, tapping a row of pins at once, routing
//! wires into a bus, and where a tap's name is written.

use std::collections::{HashMap, HashSet};

use dunbrec_core::{ComponentKind, NetLabel, Point, Schematic};
use egui::{Rect, pos2};

/// What a new tap's name starts with.
const PREFIX: &str = "D";

/// Names in the order of their numbers: D2 before D10.
fn order(name: &str) -> (&str, u64, &str) {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (stem, name[stem.len()..].parse().unwrap_or(0), name)
}

/// Names for `count` new taps on the bus `group` (see
/// [`Schematic::bus_groups`]). Taps still waiting for a partner come first, in
/// order, so that the second row of pins takes the names of the first; then
/// names nothing in the circuit has.
pub(crate) fn next_names(s: &Schematic, group: usize, count: usize) -> Vec<String> {
    let mut places: HashMap<&str, HashSet<Point>> = HashMap::new();
    for l in &s.labels {
        if s.bus_at(l.position) == Some(group) {
            places.entry(&l.name).or_default().insert(l.position);
        }
    }
    let mut names: Vec<String> = places
        .iter()
        .filter(|(_, at)| at.len() == 1)
        .map(|(name, _)| name.to_string())
        .collect();
    names.sort_by(|a, b| order(a).cmp(&order(b)));
    names.truncate(count);
    let used: HashSet<&str> = s.labels.iter().map(|l| l.name.as_str()).collect();
    let fresh = (0..)
        .map(|n| format!("{PREFIX}{n}"))
        .filter(|n| !used.contains(n.as_str()));
    let more = count - names.len();
    names.extend(fresh.take(more));
    names
}

/// A wire from `at` came to a bus: name the tap, unless it has one.
pub(crate) fn tap(s: &mut Schematic, at: Point) {
    if let Some(group) = s.bus_at(at)
        && !s.labels.iter().any(|l| l.position == at)
        && let Some(name) = next_names(s, group, 1).pop()
    {
        s.add_label(name, at);
    }
}

/// One pin to be joined to a bus, by a straight wire from `pin` to `at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tap {
    pub pin: Point,
    pub at: Point,
    pub name: String,
}

/// The pins inside `area` (grid units) that nothing is joined to yet, each
/// with the tap that a straight wire to a bus would give it: the one bus that
/// serves most of them. Names run along the bus, or backwards if `reversed`.
pub(crate) fn row(s: &Schematic, area: Rect, reversed: bool) -> Vec<Tap> {
    let free = |p: Point| {
        !s.labels.iter().any(|l| l.position == p)
            && !s
                .wires
                .iter()
                .any(|w| w.a == p || w.b == p || w.contains_interior(p))
            && !s.buses.iter().any(|b| b.contains(p))
    };
    let pins: Vec<Point> = s
        .components
        .iter()
        .filter(|c| !matches!(c.kind, ComponentKind::Junction | ComponentKind::Ground))
        .flat_map(|c| c.pin_positions().map(|(_, p)| p).collect::<Vec<_>>())
        .filter(|p| area.contains(pos2(p.x as f32, p.y as f32)) && free(*p))
        .collect();
    let groups = s.bus_groups();
    // For each bus and the way it runs: where each pin would meet it.
    let mut served: HashMap<(usize, bool), Vec<(Point, Point)>> = HashMap::new();
    for &pin in &pins {
        let mut nearest: HashMap<(usize, bool), Point> = HashMap::new();
        for (b, &group) in s.buses.iter().zip(&groups) {
            let upright = b.a.x == b.b.x;
            let at = if upright {
                Point::new(b.a.x, pin.y)
            } else {
                Point::new(pin.x, b.a.y)
            };
            if at == pin || !b.contains(at) {
                continue;
            }
            let best = nearest.entry((group, upright)).or_insert(at);
            if length(pin, at) < length(pin, *best) {
                *best = at;
            }
        }
        for (key, at) in nearest {
            served.entry(key).or_default().push((pin, at));
        }
    }
    let Some(((group, upright), mut found)) = served.into_iter().max_by_key(|(key, found)| {
        let total: i64 = found.iter().map(|&(p, at)| length(p, at)).sum();
        (found.len(), -total, *key)
    }) else {
        return Vec::new();
    };
    // Pins in line with each other would share a tap: the nearest has it.
    let along = |p: Point| if upright { p.y } else { p.x };
    found.sort_by_key(|&(p, at)| (along(at), length(p, at)));
    found.dedup_by_key(|&mut (_, at)| along(at));
    let mut names = next_names(s, group, found.len());
    if reversed {
        names.reverse();
    }
    found
        .into_iter()
        .zip(names)
        .map(|((pin, at), name)| Tap { pin, at, name })
        .collect()
}

fn length(a: Point, b: Point) -> i64 {
    i64::from(a.x.abs_diff(b.x)) + i64::from(a.y.abs_diff(b.y))
}

pub(crate) fn connect(s: &mut Schematic, taps: &[Tap]) {
    for t in taps {
        s.add_wire(t.pin, t.at);
        s.add_label(t.name.clone(), t.at);
    }
}

/// True if the straight line `a`–`b` runs along some bus for a way.
fn runs_along(s: &Schematic, a: Point, b: Point) -> bool {
    let overlap = |a: i32, b: i32, c: i32, d: i32| a.min(b).max(c.min(d)) < a.max(b).min(c.max(d));
    s.buses.iter().any(|bus| {
        (a.y == b.y && bus.a.y == a.y && bus.b.y == a.y && overlap(a.x, b.x, bus.a.x, bus.b.x))
            || (a.x == b.x
                && bus.a.x == a.x
                && bus.b.x == a.x
                && overlap(a.y, b.y, bus.a.y, bus.b.y))
    })
}

/// The wire from `a` to `b`: across then up or down, unless that would lie
/// along a bus, when it goes the other way round and meets the bus squarely.
pub(crate) fn route(s: &Schematic, a: Point, b: Point) -> Vec<(Point, Point)> {
    let usual = crate::canvas::route(a, b);
    if !usual.iter().any(|&(p, q)| runs_along(s, p, q)) {
        return usual;
    }
    let corner = Point::new(a.x, b.y);
    [(a, corner), (corner, b)]
        .into_iter()
        .filter(|(p, q)| p != q)
        .collect()
}

/// The way out of the tap at `at`, along its wire: a unit step.
fn way_out(s: &Schematic, at: Point) -> Point {
    let far = s.wires.iter().find_map(|w| {
        (w.a == at)
            .then_some(w.b)
            .or_else(|| (w.b == at).then_some(w.a))
    });
    far.map_or(Point::new(1, 0), |far| {
        let d = far - at;
        if d.x.abs() >= d.y.abs() {
            Point::new(d.x.signum(), 0)
        } else {
            Point::new(0, d.y.signum())
        }
    })
}

/// Where a tap's name is written (grid units): beside its wire, clear of the
/// bus.
pub(crate) fn name_area(s: &Schematic, l: &NetLabel) -> Rect {
    let (x, y) = (l.position.x as f32, l.position.y as f32);
    let wide = 0.55 * l.name.chars().count() as f32 + 0.2;
    let out = way_out(s, l.position);
    let (left, top) = match (out.x, out.y) {
        (-1, _) => (x - 0.4 - wide, y - 1.1),
        (0, -1) => (x + 0.2, y - 1.5),
        (0, 1) => (x + 0.2, y + 0.4),
        _ => (x + 0.4, y - 1.1),
    };
    Rect::from_min_size(pos2(left, top), egui::vec2(wide, 1.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two columns of resistor pins with an upright bus between them.
    fn two_columns() -> Schematic {
        let mut s = Schematic::new();
        for x in [0, 20] {
            for y in [0, 2, 4] {
                let r = ComponentKind::Resistor { resistance: 1e3 };
                s.add_component(r, Point::new(x, y));
            }
        }
        s.add_bus(Point::new(10, -2), Point::new(10, 8));
        s
    }

    fn names(taps: &[Tap]) -> Vec<&str> {
        taps.iter().map(|t| t.name.as_str()).collect()
    }

    fn column(x: i32) -> Rect {
        Rect::from_min_max(pos2(x as f32 - 0.5, -1.0), pos2(x as f32 + 0.5, 5.0))
    }

    #[test]
    fn the_second_row_takes_the_names_of_the_first() {
        let mut s = two_columns();
        let first = row(&s, column(2), false);
        assert_eq!(names(&first), ["D0", "D1", "D2"]);
        connect(&mut s, &first);
        let second = row(&s, column(18), false);
        assert_eq!(names(&second), ["D0", "D1", "D2"]);
        assert_eq!(names(&row(&s, column(18), true)), ["D2", "D1", "D0"]);
        connect(&mut s, &second);
        // Nothing is left to join, there or on the first row.
        assert!(row(&s, column(18), false).is_empty());
        assert!(row(&s, column(2), false).is_empty());
        let n = dunbrec_core::build_netlist(&s);
        for i in 0..3 {
            assert_eq!(n.elements[i].nodes[1], n.elements[i + 3].nodes[0]);
        }
    }

    #[test]
    fn a_row_is_joined_to_a_level_bus_too() {
        let mut s = Schematic::new();
        for x in [0, 8] {
            let r = ComponentKind::Resistor { resistance: 1e3 };
            s.add_component(r, Point::new(x, 0));
        }
        s.add_bus(Point::new(-4, 6), Point::new(14, 6));
        let area = Rect::from_min_max(pos2(-3.0, -1.0), pos2(11.0, 1.0));
        let taps = row(&s, area, false);
        assert_eq!(names(&taps), ["D0", "D1", "D2", "D3"]);
        assert!(taps.iter().all(|t| t.pin.x == t.at.x && t.at.y == 6));
    }

    #[test]
    fn a_wire_meets_a_bus_squarely() {
        let s = two_columns();
        let (a, b) = (Point::new(2, 0), Point::new(10, 6));
        assert_eq!(
            route(&s, a, b),
            [(a, Point::new(2, 6)), (Point::new(2, 6), b)]
        );
    }
}
