//! The questions put to the user and the status bar.

use super::*;
use crate::canvas::Camera;

impl DunbrecApp {
    // ---------------------------------------------------------- UI ---

    /// Open the window the examples are chosen in.
    pub(super) fn choose_example(&mut self) {
        self.examples_window = Some(ExamplesWindow::new(self.example_category));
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
}
