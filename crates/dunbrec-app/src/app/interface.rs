//! The menus, the questions put to the user and the status bar.

use super::*;
use crate::canvas::Camera;

impl DunbrecApp {
    // ---------------------------------------------------------- UI ---

    /// Open the window the examples are chosen in.
    pub(super) fn choose_example(&mut self) {
        self.examples_window = Some(ExamplesWindow::new(self.example_category));
    }

    /// The menus. With no project open only what makes sense then can be
    /// chosen: making or opening a project, Preferences, Quit and Help.
    pub(super) fn menu_bar(&mut self, ctx: &egui::Context) {
        let in_project = self.project.is_some();
        // A circuit given at start waits, unseen, for a project.
        let circuit_open = in_project && self.circuit_open;
        let circuit_in_front = in_project && self.circuit_in_front();
        let size = self.settings.bar_size.factor();
        // For the bar and, separately, for each menu that drops from it.
        let style = egui::style::StyleModifier::new(move |style| {
            egui::containers::menu::menu_style(style);
            enlarge(style, size);
            // A menu remembers how wide it was, from a smaller size too; its
            // lines must widen it rather than break.
            style.wrap_mode = Some(egui::TextWrapMode::Extend);
        });
        let menus = egui::containers::menu::MenuConfig::new().style(style.clone());
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::MenuBar::new()
                .style(style)
                .config(menus)
                .ui(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        if ui.button("New project…").clicked() {
                            self.new_project();
                            ui.close();
                        }
                        if ui.button("Open project…").clicked() {
                            self.pick_and_open_project();
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .add_enabled(in_project, egui::Button::new("New circuit…").shortcut_text("Ctrl+N"))
                            .on_hover_text("Make a circuit in the project")
                            .clicked()
                        {
                            self.new_circuit();
                            ui.close();
                        }
                        if ui
                            .add_enabled(in_project, egui::Button::new("Open…").shortcut_text("Ctrl+O"))
                            .on_hover_text("Open a circuit")
                            .clicked()
                        {
                            self.request(Pending::Open);
                            ui.close();
                        }
                        let recent = in_project && !self.settings.recent.is_empty();
                        ui.add_enabled_ui(recent, |ui| {
                            ui.menu_button("Open recent", |ui| {
                                for path in self.settings.recent.clone() {
                                    let name = path.file_name().map_or_else(
                                        || path.display().to_string(),
                                        |n| n.to_string_lossy().into_owned(),
                                    );
                                    if ui
                                        .button(name)
                                        .on_hover_text(path.display().to_string())
                                        .clicked()
                                    {
                                        self.request(Pending::OpenPath(path));
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                if ui.button("Clear list").clicked() {
                                    self.settings.clear_recent();
                                    ui.close();
                                }
                            });
                        });
                        if ui
                            .add_enabled(in_project, egui::Button::new("Add example…"))
                            .clicked()
                        {
                            self.choose_example();
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .add_enabled(in_project, egui::Button::new("Close project"))
                            .on_hover_text("Go back to the Projects screen")
                            .clicked()
                        {
                            self.run_project_command(project_ui::Command::CloseProject);
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .add_enabled(in_project, egui::Button::new("Import SPICE netlist…"))
                            .clicked()
                        {
                            self.request(Pending::ImportSpice);
                            ui.close();
                        }
                        if ui
                            .add_enabled(in_project, egui::Button::new("Import KiCad schematic…"))
                            .clicked()
                        {
                            self.request(Pending::ImportKicad);
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                circuit_in_front,
                                egui::Button::new("Export SPICE netlist…"),
                            )
                            .clicked()
                        {
                            self.export_spice();
                            ui.close();
                        }
                        if ui
                            .add_enabled(circuit_in_front, egui::Button::new("Parts list…"))
                            .on_hover_text("List the circuit's parts, to print")
                            .clicked()
                        {
                            let circuit = self.active();
                            let list = PartsList::of(&circuit.name(), circuit.doc.schematic());
                            self.parts_list = Some(PartsListWindow::new(list, self.settings.costing.clone()));
                            ui.close();
                        }
                        ui.separator();
                        let close = if self.program_in_front() {
                            "Close file"
                        } else {
                            "Close circuit"
                        };
                        if ui
                            .add_enabled(circuit_open, egui::Button::new(close).shortcut_text("Ctrl+W"))
                            .on_hover_text("Close the tab in front; the project stays open")
                            .clicked()
                        {
                            let id = self.active().id;
                            self.request(Pending::CloseCircuit(id));
                            ui.close();
                        }
                        if ui
                            .add_enabled(circuit_open, egui::Button::new("Save").shortcut_text("Ctrl+S"))
                            .clicked()
                        {
                            self.save(false);
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                circuit_in_front,
                                egui::Button::new("Save as…").shortcut_text("Ctrl+Shift+S"),
                            )
                            .clicked()
                        {
                            self.save(true);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Preferences…").clicked() {
                            self.settings_dialog.open();
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Quit").clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                            ui.close();
                        }
                    });
                    ui.add_enabled_ui(in_project, |ui| {
                        ui.menu_button("Edit", |ui| {
                            if !self.circuit_open {
                                ui.disable();
                            }
                            if ui
                                .add_enabled(
                                    self.active().doc.can_undo(),
                                    egui::Button::new("Undo").shortcut_text("Ctrl+Z"),
                                )
                                .clicked()
                            {
                                self.active_mut().doc.undo();
                                ui.close();
                            }
                            if ui
                                .add_enabled(
                                    self.active().doc.can_redo(),
                                    egui::Button::new("Redo").shortcut_text("Ctrl+Y"),
                                )
                                .clicked()
                            {
                                self.active_mut().doc.redo();
                                ui.close();
                            }
                            ui.separator();
                            let has_selection = !self.active().canvas.selection.is_empty();
                            if ui
                                .add_enabled(has_selection, egui::Button::new("Rotate").shortcut_text("R"))
                                .clicked()
                            {
                                self.active_mut().transform_selection(false);
                                ui.close();
                            }
                            if ui
                                .add_enabled(has_selection, egui::Button::new("Mirror").shortcut_text("X"))
                                .clicked()
                            {
                                self.active_mut().transform_selection(true);
                                ui.close();
                            }
                            if ui
                                .add_enabled(has_selection, egui::Button::new("Delete").shortcut_text("Del"))
                                .clicked()
                            {
                                self.active_mut().delete_selection();
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .add_enabled(
                                    self.circuit_in_front() && self.active().can_group(),
                                    egui::Button::new("Group").shortcut_text("Ctrl+G"),
                                )
                                .on_hover_text(
                                    "Gather the selected parts under a name, drawn as one box. The circuit does not change.",
                                )
                                .clicked()
                            {
                                self.group_name = "Block".into();
                                self.active_mut().canvas.group_request = true;
                                ui.close();
                            }
                            let in_group = self.circuit_in_front() && self.active().has_selected_group();
                            if ui
                                .add_enabled(in_group, egui::Button::new("Collapse or expand group"))
                                .clicked()
                            {
                                self.active_mut().toggle_group();
                                ui.close();
                            }
                            if ui
                                .add_enabled(in_group, egui::Button::new("Ungroup").shortcut_text("Ctrl+Shift+G"))
                                .clicked()
                            {
                                self.active_mut().ungroup_selection();
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .add_enabled(
                                    self.circuit_in_front(),
                                    egui::Button::new("Layout circuit…"),
                                )
                                .on_hover_text(
                                    "Redraw the whole circuit with rails on top, ground at the bottom and new wires. Undo brings the old drawing back.",
                                )
                                .clicked()
                            {
                                self.layout_open = true;
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .add_enabled(has_selection, egui::Button::new("Copy").shortcut_text("Ctrl+C"))
                                .clicked()
                            {
                                self.active_mut().copy();
                                ui.close();
                            }
                            if ui
                                .add_enabled(
                                    self.circuit_in_front()
                                        && self.active().canvas.clipboard.is_some(),
                                    egui::Button::new("Paste").shortcut_text("Ctrl+V"),
                                )
                                .clicked()
                            {
                                self.active_mut().paste();
                                ui.close();
                            }
                            if ui
                                .add_enabled(has_selection, egui::Button::new("Duplicate").shortcut_text("Ctrl+D"))
                                .clicked()
                            {
                                self.active_mut().copy();
                                self.active_mut().paste();
                                ui.close();
                            }
                        });
                        ui.menu_button("Simulate", |ui| {
                            if !self.circuit_in_front() {
                                ui.disable();
                            }
                            ui.checkbox(&mut self.live_dc, "Live DC operating point");
                            ui.checkbox(&mut self.show_voltages, "Show node voltages on schematic");
                            if ui.button("Recalculate DC now").clicked() {
                                self.active_mut().run_dc();
                                ui.close();
                            }
                            ui.separator();
                            let temperature = self.active().doc.schematic().temperature;
                            let label = match temperature {
                                Some(t) => {
                                    format!("Temperature…   {}", self.settings.temperature_unit.show(t))
                                }
                                None => "Temperature…".to_string(),
                            };
                            if ui
                                .button(label)
                                .on_hover_text("Set the temperature the circuit is simulated at")
                                .clicked()
                            {
                                self.temperature_open = true;
                                ui.close();
                            }
                        });
                        ui.menu_button("Instruments", |ui| {
                            if !self.circuit_in_front() {
                                ui.disable();
                            }
                            ui.checkbox(&mut self.bench.show_scope, "📈 Oscilloscope");
                            ui.checkbox(&mut self.bench.show_meter, "🔢 Multimeter");
                            ui.checkbox(&mut self.bench.show_logic, "📊 Logic analyser");
                            ui.checkbox(&mut self.bench.show_spectrum, "📶 Spectrum analyser");
                            ui.checkbox(&mut self.analyses.show_fgen, "〰 Function generator");
                            ui.checkbox(&mut self.serial.show, "⌨ Serial monitor");
                            ui.checkbox(&mut self.debugger.show, "🐞 MCU debugger");
                            ui.separator();
                            ui.checkbox(
                                &mut self.analyses.show_bode,
                                "📉 Bode plotter (AC analysis)",
                            );
                            ui.checkbox(
                                &mut self.analyses.show_transfer,
                                "↗ DC transfer (sweep a source or part)",
                            );
                            ui.checkbox(&mut self.analyses.show_tracer, "〽 Curve tracer");
                            ui.separator();
                            if ui
                                .add_enabled(
                                    crate::float::any_popped(ctx),
                                    egui::Button::new("Dock all instruments"),
                                )
                                .on_hover_text(
                                    "Bring every instrument that is in a window of its own back \
                                 inside the main window",
                                )
                                .clicked()
                            {
                                crate::float::dock_all(ctx);
                                ui.close();
                            }
                        });
                        ui.menu_button("View", |ui| {
                            ui.checkbox(&mut self.show_voltages, "Node voltages on the schematic");
                            ui.separator();
                            self.zoom_menu(ui);
                            ui.separator();
                            ui.menu_button("Panels", |ui| {
                                for pane in Pane::SIDE_PANELS {
                                    let mut open = dock::is_open(&self.dock, pane);
                                    if ui.checkbox(&mut open, pane.title()).changed() {
                                        if open {
                                            dock::open(&mut self.dock, pane);
                                        } else {
                                            dock::close(&mut self.dock, pane);
                                        }
                                    }
                                }
                            });
                            if ui
                                .button("Reset layout")
                                .on_hover_text("Put every panel back where it started")
                                .clicked()
                            {
                                self.dock = dock::default_layout();
                                ui.close();
                            }
                        });
                        ui.menu_button("Window", |ui| {
                            self.window_menu(ui);
                        });
                    });
                    let help = ui.menu_button("Help", |ui| {
                        if ui.button("About Dunbrec").clicked() {
                            self.show_about = true;
                            ui.close();
                        }
                        if ui
                            .add(egui::Button::new("User guide").shortcut_text("F1"))
                            .clicked() {
                            self.guide.bring_up(ui.ctx());
                            ui.close();
                        }
                        if ui.button("Keyboard shortcuts").clicked() {
                            self.show_shortcuts = true;
                            ui.close();
                        }
                        if ui
                            .button("Welcome tour")
                            .on_hover_text("A short walk through the window, on a small example")
                            .clicked()
                        {
                            self.request(Pending::Tour);
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button("Check for updates…")
                            .on_hover_text("Ask GitHub whether a newer Dunbrec has been released")
                            .clicked()
                        {
                            self.update_check =
                                Some(UpdateCheck::start(ui.ctx(), &self.updater.latest));
                            ui.close();
                        }
                    });
                    crate::tour::mark(ctx, crate::tour::Spot::Help, help.response.rect);
                });
        });
    }

    /// Moving between the open circuits, closing them, and the list of them.
    pub(super) fn window_menu(&mut self, ui: &mut egui::Ui) {
        let order = dock::circuit_order(&self.dock);
        let several = order.len() > 1;
        let active = self.active().id;
        for (label, keys, step) in [
            ("Next circuit", "Ctrl+Tab", 1),
            ("Previous circuit", "Ctrl+Shift+Tab", -1),
        ] {
            if ui
                .add_enabled(several, egui::Button::new(label).shortcut_text(keys))
                .clicked()
            {
                self.cycle_circuits(step);
                ui.close();
            }
        }
        ui.separator();
        if ui
            .add_enabled(several, egui::Button::new("Close all but this one"))
            .clicked()
        {
            self.request(Pending::CloseOthers(active));
            ui.close();
        }
        // Program files by themselves are closed along with the circuits.
        let all = if self.circuits.iter().any(OpenCircuit::is_program) {
            "Close all"
        } else {
            "Close all circuits"
        };
        if ui
            .add_enabled(self.circuit_open, egui::Button::new(all))
            .clicked()
        {
            self.request(Pending::CloseAll);
            ui.close();
        }
        ui.separator();
        if !self.circuit_open {
            ui.label(RichText::new("No circuit open").weak());
        }
        for id in order {
            let Some(index) = self.index_of(id) else {
                continue;
            };
            let circuit = &self.circuits[index];
            let dot = if circuit.doc.is_dirty() { " •" } else { "" };
            let name = format!("{}{dot}", circuit.name());
            if ui.selectable_label(index == self.active, name).clicked() {
                self.switch_to(index);
                ui.close();
            }
        }
    }

    /// Ask which version to keep of source files changed here and elsewhere.
    pub(super) fn overwrite_dialog(&mut self, ctx: &egui::Context) {
        let Some(ask) = &self.overwrite_ask else {
            return;
        };
        let Some(index) = self.index_of(ask.circuit) else {
            self.overwrite_ask = None;
            return;
        };
        // What is not text cannot be taken into the editor.
        let readable = ask.files.iter().all(|(_, now)| now.is_some());
        let buttons: &[&str] = if readable {
            &["Keep mine", "Use the other", "Cancel"]
        } else {
            &["Keep mine", "Cancel"]
        };
        let cancel = buttons.len() - 1;
        // Cancel is the highlighted button: Enter must not lose either.
        let answer = Dialog {
            id: "overwrite_source",
            kind: dialog::Kind::Warning,
            title: "Changed in another program",
            buttons,
            default: cancel,
            cancel: Some(cancel),
        }
        .show(ctx, |ui| {
            dialog::paragraph(
                ui,
                "Another program has changed this, and it has been changed here too:",
            );
            for (name, _) in &ask.files {
                dialog::paragraph(ui, &format!("•  {name}"));
            }
            ui.add_space(4.0);
            dialog::paragraph(
                ui,
                "Keep mine saves what is in Dunbrec over the other program’s changes.",
            );
            if readable {
                dialog::paragraph(
                    ui,
                    "Use the other takes the other program’s text; Undo brings yours back.",
                );
            }
        });
        let Some(answer) = answer else { return };
        let Some(ask) = self.overwrite_ask.take() else {
            return;
        };
        if answer == cancel {
            return;
        }
        if answer == 0 {
            self.circuits[index].keep_mine(&ask.files);
        } else {
            self.circuits[index].use_theirs(&ask.files);
            self.debug_loaded = None;
        }
        self.save_to(index, ask.path);
    }

    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        // Asked alone: a question that led to the save waits behind it.
        if self.overwrite_ask.is_some() {
            self.overwrite_dialog(ctx);
            return;
        }
        // And what a crash left, before anything else is done.
        if self.recover_ask.is_some() {
            self.recovery_dialog(ctx);
            return;
        }
        self.drop_unwanted_update();
        if let Some(action) = self.pending.clone() {
            let at_risk = self.at_risk(&action);
            let answer = match at_risk.as_slice() {
                // Nothing left to lose.
                [] => Some(Unsaved::Discard),
                [one] => dialog::unsaved_changes(ctx, &self.circuits[*one].name(), true),
                many => {
                    let names: Vec<String> =
                        many.iter().map(|&i| self.circuits[i].name()).collect();
                    dialog::unsaved_list(ctx, &names, true)
                }
            };
            match answer {
                // A save that is cancelled or fails leaves the question up.
                Some(Unsaved::Save) if at_risk.iter().all(|&i| self.save_circuit(i, false)) => {
                    self.pending = None;
                    self.perform(action);
                    ctx.request_repaint();
                }
                // An update is not left waiting for a save that did not
                // happen.
                Some(Unsaved::Save) if action == Pending::Update => {
                    self.pending = None;
                    self.cancel_update();
                }
                Some(Unsaved::Discard) => {
                    self.pending = None;
                    self.perform(action);
                    ctx.request_repaint();
                }
                Some(Unsaved::KeepEditing) => {
                    self.pending = None;
                    self.drop_unwanted_update();
                }
                _ => {}
            }
        }

        if let Some(ask) = &self.shared_ask {
            let name = ask
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let buttons: &[&str] = if ask.may_share {
                &["Make a copy", "Open as it is", "Cancel"]
            } else {
                &["Make a copy", "Cancel"]
            };
            let answer = Dialog {
                id: "shared_source",
                kind: dialog::Kind::Question,
                title: "Shared source file",
                buttons,
                default: 0,
                cancel: Some(buttons.len() - 1),
            }
            .show(ctx, |ui| {
                for (file, owner) in &ask.shared {
                    dialog::paragraph(ui, &format!("“{file}” is also used by {owner}."));
                }
                ui.add_space(6.0);
                dialog::paragraph(
                    ui,
                    &format!(
                        "Circuits should not share a source file. Open {name} with a copy \
                         of its own?"
                    ),
                );
            });
            if let Some(choice) = answer
                && let Some(ask) = self.shared_ask.take()
            {
                match buttons[choice] {
                    "Make a copy" => self.open_with_copies(ask),
                    "Open as it is" => {
                        let mut doc = Document::new(ask.schematic, None);
                        doc.mark_saved(ask.path);
                        self.add_opened(doc, &ask.problems);
                    }
                    _ => {}
                }
            }
        }

        if let Some(edit) = &self.shared_edit {
            let answer = Dialog {
                id: "shared_edit",
                kind: dialog::Kind::Question,
                title: "Shared source file",
                buttons: &["Make a copy", "Undo the change"],
                default: 0,
                cancel: Some(1),
            }
            .show(ctx, |ui| {
                for (file, owner) in &edit.shared {
                    dialog::paragraph(ui, &format!("“{file}” is already used by {owner}."));
                }
                ui.add_space(6.0);
                dialog::paragraph(
                    ui,
                    "Circuits cannot share a source file. Use a copy of it here instead?",
                );
            });
            if let Some(choice) = answer
                && let Some(edit) = self.shared_edit.take()
            {
                if choice == 0 {
                    self.copy_for_edit(edit);
                } else if let Some(index) = self.index_of(edit.circuit) {
                    self.circuits[index].doc.undo();
                }
            }
        }

        if let Some(ask) = &mut self.assign_ask {
            let name = ask
                .file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let (chips, chosen) = (&ask.chips, &mut ask.chosen);
            let answer = Dialog {
                id: "assign_source",
                kind: dialog::Kind::Question,
                title: "Use a source file",
                buttons: &["Use it", "Cancel"],
                default: 0,
                cancel: Some(1),
            }
            .show(ctx, |ui| {
                dialog::paragraph(ui, &format!("Which microcontroller should run “{name}”?"));
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        for (i, (_, _, label)) in chips.iter().enumerate() {
                            ui.radio_value(chosen, i, RichText::new(label).size(14.5));
                        }
                    });
            });
            if let Some(choice) = answer
                && let Some(mut ask) = self.assign_ask.take()
                && choice == 0
                && ask.chosen < ask.chips.len()
            {
                let (circuit, chip, _) = ask.chips.swap_remove(ask.chosen);
                self.assign(&ask.file, circuit, chip);
            }
        }

        if self.active().canvas.has_label_request() {
            let answer = Dialog {
                id: "label",
                kind: dialog::Kind::Question,
                title: "Net label",
                buttons: &["OK", "Cancel"],
                default: 0,
                cancel: Some(1),
            }
            .show(ctx, |ui| {
                dialog::paragraph(ui, "Name this net. Nets with the same name are connected.");
                ui.add_space(8.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.label_name)
                        .hint_text("e.g. VOUT")
                        .desired_width(f32::INFINITY),
                );
                r.request_focus();
            });
            if let Some(choice) = answer {
                let at = self.active_mut().canvas.take_label_request();
                let name = std::mem::take(&mut self.label_name).trim().to_string();
                if let (0, Some(at), false) = (choice, at, name.is_empty()) {
                    self.active_mut().doc.edit(|s| s.add_label(name, at));
                }
            }
        }

        if self.circuit_open && self.active().canvas.group_request {
            let answer = Dialog {
                id: "group",
                kind: dialog::Kind::Question,
                title: "Group",
                buttons: &["OK", "Cancel"],
                default: 0,
                cancel: Some(1),
            }
            .show(ctx, |ui| {
                dialog::paragraph(
                    ui,
                    "Name this group. It is drawn as one box until you expand it.",
                );
                ui.add_space(8.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.group_name)
                        .hint_text("e.g. Power supply")
                        .desired_width(f32::INFINITY),
                );
                r.request_focus();
            });
            if let Some(choice) = answer {
                self.active_mut().canvas.group_request = false;
                let name = std::mem::take(&mut self.group_name).trim().to_string();
                if choice == 0 && !name.is_empty() {
                    self.active_mut().group_selection(&name);
                }
            }
        }

        if let Some(window) = &mut self.examples_window
            && let Some(answer) = window.show(ctx)
        {
            // Opened next time at the same category.
            self.example_category = window.category();
            self.examples_window = None;
            if let Some(i) = answer {
                self.request(Pending::Example(i));
            }
        }

        if let Some(window) = &mut self.parts_list
            && let Some(answer) = window.show(ctx)
            && let Some(window) = self.parts_list.take()
            && {
                // Prices typed are kept for the next circuit.
                self.settings.costing = window.costing().clone();
                answer == parts_list::Answer::Print
            }
            && let Err(why) = parts_list::print(window.list(), window.costing())
        {
            let said = Message::error(
                "Could not print the parts list",
                "The list was not opened in a web browser.",
            );
            self.message = Some(said.with_detail(why));
        }

        if let Some(choice) = &mut self.part_choice
            && let Some(answer) = choice.show(ctx)
            && let Some(choice) = self.part_choice.take()
            && let crate::user_parts::Answer::Take(name) = answer
        {
            self.make_part(&choice.text, &name);
        }

        self.update_dialogs(ctx);
        self.tools_dialog(ctx);

        if let Some(ask) = &mut self.new_project_box
            && let Some(answer) = ask.show(ctx)
        {
            self.new_project_box = None;
            if let Some(choice) = answer {
                self.make_project(choice);
            }
        }

        if let (Some(prompt), Some(project)) = (&mut self.name_prompt, &self.project) {
            match prompt.show(ctx, project) {
                Some(Some(command)) => {
                    self.name_prompt = None;
                    self.run_project_command(command);
                }
                Some(None) => {
                    let unsaved = prompt.saving_new();
                    self.name_prompt = None;
                    if let Some((circuit, again)) = unsaved {
                        self.cancel_new(circuit, again);
                    }
                }
                None => {}
            }
        } else {
            // The project was closed while a name was being asked for.
            self.name_prompt = None;
        }

        if let Some(ask) = self.confirm_delete.clone() {
            self.confirm_delete_dialog(ctx, ask);
        }

        if let Some(message) = &self.message
            && dialog::show_message(ctx, message)
        {
            self.message = None;
        }

        self.about_window(ctx);
        self.guide.show(ctx, SHORTCUTS);

        if self.show_shortcuts {
            let mut open = true;
            egui::Window::new("Keyboard shortcuts")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let tallest = ctx.content_rect().height() * 0.75;
                    egui::ScrollArea::vertical()
                        .max_height(tallest)
                        .show(ui, |ui| {
                            egui::Grid::new("shortcuts").striped(true).show(ui, |ui| {
                                for (keys, what) in SHORTCUTS {
                                    ui.monospace(*keys);
                                    ui.label(*what);
                                    ui.end_row();
                                }
                            });
                        });
                });
            self.show_shortcuts = open;
        }
    }

    /// The bar along the bottom: how to use the tool in hand, if it is not
    /// plain selecting, and the zoom of the schematic. Empty with no circuit
    /// open. (It also takes the colour of a running simulation.)
    pub(super) fn status_bar(&mut self, ctx: &egui::Context) {
        let frame = self.run_frame(ctx);
        egui::TopBottomPanel::bottom("status")
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // As tall empty as full, so that nothing above it moves.
                    ui.set_min_height(ui.spacing().interact_size.y);
                    if !self.circuit_in_front() {
                        return;
                    }
                    let mut fit = false;
                    let canvas = &mut self.circuits[self.active].canvas;
                    // The zoom is placed first; the hint gets what is left,
                    // and is cut short rather than run under it. (Pointing at
                    // it then shows the whole of it.)
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // From the right: the row is filled backwards.
                        let button = |ui: &mut egui::Ui, text: &str, hint: &str| {
                            let wide = ui.spacing().interact_size.y * 1.5;
                            ui.add(egui::Button::new(text).min_size(egui::vec2(wide, 0.0)))
                                .on_hover_text(hint)
                                .clicked()
                        };
                        if button(ui, "Actual size", "Zoom to 100 % (0)") {
                            canvas.actual_size();
                        }
                        fit = button(ui, "Fit", "Show the whole circuit (F)");
                        if button(ui, "+", "Zoom in (+)") {
                            canvas.zoom_in();
                        }
                        let percent = canvas.camera.scale / Camera::ACTUAL * 100.0;
                        ui.label(format!("{percent:.0}%"));
                        if button(ui, "\u{2212}", "Zoom out (-)") {
                            canvas.zoom_out();
                        }
                        ui.add_space(12.0);
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if let Some(hint) = tool_hint(&canvas.tool) {
                                ui.add(egui::Label::new(hint).truncate());
                            }
                        });
                    });
                    if fit {
                        self.fit_circuit();
                    }
                });
            });
    }

    /// The zoom items of the View menu.
    fn zoom_menu(&mut self, ui: &mut egui::Ui) {
        let on = self.circuit_in_front();
        let item = |ui: &mut egui::Ui, text: &str, keys: &str| {
            let clicked = ui
                .add_enabled(on, egui::Button::new(text).shortcut_text(keys))
                .clicked();
            if clicked {
                ui.close();
            }
            clicked
        };
        if item(ui, "Zoom in", "+") {
            self.active_mut().canvas.zoom_in();
        }
        if item(ui, "Zoom out", "-") {
            self.active_mut().canvas.zoom_out();
        }
        if item(ui, "Fit whole circuit", "F") {
            self.fit_circuit();
        }
        if item(ui, "Actual size", "0") {
            self.active_mut().canvas.actual_size();
        }
        let mut map = !self.settings.no_overview_map;
        if ui
            .checkbox(&mut map, "Overview map")
            .on_hover_text("A small map of the circuit, while part of it is out of view")
            .changed()
        {
            self.settings.no_overview_map = !map;
        }
    }
}
