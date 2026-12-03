//! Moving pins of parts already in the circuit to other nets.
//!
//! A `dunbrec-rewire` block has a line for each pin to move, `PIN = NET`:
//!
//! ```dunbrec-rewire
//! R2.a = VCC
//! U1.D9 = LED1.a
//! ```
//!
//! No part is moved. Only the wire that serves that pin and nothing else is
//! taken out (with the name or ground symbol at its end), and a new one is
//! drawn; where there is no tidy way for a wire, the pin and the net are
//! joined by name. A change that would disturb any other connection is
//! refused, saying why.

use super::*;
use dunbrec_core::{ComponentId, WireId};

/// Fence tag of a block that moves pins.
pub(crate) const REWIRE_TAG: &str = "dunbrec-rewire";

/// One pin to move, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Move {
    /// `DESIGNATOR.PIN`.
    pub pin: String,
    /// The net it is to be on.
    pub net: String,
}

/// Read the lines of a `dunbrec-rewire` block.
pub(crate) fn parse_rewire(body: &str) -> Result<Vec<Move>, String> {
    let mut moves = Vec::new();
    for raw in body.lines() {
        let line = raw.trim();
        if skip(line) {
            continue;
        }
        let words: Vec<&str> = line
            .split(|c: char| c.is_whitespace() || c == '=')
            .filter(|w| !w.is_empty() && *w != "->")
            .collect();
        let [pin, net] = words[..] else {
            return Err(format!("“{line}”: write each line as PART.PIN = NET."));
        };
        moves.push(Move {
            pin: pin.to_string(),
            net: net.to_string(),
        });
    }
    if moves.is_empty() {
        return Err("The block has no pins in it.".into());
    }
    Ok(moves)
}

/// Try the moves on a copy of `s`; the notes if they would work.
pub(crate) fn check_rewire(s: &Schematic, moves: &[Move]) -> Result<Vec<String>, String> {
    rewire(&mut s.clone(), moves)
}

/// A pin of an element: its designator and which pin.
type PinRef = (String, usize);

/// Where a pin is to go.
enum Target {
    Ground,
    /// A net of the circuit: the pins on it that are staying.
    Net {
        old: NodeId,
        stay: Vec<PinRef>,
    },
    /// A net nothing is on yet.
    New,
}

struct Planned {
    pin: PinRef,
    component: ComponentId,
    /// `R2.a`, for messages.
    shown: String,
    /// The net as written.
    net: String,
    target: Target,
}

fn find_pin(before: &Netlist, text: &str) -> Option<PinRef> {
    let (designator, pin) = text.split_once(PIN_MARKS)?;
    let element = before
        .elements
        .iter()
        .find(|e| e.designator.eq_ignore_ascii_case(designator))?;
    let at = element
        .kind
        .pins()
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(pin))?;
    Some((element.designator.clone(), at))
}

fn node_of_ref(netlist: &Netlist, pin: &PinRef) -> Option<NodeId> {
    netlist.element(&pin.0)?.nodes.get(pin.1).copied()
}

/// Work out which pins are meant and where each is to go.
fn plan(s: &Schematic, before: &Netlist, moves: &[Move]) -> Result<Vec<Planned>, String> {
    let mut pins: Vec<PinRef> = Vec::new();
    for m in moves {
        let Some(pin) = find_pin(before, &m.pin) else {
            let name = m.pin.split(PIN_MARKS).next().unwrap_or_default();
            let element = before
                .elements
                .iter()
                .find(|e| e.designator.eq_ignore_ascii_case(name));
            return Err(match element {
                Some(e) => {
                    let names: Vec<&str> = e.kind.pins().iter().map(|p| p.name).collect();
                    format!(
                        "“{}” names no pin of {}: write {}.PIN, with one of {}.",
                        m.pin,
                        e.designator,
                        e.designator,
                        names.join(" ")
                    )
                }
                None => format!("“{}”: there is no such part in the circuit.", m.pin),
            });
        };
        if pins.contains(&pin) {
            return Err(format!("{} is given twice.", m.pin));
        }
        pins.push(pin);
    }

    // A chip's pin written without the chip's name, or with another mark.
    let mut as_parts = [NewPart {
        designator: String::new(),
        kind: K::Ground,
        summary: String::new(),
        nets: moves.iter().map(|m| m.net.clone()).collect(),
    }];
    name_chips(before, &mut as_parts)?;
    let unshown = crate::assistant::unshown_nets(s, before);

    let mut planned = Vec::new();
    for ((m, pin), net) in moves.iter().zip(&pins).zip(&as_parts[0].nets) {
        let element = before
            .element(&pin.0)
            .ok_or_else(|| format!("There is no part called {}.", pin.0))?;
        let shown = format!("{}.{}", pin.0, element.kind.pins()[pin.1].name);
        if unshown.iter().any(|u| u.eq_ignore_ascii_case(net)) {
            return Err(format!(
                "There is no net called {}: name a pin on it instead, as PART.PIN.",
                m.net
            ));
        }
        let node = if is_ground(net) {
            Some(NodeId::GROUND)
        } else {
            match find_pin(before, net) {
                Some(other) if before.node_by_name(net).is_none() => node_of_ref(before, &other),
                _ => match classify(before, net) {
                    Net::Existing { old, .. } => Some(old),
                    Net::New => None,
                },
            }
        };
        let target = match node {
            Some(node) if node_of_ref(before, pin) == Some(node) => {
                return Err(format!("{shown} is already on {}.", m.net));
            }
            Some(node) if node.is_ground() => Target::Ground,
            Some(node) => {
                let stay: Vec<PinRef> = before
                    .elements
                    .iter()
                    .flat_map(|e| {
                        e.nodes
                            .iter()
                            .enumerate()
                            .filter(|&(_, &n)| n == node)
                            .map(|(i, _)| (e.designator.clone(), i))
                    })
                    .filter(|p| !pins.contains(p))
                    .collect();
                if stay.is_empty() {
                    return Err(format!(
                        "Every pin on {} is being moved, so there would be nothing to join {shown} \
                         to.",
                        m.net
                    ));
                }
                Target::Net { old: node, stay }
            }
            // Written as a pin, but of nothing there is.
            None if net.contains(['.', ':']) => {
                return Err(format!("“{}”: there is no such pin in the circuit.", m.net));
            }
            None => Target::New,
        };
        planned.push(Planned {
            pin: pin.clone(),
            component: element.component,
            shown,
            net: net.clone(),
            target,
        });
    }
    Ok(planned)
}

/// The place of a planned pin, and the way it points.
fn place_of(s: &Schematic, p: &Planned) -> Option<(Point, Point)> {
    let c = s.component(p.component)?;
    let (def, at) = c.pin_positions().nth(p.pin.1)?;
    Some((at, pin_direction(c, def.offset)))
}

/// A stretch of a wire between two neighbouring points of interest on it.
#[derive(Clone, Copy, PartialEq)]
struct Piece {
    wire: WireId,
    a: Point,
    b: Point,
}

/// Take out the wire that serves only the pin at `p`, with the name, ground
/// symbol or dot at its far end if that serves nothing else.
fn unhook(s: &mut Schematic, p: &Planned) -> Result<(), String> {
    let Some((start, _)) = place_of(s, p) else {
        return Err(format!("{} is not on the drawing.", p.shown));
    };
    let shown = &p.shown;
    let symbol = |kind: &K| matches!(kind, K::Ground | K::Junction);
    let pins_at = |at: Point| {
        s.components
            .iter()
            .filter(|c| !symbol(&c.kind))
            .flat_map(|c| {
                c.pin_positions()
                    .enumerate()
                    .map(|(i, (_, q))| (c.id, i, q))
                    .collect::<Vec<_>>()
            })
            .filter(|&(id, i, q)| q == at && !(id == p.component && i == p.pin.1))
            .count()
    };
    if pins_at(start) > 0 {
        return Err(format!(
            "{shown} sits directly on another part's pin, with no wire to take out. Move one of \
             the parts apart first."
        ));
    }

    let mut points: Vec<Point> = points_of(s).collect();
    points.sort_by_key(|q| (q.x, q.y));
    points.dedup();
    let mut pieces: Vec<Piece> = Vec::new();
    for w in &s.wires {
        let mut inside: Vec<Point> = points
            .iter()
            .copied()
            .filter(|&q| w.contains_interior(q))
            .collect();
        inside.sort_by_key(|&q| distance(w.a, q));
        let mut from = w.a;
        for to in inside.into_iter().chain([w.b]) {
            pieces.push(Piece {
                wire: w.id,
                a: from,
                b: to,
            });
            from = to;
        }
    }
    let touching = |gone: &[Piece], at: Point| -> Vec<Piece> {
        pieces
            .iter()
            .filter(|q| q.a != q.b && (q.a == at || q.b == at) && !gone.contains(q))
            .copied()
            .collect()
    };
    let labels_at = |at: Point| s.labels.iter().filter(move |l| l.position == at);
    let symbols_at = |at: Point| {
        s.components
            .iter()
            .filter(move |c| symbol(&c.kind) && c.position == at)
    };
    let named = |at: Point| {
        labels_at(at).next().is_some() || symbols_at(at).any(|c| matches!(c.kind, K::Ground))
    };

    let mut gone: Vec<Piece> = Vec::new();
    let mut doomed_labels = Vec::new();
    let mut doomed_symbols = Vec::new();
    let first = touching(&gone, start);
    match first.len() {
        // Nothing, or only a name or symbol right on the pin.
        0 => {
            doomed_labels.extend(labels_at(start).map(|l| l.id));
            doomed_symbols.extend(symbols_at(start).map(|c| c.id));
        }
        1 if !named(start) => {
            let mut at = start;
            let mut next = first[0];
            loop {
                gone.push(next);
                at = if next.a == at { next.b } else { next.a };
                let on = touching(&gone, at);
                if at == start || pins_at(at) > 0 || on.len() > 1 || (on.len() == 1 && named(at)) {
                    break;
                }
                doomed_symbols.extend(symbols_at(at).map(|c| c.id));
                match on.first() {
                    Some(&piece) => next = piece,
                    // A dead end: whatever is there served this pin only.
                    None => {
                        doomed_labels.extend(labels_at(at).map(|l| l.id));
                        break;
                    }
                }
            }
        }
        1 => {
            return Err(format!(
                "A name or ground symbol sits right on {shown} with a wire as well, so the pin \
                 cannot be unhooked without breaking the rest. Move the wire by hand."
            ));
        }
        _ => {
            return Err(format!(
                "Other wires meet right at {shown}, so it cannot be unhooked without breaking \
                 them. Move the wire by hand."
            ));
        }
    }

    // Draw again what is left of each wire that lost a piece.
    let mut cut: Vec<WireId> = gone.iter().map(|q| q.wire).collect();
    cut.dedup();
    let mut left: Vec<(Point, Point)> = Vec::new();
    for &id in &cut {
        let mut run: Option<(Point, Point)> = None;
        for q in pieces.iter().filter(|q| q.wire == id) {
            if gone.contains(q) {
                left.extend(run.take());
            } else {
                run = Some((run.map_or(q.a, |r| r.0), q.b));
            }
        }
        left.extend(run);
    }
    for id in cut {
        s.remove_wire(id);
    }
    for (a, b) in left.into_iter().filter(|(a, b)| a != b) {
        s.add_wire(a, b);
    }
    for id in doomed_labels {
        s.remove_label(id);
    }
    for id in doomed_symbols {
        s.remove_component(id);
    }
    Ok(())
}

/// Check that the first `done` moves are made, and that nothing else is joined
/// or split: the pins that are not being moved are connected as they were.
fn holds(s: &Schematic, before: &Netlist, planned: &[Planned], done: usize) -> bool {
    let after = build_netlist(s);
    let moving = |d: &str, i: usize| planned.iter().any(|p| p.pin.0 == d && p.pin.1 == i);
    let mut forward: HashMap<NodeId, NodeId> = HashMap::new();
    let mut backward: HashMap<NodeId, NodeId> = HashMap::new();
    for old in &before.elements {
        let Some(new) = after.element(&old.designator) else {
            return false;
        };
        for (i, (&a, &b)) in old.nodes.iter().zip(&new.nodes).enumerate() {
            if moving(&old.designator, i) {
                continue;
            }
            if a.is_ground() != b.is_ground()
                || forward.insert(a, b).is_some_and(|prev| prev != b)
                || backward.insert(b, a).is_some_and(|prev| prev != a)
            {
                return false;
            }
        }
    }
    let mut new_nodes: HashMap<String, NodeId> = HashMap::new();
    for (n, p) in planned.iter().enumerate() {
        let Some(node) = node_of_ref(&after, &p.pin) else {
            return false;
        };
        if n >= done {
            // Still waiting: on its own.
            let shared = after
                .elements
                .iter()
                .flat_map(|e| &e.nodes)
                .filter(|&&x| x == node)
                .count();
            if node.is_ground() || shared != 1 {
                return false;
            }
            continue;
        }
        let right = match &p.target {
            Target::Ground => node.is_ground(),
            Target::Net { stay, .. } => node_of_ref(&after, &stay[0]) == Some(node),
            Target::New => {
                let key = p.net.to_ascii_uppercase();
                match new_nodes.get(&key) {
                    Some(&other) => other == node,
                    None => {
                        let free = !node.is_ground()
                            && !backward.contains_key(&node)
                            && !new_nodes.values().any(|&v| v == node);
                        new_nodes.insert(key, node);
                        free
                    }
                }
            }
        };
        if !right {
            return false;
        }
    }
    true
}

/// Put what is drawn for a pin into `s`.
fn draw(s: &mut Schematic, drawn: &Drawn) {
    for w in &drawn.wires {
        s.add_wire(w.a, w.b);
    }
    if let Some((at, rotation)) = drawn.ground {
        let id = s.add_component(K::Ground, at);
        if let Some(g) = s.component_mut(id) {
            g.rotation = rotation;
        }
    }
    if let Some((name, at)) = &drawn.label {
        s.add_label(name.clone(), *at);
    }
}

/// Most places on the net a wire is tried to.
const PLACES_ON_NET: usize = 12;

/// How a pin came to be joined to its net.
enum Joined {
    Wire,
    Name(String),
    Ground,
}

/// Join pin number `n` to its net, with the other first `n` already moved.
fn hook(
    s: &mut Schematic,
    before: &Netlist,
    planned: &[Planned],
    n: usize,
    notes: &mut Vec<String>,
) -> Option<Joined> {
    let p = &planned[n];
    let (pin, out) = place_of(s, p)?;
    let now = build_netlist(s);
    // The pins already on the net: those staying, and any moved before.
    let mate: Option<PinRef> = match &p.target {
        Target::Ground => None,
        Target::Net { stay, .. } => Some(stay[0].clone()),
        Target::New => planned[..n]
            .iter()
            .find(|q| q.net.eq_ignore_ascii_case(&p.net))
            .map(|q| q.pin.clone()),
    };
    let node = mate.as_ref().and_then(|m| node_of_ref(&now, m));
    let (points, name) = match (&p.target, node) {
        (Target::Ground, _) => (Vec::new(), None),
        (_, Some(node)) => {
            let map = NodeMap::new(s, &now);
            let points = net_points(s, &now, &map, node);
            let name = now.nodes[node.0]
                .labelled
                .then(|| now.nodes[node.0].name.clone());
            (points, name)
        }
        _ => (Vec::new(), Some(p.net.clone())),
    };

    let taken = taken_by(s);
    let mut options: Vec<(Drawn, Joined)> = Vec::new();
    let mut add = |found: Vec<Drawn>, own: &[Point], extra: i32, how: &dyn Fn() -> Joined| {
        for mut drawn in found {
            if let Some(cost) = fits(&drawn, pin, own, &taken) {
                drawn.cost = cost + extra;
                options.push((drawn, how()));
            }
        }
    };
    if matches!(p.target, Target::Ground) {
        add(endings(pin, out, None), &[], 0, &|| Joined::Ground);
    } else {
        let mut targets = points.clone();
        targets.sort_by_key(|&t| distance(pin, t));
        targets.truncate(PLACES_ON_NET);
        // A wire may leave to either side as well as the way the pin points,
        // at a little cost: often something is in the way.
        let side = Point::new(out.y, out.x);
        for (way, extra) in [(out, 0), (side, 4), (Point::new(-side.x, -side.y), 4)] {
            add(wired(pin, way, &targets), &targets, extra, &|| Joined::Wire);
        }
        if let Some(name) = &name {
            let extra = if points.is_empty() { 0 } else { BY_NAME };
            add(endings(pin, out, Some(name)), &[], extra, &|| {
                Joined::Name(name.clone())
            });
        }
    }
    options.sort_by_key(|(d, _)| d.cost);
    for (drawn, how) in options.into_iter().take(TRIES) {
        let mut trial = s.clone();
        draw(&mut trial, &drawn);
        if holds(&trial, before, planned, n + 1) {
            *s = trial;
            return Some(how);
        }
    }

    // No tidy way: put the name or the symbol right on the pin.
    let mut trial = s.clone();
    if matches!(p.target, Target::Ground) {
        trial.add_component(K::Ground, pin);
        if holds(&trial, before, planned, n + 1) {
            *s = trial;
            return Some(Joined::Ground);
        }
        return None;
    }
    let name = match (name, &mate) {
        (Some(name), _) => name,
        // The net has no name: give it one on a pin that is on it.
        (None, Some(mate)) => {
            let mut used: HashSet<String> = trial.labels.iter().map(|l| l.name.clone()).collect();
            let wanted = match &p.target {
                Target::Net { old, .. } if before.nodes[old.0].labelled => {
                    before.nodes[old.0].name.clone()
                }
                Target::Net { old, .. } => format!("X_{}", before.nodes[old.0].name),
                _ => p.net.clone(),
            };
            let mut name = wanted;
            while !used.insert(name.clone()) {
                name.push('x');
            }
            let element = now.element(&mate.0)?;
            let c = trial.component(element.component)?;
            let (def, at) = c.pin_positions().nth(mate.1)?;
            let stub = Seg {
                a: at,
                b: step(at, pin_direction(c, def.offset), STUB),
            };
            let blocked = points_of(&trial).any(|q| q != at && on(&stub, q))
                || trial
                    .wires
                    .iter()
                    .any(|w| on(&Seg { a: w.a, b: w.b }, stub.b));
            let end = if blocked { at } else { stub.b };
            if end != at {
                trial.add_wire(at, end);
            }
            trial.add_label(name.clone(), end);
            notes.push(format!("Named a net {name} so that it can be joined."));
            name
        }
        (None, None) => return None,
    };
    let stubbed = endings(pin, out, Some(&name))
        .into_iter()
        .find(|d| fits(d, pin, &[], &taken).is_some());
    for drawn in stubbed.into_iter().chain([Drawn {
        label: Some((name.clone(), pin)),
        ..Drawn::default()
    }]) {
        let mut next = trial.clone();
        draw(&mut next, &drawn);
        if holds(&next, before, planned, n + 1) {
            *s = next;
            return Some(Joined::Name(name));
        }
    }
    None
}

/// Make the moves. If anything is wrong, `s` may have been changed: callers
/// use a copy first (see [`check_rewire`]).
pub(crate) fn rewire(s: &mut Schematic, moves: &[Move]) -> Result<Vec<String>, String> {
    let before = build_netlist(s);
    let planned = plan(s, &before, moves)?;
    for p in &planned {
        unhook(s, p)?;
    }
    if !holds(s, &before, &planned, 0) {
        let names: Vec<&str> = planned.iter().map(|p| p.shown.as_str()).collect();
        return Err(format!(
            "{} cannot be unhooked without disturbing other connections; nothing was changed.",
            names.join(", ")
        ));
    }
    let mut notes = Vec::new();
    for (n, p) in planned.iter().enumerate() {
        let Some(how) = hook(s, &before, &planned, n, &mut notes) else {
            return Err(format!(
                "{} cannot be joined to {} without disturbing other connections; nothing was \
                 changed.",
                p.shown, p.net
            ));
        };
        let shown = &p.shown;
        notes.push(match how {
            Joined::Wire => format!("{shown} is wired to {}.", p.net),
            Joined::Ground => format!("{shown} is joined to ground."),
            Joined::Name(name) if matches!(p.target, Target::New) => {
                format!("{shown} is on a new net, {name}; check that something else joins it.")
            }
            Joined::Name(name) => format!("{shown} is joined by the name {name}."),
        });
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn divider() -> Schematic {
        crate::examples::voltage_divider()
    }

    fn moves(text: &str) -> Vec<Move> {
        parse_rewire(text).unwrap()
    }

    fn node(s: &Schematic, designator: &str, pin: usize) -> NodeId {
        build_netlist(s).element(designator).unwrap().nodes[pin]
    }

    /// The parts' places, which rewiring never changes.
    fn places(s: &Schematic) -> Vec<(String, Point)> {
        s.components
            .iter()
            .filter(|c| !c.designator.is_empty() && !matches!(c.kind, K::Ground))
            .map(|c| (c.designator.clone(), c.position))
            .collect()
    }

    fn pin_name(s: &Schematic, designator: &str, pin: usize) -> String {
        let c = s.components.iter().find(|c| c.designator == designator);
        format!("{designator}.{}", c.unwrap().kind.pins()[pin].name)
    }

    #[test]
    fn lines_are_read() {
        let m = moves("R1.a = VCC\n# note\nU1.D9 LED1.a\nR2.b=0");
        assert_eq!(m.len(), 3);
        assert_eq!((m[1].pin.as_str(), m[1].net.as_str()), ("U1.D9", "LED1.a"));
        assert_eq!(m[2].net, "0");
        assert!(parse_rewire("R1.a").is_err());
        assert!(parse_rewire("").is_err());
    }

    #[test]
    fn a_pin_is_moved_to_ground_and_the_rest_is_left_alone() {
        let mut s = divider();
        let where_before = places(&s);
        let old_mate = node(&s, "R1", 1);
        assert_eq!(old_mate, node(&s, "R2", 0));
        let line = format!("{} = 0", pin_name(&s, "R2", 0));
        let notes = rewire(&mut s, &moves(&line)).unwrap();
        assert!(notes.iter().any(|n| n.contains("ground")), "{notes:?}");
        assert!(node(&s, "R2", 0).is_ground());
        let n = build_netlist(&s);
        let out = &n.nodes[node(&s, "R1", 1).0];
        assert_eq!(out.name, "VOUT");
        assert_eq!(places(&s), where_before);
    }

    #[test]
    fn a_pin_is_moved_to_another_pins_net_by_wire() {
        let mut s = divider();
        let line = format!("{} = {}", pin_name(&s, "R2", 0), pin_name(&s, "R1", 0));
        let notes = rewire(&mut s, &moves(&line)).unwrap();
        assert!(notes.iter().any(|n| n.contains("is wired to")), "{notes:?}");
        assert_eq!(node(&s, "R2", 0), node(&s, "V1", 0));
        assert_ne!(node(&s, "R1", 1), node(&s, "V1", 0));
    }

    #[test]
    fn a_pin_moved_to_a_new_net_gets_its_name() {
        let mut s = divider();
        let line = format!("{} = SPARE", pin_name(&s, "R2", 0));
        let notes = rewire(&mut s, &moves(&line)).unwrap();
        assert!(notes.iter().any(|n| n.contains("new net")), "{notes:?}");
        let n = build_netlist(&s);
        assert_eq!(n.nodes[node(&s, "R2", 0).0].name, "SPARE");
        assert_ne!(node(&s, "R1", 1), node(&s, "R2", 0));
    }

    #[test]
    fn a_stub_and_its_name_go_with_the_pin() {
        let mut s = divider();
        // Put R9 on labels, then move one of its pins.
        let line = "DS9 7seg-cathode red a=VOUT b=OTHER COM=0";
        add_parts(&mut s, &parse_add(line).unwrap()).unwrap();
        let others = s.labels.iter().filter(|l| l.name == "OTHER").count();
        assert_eq!(others, 1);
        rewire(&mut s, &moves("DS9.b = VOUT")).unwrap();
        assert!(!s.labels.iter().any(|l| l.name == "OTHER"));
        assert_eq!(node(&s, "DS9", 1), node(&s, "R1", 1));
        assert_eq!(node(&s, "DS9", 1), node(&s, "DS9", 0));
    }

    #[test]
    fn two_pins_can_change_places() {
        let mut s = divider();
        add_parts(
            &mut s,
            &parse_add(
                "DS9 7seg-cathode red a=ONE b=TWO COM=0\nR8 resistor 1k ONE 0\n\
                        R9 resistor 1k TWO 0",
            )
            .unwrap(),
        )
        .unwrap();
        let (one, two) = (pin_name(&s, "R8", 0), pin_name(&s, "R9", 0));
        let swap = format!("DS9.a = {two}\nDS9.b = {one}");
        rewire(&mut s, &moves(&swap)).unwrap();
        assert_eq!(node(&s, "DS9", 0), node(&s, "R9", 0));
        assert_eq!(node(&s, "DS9", 1), node(&s, "R8", 0));
        assert_ne!(node(&s, "R8", 0), node(&s, "R9", 0));
    }

    #[test]
    fn a_pin_with_other_wires_meeting_on_it_is_refused() {
        let mut s = Schematic::new();
        let r = |s: &mut Schematic, name: &str, x, y| {
            s.add_component_named(
                K::Resistor { resistance: 1e3 },
                name.to_string(),
                Point::new(x, y),
            )
        };
        let a = r(&mut s, "R1", 0, 0);
        let b = r(&mut s, "R2", 20, 0);
        let c = r(&mut s, "R3", 0, 20);
        let at = |s: &Schematic, id| s.component(id).unwrap().pin_positions().next().unwrap().1;
        let (a, b, c) = (at(&s, a), at(&s, b), at(&s, c));
        // R2 and R3 both reach each other through R1's pin.
        s.add_wire(a, b);
        s.add_wire(a, c);
        let line = format!("{} = SPARE", pin_name(&s, "R1", 0));
        let e = check_rewire(&s, &moves(&line)).unwrap_err();
        assert!(e.contains("Other wires meet"), "{e}");
    }

    #[test]
    fn mistakes_are_said() {
        let s = divider();
        let at = pin_name(&s, "R1", 1);
        let err = |line: &str| check_rewire(&s, &moves(line)).unwrap_err();
        assert!(err("R99.a = 0").contains("no such part"));
        assert!(err("R1.zz = 0").contains("names no pin"));
        assert!(err(&format!("{at} = VOUT")).contains("already on"));
        assert!(err(&format!("{at} = R9.a")).contains("no such pin"));
        assert!(err(&format!("{at} = 0\n{at} = 0")).contains("twice"));
    }

    /// Every pin of every built-in circuit moved to ground or another net:
    /// each move is made as asked or refused with nothing changed.
    #[test]
    fn moving_pins_of_the_examples_never_disturbs_the_rest() {
        let (mut made, mut refused) = (0, 0);
        for example in crate::examples::examples().iter().take(8) {
            let s = (example.build)();
            let before = build_netlist(&s);
            for e in before.elements.iter().filter(|e| e.nodes.len() <= 3) {
                for pin in 0..e.nodes.len() {
                    let name = format!("{}.{}", e.designator, e.kind.pins()[pin].name);
                    let net = if e.nodes[pin].is_ground() {
                        "SPARE"
                    } else {
                        "0"
                    };
                    match check_rewire(&s, &moves(&format!("{name} = {net}"))) {
                        Ok(_) => made += 1,
                        Err(_) => refused += 1,
                    }
                }
            }
        }
        assert!(made > refused, "made {made}, refused {refused}");
    }
}
