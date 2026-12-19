//! The ribbon: a row of tabs with the commands of the tab shown under it, and the File
//! backstage, which takes the place of the old File menu. Laid out as Adua's is.
//!
//! The tabs are the old menus after File. Their commands are in groups of big buttons
//! (`ribbontabs.rs`); a group folds into a button of its own when the window is too narrow, the
//! last first. Everything is drawn at the size the "Menu and toolbar size" setting gives.

use egui::{Color32, Context, FontId, Key, Rect, Response, RichText, Sense, Ui, Vec2};

use super::*;

/// The ribbon's tabs, one for each of the old menus after File.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub(super) enum Tab {
    #[default]
    Edit,
    Simulate,
    Instruments,
    Learn,
    View,
    Window,
    Help,
}

impl Tab {
    const ALL: [Tab; 7] = [
        Tab::Edit,
        Tab::Simulate,
        Tab::Instruments,
        Tab::Learn,
        Tab::View,
        Tab::Window,
        Tab::Help,
    ];

    /// The tabs of the Projects screen, where there is no circuit to work on.
    const BARE: [Tab; 1] = [Tab::Help];

    fn name(self) -> &'static str {
        match self {
            Tab::Edit => "Edit",
            Tab::Simulate => "Simulate",
            Tab::Instruments => "Instruments",
            Tab::Learn => "Learn",
            Tab::View => "View",
            Tab::Window => "Window",
            Tab::Help => "Help",
        }
    }
}

/// What the File backstage shows beside its list.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Page {
    #[default]
    Nothing,
    Recent,
}

/// The ribbon's state.
#[derive(Default)]
pub(super) struct Ribbon {
    pub(super) tab: Tab,
    /// Only the tab names show; a click on a tab shows its commands until the next click away.
    pub(super) minimized: bool,
    /// The File backstage is open.
    pub(super) backstage: bool,
    page: Page,
    /// How wide each group of a tab is when shown in full, as last drawn.
    widths: std::collections::HashMap<Tab, Vec<f32>>,
}

/// The colors of the ribbon, for the dark theme and the light one.
struct Look {
    body: Color32,
    strip: Color32,
    tab_hover: Color32,
    button_hover: Color32,
    button_down: Color32,
    lit: Color32,
    text: Color32,
    dim: Color32,
    group_name: Color32,
    list: Color32,
    pane: Color32,
}

impl Look {
    fn of(ui: &Ui) -> Look {
        Look::new(ui.visuals().dark_mode)
    }

    fn new(dark: bool) -> Look {
        if dark {
            Look {
                body: Color32::from_rgb(58, 63, 76),
                strip: Color32::from_rgb(32, 34, 40),
                tab_hover: Color32::from_rgb(50, 54, 64),
                button_hover: Color32::from_rgb(74, 80, 96),
                button_down: Color32::from_rgb(40, 44, 54),
                lit: Color32::from_rgb(52, 108, 190),
                text: Color32::from_gray(228),
                dim: Color32::from_gray(110),
                group_name: Color32::from_gray(165),
                list: Color32::from_rgb(28, 30, 36),
                pane: Color32::from_rgb(40, 43, 52),
            }
        } else {
            Look {
                body: Color32::from_rgb(228, 231, 237),
                strip: Color32::from_rgb(244, 245, 248),
                tab_hover: Color32::from_rgb(222, 225, 231),
                button_hover: Color32::from_rgb(208, 214, 226),
                button_down: Color32::from_rgb(190, 198, 214),
                lit: Color32::from_rgb(150, 190, 245),
                text: Color32::from_gray(30),
                dim: Color32::from_gray(160),
                group_name: Color32::from_gray(90),
                list: Color32::from_rgb(236, 238, 242),
                pane: Color32::from_rgb(250, 250, 252),
            }
        }
    }
}

/// How much the ribbon is enlarged: the setting's factor, kept for the frame.
fn scale_id() -> egui::Id {
    egui::Id::new("ribbon scale")
}

fn scale(ui: &Ui) -> f32 {
    ui.data(|d| d.get_temp::<f32>(scale_id())).unwrap_or(1.0)
}

/// A big button: an icon over its name, as wide as the name needs. Greyed, it does nothing.
pub(super) fn big(ui: &mut Ui, icon: &str, label: &str, on: bool) -> Response {
    big_lit(ui, icon, label, on, false)
}

/// A big button that stays lit while what it switches is on.
pub(super) fn big_lit(ui: &mut Ui, icon: &str, label: &str, on: bool, lit: bool) -> Response {
    let k = scale(ui);
    let look = Look::of(ui);
    let color = if on { look.text } else { look.dim };
    let small = FontId::proportional(11.5 * k);
    let name = ui.painter().layout_no_wrap(label.to_owned(), small, color);
    let size = Vec2::new((name.size().x + 12.0 * k).max(54.0 * k), 58.0 * k);
    let sense = if on { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, on, label));
    if lit {
        ui.painter().rect_filled(rect, 4.0, look.lit);
    } else if on && resp.hovered() {
        let fill = if resp.is_pointer_button_down_on() {
            look.button_down
        } else {
            look.button_hover
        };
        ui.painter().rect_filled(rect, 4.0, fill);
    }
    ui.painter().text(
        egui::pos2(rect.center().x, rect.top() + 21.0 * k),
        egui::Align2::CENTER_CENTER,
        icon,
        FontId::proportional(26.0 * k),
        color,
    );
    ui.painter().galley(
        egui::pos2(
            rect.center().x - name.size().x * 0.5,
            rect.bottom() - 6.0 * k - name.size().y,
        ),
        name,
        color,
    );
    resp
}

/// A big button that opens a menu of its own.
pub(super) fn big_menu(ui: &mut Ui, icon: &str, label: &str, on: bool, menu: impl FnOnce(&mut Ui)) {
    let resp = big(ui, icon, label, on);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(200.0);
        menu(ui);
    });
}

/// How wide a group is once it has folded into a single button.
const FOLDED_W: f32 = 70.0;

/// The groups of the tab being drawn, and which of them are folded into a button of their own
/// because the window is too narrow for them all, as in Office: the last ones fold first.
#[derive(Default)]
pub(super) struct Groups {
    /// How wide each group is in full.
    widths: Vec<f32>,
    folded: Vec<bool>,
    next: usize,
}

impl Groups {
    /// Which of groups this wide fold to fit in `room`.
    fn plan(widths: &[f32], room: f32, folded_w: f32) -> Vec<bool> {
        let mut folded = vec![false; widths.len()];
        let mut total: f32 = widths.iter().sum();
        for i in (0..widths.len()).rev() {
            if total <= room {
                break;
            }
            total -= (widths[i] - folded_w).max(0.0);
            folded[i] = true;
        }
        folded
    }

    /// A group of buttons with its name under them, and a line after it. Folded, it is one
    /// button with the group's icon and name that opens the buttons.
    pub(super) fn group(&mut self, ui: &mut Ui, name: &str, icon: &str, add: impl FnOnce(&mut Ui)) {
        let k = scale(ui);
        let look = Look::of(ui);
        let i = self.next;
        self.next += 1;
        if self.widths.len() <= i {
            self.widths.resize(i + 1, 0.0);
        }
        if self.folded.get(i).copied().unwrap_or(false) {
            let resp = big(ui, icon, &format!("{name} \u{25BE}"), true);
            egui::Popup::menu(&resp).show(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0 * k;
                    add(ui);
                });
            });
            ui.separator();
            return;
        }
        let from = ui.cursor().min.x;
        ui.vertical(|ui| {
            let font = FontId::proportional(11.0 * k);
            let galley =
                ui.painter()
                    .layout_no_wrap(name.to_owned(), font.clone(), look.group_name);
            ui.set_min_width(galley.size().x + 8.0 * k);
            let used = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0 * k;
                    add(ui);
                })
                .response
                .rect;
            let (r, _) = ui.allocate_exact_size(
                Vec2::new(used.width().max(galley.size().x), 14.0 * k),
                Sense::hover(),
            );
            let at = egui::pos2(used.center().x, r.center().y);
            ui.painter()
                .text(at, egui::Align2::CENTER_CENTER, name, font, look.group_name);
        });
        ui.separator();
        self.widths[i] = ui.cursor().min.x - from;
    }
}

/// The backstage's list while it is drawn: what was chosen.
struct BackstageList {
    page: Page,
    /// A command ran: the backstage closes.
    done: bool,
}

impl BackstageList {
    /// A command in the list, with the keys that do the same shown at its end; true when it is
    /// clicked.
    fn run(&mut self, ui: &mut Ui, label: &str, keys: &str, on: bool) -> bool {
        let mut button = egui::Button::new(RichText::new(label))
            .frame(false)
            .min_size(Vec2::new(
                ui.available_width(),
                30.0 * ui.style().spacing.interact_size.y / 18.0,
            ));
        if !keys.is_empty() {
            button = button.shortcut_text(keys);
        }
        ui.add_enabled(on, button).clicked()
    }

    /// An entry that shows a list of its own on the right.
    fn show(&mut self, ui: &mut Ui, label: &str, page: Page, on: bool) {
        if self.run(ui, &format!("{label}   \u{25B8}"), "", on) {
            self.page = page;
        }
    }
}

impl DunbrecApp {
    /// The ribbon at the top of the window, and the File backstage over what is below it.
    pub(super) fn ribbon_bar(&mut self, ui: &mut Ui) {
        let ctx = &ui.ctx().clone();
        // The ribbon grows with the size setting, but by about half as much as the menus did:
        // its buttons are big already, and it takes room from the circuit.
        let size = 1.0 + (self.settings.bar_size.factor() - 1.0) * 0.55;
        ctx.data_mut(|d| d.insert_temp(scale_id(), size));
        let strip = Look::new(ctx.global_style().visuals.dark_mode).strip;
        let panel = egui::Panel::top("ribbon")
            .frame(
                egui::Frame::new()
                    .fill(strip)
                    .inner_margin(egui::Margin::symmetric(6, 2)),
            )
            .show(ui, |ui| self.ribbon_ui(ui));
        self.backstage_ui(ctx, panel.response.rect.bottom());
    }

    /// The tab strip and the tab shown under it.
    fn ribbon_ui(&mut self, ui: &mut Ui) {
        let k = scale(ui);
        let look = Look::of(ui);
        let in_project = self.project.is_some();
        // The Projects screen has no circuit to work on: only File and Help.
        let tabs: &[Tab] = if in_project { &Tab::ALL } else { &Tab::BARE };
        let shown = if tabs.contains(&self.ribbon.tab) {
            Some(self.ribbon.tab)
        } else if in_project {
            Some(tabs[0])
        } else {
            None
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // File opens the backstage instead of showing commands.
            if tab_label(ui, "File", self.ribbon.backstage, k, &look).clicked() {
                self.ribbon.backstage = !self.ribbon.backstage;
            }
            for &tab in tabs {
                let lit = shown == Some(tab) && !self.ribbon.backstage;
                let resp = tab_label(ui, tab.name(), lit, k, &look);
                if tab == Tab::Help {
                    crate::tour::mark(ui.ctx(), crate::tour::Spot::Help, resp.rect);
                }
                if resp.clicked() {
                    self.ribbon.backstage = false;
                    if shown == Some(tab) {
                        // A second click on the open tab folds the ribbon up, and again opens it.
                        self.ribbon.minimized = !self.ribbon.minimized;
                    } else {
                        self.ribbon.tab = tab;
                        self.ribbon.minimized = false;
                    }
                }
            }
        });
        let Some(tab) = shown else { return };
        if self.ribbon.minimized || self.ribbon.backstage {
            return;
        }
        egui::Frame::new()
            .fill(look.body)
            .inner_margin(egui::Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.set_min_height(84.0 * k);
                ui.set_width(ui.available_width());
                let room = ui.available_width();
                // The groups that fit in full show in full; the rest fold, last first.
                let widths = self.ribbon.widths.remove(&tab).unwrap_or_default();
                let mut g = Groups {
                    folded: Groups::plan(&widths, room, FOLDED_W * k),
                    widths,
                    next: 0,
                };
                // A window too narrow even for that scrolls the groups sideways.
                egui::ScrollArea::horizontal()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0 * k;
                            match tab {
                                Tab::Edit => self.edit_groups(ui, &mut g),
                                Tab::Simulate => self.simulate_groups(ui, &mut g),
                                Tab::Instruments => self.instruments_groups(ui, &mut g),
                                Tab::Learn => self.learn_groups(ui, &mut g),
                                Tab::View => self.view_groups(ui, &mut g),
                                Tab::Window => self.window_groups(ui, &mut g),
                                Tab::Help => self.help_groups(ui, &mut g),
                            }
                        });
                    });
                // If measuring changed what fits, draw again at once with the new plan.
                if Groups::plan(&g.widths, room, FOLDED_W * k) != g.folded {
                    ui.ctx().request_repaint();
                }
                self.ribbon.widths.insert(tab, g.widths);
            });
    }

    /// The File backstage: the whole window below the ribbon, with File's commands in a list
    /// on the left and, for the ones that have a list of their own, that list on the right.
    fn backstage_ui(&mut self, ctx: &Context, top: f32) {
        if !self.ribbon.backstage {
            return;
        }
        let size = self.settings.bar_size.factor();
        let full = ctx.content_rect();
        let area = Rect::from_min_max(egui::pos2(full.left(), top), full.right_bottom());
        egui::Area::new(egui::Id::new("backstage"))
            .order(egui::Order::Foreground)
            .fixed_pos(area.min)
            .show(ctx, |ui| {
                ui.set_clip_rect(area);
                let look = Look::of(ui);
                enlarge(ui.style_mut(), size);
                let (rect, _) = ui.allocate_exact_size(area.size(), Sense::click_and_drag());
                ui.painter().rect_filled(rect, 0.0, look.pane);
                let list = Rect::from_min_size(rect.min, Vec2::new(300.0 * size, rect.height()));
                ui.painter().rect_filled(list, 0.0, look.list);
                let pane = Rect::from_min_max(
                    egui::pos2(list.right() + 24.0, rect.top() + 16.0),
                    rect.right_bottom(),
                );
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(list.shrink2(Vec2::new(8.0, 10.0))),
                    |ui| {
                        self.backstage_list(ui);
                    },
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(pane), |ui| {
                    ui.set_width(pane.width().min(420.0 * size));
                    self.backstage_pane(ui);
                });
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    self.ribbon.backstage = false;
                }
            });
    }

    /// The backstage's list of commands: the old File menu. With no project open only what
    /// makes sense then is live: making or opening a project, Preferences and Quit.
    fn backstage_list(&mut self, ui: &mut Ui) {
        let in_project = self.project.is_some();
        // A circuit given at start waits, unseen, for a project.
        let circuit_open = in_project && self.circuit_open;
        let circuit_in_front = in_project && self.circuit_in_front();
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.style_mut().spacing.button_padding = Vec2::new(10.0, 6.0);
        let mut list = BackstageList {
            page: self.ribbon.page,
            done: false,
        };
        if list.run(ui, "New project…", "", true) {
            self.new_project();
            list.done = true;
        }
        if list.run(ui, "Open project…", "", true) {
            self.pick_and_open_project();
            list.done = true;
        }
        ui.separator();
        if list.run(ui, "New circuit…", "Ctrl+N", in_project) {
            self.new_circuit();
            list.done = true;
        }
        if list.run(ui, "Open…", "Ctrl+O", in_project) {
            self.request(Pending::Open);
            list.done = true;
        }
        list.show(
            ui,
            "Open recent",
            Page::Recent,
            in_project && !self.settings.recent.is_empty(),
        );
        if list.run(ui, "Add example…", "", in_project) {
            self.choose_example();
            list.done = true;
        }
        ui.separator();
        if list.run(ui, "Close project", "", in_project) {
            self.run_project_command(project_ui::Command::CloseProject);
            list.done = true;
        }
        ui.separator();
        if list.run(ui, "Import SPICE netlist…", "", in_project) {
            self.request(Pending::ImportSpice);
            list.done = true;
        }
        if list.run(ui, "Import KiCad schematic…", "", in_project) {
            self.request(Pending::ImportKicad);
            list.done = true;
        }
        if list.run(ui, "Export SPICE netlist…", "", circuit_in_front) {
            self.export_spice();
            list.done = true;
        }
        if list.run(ui, "Parts list…", "", circuit_in_front) {
            let circuit = self.active();
            let parts = PartsList::of(&circuit.name(), circuit.doc.schematic());
            self.parts_list = Some(PartsListWindow::new(parts, self.settings.costing.clone()));
            list.done = true;
        }
        ui.separator();
        let close = if self.program_in_front() {
            "Close file"
        } else {
            "Close circuit"
        };
        if list.run(ui, close, "Ctrl+W", circuit_open) {
            let id = self.active().id;
            self.request(Pending::CloseCircuit(id));
            list.done = true;
        }
        if list.run(ui, "Save", "Ctrl+S", circuit_open) {
            self.save(false);
            list.done = true;
        }
        if list.run(ui, "Save as…", "Ctrl+Shift+S", circuit_in_front) {
            self.save(true);
            list.done = true;
        }
        ui.separator();
        if list.run(ui, "Preferences…", "", true) {
            self.settings_dialog.open();
            list.done = true;
        }
        if list.run(ui, "Quit", "", true) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        self.ribbon.page = list.page;
        if list.done {
            self.ribbon.backstage = false;
        }
    }

    /// The list beside the backstage's list: the recent circuits.
    fn backstage_pane(&mut self, ui: &mut Ui) {
        if self.ribbon.page == Page::Nothing || self.settings.recent.is_empty() {
            return;
        }
        ui.label(RichText::new("Open recent").size(20.0 * self.settings.bar_size.factor()));
        ui.add_space(8.0);
        ui.style_mut().visuals.button_frame = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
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
                    self.ribbon.backstage = false;
                }
            }
            ui.separator();
            if ui.button("Clear list").clicked() {
                self.settings.clear_recent();
            }
        });
    }
}

/// A tab name in the strip: lit while its tab is shown, joined to the body below it.
fn tab_label(ui: &mut Ui, name: &str, lit: bool, k: f32, look: &Look) -> Response {
    let font = FontId::proportional(14.0 * k);
    let galley = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font.clone(), Color32::WHITE);
    let size = Vec2::new(galley.size().x + 22.0 * k, 26.0 * k);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if lit {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius {
                nw: 5,
                ne: 5,
                sw: 0,
                se: 0,
            },
            look.body,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect.shrink2(Vec2::new(0.0, 2.0)), 4.0, look.tab_hover);
    }
    let color = if lit { look.text } else { look.group_name };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        name,
        font,
        color,
    );
    resp
}
