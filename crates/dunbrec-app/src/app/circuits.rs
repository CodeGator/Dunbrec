//! The open circuits, their tabs and the program files they hold.

use super::*;

impl DunbrecApp {
    /// Redraw the circuit in front with rails, columns and new wires, as one
    /// step that Undo takes back. If it cannot be redrawn, or the new drawing
    /// would join anything differently, it is left alone and the reason shown.
    pub(super) fn tidy_circuit(&mut self) {
        match dunbrec_io::tidy::tidy_schematic_with(
            self.active().doc.schematic(),
            self.settings.layout,
        ) {
            Ok(tidy) => {
                let old = self.active().doc.schematic().clone();
                let lost = self.bench.follow_redraw(&old, &tidy);
                let circuit = self.active_mut();
                circuit.doc.edit(|s| *s = tidy);
                circuit.canvas.selection.clear();
                circuit.canvas.centre_again();
                if lost > 0 {
                    self.message = Some(Message::info(
                        "Circuit laid out",
                        format!(
                            "{lost} instrument probe(s) were on nets with no pin to move them to, so they were taken off."
                        ),
                    ));
                }
            }
            Err(why) => {
                self.message = Some(Message::info(
                    "Could not lay out the circuit",
                    format!("The circuit was left as it is: {why}."),
                ));
            }
        }
    }
}

impl DunbrecApp {
    /// The window that asks how to redraw the circuit in front, then does it.
    /// The choices are kept for next time.
    pub(super) fn layout_window(&mut self, ctx: &egui::Context) {
        use dunbrec_io::tidy::{Flow, Labels};
        if !self.layout_open {
            return;
        }
        if !self.circuit_in_front() {
            self.layout_open = false;
            return;
        }
        let mut options = self.settings.layout;
        let (mut open, mut go, mut cancel) = (true, false, false);
        egui::Window::new("Layout circuit")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    "Redraw the whole circuit with supply rails, ground and new wires. Undo brings the old drawing back.",
                );
                ui.add_space(8.0);
                ui.strong("Which way the signal runs");
                ui.radio_value(&mut options.flow, Flow::LeftToRight, "Left to right")
                    .on_hover_text("Rails along the top, ground along the bottom.");
                ui.radio_value(&mut options.flow, Flow::TopToBottom, "Top to bottom")
                    .on_hover_text("Rails down the left, ground down the right.");
                ui.add_space(8.0);
                ui.strong("Net labels");
                ui.radio_value(&mut options.labels, Labels::Named, "Only nets you named");
                ui.radio_value(&mut options.labels, Labels::All, "Every net");
                ui.radio_value(&mut options.labels, Labels::None, "None")
                    .on_hover_text("Nets lose the names you gave them.");
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    go = ui.button("Lay out").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        self.settings.layout = options;
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        self.layout_open = open && !escape && !go && !cancel;
        if go {
            self.tidy_circuit();
        }
    }
}

impl DunbrecApp {
    // ------------------------------------------ circuits and their code ---

    /// What each of the project's circuits runs: the open ones as they are
    /// now, saved or not, the others as their files say.
    pub(super) fn project_code(&self) -> Vec<CircuitCode> {
        let Some(project) = &self.project else {
            return Vec::new();
        };
        project
            .code
            .iter()
            .map(|saved| {
                self.circuit_with_file(&saved.circuit)
                    .and_then(|i| self.circuits[i].code())
                    .unwrap_or_else(|| saved.clone())
            })
            .collect()
    }

    /// The name of a circuit other than the one in `circuit` that runs the
    /// source file at `path`.
    pub(super) fn other_user(
        &self,
        path: &std::path::Path,
        circuit: &std::path::Path,
    ) -> Option<String> {
        let elsewhere = |other: &std::path::Path| {
            !project::path_eq(&project::normalize(other), &project::normalize(circuit))
        };
        // Open circuits, listed in the project or not, and then the rest.
        let open = (0..self.open_ids().len())
            .filter_map(|i| self.circuits[i].code())
            .collect::<Vec<_>>();
        open.into_iter()
            .chain(self.project_code())
            .find(|c| elsewhere(&c.circuit) && c.use_of(path).is_some())
            .map(|c| c.name())
    }

    /// List in the project the files its circuits have come to use, so that
    /// its list stays in step with them.
    pub(super) fn list_used_files(&mut self) {
        let code = self.project_code();
        let Some(project) = self.project.as_mut() else {
            return;
        };
        let new: Vec<PathBuf> = code
            .iter()
            .filter(|c| project.contains(&c.circuit))
            .flat_map(|c| &c.uses)
            .map(|u| u.path.clone())
            .filter(|path| !project.contains(path) && path.is_file())
            .collect();
        if !new.is_empty()
            && let Err(e) = project.add_files(&new)
        {
            self.message = Some(Message::error("Could not update the project file", e));
        }
    }

    /// Look at what the active circuit's chips have come to run: open it, and
    /// ask about any file another circuit uses.
    pub(super) fn check_new_code(&mut self) {
        if !self.circuit_open {
            return;
        }
        let (new, problems) = self.active_mut().newly_used();
        if !problems.is_empty() {
            self.message = Some(source_problems(&problems));
        }
        if new.is_empty() {
            return;
        }
        let Some(circuit) = self.active().doc.path().map(|p| p.to_path_buf()) else {
            return;
        };
        let shared: Vec<(String, String)> = new
            .iter()
            .filter_map(|u| Some((u.name.clone(), self.other_user(&u.path, &circuit)?)))
            .collect();
        if !shared.is_empty() {
            self.shared_edit = Some(SharedEdit {
                circuit: self.active().id,
                shared,
            });
        }
    }

    /// Give the circuit `edit` is about copies of its own of the shared files.
    pub(super) fn copy_for_edit(&mut self, edit: SharedEdit) {
        let Some(index) = self.index_of(edit.circuit) else {
            return;
        };
        let root = self.project_root();
        let circuit = &mut self.circuits[index];
        let (Some(dir), Some(path)) = (
            circuit.firmware_dir(),
            circuit.doc.path().map(|p| p.to_path_buf()),
        ) else {
            return;
        };
        let names: Vec<String> = edit.shared.into_iter().map(|(name, _)| name).collect();
        let mut own = circuit.doc.schematic().clone();
        match project::copy_sources(&mut own, &root, &dir, &names) {
            Ok(made) => {
                circuit.doc.edit(|s| *s = own);
                self.list_in_project(&path, &made);
            }
            Err(e) => self.message = Some(Message::error("Could not copy the source file", e)),
        }
    }

    /// Ask which of the project's microcontrollers should run `file`.
    pub(super) fn ask_assign(&mut self, file: PathBuf) {
        let active = self
            .circuit_open
            .then(|| self.active().doc.path().map(|p| p.to_path_buf()))
            .flatten();
        let mut chips = Vec::new();
        for code in self.project_code() {
            for chip in &code.chips {
                let runs = if chip.firmware.is_empty() {
                    "nothing".to_string()
                } else {
                    chip.firmware.clone()
                };
                let label = format!("{}: {}  (runs {runs})", code.name(), chip.designator);
                chips.push((code.circuit.clone(), chip.id, label));
            }
        }
        if chips.is_empty() {
            self.message = Some(Message::info(
                "No microcontroller to run it",
                "None of the project's circuits has a microcontroller. Add one from the \
                 palette, then give this file to it from the Project panel.",
            ));
            return;
        }
        // Start on a chip of the circuit being looked at.
        let chosen = active
            .and_then(|a| chips.iter().position(|c| project::path_eq(&c.0, &a)))
            .unwrap_or(0);
        self.assign_ask = Some(AssignAsk {
            file,
            chips,
            chosen,
        });
    }

    /// Set the chip `chip` of the circuit in `circuit` to run `file`.
    pub(super) fn assign(
        &mut self,
        file: &std::path::Path,
        circuit: PathBuf,
        chip: dunbrec_core::ComponentId,
    ) {
        self.request(Pending::OpenPath(circuit.clone()));
        let Some(index) = self.circuit_with_file(&circuit) else {
            return;
        };
        self.switch_to(index);
        let Some(dir) = self.firmware_dir() else {
            return;
        };
        let name = project::relative_to(&dir, file);
        // A circuit that no longer uses the file may still have it open, with
        // text not yet saved: the file moves from there.
        let mut held = None;
        // A tab that was the file by itself closes once the file has moved.
        let mut emptied = Vec::new();
        for (i, other) in self.circuits.iter_mut().enumerate() {
            if i != index
                && let Some(known) = other.source_at(file)
            {
                if other.is_program() {
                    emptied.push(other.id);
                }
                let seen = other.give_up_file(file);
                held = other
                    .doc
                    .schematic_mut()
                    .sources
                    .remove(&known)
                    .map(|text| (text, seen));
            }
        }
        let root = self.project_root();
        let circuit_now = &mut self.circuits[index];
        let result = match held {
            Some((text, seen)) => {
                if let Some(seen) = seen {
                    circuit_now.take_over_file(file, seen);
                }
                circuit_now
                    .doc
                    .schematic_mut()
                    .sources
                    .insert(name.clone(), text);
                Ok(())
            }
            None => project::attach(circuit_now.doc.schematic_mut(), &root, &dir, &name),
        };
        if let Err(e) = result {
            self.message = Some(Message::error("Could not open the source file", e));
            return;
        }
        circuit_now.doc.edit(|s| {
            if let Some(c) = s.component_mut(chip)
                && let dunbrec_core::ComponentKind::Mcu { firmware, .. } = &mut c.kind
            {
                firmware.clone_from(&name);
            }
        });
        circuit_now.show_source(&name);
        for id in emptied {
            if let Some(index) = self.index_of(id) {
                self.close_circuit_at(index);
            }
        }
    }

    /// Show the program file at `path`: in the tab that has it, be that a
    /// circuit's or its own, and otherwise in a new tab of its own.
    pub(super) fn open_program(&mut self, path: &std::path::Path) {
        let held =
            (0..self.open_ids().len()).find_map(|i| Some((i, self.circuits[i].source_at(path)?)));
        if let Some((index, name)) = held {
            self.switch_to(index);
            self.circuits[index].show_source(&name);
            return;
        }
        match OpenCircuit::program(&self.project_root(), path) {
            Ok(program) => self.add_circuit(program),
            Err(e) => self.message = Some(Message::error("Could not open the file", e)),
        }
    }

    /// A circuit may come to hold a file that is open by itself (undo, or the
    /// file's name typed for a chip). It then moves into the circuit, with any
    /// unsaved text, so that it is never open twice.
    pub(super) fn gather_programs(&mut self) {
        let open = self.open_ids().len();
        let moved = (0..open)
            .filter(|&i| self.circuits[i].is_program())
            .find_map(|from| {
                let path = self.circuits[from].doc.path()?.to_path_buf();
                let (into, name) = (0..open)
                    .filter(|&i| !self.circuits[i].is_program())
                    .find_map(|i| Some((i, self.circuits[i].source_at(&path)?)))?;
                Some((from, into, path, name))
            });
        let Some((from, into, path, name)) = moved else {
            return;
        };
        let program = &mut self.circuits[from];
        if program.doc.is_dirty() {
            let own = program.program_name().unwrap_or_default();
            let text = program
                .doc
                .schematic()
                .sources
                .get(own)
                .map(|f| f.text.clone());
            let seen = program.give_up_file(&path);
            let circuit = &mut self.circuits[into];
            if let Some(text) = text
                && circuit
                    .doc
                    .schematic()
                    .sources
                    .get(&name)
                    .is_some_and(|f| f.text != text)
            {
                circuit.doc.edit(|s| {
                    if let Some(f) = s.sources.get_mut(&name) {
                        f.text = text;
                    }
                });
            }
            if let Some(seen) = seen {
                circuit.take_over_file(&path, seen);
            }
        }
        if from == self.active {
            self.switch_to(into);
        }
        self.close_circuit_at(from);
    }

    /// List `files` in the project, if it lists the circuit they belong to.
    pub(super) fn list_in_project(&mut self, circuit: &std::path::Path, files: &[PathBuf]) {
        if let Some(project) = self.project.as_mut()
            && !files.is_empty()
            && project.contains(circuit)
            && let Err(e) = project.list(files)
        {
            self.message = Some(Message::error("Could not update the project file", e));
        }
    }

    // ------------------------------------------------- open circuits ---

    /// Open `circuit` in a tab of its own and make it the active one.
    pub(super) fn add_circuit(&mut self, mut circuit: OpenCircuit) {
        circuit.set_root(self.project_root());
        // What its chips run is always a file the user can see.
        let used: Vec<PathBuf> = (0..self.open_ids().len())
            .filter_map(|i| self.circuits[i].code())
            .chain(self.project_code())
            .filter(|c| circuit.doc.path() != Some(c.circuit.as_path()))
            .flat_map(|c| c.uses)
            .map(|u| u.path)
            .collect();
        circuit.give_builtins_files(|path| used.iter().any(|u| project::path_eq(u, path)));
        circuit.id = self.next_id;
        self.next_id += 1;
        if self.circuit_open {
            self.circuits.push(circuit);
            self.switch_to(self.circuits.len() - 1);
            return;
        }
        self.leave_active();
        circuit
            .canvas
            .clipboard
            .clone_from(&self.active().canvas.clipboard);
        self.circuits = vec![circuit];
        self.active = 0;
        self.circuit_open = true;
        self.reset_tools();
        self.show_active_tab();
    }

    /// Make another open circuit the active one. A running simulation stops:
    /// only the active circuit runs.
    pub(super) fn switch_to(&mut self, index: usize) {
        if index != self.active && index < self.circuits.len() {
            let shown = self.shown_tools();
            self.leave_active();
            // What was copied can be pasted into the other circuit.
            let clipboard = self.active().canvas.clipboard.clone();
            self.swap_tools(self.active);
            self.active = index;
            self.swap_tools(index);
            self.show_tools(shown);
            if clipboard.is_some() {
                let canvas = &mut self.active_mut().canvas;
                canvas.clipboard = clipboard;
                canvas.paste_count = 0;
            }
        }
        self.show_active_tab();
    }

    /// Close an open circuit. Its unsaved changes are lost: ask first (see
    /// [`request`](Self::request)).
    pub(super) fn close_circuit_at(&mut self, index: usize) {
        let open = self.open_ids().len();
        if index >= open {
            return;
        }
        if open == 1 {
            self.leave_active();
            let mut blank = OpenCircuit::default();
            blank
                .canvas
                .clipboard
                .clone_from(&self.active().canvas.clipboard);
            self.circuits = vec![blank];
            self.active = 0;
            self.circuit_open = false;
            self.reset_tools();
        } else {
            if index == self.active {
                self.switch_to(if index + 1 < open {
                    index + 1
                } else {
                    index - 1
                });
            }
            self.circuits.remove(index);
            if self.active > index {
                self.active -= 1;
            }
        }
        self.show_active_tab();
    }

    pub(super) fn close_all_circuits(&mut self) {
        while self.circuit_open {
            self.close_circuit_at(self.active);
        }
    }

    /// Close every circuit but `keep`, which becomes the active one.
    pub(super) fn close_other_circuits(&mut self, keep: u32) {
        let Some(index) = self.index_of(keep) else {
            return;
        };
        self.switch_to(index);
        for id in self.open_ids() {
            if id != keep
                && let Some(index) = self.index_of(id)
            {
                self.close_circuit_at(index);
            }
        }
    }

    /// Make the circuit `step` tabs along from the active one the active
    /// circuit, going round at the ends.
    pub(super) fn cycle_circuits(&mut self, step: isize) {
        let order = dock::circuit_order(&self.dock);
        let id = self.active().id;
        let Some(at) = order.iter().position(|&o| o == id) else {
            return;
        };
        let to = (at as isize + step).rem_euclid(order.len() as isize) as usize;
        if let Some(index) = self.index_of(order[to]) {
            self.switch_to(index);
        }
    }

    /// Whether a message or question is waiting for the user.
    pub(super) fn asking(&self) -> bool {
        self.pending.is_some()
            || self.recover_ask.is_some()
            || self.message.is_some()
            || self.confirm_delete.is_some()
            || self.name_prompt.is_some()
            || self.new_project_box.is_some()
            || self.examples_window.is_some()
            || self.parts_list.is_some()
            || self.part_choice.is_some()
            || self.update_check.is_some()
            || self.tools_window.is_some()
            || self.update_blocked
            || self.shared_ask.is_some()
            || self.overwrite_ask.is_some()
            || self.shared_edit.is_some()
            || self.assign_ask.is_some()
            || (self.circuit_open && self.active().canvas.has_label_request())
            || (self.circuit_open && self.active().canvas.group_request)
    }

    /// Put the active circuit's tab in front, adding or removing circuit tabs
    /// as needed.
    pub(super) fn show_active_tab(&mut self) {
        let ids = self.open_ids();
        dock::sync_documents(&mut self.dock, &ids);
        if self.circuit_open {
            let id = self.active().id;
            dock::bring_to_front(&mut self.dock, Pane::Circuit(id));
        }
    }

    /// Stop what belongs to the active circuit being the active one: the
    /// simulation, what was said about it, and a tool in use.
    pub(super) fn leave_active(&mut self) {
        self.stop_sim();
        self.simulation = Simulation::default();
        self.probe_hint = None;
        self.debug_loaded = None;
        self.label_name.clear();
        self.active_mut().canvas.cancel();
    }

    /// Exchange the application's instruments with those a circuit holds.
    pub(super) fn swap_tools(&mut self, index: usize) {
        let tools = &mut self.circuits[index].tools;
        std::mem::swap(&mut self.bench, &mut tools.bench);
        std::mem::swap(&mut self.analyses, &mut tools.analyses);
        std::mem::swap(&mut self.serial, &mut tools.serial);
        std::mem::swap(&mut self.debugger, &mut tools.debugger);
        std::mem::swap(&mut self.assistant, &mut tools.assistant);
    }

    /// Once Settings is closed, start every circuit's conversation afresh if
    /// another model was chosen. Not while it is open: looking through the
    /// choices loses nothing.
    pub(super) fn follow_model(&mut self) {
        if self.settings_dialog.open {
            return;
        }
        self.assistant.follow(&self.settings.ai);
        for circuit in &mut self.circuits {
            circuit.tools.assistant.follow(&self.settings.ai);
        }
    }

    /// Fresh instruments, for the first circuit to be opened or none.
    pub(super) fn reset_tools(&mut self) {
        self.bench = Bench::default();
        self.analyses = Analyses::default();
        self.serial = SerialMonitor::default();
        self.debugger = Debugger::default();
        self.assistant = Default::default();
    }

    /// The switches of the instrument windows.
    pub(super) fn instrument_switches(&mut self) -> [&mut bool; 10] {
        [
            &mut self.bench.show_scope,
            &mut self.bench.show_meter,
            &mut self.bench.show_logic,
            &mut self.bench.show_spectrum,
            &mut self.analyses.show_fgen,
            &mut self.analyses.show_bode,
            &mut self.analyses.show_transfer,
            &mut self.analyses.show_tracer,
            &mut self.serial.show,
            &mut self.debugger.show,
        ]
    }

    pub(super) fn shown_tools(&mut self) -> Shown {
        Shown {
            instruments: self.instrument_switches().map(|on| *on),
        }
    }

    pub(super) fn show_tools(&mut self, shown: Shown) {
        for (switch, on) in self
            .instrument_switches()
            .into_iter()
            .zip(shown.instruments)
        {
            *switch = on;
        }
    }

    /// Save the active circuit, asking where if it has no file yet or `ask`.
    pub(super) fn save(&mut self, ask: bool) -> bool {
        self.save_circuit(self.active, ask)
    }

    pub(super) fn save_circuit(&mut self, index: usize, ask: bool) -> bool {
        // A program file is saved where it is; renaming it is the project's.
        let ask = ask && !self.circuits[index].is_program();
        let path = match (ask, self.circuits[index].doc.path()) {
            (false, Some(p)) => Some(p.to_path_buf()),
            _ => {
                // Show which circuit is being named.
                self.switch_to(index);
                let circuit = &self.circuits[index];
                let mut dialog = rfd::FileDialog::new()
                    .set_title(format!("Save circuit “{}”", circuit.name()))
                    .add_filter("Dunbrec schematic", &["dbr"])
                    .set_file_name(format!("{}.dbr", circuit.name()));
                // A new circuit belongs with the project, to begin with.
                if circuit.doc.path().is_none()
                    && let Some(project) = &self.project
                {
                    dialog = dialog.set_directory(&project.root);
                }
                dialog.save_file()
            }
        };
        let Some(path) = path else { return false };
        self.save_to(index, path)
    }

    /// Save the circuit at `index` as the file `path`. A circuit saved for the
    /// first time while a project is open joins the project.
    pub(super) fn save_to(&mut self, index: usize, mut path: PathBuf) -> bool {
        let first_time = self.circuits[index].doc.path().is_none();
        if path.extension().is_none() {
            path.set_extension("dbr");
        }
        if self
            .circuit_with_file(&path)
            .is_some_and(|other| other != index)
        {
            self.message = Some(Message::info(
                "That circuit is open",
                "Another tab has that circuit file open. Close it first, or choose another \
                 name.",
            ));
            return false;
        }
        // Its source files are written beside it, which must not write over
        // other files: new ones take free names...
        if let Some(dir) = path.parent() {
            self.circuits[index].avoid_files_in(dir);
        }
        // ...and none may be that of another open circuit.
        if let Some(dir) = path.parent()
            && let Some((name, owner)) = self
                .shared_sources(self.circuits[index].doc.schematic(), dir, Some(index))
                .first()
        {
            self.message = Some(Message::info(
                "That would share a source file",
                format!(
                    "“{name}” in that folder belongs to {owner}, which is open. Save this \
                     circuit in another folder, or close {owner} first."
                ),
            ));
            return false;
        }
        // Nor may what other programs wrote to its files be written over.
        // (Saved elsewhere, a file that differs takes another name above.)
        let circuit = &mut self.circuits[index];
        if let (Some(dir), Some(own)) = (path.parent(), circuit.firmware_dir())
            && project::path_eq(dir, &own)
        {
            if circuit.take_outside_changes() && index == self.active {
                self.debug_loaded = None;
            }
            let files = circuit.changed_both_ways();
            if !files.is_empty() {
                self.overwrite_ask = Some(OverwriteAsk {
                    circuit: circuit.id,
                    path,
                    files,
                });
                return false;
            }
        }
        // Firmware source files are saved as files beside the schematic, and
        // the schematic itself keeps only the names.
        let mut written = Vec::new();
        if let Some(dir) = path.parent() {
            let root = self.project_root();
            match project::write_sources(self.circuits[index].doc.schematic(), &root, dir) {
                Ok(names) => written = names.into_iter().map(|n| dir.join(n)).collect(),
                Err(e) => {
                    self.message = Some(Message::error("Could not save the source files", e));
                    return false;
                }
            }
        }
        // A program file by itself is now saved: there is no circuit to write.
        if self.circuits[index].is_program() {
            self.circuits[index].doc.mark_saved(path);
            self.circuits[index].sources_written();
            if let Some(p) = &mut self.project {
                p.refresh();
            }
            return true;
        }
        match dunbrec_io::dbr::save(
            &project::for_saving(self.circuits[index].doc.schematic()),
            &path,
        ) {
            Ok(()) => {
                self.settings.remember(&path);
                self.circuits[index].doc.mark_saved(path.clone());
                self.circuits[index].sources_written();
                // Where it is now decides which files its chips may use.
                self.circuits[index].rebuild_netlist();
                // New source files of a schematic in the project are the project's.
                if let Some(p) = &mut self.project {
                    let mut listing = Vec::new();
                    if first_time {
                        listing.push(path.clone());
                    }
                    if first_time || p.contains(&path) {
                        listing.extend(written);
                    }
                    if let Err(e) = p.list(&listing) {
                        self.message = Some(Message::error("Could not update the project file", e));
                    }
                }
                true
            }
            Err(e) => {
                self.message = Some(Message::file_error("Could not save the file", &path, e));
                false
            }
        }
    }
}
