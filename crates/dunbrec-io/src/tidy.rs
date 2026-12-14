//! Draws a new circuit the way a person would: supply rails along the top,
//! ground symbols at the bottom, parts in columns, and real wires between
//! them.
//!
//! Parts are put in three rows. Parts hanging from a supply rail go in the
//! top row, parts standing on ground in the bottom row, and everything else
//! (transistors, coupling capacitors, ICs, sources) in the middle row. A
//! transistor gets the part on its collector above it and the part on its
//! emitter below it, so a stage reads top to bottom; a resistor from the
//! supply and one to ground that share a net (a divider) form one column.
//! Columns follow the signal from the input to the output.
//!
//! Wires are then found net by net with a router that only runs at right
//! angles, never through a part, and only crosses another net's wire
//! square-on (wires that cross do not connect). Every net also gets a
//! label, so it keeps its name.
//!
//! [`tidy`] gives up (`None`) when it cannot place or route something; the
//! caller is expected to check the netlist of what it returns and to fall
//! back to [`crate::layout`].

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use dunbrec_core::{ComponentKind, ModelLibrary, Point, Rotation, Schematic, build_netlist};
use serde::{Deserialize, Serialize};

use crate::layout::{Part, STUB, UNJOINED, ground_rotation, is_ground, layout, outward};

/// Clear columns between neighbouring columns.
const GAP: i32 = 6;
/// Rows of the drawing: the first supply rail, and the middle of each part row.
const RAIL_Y: i32 = 0;
const TOP_Y: i32 = 6;
const MID_Y: i32 = 16;
const BOT_Y: i32 = 24;
/// Rows between supply rails.
const RAIL_STEP: i32 = 3;
/// A part with more pins than this is a chip: parts that hang from one of its
/// pins by themselves are drawn in a column beside it.
const BIG_CHIP: usize = 8;
/// How far apart the leaves beside a chip are, and how wide the room for one is.
const LEAF_PITCH: i32 = 4;
const LEAF_WIDTH: i32 = 5;
/// More room beside a chip when a part with two pins hangs from it.
const LEAF_EXTRA: i32 = 4;
/// Cost of a bend, and of crossing another wire, in grid steps.
const TURN_COST: i32 = 3;
const CROSS_COST: i32 = 8;

/// Which way the signal runs across a drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Flow {
    /// Supply rails along the top, ground at the bottom, signal from left to right.
    #[default]
    LeftToRight,
    /// The same drawing turned over its diagonal: rails down the left, ground
    /// down the right, signal from top to bottom.
    TopToBottom,
}

/// Which nets keep a label when a circuit is redrawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Labels {
    /// Only nets that had a name put on them.
    #[default]
    Named,
    /// Every net, under the name it has.
    All,
    /// None: the nets are only the wires, and lose their names.
    None,
}

/// How a circuit is redrawn. The default is the way it has always been.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Options {
    pub flow: Flow,
    pub labels: Labels,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    /// Two pins, one on a supply rail and one on ground.
    Source,
    /// Two pins, one on a supply rail and one on a signal net.
    Top,
    /// Two pins, one on ground and one on a signal net.
    Bottom,
    /// Two pins, both on signal nets.
    Across,
    /// A transistor.
    Active,
    Other,
}

/// How a part is turned.
#[derive(Clone, Copy, Debug)]
struct Turn {
    rotation: Rotation,
    mirrored: bool,
}

impl Turn {
    const NONE: Turn = Turn {
        rotation: Rotation::R0,
        mirrored: false,
    };
}

fn offsets(kind: &ComponentKind, t: Turn) -> Vec<Point> {
    kind.pins()
        .iter()
        .map(|p| {
            let m = if t.mirrored {
                Point::new(-p.offset.x, p.offset.y)
            } else {
                p.offset
            };
            t.rotation.apply(m)
        })
        .collect()
}

const ROTATIONS: [Rotation; 4] = [Rotation::R0, Rotation::R90, Rotation::R270, Rotation::R180];

/// A turn that puts pin `top` of a two-pin part straight above the other.
fn vertical_with_top(kind: &ComponentKind, top: usize) -> Option<Turn> {
    ROTATIONS.iter().find_map(|&rotation| {
        let t = Turn {
            rotation,
            mirrored: false,
        };
        let o = offsets(kind, t);
        (o[top].x == o[1 - top].x && o[top].y < o[1 - top].y).then_some(t)
    })
}

/// A turn that puts pin 0 of a two-pin part to the left of pin 1.
fn horizontal(kind: &ComponentKind) -> Option<Turn> {
    ROTATIONS.iter().find_map(|&rotation| {
        let t = Turn {
            rotation,
            mirrored: false,
        };
        let o = offsets(kind, t);
        (o[0].y == o[1].y && o[0].x < o[1].x).then_some(t)
    })
}

/// The turn that puts the pins where `turn` has them after the drawing is
/// turned over its diagonal (x and y swapped).
fn transposed(kind: &ComponentKind, turn: Turn) -> Option<Turn> {
    let want: Vec<Point> = offsets(kind, turn)
        .into_iter()
        .map(|o| Point::new(o.y, o.x))
        .collect();
    [false, true].into_iter().find_map(|mirrored| {
        ROTATIONS.iter().find_map(|&rotation| {
            let t = Turn { rotation, mirrored };
            (offsets(kind, t) == want).then_some(t)
        })
    })
}

fn is_rail_name(net: &str) -> bool {
    matches!(
        net.to_ascii_uppercase().as_str(),
        "VCC" | "VDD" | "VBUS" | "V+" | "VBAT" | "VPLUS"
    )
}

/// One column of the drawing: up to a part in each row.
#[derive(Default, Clone, Copy)]
struct Column {
    top: Option<usize>,
    mid: Option<usize>,
    bot: Option<usize>,
}

/// Where a part ended up.
struct Placed {
    part: usize,
    at: Point,
    turn: Turn,
}

/// What is on a grid cell: wire runs and pins of one net.
#[derive(Clone)]
struct Own {
    net: usize,
    h: bool,
    v: bool,
    node: bool,
}

#[derive(Clone)]
struct Grid {
    occ: HashMap<Point, Vec<Own>>,
    blocked: HashSet<Point>,
    lo: Point,
    hi: Point,
}

impl Grid {
    fn mark(&mut self, p: Point, net: usize, h: bool, v: bool, node: bool) {
        let e = self.occ.entry(p).or_default();
        if let Some(o) = e.iter_mut().find(|o| o.net == net) {
            o.h |= h;
            o.v |= v;
            o.node |= node;
        } else {
            e.push(Own { net, h, v, node });
        }
    }

    /// Mark the straight run `a`..`b`; its two ends are nodes.
    fn mark_run(&mut self, a: Point, b: Point, net: usize) {
        let d = Point::new((b.x - a.x).signum(), (b.y - a.y).signum());
        let horizontal = d.y == 0;
        let mut p = a;
        loop {
            self.mark(p, net, horizontal, !horizontal, p == a || p == b);
            if p == b {
                break;
            }
            p = p + d;
        }
    }

    fn foreign(&self, p: Point, me: usize) -> bool {
        self.occ
            .get(&p)
            .is_some_and(|v| v.iter().any(|o| o.net != me))
    }

    fn inside(&self, p: Point) -> bool {
        p.x >= self.lo.x && p.x <= self.hi.x && p.y >= self.lo.y && p.y <= self.hi.y
    }
}

const DIRS: [Point; 4] = [
    Point::new(1, 0),
    Point::new(-1, 0),
    Point::new(0, 1),
    Point::new(0, -1),
];

/// The cheapest right-angled path from `from` to a cell of `tree`, as the
/// cells along it. It never enters a part, never ends or bends on another
/// net's wire, and crosses one only straight across.
fn route(
    g: &Grid,
    me: usize,
    tree: &HashSet<Point>,
    from: Point,
    work: &mut u64,
) -> Option<Vec<Point>> {
    type State = (Point, usize);
    const NONE: usize = 4;
    let mut best: HashMap<State, i32> = HashMap::new();
    let mut prev: HashMap<State, State> = HashMap::new();
    let mut heap = BinaryHeap::new();
    best.insert((from, NONE), 0);
    heap.push(Reverse((0, from.x, from.y, NONE)));
    while let Some(Reverse((cost, x, y, din))) = heap.pop() {
        *work += 1;
        let c = Point::new(x, y);
        let st = (c, din);
        if best.get(&st).is_some_and(|&b| b < cost) {
            continue;
        }
        let at_foreign = g.foreign(c, me);
        if c != from && tree.contains(&c) && !at_foreign {
            let mut path = vec![c];
            let mut cur = st;
            while let Some(&p) = prev.get(&cur) {
                path.push(p.0);
                cur = p;
            }
            path.reverse();
            return Some(path);
        }
        for (k, d) in DIRS.iter().enumerate() {
            if din != NONE && (k == din ^ 1 || (at_foreign && k != din)) {
                continue;
            }
            let n = c + *d;
            if !g.inside(n) || g.blocked.contains(&n) {
                continue;
            }
            let mut extra = 0;
            if let Some(owners) = g.occ.get(&n) {
                let others: Vec<&Own> = owners.iter().filter(|o| o.net != me).collect();
                if !others.is_empty() {
                    // Only straight across a single wire of one other net.
                    if others.len() != 1 || owners.len() != 1 || others[0].node {
                        continue;
                    }
                    let o = others[0];
                    let across = if d.y == 0 { o.v && !o.h } else { o.h && !o.v };
                    if !across {
                        continue;
                    }
                    extra = CROSS_COST;
                }
            }
            let turn = if din != NONE && k != din {
                TURN_COST
            } else {
                0
            };
            let nc = cost + 1 + extra + turn;
            let ns = (n, k);
            if best.get(&ns).is_none_or(|&b| nc < b) {
                best.insert(ns, nc);
                prev.insert(ns, st);
                heap.push(Reverse((nc, n.x, n.y, k)));
            }
        }
    }
    None
}

/// The straight runs of a path of adjacent cells.
fn runs(path: &[Point]) -> Vec<(Point, Point)> {
    let mut out = Vec::new();
    let mut start = path[0];
    for i in 1..path.len() {
        let straight = i + 1 < path.len()
            && (path[i].x - path[i - 1].x, path[i].y - path[i - 1].y)
                == (path[i + 1].x - path[i].x, path[i + 1].y - path[i].y);
        if !straight {
            out.push((start, path[i]));
            start = path[i];
        }
    }
    out
}

fn cells_of(a: Point, b: Point) -> Vec<Point> {
    let d = Point::new((b.x - a.x).signum(), (b.y - a.y).signum());
    let mut out = vec![a];
    let mut p = a;
    while p != b {
        p = p + d;
        out.push(p);
    }
    out
}

/// The cells a part's body fills, which wires must keep out of.
fn body_cells(pins: &[Point]) -> Vec<Point> {
    if pins.len() < 2 {
        return Vec::new();
    }
    let x0 = pins.iter().map(|p| p.x).min().unwrap_or(0);
    let x1 = pins.iter().map(|p| p.x).max().unwrap_or(0);
    let y0 = pins.iter().map(|p| p.y).min().unwrap_or(0);
    let y1 = pins.iter().map(|p| p.y).max().unwrap_or(0);
    let span = |lo: i32, hi: i32| {
        if hi > lo {
            lo + 1..=hi - 1
        } else {
            lo - 1..=lo + 1
        }
    };
    let mut out = Vec::new();
    for x in span(x0, x1) {
        for y in span(y0, y1) {
            out.push(Point::new(x, y));
        }
    }
    for (i, a) in pins.iter().enumerate() {
        for b in &pins[i + 1..] {
            if a.x == b.x {
                for y in a.y.min(b.y) + 1..a.y.max(b.y) {
                    out.push(Point::new(a.x, y));
                }
            }
            if a.y == b.y {
                for x in a.x.min(b.x) + 1..a.x.max(b.x) {
                    out.push(Point::new(x, a.y));
                }
            }
        }
    }
    out.retain(|c| !pins.contains(c));
    out
}

/// What the nets are: their names, the pins of each, and the row of the supply
/// rail a net is, if it is one.
struct Nets<'a> {
    names: &'a [String],
    terms: &'a [Vec<Point>],
    rail_y: &'a [Option<i32>],
}

/// Every net drawn: the grid with their wires on it, the wires, the wires of
/// each net, and a label for each supply rail.
struct Routed {
    grid: Grid,
    wires: Vec<(Point, Point)>,
    net_runs: Vec<Vec<(Point, Point)>>,
    labels: Vec<(String, Point)>,
}

/// Draw the nets one after another in `order`. The error is the net that could
/// not be reached, because earlier ones were in its way.
fn route_all(base: &Grid, nets: &Nets, order: &[usize], work: &mut u64) -> Result<Routed, usize> {
    let mut grid = base.clone();
    let mut wires = Vec::new();
    let mut labels = Vec::new();
    let mut net_runs: Vec<Vec<(Point, Point)>> = vec![Vec::new(); nets.terms.len()];
    for &id in order {
        let mut tree: HashSet<Point> = HashSet::new();
        let mut pending: Vec<Point> = nets.terms[id].clone();
        if let Some(y) = nets.rail_y[id] {
            let x0 = nets.terms[id].iter().map(|p| p.x).min().ok_or(id)? - 2;
            let x1 = nets.terms[id].iter().map(|p| p.x).max().ok_or(id)?;
            let (a, b) = (Point::new(x0, y), Point::new(x1, y));
            grid.mark_run(a, b, id);
            tree.extend(cells_of(a, b));
            wires.push((a, b));
            net_runs[id].push((a, b));
            labels.push((nets.names[id].clone(), a));
        } else {
            tree.insert(pending.remove(0));
        }
        while !pending.is_empty() {
            pending.retain(|p| !tree.contains(p));
            if pending.is_empty() {
                break;
            }
            let gap = |p: &Point| {
                tree.iter()
                    .map(|q| (p.x - q.x).abs() + (p.y - q.y).abs())
                    .min()
                    .unwrap_or(0)
            };
            pending.sort_by_key(gap);
            let (k, path) = pending
                .iter()
                .enumerate()
                .find_map(|(k, &p)| route(&grid, id, &tree, p, work).map(|path| (k, path)))
                .ok_or(id)?;
            pending.remove(k);
            for (a, b) in runs(&path) {
                grid.mark_run(a, b, id);
                tree.extend(cells_of(a, b));
                wires.push((a, b));
                net_runs[id].push((a, b));
            }
        }
    }
    Ok(Routed {
        grid,
        wires,
        net_runs,
        labels,
    })
}

/// Whether a horizontal wire and a vertical one cross square-on, away from
/// both their ends.
fn cross(h: (Point, Point), v: (Point, Point)) -> bool {
    let between = |x: i32, a: i32, b: i32| x > a.min(b) && x < a.max(b);
    h.0.y == h.1.y
        && h.0.x != h.1.x
        && v.0.x == v.1.x
        && v.0.y != v.1.y
        && between(v.0.x, h.0.x, h.1.x)
        && between(h.0.y, v.0.y, v.1.y)
}

/// For each net, how many crossings its wires are in.
fn crossings_by_net(net_runs: &[Vec<(Point, Point)>]) -> Vec<usize> {
    let mut count = vec![0; net_runs.len()];
    for (i, mine) in net_runs.iter().enumerate() {
        for (j, theirs) in net_runs.iter().enumerate().skip(i + 1) {
            for &m in mine {
                for &t in theirs {
                    if cross(m, t) || cross(t, m) {
                        count[i] += 1;
                        count[j] += 1;
                    }
                }
            }
        }
    }
    count
}

/// How good a drawing of the nets is, smaller being better: the crossings,
/// then the length of wire.
fn score(r: &Routed) -> (usize, i32) {
    (
        crossings_by_net(&r.net_runs).iter().sum::<usize>() / 2,
        r.wires
            .iter()
            .map(|(a, b)| (a.x - b.x).abs() + (a.y - b.y).abs())
            .sum(),
    )
}

/// The most times the order of the nets is changed to get every net drawn.
const MOST_RETRIES: usize = 12;
/// The most orders tried, once every net is drawn, to get fewer crossings.
const MOST_TRIES: usize = 40;
/// The most search steps spent on those tries, whatever their number: a big
/// circuit costs more for each, and is not worth waiting for. About a second
/// in a debug build, a tenth of that in a release one.
const MOST_WORK: u64 = 2_500_000;
/// The same three limits for a quick try at another order of the columns.
const QUICK_RETRIES: usize = 3;
const QUICK_TRIES: usize = 6;
const QUICK_WORK: u64 = 200_000;

/// Draw the nets, starting from `order` (rails first). A net that cannot be
/// reached is drawn first on the next try, so that what boxed it in is drawn
/// around it. Once every net is drawn, each net that is in crossings is tried
/// first and then last, and the order kept whenever that leaves fewer
/// crossings or, with as many, less wire. `None` if some net cannot be drawn.
fn route_best(base: &Grid, nets: &Nets, mut order: Vec<usize>, quick: bool) -> Option<Routed> {
    let (retries, most_tries, most_work) = if quick {
        (QUICK_RETRIES, QUICK_TRIES, QUICK_WORK)
    } else {
        (MOST_RETRIES, MOST_TRIES, MOST_WORK)
    };
    // Where the nets that are not rails start in the order.
    let first = order
        .iter()
        .take_while(|&&id| nets.rail_y[id].is_some())
        .count();
    let mut work = 0u64;
    let moved = |order: &[usize], id: usize, to_front: bool| {
        let mut o: Vec<usize> = order.iter().copied().filter(|&x| x != id).collect();
        o.insert(if to_front { first } else { o.len() }, id);
        o
    };
    let mut best = None;
    for _ in 0..=retries {
        match route_all(base, nets, &order, &mut work) {
            Ok(r) => {
                best = Some(r);
                break;
            }
            Err(stuck) => {
                if order[first] == stuck {
                    return None;
                }
                order = moved(&order, stuck, true);
            }
        }
    }
    let mut best = best?;
    let mut best_score = score(&best);
    let mut tries = 0;
    'improve: while best_score.0 > 0 {
        let crossed = crossings_by_net(&best.net_runs);
        let mut candidates: Vec<usize> = (0..crossed.len())
            .filter(|&id| crossed[id] > 0 && nets.rail_y[id].is_none())
            .collect();
        candidates.sort_by_key(|&id| (Reverse(crossed[id]), id));
        for id in candidates {
            for to_front in [true, false] {
                if tries == most_tries || work >= most_work {
                    break 'improve;
                }
                tries += 1;
                let other = moved(&order, id, to_front);
                if other == order {
                    continue;
                }
                if let Ok(r) = route_all(base, nets, &other, &mut work) {
                    let sc = score(&r);
                    if sc < best_score {
                        (best, best_score, order) = (r, sc, other);
                        continue 'improve;
                    }
                }
            }
        }
        break;
    }
    Some(best)
}

/// The cells the box of a part with one pin fills, round its middle at `at`.
fn one_pin_cells(pins: &[Point], at: Point) -> Vec<Point> {
    if pins.len() != 1 {
        return Vec::new();
    }
    (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dy| Point::new(at.x + dx, at.y + dy)))
        .filter(|c| *c != pins[0])
        .collect()
}

/// The most parts of a circuit that is drawn both ways, to keep the neater.
const BOTH_WAYS: usize = 40;

/// The most parts of a circuit whose columns are tried in another order.
const SWAP_MOST: usize = 24;
/// How many times all the neighbouring columns are tried.
const SWAP_PASSES: usize = 3;

/// The most parts an imported circuit is drawn with wires: more make a strip
/// too wide to follow, and take long to route.
pub const MOST_WIRED: usize = 150;

/// Draw the parts of an imported circuit: with wires if there are few enough
/// and the drawing joins exactly what they say, and otherwise joined by net
/// labels. Returns the drawing and whether it is the wired one.
pub fn draw(parts: &[Part], models: ModelLibrary) -> (Schematic, bool) {
    if parts.len() <= MOST_WIRED
        && let Some(s) = tidy(parts, models.clone())
        && joins_as(&s, parts)
    {
        return (s, true);
    }
    (layout(parts, models), false)
}

/// Whether `s` has every one of `parts`, with two pins on one net exactly when
/// the parts put them there, and each net under its name.
fn joins_as(s: &Schematic, parts: &[Part]) -> bool {
    joins_as_named(s, parts, true)
}

/// [`joins_as`], without insisting on the names of the nets when `by_name` is
/// false.
fn joins_as_named(s: &Schematic, parts: &[Part], by_name: bool) -> bool {
    let netlist = build_netlist(s);
    // How many pins are on each node: a pin left alone must be the only one.
    let mut pins_on: HashMap<usize, usize> = HashMap::new();
    for node in netlist.elements.iter().flat_map(|e| &e.nodes) {
        *pins_on.entry(node.0).or_default() += 1;
    }
    // The node each net came to, and the net each node stands for.
    let mut node_of = HashMap::new();
    let mut net_of = HashMap::new();
    parts.iter().all(|part| {
        let mut named = netlist
            .elements
            .iter()
            .filter(|e| e.designator == part.designator);
        let (Some(element), None) = (named.next(), named.next()) else {
            return false;
        };
        element.nodes.len() == part.nets.len()
            && part.nets.iter().zip(&element.nodes).all(|(net, &node)| {
                if net == UNJOINED {
                    return node.0 != 0 && pins_on.get(&node.0) == Some(&1);
                }
                let net = if is_ground(net) { "0" } else { net.as_str() };
                let named_so = if net == "0" {
                    node.0 == 0
                } else {
                    !by_name || netlist.nodes[node.0].name == net
                };
                named_so
                    && *node_of.entry(net).or_insert(node) == node
                    && *net_of.entry(node).or_insert(net) == net
            })
    })
}

/// Draw `parts` with wires, or `None` if they cannot be laid out that way.
pub fn tidy(parts: &[Part], models: ModelLibrary) -> Option<Schematic> {
    tidy_with(parts, models, Flow::default())
}

/// [`tidy`], with the signal running the way `flow` says.
pub fn tidy_with(parts: &[Part], models: ModelLibrary, flow: Flow) -> Option<Schematic> {
    tidy_with_buses(parts, models, flow, &HashSet::new())
}

/// [`tidy_with`], drawing the nets named in `bus` along buses. Each must join
/// one part of a single pin (a switch, a light) to one pin of a chip, and the
/// ones that meet one side of a chip share a bus there, which has a tap of
/// the net's name at each end of its wire.
pub fn tidy_with_buses(
    parts: &[Part],
    models: ModelLibrary,
    flow: Flow,
    bus: &HashSet<String>,
) -> Option<Schematic> {
    // Parts are met either side by side or along a chain, and neither is the
    // better order for every circuit: draw a small one both ways and keep the
    // neater. Side by side can leave long wires that are slow to route, so a big
    // circuit is only drawn along its chains.
    let mut best: Option<((usize, i32), Schematic, bool, usize)> = None;
    let both = parts.len() <= BOTH_WAYS;
    let score_of = |s: &Schematic| {
        let length: i32 = s
            .wires
            .iter()
            .map(|w| (w.a.x - w.b.x).abs() + (w.a.y - w.b.y).abs())
            .sum();
        (wire_crossings(s), length)
    };
    for depth_first in [true, false] {
        if !both && !depth_first {
            continue;
        }
        let Some((s, columns)) =
            tidy_once(parts, models.clone(), flow, bus, depth_first, None, false)
        else {
            continue;
        };
        let score = score_of(&s);
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, s, depth_first, columns));
        }
    }
    let (mut score, mut s, depth_first, columns) = best?;
    // Where wires still cross, try changing places of neighbouring columns,
    // and keep a change that leaves fewer crossings. Small circuits only: each
    // try draws the whole circuit again.
    if parts.len() <= SWAP_MOST && score.0 > 0 {
        for _ in 0..SWAP_PASSES {
            let mut improved = false;
            for k in 0..columns.saturating_sub(1) {
                if score.0 == 0 {
                    break;
                }
                let quick = tidy_once(parts, models.clone(), flow, bus, depth_first, Some(k), true);
                let Some((q, _)) = quick else { continue };
                if score_of(&q).0 >= score.0 {
                    continue;
                }
                // Promising: draw it again with all the effort.
                let full = tidy_once(
                    parts,
                    models.clone(),
                    flow,
                    bus,
                    depth_first,
                    Some(k),
                    false,
                );
                let Some((f, _)) = full else { continue };
                let tried = score_of(&f);
                if tried.0 < score.0 {
                    (score, s, improved) = (tried, f, true);
                }
            }
            if !improved {
                break;
            }
        }
    }
    Some(s)
}

/// One way of drawing `parts`: see [`tidy_with_buses`].
fn tidy_once(
    parts: &[Part],
    models: ModelLibrary,
    flow: Flow,
    bus: &HashSet<String>,
    depth_first: bool,
    swap: Option<usize>,
    quick: bool,
) -> Option<(Schematic, usize)> {
    if parts.is_empty() {
        return None;
    }
    let n = parts.len();

    // ---- what each net is ----
    let mut rails: Vec<String> = Vec::new();
    for p in parts {
        if matches!(p.kind, ComponentKind::VoltageSource { .. })
            && p.nets.len() == 2
            && !is_ground(&p.nets[0])
            && is_ground(&p.nets[1])
            && !rails.contains(&p.nets[0])
        {
            rails.push(p.nets[0].clone());
        }
        for net in &p.nets {
            if is_rail_name(net) && !rails.contains(net) {
                rails.push(net.clone());
            }
        }
    }
    let rail = |net: &str| rails.iter().any(|r| r == net);
    // A pin left alone is on no net at all.
    let signal = |net: &str| !is_ground(net) && !rail(net) && net != UNJOINED;

    // ---- what each part is, and how it is turned ----
    let mut class = Vec::with_capacity(n);
    let mut turn = Vec::with_capacity(n);
    for p in parts {
        let (c, t) = match (p.kind.pins().len(), &p.kind) {
            (2, kind) => {
                let (a, b) = (p.nets[0].as_str(), p.nets[1].as_str());
                if a == b && a != UNJOINED {
                    return None;
                }
                let (c, top) = if (rail(a) && is_ground(b)) || (is_ground(a) && rail(b)) {
                    (Class::Source, Some(usize::from(!rail(a))))
                } else if (rail(a) && signal(b)) || (signal(a) && rail(b)) {
                    (Class::Top, Some(usize::from(!rail(a))))
                } else if (is_ground(a) && signal(b)) || (signal(a) && is_ground(b)) {
                    (Class::Bottom, Some(usize::from(is_ground(a))))
                } else {
                    (Class::Across, None)
                };
                let t = match top {
                    Some(top) => vertical_with_top(kind, top)?,
                    None => horizontal(kind)?,
                };
                (c, t)
            }
            (3, ComponentKind::Bjt { .. } | ComponentKind::Mosfet { .. }) => {
                // With its emitter on the supply (a PNP), flip it over.
                let t = if rail(&p.nets[2]) {
                    Turn {
                        rotation: Rotation::R180,
                        mirrored: true,
                    }
                } else {
                    Turn::NONE
                };
                (Class::Active, t)
            }
            _ => (Class::Other, Turn::NONE),
        };
        class.push(c);
        turn.push(t);
    }
    // ---- leaves: a part of one pin, or of two with one of them, on a net that joins it
    // to one pin of a chip ----
    // (chip, pin of the chip, on its left, pin of the part that faces the chip) for each.
    let mut leaf: Vec<Option<(usize, usize, bool, usize)>> = vec![None; n];
    for j in 0..n {
        let pins = parts[j].kind.pins().len();
        if !(1..=2).contains(&pins) {
            continue;
        }
        let mut found: Option<(usize, usize, usize)> = None;
        let mut several = false;
        for f in 0..pins {
            if !signal(&parts[j].nets[f]) {
                continue;
            }
            let mut ends = Vec::new();
            for (i, part) in parts.iter().enumerate() {
                for (k, net) in part.nets.iter().enumerate() {
                    if *net == parts[j].nets[f] {
                        ends.push((i, k));
                    }
                }
            }
            if let [a, b] = ends[..] {
                let (i, k) = if a.0 == j { b } else { a };
                if i != j && parts[i].kind.pins().len() > BIG_CHIP {
                    several |= found.is_some();
                    found = Some((i, k, f));
                }
            }
        }
        let (Some((i, k, f)), false) = (found, several) else {
            continue;
        };
        let left = offsets(&parts[i].kind, turn[i])[k].x < 0;
        // Turned so that its pin faces the chip, and the other (if any) away.
        let facing = ROTATIONS.iter().find_map(|&rotation| {
            let t = Turn {
                rotation,
                mirrored: false,
            };
            let o = offsets(&parts[j].kind, t);
            let faces = o[f].y == 0 && (o[f].x > 0) == left && o[f].x != 0;
            let away = pins == 1 || (o[1 - f].y == 0 && (o[1 - f].x > 0) != left);
            (faces && away).then_some(t)
        });
        if pins == 1 || facing.is_some() {
            leaf[j] = Some((i, k, left, f));
            turn[j] = facing.unwrap_or(Turn::NONE);
        }
    }
    let leaves_of = |chip: usize, left: bool| -> Vec<usize> {
        let mut v: Vec<usize> = (0..n)
            .filter(|&j| leaf[j].is_some_and(|(c, _, l, _)| c == chip && l == left))
            .collect();
        v.sort_by_key(|&j| {
            let (c, k, _, _) = leaf[j].unwrap_or((chip, 0, left, 0));
            (offsets(&parts[c].kind, turn[c])[k].y, j)
        });
        v
    };
    let pin_offsets: Vec<Vec<Point>> = (0..n).map(|i| offsets(&parts[i].kind, turn[i])).collect();

    // ---- the order the parts are met along the signal ----
    let mut by_net: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, p) in parts.iter().enumerate() {
        for net in p.nets.iter().filter(|x| signal(x)) {
            by_net.entry(net).or_default().push(i);
        }
    }
    let input = (0..n).find(|&i| {
        matches!(class[i], Class::Across | Class::Active | Class::Other)
            && parts[i]
                .nets
                .iter()
                .any(|net| signal(net) && by_net[net.as_str()].len() == 1)
    });
    let mut order = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    let mut found_from: Vec<Option<usize>> = vec![None; n];
    for root in input.into_iter().chain(0..n) {
        if std::mem::replace(&mut seen[root], true) {
            continue;
        }
        let mut queue = VecDeque::from([root]);
        while let Some(i) = if depth_first {
            queue.pop_back()
        } else {
            queue.pop_front()
        } {
            order.push(i);
            let mut fresh = Vec::new();
            for net in parts[i].nets.iter().filter(|x| signal(x)) {
                for &j in &by_net[net.as_str()] {
                    if !std::mem::replace(&mut seen[j], true) {
                        found_from[j] = Some(i);
                        fresh.push(j);
                    }
                }
            }
            // The ones with the fewest nets of their own are taken first: a
            // resistor's capacitor to ground goes beside it, and the chain goes on.
            let nets_of = |j: usize| parts[j].nets.iter().filter(|x| signal(x)).count();
            fresh.sort_by_key(|&j| Reverse(nets_of(j)));
            queue.extend(fresh);
        }
    }
    // A chip takes its signal in on the left and gives it out on the right, so
    // what is joined to a pin on the right of one goes to the right of it: parts
    // are put in the order that makes that so where it can be, and a part with
    // no say of its own goes beside the one it was found from.
    let mut ends: HashMap<&str, Vec<(usize, i32)>> = HashMap::new();
    for (i, p) in parts.iter().enumerate() {
        if class[i] == Class::Other {
            for (k, net) in p.nets.iter().enumerate().filter(|(_, x)| signal(x)) {
                ends.entry(net)
                    .or_default()
                    .push((i, pin_offsets[i][k].x.signum()));
            }
        }
    }
    let mut before: Vec<(usize, usize)> = Vec::new();
    for pins in ends.values() {
        for &(a, side_a) in pins {
            for &(b, side_b) in pins {
                if a != b && side_a > 0 && side_b < 0 {
                    before.push((a, b));
                }
            }
        }
    }
    if !before.is_empty() {
        let mut rank = vec![0usize; n];
        for _ in 0..n {
            for &(a, b) in &before {
                rank[b] = rank[b].max((rank[a] + 1).min(n));
            }
        }
        let mut says = vec![false; n];
        for &(a, b) in &before {
            says[a] = true;
            says[b] = true;
        }
        let key = |mut i: usize| {
            while !says[i] {
                match found_from[i] {
                    Some(from) => i = from,
                    None => return 0,
                }
            }
            rank[i]
        };
        order.sort_by_key(|&i| key(i));
    }

    // ---- columns ----
    let mut used: Vec<bool> = leaf.iter().map(Option::is_some).collect();
    let mut columns: Vec<Column> = Vec::new();
    for i in 0..n {
        if class[i] == Class::Source {
            used[i] = true;
            columns.push(Column {
                mid: Some(i),
                ..Column::default()
            });
        }
    }
    let partner = |used: &[bool], want: Class, net: &str| -> Option<usize> {
        (0..n).find(|&j| !used[j] && class[j] == want && parts[j].nets.iter().any(|x| x == net))
    };
    // Transistors first: the part on the collector goes above, on the emitter below.
    let mut active_columns: HashMap<usize, Column> = HashMap::new();
    for &i in &order {
        if class[i] != Class::Active || used[i] {
            continue;
        }
        used[i] = true;
        let flipped = rail(&parts[i].nets[2]);
        let (above, below) = if flipped {
            (None, Some(parts[i].nets[0].as_str()))
        } else {
            (
                Some(parts[i].nets[0].as_str()),
                Some(parts[i].nets[2].as_str()),
            )
        };
        let mut col = Column {
            mid: Some(i),
            ..Column::default()
        };
        if let Some(net) = above.filter(|x| signal(x)) {
            col.top = partner(&used, Class::Top, net);
            if let Some(j) = col.top {
                used[j] = true;
            }
        }
        if let Some(net) = below.filter(|x| signal(x)) {
            col.bot = partner(&used, Class::Bottom, net);
            if let Some(j) = col.bot {
                used[j] = true;
            }
        }
        active_columns.insert(i, col);
    }
    for &i in &order {
        if let Some(col) = active_columns.remove(&i) {
            columns.push(col);
            continue;
        }
        if used[i] {
            continue;
        }
        used[i] = true;
        match class[i] {
            Class::Top | Class::Bottom => {
                let (mine, other) = if class[i] == Class::Top {
                    (Class::Top, Class::Bottom)
                } else {
                    (Class::Bottom, Class::Top)
                };
                let mate = parts[i]
                    .nets
                    .iter()
                    .filter(|x| signal(x))
                    .find_map(|net| partner(&used, other, net));
                let mut col = Column::default();
                for (slot, k) in [(mine, Some(i)), (other, mate)] {
                    if slot == Class::Top {
                        col.top = k;
                    } else {
                        col.bot = k;
                    }
                }
                if let Some(j) = mate {
                    used[j] = true;
                }
                columns.push(col);
            }
            _ => columns.push(Column {
                mid: Some(i),
                ..Column::default()
            }),
        }
    }

    // A trial: two neighbouring columns change places.
    let column_count = columns.len();
    if let Some(k) = swap.filter(|&k| k + 1 < columns.len()) {
        columns.swap(k, k + 1);
    }

    // ---- positions ----
    let anchor = |i: usize| {
        if class[i] == Class::Active {
            pin_offsets[i][0].x
        } else {
            0
        }
    };
    let mut placed: Vec<Placed> = Vec::new();
    let mut spine = 0;
    let mut right_prev: Option<i32> = None;
    let mut prev_members: Vec<usize> = Vec::new();
    for col in &columns {
        let members: Vec<(usize, i32)> = [(col.top, TOP_Y), (col.mid, MID_Y), (col.bot, BOT_Y)]
            .into_iter()
            .filter_map(|(k, y)| k.map(|i| (i, y)))
            .collect();
        let mut left = 2;
        let mut right = 2;
        for &(i, _) in &members {
            for o in &pin_offsets[i] {
                left = left.max(anchor(i) - o.x);
                right = right.max(o.x - anchor(i));
            }
        }
        // Room beside a chip for the leaves hanging from it, and the wires to them.
        let room = |list: Vec<usize>| {
            let wide = list.iter().any(|&j| parts[j].kind.pins().len() == 2);
            match list.len() {
                0 => 0,
                count => LEAF_WIDTH + count as i32 + 2 + if wide { LEAF_EXTRA } else { 0 },
            }
        };
        for &(i, _) in &members {
            left += room(leaves_of(i, true));
            right += room(leaves_of(i, false));
        }
        // The more nets run between this column and the last, the more room their
        // wires need to turn in.
        let shared = prev_members.iter().fold(0, |count, &a| {
            count
                + parts[a]
                    .nets
                    .iter()
                    .filter(|net| signal(net))
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .filter(|net| {
                        members
                            .iter()
                            .any(|&(b, _)| a != b && parts[b].nets.contains(net))
                    })
                    .count()
        }) as i32;
        spine = match right_prev {
            None => left,
            Some(r) => spine + r + GAP.max(shared + 3) + left,
        };
        right_prev = Some(right);
        prev_members = members.iter().map(|&(i, _)| i).collect();
        for &(i, y) in &members {
            let at = Point::new(spine - anchor(i), y);
            placed.push(Placed {
                part: i,
                at,
                turn: turn[i],
            });
            for on_left in [true, false] {
                let list = leaves_of(i, on_left);
                if list.is_empty() {
                    continue;
                }
                // Each opposite its pin of the chip, kept apart, and the whole
                // column slid back so that the wires lean as little as can be.
                let want: Vec<i32> = list
                    .iter()
                    .map(|&j| at.y + pin_offsets[i][leaf[j].map_or(0, |l| l.1)].y)
                    .collect();
                let mut ys: Vec<i32> = Vec::new();
                for &w in &want {
                    ys.push(ys.last().map_or(w, |&prev| w.max(prev + LEAF_PITCH)));
                }
                let lean: i32 = ys.iter().zip(&want).map(|(a, b)| a - b).sum();
                let slide = lean / ys.len() as i32;
                let edge = if on_left {
                    pin_offsets[i].iter().map(|o| o.x).min()
                } else {
                    pin_offsets[i].iter().map(|o| o.x).max()
                }
                .unwrap_or(0);
                let gap = list.len() as i32 + 1;
                let pin_x = at.x + edge + if on_left { -gap } else { gap };
                for (&j, y) in list.iter().zip(ys) {
                    placed.push(Placed {
                        part: j,
                        at: Point::new(
                            pin_x - pin_offsets[j][leaf[j].map_or(0, |l| l.3)].x,
                            y - slide,
                        ),
                        turn: turn[j],
                    });
                }
            }
        }
    }

    // ---- terminals, ground symbols, rails ----
    let mut net_ids: HashMap<String, usize> = HashMap::new();
    let mut net_names: Vec<String> = Vec::new();
    let mut terms: Vec<Vec<Point>> = Vec::new();
    // (pin, direction away from the part) for every ground pin.
    let mut grounds: Vec<(Point, Point)> = Vec::new();
    for pl in &placed {
        let p = &parts[pl.part];
        for (k, net) in p.nets.iter().enumerate() {
            if net == UNJOINED {
                continue;
            }
            let off = pin_offsets[pl.part][k];
            let at = pl.at + off;
            if is_ground(net) {
                grounds.push((at, outward(off)));
                continue;
            }
            let id = *net_ids.entry(net.clone()).or_insert_with(|| {
                net_names.push(net.clone());
                terms.push(Vec::new());
                net_names.len() - 1
            });
            if !terms[id].contains(&at) {
                terms[id].push(at);
            }
        }
    }
    let signal_nets = net_names.len();

    let all_pins: Vec<Point> = terms
        .iter()
        .flatten()
        .copied()
        .chain(grounds.iter().map(|g| g.0))
        .collect();
    let rail_row = |net: &str| {
        let k = rails.iter().position(|r| r == net).unwrap_or(0) as i32;
        RAIL_Y - k * RAIL_STEP
    };
    let top_y = rails.len() as i32 * RAIL_STEP;
    let mut grid = Grid {
        occ: HashMap::new(),
        blocked: HashSet::new(),
        lo: Point::new(all_pins.iter().map(|p| p.x).min()? - 8, RAIL_Y - top_y - 4),
        hi: Point::new(
            all_pins.iter().map(|p| p.x).max()? + 8,
            all_pins.iter().map(|p| p.y).max()? + 8,
        ),
    };
    for pl in &placed {
        let pins: Vec<Point> = pin_offsets[pl.part].iter().map(|o| pl.at + *o).collect();
        grid.blocked.extend(body_cells(&pins));
        grid.blocked.extend(one_pin_cells(&pins, pl.at));
    }
    for (id, pins) in terms.iter().enumerate() {
        for &p in pins {
            grid.mark(p, id, false, false, true);
        }
    }
    // Each ground pin: a stub and a ground symbol, which no wire may touch.
    let mut stubs: Vec<(Point, Point, Point)> = Vec::new();
    for (k, &(at, dir)) in grounds.iter().enumerate() {
        let id = signal_nets + k;
        let end = Point::new(at.x + dir.x * STUB, at.y + dir.y * STUB);
        grid.mark_run(at, end, id);
        let side = Point::new(dir.y.abs(), dir.x.abs());
        for a in 1..=2 {
            for s in -1..=1 {
                grid.blocked.insert(Point::new(
                    end.x + dir.x * a + side.x * s,
                    end.y + dir.y * a + side.y * s,
                ));
            }
        }
        stubs.push((at, end, dir));
    }

    // ---- buses: the nets to run along one, each a wire from its switch or light
    // to a tap of its name, and another from its chip pin to a tap ----
    let mut bus_net = vec![false; signal_nets];
    let mut bus_wires: Vec<(Point, Point)> = Vec::new();
    let mut bus_labels: Vec<(String, Point)> = Vec::new();
    let mut buses: Vec<(Point, Point)> = Vec::new();
    {
        let at_of = |part: usize| placed.iter().find(|pl| pl.part == part).map(|pl| pl.at);
        // A net, the pin of its switch or light, and the pin of its chip.
        type Wired = (usize, Point, Point);
        let mut lanes: HashMap<(usize, bool), Vec<Wired>> = HashMap::new();
        for name in bus {
            let Some(id) = net_names.iter().position(|n| n == name) else {
                continue;
            };
            // Only a switch or a light to a chip pin goes along a bus: any other
            // net of a bus is drawn as a plain wire.
            if terms[id].len() != 2 {
                continue;
            }
            let Some(j) = (0..n).find(|&j| {
                leaf[j].is_some() && parts[j].kind.pins().len() == 1 && parts[j].nets[0] == *name
            }) else {
                continue;
            };
            let Some((chip, k, left, _)) = leaf[j] else {
                continue;
            };
            let leaf_pin = at_of(j)? + pin_offsets[j][0];
            let chip_pin = at_of(chip)? + pin_offsets[chip][k];
            bus_net[id] = true;
            lanes
                .entry((chip, left))
                .or_default()
                .push((id, leaf_pin, chip_pin));
        }
        let mut lane_list: Vec<_> = lanes.into_iter().collect();
        lane_list.sort_by_key(|((chip, left), _)| (*chip, *left));
        for (lane, ((_, left), members)) in lane_list.into_iter().enumerate() {
            let x = members[0].1.x + if left { 1 } else { -1 };
            let (mut top, mut bottom) = (i32::MAX, i32::MIN);
            for &(id, leaf_pin, chip_pin) in &members {
                for pin in [leaf_pin, chip_pin] {
                    let tap = Point::new(x, pin.y);
                    grid.mark_run(pin, tap, id);
                    bus_wires.push((pin, tap));
                    bus_labels.push((net_names[id].clone(), tap));
                    top = top.min(pin.y);
                    bottom = bottom.max(pin.y);
                }
            }
            let (a, b) = (Point::new(x, top), Point::new(x, bottom));
            grid.mark_run(a, b, signal_nets + grounds.len() + lane);
            buses.push((a, b));
        }
    }

    // ---- wires ----
    let rail_y: Vec<Option<i32>> = net_names
        .iter()
        .map(|name| rail(name).then(|| rail_row(name)))
        .collect();
    let extent = |id: usize| {
        let t = &terms[id];
        let w = t.iter().map(|p| p.x).max().unwrap_or(0) - t.iter().map(|p| p.x).min().unwrap_or(0);
        let h = t.iter().map(|p| p.y).max().unwrap_or(0) - t.iter().map(|p| p.y).min().unwrap_or(0);
        w + h
    };
    let mut first_order: Vec<usize> = (0..signal_nets).filter(|&id| !bus_net[id]).collect();
    first_order.sort_by_key(|&id| (rail_y[id].is_none(), extent(id), id));
    let nets = Nets {
        names: &net_names,
        terms: &terms,
        rail_y: &rail_y,
    };
    let Routed {
        grid,
        wires,
        net_runs,
        labels,
    } = route_best(&grid, &nets, first_order, quick)?;
    let (mut wires, mut labels) = (wires, labels);
    wires.extend(bus_wires);
    labels.extend(bus_labels);
    // No part may sit on another, and no wire may run through one.
    let bodies: Vec<HashSet<Point>> = placed
        .iter()
        .map(|pl| {
            let pins: Vec<Point> = pin_offsets[pl.part].iter().map(|o| pl.at + *o).collect();
            let mut cells: HashSet<Point> = body_cells(&pins).into_iter().collect();
            cells.extend(one_pin_cells(&pins, pl.at));
            cells.extend(pins);
            cells
        })
        .collect();
    let mut covered: HashSet<Point> = HashSet::new();
    if !bodies.iter().flatten().all(|c| covered.insert(*c)) {
        return None;
    }
    if wires
        .iter()
        .flat_map(|&(a, b)| cells_of(a, b))
        .any(|c| grid.blocked.contains(&c))
    {
        return None;
    }
    let mut grid = grid;

    // ---- a label on every net, so it keeps its name ----
    for id in 0..signal_nets {
        let name = &net_names[id];
        if rail(name) || bus_net[id] {
            continue;
        }
        let first = terms[id][0];
        if terms[id].len() == 1 {
            // A lone pin: a short stub out of the part, ending in the label.
            let part = placed
                .iter()
                .find(|pl| pin_offsets[pl.part].iter().any(|o| pl.at + *o == first));
            let dir = part
                .map(|pl| outward(first - pl.at))
                .unwrap_or(Point::new(1, 0));
            let mid = Point::new(first.x + dir.x, first.y + dir.y);
            let end = Point::new(first.x + dir.x * STUB, first.y + dir.y * STUB);
            let free = |p: Point| {
                grid.inside(p) && !grid.blocked.contains(&p) && !grid.occ.contains_key(&p)
            };
            if free(mid) && free(end) {
                grid.mark_run(first, end, id);
                wires.push((first, end));
                labels.push((name.clone(), end));
            } else {
                labels.push((name.clone(), first));
            }
            continue;
        }
        // Otherwise on the middle of the longest wire, if nothing else is there.
        let mut runs_here = net_runs[id].clone();
        runs_here.sort_by_key(|&(a, b)| Reverse((a.x - b.x).abs() + (a.y - b.y).abs()));
        let spot = runs_here.iter().find_map(|&(a, b)| {
            let cells = cells_of(a, b);
            let mid = cells[cells.len() / 2];
            let alone = grid
                .occ
                .get(&mid)
                .is_some_and(|v| v.len() == 1 && v[0].net == id && !v[0].node);
            alone.then_some(mid)
        });
        labels.push((name.clone(), spot.unwrap_or(first)));
    }

    // ---- turned over its diagonal, if the signal is to run downwards ----
    if flow == Flow::TopToBottom {
        let t = |p: Point| Point::new(p.y, p.x);
        for pl in &mut placed {
            pl.at = t(pl.at);
            pl.turn = transposed(&parts[pl.part].kind, pl.turn)?;
        }
        for w in &mut wires {
            *w = (t(w.0), t(w.1));
        }
        for l in &mut labels {
            l.1 = t(l.1);
        }
        for st in &mut stubs {
            *st = (t(st.0), t(st.1), t(st.2));
        }
        for b in &mut buses {
            *b = (t(b.0), t(b.1));
        }
    }

    // ---- build the drawing, moved so it starts at the origin ----
    let mut points: Vec<Point> = placed.iter().map(|pl| pl.at).collect();
    points.extend(wires.iter().flat_map(|w| [w.0, w.1]));
    points.extend(labels.iter().map(|l| l.1));
    points.extend(stubs.iter().flat_map(|s| [s.0, s.1]));
    points.extend(buses.iter().flat_map(|b| [b.0, b.1]));
    let (min_x, min_y) = (
        points.iter().map(|p| p.x).min()?,
        points.iter().map(|p| p.y).min()?,
    );
    let shift = |p: Point| Point::new(p.x - min_x, p.y - min_y);

    let mut s = Schematic::new();
    s.models = models;
    for pl in &placed {
        let p = &parts[pl.part];
        let id = s.add_component_named(p.kind.clone(), p.designator.clone(), shift(pl.at));
        let c = s.component_mut(id)?;
        c.rotation = pl.turn.rotation;
        c.mirrored = pl.turn.mirrored;
    }
    for &(a, b) in &wires {
        s.add_wire(shift(a), shift(b));
    }
    for &(at, end, dir) in &stubs {
        s.add_wire(shift(at), shift(end));
        let g = s.add_component(ComponentKind::Ground, shift(end));
        s.component_mut(g)?.rotation = ground_rotation(dir);
    }
    for &(a, b) in &buses {
        s.add_bus(shift(a), shift(b));
    }
    for (name, at) in &labels {
        s.add_label(name.clone(), shift(*at));
    }
    Some((s, column_count))
}

/// How many times one wire of `s` crosses another square-on, away from both
/// their ends. [`tidy`] never makes a wire end on another net's wire, so these
/// are the crossings a reader has to follow past, not joins.
pub fn wire_crossings(s: &Schematic) -> usize {
    let ends = |w: &dunbrec_core::Wire| (w.a, w.b);
    let mut n = 0;
    for h in &s.wires {
        for v in &s.wires {
            n += usize::from(cross(ends(h), ends(v)));
        }
    }
    n
}

/// Redraw a whole circuit the way [`tidy`] draws a new one: the parts keep
/// their designators, values and settings, but are moved and turned, and every
/// wire, junction, ground symbol and label is drawn again. Nets keep the names
/// that were put on them; the others get none. The circuit's models, firmware
/// and speed stay as they were. The reason is the error when the circuit
/// cannot be redrawn, or when the redrawing would not join what the original
/// does; the circuit is then left as it was.
///
/// # Errors
///
/// The reason, as text, when the circuit cannot be redrawn.
pub fn tidy_schematic(s: &Schematic) -> Result<Schematic, String> {
    tidy_schematic_with(s, Options::default())
}

/// [`tidy_schematic`], with the signal running and the nets labelled as
/// `options` say.
///
/// # Errors
///
/// The reason, as text, when the circuit cannot be redrawn.
pub fn tidy_schematic_with(s: &Schematic, options: Options) -> Result<Schematic, String> {
    if s.components.len() > MOST_WIRED * 4 {
        return Err("it is too big".into());
    }
    let netlist = build_netlist(s);
    let drawn = |c: &&dunbrec_core::Component| {
        !matches!(c.kind, ComponentKind::Ground | ComponentKind::Junction)
    };
    let mut parts = Vec::new();
    for c in s.components.iter().filter(drawn) {
        let mut found = netlist.elements.iter().filter(|e| e.component == c.id);
        let (Some(e), None) = (found.next(), found.next()) else {
            return Err(format!("{} cannot be drawn on its own", c.designator));
        };
        if c.designator.is_empty() || parts.iter().any(|p: &Part| p.designator == c.designator) {
            return Err("its parts do not all have their own designators".into());
        }
        parts.push(Part {
            designator: c.designator.clone(),
            kind: c.kind.clone(),
            nets: e
                .nodes
                .iter()
                .map(|n| netlist.nodes[n.0].name.clone())
                .collect(),
            position: None,
            rotation: Rotation::R0,
        });
    }
    if parts.is_empty() {
        return Err("it has no parts".into());
    }
    if parts.len() > MOST_WIRED {
        return Err(format!("it has more than {MOST_WIRED} parts"));
    }
    // The nets that run along a bus: only a switch or a light to a chip pin can
    // be drawn that way.
    // With no labels there are no taps, so a bus is drawn as plain wires.
    let bus: HashSet<String> = netlist
        .nodes
        .iter()
        .filter(|n| n.tap && options.labels != Labels::None)
        .map(|n| n.name.clone())
        .collect();
    let Some(fresh) = tidy_with_buses(&parts, s.models.clone(), options.flow, &bus) else {
        return Err("its parts do not fit the way circuits are drawn here".into());
    };

    // Keep the circuit itself, and take only the drawing from the new one.
    let mut out = s.clone();
    out.wires.clear();
    out.labels.clear();
    out.buses.clear();
    out.components
        .retain(|c| !matches!(c.kind, ComponentKind::Ground | ComponentKind::Junction));
    // A group keeps its parts, which keep their numbers. Every wire and label is
    // new, so they are no longer in it, and it is opened: its parts may now
    // have others between them.
    for g in &mut out.groups {
        g.wires.clear();
        g.labels.clear();
        g.collapsed = false;
    }
    out.prune_groups();
    for c in &mut out.components {
        let at = fresh
            .components
            .iter()
            .find(|f| f.designator == c.designator)
            .ok_or("a part was lost")?;
        c.position = at.position;
        c.rotation = at.rotation;
        c.mirrored = at.mirrored;
    }
    for w in &fresh.wires {
        out.add_wire(w.a, w.b);
    }
    for b in &fresh.buses {
        out.add_bus(b.a, b.b);
    }
    for c in fresh
        .components
        .iter()
        .filter(|c| matches!(c.kind, ComponentKind::Ground))
    {
        let id = out.add_component(ComponentKind::Ground, c.position);
        if let Some(g) = out.component_mut(id) {
            g.rotation = c.rotation;
        }
    }
    for l in &fresh.labels {
        out.add_label(l.name.clone(), l.position);
    }
    // A ground symbol that no pin was on (it only gives the circuit its 0 V
    // reference) has nothing to be redrawn beside: keep one, under the drawing.
    let is_ground_symbol = |c: &&dunbrec_core::Component| matches!(c.kind, ComponentKind::Ground);
    if s.components.iter().any(|c| is_ground_symbol(&c))
        && !out.components.iter().any(|c| is_ground_symbol(&c))
    {
        let left = out
            .components
            .iter()
            .map(|c| c.position.x)
            .min()
            .unwrap_or(0);
        let below = out
            .components
            .iter()
            .map(|c| c.position.y)
            .max()
            .unwrap_or(0)
            + 6;
        out.add_component(ComponentKind::Ground, Point::new(left, below));
    }
    if !joins_as(&out, &parts) {
        return Err("the new drawing would not join the parts as they are joined now".into());
    }
    // Names that only stood for a net, not ones put on it, are not kept.
    let kept: HashSet<&str> = netlist
        .nodes
        .iter()
        .filter(|n| n.labelled)
        .map(|n| n.name.as_str())
        .collect();
    match options.labels {
        Labels::Named => out.labels.retain(|l| kept.contains(l.name.as_str())),
        Labels::All => {}
        // There are no taps then: a bus was drawn as plain wires.
        Labels::None => out.labels.clear(),
    }
    // A label that is left out may have been all a short wire led to.
    trim_loose_ends(&mut out);
    if options.labels == Labels::None && !joins_as_named(&out, &parts, false) {
        return Err("without labels the drawing would not join the parts as they are".into());
    }
    if !joins_as_named(&out, &parts, false) {
        return Err("the new drawing would not join the parts as they are joined now".into());
    }
    Ok(out)
}

/// Shorten each wire to the points where something is joined to it, and
/// remove the ones nothing is joined to, so that none ends in the air. Wires
/// that only cross are not joined.
fn trim_loose_ends(s: &mut Schematic) {
    loop {
        let mut changed = false;
        for i in 0..s.wires.len() {
            let (a, b) = (s.wires[i].a, s.wires[i].b);
            let id = s.wires[i].id;
            let held = |p: Point, end: bool| {
                s.components
                    .iter()
                    .any(|c| c.pin_positions().any(|(_, q)| q == p))
                    || s.labels.iter().any(|l| l.position == p)
                    || s.buses.iter().any(|x| x.contains(p))
                    || s.wires.iter().any(|o| {
                        o.id != id && (o.a == p || o.b == p || (end && o.contains_interior(p)))
                    })
            };
            let cells = cells_of(a, b);
            let last = cells.len() - 1;
            let joined: Vec<usize> = (0..=last)
                .filter(|&k| held(cells[k], k == 0 || k == last))
                .collect();
            let (Some(&lo), Some(&hi)) = (joined.first(), joined.last()) else {
                s.wires[i].b = s.wires[i].a;
                changed = true;
                continue;
            };
            if (lo, hi) != (0, last) {
                (s.wires[i].a, s.wires[i].b) = (cells[lo], cells[hi]);
                changed = true;
            }
        }
        s.wires.retain(|w| w.a != w.b);
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spice::import;

    fn parts(netlist: &str) -> Vec<Part> {
        import(&format!("t\n{netlist}")).unwrap().parts
    }

    #[test]
    fn an_imported_circuit_is_drawn_with_wires() {
        let amplifier = parts(
            "V1 vcc 0 12\nVIN in 0 SIN(0 10m 1k)\nC1 in b 10u\nR1 vcc b 47k\nR2 b 0 10k\n\
             RC vcc c 4.7k\nRE e 0 1k\nC2 e 0 100u\nQ1 c b e QN\nC3 c out 10u\nRL out 0 100k\n\
             .model QN NPN\n",
        );
        let (s, wired) = draw(&amplifier, ModelLibrary::new());
        assert!(wired);
        assert!(joins_as(&s, &amplifier));
        // Far fewer labels than the one for each pin of the labelled drawing.
        assert!(s.labels.len() < layout(&amplifier, ModelLibrary::new()).labels.len() / 2);
    }

    #[test]
    fn a_drawing_that_joins_something_else_is_not_accepted() {
        let wanted = parts("V1 in 0 5\nR1 in a 1k\nR2 a 0 1k\n");
        let right = draw(&wanted, ModelLibrary::new()).0;
        assert!(joins_as(&right, &wanted));
        for other in [
            // Two nets joined, one split, a part missing, a net renamed.
            "V1 in 0 5\nR1 in in2 1k\nR2 in2 0 1k\n",
            "V1 in 0 5\nR1 in a 1k\nR2 b 0 1k\n",
            "V1 in 0 5\nR1 in a 1k\n",
            "V1 in 0 5\nR1 in a 1k\nR2 a in 1k\n",
        ] {
            let drawn = layout(&parts(other), ModelLibrary::new());
            assert!(!joins_as(&drawn, &wanted), "{other}");
        }
    }

    #[test]
    fn large_or_awkward_circuits_are_joined_by_labels() {
        let chain = |n: usize| {
            let text: String = (0..n)
                .map(|i| format!("R{i} n{i} n{} 1k\n", i + 1))
                .collect();
            parts(&text)
        };
        assert!(draw(&chain(MOST_WIRED), ModelLibrary::new()).1);
        let many = chain(MOST_WIRED + 1);
        let (s, wired) = draw(&many, ModelLibrary::new());
        assert!(!wired && joins_as(&s, &many));
        // A part with both pins on one net cannot be drawn that way.
        let shorted = parts("R1 a a 1k\nR2 a 0 1k\n");
        let (s, wired) = draw(&shorted, ModelLibrary::new());
        assert!(!wired && joins_as(&s, &shorted));
    }

    #[test]
    fn a_whole_circuit_can_be_tidied_in_place() {
        let list = parts(
            "V1 vcc 0 12
R1 vcc b 47k
R2 b 0 10k
C1 b out 1u
RL out 0 100k
",
        );
        // The labelled drawing is the untidy one.
        let mut s = layout(&list, ModelLibrary::new());
        s.speed = Some(2.0);
        let tidy = tidy_schematic(&s).expect("tidied");
        assert!(joins_as(&tidy, &list));
        assert_eq!(tidy.speed, Some(2.0));
        assert_eq!(
            tidy.components
                .iter()
                .filter(|c| c.designator == "R1")
                .count(),
            1
        );
        assert!(tidy.labels.len() < s.labels.len());
    }

    fn amplifier() -> Vec<Part> {
        parts(
            "V1 vcc 0 12
VIN in 0 SIN(0 10m 1k)
C1 in b 10u
R1 vcc b 47k
R2 b 0 10k
             RC vcc c 4.7k
RE e 0 1k
C2 e 0 100u
Q1 c b e QN
C3 c out 10u
RL out 0 100k
             .model QN NPN
",
        )
    }

    #[test]
    fn a_circuit_can_be_drawn_with_the_signal_running_down() {
        let list = amplifier();
        let across = tidy_with(&list, ModelLibrary::new(), Flow::LeftToRight).unwrap();
        let down = tidy_with(&list, ModelLibrary::new(), Flow::TopToBottom).unwrap();
        assert!(joins_as(&down, &list));
        let extent = |s: &Schematic| {
            let xs = s.components.iter().map(|c| c.position.x);
            let ys = s.components.iter().map(|c| c.position.y);
            (
                xs.clone().max().unwrap() - xs.min().unwrap(),
                ys.clone().max().unwrap() - ys.min().unwrap(),
            )
        };
        // Wide before, tall after.
        assert!(extent(&across).0 > extent(&across).1);
        assert!(extent(&down).1 > extent(&down).0);
        // The input is above the output.
        let at = |s: &Schematic, name: &str| {
            s.components
                .iter()
                .find(|c| c.designator == name)
                .unwrap()
                .position
        };
        assert!(at(&down, "C1").y < at(&down, "C3").y);
    }

    #[test]
    fn labels_are_kept_for_every_net_for_named_nets_or_for_none() {
        let list = amplifier();
        // A drawing with every net wired and none named.
        let mut s = tidy(&list, ModelLibrary::new()).unwrap();
        s.labels.clear();
        let with = |labels| {
            tidy_schematic_with(
                &s,
                Options {
                    labels,
                    ..Options::default()
                },
            )
            .unwrap()
        };
        let (named, all, none) = (with(Labels::Named), with(Labels::All), with(Labels::None));
        assert!(none.labels.is_empty() && named.labels.is_empty());
        assert!(!all.labels.is_empty());
        // However labelled, the parts are joined as before.
        for drawn in [&named, &all, &none] {
            assert!(joins_as_named(drawn, &list, false));
        }
    }

    /// Prints how long it takes to draw bigger and bigger circuits.
    #[test]
    fn a_long_ladder_is_drawn_with_wires_in_good_time() {
        // Each capacitor must go beside its resistor, not after all of them: met
        // the other way, the long wires of a ladder this size could not be routed.
        let mut text = String::from(
            "V1 n0 0 5
",
        );
        for i in 0..MOST_WIRED / 2 - 1 {
            text.push_str(&format!(
                "R{i} n{i} n{} 1k
C{i} n{} 0 1n
",
                i + 1,
                i + 1
            ));
        }
        let list = parts(&text);
        let start = std::time::Instant::now();
        let (s, wired) = draw(&list, ModelLibrary::new());
        assert!(wired && joins_as(&s, &list));
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
        assert_eq!(wire_crossings(&s), 0);
    }

    #[test]
    fn pins_left_alone_do_not_stop_a_circuit_being_drawn_with_wires() {
        let mut list = parts(
            "V1 in 0 5
R1 in a 1k
R2 a b 1k
R3 b 0 1k
R4 a 0 2k
",
        );
        // R2 is left hanging at one end, and R4 at both.
        list[2].nets[1] = UNJOINED.to_string();
        list[4].nets = vec![UNJOINED.to_string(), UNJOINED.to_string()];
        let (s, wired) = draw(&list, ModelLibrary::new());
        assert!(wired);
        assert!(joins_as(&s, &list));
        // The lone pins stay alone: no wire or label is drawn to them.
        let netlist = build_netlist(&s);
        assert!(netlist.nodes.iter().all(|n| n.name != "-"));
    }

    #[test]
    fn a_pin_that_is_not_alone_is_not_accepted_as_left_alone() {
        let mut want = parts(
            "V1 in 0 5
R1 in a 1k
R2 a 0 1k
",
        );
        want[2].nets[0] = UNJOINED.to_string();
        // R2's first pin is joined to R1 here, so it is not left alone.
        let joined = parts(
            "V1 in 0 5
R1 in a 1k
R2 a 0 1k
",
        );
        let drawn = draw(&joined, ModelLibrary::new()).0;
        assert!(!joins_as(&drawn, &want));
    }

    #[test]
    #[ignore = "prints a report"]
    fn scaling_probe() {
        let ladder = |n: usize| {
            let mut t = String::from(
                "V1 n0 0 5
",
            );
            for i in 0..n / 2 {
                t.push_str(&format!(
                    "R{i} n{i} n{} 1k
C{i} n{} 0 1n
",
                    i + 1,
                    i + 1
                ));
            }
            parts(&t)
        };
        let stages = |n: usize| {
            let mut t = String::from(
                "V1 vcc 0 12
VIN in0 0 SIN(0 10m 1k)
.model QN NPN
",
            );
            for i in 0..n / 5 {
                t.push_str(&format!(
                    "C{i}a in{i} b{i} 10u
R{i}a vcc b{i} 47k
R{i}b b{i} 0 10k
RC{i} vcc in{} 4.7k
Q{i} in{} b{i} 0 QN
",
                    i + 1,
                    i + 1
                ));
            }
            parts(&t)
        };
        for (name, make) in [
            ("ladder", &ladder as &dyn Fn(usize) -> Vec<Part>),
            ("stages", &stages),
        ] {
            for n in [100usize, 200, 400, 800] {
                let list = make(n);
                let start = std::time::Instant::now();
                let t = tidy(&list, ModelLibrary::new());
                println!(
                    "{name} {n:>3} parts ({}): {} ms, {}",
                    list.len(),
                    start.elapsed().as_millis(),
                    if t.is_some() { "drawn" } else { "refused" }
                );
            }
        }
    }
}
