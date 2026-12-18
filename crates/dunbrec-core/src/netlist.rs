//! Turns a graphical [`Schematic`] into a [`Netlist`]: a list of elements and
//! the numbered nodes their pins connect to. This is the only view of the
//! circuit the simulator sees.
//!
//! Connectivity rules:
//! * a wire connects its two endpoints;
//! * pins, wire endpoints and labels connect to anything at the same point;
//! * a pin, wire endpoint or label on the interior of a wire joins that wire
//!   (T-junction); wires that only cross are not connected;
//! * a junction part joins the wires that pass through its point, which is
//!   how two crossing wires are connected;
//! * labels with the same name are connected;
//! * a label standing on a bus is a tap: its name is connected only to the
//!   taps of that name on the same bus. A bus joins nothing else;
//! * every ground symbol pin is node 0.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Bound;

use serde::{Deserialize, Serialize};

use crate::models::ModelKind;
use crate::schematic::{ComponentId, ComponentKind, Point, Polarity, Schematic, SourceFile};

/// Index of a node. Node 0 is always ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NodeId(pub usize);

impl NodeId {
    pub const GROUND: NodeId = NodeId(0);

    pub fn is_ground(self) -> bool {
        self.0 == 0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    /// Net name: "0" for ground, the label name if labelled, else "N001" etc.
    pub name: String,
    /// True if the name came from a net label.
    pub labelled: bool,
    /// The name is a bus tap's: a new plain label of this name would not
    /// join the net.
    #[serde(default)]
    pub tap: bool,
}

/// One simulated element. Ground symbols and junctions do not produce
/// elements.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub component: ComponentId,
    pub designator: String,
    pub kind: ComponentKind,
    /// Node of each pin, in [`ComponentKind::pins`] order.
    pub nodes: Vec<NodeId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Diagnostic {
    /// The circuit has no ground reference.
    NoGround,
    /// A pin connects to nothing else.
    UnconnectedPin { component: ComponentId, pin: String },
    /// A bus has a tap with no other tap of its name to join it to.
    LoneBusTap { name: String },
    /// One net carries several different label names; the first is used.
    ConflictingLabels { names: Vec<String> },
    /// A component refers to a model that is not in the library.
    MissingModel {
        component: ComponentId,
        model: String,
    },
    /// A component refers to a model of the wrong type.
    WrongModelKind {
        component: ComponentId,
        model: String,
        expected: ModelKind,
        found: ModelKind,
    },
    /// A microcontroller is set to a program that may not be used: one on
    /// another computer or a device (`remote`), or a source file outside the
    /// project. The application finds these, not the netlister.
    FirmwareRefused {
        component: ComponentId,
        firmware: String,
        remote: bool,
    },
    /// Two components share a designator.
    DuplicateDesignator {
        designator: String,
        components: Vec<ComponentId>,
    },
    /// A voltage source has both pins on one net, so it drives nothing.
    ShortedSource { component: ComponentId },
    /// An LED sits straight across a source or ground with nothing to limit
    /// its current.
    LedWithoutResistor { component: ComponentId },
    /// Logic inputs share a net that nothing drives, so what they read is
    /// undefined.
    FloatingInput { components: Vec<ComponentId> },
}

impl Diagnostic {
    pub fn severity(&self) -> Severity {
        match self {
            Diagnostic::NoGround
            | Diagnostic::MissingModel { .. }
            | Diagnostic::WrongModelKind { .. }
            | Diagnostic::FirmwareRefused { .. } => Severity::Error,
            Diagnostic::UnconnectedPin { .. }
            | Diagnostic::ConflictingLabels { .. }
            | Diagnostic::LoneBusTap { .. }
            | Diagnostic::DuplicateDesignator { .. }
            | Diagnostic::ShortedSource { .. }
            | Diagnostic::LedWithoutResistor { .. }
            | Diagnostic::FloatingInput { .. } => Severity::Warning,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Netlist {
    /// All nodes; index 0 is ground.
    pub nodes: Vec<Node>,
    pub elements: Vec<Element>,
    pub diagnostics: Vec<Diagnostic>,
    /// The schematic's firmware source files, so a `source:<name>`
    /// firmware reference can be built from the netlist alone.
    #[serde(default)]
    pub sources: BTreeMap<String, SourceFile>,
    /// The temperature to simulate at (°C); none means 27 °C.
    #[serde(default)]
    pub temperature: Option<f64>,
}

impl Netlist {
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity() == Severity::Error)
    }

    /// Nets nothing was meant to be joined to, so not worth showing voltages
    /// for or remarking on (no other pin, no label): an unused
    /// microcontroller I/O pin, and the pins that only unused LEDs of a
    /// display are on. An LED is unused if neither of its pins is joined, or
    /// if one that is often left open (a decimal point) is not. A relay may
    /// have a whole contact spare, or one of a contact's two throws.
    pub fn unused_nets(&self) -> HashSet<NodeId> {
        let mut pins: HashMap<NodeId, usize> = HashMap::new();
        for &n in self.elements.iter().flat_map(|e| &e.nodes) {
            *pins.entry(n).or_default() += 1;
        }
        let alone = |n: NodeId| !n.is_ground() && pins[&n] == 1 && !self.nodes[n.0].labelled;
        let mut unused = HashSet::new();
        for e in &self.elements {
            for (pin, &n) in e.kind.pins().iter().zip(&e.nodes) {
                if pin.domain == crate::schematic::PinDomain::DigitalIo && alone(n) {
                    unused.insert(n);
                }
            }
            if let crate::schematic::ComponentKind::Relay { form, .. } = e.kind {
                let contacts: Vec<_> = form.contacts().collect();
                // Each changeover contact is a pair: (COM, NC), (COM, NO).
                for pole in contacts.chunks(2) {
                    let (com, throws) = (pole[0].0, [pole[0].1, pole[1].1]);
                    let open = |p: usize| alone(e.nodes[p]);
                    let spare: Vec<usize> = match (open(com), throws.map(open)) {
                        (true, [true, true]) => vec![com, throws[0], throws[1]],
                        (false, [true, false]) => vec![throws[0]],
                        (false, [false, true]) => vec![throws[1]],
                        _ => Vec::new(),
                    };
                    unused.extend(spare.into_iter().map(|p| e.nodes[p]));
                }
            }
            // A connector's pins are there to be used or not.
            if matches!(e.kind, crate::schematic::ComponentKind::Connector { .. }) {
                unused.extend(e.nodes.iter().copied().filter(|&n| alone(n)));
            }
            let segments = e.kind.led_segments().map_or(&[][..], |s| s.1);
            let optional = e.kind.optional_pins();
            if segments.is_empty() {
                let spare = optional.iter().map(|&p| e.nodes[p]);
                unused.extend(spare.filter(|&n| alone(n)));
            }
            let spare = |&(a, k): &(usize, usize)| {
                let open = |p: usize| alone(e.nodes[p]);
                (open(a) && open(k)) || [a, k].iter().any(|&p| optional.contains(&p) && open(p))
            };
            // A pin shared with a used LED is expected to be joined.
            let (idle, used): (Vec<_>, Vec<_>) = segments.iter().copied().partition(|s| spare(s));
            for pin in idle.into_iter().flat_map(|(a, k)| [a, k]) {
                let node = e.nodes[pin];
                if alone(node) && !used.iter().any(|&(a, k)| a == pin || k == pin) {
                    unused.insert(node);
                }
            }
        }
        unused
    }

    pub fn node_by_name(&self, name: &str) -> Option<NodeId> {
        self.nodes.iter().position(|n| n.name == name).map(NodeId)
    }

    pub fn element(&self, designator: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.designator == designator)
    }
}

/// Builds a [`Netlist`] directly from named nodes, without a drawing. Used by
/// tests and by netlist importers (SPICE). The node names `"0"` and `"gnd"`
/// (any case) are ground.
///
/// ```
/// use dunbrec_core::{ComponentKind, NetlistBuilder, Waveform};
/// let netlist = NetlistBuilder::new()
///     .element("V1", ComponentKind::VoltageSource { waveform: Waveform::Dc(5.0) }, &["in", "0"])
///     .element("R1", ComponentKind::Resistor { resistance: 1e3 }, &["in", "0"])
///     .build();
/// assert_eq!(netlist.nodes.len(), 2);
/// ```
#[derive(Debug, Default)]
pub struct NetlistBuilder {
    netlist: Netlist,
    next_component: u32,
}

impl NetlistBuilder {
    pub fn new() -> Self {
        Self {
            netlist: Netlist {
                nodes: vec![Node {
                    name: "0".into(),
                    labelled: false,
                    tap: false,
                }],
                ..Netlist::default()
            },
            next_component: 0,
        }
    }

    /// Node id for `name`, creating the node if needed.
    pub fn node(&mut self, name: &str) -> NodeId {
        if name == "0" || name.eq_ignore_ascii_case("gnd") {
            return NodeId::GROUND;
        }
        if let Some(id) = self.netlist.node_by_name(name) {
            return id;
        }
        self.netlist.nodes.push(Node {
            name: name.to_string(),
            labelled: true,
            tap: false,
        });
        NodeId(self.netlist.nodes.len() - 1)
    }

    /// Add an element whose pins (in [`ComponentKind::pins`] order) connect to
    /// the named nodes.
    ///
    /// # Panics
    /// If the number of node names does not match the number of pins.
    pub fn element(mut self, designator: &str, kind: ComponentKind, nodes: &[&str]) -> Self {
        self.push(designator, kind, nodes);
        self
    }

    /// Non-consuming form of [`element`](Self::element).
    ///
    /// # Panics
    ///
    /// If `nodes` does not name one node for each pin of `kind`.
    pub fn push(&mut self, designator: &str, kind: ComponentKind, nodes: &[&str]) -> ComponentId {
        assert_eq!(
            nodes.len(),
            kind.pins().len(),
            "{designator}: expected {} nodes",
            kind.pins().len()
        );
        let nodes = nodes.iter().map(|n| self.node(n)).collect();
        let component = ComponentId(self.next_component);
        self.next_component += 1;
        self.netlist.elements.push(Element {
            component,
            designator: designator.to_string(),
            kind,
            nodes,
        });
        component
    }

    pub fn build(self) -> Netlist {
        self.netlist
    }
}

/// Union-find over connection points.
struct Dsu {
    parent: Vec<usize>,
}

impl Dsu {
    fn new() -> Self {
        Self { parent: Vec::new() }
    }
    fn make(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.parent.len() - 1
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

pub fn build_netlist(schematic: &Schematic) -> Netlist {
    let mut dsu = Dsu::new();
    // One DSU entry per distinct point that matters.
    let mut point_ids: HashMap<Point, usize> = HashMap::new();
    let mut id_of = |dsu: &mut Dsu, p: Point| *point_ids.entry(p).or_insert_with(|| dsu.make());

    // Wires join their endpoints.
    for w in &schematic.wires {
        let (a, b) = (id_of(&mut dsu, w.a), id_of(&mut dsu, w.b));
        dsu.union(a, b);
    }

    // Pins: remember the DSU entry of every pin.
    let mut pin_entries: Vec<Vec<usize>> = Vec::with_capacity(schematic.components.len());
    for c in &schematic.components {
        pin_entries.push(c.pin_positions().map(|(_, p)| id_of(&mut dsu, p)).collect());
    }

    // Labels.
    let label_entries: Vec<usize> = schematic
        .labels
        .iter()
        .map(|l| id_of(&mut dsu, l.position))
        .collect();

    // T-junctions: any point of interest on a wire's interior joins the wire.
    // Points are filed by column and by row, so that a straight wire looks
    // only at its own: a large drawing has many thousands.
    let mut columns: HashMap<i32, BTreeMap<i32, usize>> = HashMap::new();
    let mut rows: HashMap<i32, BTreeMap<i32, usize>> = HashMap::new();
    for (&p, &entry) in &point_ids {
        columns.entry(p.x).or_default().insert(p.y, entry);
        rows.entry(p.y).or_default().insert(p.x, entry);
    }
    for w in schematic.wires.iter().filter(|w| w.a != w.b) {
        let wire_entry = point_ids[&w.a];
        let straight = if w.a.x == w.b.x {
            Some((&columns[&w.a.x], w.a.y, w.b.y))
        } else if w.a.y == w.b.y {
            Some((&rows[&w.a.y], w.a.x, w.b.x))
        } else {
            None
        };
        match straight {
            Some((line, from, to)) => {
                let inside = (Bound::Excluded(from.min(to)), Bound::Excluded(from.max(to)));
                // A wire one unit long has nothing inside it, and a range
                // must have room between two ends that are both left out.
                if from.abs_diff(to) > 1 {
                    for (_, &entry) in line.range(inside) {
                        dsu.union(wire_entry, entry);
                    }
                }
            }
            // A sloping wire is tried against every point.
            None => {
                for (&p, &entry) in &point_ids {
                    if w.contains_interior(p) {
                        dsu.union(wire_entry, entry);
                    }
                }
            }
        }
    }

    // Same-named labels, and same-named taps of one bus.
    let groups = schematic.bus_groups();
    let bus_of: Vec<Option<usize>> = schematic
        .labels
        .iter()
        .map(|l| {
            let i = schematic
                .buses
                .iter()
                .position(|b| b.contains(l.position))?;
            Some(groups[i])
        })
        .collect();
    let mut first_label: HashMap<(Option<usize>, &str), usize> = HashMap::new();
    for ((label, &entry), &bus) in schematic.labels.iter().zip(&label_entries).zip(&bus_of) {
        match first_label.get(&(bus, label.name.as_str())) {
            Some(&other) => dsu.union(other, entry),
            None => {
                first_label.insert((bus, &label.name), entry);
            }
        }
    }

    // Ground pins all join together.
    let ground_root = {
        let mut ground_entries = schematic
            .components
            .iter()
            .zip(&pin_entries)
            .filter(|(c, _)| matches!(c.kind, ComponentKind::Ground))
            .flat_map(|(_, e)| e.iter().copied());
        let first = ground_entries.next();
        if let Some(first) = first {
            for e in ground_entries {
                dsu.union(first, e);
            }
        }
        first.map(|f| dsu.find(f))
    };

    let mut diagnostics = Vec::new();
    // Logic parts carry their own supply reference, so a purely digital
    // circuit needs no ground symbol.
    let has_analog = schematic
        .components
        .iter()
        .any(|c| !matches!(c.kind, ComponentKind::Ground) && !c.kind.is_digital());
    if ground_root.is_none() && has_analog {
        diagnostics.push(Diagnostic::NoGround);
    }

    // A tap needs another place on its bus with the same name.
    let mut places: BTreeMap<(usize, &str), HashSet<Point>> = BTreeMap::new();
    for (label, bus) in schematic.labels.iter().zip(&bus_of) {
        if let Some(bus) = *bus {
            let at = places.entry((bus, &label.name)).or_default();
            at.insert(label.position);
        }
    }
    for (&(_, name), at) in &places {
        if at.len() < 2 {
            diagnostics.push(Diagnostic::LoneBusTap {
                name: name.to_string(),
            });
        }
    }

    // Labels per net root, sorted for determinism. A plain label names its
    // net before any tap on it does.
    let mut plain_by_root: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut taps_by_root: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for ((label, &entry), bus) in schematic.labels.iter().zip(&label_entries).zip(&bus_of) {
        let by_root = if bus.is_some() {
            &mut taps_by_root
        } else {
            &mut plain_by_root
        };
        let names = by_root.entry(dsu.find(entry)).or_default();
        if !names.contains(&label.name) {
            names.push(label.name.clone());
        }
    }
    // Each net's name, and whether it is a tap's. Taps of the same name on
    // different buses, or one that a plain label elsewhere has, are numbered
    // apart ("D0_2"): a net's name is its own.
    let mut used: HashSet<String> = schematic.labels.iter().map(|l| l.name.clone()).collect();
    let mut taken: HashSet<String> = plain_by_root.values().flatten().cloned().collect();
    let mut labels_by_root: BTreeMap<usize, (String, bool)> = BTreeMap::new();
    for (&root, names) in &mut plain_by_root {
        names.sort();
        labels_by_root.insert(root, (names[0].clone(), false));
    }
    // In the order the taps were made, so that the first keeps the plain name.
    for (&entry, bus) in label_entries.iter().zip(&bus_of) {
        let root = dsu.find(entry);
        if bus.is_none() || labels_by_root.contains_key(&root) {
            continue;
        }
        let Some(names) = taps_by_root.get_mut(&root) else {
            continue;
        };
        names.sort();
        let mut name = names[0].clone();
        if !taken.insert(name.clone()) {
            name = (2..)
                .map(|n| format!("{}_{n}", names[0]))
                .find(|n| !used.contains(n))
                .unwrap_or_default();
            used.insert(name.clone());
            taken.insert(name.clone());
        }
        labels_by_root.insert(root, (name, true));
    }
    let roots: std::collections::BTreeSet<usize> = plain_by_root
        .keys()
        .chain(taps_by_root.keys())
        .copied()
        .collect();
    for root in roots {
        let names = plain_by_root.get(&root).or_else(|| taps_by_root.get(&root));
        if let Some(names) = names
            && names.len() > 1
        {
            diagnostics.push(Diagnostic::ConflictingLabels {
                names: names.clone(),
            });
        }
    }

    // Assign node numbers in order of first appearance among component pins.
    let mut nodes = vec![Node {
        name: "0".into(),
        labelled: false,
        tap: false,
    }];
    let mut node_of_root: HashMap<usize, NodeId> = HashMap::new();
    if let Some(g) = ground_root {
        node_of_root.insert(g, NodeId::GROUND);
    }
    let mut auto_index = 0;
    let mut pin_count_by_node: HashMap<NodeId, usize> = HashMap::new();
    let mut elements = Vec::new();

    for (c, entries) in schematic.components.iter().zip(&pin_entries) {
        // A junction only joins wires (done above); it is not a pin on a net.
        if matches!(c.kind, ComponentKind::Junction) {
            continue;
        }
        let mut element_nodes = Vec::with_capacity(entries.len());
        for &entry in entries {
            let root = dsu.find(entry);
            let node = *node_of_root.entry(root).or_insert_with(|| {
                let id = NodeId(nodes.len());
                let (name, labelled, tap) = match labels_by_root.get(&root) {
                    Some((name, tap)) => (name.clone(), true, *tap),
                    None => {
                        auto_index += 1;
                        (format!("N{auto_index:03}"), false, false)
                    }
                };
                nodes.push(Node {
                    name,
                    labelled,
                    tap,
                });
                id
            });
            *pin_count_by_node.entry(node).or_default() += 1;
            element_nodes.push(node);
        }
        if !matches!(c.kind, ComponentKind::Ground) {
            elements.push(Element {
                component: c.id,
                designator: c.designator.clone(),
                kind: c.kind.clone(),
                nodes: element_nodes,
            });
        }
    }

    let mut netlist = Netlist {
        nodes,
        elements,
        diagnostics: Vec::new(),
        sources: schematic.sources.clone(),
        temperature: schematic.temperature,
    };

    // Unconnected pins: a non-ground node touched by only one pin and not
    // labelled (a labelled stub is intentional, e.g. a probe point). Pins
    // that are often left unused, as on a real board, are not remarked on.
    let unused = netlist.unused_nets();
    for e in &netlist.elements {
        for (pin, node) in e.kind.pins().iter().zip(&e.nodes) {
            if !unused.contains(node)
                && !node.is_ground()
                && pin_count_by_node[node] == 1
                && !netlist.nodes[node.0].labelled
            {
                diagnostics.push(Diagnostic::UnconnectedPin {
                    component: e.component,
                    pin: pin.name.to_string(),
                });
            }
        }
    }

    // Model references.
    for e in &netlist.elements {
        let Some(model_name) = e.kind.model_name() else {
            continue;
        };
        let expected = match &e.kind {
            ComponentKind::Diode { .. } => ModelKind::Diode,
            ComponentKind::Bjt {
                polarity: Polarity::N,
                ..
            } => ModelKind::Npn,
            ComponentKind::Bjt {
                polarity: Polarity::P,
                ..
            } => ModelKind::Pnp,
            ComponentKind::Mosfet {
                polarity: Polarity::N,
                ..
            } => ModelKind::Nmos,
            ComponentKind::Mosfet {
                polarity: Polarity::P,
                ..
            } => ModelKind::Pmos,
            ComponentKind::Jfet {
                polarity: Polarity::N,
                ..
            } => ModelKind::Njf,
            ComponentKind::Jfet {
                polarity: Polarity::P,
                ..
            } => ModelKind::Pjf,
            _ => continue,
        };
        match schematic.models.get(model_name) {
            None => diagnostics.push(Diagnostic::MissingModel {
                component: e.component,
                model: model_name.to_string(),
            }),
            Some(m) if m.kind != expected => diagnostics.push(Diagnostic::WrongModelKind {
                component: e.component,
                model: model_name.to_string(),
                expected,
                found: m.kind,
            }),
            Some(_) => {}
        }
    }

    // Duplicate designators.
    let mut by_designator: BTreeMap<&str, Vec<ComponentId>> = BTreeMap::new();
    for e in &netlist.elements {
        if !e.designator.is_empty() {
            by_designator
                .entry(&e.designator)
                .or_default()
                .push(e.component);
        }
    }
    for (designator, components) in by_designator {
        if components.len() > 1 {
            diagnostics.push(Diagnostic::DuplicateDesignator {
                designator: designator.to_string(),
                components,
            });
        }
    }

    diagnostics.extend(netlist.behaviour_checks());
    netlist.diagnostics = diagnostics;
    netlist
}

impl Netlist {
    /// Mistakes that wire up fine but do not work: a shorted source, an LED
    /// with no resistor, logic inputs nothing drives.
    fn behaviour_checks(&self) -> Vec<Diagnostic> {
        use crate::schematic::PinDomain;
        let mut found = Vec::new();
        // Nets held by an ideal source, or ground.
        let mut held: HashSet<NodeId> = HashSet::from([NodeId::GROUND]);
        for e in &self.elements {
            if let ComponentKind::VoltageSource { .. } = e.kind {
                held.extend(e.nodes.iter().copied());
                if e.nodes.len() == 2 && e.nodes[0] == e.nodes[1] {
                    found.push(Diagnostic::ShortedSource {
                        component: e.component,
                    });
                }
            }
        }
        for e in &self.elements {
            if matches!(e.kind, ComponentKind::Led { .. })
                && e.nodes.len() == 2
                && e.nodes[0] != e.nodes[1]
                && e.nodes.iter().all(|n| held.contains(n))
            {
                found.push(Diagnostic::LedWithoutResistor {
                    component: e.component,
                });
            }
        }
        // Nets whose every pin is a logic input.
        let mut inputs: BTreeMap<NodeId, (usize, Vec<ComponentId>)> = BTreeMap::new();
        let mut others: HashSet<NodeId> = HashSet::new();
        for e in &self.elements {
            for (pin, &n) in e.kind.pins().iter().zip(&e.nodes) {
                if pin.domain == PinDomain::DigitalIn {
                    let entry = inputs.entry(n).or_default();
                    entry.0 += 1;
                    if !entry.1.contains(&e.component) {
                        entry.1.push(e.component);
                    }
                } else {
                    others.insert(n);
                }
            }
        }
        for (node, (pins, components)) in inputs {
            let alone = pins == 1 && !self.nodes[node.0].labelled;
            if !node.is_ground() && !others.contains(&node) && !alone {
                found.push(Diagnostic::FloatingInput { components });
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn behaviour(n: &Netlist) -> Vec<Diagnostic> {
        n.behaviour_checks()
    }

    fn vsource(v: f64) -> ComponentKind {
        ComponentKind::VoltageSource {
            waveform: crate::schematic::Waveform::Dc(v),
        }
    }

    fn led() -> ComponentKind {
        ComponentKind::Led {
            colour: crate::schematic::LedColour::Red,
        }
    }

    #[test]
    fn a_source_with_both_pins_on_one_net_is_shorted() {
        let n = NetlistBuilder::new()
            .element("V1", vsource(5.0), &["a", "a"])
            .element("R1", res(1e3), &["a", "0"])
            .build();
        assert!(matches!(
            behaviour(&n)[..],
            [Diagnostic::ShortedSource { .. }]
        ));
    }

    #[test]
    fn an_led_straight_across_a_supply_wants_a_resistor() {
        let bare = NetlistBuilder::new()
            .element("V1", vsource(5.0), &["in", "0"])
            .element("D1", led(), &["in", "0"])
            .build();
        assert!(matches!(
            behaviour(&bare)[..],
            [Diagnostic::LedWithoutResistor { .. }]
        ));
        let limited = NetlistBuilder::new()
            .element("V1", vsource(5.0), &["in", "0"])
            .element("R1", res(330.0), &["in", "mid"])
            .element("D1", led(), &["mid", "0"])
            .build();
        assert!(behaviour(&limited).is_empty());
    }

    #[test]
    fn logic_inputs_nothing_drives_are_floating() {
        let hc14 = ComponentKind::LogicIc {
            part: crate::schematic::LogicIc::Hc14,
        };
        let wired = |first: &str, extra: bool| {
            let mut b = NetlistBuilder::new();
            b.push(
                "U1",
                hc14.clone(),
                &[
                    first, "x", "0", "0", "0", "0", "y1", "y2", "y3", "y4", "y5", "y6",
                ],
            );
            if extra {
                b.push("R1", res(1e4), &["x", "0"]);
            }
            b.build()
        };
        let floating = wired("x", false);
        assert!(matches!(
            behaviour(&floating)[..],
            [Diagnostic::FloatingInput { .. }]
        ));
        assert!(behaviour(&wired("x", true)).is_empty());
    }

    /// Two resistors a side, tapped onto the two sides of a bus.
    fn bussed(names: [&str; 4]) -> Schematic {
        let mut s = Schematic::new();
        s.add_bus(Point::new(10, 0), Point::new(10, 20));
        for (i, name) in names.into_iter().enumerate() {
            let (side, y) = (if i < 2 { -1 } else { 1 }, 4 + 4 * i as i32);
            let r = ComponentKind::Resistor { resistance: 1e3 };
            let pin = Point::new(10 + 4 * side, y);
            s.add_component(r, Point::new(10 + 6 * side, y));
            s.add_wire(pin, Point::new(10, y));
            s.add_label(name, Point::new(10, y));
        }
        s
    }

    /// The node each resistor's pin facing the bus is on.
    fn facing(n: &Netlist) -> [NodeId; 4] {
        [0, 1, 2, 3].map(|i| n.elements[i].nodes[usize::from(i < 2)])
    }

    #[test]
    fn taps_of_a_name_on_one_bus_are_joined() {
        let s = bussed(["D0", "D1", "D1", "D0"]);
        let n = build_netlist(&s);
        let [a, b, c, d] = facing(&n);
        assert_eq!((a, b), (d, c));
        assert_ne!(a, b);
        assert_eq!(n.nodes[a.0].name, "D0");
        assert!(n.nodes[a.0].tap);
    }

    #[test]
    fn a_tap_is_not_joined_to_another_bus_or_a_plain_label() {
        let mut s = Schematic::new();
        for x in [0, 20] {
            s.add_bus(Point::new(x, 0), Point::new(x, 10));
            for y in [2, 6] {
                let r = ComponentKind::Resistor { resistance: 1e3 };
                s.add_component(r, Point::new(x + 6, y));
                s.add_wire(Point::new(x + 4, y), Point::new(x, y));
                s.add_label("D0", Point::new(x, y));
            }
        }
        let r = ComponentKind::Resistor { resistance: 1e3 };
        s.add_component(r, Point::new(42, 0));
        s.add_label("D0", Point::new(40, 0));
        let n = build_netlist(&s);
        let node = |i: usize| n.elements[i].nodes[0];
        assert_eq!(node(0), node(1));
        assert_eq!(node(2), node(3));
        assert!(node(0) != node(2) && node(4) != node(0) && node(4) != node(2));
        let names: Vec<&str> = [0, 2, 4].map(|i| n.nodes[node(i).0].name.as_str()).to_vec();
        assert_eq!(names, ["D0_2", "D0_3", "D0"]);
        assert!(
            !n.diagnostics
                .iter()
                .any(|d| matches!(d, Diagnostic::LoneBusTap { .. }))
        );
    }

    #[test]
    fn a_tap_without_a_partner_is_pointed_out() {
        let mut s = Schematic::new();
        s.add_bus(Point::new(0, 0), Point::new(0, 10));
        s.add_label("D0", Point::new(0, 2));
        let n = build_netlist(&s);
        assert!(
            n.diagnostics
                .contains(&Diagnostic::LoneBusTap { name: "D0".into() })
        );
        // Touching segments are one bus.
        s.add_bus(Point::new(0, 10), Point::new(8, 10));
        s.add_label("D0", Point::new(5, 10));
        assert!(
            !build_netlist(&s)
                .diagnostics
                .iter()
                .any(|d| matches!(d, Diagnostic::LoneBusTap { .. }))
        );
    }
    use crate::models::DeviceModel;
    use crate::schematic::{Rotation, Waveform};

    fn res(r: f64) -> ComponentKind {
        ComponentKind::Resistor { resistance: r }
    }

    /// V1 (vertical, + at top) with two horizontal resistors to ground.
    ///
    /// ```text
    ///   (0,-2)---R1---(6,-2)---R2---(10,-2)
    ///     V1                            |
    ///   (0,2)------------GND--------(10,2)
    /// ```
    fn divider() -> Schematic {
        let mut s = Schematic::new();
        s.add_component(
            ComponentKind::VoltageSource {
                waveform: Waveform::Dc(10.0),
            },
            Point::new(0, 0),
        );
        s.add_component(res(1e3), Point::new(4, -2)); // pins (2,-2) (6,-2)
        s.add_component(res(1e3), Point::new(8, -2)); // pins (6,-2) (10,-2)
        s.add_component(ComponentKind::Ground, Point::new(5, 2));
        s.add_wire(Point::new(0, -2), Point::new(2, -2));
        s.add_wire(Point::new(10, -2), Point::new(10, 2));
        s.add_wire(Point::new(0, 2), Point::new(10, 2)); // ground at (5,2) is a T-junction
        s
    }

    #[test]
    fn every_wire_still_takes_up_the_points_inside_it() {
        use crate::schematic::Schematic;
        // Straight and sloping wires, each with a point inside it and one just
        // past its end.
        for (a, b, inside, outside) in [
            ((0, 0), (10, 0), (4, 0), (11, 0)),
            ((10, 0), (0, 0), (9, 0), (-1, 0)),
            ((3, -5), (3, 5), (3, 0), (3, 6)),
            ((0, 0), (6, 6), (3, 3), (7, 7)),
            ((0, 0), (2, 0), (1, 0), (3, 0)),
        ] {
            let mut s = Schematic::new();
            let point = |(x, y): (i32, i32)| Point::new(x, y);
            s.add_wire(point(a), point(b));
            s.add_label("wire", point(a));
            let r = ComponentKind::Resistor { resistance: 1.0 };
            let near = s.add_component(r.clone(), point(inside) + Point::new(2, 0));
            let far = s.add_component(r, point(outside) + Point::new(2, 0));
            let netlist = build_netlist(&s);
            let net = |id| {
                let element = netlist.elements.iter().find(|e| e.component == id);
                &netlist.nodes[element.unwrap().nodes[0].0].name
            };
            assert_eq!(net(near), "wire", "{a:?} {b:?}");
            assert_ne!(net(far), "wire", "{a:?} {b:?}");
        }
    }

    #[test]
    fn only_a_half_connected_led_of_a_display_is_remarked_on() {
        let mut s = Schematic::new();
        let colour = crate::schematic::LedColour::Red;
        let id = s.add_component(ComponentKind::LedBar { colour }, Point::new(0, 0));
        // On its own: nothing to say about any of its twenty pins.
        let n = build_netlist(&s);
        let unconnected = |n: &Netlist| -> Vec<String> {
            n.diagnostics
                .iter()
                .filter_map(|d| match d {
                    Diagnostic::UnconnectedPin { component, pin } if *component == id => {
                        Some(pin.clone())
                    }
                    _ => None,
                })
                .collect()
        };
        assert!(unconnected(&n).is_empty(), "{:?}", n.diagnostics);
        assert_eq!(n.unused_nets().len(), 20);

        // LED 1's cathode grounded and its anode forgotten.
        s.add_component(ComponentKind::Ground, Point::new(4, -9));
        let n = build_netlist(&s);
        assert_eq!(unconnected(&n), ["A1"]);
        assert_eq!(n.unused_nets().len(), 18);
    }

    #[test]
    fn a_digits_decimal_point_may_be_left_open_but_not_its_other_pins() {
        use crate::schematic::{CommonPin, LedColour};
        for common in CommonPin::ALL {
            let mut s = Schematic::new();
            let colour = LedColour::Red;
            let kind = ComponentKind::SevenSegment { colour, common };
            let id = s.add_component(kind.clone(), Point::new(0, 0));
            let open = |s: &Schematic| -> Vec<String> {
                build_netlist(s)
                    .diagnostics
                    .into_iter()
                    .filter_map(|d| match d {
                        Diagnostic::UnconnectedPin { component, pin } if component == id => {
                            Some(pin)
                        }
                        _ => None,
                    })
                    .collect()
            };
            // On its own, nothing to say.
            assert!(open(&s).is_empty(), "{:?}", open(&s));
            // Segments a to g labelled: only the common pin is missing.
            for (pin, at) in kind.pins().iter().zip(0..).take(7) {
                s.add_label(format!("S{at}"), pin.offset);
            }
            assert_eq!(open(&s), ["COM"]);
            s.add_component(ComponentKind::Ground, Point::new(6, 0));
            assert!(open(&s).is_empty(), "{:?}", open(&s));
            // The decimal point alone needs the common pin too, and a missing
            // letter segment is remarked on.
            s.labels.pop();
            assert_eq!(open(&s), ["g"]);
        }
    }

    #[test]
    fn a_four_digit_display_wants_every_digit_pin_but_not_the_point() {
        use crate::schematic::{CommonPin, LedColour};
        for common in CommonPin::ALL {
            let mut s = Schematic::new();
            let colour = LedColour::Red;
            let kind = ComponentKind::FourDigit { colour, common };
            s.add_component(kind.clone(), Point::new(0, 0));
            assert!(build_netlist(&s).diagnostics.len() <= 1);
            // Segments a to g and the first two digits are joined.
            for (n, pin) in kind.pins().iter().enumerate() {
                if n < 7 || n == 8 || n == 9 {
                    s.add_label(format!("N{n}"), pin.offset);
                }
            }
            let open: Vec<String> = build_netlist(&s)
                .diagnostics
                .into_iter()
                .filter_map(|d| match d {
                    Diagnostic::UnconnectedPin { pin, .. } => Some(pin),
                    _ => None,
                })
                .collect();
            assert_eq!(open, ["D3", "D4"], "{common:?}");
        }
    }

    #[test]
    fn voltage_divider_connectivity() {
        let n = build_netlist(&divider());
        assert!(n.diagnostics.is_empty(), "{:?}", n.diagnostics);
        assert_eq!(n.nodes.len(), 3); // ground, top, middle
        let v1 = n.element("V1").unwrap();
        let r1 = n.element("R1").unwrap();
        let r2 = n.element("R2").unwrap();
        assert_eq!(v1.nodes[1], NodeId::GROUND);
        assert_eq!(v1.nodes[0], r1.nodes[0]);
        assert_eq!(r1.nodes[1], r2.nodes[0]);
        assert_eq!(r2.nodes[1], NodeId::GROUND);
        assert_ne!(r1.nodes[0], r1.nodes[1]);
    }

    #[test]
    fn labels_name_and_join_nets() {
        let mut s = divider();
        s.add_label("VOUT", Point::new(6, -2));
        // A separate resistor tied to VOUT purely by label.
        s.add_component(res(10e3), Point::new(20, 0)); // pins (18,0) (22,0)
        s.add_label("VOUT", Point::new(18, 0));
        s.add_component(ComponentKind::Ground, Point::new(22, 0));
        let n = build_netlist(&s);
        assert!(n.diagnostics.is_empty(), "{:?}", n.diagnostics);
        let vout = n.node_by_name("VOUT").unwrap();
        assert_eq!(n.element("R1").unwrap().nodes[1], vout);
        assert_eq!(n.element("R3").unwrap().nodes[0], vout);
        assert_eq!(n.element("R3").unwrap().nodes[1], NodeId::GROUND);
    }

    #[test]
    fn crossing_wires_do_not_connect() {
        let mut s = Schematic::new();
        s.add_component(ComponentKind::Ground, Point::new(0, 10));
        s.add_component(res(1.0), Point::new(-7, 0)); // pins (-9,0) (-5,0)
        let r2 = s.add_component(res(1.0), Point::new(0, -7));
        s.component_mut(r2).unwrap().rotation = Rotation::R90; // pins (0,-9) (0,-5)
        // Horizontal wire from R1 and vertical wire from R2 to ground cross at (0,0).
        s.add_wire(Point::new(-5, 0), Point::new(5, 0));
        s.add_wire(Point::new(0, -5), Point::new(0, 10));
        let n = build_netlist(&s);
        let r1 = n.element("R1").unwrap();
        let r2 = n.element("R2").unwrap();
        assert_eq!(r2.nodes[1], NodeId::GROUND);
        assert_ne!(
            r1.nodes[1],
            NodeId::GROUND,
            "crossing wires must not connect"
        );
    }

    #[test]
    fn a_junction_connects_crossing_wires() {
        let mut s = Schematic::new();
        s.add_component(ComponentKind::Ground, Point::new(0, 10));
        s.add_component(res(1.0), Point::new(-7, 0)); // pins (-9,0) (-5,0)
        let r2 = s.add_component(res(1.0), Point::new(0, -7));
        s.component_mut(r2).unwrap().rotation = Rotation::R90; // pins (0,-9) (0,-5)
        s.add_wire(Point::new(-5, 0), Point::new(5, 0));
        s.add_wire(Point::new(0, -5), Point::new(0, 10));
        // A junction away from the crossing changes nothing.
        let j = s.add_component(ComponentKind::Junction, Point::new(3, 0));
        let n = build_netlist(&s);
        assert_ne!(n.element("R1").unwrap().nodes[1], NodeId::GROUND);
        // Moved onto the crossing, it joins the two wires.
        s.component_mut(j).unwrap().position = Point::new(0, 0);
        let n = build_netlist(&s);
        assert_eq!(n.element("R1").unwrap().nodes[1], NodeId::GROUND);
        assert_eq!(n.element("R2").unwrap().nodes[1], NodeId::GROUND);
        // It is not an element, has no designator, and raises no warnings
        // about itself.
        assert!(n.elements.iter().all(|e| !e.designator.is_empty()));
        assert_eq!(n.elements.len(), 2);
        assert!(
            n.diagnostics.iter().all(
                |d| !matches!(d, Diagnostic::UnconnectedPin { component, .. } if *component == j)
            ),
            "{:?}",
            n.diagnostics
        );
    }

    #[test]
    fn a_junction_does_not_hide_a_dangling_pin() {
        let mut s = Schematic::new();
        s.add_component(ComponentKind::Ground, Point::new(0, 4));
        s.add_component(res(1.0), Point::new(0, 0)); // pins (-2,0) (2,0)
        s.add_wire(Point::new(2, 0), Point::new(6, 0));
        s.add_wire(Point::new(-2, 0), Point::new(-2, 2));
        s.add_wire(Point::new(-2, 2), Point::new(0, 4));
        s.add_component(ComponentKind::Junction, Point::new(4, 0));
        let n = build_netlist(&s);
        // R1's right pin only reaches a wire with a junction on it: still unconnected.
        assert!(
            n.diagnostics
                .iter()
                .any(|d| matches!(d, Diagnostic::UnconnectedPin { pin, .. } if pin == "n")),
            "{:?}",
            n.diagnostics
        );
    }

    #[test]
    fn missing_ground_and_unconnected_pins() {
        let mut s = Schematic::new();
        s.add_component(res(1.0), Point::new(0, 0));
        let n = build_netlist(&s);
        assert!(n.has_errors());
        assert!(n.diagnostics.contains(&Diagnostic::NoGround));
        let unconnected = n
            .diagnostics
            .iter()
            .filter(|d| matches!(d, Diagnostic::UnconnectedPin { .. }))
            .count();
        assert_eq!(unconnected, 2);
    }

    #[test]
    fn model_checks() {
        let mut s = divider();
        s.add_component(
            ComponentKind::Bjt {
                polarity: Polarity::N,
                model: "Q1MOD".into(),
            },
            Point::new(30, 0),
        );
        s.add_component(
            ComponentKind::Diode { model: "DX".into() },
            Point::new(40, 0),
        );
        s.models.insert(DeviceModel::new("q1mod", ModelKind::Pnp));
        let n = build_netlist(&s);
        assert!(n.has_errors());
        assert!(n.diagnostics.iter().any(|d| matches!(
            d,
            Diagnostic::WrongModelKind {
                expected: ModelKind::Npn,
                found: ModelKind::Pnp,
                ..
            }
        )));
        assert!(
            n.diagnostics
                .iter()
                .any(|d| matches!(d, Diagnostic::MissingModel { model, .. } if model == "DX"))
        );
    }

    #[test]
    fn conflicting_labels_and_duplicates() {
        let mut s = divider();
        s.add_label("A", Point::new(6, -2));
        s.add_label("B", Point::new(6, -2));
        s.components[1].designator = "R2".into();
        let n = build_netlist(&s);
        assert!(!n.has_errors());
        assert!(n.diagnostics.contains(&Diagnostic::ConflictingLabels {
            names: vec!["A".into(), "B".into()]
        }));
        assert!(n.node_by_name("A").is_some());
        assert!(n
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::DuplicateDesignator { designator, .. } if designator == "R2")));
    }
}
