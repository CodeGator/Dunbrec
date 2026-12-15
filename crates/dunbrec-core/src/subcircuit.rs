//! Parts the user defines from a SPICE subcircuit: a chip with the pins the
//! subcircuit names, a symbol made for it, and the circuit inside, which the
//! simulator runs as it runs the circuit inside any other chip.
//!
//! A placed part holds its whole definition, so a circuit file needs no
//! library beside it, and changing a definition later means replacing it in
//! each place it is used.
//!
//! Pins and node names have to be `&'static str` (as those of the built-in
//! chips are), so the names a definition brings are interned: kept for as long
//! as the program runs, and only up to [`INTERN_LIMIT`] bytes in all, so that
//! circuit files cannot use up memory with them.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::models::ModelLibrary;
use crate::schematic::Point;
use crate::schematic::{ComponentKind, PinDef, PinDomain};

/// The most pins a part may have.
pub const MAX_PORTS: usize = 64;
/// The most elements inside a part.
pub const MAX_ELEMENTS: usize = 2000;
/// The longest a pin, net or element name may be.
const MAX_NAME: usize = 48;
/// The most text of names kept for as long as the program runs.
const INTERN_LIMIT: usize = 4 << 20;

static INTERNED: Mutex<(usize, Option<HashSet<&'static str>>)> = Mutex::new((0, None));

/// `text` as a string that lasts as long as the program, one copy for all
/// the times it is asked for. Past the limit, "?" is all that is given.
pub fn intern(text: &str) -> &'static str {
    let Ok(mut guard) = INTERNED.lock() else {
        return "?";
    };
    let (used, set) = &mut *guard;
    let set = set.get_or_insert_with(HashSet::new);
    if let Some(&found) = set.get(text) {
        return found;
    }
    if *used + text.len() > INTERN_LIMIT {
        return "?";
    }
    *used += text.len();
    let kept: &'static str = Box::leak(text.to_string().into_boxed_str());
    set.insert(kept);
    kept
}

/// One element inside a part. Its nodes are the part's pins, `"0"` (ground)
/// or nets inside; the name starts with the SPICE type letter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubcircuitElement {
    pub name: String,
    pub kind: ComponentKind,
    pub nodes: Vec<String>,
}

/// What the part looks like and how it is wired, worked out once.
#[derive(Debug, Clone, Copy)]
struct Shape {
    pins: &'static [PinDef],
    ports: &'static [&'static str],
}

/// A part made from a SPICE subcircuit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subcircuit {
    /// The subcircuit's name, which is the part's.
    pub name: String,
    /// Its pins, in the order the subcircuit lists them.
    pub ports: Vec<String>,
    pub elements: Vec<SubcircuitElement>,
    /// The models its elements use.
    #[serde(default)]
    pub models: ModelLibrary,
    /// The subcircuit as it was written, which SPICE export writes again.
    #[serde(default)]
    pub spice: String,
    #[serde(skip)]
    shape: OnceLock<Shape>,
}

impl PartialEq for Subcircuit {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.ports == other.ports
            && self.elements == other.elements
            && self.models == other.models
            && self.spice == other.spice
    }
}

/// Whether a pin's name says it is an output, which stands on the right:
/// "out", "out1", "vo", "y", "q", "q2".
fn is_output(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let numbered = |stem: &str| {
        n.strip_prefix(stem)
            .is_some_and(|r| r.chars().all(|c| c.is_ascii_digit()))
    };
    n.starts_with("out") || ["vo", "y", "q", "o", "dout"].into_iter().any(numbered)
}

impl Subcircuit {
    pub fn new(
        name: impl Into<String>,
        ports: Vec<String>,
        elements: Vec<SubcircuitElement>,
        models: ModelLibrary,
        spice: String,
    ) -> Self {
        Self {
            name: name.into(),
            ports,
            elements,
            models,
            spice,
            shape: OnceLock::new(),
        }
    }

    /// Whether what was read from a file or a netlist can be used.
    ///
    /// # Errors
    ///
    /// The first reason it cannot.
    pub fn check(&self) -> Result<(), &'static str> {
        let name_ok =
            |n: &str| !n.is_empty() && n.len() <= MAX_NAME && !n.contains(char::is_whitespace);
        if !name_ok(&self.name) {
            return Err("a subcircuit's name is empty, too long or has a space in it");
        }
        if self.ports.is_empty() || self.ports.len() > MAX_PORTS {
            return Err("a subcircuit has no pins or too many");
        }
        let mut seen = HashSet::new();
        if !self
            .ports
            .iter()
            .all(|p| name_ok(p) && seen.insert(p.to_ascii_lowercase()))
        {
            return Err("a subcircuit's pins are not all named, or two have the same name");
        }
        if self.elements.len() > MAX_ELEMENTS {
            return Err("a subcircuit has too many parts inside it");
        }
        for e in &self.elements {
            if matches!(e.kind, ComponentKind::Subcircuit(_)) {
                return Err("a subcircuit holds another, which is not supported");
            }
            if e.nodes.len() != e.kind.pins().len() || !e.nodes.iter().all(|n| name_ok(n)) {
                return Err("a part inside a subcircuit is wired wrongly");
            }
            if !name_ok(&e.name) {
                return Err("a part inside a subcircuit has no name or one that is too long");
            }
        }
        Ok(())
    }

    fn shape(&self) -> &Shape {
        self.shape.get_or_init(|| {
            let ports: Vec<&'static str> = self.ports.iter().map(|p| intern(p)).collect();
            Shape {
                pins: Box::leak(layout(&ports).into_boxed_slice()),
                ports: Box::leak(ports.into_boxed_slice()),
            }
        })
    }

    /// The pins of the part, laid out as the sides of a box.
    pub fn pins(&self) -> &'static [PinDef] {
        self.shape().pins
    }

    /// The names of the pins, for the circuit inside.
    pub fn port_names(&self) -> &'static [&'static str] {
        self.shape().ports
    }
}

/// Pins down the two sides of a box: outputs on the right, the rest on the
/// left, or half and half if all are of one kind.
fn layout(ports: &[&'static str]) -> Vec<PinDef> {
    let mut right: Vec<bool> = ports.iter().map(|p| is_output(p)).collect();
    let on_right = right.iter().filter(|r| **r).count();
    if on_right == 0 || on_right == ports.len() {
        let half = ports.len().div_ceil(2);
        right = (0..ports.len()).map(|i| i >= half).collect();
    }
    let rows = |side: bool| right.iter().filter(|r| **r == side).count() as i32;
    let reach = {
        let longest = ports.iter().map(|p| p.chars().count()).max().unwrap_or(0) as i32;
        5 + (longest - 4).max(0)
    };
    let (mut left_at, mut right_at) = (0, 0);
    ports
        .iter()
        .zip(&right)
        .map(|(&name, &is_right)| {
            let (side, at, n) = if is_right {
                (1, &mut right_at, rows(true))
            } else {
                (-1, &mut left_at, rows(false))
            };
            // Two to a row, centred on the middle of the box.
            let y = 2 * *at - (n - 1);
            *at += 1;
            PinDef {
                name,
                offset: Point::new(side * reach, y),
                domain: PinDomain::Analog,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ports(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn part(names: &[&str]) -> Subcircuit {
        Subcircuit::new(
            "X",
            ports(names),
            Vec::new(),
            ModelLibrary::new(),
            String::new(),
        )
    }

    #[test]
    fn outputs_stand_on_the_right_and_the_rest_on_the_left() {
        let p = part(&["in+", "in-", "vcc", "out"]);
        let pins = p.pins();
        assert_eq!(
            pins.iter().map(|d| d.name).collect::<Vec<_>>(),
            ["in+", "in-", "vcc", "out"]
        );
        assert!(pins[..3].iter().all(|d| d.offset.x < 0));
        assert!(pins[3].offset.x > 0);
        // Rows are two apart, centred.
        assert_eq!(pins[0].offset.y, -2);
        assert_eq!(pins[2].offset.y, 2);
        assert_eq!(pins[3].offset.y, 0);
    }

    #[test]
    fn pins_with_no_outputs_are_split_in_half() {
        let p = part(&["a", "b", "c", "d", "e"]);
        let left = p.pins().iter().filter(|d| d.offset.x < 0).count();
        assert_eq!((left, p.pins().len() - left), (3, 2));
    }

    #[test]
    fn long_pin_names_widen_the_box() {
        let narrow = part(&["a", "b"]);
        let wide = part(&["enable_bar", "b"]);
        assert!(wide.pins()[0].offset.x.abs() > narrow.pins()[0].offset.x.abs());
    }

    #[test]
    fn names_are_kept_once() {
        assert!(std::ptr::eq(intern("net_a"), intern("net_a")));
    }

    #[test]
    fn a_definition_is_checked() {
        assert!(part(&["a", "b"]).check().is_ok());
        assert!(part(&[]).check().is_err());
        assert!(part(&["a", "A"]).check().is_err());
        let mut bad = part(&["a"]);
        bad.name = "two words".into();
        assert!(bad.check().is_err());
        let mut wired = part(&["a", "b"]);
        wired.elements.push(SubcircuitElement {
            name: "R1".into(),
            kind: ComponentKind::Resistor { resistance: 1e3 },
            nodes: vec!["a".into()],
        });
        assert!(wired.check().is_err());
    }
}
