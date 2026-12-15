//! Parts made from a SPICE subcircuit: choosing one from a file, and the list
//! of the user's own parts kept in the settings.

use std::sync::Arc;

use dunbrec_core::subcircuit::Subcircuit;
use egui::{Context, ScrollArea};

use crate::dialog::{self, Dialog};

/// The most parts kept in the settings: the oldest go first.
pub(crate) const MOST_KEPT: usize = 100;

/// Put `part` among `parts`, in place of one of its name.
pub(crate) fn keep(parts: &mut Vec<Arc<Subcircuit>>, part: Arc<Subcircuit>) {
    parts.retain(|p| !p.name.eq_ignore_ascii_case(&part.name));
    parts.push(part);
    if parts.len() > MOST_KEPT {
        parts.remove(0);
    }
}

/// A file with several subcircuits, and which of them the user is choosing.
pub(crate) struct Choice {
    pub text: String,
    names: Vec<(String, usize)>,
    selected: usize,
}

/// How the choice was left.
pub(crate) enum Answer {
    /// This subcircuit of the file.
    Take(String),
    Cancel,
}

impl Choice {
    pub(crate) fn new(text: String, names: Vec<(String, usize)>) -> Self {
        Self {
            text,
            names,
            selected: 0,
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context) -> Option<Answer> {
        let answer = Dialog {
            id: "subcircuit_choice",
            kind: dialog::Kind::Question,
            title: "Which subcircuit?",
            buttons: &["Add part", "Cancel"],
            default: 0,
            cancel: Some(1),
        }
        .show_wide(ctx, 420.0, |ui| {
            dialog::paragraph(
                ui,
                "The file defines several. Choose the one to make a part of.",
            );
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for (i, (name, pins)) in self.names.iter().enumerate() {
                    let label = format!("{name}   ({pins} pins)");
                    if ui.selectable_label(self.selected == i, label).clicked() {
                        self.selected = i;
                    }
                }
            });
        })?;
        Some(if answer == 0 {
            Answer::Take(self.names[self.selected].0.clone())
        } else {
            Answer::Cancel
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use dunbrec_core::{ComponentKind as K, ModelLibrary, NetlistBuilder, Waveform};
    use dunbrec_io::spice::{import_subcircuit, subcircuit_names};
    use dunbrec_sim::{Circuit, operating_point};

    const FILE: &str = "\
.subckt half top mid
* two resistors, one inside another subcircuit
X1 top mid leg
R2 mid 0 3k
.ends half
.subckt leg a b
R1 a b 1k
.ends
.subckt clamp in out
D1 in out DCL
R1 out 0 10k
.model DCL D(IS=1e-14 N=1.0)
.ends clamp
";

    fn solve(part: K, supply: f64, other: &[&str]) -> dunbrec_sim::OperatingPoint {
        let netlist = NetlistBuilder::new()
            .element(
                "V1",
                K::VoltageSource {
                    waveform: Waveform::Dc(supply),
                },
                &["in", "0"],
            )
            .element("U1", part, other)
            .build();
        let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
        operating_point(&circuit).unwrap()
    }

    #[test]
    fn a_file_lists_its_subcircuits() {
        assert_eq!(
            subcircuit_names(FILE),
            [
                ("half".to_string(), 2),
                ("leg".to_string(), 2),
                ("clamp".to_string(), 2)
            ]
        );
        // A model file may start with its subcircuit, with no title line.
        assert_eq!(
            subcircuit_names(".subckt a x y\nR1 x y 1\n.ends\n").len(),
            1
        );
    }

    #[test]
    fn a_part_runs_the_circuit_inside_it_with_nested_subcircuits_flattened() {
        let part = import_subcircuit(FILE, Some("half")).unwrap();
        assert_eq!(part.ports, ["top", "mid"]);
        assert_eq!(part.elements.len(), 2);
        // The pieces of the nested one are inside too, and the file's text is
        // kept with the subcircuit it calls first.
        assert!(part.spice.find(".subckt leg").unwrap() < part.spice.find(".subckt half").unwrap());
        let op = solve(K::Subcircuit(Arc::new(part)), 12.0, &["in", "mid"]);
        let mid = op.voltage_by_name("mid").unwrap();
        assert!((mid - 9.0).abs() < 1e-6, "{mid}");
    }

    #[test]
    fn the_models_a_part_uses_go_with_it() {
        let part = import_subcircuit(FILE, Some("clamp")).unwrap();
        assert!(part.models.get("DCL").is_some());
        let op = solve(K::Subcircuit(Arc::new(part)), 5.0, &["in", "out"]);
        let out = op.voltage_by_name("out").unwrap();
        assert!((4.2..4.5).contains(&out), "{out}");
    }

    #[test]
    fn a_part_replaces_one_of_its_name_and_the_oldest_go() {
        let mut mine = Vec::new();
        let a = Arc::new(import_subcircuit(FILE, Some("half")).unwrap());
        let b = Arc::new(import_subcircuit(FILE, Some("clamp")).unwrap());
        super::keep(&mut mine, a.clone());
        super::keep(&mut mine, b);
        super::keep(&mut mine, a);
        assert_eq!(
            mine.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["clamp", "half"]
        );
        for i in 0..super::MOST_KEPT + 5 {
            let mut p = (*mine[0]).clone();
            p.name = format!("p{i}");
            super::keep(&mut mine, Arc::new(p));
        }
        assert_eq!(mine.len(), super::MOST_KEPT);
        assert_eq!(
            mine.last().unwrap().name,
            format!("p{}", super::MOST_KEPT + 4)
        );
    }

    #[test]
    fn a_missing_or_unreadable_subcircuit_is_said() {
        assert!(import_subcircuit(FILE, Some("nothing")).is_err());
        assert!(import_subcircuit("title\nR1 a b 1k\n", None).is_err());
    }

    #[test]
    fn a_part_survives_saving_and_is_exported() {
        let part = import_subcircuit(FILE, Some("clamp")).unwrap();
        let mut s = dunbrec_core::Schematic::new();
        s.add_component(
            K::Subcircuit(Arc::new(part.clone())),
            dunbrec_core::Point::new(0, 0),
        );
        // Ground on its output pin, so that the circuit can be exported.
        s.add_component(K::Ground, dunbrec_core::Point::new(5, 0));
        let text = dunbrec_io::dbr::to_string(&s).unwrap();
        let back = dunbrec_io::dbr::from_str(&text).unwrap();
        let K::Subcircuit(again) = &back.components[0].kind else {
            panic!("{text}")
        };
        assert_eq!(**again, part);
        assert_eq!(again.pins().len(), 2);
        let spice = dunbrec_io::spice_export::export(&back, "t", &[]).unwrap();
        assert!(spice.contains(".subckt clamp in out"), "{spice}");
        assert!(spice.contains("XU1 ") || spice.contains("X1 "), "{spice}");
        assert!(spice.contains(".model DCL"), "{spice}");
    }
}
