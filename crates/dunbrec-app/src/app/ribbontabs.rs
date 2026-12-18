//! What each ribbon tab holds: its groups of buttons. They do what the old menus did.

use egui::Ui;
use egui_phosphor::regular as ph;

use super::ribbon::{Groups, big, big_lit, big_menu};
use super::*;

impl DunbrecApp {
    /// The Edit tab's groups.
    pub(super) fn edit_groups(&mut self, ui: &mut Ui, g: &mut Groups) {
        let open = self.circuit_open;
        let front = self.circuit_in_front();
        let selected = open && !self.active().canvas.selection.is_empty();
        g.group(ui, "History", ph::ARROW_U_UP_LEFT, |ui| {
            let can_undo = open && self.active().doc.can_undo();
            if big(ui, ph::ARROW_U_UP_LEFT, "Undo", can_undo)
                .on_hover_text("Ctrl+Z")
                .clicked()
            {
                self.active_mut().doc.undo();
            }
            let can_redo = open && self.active().doc.can_redo();
            if big(ui, ph::ARROW_U_UP_RIGHT, "Redo", can_redo)
                .on_hover_text("Ctrl+Y")
                .clicked()
            {
                self.active_mut().doc.redo();
            }
        });
        g.group(ui, "Selection", ph::SELECTION, |ui| {
            if big(ui, ph::ARROW_CLOCKWISE, "Rotate", selected)
                .on_hover_text("R")
                .clicked()
            {
                self.active_mut().transform_selection(false);
            }
            if big(ui, ph::FLIP_HORIZONTAL, "Mirror", selected)
                .on_hover_text("X")
                .clicked()
            {
                self.active_mut().transform_selection(true);
            }
            if big(ui, ph::TRASH, "Delete", selected)
                .on_hover_text("Del")
                .clicked()
            {
                self.active_mut().delete_selection();
            }
        });
        g.group(ui, "Clipboard", ph::CLIPBOARD_TEXT, |ui| {
            let can_paste = front && self.active().canvas.clipboard.is_some();
            if big(ui, ph::CLIPBOARD_TEXT, "Paste", can_paste)
                .on_hover_text("Ctrl+V")
                .clicked()
            {
                self.active_mut().paste();
            }
            if big(ui, ph::COPY, "Copy", selected)
                .on_hover_text("Ctrl+C")
                .clicked()
            {
                self.active_mut().copy();
            }
            if big(ui, ph::COPY_SIMPLE, "Duplicate", selected)
                .on_hover_text("Ctrl+D")
                .clicked()
            {
                self.active_mut().copy();
                self.active_mut().paste();
            }
        });
        g.group(ui, "Groups", ph::SQUARES_FOUR, |ui| {
            let can_group = front && self.active().can_group();
            if big(ui, ph::SQUARES_FOUR, "Group", can_group)
                .on_hover_text(
                    "Ctrl+G: gather the selected parts under a name, drawn as one box. The circuit does not change.",
                )
                .clicked()
            {
                self.group_name = "Block".into();
                self.active_mut().canvas.group_request = true;
            }
            let in_group = front && self.active().has_selected_group();
            if big(ui, ph::ARROWS_IN_SIMPLE, "Collapse or expand", in_group).clicked() {
                self.active_mut().toggle_group();
            }
            if big(ui, ph::SELECTION_SLASH, "Ungroup", in_group).on_hover_text("Ctrl+Shift+G").clicked() {
                self.active_mut().ungroup_selection();
            }
        });
        g.group(ui, "Layout", ph::LAYOUT, |ui| {
            if big(ui, ph::LAYOUT, "Layout circuit…", front)
                .on_hover_text(
                    "Redraw the whole circuit with rails on top, ground at the bottom and new wires. \
                     Undo brings the old drawing back.",
                )
                .clicked()
            {
                self.layout_open = true;
            }
        });
    }

    /// The Simulate tab's groups.
    pub(super) fn simulate_groups(&mut self, ui: &mut Ui, g: &mut Groups) {
        let front = self.circuit_in_front();
        g.group(ui, "Operating point", ph::LIGHTNING, |ui| {
            if big_lit(
                ui,
                ph::LIGHTNING,
                "Live DC operating point",
                front,
                self.live_dc,
            )
            .clicked()
            {
                self.live_dc = !self.live_dc;
            }
            if big_lit(
                ui,
                ph::EYE,
                "Show node voltages on schematic",
                front,
                self.show_voltages,
            )
            .clicked()
            {
                self.show_voltages = !self.show_voltages;
            }
            if big(ui, ph::ARROWS_CLOCKWISE, "Recalculate DC now", front).clicked() {
                self.active_mut().run_dc();
            }
        });
        g.group(ui, "Conditions", ph::THERMOMETER, |ui| {
            let label = match self.active().doc.schematic().temperature {
                Some(t) => format!("Temperature…   {}", self.settings.temperature_unit.show(t)),
                None => "Temperature…".to_string(),
            };
            if big(ui, ph::THERMOMETER, &label, front)
                .on_hover_text("Set the temperature the circuit is simulated at")
                .clicked()
            {
                self.temperature_open = true;
            }
        });
    }

    /// The Learn tab's groups.
    pub(super) fn learn_groups(&mut self, ui: &mut Ui, g: &mut Groups) {
        g.group(ui, "Calculators", ph::MATH_OPERATIONS, |ui| {
            let on = self.calculators.open;
            if big_lit(ui, ph::MATH_OPERATIONS, "Calculators", true, on)
                .on_hover_text("Ohm's law, voltage divider, LED resistor, RC and RL, color code, series and parallel")
                .clicked()
            {
                if on {
                    dock::bring_to_front(&mut self.dock, Pane::Calculators);
                } else {
                    self.calculators.open = true;
                }
            }
        });
        g.group(ui, "Quizzes", ph::QUESTION, |ui| {
            let on = self.quizzes.open;
            if big_lit(ui, ph::QUESTION, "Quizzes", true, on)
                .on_hover_text("Work out a value in a circuit, probe it, and have the answer checked by the simulator")
                .clicked()
            {
                if on {
                    dock::bring_to_front(&mut self.dock, Pane::Quizzes);
                } else {
                    self.quizzes.open = true;
                }
            }
        });
    }

    /// The Instruments tab's groups.
    pub(super) fn instruments_groups(&mut self, ui: &mut Ui, g: &mut Groups) {
        let front = self.circuit_in_front();
        g.group(ui, "Instruments", ph::GAUGE, |ui| {
            let flip = |ui: &mut Ui, icon: &str, label: &str, on: &mut bool| {
                if big_lit(ui, icon, label, front, *on).clicked() {
                    *on = !*on;
                }
            };
            flip(
                ui,
                ph::WAVE_SINE,
                "Oscilloscope",
                &mut self.bench.show_scope,
            );
            flip(ui, ph::CALCULATOR, "Multimeter", &mut self.bench.show_meter);
            flip(
                ui,
                ph::CHART_BAR,
                "Logic analyser",
                &mut self.bench.show_logic,
            );
            flip(
                ui,
                ph::CHART_LINE_UP,
                "Spectrum analyser",
                &mut self.bench.show_spectrum,
            );
            flip(
                ui,
                ph::WAVE_TRIANGLE,
                "Function generator",
                &mut self.analyses.show_fgen,
            );
            flip(ui, ph::KEYBOARD, "Serial monitor", &mut self.serial.show);
            flip(ui, ph::BUG, "MCU debugger", &mut self.debugger.show);
        });
        g.group(ui, "Analyses", ph::CHART_LINE, |ui| {
            let flip = |ui: &mut Ui, icon: &str, label: &str, on: &mut bool| {
                if big_lit(ui, icon, label, front, *on).clicked() {
                    *on = !*on;
                }
            };
            flip(
                ui,
                ph::CHART_LINE,
                "Bode plotter (AC analysis)",
                &mut self.analyses.show_bode,
            );
            flip(
                ui,
                ph::ARROWS_LEFT_RIGHT,
                "DC transfer (sweep a source or part)",
                &mut self.analyses.show_transfer,
            );
            flip(ui, ph::PATH, "Curve tracer", &mut self.analyses.show_tracer);
        });
        g.group(ui, "Windows", ph::APP_WINDOW, |ui| {
            let popped = crate::float::any_popped(ui.ctx());
            if big(ui, ph::ARROW_SQUARE_IN, "Dock all instruments", popped)
                .on_hover_text("Bring every instrument that is in a window of its own back inside the main window")
                .clicked()
            {
                crate::float::dock_all(ui.ctx());
            }
        });
    }

    /// The View tab's groups.
    pub(super) fn view_groups(&mut self, ui: &mut Ui, g: &mut Groups) {
        let front = self.circuit_in_front();
        g.group(ui, "Zoom", ph::MAGNIFYING_GLASS_PLUS, |ui| {
            if big(ui, ph::MAGNIFYING_GLASS_PLUS, "Zoom in", front)
                .on_hover_text("+")
                .clicked()
            {
                self.active_mut().canvas.zoom_in();
            }
            if big(ui, ph::MAGNIFYING_GLASS_MINUS, "Zoom out", front)
                .on_hover_text("-")
                .clicked()
            {
                self.active_mut().canvas.zoom_out();
            }
            if big(ui, ph::CORNERS_OUT, "Fit whole circuit", front)
                .on_hover_text("F")
                .clicked()
            {
                self.fit_circuit();
            }
            if big(ui, ph::NUMBER_SQUARE_ONE, "Actual size", front)
                .on_hover_text("0")
                .clicked()
            {
                self.active_mut().canvas.actual_size();
            }
        });
        g.group(ui, "Show", ph::EYE, |ui| {
            if big_lit(
                ui,
                ph::EYE,
                "Node voltages on the schematic",
                true,
                self.show_voltages,
            )
            .clicked()
            {
                self.show_voltages = !self.show_voltages;
            }
            let map = !self.settings.no_overview_map;
            if big_lit(ui, ph::MAP_TRIFOLD, "Overview map", true, map)
                .on_hover_text("A small map of the circuit, while part of it is out of view")
                .clicked()
            {
                self.settings.no_overview_map = map;
            }
        });
        g.group(ui, "Panels", ph::SIDEBAR, |ui| {
            for pane in Pane::SIDE_PANELS {
                let open = dock::is_open(&self.dock, pane);
                if big_lit(ui, panel_icon(pane), pane.title(), true, open).clicked() {
                    if open {
                        dock::close(&mut self.dock, pane);
                    } else {
                        dock::open(&mut self.dock, pane);
                    }
                }
            }
            if big(ui, ph::ARROW_COUNTER_CLOCKWISE, "Reset layout", true)
                .on_hover_text("Put every panel back where it started")
                .clicked()
            {
                self.dock = dock::default_layout();
            }
        });
    }

    /// The Window tab's groups: moving between the open circuits, closing them, and the list.
    pub(super) fn window_groups(&mut self, ui: &mut Ui, g: &mut Groups) {
        let order = dock::circuit_order(&self.dock);
        let several = order.len() > 1;
        let active = self.active().id;
        let open = self.circuit_open;
        g.group(ui, "Go to", ph::ARROWS_LEFT_RIGHT, |ui| {
            if big(ui, ph::ARROW_LEFT, "Previous circuit", several)
                .on_hover_text("Ctrl+Shift+Tab")
                .clicked()
            {
                self.cycle_circuits(-1);
            }
            if big(ui, ph::ARROW_RIGHT, "Next circuit", several)
                .on_hover_text("Ctrl+Tab")
                .clicked()
            {
                self.cycle_circuits(1);
            }
            big_menu(ui, ph::LIST_BULLETS, "Open circuits", open, |ui| {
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
            });
        });
        g.group(ui, "Close", ph::X_CIRCLE, |ui| {
            if big(ui, ph::X_CIRCLE, "Close all but this one", several).clicked() {
                self.request(Pending::CloseOthers(active));
            }
            // Program files by themselves are closed along with the circuits.
            let all = if self.circuits.iter().any(OpenCircuit::is_program) {
                "Close all"
            } else {
                "Close all circuits"
            };
            if big(ui, ph::X, all, open).clicked() {
                self.request(Pending::CloseAll);
            }
        });
    }

    /// The Help tab's groups.
    pub(super) fn help_groups(&mut self, ui: &mut Ui, g: &mut Groups) {
        g.group(ui, "Help", ph::BOOK_OPEN, |ui| {
            if big(ui, ph::BOOK_OPEN, "User guide", true)
                .on_hover_text("F1")
                .clicked()
            {
                self.guide.bring_up(ui.ctx());
            }
            if big(ui, ph::KEYBOARD, "Keyboard shortcuts", true).clicked() {
                self.show_shortcuts = true;
            }
            if big(ui, ph::COMPASS, "Welcome tour", true)
                .on_hover_text("A short walk through the window, on a small example")
                .clicked()
            {
                self.request(Pending::Tour);
            }
        });
        g.group(ui, "Dunbrec", ph::INFO, |ui| {
            if big(ui, ph::INFO, "About Dunbrec", true).clicked() {
                self.show_about = true;
            }
            if big(ui, ph::ARROW_CIRCLE_UP, "Check for updates…", true)
                .on_hover_text("Ask GitHub whether a newer Dunbrec has been released")
                .clicked()
            {
                self.update_check = Some(UpdateCheck::start(ui.ctx(), &self.updater.latest));
            }
        });
    }
}

/// The picture of a side panel's button on the View tab.
fn panel_icon(pane: Pane) -> &'static str {
    match pane {
        Pane::Palette => ph::SQUARES_FOUR,
        Pane::Project => ph::FOLDER_OPEN,
        Pane::Properties => ph::SLIDERS,
        Pane::Checks => ph::LIST_CHECKS,
        Pane::Values => ph::GAUGE,
        _ => ph::CHAT_CIRCLE_TEXT,
    }
}
