//! Keyboard shortcuts, the running simulation, the toolbar and the panels.

use super::*;
use crate::earphones::Heard;

impl DunbrecApp {
    // ------------------------------------------------- simulation ---

    // ---------------------------------------------------- shortcuts ---

    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        // Ctrl+Tab works while typing too, but not past a question.
        let step = std::mem::take(&mut self.cycle_by);
        if step != 0 && self.circuit_open && !self.asking() {
            self.cycle_circuits(step);
        }
        let cmd = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        let cmd_shift = |key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, key);
        let pressed = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));
        // So does saving. The other keys belong to the text being typed.
        if self.circuit_open && !self.asking() {
            if pressed(cmd_shift(Key::S)) {
                self.save(true);
            }
            if pressed(cmd(Key::S)) {
                self.save(false);
            }
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if !self.circuit_open {
            if pressed(cmd(Key::O)) {
                self.request(Pending::Open);
            }
            if pressed(cmd(Key::N)) {
                self.new_circuit();
            }
            return;
        }
        if pressed(cmd(Key::W)) {
            let id = self.active().id;
            self.request(Pending::CloseCircuit(id));
        }
        if pressed(cmd_shift(Key::Z)) || pressed(cmd(Key::Y)) {
            self.active_mut().doc.redo();
        }
        if pressed(cmd(Key::Z)) {
            self.active_mut().doc.undo();
        }
        if pressed(cmd(Key::O)) {
            self.request(Pending::Open);
        }
        if pressed(cmd(Key::N)) {
            self.new_circuit();
        }
        // The rest act on a circuit.
        if !self.circuit_in_front() {
            return;
        }
        if pressed(cmd(Key::C)) {
            self.active_mut().copy();
        }
        if pressed(cmd(Key::X)) {
            self.active_mut().copy();
            self.active_mut().delete_selection();
        }
        if pressed(cmd(Key::V)) {
            self.active_mut().paste();
        }
        if pressed(cmd(Key::D)) {
            self.active_mut().copy();
            self.active_mut().paste();
        }
        if pressed(cmd(Key::A)) {
            self.active_mut().select_all();
        }
        if pressed(cmd_shift(Key::G)) {
            self.active_mut().ungroup_selection();
        } else if pressed(cmd(Key::G)) && self.active().can_group() {
            self.group_name = "Block".into();
            self.active_mut().canvas.group_request = true;
        }
        let plain = |key| ctx.input(|i| i.key_pressed(key) && i.modifiers.is_none());
        if plain(Key::W) {
            self.active_mut().canvas.tool = Tool::Wire;
        }
        if plain(Key::B) {
            self.active_mut().canvas.tool = Tool::Bus;
        }
        if plain(Key::L) {
            self.active_mut().canvas.tool = Tool::Label;
        }
        if plain(Key::P) {
            self.active_mut().canvas.tool = Tool::Probe;
        }
        if plain(Key::J) {
            self.active_mut().canvas.tool = junction_tool();
        }
        if plain(Key::Space) {
            self.toggle_run();
        }
        if plain(Key::S) {
            self.active_mut().canvas.cancel();
        }
        // Not Ctrl with + and -, which size the whole interface. On many
        // keyboards + takes Shift.
        let zoom_key = |key| ctx.input(|i| i.key_pressed(key) && !i.modifiers.command);
        if zoom_key(Key::Plus) || zoom_key(Key::Equals) {
            self.active_mut().canvas.zoom_in();
        }
        if zoom_key(Key::Minus) {
            self.active_mut().canvas.zoom_out();
        }
        if plain(Key::Num0) {
            self.active_mut().canvas.actual_size();
        }
        if plain(Key::F) {
            self.fit_circuit();
        }
    }

    /// Show the whole of the active circuit.
    pub(super) fn fit_circuit(&mut self) {
        let circuit = &mut self.circuits[self.active];
        circuit.canvas.fit(circuit.doc.schematic());
    }

    /// Logic LEDs whose input is high: from the running simulation, or
    /// from the DC operating point when stopped.
    pub(super) fn lit_leds(&self) -> std::collections::HashSet<dunbrec_core::ComponentId> {
        let run = self.simulation.run();
        let latest = run.and_then(|run| run.latest.as_ref());
        let voltages: Option<&[f64]> = match (run, latest, &self.active().dc) {
            (Some(run), Some(sample), _) if run.generation == self.active().doc.generation() => {
                Some(&sample.voltages)
            }
            (
                None,
                _,
                Some(DcResults {
                    outcome: Ok(t),
                    generation,
                }),
            ) if *generation == self.active().doc.generation() => Some(&t.node_voltages),
            _ => None,
        };
        let Some(voltages) = voltages else {
            return Default::default();
        };
        self.active()
            .netlist
            .1
            .elements
            .iter()
            .filter(|e| matches!(e.kind, dunbrec_core::ComponentKind::LogicLed))
            .filter(|e| voltages.get(e.nodes[0].0).is_some_and(|v| *v > 2.5))
            .map(|e| e.component)
            .collect()
    }

    /// Relays whose contacts have moved over: in the running simulation, or
    /// at the DC operating point when stopped.
    pub(super) fn pulled_in_relays(&self) -> std::collections::HashSet<dunbrec_core::ComponentId> {
        let current = self.active().doc.generation();
        let elements = &self.active().netlist.1.elements;
        let run = self.simulation.run();
        let latest = run.and_then(|run| run.latest.as_ref());
        match (run, latest, &self.active().dc) {
            (Some(run), Some(sample), _) if run.generation == current => sample
                .relays
                .iter()
                .filter(|(_, pulled_in)| *pulled_in)
                .filter_map(|&(index, _)| Some(elements.get(index)?.component))
                .collect(),
            (
                None,
                _,
                Some(DcResults {
                    outcome: Ok(t),
                    generation,
                }),
            ) if *generation == current => elements
                .iter()
                .filter(|e| {
                    let dunbrec_core::ComponentKind::Relay {
                        coil_resistance,
                        pull_in,
                        ..
                    } = e.kind
                    else {
                        return false;
                    };
                    // At a steady current the coil is its resistance, and
                    // below its pull-in voltage it has not moved.
                    t.currents
                        .iter()
                        .any(|(d, i)| *d == e.designator && i.abs() * coil_resistance >= pull_in)
                })
                .map(|e| e.component)
                .collect(),
            _ => Default::default(),
        }
    }

    /// The power reaching each speaker of the running simulation (W).
    pub(super) fn speaker_powers(
        &self,
    ) -> std::collections::HashMap<dunbrec_core::ComponentId, f64> {
        match self.simulation.run() {
            Some(run) if run.generation == self.active().doc.generation() => {
                run.speaker_meter.powers()
            }
            _ => Default::default(),
        }
    }

    /// What to warn of beside parts of the running simulation.
    pub(super) fn rating_warnings(
        &self,
    ) -> std::collections::HashMap<dunbrec_core::ComponentId, String> {
        match self.simulation.run() {
            Some(run) if run.generation == self.active().doc.generation() => {
                run.rating_meter.warnings()
            }
            _ => Default::default(),
        }
    }

    /// What reaches each earphone of the running simulation.
    pub(super) fn heard_in_earphones(
        &self,
    ) -> std::collections::HashMap<dunbrec_core::ComponentId, Heard> {
        match self.simulation.run() {
            Some(run) if run.generation == self.active().doc.generation() => run.ear_meter.heard(),
            _ => Default::default(),
        }
    }

    /// The current through each LED, by part: from the running simulation, or from
    /// the DC operating point when stopped.
    pub(super) fn led_currents(
        &self,
    ) -> std::collections::HashMap<dunbrec_core::ComponentId, Vec<f64>> {
        let current = self.active().doc.generation();
        match (self.simulation.run(), &self.active().dc) {
            (Some(run), _) if run.generation == current => run.led_meter.currents(),
            (
                None,
                Some(DcResults {
                    outcome: Ok(t),
                    generation,
                }),
            ) if *generation == current => self
                .active()
                .netlist
                .1
                .elements
                .iter()
                .filter_map(|e| {
                    let find = |name: &str| {
                        let found = t.currents.iter().find(|(d, _)| d == name)?;
                        Some(found.1)
                    };
                    let currents = if matches!(e.kind, dunbrec_core::ComponentKind::Led { .. }) {
                        vec![find(&e.designator)?]
                    } else {
                        let (_, segments) = e.kind.led_segments()?;
                        (0..segments.len())
                            .map(|k| find(&lamp_name(&e.designator, e.kind.segment_name(k))))
                            .collect::<Option<_>>()?
                    };
                    Some((e.component, currents))
                })
                .collect(),
            _ => Default::default(),
        }
    }

    // ------------------------------------------------ live simulation ---

    /// Relative firmware paths are relative to the schematic's folder.
    pub(super) fn firmware_dir(&self) -> Option<PathBuf> {
        self.active().firmware_dir()
    }

    pub(super) fn start_sim(&mut self) {
        self.start_sim_with(false);
    }

    /// Before the user's own Build or Run: save the active circuit and its
    /// source files, so that what is built is what is on the disk. A circuit
    /// that has never been saved is built as it is, without asking for a name.
    /// False if saving failed, which has been explained.
    pub(super) fn save_before_build(&mut self) -> bool {
        let doc = &self.active().doc;
        doc.path().is_none() || !doc.is_dirty() || self.save(false)
    }

    /// Run as the user asked (a restart the app makes by itself, after the
    /// circuit is rewired, saves nothing).
    pub(super) fn run_pressed(&mut self, paused: bool) {
        if self.save_before_build() {
            self.start_sim_with(paused);
        }
    }

    /// The Build button of a sketch.
    pub(super) fn build_pressed(&mut self, ctx: &egui::Context, name: &str) {
        if !self.save_before_build() {
            return;
        }
        let circuit = self.active_mut();
        let chip = crate::code_ui::chip_of(circuit.doc.schematic(), name);
        if let Some(file) = circuit.doc.schematic().sources.get(name) {
            circuit.code.build_asked(name);
            circuit.code.build_sketch(ctx, name, &file.text, chip);
        }
    }

    /// Start the live simulation, optionally paused at time zero (for the
    /// debugger to step from the first instruction).
    pub(super) fn start_sim_with(&mut self, paused: bool) {
        self.stop_sim();
        let netlist = self.active().netlist.1.clone();
        if netlist.has_errors() {
            self.simulation = Simulation::failed("Fix the problems listed under Checks first.");
            return;
        }
        // Sketches that have changed are built first; the simulation starts
        // once they all have (see `continue_run`).
        let sketches = unbuilt_sketches(&netlist, &self.active().firmware_files());
        if !sketches.is_empty() {
            for (name, ..) in &sketches {
                self.active_mut().code.forget_failure(name);
            }
            self.simulation = Simulation::Building {
                start_paused: paused,
            };
            return;
        }
        self.bench.clear_readings();
        self.follow_saved_speed();
        let speed = self.bench.run_speed(worked_by_eye(&netlist));
        let models = self.active().doc.schematic().models.clone();
        let files = self.active().firmware_files();
        self.serial.clear();
        // The firmware file is read again for every run, so the debugger
        // lists what this run will execute.
        self.debugger.load(&netlist, &files);
        self.debug_loaded = Some(self.active().netlist.0);
        let debug = self.debugger.setup(&netlist, paused);
        let max_step = self.bench.max_step();
        match LiveSim::start_debug(netlist, models, max_step, speed, &files, debug) {
            Ok(sim) => {
                self.debugger.sim_started();
                let generation = self.active().doc.generation();
                self.simulation =
                    Simulation::Running(Box::new(Run::new(sim, speed, max_step, generation)));
            }
            Err(e) => self.simulation = Simulation::failed(e),
        }
    }

    /// Show the speed the active circuit holds, which opening another
    /// circuit or undoing may have changed.
    fn follow_saved_speed(&mut self) {
        let saved = self.active().doc.schematic().speed;
        self.bench.follow_speed(saved);
    }

    /// The speed box of the toolbar. What is chosen is a change to the
    /// circuit, saved with it.
    pub(super) fn speed_choice(&mut self, ui: &mut egui::Ui) {
        self.follow_saved_speed();
        let ours = self.circuit_in_front();
        let changed = ui
            .add_enabled_ui(ours, |ui| self.bench.speed_combo(ui))
            .inner;
        if changed {
            let speed = self.bench.speed_to_save();
            self.active_mut().doc.edit(|s| s.speed = speed);
        }
    }

    /// The window for the temperature of the circuit in front. What is chosen
    /// is a change to the circuit, saved with it; diodes, LEDs, transistors
    /// and MOSFETs behave as they do at that temperature. Changes apply at
    /// once.
    pub(super) fn temperature_window(&mut self, ctx: &egui::Context) {
        const NOMINAL: f64 = 27.0;
        const PRESETS: [(f64, &str); 5] = [
            (-40.0, "cold"),
            (0.0, "freezing"),
            (NOMINAL, "models"),
            (85.0, "warm case"),
            (125.0, "hot"),
        ];
        if !self.temperature_open {
            return;
        }
        if !self.circuit_in_front() {
            self.temperature_open = false;
            return;
        }
        let saved = self.active().doc.schematic().temperature;
        let unit = self.settings.temperature_unit;
        // What is shown is in the chosen scale; the circuit keeps Celsius.
        let mut shown = unit.in_unit(saved.unwrap_or(NOMINAL));
        let range =
            unit.in_unit(dunbrec_core::MIN_CELSIUS)..=unit.in_unit(dunbrec_core::MAX_CELSIUS);
        let (mut dragging, mut changed) = (false, false);
        let mut chosen = None;
        let mut new_unit = unit;
        let mut open = true;
        egui::Window::new("Circuit temperature")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(
                    "Diodes, LEDs, transistors and MOSFETs are simulated at this                      temperature. Their models are given for 27 °C; resistors and                      capacitors do not change with it.",
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Temperature");
                    let drag = ui.add(
                        egui::DragValue::new(&mut shown)
                            .range(range.clone())
                            .speed(0.5)
                            .max_decimals(1)
                            .suffix(format!(" {}", unit.symbol())),
                    );
                    changed |= drag.changed();
                    dragging |= drag.dragged();
                    ui.add_space(8.0);
                    for other in TempUnit::ALL {
                        ui.radio_value(&mut new_unit, other, other.symbol());
                    }
                });
                let slide = ui.add(
                    egui::Slider::new(&mut shown, range.clone())
                        .show_value(false)
                        .step_by(0.5),
                );
                changed |= slide.changed();
                dragging |= slide.dragged();
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (value, name) in PRESETS {
                        let label = format!("{}  {name}", unit.show(value));
                        let now = (unit.to_celsius(shown) - value).abs() < 0.05;
                        if ui.selectable_label(now, label).clicked() {
                            chosen = Some(value);
                        }
                    }
                });
                ui.add_space(6.0);
                let models = unit.show(NOMINAL);
                let line = if saved.is_some() {
                    format!("Changed from the {models} of the models")
                } else {
                    format!("At the {models} of the models")
                };
                ui.label(RichText::new(line).weak());
                ui.label(
                    RichText::new("A running simulation needs to be started again.")
                        .weak()
                        .small(),
                );
            });
        self.settings.temperature_unit = new_unit;
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        self.temperature_open = open && !escape;
        // A change of scale changes only what is shown.
        let target = chosen.or_else(|| changed.then(|| unit.to_celsius(shown)));
        if let Some(celsius) = target {
            // To a tenth of a degree, so that 80.6 °F is not 27.000000000000004 °C.
            let celsius = (celsius * 10.0).round() / 10.0;
            let value = ((celsius - NOMINAL).abs() > f64::EPSILON).then_some(celsius);
            let set = move |s: &mut dunbrec_core::Schematic| s.temperature = value;
            // One undo step per drag, not one per frame.
            if dragging && chosen.is_none() {
                set(self.active_mut().doc.continue_edit());
            } else {
                self.active_mut().doc.edit(set);
            }
        }
    }

    /// Tell a running simulation when the speed to run at, or the longest
    /// step to take, changes: another choice, another time base or span, or
    /// an instrument opening or closing.
    pub(super) fn sync_speed(&mut self) {
        self.follow_saved_speed();
        let Simulation::Running(run) = &mut self.simulation else {
            return;
        };
        let speed = self.bench.run_speed(worked_by_eye(&run.sim.netlist));
        if speed != run.speed {
            run.sim.send(Command::SetSpeed(speed));
            run.speed = speed;
        }
        let max_step = self.bench.max_step();
        if max_step != run.max_step {
            run.sim.send(Command::SetMaxStep(max_step));
            run.max_step = max_step;
        }
    }

    /// While a run waits for sketches: build the next one, start the
    /// simulation once all are built, or give up on one that fails.
    pub(super) fn continue_run(&mut self, ctx: &egui::Context) {
        let Simulation::Building {
            start_paused: paused,
        } = self.simulation
        else {
            return;
        };
        let files = self.active().firmware_files();
        let sketches = unbuilt_sketches(&self.active().netlist.1, &files);
        let Some((name, text, chip)) = sketches.first() else {
            self.start_sim_with(paused);
            ctx.request_repaint();
            return;
        };
        let code = &mut self.circuits[self.active].code;
        if code.is_building() {
            return;
        }
        let failed = sketches
            .iter()
            .find_map(|(name, text, chip)| Some((name, code.build_failure(name, text, *chip)?)));
        match failed {
            // Nothing is wrong with the sketch: offer what it takes to build it.
            Some((name, _)) if code.lacks_tools(name) => {
                self.offer_tools(tools::Then::Run { paused });
            }
            Some((name, why)) => {
                self.simulation =
                    Simulation::failed(format!("Not started: {name} did not build.\n{why}"));
                // Its tab lists the errors.
                self.active_mut().show_source(name);
                self.message = Some(
                    Message::error(
                        "The simulation was not started",
                        format!(
                            "“{name}” did not build. Its tab shows what is wrong: correct \
                             it and press Run again."
                        ),
                    )
                    .with_detail(why),
                );
            }
            None => code.build_sketch(ctx, name, text, *chip),
        }
        ctx.request_repaint();
    }

    /// End a run, or the wait for one. Why an earlier one stopped is still
    /// said.
    pub(super) fn stop_sim(&mut self) {
        if !matches!(self.simulation, Simulation::Stopped { .. }) {
            self.simulation = Simulation::default();
        }
        self.debugger.sim_stopped();
    }

    /// Run, or pause/resume a running simulation.
    pub(super) fn toggle_run(&mut self) {
        match &mut self.simulation {
            Simulation::Building { .. } => {}
            Simulation::Stopped { .. } => self.run_pressed(false),
            Simulation::Running(run) if run.sim.paused => run.sim.send(Command::Resume),
            Simulation::Running(run) => run.sim.send(Command::Pause),
        }
    }

    /// Keep probe signals and node lookups in step with the schematic.
    pub(super) fn refresh_signals(&mut self) {
        let circuit = &mut self.circuits[self.active];
        circuit.refresh_node_map();
        let key = (circuit.doc.generation(), self.bench.probe_revision);
        if self.signals.0 != key {
            let resolved = self.bench.resolve(
                circuit.doc.schematic(),
                &circuit.netlist.1,
                &circuit.node_map.1,
            );
            self.signals = (key, resolved);
        }
    }

    /// Take results from the simulation thread, and pass it any edits.
    pub(super) fn sync_live(&mut self) {
        let Simulation::Running(run) = &mut self.simulation else {
            return;
        };
        let events = run.sim.poll();
        let mut restart = false;
        let mut error = None;
        for event in events {
            match event {
                Event::Samples(samples) => {
                    for s in samples {
                        feed(&mut self.bench, &self.signals.1, &s);
                        run.take(s);
                    }
                }
                Event::Status { time, keeping_up } => {
                    run.time = time;
                    run.keeping_up = keeping_up;
                }
                Event::Serial(bytes) => {
                    for b in bytes {
                        if let Some(e) = run.sim.netlist.elements.get(b.element) {
                            self.serial.push(&e.designator, &[b.byte]);
                        }
                    }
                }
                Event::Overloads(pins) => run.overloads = pins,
                Event::NeedsRestart => restart = true,
                // A breakpoint or step paused the simulation: the debugger
                // window shows where.
                Event::Halted { halt, snapshot } => {
                    run.sim.paused = true;
                    self.debugger.on_halt(halt, snapshot, &run.sim.mcus);
                }
                Event::McuState { part, snapshot } => {
                    self.debugger.on_state(part, snapshot, &run.sim.mcus);
                }
                Event::Error(e) => error = Some(e),
            }
        }
        self.bench.scope.update();
        self.bench.spectrum.update();
        if let Some(e) = error {
            self.stop_sim();
            self.simulation = Simulation::failed(format!("Simulation stopped: {e}"));
            return;
        }

        let circuit = &self.circuits[self.active];
        let generation = circuit.doc.generation();
        if !restart && generation != run.generation {
            let new = &circuit.netlist.1;
            if new.has_errors() {
                self.stop_sim();
                self.simulation = Simulation::failed(
                    "Simulation stopped: the circuit now has problems (see Checks).",
                );
                return;
            }
            if same_structure(&run.sim.netlist, new) {
                // Same circuit, new values: update it in place.
                let models = &circuit.doc.schematic().models;
                let changed: Vec<(usize, Element)> = new
                    .elements
                    .iter()
                    .enumerate()
                    .filter(|(i, e)| {
                        let old = &run.sim.netlist.elements[*i];
                        old.kind != e.kind
                            || e.kind
                                .model_name()
                                .is_some_and(|m| models.get(m) != run.sim.models.get(m))
                    })
                    .map(|(i, e)| (i, e.clone()))
                    .collect();
                if !changed.is_empty() {
                    run.sim.send(Command::Update(changed, models.clone()));
                }
                run.sim.netlist = new.clone();
                run.sim.models = models.clone();
                run.generation = generation;
            } else {
                restart = true;
            }
        }
        if restart {
            self.start_sim();
        }
    }

    /// Fill for the toolbar and status bar that says whether a simulation
    /// is running (green) or paused (amber); `None` when there is none.
    pub(super) fn run_tint(&self, ctx: &egui::Context) -> Option<Color32> {
        let live = self.simulation.sim()?;
        let dark = ctx.global_style().visuals.dark_mode;
        Some(match (live.paused, dark) {
            (false, true) => Color32::from_rgb(22, 78, 42),
            (false, false) => Color32::from_rgb(196, 232, 204),
            (true, true) => Color32::from_rgb(88, 66, 18),
            (true, false) => Color32::from_rgb(248, 228, 184),
        })
    }

    /// A panel frame in the run tint, or the usual one when stopped.
    pub(super) fn run_frame(&self, ctx: &egui::Context) -> egui::Frame {
        let frame = egui::Frame::side_top_panel(&ctx.global_style());
        match self.run_tint(ctx) {
            Some(fill) => frame.fill(fill),
            None => frame,
        }
    }

    pub(super) fn run_toolbar(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let frame = self.run_frame(ctx);
        let size = self.settings.bar_size.factor();
        let bar = egui::Panel::top("run").frame(frame).show(ui, |ui| {
            enlarge(ui.style_mut(), size);
            ui.add_space(3.0);
            // In a narrow window the rest goes on a second line.
            ui.horizontal_wrapped(|ui| {
                // Whole words and buttons move down; none is broken up.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                if !self.circuit_in_front() {
                    ui.disable();
                }
                match &self.simulation {
                    Simulation::Building { .. } => {
                        ui.spinner();
                        ui.label("Building…");
                        if ui
                            .button("⏹ Stop")
                            .on_hover_text("Do not start the simulation")
                            .clicked()
                        {
                            self.stop_sim();
                        }
                    }
                    Simulation::Stopped { .. } => {
                        if ui.button("▶ Run").on_hover_text("Save the circuit and start the live simulation (Space)").clicked() {
                            self.run_pressed(false);
                        }
                    }
                    Simulation::Running(run) => {
                        let label = if run.sim.paused { "▶ Resume" } else { "⏸ Pause" };
                        if ui.button(label).on_hover_text("Space").clicked() {
                            self.toggle_run();
                        }
                        if ui.button("⏹ Stop").clicked() {
                            self.stop_sim();
                        }
                        if ui.button("↺ Restart").clicked() {
                            self.run_pressed(false);
                        }
                    }
                }
                ui.separator();
                ui.label("Speed");
                self.speed_choice(ui);
                if let Some(run) = self.simulation.run() {
                    // Fixed-width slots: the text changes every frame, and
                    // a label that grows or shrinks would shove everything
                    // after it sideways.
                    let height = ui.spacing().interact_size.y;
                    ui.allocate_ui_with_layout(
                        egui::vec2(130.0 * size, height),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            // The slot shrinks to its contents unless told not to.
                            ui.set_min_size(egui::vec2(130.0 * size, height));
                            ui.label(
                                RichText::new(format!("t = {}", format_value(run.time, "s")))
                                    .monospace(),
                            );
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(96.0 * size, height),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_size(egui::vec2(96.0 * size, height));
                            if run.keeping_up < 0.95 {
                                ui.label(
                                    RichText::new(format!(
                                        "⚠ {:.0}% speed",
                                        run.keeping_up * 100.0
                                    ))
                                    .color(Color32::from_rgb(230, 150, 40)),
                                )
                                .on_hover_text(format!(
                                    "Running at {:.0}% of the chosen speed: the circuit takes longer to simulate than the speed allows. Choose a slower speed or a longer time/div.",
                                    run.keeping_up * 100.0
                                ));
                            }
                        },
                    );
                    if let Some((name, amps)) = run.overloads.first() {
                        let more = match run.overloads.len() {
                            1 => String::new(),
                            n => format!(" +{}", n - 1),
                        };
                        let said: Vec<String> = run
                            .overloads
                            .iter()
                            .map(|(name, amps)| overload_warning(name, *amps))
                            .collect();
                        ui.label(
                            RichText::new(format!(
                                "⚠ {} {}{more}",
                                name.replace(':', " "),
                                format_value(*amps, "A")
                            ))
                            .color(Color32::from_rgb(230, 150, 40)),
                        )
                        .on_hover_text(said.join("\n"));
                    }
                }
                ui.separator();
                let probing = self.active().canvas.tool == Tool::Probe;
                if ui.selectable_label(probing, "🔌 Probe   (P)").clicked() {
                    if probing {
                        self.active_mut().canvas.cancel();
                    } else {
                        self.active_mut().canvas.tool = Tool::Probe;
                    }
                }
                ui.toggle_value(&mut self.bench.show_scope, "📈 Oscilloscope");
                ui.toggle_value(&mut self.bench.show_meter, "🔢 Multimeter");
                ui.toggle_value(&mut self.analyses.show_fgen, "〰 Function gen");
                if let Some(e) = self.simulation.error().map(str::to_string) {
                    ui.separator();
                    let first = e.lines().next().unwrap_or_default();
                    let short = if first.chars().count() > 70 || e.lines().count() > 1 {
                        format!("{}…", first.chars().take(70).collect::<String>())
                    } else {
                        first.to_string()
                    };
                    let label = ui
                        .add(
                            egui::Label::new(
                                RichText::new(format!("⚠ {short}"))
                                    .color(Color32::from_rgb(225, 70, 70)),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text("Click for the full message")
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if label.clicked() {
                        self.message = Some(Message::error(
                            "The simulation could not run",
                            first.to_string(),
                        )
                        .with_detail(e.lines().skip(1).collect::<Vec<_>>().join("\n")));
                    }
                } else if let Some(h) = &self.probe_hint {
                    ui.separator();
                    ui.label(RichText::new(h).color(Color32::from_rgb(230, 150, 40)));
                }
            });
            ui.add_space(3.0);
        });
        crate::tour::mark(ctx, crate::tour::Spot::Toolbar, bar.response.rect);
    }

    /// The instruments: free-floating windows that never dock.
    pub(super) fn instrument_windows(&mut self, ctx: &egui::Context) {
        let probing = self.active().canvas.tool == Tool::Probe;
        let circuit = &mut self.circuits[self.active];
        let s = circuit.doc.schematic();
        let netlist = &circuit.netlist.1;
        let map = &circuit.node_map.1;
        let mut probe_clicked = false;
        if self.bench.show_scope {
            probe_clicked |= self.bench.scope_window(ctx, s, netlist, map, probing);
        }
        if self.bench.show_meter {
            let running = self.simulation.run().is_some();
            probe_clicked |= self
                .bench
                .meter_window(ctx, s, netlist, map, probing, running);
        }
        let inputs = Inputs {
            doc: &mut circuit.doc,
            netlist: &circuit.netlist.1,
            map: &circuit.node_map.1,
            bench: &mut self.bench,
            probing,
            unit: self.settings.temperature_unit,
        };
        probe_clicked |= self.analyses.show(ctx, inputs);
        if self.bench.show_logic {
            let s = circuit.doc.schematic();
            probe_clicked |=
                self.bench
                    .logic_window(ctx, s, &circuit.netlist.1, &circuit.node_map.1, probing);
        }
        if self.bench.show_spectrum {
            let s = circuit.doc.schematic();
            probe_clicked |= self.bench.spectrum_window(
                ctx,
                s,
                &circuit.netlist.1,
                &circuit.node_map.1,
                probing,
            );
        }
        self.serial.window(ctx);
        if probe_clicked {
            circuit.canvas.tool = Tool::Probe;
        }

        // The debugger lists the firmware of the circuit as it is now.
        if (self.debugger.show || !circuit.doc.schematic().sources.is_empty())
            && self.debug_loaded != Some(circuit.netlist.0)
        {
            let files = circuit.firmware_files();
            self.debugger.load(&circuit.netlist.1, &files);
            self.debug_loaded = Some(circuit.netlist.0);
        }
        if self.debugger.window(ctx, self.simulation.sim_mut()) == DebugAction::StartPaused {
            self.run_pressed(true);
        }
    }

    /// What the open instruments show, for the assistant: the oscilloscope's
    /// and logic analyser's channels, the multimeter, and the stopped
    /// microcontroller.
    pub(super) fn instrument_sections(&self) -> Vec<(String, Vec<String>)> {
        let mut out = Vec::new();
        let (s, netlist, map) = (
            self.active().doc.schematic(),
            &self.active().netlist.1,
            &self.active().node_map.1,
        );
        if self.bench.show_scope {
            let mut lines = Vec::new();
            for (i, channel) in self.bench.scope.channels.iter().enumerate() {
                let (Some(point), true) = (self.bench.scope_probes[i], channel.enabled) else {
                    continue;
                };
                // The captured screen of the oscilloscope.
                let Some(sweep) = self.bench.scope.sweep() else {
                    continue;
                };
                let Some(stats) = sweep.stats(i) else {
                    continue;
                };
                let net = match map.node_at(s, netlist, point) {
                    Some(n) if n.is_ground() => "0 (ground)".to_string(),
                    Some(n) => netlist.nodes[n.0].name.clone(),
                    None => "(not on a net)".to_string(),
                };
                let frequency = sweep
                    .frequency(i)
                    .map(|f| format!(", frequency {}", format_value(f, "Hz")))
                    .unwrap_or_default();
                lines.push(format!(
                    "Channel {} on net {net}: min {}, max {}, mean {}, rms {}{frequency}",
                    i + 1,
                    format_value(stats.min, "V"),
                    format_value(stats.max, "V"),
                    format_value(stats.mean, "V"),
                    format_value(stats.rms, "V"),
                ));
            }
            if !lines.is_empty() {
                out.push((
                    format!(
                        "Oscilloscope ({} per division, measured over the screen)",
                        format_value(self.bench.scope.time_per_div, "s")
                    ),
                    lines,
                ));
            }
        }
        if self.bench.show_logic {
            let channels: Vec<(usize, String)> = self
                .bench
                .logic_probes
                .iter()
                .enumerate()
                .filter_map(|(ch, probe)| {
                    let net = match map.node_at(s, netlist, (*probe)?) {
                        Some(n) if n.is_ground() => "0 (ground)".to_string(),
                        Some(n) => netlist.nodes[n.0].name.clone(),
                        None => return None,
                    };
                    Some((ch, net))
                })
                .collect();
            let lines = self.bench.logic.report(&channels);
            if !lines.is_empty() {
                out.push((
                    format!(
                        "Logic analyser ({} on the screen; its channels D0 to D7 are not chip \
                         pins)",
                        format_value(self.bench.logic.window(), "s")
                    ),
                    lines,
                ));
            }
        }
        if self.bench.show_meter
            && let Some(value) = self.bench.meter.reading()
        {
            let mode = self.bench.meter.mode;
            out.push((
                "Multimeter".to_string(),
                vec![format!(
                    "{}: {}",
                    mode.label(),
                    format_value(value, mode.unit())
                )],
            ));
        }
        let paused = self.simulation.sim().is_some_and(|l| l.paused);
        if let Some(lines) = self.debugger.summary(paused) {
            out.push(("Microcontroller (from the debugger)".to_string(), lines));
        }
        out
    }

    /// Draw the dockable panels, with the open circuits in the middle.
    pub(super) fn dock_area(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        // A press on a circuit's tab (as drawn last frame) may become a drag
        // of it.
        let pressed = ctx.input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let Some(at) = pressed {
            self.dragging_circuit = self.circuit_tab_rects.iter().any(|(_, r)| r.contains(at));
        }
        self.circuit_tab_rects.clear();
        #[cfg(test)]
        self.file_tab_rects.clear();
        let ids = self.open_ids();
        // The calculators' tab follows what was asked for; closing its tab
        // is read back after the panels are drawn.
        if self.calculators.open && !dock::is_open(&self.dock, Pane::Calculators) {
            dock::open(&mut self.dock, Pane::Calculators);
        }
        if self.quizzes.open && !dock::is_open(&self.dock, Pane::Quizzes) {
            dock::open(&mut self.dock, Pane::Quizzes);
        }
        if dock::sync_documents(&mut self.dock, &ids) {
            self.show_active_tab();
        }
        if self.circuit_open {
            self.active_mut().sync_tabs();
        }
        let project_code = self.project_code();
        let open_files: Vec<PathBuf> = (0..self.open_ids().len())
            .filter_map(|i| self.circuits[i].doc.path().map(|p| p.to_path_buf()))
            .collect();
        // Why the panels about a circuit have nothing to say, if they do not.
        let no_circuit = if dock::calculators_in_front(&self.dock) {
            Some("The calculators are in front, not a circuit")
        } else if dock::quizzes_in_front(&self.dock) {
            Some("The quizzes are in front, not a circuit")
        } else if !self.circuit_open {
            Some("No circuit open")
        } else if self.program_in_front() {
            Some("A program file is in front, not a circuit")
        } else {
            None
        };
        let program = self.active().program_name().map(str::to_string);
        let names: Vec<(u32, String, bool)> = self
            .circuits
            .iter()
            .map(|c| (c.id, c.name(), c.doc.is_dirty()))
            .collect();
        let active_id = self.active().id;
        let running = self.simulation.run().is_some();
        let lights = Lights {
            logic: self.lit_leds(),
            leds: self.led_currents(),
            speakers: self.speaker_powers(),
            relays: self.pulled_in_relays(),
            earphones: self.heard_in_earphones(),
            warnings: self.rating_warnings(),
        };
        let markers = self.bench.markers(self.active().doc.schematic());
        let title = self.active().name();
        let generation = self.active().doc.generation();
        let live_is_current = self
            .simulation
            .run()
            .is_some_and(|run| run.generation == generation);
        let sections = if dock::is_open(&self.dock, Pane::Assistant) {
            self.instrument_sections()
        } else {
            Vec::new()
        };
        self.circuits[self.active].canvas.overview = !self.settings.no_overview_map;
        // The panels borrow the parts of the circuit one by one.
        let dc_pending = self.circuits[self.active].dc_pending();
        let OpenCircuit {
            doc,
            canvas,
            properties,
            code,
            tabs,
            hidden,
            netlist,
            node_map,
            dc,
            ..
        } = &mut self.circuits[self.active];
        let (netlist, dc) = (&netlist.1, &*dc);
        // Live values while simulating, otherwise the DC point.
        let live_tags: Vec<Annotation>;
        let run = self.simulation.run();
        let latest = run.and_then(|run| run.latest.as_ref());
        let annotations: &[Annotation] = match (run, latest, dc) {
            _ if !self.show_voltages => &[],
            (Some(run), Some(sample), _) if run.generation == generation => {
                live_tags = node_map
                    .2
                    .iter()
                    .filter_map(|place| {
                        sample.voltages.get(place.node.0).map(|v| Annotation {
                            place: *place,
                            text: format_value(*v, "V"),
                        })
                    })
                    .collect();
                &live_tags
            }
            (
                None,
                _,
                Some(DcResults {
                    outcome: Ok(t),
                    generation,
                }),
            ) if *generation == doc.generation() => &t.annotations,
            _ => &[],
        };
        let mut project_command = None;
        let mut closing = Vec::new();
        let mut open_settings = false;
        let mut add_part = false;
        let mut new_program = None;
        // The panels steer the simulation while they show its latest sample.
        let (live, latest, overloads): (_, _, &[(String, f64)]) = match &mut self.simulation {
            Simulation::Running(run) => (Some(&mut run.sim), run.latest.as_ref(), &run.overloads),
            _ => (None, None, &[]),
        };
        let readings = || {
            let mut readings = assistant_readings(
                netlist,
                sections.clone(),
                latest,
                live_is_current,
                dc,
                generation,
                &self.serial,
            );
            if live_is_current {
                for (name, amps) in overloads {
                    let warning = overload_warning(name, *amps);
                    readings.heading.push_str(&format!("\nWarning: {warning}"));
                }
            }
            readings
        };
        let mut viewer = PaneViewer {
            project_code: &project_code,
            open_files: &open_files,
            no_circuit,
            program: program.as_deref(),
            circuits: &names,
            active_id,
            tabs,
            hidden,
            closing: &mut closing,
            tab_rects: &mut self.circuit_tab_rects,
            #[cfg(test)]
            file_tab_rects: &mut self.file_tab_rects,
            doc,
            canvas,
            properties,
            code,
            debugger: &mut self.debugger,
            live,
            palette_search: &mut self.palette_search,
            netlist,
            dc,
            dc_pending,
            latest,
            overloads,
            readings: &readings,
            running,
            annotations,
            markers: &markers,
            lights: &lights,
            project: self.project.as_ref(),
            recent_projects: &self.settings.recent_projects,
            project_panel: &mut self.project_panel,
            project_command: &mut project_command,
            assistant: &mut self.assistant,
            new_program: &mut new_program,
            ai: &self.settings.ai,
            title: &title,
            open_settings: &mut open_settings,
            my_parts: &mut self.settings.my_parts,
            add_part: &mut add_part,
            calculators: &mut self.calculators,
            quizzes: &mut self.quizzes,
            quiz_progress: &mut self.settings.quiz_progress,
            accent: ctx.global_style().visuals.selection,
        };
        // There is one active circuit, so circuits are not put side by side.
        let splits = if self.dragging_circuit {
            AllowedSplits::None
        } else {
            AllowedSplits::All
        };
        let dock = DockArea::new(&mut self.dock)
            .style(egui_dock::Style::from_egui(ctx.global_style().as_ref()))
            // Each tab has its own close button. One more that closes a whole
            // group at once only invites doing it by accident.
            .show_leaf_close_all_buttons(false)
            // A collapsed group leaves its space behind as a blank area.
            .show_leaf_collapse_buttons(false)
            .allowed_splits(splits);
        // `DockArea::show` paints nothing behind the panels, which leaves
        // black specks at the rounded corners of their rows of tabs.
        let backdrop = egui::Frame::central_panel(&ctx.global_style()).inner_margin(0);
        egui::CentralPanel::default()
            .frame(backdrop)
            .show(ui, |ui| dock.show_inside(ui, &mut viewer));
        if ctx.input(|i| !i.pointer.any_down() && !i.pointer.any_released()) {
            self.dragging_circuit = false;
        }
        self.calculators.open = dock::is_open(&self.dock, Pane::Calculators);
        self.quizzes.open = dock::is_open(&self.dock, Pane::Quizzes);
        // A circuit dragged elsewhere goes back; otherwise the tab the user
        // brought to the front is the active circuit.
        let ids = self.open_ids();
        if dock::sync_documents(&mut self.dock, &ids) {
            self.show_active_tab();
        } else if let Some(index) = dock::front_circuit(&self.dock).and_then(|id| self.index_of(id))
            && index != self.active
        {
            self.switch_to(index);
            ctx.request_repaint();
        }
        if let Some(command) = project_command {
            self.run_project_command(command);
        }
        for action in closing {
            if self.pending.is_none() {
                self.request(action);
            }
        }
        if open_settings {
            self.settings_dialog.open();
        }
        if add_part {
            self.add_part_from_file();
        }
        if let Some((key, program)) = new_program {
            let result = self.make_program(ctx, &program);
            self.assistant.record(key, result);
        }
        // "Edit code" on a microcontroller's source file shows its tab.
        if let Some(name) = self.active_mut().properties.open_code.take() {
            self.active_mut().show_source(&name);
        }
        if let Some(request) = self.active_mut().properties.demo.take() {
            self.use_demo(ctx, request);
        }
        if let Some(name) = self.active_mut().code.take_build_request() {
            self.build_pressed(ctx, &name);
        }
        if let Some((chip, language)) = self.active_mut().properties.new_file.take() {
            self.new_source_for(chip, language);
        }
    }

    /// Give a chip of the active circuit a new source file: ask for its name,
    /// or, while the circuit has no folder yet, keep it in memory under the
    /// first free one until the circuit is saved.
    pub(super) fn new_source_for(
        &mut self,
        chip: dunbrec_core::ComponentId,
        language: SourceLanguage,
    ) {
        let (what, base, text) = match language {
            SourceLanguage::Cpp => (
                project_ui::Create::Sketch,
                "sketch",
                crate::code_ui::STARTER_SKETCH,
            ),
            SourceLanguage::Asm => (
                project_ui::Create::Assembly,
                "main",
                crate::code_ui::STARTER,
            ),
        };
        let circuit = self.active();
        if let Some(path) = circuit.doc.path() {
            let designator = circuit
                .doc
                .schematic()
                .component(chip)
                .map(|c| c.designator.clone())
                .unwrap_or_default();
            let who = format!("{designator} in {}", circuit.name());
            self.name_prompt = Some(project_ui::NamePrompt::source(path, chip, &who, what));
        } else {
            let made = self.active_mut().add_source(chip, base, language, text);
            self.take_new_file(made);
        }
    }

    /// Make a microcontroller its own copy of a demo program. A sketch is
    /// built straight away, so that it can be run.
    pub(super) fn use_demo(&mut self, ctx: &egui::Context, request: DemoRequest) {
        let sketch = request.language == SourceLanguage::Cpp;
        // A sketch cannot run until it is built.
        if sketch {
            self.stop_sim();
        }
        let made = self.active_mut().add_demo(request);
        if let Some(file) = self.take_new_file(made)
            && sketch
        {
            self.build_new_sketch(ctx, &file);
        }
    }

    /// Make the program file the assistant suggested and give it to its chip,
    /// as when a program is made from the chip's properties. Returns a
    /// sentence saying what happened.
    pub(super) fn make_program(
        &mut self,
        ctx: &egui::Context,
        program: &crate::edits::NewProgram,
    ) -> Result<String, String> {
        let (chip, designator) =
            crate::edits::program_chip(self.active().doc.schematic(), program)?;
        let sketch = program.language == SourceLanguage::Cpp;
        // A sketch cannot run until it is built.
        if sketch {
            self.stop_sim();
        }
        let file =
            self.active_mut()
                .add_source(chip, &program.base, program.language, &program.text)?;
        let wanted = program.name();
        let taken = if file.name == wanted {
            String::new()
        } else {
            format!(" ({wanted} was taken)")
        };
        let later = if file.path.is_none() {
            " The file is written when the circuit is saved."
        } else {
            ""
        };
        let said = format!(
            "Made {}{taken} and gave it to {designator}.{later}",
            file.name
        );
        if let Some(file) = self.take_new_file(Ok(file))
            && sketch
        {
            self.build_new_sketch(ctx, &file);
        }
        Ok(said)
    }

    /// Build a sketch just made, for the chip it was given to.
    fn build_new_sketch(&mut self, ctx: &egui::Context, file: &NewFile) {
        let circuit = self.active_mut();
        let chip = crate::code_ui::chip_of(circuit.doc.schematic(), &file.name);
        circuit.code.build_sketch(ctx, &file.name, &file.text, chip);
    }

    /// List a source file just made for the active circuit in the project, or
    /// say why there is none.
    pub(super) fn take_new_file(&mut self, made: Result<NewFile, String>) -> Option<NewFile> {
        let file = match made {
            Ok(file) => file,
            Err(e) => {
                self.message = Some(Message::error("Could not create the file", e));
                return None;
            }
        };
        if let Some(path) = &file.path
            && let Some(circuit) = self.active().doc.path().map(|p| p.to_path_buf())
        {
            self.list_in_project(&circuit, std::slice::from_ref(path));
        }
        Some(file)
    }
}
