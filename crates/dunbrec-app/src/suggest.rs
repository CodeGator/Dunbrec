//! Wire auto-complete: where a wire started at a pin most likely goes.

use dunbrec_core::{ComponentKind, PinDomain, Point, Schematic};

/// How far away (in grid units, along the axes) a target may be.
const REACH: i32 = 24;

const GROUND_NAMES: &[&str] = &["gnd", "vss", "0", "agnd", "dgnd"];
const SUPPLY_NAMES: &[&str] = &["vcc", "vdd", "v+", "vin", "5v", "3v3"];

/// What a suggestion is a wire to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Suggestion {
    pub target: Point,
}

fn touches_anything(s: &Schematic, p: Point, own: usize) -> bool {
    s.wires
        .iter()
        .any(|w| w.a == p || w.b == p || w.contains_interior(p))
        || s.buses.iter().any(|b| b.contains(p))
        || s.labels.iter().any(|l| l.position == p)
        || s.components
            .iter()
            .enumerate()
            .any(|(i, c)| i != own && c.pin_positions().any(|(_, q)| q == p))
}

fn distance(a: Point, b: Point) -> i32 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

/// The one place a wire begun at the pin at `start` should go, if there is a
/// sensible one. Never suggests a pin that is already wired, a pin of the
/// same part, or two digital outputs together.
pub(crate) fn suggest(s: &Schematic, start: Point) -> Option<Suggestion> {
    let (own, pin) = s.components.iter().enumerate().find_map(|(i, c)| {
        c.pin_positions()
            .find(|&(_, q)| q == start)
            .map(|(def, _)| (i, def))
    })?;
    let name = pin.name.to_ascii_lowercase();
    let wants_ground = GROUND_NAMES.contains(&name.as_str());
    let wants_supply = SUPPLY_NAMES.contains(&name.as_str());
    let mut found: Vec<Point> = Vec::new();
    if wants_ground || wants_supply {
        let rail = if wants_ground {
            GROUND_NAMES
        } else {
            SUPPLY_NAMES
        };
        found.extend(
            s.labels
                .iter()
                .filter(|l| rail.contains(&l.name.to_ascii_lowercase().as_str()))
                .map(|l| l.position),
        );
        for (i, c) in s.components.iter().enumerate().filter(|&(i, _)| i != own) {
            let ground = matches!(c.kind, ComponentKind::Ground);
            if wants_ground && ground {
                found.extend(c.pin_positions().map(|(_, q)| q));
            } else if wants_supply && !ground {
                found.extend(
                    c.pin_positions()
                        .filter(|&(d, q)| d.name == "+" && !touches_anything(s, q, i))
                        .map(|(_, q)| q),
                );
            }
        }
    } else {
        for (i, c) in s.components.iter().enumerate().filter(|&(i, _)| i != own) {
            if matches!(c.kind, ComponentKind::Ground | ComponentKind::Junction) {
                continue;
            }
            found.extend(
                c.pin_positions()
                    .filter(|&(d, q)| {
                        !touches_anything(s, q, i)
                            && !(d.domain == PinDomain::DigitalOut
                                && pin.domain == PinDomain::DigitalOut)
                    })
                    .map(|(_, q)| q),
            );
        }
    }
    found
        .into_iter()
        .filter(|&q| q != start && distance(q, start) <= REACH)
        .min_by_key(|&q| (distance(q, start), q.x, q.y))
        .map(|target| Suggestion { target })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resistor(s: &mut Schematic, at: Point) -> Point {
        s.add_component(ComponentKind::Resistor { resistance: 1e3 }, at);
        s.components
            .last()
            .unwrap()
            .pin_positions()
            .nth(1)
            .unwrap()
            .1
    }

    #[test]
    fn the_nearest_free_pin_is_suggested() {
        let mut s = Schematic::new();
        s.add_component(
            ComponentKind::Resistor { resistance: 1e3 },
            Point::new(0, 0),
        );
        let start = s.components[0].pin_positions().next().unwrap().1;
        let near = resistor(&mut s, Point::new(0, 6));
        resistor(&mut s, Point::new(0, 20));
        let got = suggest(&s, start).expect("a suggestion");
        let nearest = s.components[1]
            .pin_positions()
            .map(|(_, q)| q)
            .min_by_key(|&q| distance(q, start));
        assert_eq!(Some(got.target), nearest);
        assert!(distance(got.target, start) <= distance(near, start));
    }

    #[test]
    fn a_wired_pin_is_not_suggested() {
        let mut s = Schematic::new();
        s.add_component(
            ComponentKind::Resistor { resistance: 1e3 },
            Point::new(0, 0),
        );
        let start = s.components[0].pin_positions().next().unwrap().1;
        s.add_component(
            ComponentKind::Resistor { resistance: 1e3 },
            Point::new(0, 6),
        );
        for (_, q) in s.components[1].pin_positions().collect::<Vec<_>>() {
            s.add_wire(q, Point::new(q.x + 3, q.y));
        }
        assert_eq!(suggest(&s, start), None);
    }

    #[test]
    fn a_ground_pin_goes_to_ground_not_to_the_nearest_pin() {
        let mut s = Schematic::new();
        s.add_component(ComponentKind::Lm7805, Point::new(0, 0));
        let gnd = s.components[0]
            .pin_positions()
            .find(|&(d, _)| d.name == "GND")
            .unwrap()
            .1;
        resistor(&mut s, Point::new(0, 8));
        s.add_component(ComponentKind::Ground, Point::new(12, 12));
        let ground = s.components[2].pin_positions().next().unwrap().1;
        assert_eq!(suggest(&s, gnd), Some(Suggestion { target: ground }));
    }

    #[test]
    fn nothing_is_suggested_from_empty_space() {
        let s = Schematic::new();
        assert_eq!(suggest(&s, Point::new(3, 3)), None);
    }
}
