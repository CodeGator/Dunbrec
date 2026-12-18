//! What the two rows of dock tabs draw.

use super::*;
use crate::tour::Spot;

/// What the dock needs to draw each panel: the parts of the app they show
/// or edit, borrowed for one frame.
pub(super) struct PaneViewer<'a> {
    /// What each of the project's circuits runs.
    pub(super) project_code: &'a [CircuitCode],
    pub(super) open_files: &'a [PathBuf],
    /// With no circuit in front, the panels about one only say why.
    pub(super) no_circuit: Option<&'static str>,
    /// The program file in front by itself, in place of a circuit.
    pub(super) program: Option<&'a str>,
    /// Every open circuit's id, name and whether it has unsaved changes.
    pub(super) circuits: &'a [(u32, String, bool)],
    /// The active circuit, whose parts follow.
    pub(super) active_id: u32,
    pub(super) tabs: &'a mut DockState<DocTab>,
    pub(super) hidden: &'a mut std::collections::BTreeSet<String>,
    /// Closing the user asked for from the circuit tabs this frame.
    pub(super) closing: &'a mut Vec<Pending>,
    pub(super) tab_rects: &'a mut Vec<(u32, egui::Rect)>,
    #[cfg(test)]
    pub(super) file_tab_rects: &'a mut Vec<(DocTab, egui::Rect)>,
    pub(super) doc: &'a mut Document,
    pub(super) canvas: &'a mut Canvas,
    pub(super) properties: &'a mut Properties,
    pub(super) code: &'a mut CodeEditor,
    pub(super) debugger: &'a mut Debugger,
    pub(super) live: Option<&'a mut LiveSim>,
    pub(super) palette_search: &'a mut String,
    pub(super) netlist: &'a Netlist,
    pub(super) dc: &'a Option<DcResults>,
    /// Whether the DC operating point is still being calculated.
    pub(super) dc_pending: bool,
    pub(super) latest: Option<&'a Sample>,
    /// The running circuit's overloaded microcontroller pins.
    pub(super) overloads: &'a [(String, f64)],
    /// What the assistant is told the circuit is doing.
    pub(super) readings: &'a dyn Fn() -> crate::assistant::Readings,
    pub(super) running: bool,
    pub(super) annotations: &'a [Annotation],
    pub(super) markers: &'a [Marker],
    pub(super) lights: &'a Lights,
    pub(super) project: Option<&'a Project>,
    pub(super) recent_projects: &'a [PathBuf],
    pub(super) project_panel: &'a mut ProjectPanel,
    /// What the Project panel asked for this frame.
    pub(super) project_command: &'a mut Option<project_ui::Command>,
    pub(super) assistant: &'a mut crate::assistant::Assistant,
    /// A new program file the user applied: the app writes it.
    pub(super) new_program: &'a mut Option<(crate::assistant::Key, crate::edits::NewProgram)>,
    pub(super) ai: &'a crate::ai::AiSettings,
    pub(super) title: &'a str,
    pub(super) open_settings: &'a mut bool,
    /// The user's own parts, and whether they asked to add one from a file.
    pub(super) my_parts: &'a mut Vec<std::sync::Arc<dunbrec_core::subcircuit::Subcircuit>>,
    pub(super) add_part: &'a mut bool,
    pub(super) calculators: &'a mut crate::calculators::Calculators,
    pub(super) quizzes: &'a mut crate::quiz::Quizzes,
    pub(super) quiz_progress: &'a mut crate::quiz::Progress,
    /// The colors of the active circuit's tab.
    pub(super) accent: egui::style::Selection,
}

impl TabViewer for PaneViewer<'_> {
    type Tab = Pane;

    fn title(&mut self, tab: &mut Pane) -> egui::WidgetText {
        let Pane::Circuit(id) = *tab else {
            return tab.title().into();
        };
        match self.circuits.iter().find(|c| c.0 == id) {
            Some((_, name, dirty)) => {
                let dot = if *dirty { " •" } else { "" };
                RichText::new(format!("{name}{dot}")).strong().into()
            }
            None => "".into(),
        }
    }

    // Not from the title, which changes with unsaved changes.
    fn id(&mut self, tab: &mut Pane) -> egui::Id {
        egui::Id::new(("pane", *tab))
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Pane) {
        // Where the welcome tour can point.
        let spot = match *tab {
            Pane::Project => Some(Spot::Project),
            Pane::Palette => Some(Spot::Palette),
            Pane::Properties => Some(Spot::Properties),
            Pane::Checks | Pane::Values => Some(Spot::Results),
            Pane::Circuit(id) if id == self.active_id => Some(Spot::Schematic),
            _ => None,
        };
        if let Some(spot) = spot {
            crate::tour::mark(ui.ctx(), spot, ui.max_rect());
        }
        match *tab {
            // Another circuit than the active one is in front only for the
            // frame in which the user picks it.
            Pane::Circuit(id) if id != self.active_id => {}
            // A program file by itself has no row of tabs of its own.
            Pane::Circuit(_) if self.program.is_some() => {
                let name = self.program.unwrap_or_default();
                egui::Frame::new().inner_margin(6).show(ui, |ui| {
                    self.code.show_file(
                        ui,
                        self.doc,
                        self.debugger,
                        self.live.as_deref_mut(),
                        name,
                    );
                });
            }
            Pane::Circuit(id) => {
                let mut style = egui_dock::Style::from_egui(ui.style());
                style.main_surface_border_stroke = egui::Stroke::NONE;
                let mut documents = DocViewer {
                    doc: &mut *self.doc,
                    canvas: &mut *self.canvas,
                    code: &mut *self.code,
                    debugger: &mut *self.debugger,
                    live: self.live.as_deref_mut(),
                    hidden: &mut *self.hidden,
                    netlist: self.netlist,
                    annotations: self.annotations,
                    markers: self.markers,
                    lights: self.lights,
                    #[cfg(test)]
                    tab_rects: &mut *self.file_tab_rects,
                };
                DockArea::new(&mut *self.tabs)
                    .id(egui::Id::new(("circuit-dock", id)))
                    .style(style)
                    .show_leaf_close_all_buttons(false)
                    .show_leaf_collapse_buttons(false)
                    .show_inside(ui, &mut documents);
            }
            Pane::Palette => {
                if self.program.is_some() {
                    ui.disable();
                }
                palette_ui(
                    ui,
                    self.canvas,
                    self.palette_search,
                    self.my_parts,
                    self.add_part,
                );
            }
            Pane::Properties | Pane::Checks | Pane::Values if self.no_circuit.is_some() => {
                let why = self.no_circuit.unwrap_or_default();
                ui.label(RichText::new(why).weak());
            }
            Pane::Assistant if self.program.is_some() => {
                let why = self.no_circuit.unwrap_or_default();
                ui.label(RichText::new(why).weak());
            }
            Pane::Properties => {
                let selection: Vec<Item> = self.canvas.selection.iter().copied().collect();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.properties.show(ui, self.doc, &selection);
                });
            }
            Pane::Checks => checks_ui(ui, self.netlist, self.doc.schematic()),
            Pane::Values => values_ui(
                ui,
                self.netlist,
                self.running,
                self.latest,
                self.overloads,
                self.dc,
                self.dc_pending,
            ),
            Pane::Project => {
                let embedded = if self.doc.path().is_some() {
                    project::embedded_count(self.doc.schematic())
                } else {
                    0
                };
                let view = project_ui::View {
                    code: self.project_code,
                    open: self.open_files,
                    project: self.project,
                    recent: self.recent_projects,
                    current: self.doc.path(),
                    embedded,
                };
                if let Some(command) = self.project_panel.show(ui, &view) {
                    *self.project_command = Some(command);
                }
            }
            Pane::Assistant => {
                let view = crate::assistant::View {
                    settings: self.ai,
                    title: self.title,
                    schematic: self.doc.schematic(),
                    netlist: self.netlist,
                    readings: self.readings,
                };
                match self.assistant.show(ui, &view) {
                    Some(crate::assistant::Command::OpenSettings) => *self.open_settings = true,
                    Some(crate::assistant::Command::Apply {
                        key,
                        edit: crate::edits::Edit::NewFile(program),
                    }) => *self.new_program = Some((key, program)),
                    Some(crate::assistant::Command::Apply { key, edit }) => {
                        let result = crate::edits::apply(self.doc, &edit);
                        self.assistant.record(key, result);
                    }
                    None => {}
                }
            }
            Pane::Calculators => self.calculators.show_tab(ui),
            Pane::Quizzes => self.quizzes.show_tab(ui, self.quiz_progress),
            Pane::Workspace | Pane::Retired => {}
        }
    }

    fn is_closeable(&self, tab: &Pane) -> bool {
        tab.closeable()
    }

    fn allowed_in_windows(&self, tab: &mut Pane) -> bool {
        tab.floats()
    }

    /// Closing a circuit's tab (its close button, a middle click, or the
    /// tab's menu) closes the circuit, after the question about unsaved
    /// changes; the tab itself is taken out by the circuit closing.
    fn on_close(&mut self, tab: &mut Pane) -> OnCloseResponse {
        if let Pane::Circuit(id) = *tab {
            self.closing.push(Pending::CloseCircuit(id));
            OnCloseResponse::Ignore
        } else {
            OnCloseResponse::Close
        }
    }

    /// A circuit tab's menu closes more than the one tab as well.
    fn context_menu(
        &mut self,
        ui: &mut egui::Ui,
        tab: &mut Pane,
        _surface: egui_dock::SurfaceIndex,
        _node: egui_dock::NodeIndex,
    ) {
        let Pane::Circuit(id) = *tab else { return };
        let others = egui::Button::new("Close all but this one");
        if ui.add_enabled(self.circuits.len() > 1, others).clicked() {
            self.closing.push(Pending::CloseOthers(id));
            ui.close();
        }
        if ui.button("Close all").clicked() {
            self.closing.push(Pending::CloseAll);
            ui.close();
        }
    }

    fn on_tab_button(&mut self, tab: &mut Pane, response: &egui::Response) {
        if let Pane::Circuit(id) = *tab {
            self.tab_rects.push((id, response.rect));
        }
    }

    /// Every panel scrolls itself, or draws edge to edge.
    fn scroll_bars(&self, _tab: &Pane) -> [bool; 2] {
        [false, false]
    }

    /// A circuit fills its tab to the edge, and the one in front stands out.
    fn tab_style_override(
        &self,
        tab: &Pane,
        global: &egui_dock::TabStyle,
    ) -> Option<egui_dock::TabStyle> {
        match tab {
            Pane::Circuit(_) | Pane::Calculators | Pane::Quizzes => {
                let mut style = global.clone();
                style.tab_body.inner_margin = egui::Margin::ZERO;
                for s in [
                    &mut style.active,
                    &mut style.focused,
                    &mut style.active_with_kb_focus,
                    &mut style.focused_with_kb_focus,
                ] {
                    s.bg_fill = self.accent.bg_fill;
                    s.text_color = self.accent.stroke.color;
                }
                Some(style)
            }
            // The empty central area: its tab is not drawn.
            Pane::Workspace => {
                let mut style = global.clone();
                for s in [
                    &mut style.active,
                    &mut style.inactive,
                    &mut style.focused,
                    &mut style.hovered,
                    &mut style.inactive_with_kb_focus,
                    &mut style.active_with_kb_focus,
                    &mut style.focused_with_kb_focus,
                ] {
                    s.bg_fill = egui::Color32::TRANSPARENT;
                    s.outline_color = egui::Color32::TRANSPARENT;
                    s.text_color = egui::Color32::TRANSPARENT;
                }
                style.minimum_width = Some(0.0);
                // With no circuit open this tab is in front, and the line
                // under the row of tabs must not break where it is.
                style.hline_below_active_tab_name = true;
                Some(style)
            }
            _ => None,
        }
    }
}

/// What a circuit's own row of tabs draws: its schematic and source files.
struct DocViewer<'a> {
    doc: &'a mut Document,
    canvas: &'a mut Canvas,
    code: &'a mut CodeEditor,
    debugger: &'a mut Debugger,
    live: Option<&'a mut LiveSim>,
    /// Source files whose tabs are closed.
    hidden: &'a mut std::collections::BTreeSet<String>,
    netlist: &'a Netlist,
    annotations: &'a [Annotation],
    markers: &'a [Marker],
    lights: &'a Lights,
    #[cfg(test)]
    tab_rects: &'a mut Vec<(DocTab, egui::Rect)>,
}

impl TabViewer for DocViewer<'_> {
    type Tab = DocTab;

    fn title(&mut self, tab: &mut DocTab) -> egui::WidgetText {
        match tab {
            DocTab::Schematic => "Schematic".into(),
            DocTab::Source(name) => source_title(self.doc.schematic(), name).into(),
        }
    }

    // Not from the title, which changes with the chips that run a file.
    fn id(&mut self, tab: &mut DocTab) -> egui::Id {
        egui::Id::new(("document", &*tab))
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut DocTab) {
        match tab {
            DocTab::Schematic => self.canvas.show(
                ui,
                self.doc,
                self.netlist,
                self.annotations,
                self.markers,
                self.lights,
            ),
            DocTab::Source(name) => {
                self.code
                    .show_file(ui, self.doc, self.debugger, self.live.as_deref_mut(), name);
            }
        }
    }

    fn is_closeable(&self, tab: &DocTab) -> bool {
        *tab != DocTab::Schematic
    }

    /// Closing a file's tab only stops showing it: it stays with the circuit,
    /// and is saved with it.
    fn on_close(&mut self, tab: &mut DocTab) -> OnCloseResponse {
        if let DocTab::Source(name) = tab {
            self.hidden.insert(name.clone());
        }
        OnCloseResponse::Close
    }

    #[cfg(test)]
    fn on_tab_button(&mut self, tab: &mut DocTab, response: &egui::Response) {
        self.tab_rects.push((tab.clone(), response.rect));
    }

    fn allowed_in_windows(&self, _tab: &mut DocTab) -> bool {
        false
    }

    fn scroll_bars(&self, _tab: &DocTab) -> [bool; 2] {
        [false, false]
    }

    /// The schematic fills its tab to the edge.
    fn tab_style_override(
        &self,
        tab: &DocTab,
        global: &egui_dock::TabStyle,
    ) -> Option<egui_dock::TabStyle> {
        (*tab == DocTab::Schematic).then(|| {
            let mut style = global.clone();
            style.tab_body.inner_margin = egui::Margin::ZERO;
            style
        })
    }
}
