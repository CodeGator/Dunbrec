//! The main window: menus, palette, canvas, properties and results.

use std::path::PathBuf;

use dunbrec_core::{
    Chip, Diagnostic, Element, Netlist, NodeId, Schematic, SourceLanguage, units::format_value,
};
use dunbrec_sim::{Sample, lamp_name};
use egui::{Color32, Key, KeyboardShortcut, Modifiers, RichText, ViewportCommand};
use egui_dock::tab_viewer::OnCloseResponse;
use egui_dock::{AllowedSplits, DockArea, DockState, TabViewer};

use crate::Startup;
use crate::analyses_ui::{Analyses, Inputs};
use crate::canvas::{Annotation, Canvas, Item, Marker, PartDrag, Tool};
use crate::code_ui::CodeEditor;
use crate::debugger_ui::{Action as DebugAction, Debugger};
use crate::dialog::{self, Dialog, Message, Unsaved};
use crate::dock::{self, LAYOUT_KEY, Pane};
use crate::document::Document;
use crate::examples::{Category, examples};
use crate::examples_ui::ExamplesWindow;
use crate::fence;
use crate::guide::Guide;
use crate::instruments_ui::{Bench, MeterSignal, Signals};
use crate::leds::Lights;
use crate::library::{PaletteEntry, palette_groups};
use crate::live::{Command, Event, LiveSim};
use crate::new_project::{Choice, NewProject};
use crate::open_circuit::{DcResults, DocTab, NewFile, OpenCircuit, source_title};
use crate::parts_list::{self, PartsList, PartsListWindow};
use crate::project::{self, CircuitCode, Project};
use crate::project_ui::{self, ProjectPanel};
use crate::properties::{DemoRequest, Properties};
use crate::serial_ui::SerialMonitor;
use crate::settings::{STORAGE_KEY, Settings, TempUnit};
use crate::updates::{self, UpdateCheck};

mod circuits;
mod files;
mod interface;
mod projects;
mod recover;
mod ribbon;
mod ribbontabs;
mod run;
mod screenshot;
mod simulation;
#[cfg(test)]
mod tests;
mod tools;
mod update;
mod viewers;
mod welcome;

use run::{Run, Simulation};
pub(crate) use screenshot::Shot;
use viewers::PaneViewer;

/// Keyboard shortcuts shown under Help.
const SHORTCUTS: &[(&str, &str)] = &[
    ("F1", "User guide"),
    ("Ctrl+N / Ctrl+O / Ctrl+S", "New circuit, open, save"),
    ("Ctrl+W", "Close the circuit"),
    (
        "Ctrl+Tab / Ctrl+Shift+Tab",
        "The next or previous open circuit",
    ),
    ("Ctrl+Shift+S", "Save as"),
    ("Ctrl+Z / Ctrl+Y", "Undo, redo"),
    ("Ctrl+C / Ctrl+X / Ctrl+V", "Copy, cut, paste"),
    ("Ctrl+D", "Duplicate the selection"),
    ("Ctrl+A", "Select everything"),
    ("Click a part or wire", "Select it"),
    (
        "Drag",
        "Move the selection; from empty space, select with a box",
    ),
    ("Click a pin", "Start a wire from it"),
    ("B", "Draw a bus"),
    ("Drag a wire corner", "Reshape the wire"),
    (
        "Double-click while wiring",
        "Finish the wire (it also ends on a pin or another wire)",
    ),
    (
        "Tab while wiring",
        "Draw the wire the faint line suggests, to the likely pin",
    ),
    ("Right-click while using a tool", "Stop using it"),
    ("Ctrl+G", "Group the selected parts under a name"),
    ("Ctrl+Shift+G", "Ungroup"),
    ("Del", "Delete the selection"),
    ("R / X", "Rotate / mirror (selection or part being placed)"),
    (
        "Right-click a part",
        "Rotate it once (the whole selection, if it is selected)",
    ),
    (
        "Drag a part from the palette",
        "Drop it on the canvas to place it, then click to place more",
    ),
    ("Hold Ctrl", "Wire for as long as the key is held"),
    ("Hold Alt", "Select for as long as the key is held"),
    ("S", "Select tool"),
    ("W", "Wire tool"),
    ("L", "Net label tool"),
    (
        "J",
        "Junction: click to place, joining wires that cross there",
    ),
    ("P", "Probe tool"),
    ("Esc", "Stop the current tool / clear the selection"),
    ("Space", "Run, pause or resume the simulation"),
    ("Double-click a switch", "Flip it (also while simulating)"),
    (
        "Hold a push button",
        "Press it for as long as the mouse is down",
    ),
    (
        "Mouse wheel",
        "Zoom the schematic (so does a pinch on a touchpad)",
    ),
    ("Shift + wheel", "Scroll it left and right"),
    ("Alt + wheel", "Scroll it up and down"),
    ("+ / -", "Zoom the schematic in / out"),
    ("F", "Show the whole circuit"),
    ("0", "Zoom to actual size (100 %)"),
    ("Middle drag", "Move the drawing"),
];

/// Which project to go to when the user changes projects.
#[derive(Debug, Clone, PartialEq)]
enum ProjectTarget {
    /// An existing project file.
    Open(PathBuf),
    /// A new project, at this file.
    Create(PathBuf),
}

/// Something that may discard unsaved changes, waiting for confirmation.
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    Open,
    OpenPath(PathBuf),
    Example(usize),
    ImportSpice,
    ImportKicad,
    /// Close the project, and with it every open circuit.
    CloseProject,
    /// Close one circuit, by its id (the project stays open).
    CloseCircuit(u32),
    /// Close every open circuit.
    CloseAll,
    /// Close every open circuit but the one with this id.
    CloseOthers(u32),
    /// Leave the open project (and its circuits) for another one.
    SwitchProject(ProjectTarget),
    /// Close the project, and with it every open circuit, for the welcome tour.
    Tour,
    Quit,
    /// Quit, and install the update that has been downloaded.
    Update,
}

/// A file or folder the user asked to delete, waiting for their answer.
#[derive(Debug, Clone)]
struct DeleteAsk {
    path: PathBuf,
    /// Open circuits inside it have unsaved changes: the user is asked about
    /// losing those first.
    discard_first: bool,
    /// It is only to leave the project: nothing is deleted from the disk.
    remove_only: bool,
}

/// A circuit waiting to be opened because it names source files that an open
/// circuit has: two circuits cannot share a file.
struct SharedAsk {
    path: PathBuf,
    /// The circuit as read, with its source files.
    schematic: Schematic,
    /// Source files that could not be read.
    problems: Vec<String>,
    /// Each shared file, and the name of another circuit that uses it.
    shared: Vec<(String, String)>,
    /// None of those circuits is open, so it can also be opened as it is.
    may_share: bool,
}

/// A chip of an open circuit was just given a file another circuit uses.
struct SharedEdit {
    /// The circuit that was changed, by its id.
    circuit: u32,
    /// Each shared file, and the name of another circuit that uses it.
    shared: Vec<(String, String)>,
}

/// A source file waiting for the user to say which chip should run it.
struct AssignAsk {
    file: PathBuf,
    /// The project's microcontrollers: circuit file, chip, and how to
    /// describe it.
    chips: Vec<(PathBuf, dunbrec_core::ComponentId, String)>,
    chosen: usize,
}

/// Which instrument windows are on screen: these stay as they are when the
/// user moves to another circuit. (The speed goes with each circuit.)
#[derive(Clone, Copy)]
struct Shown {
    instruments: [bool; 10],
}

pub(crate) struct DunbrecApp {
    /// The open circuits, each a tab. Never empty: with none open it holds a
    /// blank one that is not shown, and `circuit_open` is false.
    circuits: Vec<OpenCircuit>,
    /// Which of `circuits` the panels show and the commands act on.
    active: usize,
    /// The id the next circuit to be opened gets.
    next_id: u32,
    /// Where the circuit tabs were drawn, to notice one being dragged.
    circuit_tab_rects: Vec<(u32, egui::Rect)>,
    /// The mouse button is down on a circuit tab.
    dragging_circuit: bool,
    /// How many circuits Ctrl+Tab has asked to move on by (back, if
    /// negative) since the last frame.
    cycle_by: isize,
    /// Where the active circuit's own tabs were drawn, for tests to click.
    #[cfg(test)]
    file_tab_rects: Vec<(DocTab, egui::Rect)>,
    /// A circuit that shares a source file, waiting for the user's answer.
    shared_ask: Option<SharedAsk>,
    overwrite_ask: Option<OverwriteAsk>,
    shared_edit: Option<SharedEdit>,
    assign_ask: Option<AssignAsk>,
    live_dc: bool,
    show_voltages: bool,
    pending: Option<Pending>,
    allow_close: bool,
    label_name: String,
    group_name: String,
    message: Option<Message>,
    title: String,
    pub(crate) show_about: bool,
    pub(crate) about: crate::about::AboutState,
    show_shortcuts: bool,
    /// A screenshot run: the scene it sets up, and how far it has got.
    shot: Option<screenshot::Shot>,
    /// The splash screen shown when the program starts (over from the first, in tests and
    /// screenshot runs).
    splash: crate::splash::Splash,
    /// The ribbon: its tab, and whether the File backstage is open.
    ribbon: ribbon::Ribbon,
    settings: Settings,
    settings_dialog: crate::settings_ui::SettingsDialog,
    /// The window for the temperature of the circuit in front is up.
    temperature_open: bool,
    /// The calculators window.
    calculators: crate::calculators::Calculators,
    /// The quizzes' tab.
    quizzes: crate::quiz::Quizzes,
    /// The window for how Layout circuit redraws is up.
    layout_open: bool,
    /// The welcome tour, while it is under way.
    tour: Option<crate::tour::Tour>,
    /// A project file or folder waiting for the user to confirm deleting it.
    confirm_delete: Option<DeleteAsk>,
    /// Asking for the name of a new project file or the new name of one.
    name_prompt: Option<project_ui::NamePrompt>,
    new_project_box: Option<NewProject>,
    /// The window for choosing an example, while it is open.
    examples_window: Option<ExamplesWindow>,
    /// The category it was last left at.
    example_category: Category,
    /// File > Parts list…, while it is open.
    parts_list: Option<PartsListWindow>,
    /// Which subcircuit of a file to make a part of, while it is asked.
    part_choice: Option<crate::user_parts::Choice>,
    /// Help > User guide.
    guide: Guide,
    /// A check for a newer Dunbrec, and the box that says how it went.
    update_check: Option<UpdateCheck>,
    /// The offer to install the Arduino tools, while it is open.
    tools_window: Option<tools::ToolsWindow>,
    /// How they are installed.
    installer: tools::Installer,
    /// Where updates come from and how they are installed.
    updater: updates::Setup,
    /// A downloaded update waiting for the app to be ready to close.
    update_ready: Option<updates::Ready>,
    /// It waits for other copies of Dunbrec to be closed.
    update_blocked: bool,
    /// The screen shown while no project is open.
    projects_screen: crate::projects_screen::ProjectsScreen,
    /// A circuit is open (opened, made, or imported). With none open the
    /// schematic is not shown and nothing that acts on a circuit can be done.
    circuit_open: bool,
    /// A circuit file the program was started with for which no project was
    /// found; the Projects screen offers to make one for it.
    waiting_circuit: Option<PathBuf>,
    /// The copies kept of unsaved work; off until [`start`](Self::start).
    recovery: crate::recovery::Recovery,
    /// When the copies are next to be brought up to date (egui's time).
    copies_due: f64,
    /// That a copy could not be kept has been said.
    copy_failed: bool,
    /// Work a crash left, waiting for the user's answer.
    recover_ask: Option<Vec<crate::recovery::Left>>,
    assistant: crate::assistant::Assistant,

    // ---- live simulation and instruments ----
    bench: Bench,
    simulation: Simulation,
    /// Short hint after a probe click that did not connect.
    probe_hint: Option<String>,
    /// Probe signals, keyed by (document generation, probe revision).
    signals: ((u64, u64), Signals),
    /// Bode plotter, curve tracer, DC transfer, function generator.
    analyses: Analyses,
    /// Microcontroller serial output.
    serial: SerialMonitor,
    /// Where each panel is: docked, tabbed or floating.
    dock: DockState<Pane>,
    /// Text in the palette's search box.
    palette_search: String,
    /// The microcontroller debugger, and the netlist generation whose
    /// firmware it has loaded.
    debugger: Debugger,
    debug_loaded: Option<u64>,

    // ---- projects ----
    /// The open project folder.
    project: Option<Project>,
    project_panel: ProjectPanel,
    /// Whether the window had the focus last frame: getting it back
    /// rescans the project and picks up edits made in other programs.
    was_focused: bool,
}

/// True if two netlists have the same nodes and connections, so a running
/// simulation can take the new one's values without restarting.
fn same_structure(a: &Netlist, b: &Netlist) -> bool {
    a.nodes.len() == b.nodes.len()
        && a.elements.len() == b.elements.len()
        && a.elements
            .iter()
            .zip(&b.elements)
            .all(|(x, y)| x.component == y.component && x.nodes == y.nodes)
}

/// Make everything drawn with `style` larger by the factor `by`: what the
/// "Menu and toolbar size" setting does to those two.
fn enlarge(style: &mut egui::Style, by: f32) {
    for font in style.text_styles.values_mut() {
        font.size *= by;
    }
    let spacing = &mut style.spacing;
    spacing.interact_size *= by;
    spacing.button_padding *= by;
    spacing.item_spacing.x *= by;
    spacing.icon_width *= by;
    spacing.icon_width_inner *= by;
    spacing.icon_spacing *= by;
    spacing.combo_width *= by;
    spacing.menu_width *= by;
}

/// Whether the circuit has something a person watches or works by hand,
/// which sets the "Auto" speed: at any speed but real time, a light that
/// should blink looks stuck.
pub(crate) fn worked_by_eye(netlist: &Netlist) -> bool {
    use dunbrec_core::ComponentKind as K;
    netlist.elements.iter().any(|e| {
        matches!(
            e.kind,
            K::Mcu { .. }
                | K::Led { .. }
                | K::LogicLed
                | K::LedBar { .. }
                | K::SevenSegment { .. }
                | K::RgbLed { .. }
                | K::FourDigit { .. }
                | K::Relay { .. }
                | K::Switch { .. }
                | K::MultiSwitch { .. }
                | K::DipSwitch { .. }
                | K::LogicSwitch { .. }
        )
    })
}

/// The sketches the microcontrollers of `netlist` run that have to be built
/// first: each one's name and text.
fn unbuilt_sketches(netlist: &Netlist, files: &fence::Files) -> Vec<(String, String, Chip)> {
    let mut out: Vec<(String, String, Chip)> = netlist
        .elements
        .iter()
        .filter_map(|e| match &e.kind {
            dunbrec_core::ComponentKind::Mcu { firmware, chip, .. } => {
                dunbrec_sim::unbuilt_sketch(*chip, firmware, files, &netlist.sources)
                    .map(|(name, text)| (name, text, *chip))
            }
            _ => None,
        })
        .collect();
    // Chips may share a file.
    out.sort();
    out.dedup();
    out
}

/// Feed one simulation sample to the instruments.
fn feed(bench: &mut Bench, signals: &Signals, s: &Sample) {
    let v = |n: Option<NodeId>| {
        n.and_then(|n| s.voltages.get(n.0).copied())
            .unwrap_or(f64::NAN)
    };
    let scope = [0, 1, 2, 3].map(|ch| v(signals.scope[ch]));
    bench.scope.push(s.time, scope);
    let meter = match signals.meter {
        MeterSignal::None => f64::NAN,
        MeterSignal::Voltage(p, n) => v(Some(p)) - v(Some(n)),
        MeterSignal::Current(i) => s.currents.get(i).copied().unwrap_or(f64::NAN),
    };
    bench.meter.push(s.time, meter);
    bench.logic.push(
        s.time,
        [0, 1, 2, 3, 4, 5, 6, 7].map(|ch| v(signals.logic[ch])),
    );
    // Only while open: its samples are only fine enough then. What it had
    // is dropped, not joined across the time it was closed.
    if bench.show_spectrum {
        bench.spectrum.push(s.time, v(signals.spectrum));
    } else {
        bench.spectrum.clear();
    }
}

impl DunbrecApp {
    /// The app as the command line asks for it.
    pub(crate) fn start(
        cc: &eframe::CreationContext<'_>,
        startup: Startup,
        shot: Option<screenshot::Shot>,
    ) -> Self {
        if let Some(shot) = shot {
            return Self::for_screenshot(cc, shot);
        }
        let nothing_asked = matches!(startup, Startup::Nothing);
        let (startup, report) = match startup {
            Startup::Updated(report) => (Startup::Nothing, Some(*report)),
            other => (other, None),
        };
        let mut app = Self::opened(cc, startup);
        app.splash = crate::splash::Splash::new();
        let copies = eframe::storage_dir("Dunbrec").map(|d| d.join("recovery"));
        app.recovery = crate::recovery::Recovery::new(copies);
        app.offer_recovery();
        if let Some(report) = report {
            app.after_update(report);
        }
        app.start_tour_if_new(nothing_asked);
        app
    }

    fn opened(cc: &eframe::CreationContext<'_>, startup: Startup) -> Self {
        match startup {
            // `start` has taken the report out of an update's.
            Startup::Nothing | Startup::Updated(_) => Self::new(cc, None, None),
            Startup::Project(path) => Self::new(cc, None, Some(path)),
            Startup::Circuit(circuit) => {
                let (schematic, path) = *circuit;
                Self::new(cc, Some((schematic, Some(path))), None)
            }
            // It waits behind the Projects screen, which says so.
            Startup::Unsaved(circuit) => {
                let (schematic, name) = *circuit;
                let mut app = Self::new(cc, Some((schematic, None)), None);
                app.active_mut().title = Some(name);
                app
            }
            Startup::Failed { path, why } => {
                let mut app = Self::new(cc, None, None);
                app.message = Some(Message::file_error("Could not open the file", &path, why));
                app
            }
        }
    }

    pub(crate) fn new(
        cc: &eframe::CreationContext<'_>,
        initial: Option<(Schematic, Option<PathBuf>)>,
        initial_project: Option<PathBuf>,
    ) -> Self {
        let settings: Settings = cc
            .storage
            .and_then(|s| s.get_string(STORAGE_KEY))
            .map_or_else(Settings::default, |text| Settings::load(&text));
        cc.egui_ctx.set_fonts(crate::fonts::definitions());
        crate::style::apply(&cc.egui_ctx);
        cc.egui_ctx.set_theme(settings.theme.preference());
        cc.egui_ctx.set_zoom_factor(settings.text_size.factor());
        // A circuit file given at start waits until it has a project: the one
        // that lists it, if one is found, or else one the Projects screen
        // offers to make. Nothing of it is opened before then.
        let mut waiting_circuit = None;
        let initial = match initial {
            Some((_, Some(path))) if initial_project.is_none() => {
                waiting_circuit = Some(path);
                None
            }
            other => other,
        };
        let circuit_open = initial.is_some();
        let doc = match initial {
            // No project is open yet, so this is an example, with no file.
            Some((s, path)) => {
                let mut d = Document::new(s, None);
                if let Some(p) = path {
                    d.mark_saved(p);
                }
                d
            }
            None => Document::default(),
        };
        let dock = cc
            .storage
            .and_then(|s| eframe::get_value::<DockState<Pane>>(s, LAYOUT_KEY))
            .map_or_else(dock::default_layout, dock::sanitize);
        // No project is open until the user opens one: the last one is not
        // reopened, so an open project is never a surprise.
        let project: Option<Project> = None;
        let mut app = Self {
            recovery: Default::default(),
            copies_due: 0.0,
            copy_failed: false,
            recover_ask: None,
            project,
            project_panel: ProjectPanel,
            was_focused: true,
            dock,
            palette_search: String::new(),
            debugger: Debugger::default(),
            debug_loaded: None,
            analyses: Analyses::default(),
            serial: SerialMonitor::default(),
            signals: ((u64::MAX, 0), Signals::default()),
            bench: Bench::default(),
            simulation: Simulation::default(),
            probe_hint: None,
            circuits: vec![OpenCircuit::new(doc)],
            active: 0,
            next_id: 1,
            circuit_tab_rects: Vec::new(),
            dragging_circuit: false,
            cycle_by: 0,
            #[cfg(test)]
            file_tab_rects: Vec::new(),
            shared_ask: None,
            overwrite_ask: None,
            shared_edit: None,
            assign_ask: None,
            live_dc: true,
            show_voltages: true,
            pending: None,
            allow_close: false,
            label_name: String::new(),
            group_name: String::new(),
            message: None,
            title: String::new(),
            show_about: false,
            about: Default::default(),
            show_shortcuts: false,
            shot: None,
            splash: crate::splash::Splash::skipped(),
            ribbon: ribbon::Ribbon::default(),
            settings,
            settings_dialog: Default::default(),
            temperature_open: false,
            calculators: Default::default(),
            quizzes: Default::default(),
            layout_open: false,
            tour: None,
            confirm_delete: None,
            name_prompt: None,
            new_project_box: None,
            examples_window: None,
            example_category: Category::default(),
            parts_list: None,
            part_choice: None,
            guide: Guide::default(),
            update_check: None,
            tools_window: None,
            installer: Default::default(),
            updater: Default::default(),
            update_ready: None,
            update_blocked: false,
            projects_screen: Default::default(),
            circuit_open,
            waiting_circuit,
            assistant: Default::default(),
        };
        if app.project.is_some() {
            dock::open(&mut app.dock, Pane::Project);
        }
        if let Some(file) = initial_project {
            app.open_project(&file);
        }
        app.open_waiting_in_its_project();
        // A circuit given at start does not come through `add_circuit`.
        if app.circuit_open {
            app.active_mut().give_builtins_files(|_| false);
        }
        app
    }

    /// The folder of the open project, which source files must be inside;
    /// empty without a project.
    fn project_root(&self) -> PathBuf {
        self.project
            .as_ref()
            .map(|p| p.root.clone())
            .unwrap_or_default()
    }

    /// The circuit the panels show and the commands act on.
    fn active(&self) -> &OpenCircuit {
        &self.circuits[self.active]
    }

    fn active_mut(&mut self) -> &mut OpenCircuit {
        &mut self.circuits[self.active]
    }
}

/// What the circuit is doing, for the assistant: the running simulation if
/// there is one for this circuit, else the DC point, plus serial output.
fn assistant_readings(
    netlist: &Netlist,
    sections: Vec<(String, Vec<String>)>,
    latest: Option<&Sample>,
    running: bool,
    dc: &Option<DcResults>,
    generation: u64,
    serial: &SerialMonitor,
) -> crate::assistant::Readings {
    let mut r = crate::assistant::Readings {
        heading: "The simulation is not running and no DC point is calculated, so there \
                  are no readings."
            .into(),
        serial: serial.tails(1500),
        sections,
        ..Default::default()
    };
    match (latest, dc) {
        (Some(sample), _) if running => {
            r.heading = format!(
                "The simulation is running; this is a snapshot at t = {}.",
                format_value(sample.time, "s")
            );
            let unused = netlist.unused_nets();
            for (i, node) in netlist.nodes.iter().enumerate().skip(1) {
                if let (false, Some(v)) = (unused.contains(&NodeId(i)), sample.voltages.get(i)) {
                    r.voltages.push((node.name.clone(), *v));
                }
            }
            r.currents = live_currents(netlist, sample);
        }
        (
            _,
            Some(DcResults {
                outcome: Ok(t),
                generation: g,
            }),
        ) if *g == generation => {
            r.heading = "The simulation is not running; this is the DC operating point.".into();
            r.voltages.clone_from(&t.voltages);
            r.currents.clone_from(&t.currents);
            for w in &t.warnings {
                r.heading.push_str(&format!("\nWarning: {w}"));
            }
        }
        _ => {}
    }
    r
}

/// The currents of a running circuit by name: each part's, or for a display
/// that of each of its LEDs.
fn live_currents(netlist: &Netlist, sample: &Sample) -> Vec<(String, f64)> {
    let mut named = Vec::new();
    for (index, (e, &i)) in netlist.elements.iter().zip(&sample.currents).enumerate() {
        match sample.lamps.iter().find(|(element, _)| *element == index) {
            Some((_, lamps)) => named.extend(
                lamps
                    .iter()
                    .enumerate()
                    .map(|(k, &i)| (lamp_name(&e.designator, e.kind.segment_name(k)), i)),
            ),
            None => named.push((e.designator.clone(), i)),
        }
    }
    named
}

/// What to say of a microcontroller pin, named `U1:D9`, that has carried
/// `amps`.
pub(crate) fn overload_warning(name: &str, amps: f64) -> String {
    let (chip, pin) = name.split_once(':').unwrap_or((name, ""));
    format!(
        "{chip} pin {pin} has carried {}. A pin is meant for {} at most, and twice that can \
         damage it: use a larger resistor, or switch the load with a transistor.",
        format_value(amps, "A"),
        format_value(dunbrec_sim::MCU_PIN_RATING, "A")
    )
}

/// Explain a netlist problem in a sentence.
pub(crate) fn describe_diagnostic(schematic: &Schematic, d: &Diagnostic) -> String {
    let name = |id| {
        schematic
            .component(id)
            .map(|c| c.designator.clone())
            .unwrap_or_else(|| "?".into())
    };
    match d {
        Diagnostic::NoGround => "No ground symbol: every circuit needs a 0 V reference.".into(),
        Diagnostic::UnconnectedPin { component, pin } => {
            format!("{} pin {pin} is not connected.", name(*component))
        }
        Diagnostic::FirmwareRefused {
            component,
            firmware,
            remote,
        } => {
            let why = if *remote {
                "it is on another computer or a device"
            } else {
                "it is outside the project folder (copy it into the project, and keep the \
                 circuit there too)"
            };
            format!("{} cannot run “{firmware}”: {why}.", name(*component))
        }
        Diagnostic::LoneBusTap { name } => {
            format!("Only one tap on its bus is called {name}, so it goes nowhere.")
        }
        Diagnostic::ConflictingLabels { names } => {
            format!("One net has several labels: {}.", names.join(", "))
        }
        Diagnostic::MissingModel { component, model } => {
            format!(
                "{} uses model {model}, which is not defined.",
                name(*component)
            )
        }
        Diagnostic::WrongModelKind {
            component,
            model,
            expected,
            ..
        } => format!(
            "{} needs a {} model, but {model} is a different kind.",
            name(*component),
            expected.spice_name()
        ),
        Diagnostic::DuplicateDesignator { designator, .. } => {
            format!("More than one part is called {designator}.")
        }
        Diagnostic::ShortedSource { component } => format!(
            "{} has both pins on the same net, so it drives nothing. Check the wire that joins its + and − sides.",
            name(*component)
        ),
        Diagnostic::LedWithoutResistor { component } => format!(
            "{} is connected straight across a supply with no resistor, so nothing limits its current. Put a resistor in series with it (about 330 Ω for 5 V).",
            name(*component)
        ),
        Diagnostic::FloatingInput { components } => {
            let names: Vec<_> = components.iter().map(|c| name(*c)).collect();
            format!(
                "The logic input of {} is not driven by anything, so it may read high or low at random. Connect it to a supply, to ground or to an output (a resistor to one of them holds it).",
                names.join(", ")
            )
        }
    }
}

/// How to use `tool`, for the bar along the bottom; selecting needs no words.
fn tool_hint(tool: &Tool) -> Option<&'static str> {
    Some(match tool {
        Tool::Select => return None,
        Tool::Place { .. } => "Click to place. R rotates, X mirrors. Esc to stop.",
        Tool::Wire => "Wire: click to start, click to bend. Esc to stop.",
        Tool::Bus => {
            "Bus: click to start, click to turn, double-click to end. Drag across pins to tap \
             them (R reverses). Esc to stop."
        }
        Tool::Label => "Click a wire or pin to name it. Esc to stop.",
        Tool::Probe => "Click a wire, pin or part to connect. Esc to stop.",
    })
}

/// Placing junctions: what the J key picks.
fn junction_tool() -> Tool {
    Tool::Place {
        kind: dunbrec_core::ComponentKind::Junction,
        rotation: dunbrec_core::Rotation::R0,
        mirrored: false,
    }
}

/// What placing `entry` looks like to the canvas.
fn place_tool(entry: &PaletteEntry) -> Tool {
    Tool::Place {
        kind: (entry.make)(),
        rotation: dunbrec_core::Rotation::R0,
        mirrored: false,
    }
}

/// How many part groups, from the top, start open. The rest start shut, so
/// their headings can be seen without scrolling.
const OPEN_AT_FIRST: usize = 2;

/// The junction's place among the tools.
const JUNCTION_TOOL: &str = "● Junction   (J)";

/// The tools, a search box, and the parts library by group. With nothing
/// typed, groups fold open and shut (and are remembered that way); with a
/// search, matching parts are listed under their group and Enter picks the
/// first.
fn palette_ui(
    ui: &mut egui::Ui,
    canvas: &mut Canvas,
    search: &mut String,
    my_parts: &mut Vec<std::sync::Arc<dunbrec_core::subcircuit::Subcircuit>>,
    add_part: &mut bool,
) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        // A long list of parts: its buttons stay as compact as egui makes them.
        ui.spacing_mut().button_padding = egui::Spacing::default().button_padding;
        ui.heading("Tools");
        let tool = canvas.tool.clone();
        if ui
            .selectable_label(tool == Tool::Select, "⬉ Select   (S)")
            .clicked()
        {
            canvas.cancel();
        }
        if ui
            .selectable_label(tool == Tool::Wire, "✏ Wire   (W)")
            .clicked()
        {
            canvas.tool = Tool::Wire;
        }
        if ui
            .selectable_label(tool == Tool::Bus, "☰ Bus   (B)")
            .on_hover_text("Draw many signals as one thick line")
            .clicked()
        {
            canvas.tool = Tool::Bus;
        }
        // A junction is placed like a part, so it can also be dragged.
        let kind = dunbrec_core::ComponentKind::Junction;
        let active = matches!(&tool, Tool::Place { kind: k, .. } if *k == kind);
        let junction = ui
            .add(
                egui::Button::selectable(active, JUNCTION_TOOL)
                    .sense(egui::Sense::click_and_drag()),
            )
            .on_hover_text("Join wires that cross");
        if junction.clicked() {
            canvas.tool = junction_tool();
        }
        junction.dnd_set_drag_payload(PartDrag { kind });
        if junction.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if ui
            .selectable_label(tool == Tool::Label, "🏷 Net label   (L)")
            .clicked()
        {
            canvas.tool = Tool::Label;
        }
        if ui
            .selectable_label(tool == Tool::Probe, "🔌 Probe   (P)")
            .clicked()
        {
            canvas.tool = Tool::Probe;
        }
        ui.add_space(8.0);

        let groups = palette_groups(&search.trim().to_lowercase());
        let searching = !search.trim().is_empty();
        ui.horizontal(|ui| {
            let clear_room = 26.0;
            let edit = ui.add(
                egui::TextEdit::singleline(search)
                    .hint_text("Search parts, e.g. 5V regulator 1A")
                    .desired_width(ui.available_width() - clear_room),
            );
            if searching
                && ui
                    .small_button("×")
                    .on_hover_text("Clear the search")
                    .clicked()
            {
                search.clear();
            }
            if edit.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && let Some((_, entries)) = groups.first()
                && let Some(first) = entries.first()
            {
                canvas.tool = place_tool(first);
            }
        });
        if searching && groups.is_empty() {
            ui.label(RichText::new("No parts match").weak());
        }

        let part_list = |ui: &mut egui::Ui, canvas: &mut Canvas, entries: &[&PaletteEntry]| {
            for entry in entries {
                let kind = (entry.make)();
                let active = matches!(&canvas.tool, Tool::Place { kind: k, .. } if *k == kind);
                // Click to pick the part and place copies; drag it onto the
                // canvas to place one there and go on placing.
                let part = ui.add(
                    egui::Button::selectable(active, entry.name)
                        .sense(egui::Sense::click_and_drag()),
                );
                if part.clicked() {
                    canvas.tool = place_tool(entry);
                }
                part.dnd_set_drag_payload(PartDrag { kind });
                if part.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                }
            }
        };
        // The user's own parts, found by their names.
        let words: Vec<String> = search
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();
        let mine: Vec<usize> = (0..my_parts.len())
            .filter(|&i| {
                let name = my_parts[i].name.to_lowercase();
                words.iter().all(|w| name.contains(w))
            })
            .collect();
        let mut forget = None;
        if !mine.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("My parts").strong());
            for i in mine {
                let kind = dunbrec_core::ComponentKind::Subcircuit(my_parts[i].clone());
                let active = matches!(&canvas.tool, Tool::Place { kind: k, .. } if *k == kind);
                let part = ui
                    .add(
                        egui::Button::selectable(active, &my_parts[i].name)
                            .sense(egui::Sense::click_and_drag()),
                    )
                    .on_hover_text(format!(
                        "A SPICE subcircuit with {} pins. Right-click to remove it from this list.",
                        my_parts[i].ports.len()
                    ));
                if part.clicked() {
                    canvas.tool = Tool::Place {
                        kind: kind.clone(),
                        rotation: dunbrec_core::Rotation::R0,
                        mirrored: false,
                    };
                }
                part.dnd_set_drag_payload(PartDrag { kind });
                if part.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                }
                part.context_menu(|ui| {
                    if ui.button("Remove from my parts").clicked() {
                        forget = Some(i);
                        ui.close();
                    }
                });
            }
        }
        if let Some(i) = forget {
            my_parts.remove(i);
        }
        for (index, (group, entries)) in groups.iter().enumerate() {
            if searching {
                ui.add_space(6.0);
                ui.label(RichText::new(*group).strong());
                part_list(ui, canvas, entries);
            } else {
                egui::CollapsingHeader::new(RichText::new(*group).strong())
                    .id_salt(("parts group", *group))
                    .default_open(index < OPEN_AT_FIRST)
                    .show(ui, |ui| part_list(ui, canvas, entries));
            }
        }
        ui.add_space(6.0);
        if ui
            .button("＋ Part from SPICE file…")
            .on_hover_text("Make a part from a subcircuit in a SPICE model file")
            .clicked()
        {
            *add_part = true;
        }
    });
}

/// Wiring problems in plain English.
fn checks_ui(ui: &mut egui::Ui, netlist: &Netlist, schematic: &Schematic) {
    egui::ScrollArea::vertical()
        .id_salt("checks")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let diags = &netlist.diagnostics;
            if diags.is_empty() {
                ui.label(
                    RichText::new("✔ No wiring problems found")
                        .color(Color32::from_rgb(80, 170, 90)),
                );
            }
            for d in diags {
                let color = match d.severity() {
                    dunbrec_core::Severity::Error => Color32::from_rgb(225, 70, 70),
                    dunbrec_core::Severity::Warning => Color32::from_rgb(220, 160, 40),
                };
                ui.label(RichText::new(describe_diagnostic(schematic, d)).color(color));
            }
        });
}

/// Live node voltages and currents while simulating, otherwise the DC
/// operating point.
fn values_ui(
    ui: &mut egui::Ui,
    netlist: &Netlist,
    running: bool,
    latest: Option<&Sample>,
    overloads: &[(String, f64)],
    dc: &Option<DcResults>,
    dc_pending: bool,
) {
    if let (true, Some(sample)) = (running, latest) {
        ui.strong(format!(
            "Live values at t = {}",
            format_value(sample.time, "s")
        ));
        for (name, amps) in overloads {
            ui.label(
                RichText::new(overload_warning(name, *amps)).color(Color32::from_rgb(220, 160, 40)),
            );
        }
        egui::ScrollArea::vertical()
            .id_salt("live")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let unused = netlist.unused_nets();
                egui::Grid::new("live_table").striped(true).show(ui, |ui| {
                    for (i, node) in netlist.nodes.iter().enumerate().skip(1) {
                        if unused.contains(&NodeId(i)) {
                            continue;
                        }
                        if let Some(v) = sample.voltages.get(i) {
                            ui.monospace(format!("V({})", node.name));
                            ui.monospace(format_value(*v, "V"));
                            ui.end_row();
                        }
                    }
                    for (name, i) in live_currents(netlist, sample) {
                        ui.monospace(format!("I({name})"));
                        ui.monospace(format_value(i, "A"));
                        ui.end_row();
                    }
                });
            });
        return;
    }
    ui.strong("DC operating point");
    if dc_pending {
        let what = if dc.is_some() {
            "Calculating… These are the values from before."
        } else {
            "Calculating…"
        };
        ui.label(RichText::new(what).weak());
    }
    egui::ScrollArea::vertical()
        .id_salt("dc")
        .auto_shrink([false, false])
        .show(ui, |ui| match dc {
            None if dc_pending => {}
            None => {
                ui.label(RichText::new("Simulate → Recalculate DC now").weak());
            }
            // A circuit with nothing in it yet has nothing wrong with it.
            Some(DcResults {
                outcome: Err(e), ..
            }) if netlist.elements.is_empty() => {
                ui.label(RichText::new(e).weak());
            }
            Some(DcResults {
                outcome: Err(e), ..
            }) => {
                ui.label(RichText::new(e).color(Color32::from_rgb(225, 70, 70)));
            }
            Some(DcResults { outcome: Ok(t), .. }) => {
                for w in &t.warnings {
                    ui.label(RichText::new(w).color(Color32::from_rgb(220, 160, 40)));
                }
                egui::Grid::new("dc_table").striped(true).show(ui, |ui| {
                    for (name, v) in &t.voltages {
                        ui.monospace(format!("V({name})"));
                        ui.monospace(format_value(*v, "V"));
                        ui.end_row();
                    }
                    for (name, i) in &t.currents {
                        ui.monospace(format!("I({name})"));
                        ui.monospace(format_value(*i, "A"));
                        ui.end_row();
                    }
                });
            }
        });
}

/// Tell the user which source files could not be opened with a schematic.
fn source_problems(problems: &[String]) -> Message {
    let mut message = Message::info(
        "Some source files could not be opened",
        "A chip is set to run a source file that is missing, cannot be read or is outside \
         the project folder. The rest of the circuit opened normally. To put it right, right-click the red file in the \
         Project panel and choose Remove from project, or choose another program in the chip's \
         properties.",
    )
    .with_detail(problems.join("\n"));
    message.kind = dialog::Kind::Warning;
    message
}

/// A save held back: source files it would write over were changed by
/// another program as well as here.
struct OverwriteAsk {
    /// The circuit being saved, and where to.
    circuit: u32,
    path: PathBuf,
    files: Vec<(String, Option<String>)>,
}

impl eframe::App for DunbrecApp {
    /// Ctrl+Tab is taken out before egui sees it: it would move the keyboard
    /// focus, or type a tab into a source file.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        let mut step = 0;
        input.events.retain(|event| match event {
            egui::Event::Key {
                key: Key::Tab,
                pressed,
                modifiers,
                ..
            } if modifiers.ctrl => {
                if *pressed {
                    step += if modifiers.shift { -1 } else { 1 };
                }
                false
            }
            _ => true,
        });
        self.cycle_by += step;
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        // A screenshot run leaves no trace.
        if self.shot.is_some() {
            return;
        }
        // The tour's example project is not the user's: it is not remembered.
        let mut settings = self.settings.clone();
        if let Some(file) = self.tour_project_file() {
            settings.forget_project(&file);
        }
        eframe::set_value(storage, STORAGE_KEY, &settings);
        eframe::set_value(storage, LAYOUT_KEY, &self.dock);
    }

    /// Closing as it should: what was not saved was discarded by choice.
    fn on_exit(&mut self) {
        self.stop_installing();
        self.recovery.end();
        self.remove_tour_example();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        // The program is not drawn until the splash screen is over.
        if self.splash.show(ctx) {
            return;
        }
        self.drive_screenshot(ctx);
        // The tour points at what is drawn this frame.
        if self.tour.is_some() {
            crate::tour::forget_marks(ctx);
        }
        // Closing with unsaved changes asks first.
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && !self.dirty_circuits().is_empty()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }
        if self.allow_close {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        // Coming back from another program: its edits to the project's
        // files show up.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.was_focused {
            self.refresh_project();
        }
        self.was_focused = focused;

        // The guide is wanted anywhere, also while typing.
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
            self.guide.bring_up(ctx);
        }

        // With no project open, there is only the menu bar and the Projects
        // screen: no toolbar, panels or instrument windows.
        if self.project.is_none() {
            if self.title != "Dunbrec" {
                ctx.send_viewport_cmd(ViewportCommand::Title("Dunbrec".into()));
                self.title = "Dunbrec".into();
            }
            self.ribbon_bar(ui);
            let unsaved = self.circuit_open.then(|| self.active().name());
            let view = crate::projects_screen::View {
                recent: &self.settings.recent_projects,
                waiting: self.waiting_circuit.as_deref(),
                unsaved: unsaved.as_deref(),
            };
            if let Some(command) = self.projects_screen.show(ui, &view) {
                self.run_screen_command(command);
            }
            self.dialogs(ctx);
            self.settings_dialog.show(ctx, &mut self.settings);
            self.show_tour(ctx);
            self.keep_copies(ctx);
            return;
        }

        // A sketch is ready to run once built, whether or not it is in view.
        for circuit in &mut self.circuits {
            circuit.code.poll_build(ctx);
        }
        self.shortcuts(ctx);
        // A chip given a new source file gets its tab, the file is listed in
        // the project, and one another circuit uses is asked about.
        self.check_new_code();
        self.gather_programs();
        self.circuits.iter_mut().for_each(OpenCircuit::note_files);
        self.list_used_files();
        self.offer_to_save();
        let live_dc = self.live_dc && !self.program_in_front();
        self.active_mut().refresh_netlist(live_dc);
        self.continue_run(ctx);
        self.offer_tools_for_a_build();
        self.refresh_signals();
        self.sync_live();
        if self.simulation.sim().is_some_and(|l| !l.paused) {
            ctx.request_repaint();
        }

        let title = if self.circuit_open {
            format!(
                "{}{} — Dunbrec",
                self.active().name(),
                if self.active().doc.is_dirty() {
                    " •"
                } else {
                    ""
                }
            )
        } else {
            let name = self.project.as_ref().map(|p| p.name());
            format!("{} — Dunbrec", name.unwrap_or_default())
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        self.ribbon_bar(ui);
        self.run_toolbar(ui);
        self.status_bar(ui);
        self.dock_area(ui);

        if let Some((at, part)) = self.active_mut().canvas.take_probe_request() {
            let s = self.active().doc.schematic();
            let on_net = self
                .active()
                .node_map
                .1
                .node_at(s, &self.active().netlist.1, at)
                .is_some();
            let display = part
                .and_then(|id| s.component(id))
                .is_some_and(|c| c.kind.led_segments().is_some());
            self.probe_hint = if display && self.bench.wants_part() {
                Some(
                    "A display has no single current to measure: the current through each \
                     of its LEDs is listed under Values."
                        .into(),
                )
            } else {
                self.bench.connect(at, part, on_net).err()
            };
        }
        // The instruments measure a circuit; they come back with one.
        if !self.program_in_front() {
            self.instrument_windows(ctx);
        }
        self.sync_speed();

        // Drop selections of items that no longer exist (after undo etc.).
        self.active_mut().prune_selection();

        self.dialogs(ctx);
        self.settings_dialog.show(ctx, &mut self.settings);
        self.temperature_window(ctx);
        self.layout_window(ctx);
        self.show_tour(ctx);
        self.follow_model();
        self.keep_copies(ctx);
        // Look again soon for a DC point still being calculated.
        if self.active().dc_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}
