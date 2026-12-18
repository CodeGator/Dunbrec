//! Opening, importing, exporting and saving.

use super::*;
use dunbrec_core::files::{MOST_CIRCUIT, read_text};
use dunbrec_io::tidy;

impl DunbrecApp {
    // ------------------------------------------------------- files ---

    pub(super) fn index_of(&self, id: u32) -> Option<usize> {
        self.open_ids().iter().position(|&open| open == id)
    }

    /// The ids of the open circuits, in the order they are held.
    pub(super) fn open_ids(&self) -> Vec<u32> {
        if self.circuit_open {
            self.circuits.iter().map(|c| c.id).collect()
        } else {
            Vec::new()
        }
    }

    /// Whether a program file open by itself is the tab in front, so that
    /// there is no circuit for the circuit's commands to act on.
    pub(super) fn program_in_front(&self) -> bool {
        self.circuit_open && self.active().is_program()
    }

    /// Whether a circuit is the tab in front.
    pub(super) fn circuit_in_front(&self) -> bool {
        self.circuit_open
            && !self.active().is_program()
            && !dock::calculators_in_front(&self.dock)
            && !dock::quizzes_in_front(&self.dock)
    }

    /// The open circuits (and program files) that have unsaved changes.
    pub(super) fn dirty_circuits(&self) -> Vec<usize> {
        (0..self.open_ids().len())
            .filter(|&i| self.circuits[i].doc.is_dirty())
            .collect()
    }

    /// The circuits whose unsaved changes `action` would throw away. Opening
    /// something adds a tab, so it throws nothing away.
    pub(super) fn at_risk(&self, action: &Pending) -> Vec<usize> {
        match action {
            Pending::CloseCircuit(id) => self
                .index_of(*id)
                .filter(|&i| self.circuits[i].doc.is_dirty())
                .into_iter()
                .collect(),
            Pending::CloseProject
            | Pending::CloseAll
            | Pending::SwitchProject(_)
            | Pending::Tour
            | Pending::Quit
            | Pending::Update => self.dirty_circuits(),
            Pending::CloseOthers(keep) => {
                let mut dirty = self.dirty_circuits();
                dirty.retain(|&i| self.circuits[i].id != *keep);
                dirty
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn request(&mut self, action: Pending) {
        if self.at_risk(&action).is_empty() {
            self.perform(action);
            return;
        }
        // The circuit asked about is the one to look at.
        if let Pending::CloseCircuit(id) = action
            && let Some(index) = self.index_of(id)
        {
            self.switch_to(index);
        }
        self.pending = Some(action);
    }

    pub(super) fn perform(&mut self, action: Pending) {
        match action {
            Pending::Open => {
                let picked = rfd::FileDialog::new()
                    .add_filter("Dunbrec schematic", &["dbr"])
                    .pick_file();
                if let Some(path) = picked {
                    self.open_path(path);
                }
            }
            Pending::OpenPath(path) => self.open_path(path),
            Pending::Example(i) => {
                if let Some(ex) = examples().get(i) {
                    let mut circuit = OpenCircuit::new(Document::new((ex.build)(), None));
                    circuit.title = Some(ex.name.to_string());
                    self.add_circuit(circuit);
                }
            }
            Pending::ImportSpice | Pending::ImportKicad => self.import(action),
            Pending::CloseProject => self.close_project(),
            Pending::CloseCircuit(id) => {
                if let Some(index) = self.index_of(id) {
                    self.close_circuit_at(index);
                }
            }
            Pending::CloseAll => self.close_all_circuits(),
            Pending::CloseOthers(keep) => self.close_other_circuits(keep),
            Pending::SwitchProject(to) => {
                self.close_project();
                self.go_to_project(to);
            }
            Pending::Tour => {
                self.close_project();
                self.begin_tour();
            }
            Pending::Quit => {
                self.allow_close = true;
            }
            Pending::Update => self.install_update(),
        }
    }

    /// Ask for a SPICE file and make a part of a subcircuit in it, which goes
    /// among the user's parts and is picked up for placing.
    pub(super) fn add_part_from_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "SPICE models",
                &[
                    "lib", "sub", "mod", "cir", "sp", "spi", "spice", "net", "ckt", "txt",
                ],
            )
            .add_filter("All files", &["*"])
            .pick_file()
        else {
            return;
        };
        let text = match read_text(&path, MOST_CIRCUIT) {
            Ok(t) => t,
            Err(e) => {
                self.message = Some(Message::file_error("Could not read the file", &path, e));
                return;
            }
        };
        let names = dunbrec_io::spice::subcircuit_names(&text);
        match names.len() {
            0 => {
                self.message = Some(Message::error(
                    "No subcircuit in the file",
                    "A part is made from a .subckt definition, and this file has none.",
                ));
            }
            1 => self.make_part(&text, &names[0].0),
            _ => self.part_choice = Some(crate::user_parts::Choice::new(text, names)),
        }
    }

    /// Make the part called `name` of the SPICE `text`.
    pub(super) fn make_part(&mut self, text: &str, name: &str) {
        match dunbrec_io::spice::import_subcircuit(text, Some(name)) {
            Ok(part) => {
                let part = std::sync::Arc::new(part);
                crate::user_parts::keep(&mut self.settings.my_parts, part.clone());
                if self.circuit_in_front() {
                    self.active_mut().canvas.tool = crate::canvas::Tool::Place {
                        kind: dunbrec_core::ComponentKind::Subcircuit(part),
                        rotation: dunbrec_core::Rotation::R0,
                        mirrored: false,
                    };
                }
            }
            Err(e) => {
                self.message = Some(Message::error(
                    "Could not make a part of the subcircuit",
                    e.to_string(),
                ));
            }
        }
    }

    /// Import a SPICE netlist or KiCad schematic as a new, unsaved document.
    pub(super) fn import(&mut self, action: Pending) {
        let (filter, extensions): (&str, &[&str]) = match action {
            Pending::ImportKicad => ("KiCad schematic", &["kicad_sch"]),
            _ => (
                "SPICE netlist",
                &["cir", "sp", "spi", "spice", "net", "ckt", "txt"],
            ),
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter(filter, extensions)
            .pick_file()
        else {
            return;
        };
        let text = match read_text(&path, MOST_CIRCUIT) {
            Ok(t) => t,
            Err(e) => {
                self.message = Some(Message::file_error("Could not read the file", &path, e));
                return;
            }
        };
        let result = match action {
            Pending::ImportKicad => dunbrec_io::kicad::import(&text)
                .map(|imp| (imp.draw(), imp.parts.len(), imp.warnings))
                .map_err(|e| e.to_string()),
            _ => dunbrec_io::spice::import(&text)
                .map(|imp| {
                    let mut notes = imp.warnings.clone();
                    if !imp.directives.is_empty() {
                        notes.push(format!(
                            "Analysis commands in the file (not run automatically): {}",
                            imp.directives.join("; ")
                        ));
                    }
                    (imp.draw(), imp.parts.len(), notes)
                })
                .map_err(|e| e.to_string()),
        };
        match result {
            Ok(((schematic, wired), parts, notes)) => {
                let mut doc = Document::new(schematic, None);
                // A fresh import is unsaved work.
                doc.checkpoint();
                let mut circuit = OpenCircuit::new(doc);
                circuit.title = path.file_stem().map(|s| s.to_string_lossy().into_owned());
                self.add_circuit(circuit);
                let name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let how = if wired {
                    "It is drawn with wires".to_string()
                } else if parts > tidy::MOST_WIRED {
                    format!(
                        "It has more than {} parts, so they are joined by net labels",
                        tidy::MOST_WIRED
                    )
                } else {
                    "It could not be drawn with wires, so its parts are joined by net labels"
                        .to_string()
                };
                let mut message = Message::info(
                    "Import complete",
                    format!("Imported “{name}”. {how}; rearrange it as you like."),
                );
                if !notes.is_empty() {
                    let mut detail = String::new();
                    for n in notes.iter().take(30) {
                        detail.push_str(&format!("• {n}\n"));
                    }
                    if notes.len() > 30 {
                        detail.push_str(&format!("… and {} more\n", notes.len() - 30));
                    }
                    // Caveats from the conversion deserve a second look.
                    message.kind = dialog::Kind::Warning;
                    message = message.with_detail(detail);
                }
                self.message = Some(message);
            }
            Err(e) => {
                self.message = Some(Message::file_error("Could not import the file", &path, e))
            }
        }
    }

    pub(super) fn export_spice(&mut self) {
        let Some(mut path) = rfd::FileDialog::new()
            .add_filter("SPICE netlist", &["cir"])
            .set_file_name(format!(
                "{}.cir",
                self.active().doc.display_name().trim_end_matches(".dbr")
            ))
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("cir");
        }
        self.export_to(&path);
    }

    /// Write the active circuit to `path` as a SPICE netlist, or say why not.
    pub(super) fn export_to(&mut self, path: &std::path::Path) {
        use dunbrec_io::spice_export::{ExportError, export};
        let title = self.active().name();
        let text = match export(self.active().doc.schematic(), &title, &[]) {
            Ok(text) => text,
            Err(e) => {
                let why = match e {
                    ExportError::Netlist(_) => {
                        "Fix the problems listed under Checks first.".to_string()
                    }
                    ExportError::Digital(parts) => format!(
                        "Logic parts, microcontrollers, 555 timers, comparators and CD4066 \
                         switches cannot be written to a SPICE netlist. This circuit has: \
                         {}.",
                        parts.join(", ")
                    ),
                };
                self.message = Some(Message::error("Could not export the circuit", why));
                return;
            }
        };
        if let Err(e) = dunbrec_io::safe::write(path, text) {
            self.message = Some(Message::file_error("Could not export the file", path, e));
        }
    }

    /// Open the circuit file at `path` in a tab, or go to its tab if it is
    /// open already.
    pub(super) fn open_path(&mut self, path: PathBuf) {
        if let Some(index) = self.circuit_with_file(&path) {
            self.switch_to(index);
            return;
        }
        match dunbrec_io::dbr::load(&path) {
            Ok(mut schematic) => {
                self.settings.remember(&path);
                // The firmware source files it uses live beside it.
                let root = self.project_root();
                let problems = path
                    .parent()
                    .map(|dir| project::hydrate(&mut schematic, &root, dir))
                    .unwrap_or_default();
                let dir = path.parent().unwrap_or(std::path::Path::new(""));
                // Files an open circuit has cannot be shared; those that only
                // a closed one uses can be, though a copy is better.
                let mut shared = self.shared_sources(&schematic, dir, None);
                let may_share = shared.is_empty();
                if may_share {
                    shared = project::code_of(&schematic, &path, &root)
                        .uses
                        .iter()
                        .filter_map(|u| {
                            let other = self.other_user(&u.path, &path)?;
                            Some((u.name.clone(), other))
                        })
                        .collect();
                }
                if shared.is_empty() {
                    let mut doc = Document::new(schematic, None);
                    doc.mark_saved(path);
                    self.add_opened(doc, &problems);
                } else {
                    self.shared_ask = Some(SharedAsk {
                        path,
                        schematic,
                        problems,
                        shared,
                        may_share,
                    });
                }
            }
            Err(e) => {
                self.settings.forget(&path);
                self.message = Some(Message::file_error("Could not open the file", &path, e));
            }
        }
    }

    /// Add a circuit read from its file, saying what could not be read.
    pub(super) fn add_opened(&mut self, doc: Document, problems: &[String]) {
        self.add_circuit(OpenCircuit::new(doc));
        if !problems.is_empty() {
            self.message = Some(source_problems(problems));
        }
    }

    /// The open circuit whose file is `path`.
    pub(super) fn circuit_with_file(&self, path: &std::path::Path) -> Option<usize> {
        let wanted = project::normalize(path);
        (0..self.open_ids().len()).find(|&i| {
            self.circuits[i]
                .doc
                .path()
                .is_some_and(|p| project::path_eq(&project::normalize(p), &wanted))
        })
    }

    /// The source files of `schematic`, in the folder `dir`, that an open
    /// circuit (other than `except`) already has, each with that circuit's
    /// name.
    pub(super) fn shared_sources(
        &self,
        schematic: &Schematic,
        dir: &std::path::Path,
        except: Option<usize>,
    ) -> Vec<(String, String)> {
        let open = self.open_ids().len();
        schematic
            .sources
            .keys()
            .filter(|name| project::is_file_source(name))
            .filter_map(|name| {
                let full = dir.join(name);
                (0..open)
                    // A file open by itself is handed over, not shared.
                    .filter(|&i| Some(i) != except && !self.circuits[i].is_program())
                    .find(|&i| self.circuits[i].source_at(&full).is_some())
                    .map(|i| (name.clone(), self.circuits[i].name()))
            })
            .collect()
    }

    /// Open a waiting circuit with a copy of its own of each shared file. It
    /// has unsaved changes: saving it keeps the new names.
    pub(super) fn open_with_copies(&mut self, ask: SharedAsk) {
        let SharedAsk {
            path,
            schematic: mut own,
            problems,
            shared,
            ..
        } = ask;
        let Some(dir) = path.parent().map(|d| d.to_path_buf()) else {
            return;
        };
        let names: Vec<String> = shared.into_iter().map(|(name, _)| name).collect();
        let made = match project::copy_sources(&mut own, &self.project_root(), &dir, &names) {
            Ok(made) => made,
            Err(e) => {
                self.message = Some(Message::error("Could not copy the source file", e));
                return;
            }
        };
        self.list_in_project(&path, &made);
        let mut doc = Document::new(own, None);
        doc.mark_saved(path);
        // Not an edit to undo (that would share the files again), but the
        // circuit file does not have the new names yet.
        doc.mark_unsaved();
        self.add_opened(doc, &problems);
    }
}
