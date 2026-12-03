//! Matching chains of parts from neighbouring pins, drawn together in evenly
//! spaced rows: a resistor and LED on each of three pins of a chip, say. The
//! wires spread out from the pins to make room.

use std::mem::discriminant;

use super::*;

/// Most pins apart for two to count as neighbours (one may be skipped).
const NEAR: i32 = 4;
/// The closest and the widest the rows are tried.
const PITCHES: std::ops::RangeInclusive<i32> = 4..=10;
/// Most drawings checked electrically before giving up.
const CHECKED: usize = 12;

/// A pin a chain could start from.
#[derive(Clone, Copy)]
struct Anchor {
    chain: usize,
    component: ComponentId,
    at: Point,
    out: Point,
}

/// How far `p` is in the direction `along`.
fn toward(p: Point, along: Point) -> i32 {
    p.x * along.x + p.y * along.y
}

/// Draw each group of matching chains that start at neighbouring pins on one
/// side of a part, taking what is drawn out of `leftover`. A group that does
/// not fit this way is left to be drawn one chain at a time.
pub(super) fn draw_rows(
    s: &mut Schematic,
    before: &Netlist,
    nets: &HashMap<String, Net>,
    parts: &[NewPart],
    leftover: &mut Vec<&NewPart>,
    notes: &mut Vec<String>,
) {
    let all = chains(nets, parts, leftover);
    for group in groups(s, before, &all) {
        if let Some(names) = draw_group(s, before, nets, &all, &group) {
            leftover.retain(|p| !names.contains(&p.designator));
            // As the suggestion listed them, not as they lie along the side.
            let names: Vec<&str> = parts
                .iter()
                .map(|p| p.designator.as_str())
                .filter(|name| names.iter().any(|n| n == name))
                .collect();
            notes.push(format!(
                "{} drawn with wires next to the circuit, in even rows.",
                names.join(", ")
            ));
        }
    }
}

/// Whether two chains look alike: the same kinds of part in the same order,
/// and the same sort of end.
fn alike(a: &Chain, b: &Chain) -> bool {
    a.links.len() == b.links.len()
        && a.links
            .iter()
            .zip(&b.links)
            .all(|(x, y)| discriminant(&x.part.kind) == discriminant(&y.part.kind))
        && matches!(
            (&a.end, &b.end),
            (End::Ground, End::Ground) | (End::Open(_), End::Open(_))
        )
}

/// The groups of two or more alike chains whose starting pins are neighbours
/// on one side of one part, each pin in order along that side.
fn groups(s: &Schematic, before: &Netlist, all: &[Chain]) -> Vec<Vec<Anchor>> {
    let mut anchors = Vec::new();
    for (chain, found) in all.iter().enumerate() {
        for e in &before.elements {
            let Some(c) = s.component(e.component) else {
                continue;
            };
            for ((def, at), node) in c.pin_positions().zip(&e.nodes) {
                if *node == found.start {
                    anchors.push(Anchor {
                        chain,
                        component: e.component,
                        at,
                        out: pin_direction(c, def.offset),
                    });
                }
            }
        }
    }
    // The part with the most chains on one side first: a chain's net may
    // reach several parts.
    let same_side = |a: &Anchor, b: &Anchor| {
        a.component == b.component && a.out == b.out && toward(a.at, a.out) == toward(b.at, b.out)
    };
    let mut taken = vec![false; all.len()];
    let mut groups: Vec<Vec<Anchor>> = Vec::new();
    loop {
        let mut best: Vec<Anchor> = Vec::new();
        for first in anchors.iter().filter(|a| !taken[a.chain]) {
            let across = Point::new(-first.out.y, first.out.x);
            let mut side: Vec<Anchor> = anchors
                .iter()
                .filter(|a| {
                    !taken[a.chain]
                        && same_side(a, first)
                        && alike(&all[a.chain], &all[first.chain])
                })
                .copied()
                .collect();
            side.sort_by_key(|a| toward(a.at, across));
            // One chain to a pin, and one pin to a chain.
            let mut run: Vec<Anchor> = Vec::new();
            for a in side {
                if let Some(last) = run.last() {
                    let gap = toward(a.at, across) - toward(last.at, across);
                    if gap > NEAR {
                        if run.len() > best.len() {
                            best.clone_from(&run);
                        }
                        run.clear();
                    } else if gap == 0 || run.iter().any(|r| r.chain == a.chain) {
                        continue;
                    }
                }
                run.push(a);
            }
            if run.len() > best.len() {
                best = run;
            }
        }
        if best.len() < 2 {
            return groups;
        }
        for a in &best {
            taken[a.chain] = true;
        }
        groups.push(best);
    }
}

/// A way of drawing a whole group.
struct Rows {
    cost: i32,
    runs: Vec<Run>,
}

/// Draw the chains of `group` in rows, if there is a way that keeps clear and
/// passes the check. Returns the names of the parts drawn.
fn draw_group(
    s: &mut Schematic,
    before: &Netlist,
    nets: &HashMap<String, Net>,
    all: &[Chain],
    group: &[Anchor],
) -> Option<Vec<String>> {
    let along = group.first()?.out;
    let across = Point::new(-along.y, along.x);
    let pins: Vec<i32> = group.iter().map(|a| toward(a.at, across)).collect();
    let count = pins.len() as i32;
    let middle = pins.iter().sum::<i32>() / count;

    let mut found: Vec<Rows> = Vec::new();
    for pitch in PITCHES {
        let first = middle - (count - 1) * pitch / 2;
        for shift in -16..=16 {
            let asides: Vec<i32> = pins
                .iter()
                .zip(0..)
                .map(|(pin, row)| first + shift + row * pitch - pin)
                .collect();
            let turns = turns(&asides);
            let furthest = turns.iter().copied().max().unwrap_or(0);
            // A symbol hanging at the end of each row, or one in line with it.
            for style in 0..2 {
                for lead in (STUB..=16).step_by(2) {
                    let rows = group.iter().zip(&asides).zip(&turns);
                    if let Some(mut rows) = arrange(s, all, rows, along, furthest + lead, style) {
                        rows.cost += shift.abs() + count * pitch * 3;
                        found.push(rows);
                        // A longer lead would only be worse.
                        break;
                    }
                }
            }
        }
    }
    found.sort_by_key(|r| r.cost);

    let chains: Vec<&Chain> = group.iter().map(|a| &all[a.chain]).collect();
    let drawn: Vec<NewPart> = chains
        .iter()
        .flat_map(|c| c.links.iter().map(|l| l.part.clone()))
        .collect();
    for rows in found.into_iter().take(CHECKED) {
        let mut trial = s.clone();
        for (chain, run) in chains.iter().zip(&rows.runs) {
            put(&mut trial, chain, run);
        }
        if verify(&trial, before, &drawn, nets).is_ok() {
            *s = trial;
            return Some(drawn.into_iter().map(|p| p.designator).collect());
        }
    }
    None
}

/// How far each wire runs out before it steps aside by `asides` (given in
/// order along the side), so that none crosses another: of those going one
/// way, the outermost turns first.
fn turns(asides: &[i32]) -> Vec<i32> {
    let mut turns = vec![0; asides.len()];
    let back = (0..asides.len()).filter(|&i| asides[i] < 0);
    let on = (0..asides.len()).rev().filter(|&i| asides[i] > 0);
    for (rank, i) in (0..).zip(back) {
        turns[i] = STUB * (rank + 1);
    }
    for (rank, i) in (0..).zip(on) {
        turns[i] = STUB * (rank + 1);
    }
    turns
}

/// The chains laid out with their first parts `reach` from the pins, each row
/// clear of the drawing and of the other rows; `None` if one is not.
fn arrange<'a>(
    s: &Schematic,
    all: &[Chain],
    rows: impl Iterator<Item = ((&'a Anchor, &'a i32), &'a i32)>,
    along: Point,
    reach: i32,
    style: usize,
) -> Option<Rows> {
    let mut around = Around::of(s);
    let mut done = Rows {
        cost: 0,
        runs: Vec::new(),
    };
    for ((anchor, &aside), &turn) in rows {
        let chain = &all[anchor.chain];
        let lead = if aside == 0 { reach } else { reach - turn };
        let mut run = lay_out(chain, anchor.at, along, (turn, aside, lead), &[])
            .into_iter()
            .nth(style)?;
        let bodies = around.admit(&mut run, chain, anchor.at, &[])?;
        // Rows never cross one another.
        let crossing = done
            .runs
            .iter()
            .flat_map(|r| &r.wires)
            .any(|e| run.wires.iter().any(|w| crosses(w, e)));
        if crossing {
            return None;
        }
        // The rows after this one keep clear of it too.
        around
            .joints
            .extend(run.wires.iter().flat_map(|w| [w.a, w.b]));
        around.wires.extend(&run.wires);
        around.boxes.extend(bodies);
        if let Some((at, rotation)) = run.ground {
            around.boxes.push(ground_area(at, rotation));
        }
        if let (Some(at), End::Open(name)) = (run.label, &chain.end) {
            around.boxes.push(label_area(at, name));
        }
        done.cost += run.cost;
        done.runs.push(run);
    }
    Some(done)
}
