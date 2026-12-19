//! Instrument windows (oscilloscope, multimeter) and the "bench" state that
//! connects them to the schematic: which probe is where, and run speed.

// Channels are addressed by number throughout (settings, colors, probes
// and signals are parallel arrays), so index loops read most clearly.

use crate::float::{self, Spec};
use dunbrec_core::{
    ComponentId, Netlist, NodeId, Point, Schematic, build_netlist, units::format_value,
};
use dunbrec_instruments::scope::{CHANNELS, DIVISIONS_X, DIVISIONS_Y, PRE_TRIGGER_DIVISIONS};
use dunbrec_instruments::spectrum::{PEAKS, Peak, Reading};
use dunbrec_instruments::{
    Meter, MeterMode, Scope, ScopeStatus, Spectrum, TriggerEdge, TriggerMode,
};
use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Shape, Stroke, Ui, pos2, vec2};

use crate::canvas::{Marker, NodeMap};
use crate::logic_ui::{LOGIC_CHANNELS, LOGIC_COLOR, LogicAnalyzer};
use crate::plot::{Axis, Series, plot_within};

/// Trace colors, as on a classic four-channel scope.
pub(crate) const CHANNEL_COLORS: [Color32; CHANNELS] = [
    Color32::from_rgb(250, 210, 30),
    Color32::from_rgb(40, 200, 255),
    Color32::from_rgb(255, 90, 200),
    Color32::from_rgb(90, 230, 110),
];
const METER_PLUS: Color32 = Color32::from_rgb(235, 60, 50);
const METER_COM: Color32 = Color32::from_rgb(140, 140, 150);
const SPECTRUM_COLOR: Color32 = Color32::from_rgb(255, 150, 60);

/// 1-2-5 sequence between `from` and `to`.
fn one_two_five(from: f64, to: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let mut decade = 10f64.powf(from.log10().floor());
    while decade <= to * 1.0001 {
        for m in [1.0, 2.0, 5.0] {
            let v = decade * m;
            if v >= from * 0.9999 && v <= to * 1.0001 {
                out.push(v);
            }
        }
        decade *= 10.0;
    }
    out
}

/// Which instrument input the next probe click connects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeSlot {
    Scope(usize),
    MeterPlus,
    MeterCom,
    /// Output node of the Bode plotter.
    BodeOut,
    /// Output node of the DC transfer plot.
    SweepOut,
    /// A logic analyser channel.
    Logic(usize),
    Spectrum,
}

/// What a probe is connected to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeTarget {
    /// A point on a net (voltage).
    Node(Point),
    /// A part (current through it).
    Part(ComponentId),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Speed {
    /// Real time for a circuit with something to watch or work by hand,
    /// while no time-based instrument is open; otherwise about four
    /// screen-widths of the scope per second (see [`Bench::run_speed`]).
    Auto,
    /// Simulated seconds per real second.
    Fixed(f64),
}

impl Speed {
    pub(crate) fn value(self, scope: &Scope) -> f64 {
        match self {
            Speed::Auto => 4.0 * scope.window(),
            Speed::Fixed(s) => s,
        }
    }

    fn label(self) -> String {
        match self {
            Speed::Auto => "Auto".into(),
            Speed::Fixed(1.0) => "Real time (1 s/s)".into(),
            Speed::Fixed(s) => format!("{}/s", format_value(s, "s")),
        }
    }
}

/// Resolved signal sources for the current netlist.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Signals {
    pub scope: [Option<NodeId>; CHANNELS],
    pub meter: MeterSignal,
    pub logic: [Option<NodeId>; LOGIC_CHANNELS],
    pub spectrum: Option<NodeId>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) enum MeterSignal {
    #[default]
    None,
    Voltage(NodeId, NodeId),
    /// Current into the first pin of the element at this netlist index.
    Current(usize),
}

pub(crate) struct Bench {
    pub scope: Scope,
    pub meter: Meter,
    pub scope_probes: [Option<Point>; CHANNELS],
    pub meter_plus: Option<ProbeTarget>,
    /// `None` means the common lead is on ground.
    pub meter_com: Option<Point>,
    pub bode_out: Option<Point>,
    pub sweep_out: Option<Point>,
    pub logic_probes: [Option<Point>; LOGIC_CHANNELS],
    pub logic: LogicAnalyzer,
    pub show_logic: bool,
    pub spectrum_probe: Option<Point>,
    pub spectrum: Spectrum,
    /// The spectrum is drawn in decibels, not volts.
    pub spectrum_decibels: bool,
    pub show_spectrum: bool,
    pub active: ProbeSlot,
    pub show_scope: bool,
    pub show_meter: bool,
    pub speed: Speed,
    /// Bumped whenever a probe moves, so signals are re-resolved.
    pub probe_revision: u64,
}

impl Default for Bench {
    fn default() -> Self {
        let mut scope = Scope::default();
        for (i, ch) in scope.channels.iter_mut().enumerate() {
            ch.enabled = i < 2;
        }
        Self {
            scope,
            meter: Meter::default(),
            scope_probes: [None; CHANNELS],
            meter_plus: None,
            meter_com: None,
            bode_out: None,
            sweep_out: None,
            logic_probes: [None; LOGIC_CHANNELS],
            logic: LogicAnalyzer::default(),
            show_logic: false,
            spectrum_probe: None,
            spectrum: Spectrum::default(),
            spectrum_decibels: true,
            show_spectrum: false,
            active: ProbeSlot::Scope(0),
            show_scope: false,
            show_meter: false,
            speed: Speed::Auto,
            probe_revision: 0,
        }
    }
}

impl Bench {
    /// Largest simulation step for the scope to draw smooth traces, and
    /// for the spectrum analyser's samples while it is open.
    pub(crate) fn max_step(&self) -> f64 {
        let scope = self.scope.window() / 250.0;
        if self.show_spectrum {
            scope.min(self.spectrum.sample_step())
        } else {
            scope
        }
    }

    /// The choice a circuit was saved with.
    pub(crate) fn follow_speed(&mut self, saved: Option<f64>) {
        self.speed = saved.map_or(Speed::Auto, Speed::Fixed);
    }

    /// The choice to save with the circuit: none for "Auto".
    pub(crate) fn speed_to_save(&self) -> Option<f64> {
        match self.speed {
            Speed::Auto => None,
            Speed::Fixed(s) => Some(s),
        }
    }

    /// Simulated seconds per real second to run at.
    ///
    /// On "Auto" a circuit with something `by_eye` (to watch or to work by
    /// hand) runs in real time, as it would on the bench, unless the
    /// oscilloscope or logic analyser is open: their traces need it slow
    /// enough to follow. With only the spectrum analyser open to follow
    /// the signal, it runs a record of the analyser's each second.
    pub(crate) fn run_speed(&self, by_eye: bool) -> f64 {
        let traces = self.show_scope || self.show_logic;
        let watching = traces || self.show_spectrum;
        match self.speed {
            Speed::Auto if self.show_spectrum && !traces => self.spectrum.record(),
            Speed::Auto if by_eye && !watching => 1.0,
            speed => speed.value(&self.scope),
        }
    }

    /// After the circuit was redrawn (`old` is how it was, `new` how it is
    /// now, with the same parts), put each probe that sits on a point back on
    /// the same net: at the first pin on it. A probe whose net has no pin is
    /// taken off. Returns how many were taken off.
    pub(crate) fn follow_redraw(&mut self, old: &Schematic, new: &Schematic) -> usize {
        let old_nets = build_netlist(old);
        let old_map = NodeMap::new(old, &old_nets);
        let mut lost = 0;
        let mut follow = |p: &mut Option<Point>| {
            let Some(at) = *p else { return };
            let moved = old_map.node_at(old, &old_nets, at).and_then(|node| {
                // The first pin on that net, by part and pin number.
                let (id, pin) = old_nets.elements.iter().find_map(|e| {
                    e.nodes
                        .iter()
                        .position(|n| *n == node)
                        .map(|i| (e.component, i))
                })?;
                // The same pin in the new drawing: its net is the same one.
                new.component(id)?
                    .pin_positions()
                    .nth(pin)
                    .map(|(_, at)| at)
            });
            lost += usize::from(moved.is_none());
            *p = moved;
        };
        for p in &mut self.scope_probes {
            follow(p);
        }
        for p in &mut self.logic_probes {
            follow(p);
        }
        for p in [
            &mut self.meter_com,
            &mut self.bode_out,
            &mut self.sweep_out,
            &mut self.spectrum_probe,
        ] {
            follow(p);
        }
        if let Some(ProbeTarget::Node(at)) = self.meter_plus {
            let mut p = Some(at);
            follow(&mut p);
            self.meter_plus = p.map(ProbeTarget::Node);
        }
        self.probe_revision += 1;
        self.clear_readings();
        lost
    }

    pub(crate) fn clear_readings(&mut self) {
        self.scope.clear();
        self.meter.clear();
        self.logic.clear();
        self.spectrum.clear();
    }

    /// True if the probe being connected takes a part, not a point.
    pub(crate) fn wants_part(&self) -> bool {
        self.active == ProbeSlot::MeterPlus && self.meter.mode.measures_current()
    }

    /// Connect the active probe to what was clicked. Returns a message if
    /// the click did not land on something usable.
    pub(crate) fn connect(
        &mut self,
        at: Point,
        part: Option<ComponentId>,
        on_net: bool,
    ) -> Result<(), String> {
        match self.active {
            ProbeSlot::Scope(ch) => {
                if !on_net {
                    return Err("Click on a wire or pin to probe a voltage.".into());
                }
                self.scope_probes[ch] = Some(at);
                self.scope.channels[ch].enabled = true;
            }
            ProbeSlot::MeterPlus if self.meter.mode.measures_current() => {
                let Some(id) = part else {
                    return Err(
                        "In current mode, click on a part to measure the current through it."
                            .into(),
                    );
                };
                self.meter_plus = Some(ProbeTarget::Part(id));
            }
            ProbeSlot::MeterPlus => {
                if !on_net {
                    return Err("Click on a wire or pin to measure its voltage.".into());
                }
                self.meter_plus = Some(ProbeTarget::Node(at));
            }
            ProbeSlot::MeterCom => {
                if !on_net {
                    return Err("Click on a wire or pin for the meter's common lead.".into());
                }
                self.meter_com = Some(at);
            }
            ProbeSlot::Logic(ch) => {
                if !on_net {
                    return Err("Click on a wire or pin for the logic analyser channel.".into());
                }
                self.logic_probes[ch] = Some(at);
            }
            ProbeSlot::Spectrum => {
                if !on_net {
                    return Err("Click on a wire or pin for the spectrum analyser.".into());
                }
                self.spectrum_probe = Some(at);
            }
            ProbeSlot::BodeOut | ProbeSlot::SweepOut => {
                if !on_net {
                    return Err("Click on a wire or pin for the output to plot.".into());
                }
                if self.active == ProbeSlot::BodeOut {
                    self.bode_out = Some(at);
                } else {
                    self.sweep_out = Some(at);
                }
                self.probe_revision += 1;
                return Ok(());
            }
        }
        self.probe_revision += 1;
        self.clear_readings();
        Ok(())
    }

    /// Resolve probe positions to nodes and elements of `netlist`.
    pub(crate) fn resolve(&self, s: &Schematic, netlist: &Netlist, map: &NodeMap) -> Signals {
        let node = |p: &Option<Point>| p.and_then(|p| map.node_at(s, netlist, p));
        let scope = [0, 1, 2, 3].map(|ch| node(&self.scope_probes[ch]));
        let meter = match (self.meter.mode.measures_current(), self.meter_plus) {
            (true, Some(ProbeTarget::Part(id))) => netlist
                .elements
                .iter()
                .position(|e| e.component == id)
                .map_or(MeterSignal::None, MeterSignal::Current),
            (false, Some(ProbeTarget::Node(p))) => match map.node_at(s, netlist, p) {
                Some(plus) => {
                    let com = node(&self.meter_com).unwrap_or(NodeId::GROUND);
                    MeterSignal::Voltage(plus, com)
                }
                None => MeterSignal::None,
            },
            _ => MeterSignal::None,
        };
        let logic = std::array::from_fn(|ch| node(&self.logic_probes[ch]));
        Signals {
            scope,
            meter,
            logic,
            spectrum: node(&self.spectrum_probe),
        }
    }

    /// Flags showing where the probes are, for the canvas.
    pub(crate) fn markers(&self, s: &Schematic) -> Vec<Marker> {
        let mut out = Vec::new();
        for (ch, p) in self.scope_probes.iter().enumerate() {
            if let Some(at) = p {
                out.push(Marker {
                    at: *at,
                    text: format!("CH{}", ch + 1),
                    color: CHANNEL_COLORS[ch],
                });
            }
        }
        match self.meter_plus {
            Some(ProbeTarget::Node(at)) => out.push(Marker {
                at,
                text: "DMM +".into(),
                color: METER_PLUS,
            }),
            Some(ProbeTarget::Part(id)) => {
                if let Some(c) = s.component(id) {
                    out.push(Marker {
                        at: c.position,
                        text: "DMM A".into(),
                        color: METER_PLUS,
                    });
                }
            }
            None => {}
        }
        if let Some(at) = self.meter_com {
            out.push(Marker {
                at,
                text: "COM".into(),
                color: METER_COM,
            });
        }
        for (ch, p) in self.logic_probes.iter().enumerate() {
            if let Some(at) = p {
                out.push(Marker {
                    at: *at,
                    text: format!("D{ch}"),
                    color: LOGIC_COLOR,
                });
            }
        }
        if let Some(at) = self.spectrum_probe {
            out.push(Marker {
                at,
                text: "SPECTRUM".into(),
                color: SPECTRUM_COLOR,
            });
        }
        for (p, text) in [(self.bode_out, "BODE"), (self.sweep_out, "SWEEP")] {
            if let Some(at) = p {
                out.push(Marker {
                    at,
                    text: text.into(),
                    color: Color32::from_rgb(180, 140, 255),
                });
            }
        }
        out
    }

    pub(crate) fn describe(
        &self,
        target: Option<ProbeTarget>,
        s: &Schematic,
        netlist: &Netlist,
        map: &NodeMap,
    ) -> String {
        match target {
            None => "not connected".into(),
            Some(ProbeTarget::Node(p)) => match map.node_at(s, netlist, p) {
                Some(n) if n.is_ground() => "ground".into(),
                Some(n) => netlist.nodes[n.0].name.clone(),
                None => "(nothing here any more)".into(),
            },
            Some(ProbeTarget::Part(id)) => s.component(id).map_or("(part removed)".into(), |c| {
                format!("through {}", c.designator)
            }),
        }
    }

    pub(crate) fn probe_button(
        &mut self,
        ui: &mut Ui,
        slot: ProbeSlot,
        probe_tool_active: bool,
    ) -> bool {
        let selected = self.active == slot && probe_tool_active;
        let clicked = ui
            .selectable_label(selected, "🔌 Probe")
            .on_hover_text("Then click on the schematic to connect this input")
            .clicked();
        if clicked {
            self.active = slot;
        }
        clicked
    }

    // ------------------------------------------------- oscilloscope ---

    /// The oscilloscope as a floating window. Returns true if a probe
    /// button was clicked.
    pub(crate) fn scope_window(
        &mut self,
        ctx: &egui::Context,
        s: &Schematic,
        netlist: &Netlist,
        map: &NodeMap,
        probe_tool_active: bool,
    ) -> bool {
        let mut result = false;
        let mut open = self.show_scope;
        let spec = Spec {
            title: float::OSCILLOSCOPE,
            size: [520.0, 520.0],
            resizable: true,
            // Top right, over the properties panel, leaving the schematic clear.
            pos: Some(ctx.content_rect().right_top() + vec2(-540.0, 90.0)),
        };
        float::window(ctx, spec, &mut open, |ui| {
            result = self.scope_ui(ui, s, netlist, map, probe_tool_active);
        });
        self.show_scope = open;
        result
    }

    /// Returns true if a probe button was clicked.
    pub(crate) fn scope_ui(
        &mut self,
        ui: &mut Ui,
        s: &Schematic,
        netlist: &Netlist,
        map: &NodeMap,
        probe_tool_active: bool,
    ) -> bool {
        let mut probe_clicked = false;
        {
            {
                let width = ui.available_width().max(300.0);
                let height = (width * 0.6).clamp(180.0, 420.0);
                let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                draw_screen(ui, rect, &self.scope);

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Time/div");
                    egui::ComboBox::from_id_salt("tdiv")
                        .selected_text(format_value(self.scope.time_per_div, "s"))
                        .show_ui(ui, |ui| {
                            for v in one_two_five(1e-6, 1.0) {
                                ui.selectable_value(
                                    &mut self.scope.time_per_div,
                                    v,
                                    format_value(v, "s"),
                                );
                            }
                        });
                    ui.separator();
                    ui.label("Trigger");
                    for (mode, name) in [
                        (TriggerMode::Auto, "Auto"),
                        (TriggerMode::Normal, "Normal"),
                        (TriggerMode::Single, "Single"),
                    ] {
                        let current = self.scope.trigger.mode;
                        if ui.selectable_label(current == mode, name).clicked() && current != mode {
                            self.scope.trigger.mode = mode;
                            if mode == TriggerMode::Single {
                                self.scope.arm();
                            }
                        }
                    }
                    if self.scope.trigger.mode == TriggerMode::Single && ui.button("Arm").clicked()
                    {
                        self.scope.arm();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let t = &mut self.scope.trigger;
                    ui.label("Source");
                    egui::ComboBox::from_id_salt("tsrc")
                        .selected_text(format!("CH{}", t.source + 1))
                        .show_ui(ui, |ui| {
                            for ch in 0..CHANNELS {
                                ui.selectable_value(&mut t.source, ch, format!("CH{}", ch + 1));
                            }
                        });
                    if ui
                        .selectable_label(t.edge == TriggerEdge::Rising, "↗ Rising")
                        .clicked()
                    {
                        t.edge = TriggerEdge::Rising;
                    }
                    if ui
                        .selectable_label(t.edge == TriggerEdge::Falling, "↘ Falling")
                        .clicked()
                    {
                        t.edge = TriggerEdge::Falling;
                    }
                    ui.label("Level");
                    let step = self.scope.channels[t.source].volts_per_div * 0.05;
                    ui.add(
                        egui::DragValue::new(&mut t.level)
                            .speed(step)
                            .suffix(" V")
                            .max_decimals(4),
                    );
                });

                ui.add_space(4.0);
                let sweep = self.scope.sweep().cloned();
                egui::Grid::new("channels")
                    .num_columns(6)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        // The number picks from several lists at once.
                        #[allow(clippy::needless_range_loop)]
                        for ch in 0..CHANNELS {
                            let color = CHANNEL_COLORS[ch];
                            ui.label(RichText::new(format!("CH{}", ch + 1)).color(color).strong());
                            if self.probe_button(ui, ProbeSlot::Scope(ch), probe_tool_active) {
                                probe_clicked = true;
                            }
                            let target = self.scope_probes[ch].map(ProbeTarget::Node);
                            ui.label(self.describe(target, s, netlist, map));
                            let c = &mut self.scope.channels[ch];
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut c.enabled, "On");
                                ui.checkbox(&mut c.ac, "AC").on_hover_text(
                                    "AC coupling: hide the DC level to see a small signal riding on it",
                                );
                            });
                            egui::ComboBox::from_id_salt(("vdiv", ch))
                                .width(80.0)
                                .selected_text(format!(
                                    "{}/div",
                                    format_value(c.volts_per_div, "V")
                                ))
                                .show_ui(ui, |ui| {
                                    for v in one_two_five(1e-3, 50.0) {
                                        ui.selectable_value(
                                            &mut c.volts_per_div,
                                            v,
                                            format!("{}/div", format_value(v, "V")),
                                        );
                                    }
                                });
                            ui.add(
                                egui::DragValue::new(&mut c.offset_div)
                                    .speed(0.05)
                                    .range(-DIVISIONS_Y..=DIVISIONS_Y)
                                    .prefix("pos ")
                                    .suffix(" div")
                                    .max_decimals(2),
                            );
                            ui.end_row();
                        }
                    });
                ui.add_space(4.0);
                // Below the controls, one line for each channel that is on,
                // there whether or not there is anything to measure yet: the
                // window must not change size as the readings come and go.
                // The number picks from several lists at once.
                #[allow(clippy::needless_range_loop)]
                for ch in 0..CHANNELS {
                    if !self.scope.channels[ch].enabled {
                        continue;
                    }
                    let stats = sweep.as_ref().and_then(|w| w.stats(ch));
                    let frequency = sweep.as_ref().and_then(|w| w.frequency(ch));
                    ui.horizontal(|ui| {
                        // Fixed-width, so the columns line up. (`small()`
                        // would swap the font for a proportional one.)
                        let font = FontId::monospace(12.0);
                        let name = RichText::new(format!("CH{}", ch + 1)).font(font.clone());
                        ui.label(name.color(CHANNEL_COLORS[ch]));
                        let line = measurement_line(
                            stats.map(|st| [st.peak_to_peak(), st.mean, st.rms]),
                            frequency,
                        );
                        ui.label(RichText::new(line).font(font));
                    });
                }
            }
        }
        probe_clicked
    }

    // -------------------------------------------- spectrum analyser ---

    /// The spectrum analyser as a floating window. Returns true if a probe
    /// button was clicked.
    pub(crate) fn spectrum_window(
        &mut self,
        ctx: &egui::Context,
        s: &Schematic,
        netlist: &Netlist,
        map: &NodeMap,
        probe_tool_active: bool,
    ) -> bool {
        let mut probe_clicked = false;
        let mut open = self.show_spectrum;
        let spec = Spec {
            title: float::SPECTRUM_ANALYSER,
            size: [560.0, 560.0],
            resizable: true,
            // On the right, clear of the schematic, and below where the
            // oscilloscope starts so that both title bars show.
            pos: Some(ctx.content_rect().right_top() + vec2(-580.0, 130.0)),
        };
        float::window(ctx, spec, &mut open, |ui| {
            probe_clicked = self.spectrum_ui(ui, s, netlist, map, probe_tool_active);
        });
        self.show_spectrum = open;
        probe_clicked
    }

    /// Returns true if a probe button was clicked.
    fn spectrum_ui(
        &mut self,
        ui: &mut Ui,
        s: &Schematic,
        netlist: &Netlist,
        map: &NodeMap,
        probe_tool_active: bool,
    ) -> bool {
        let mut probe_clicked = false;
        ui.horizontal(|ui| {
            if self.probe_button(ui, ProbeSlot::Spectrum, probe_tool_active) {
                probe_clicked = true;
            }
            let target = self.spectrum_probe.map(ProbeTarget::Node);
            ui.label(self.describe(target, s, netlist, map));
        });
        ui.horizontal(|ui| {
            ui.label("Up to");
            let mut span = self.spectrum.span();
            egui::ComboBox::from_id_salt("span")
                .selected_text(format_value(span, "Hz"))
                .show_ui(ui, |ui| {
                    for v in one_two_five(10.0, 1e6) {
                        ui.selectable_value(&mut span, v, format_value(v, "Hz"));
                    }
                });
            self.spectrum.set_span(span);
            ui.separator();
            ui.selectable_value(&mut self.spectrum_decibels, true, "Decibels");
            ui.selectable_value(&mut self.spectrum_decibels, false, "Volts");
        });
        let reading = self.spectrum.reading();
        draw_spectrum(ui, reading, self.spectrum.span(), self.spectrum_decibels);

        // As many lines whatever there is to say, so that the window keeps
        // its size.
        let font = FontId::monospace(12.0);
        let line = |ui: &mut Ui, text: String| {
            ui.label(RichText::new(text).font(font.clone()));
        };
        let status = if self.spectrum_probe.is_none() {
            "Connect the probe, then press Run.".into()
        } else if reading.is_none() {
            format!(
                "Gathering {:.0} % of {} of signal",
                100.0 * self.spectrum.gathered(),
                format_value(self.spectrum.record(), "s")
            )
        } else {
            format!(
                "From {} of signal, in steps of {}",
                format_value(self.spectrum.record(), "s"),
                format_value(self.spectrum.spacing(), "Hz")
            )
        };
        line(ui, status);
        let dc = reading.map_or("—".into(), |r| {
            // Less than a nanovolt is the arithmetic, not the circuit.
            let dc = if r.dc.abs() < 1e-9 { 0.0 } else { r.dc };
            format_value(dc, "V")
        });
        line(ui, format!("Steady (DC) part  {dc}"));
        ui.add_space(4.0);
        line(ui, "Largest peaks (volts to the crest)".into());
        for i in 0..PEAKS {
            let peak = reading.and_then(|r| r.peaks.get(i));
            line(ui, peak_line(peak));
        }
        probe_clicked
    }

    // ----------------------------------------------------- multimeter ---

    /// The multimeter as a floating window. Returns true if a probe button
    /// was clicked.
    pub(crate) fn meter_window(
        &mut self,
        ctx: &egui::Context,
        s: &Schematic,
        netlist: &Netlist,
        map: &NodeMap,
        probe_tool_active: bool,
        running: bool,
    ) -> bool {
        let mut probe_clicked = false;
        let mut open = self.show_meter;
        let spec = Spec {
            title: float::MULTIMETER,
            size: [300.0, 220.0],
            resizable: false,
            pos: Some(ctx.content_rect().left_bottom() + vec2(150.0, -440.0)),
        };
        float::window(ctx, spec, &mut open, |ui| {
            probe_clicked = self.meter_ui(ui, s, netlist, map, probe_tool_active, running);
        });
        self.show_meter = open;
        probe_clicked
    }

    /// Returns true if a probe button was clicked.
    pub(crate) fn meter_ui(
        &mut self,
        ui: &mut Ui,
        s: &Schematic,
        netlist: &Netlist,
        map: &NodeMap,
        probe_tool_active: bool,
        running: bool,
    ) -> bool {
        let mut probe_clicked = false;
        {
            {
                let reading = match (running, self.meter.reading()) {
                    (true, Some(v)) => format_value(v, self.meter.mode.unit()),
                    _ => "– – – –".into(),
                };
                egui::Frame::new()
                    .fill(Color32::from_rgb(20, 30, 25))
                    .corner_radius(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_min_width(260.0);
                        ui.label(
                            RichText::new(reading)
                                .monospace()
                                .size(34.0)
                                .color(Color32::from_rgb(140, 255, 170)),
                        );
                        ui.label(
                            RichText::new(self.meter.mode.label())
                                .monospace()
                                .color(Color32::from_rgb(90, 170, 110)),
                        );
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let before = self.meter.mode;
                    for mode in [
                        MeterMode::DcVolts,
                        MeterMode::AcVolts,
                        MeterMode::DcAmps,
                        MeterMode::AcAmps,
                    ] {
                        ui.selectable_value(&mut self.meter.mode, mode, mode.label());
                    }
                    if self.meter.mode.measures_current() != before.measures_current() {
                        // Voltage and current need different connections.
                        self.meter_plus = None;
                        self.probe_revision += 1;
                    }
                    if self.meter.mode != before {
                        self.meter.clear();
                    }
                });
                ui.add_space(4.0);
                egui::Grid::new("meter_probes")
                    .num_columns(3)
                    .show(ui, |ui| {
                        ui.label(RichText::new("+").color(METER_PLUS).strong());
                        if self.probe_button(ui, ProbeSlot::MeterPlus, probe_tool_active) {
                            probe_clicked = true;
                        }
                        ui.label(self.describe(self.meter_plus, s, netlist, map));
                        ui.end_row();
                        if !self.meter.mode.measures_current() {
                            ui.label(RichText::new("COM").color(METER_COM).strong());
                            if self.probe_button(ui, ProbeSlot::MeterCom, probe_tool_active) {
                                probe_clicked = true;
                            }
                            match self.meter_com {
                                None => {
                                    ui.label("ground");
                                }
                                Some(p) => {
                                    ui.horizontal(|ui| {
                                        ui.label(self.describe(
                                            Some(ProbeTarget::Node(p)),
                                            s,
                                            netlist,
                                            map,
                                        ));
                                        if ui.small_button("⏚ to ground").clicked() {
                                            self.meter_com = None;
                                            self.probe_revision += 1;
                                            self.meter.clear();
                                        }
                                    });
                                }
                            }
                            ui.end_row();
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label("Integration time");
                    egui::ComboBox::from_id_salt("meter_window")
                        .selected_text(format_value(self.meter.window, "s"))
                        .show_ui(ui, |ui| {
                            for w in [1e-3, 10e-3, 20e-3, 100e-3, 1.0] {
                                ui.selectable_value(
                                    &mut self.meter.window,
                                    w,
                                    format_value(w, "s"),
                                );
                            }
                        });
                });
                if !running {
                    ui.label(RichText::new("Press ▶ Run to measure.").weak());
                }
            }
        }
        probe_clicked
    }

    /// Returns true if a probe button was clicked.
    pub(crate) fn logic_ui(
        &mut self,
        ui: &mut Ui,
        s: &Schematic,
        netlist: &Netlist,
        map: &NodeMap,
        probe_tool_active: bool,
    ) -> bool {
        let mut probe_clicked = false;
        {
            {
                let names: [String; LOGIC_CHANNELS] =
                    std::array::from_fn(|ch| match self.logic_probes[ch] {
                        Some(p) => self.describe(Some(ProbeTarget::Node(p)), s, netlist, map),
                        None => String::new(),
                    });
                self.logic.draw(ui, &names);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Time/div");
                    egui::ComboBox::from_id_salt("la_tdiv")
                        .selected_text(format_value(self.logic.time_per_div, "s"))
                        .show_ui(ui, |ui| {
                            for v in one_two_five(1e-9, 1.0) {
                                ui.selectable_value(
                                    &mut self.logic.time_per_div,
                                    v,
                                    format_value(v, "s"),
                                );
                            }
                        });
                });
                ui.horizontal_wrapped(|ui| {
                    for ch in 0..LOGIC_CHANNELS {
                        ui.label(format!("D{ch}"));
                        if self.probe_button(ui, ProbeSlot::Logic(ch), probe_tool_active) {
                            probe_clicked = true;
                        }
                    }
                });
            }
        }
        probe_clicked
    }

    /// The logic analyser as a floating window. Returns true if a probe
    /// button was clicked.
    pub(crate) fn logic_window(
        &mut self,
        ctx: &egui::Context,
        s: &Schematic,
        netlist: &Netlist,
        map: &NodeMap,
        probe_tool_active: bool,
    ) -> bool {
        let mut probe_clicked = false;
        let mut open = self.show_logic;
        let spec = Spec {
            title: float::LOGIC_ANALYSER,
            size: [560.0, 420.0],
            resizable: true,
            pos: Some(ctx.content_rect().right_top() + vec2(-530.0, 250.0)),
        };
        float::window(ctx, spec, &mut open, |ui| {
            probe_clicked = self.logic_ui(ui, s, netlist, map, probe_tool_active);
        });
        self.show_logic = open;
        probe_clicked
    }

    pub(crate) fn speed_combo(&mut self, ui: &mut Ui) -> bool {
        let before = self.speed;
        egui::ComboBox::from_id_salt("speed")
            .selected_text(self.speed.label())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.speed, Speed::Auto, Speed::Auto.label())
                    .on_hover_text(
                        "Real time for a circuit with lights, displays, relays, switches or \
                         a microcontroller, while the oscilloscope and logic analyser are \
                         closed. Otherwise about four oscilloscope screens per second.",
                    );
                for s in [1e-6, 1e-5, 1e-4, 1e-3, 1e-2, 0.1, 1.0] {
                    let sp = Speed::Fixed(s);
                    ui.selectable_value(&mut self.speed, sp, sp.label());
                }
            });
        self.speed != before
    }
}

/// The readings of one channel, in columns of a fixed width so that the line
/// is as long whatever the numbers are.
fn measurement_line(volts: Option<[f64; 3]>, frequency: Option<f64>) -> String {
    let show = |v: Option<f64>, unit| v.map_or("—".into(), |v| format_value(v, unit));
    let [pp, mean, rms] = [0, 1, 2].map(|i| show(volts.map(|v| v[i]), "V"));
    let freq = show(frequency, "Hz");
    format!("Vpp {pp:<9}  Avg {mean:<9}  RMS {rms:<9}  Freq {freq:<9}")
}

/// 0 dB is a wave of 1 V to the crest.
fn decibels(volts: f64) -> f64 {
    20.0 * volts.max(1e-12).log10()
}

/// One listed peak, in columns of a fixed width.
fn peak_line(peak: Option<&Peak>) -> String {
    let Some(p) = peak else {
        return "  —".into();
    };
    format!(
        "  {:<10}  {:<9}  {:>6.1} dB",
        format_value(p.frequency, "Hz"),
        format_value(p.amplitude, "V"),
        decibels(p.amplitude)
    )
}

/// How far the decibel scale goes below its top.
const DECIBEL_RANGE: f64 = 100.0;

/// The top and bottom of the spectrum plot: round figures, so that the
/// scale holds still while the readings wander.
fn spectrum_scale(largest: f64, in_decibels: bool) -> (f64, f64) {
    if in_decibels {
        let top = (decibels(largest.max(1e-6)) / 20.0 + 0.05).ceil() * 20.0;
        (top - DECIBEL_RANGE, top)
    } else {
        let largest = largest.max(1e-6) * 1.05;
        let decade = 10f64.powf(largest.log10().floor());
        let top = [1.0, 2.0, 5.0, 10.0]
            .iter()
            .map(|m| m * decade)
            .find(|&t| t >= largest)
            .unwrap_or(10.0 * decade);
        (0.0, top)
    }
}

fn draw_spectrum(ui: &mut Ui, reading: Option<&Reading>, span: f64, in_decibels: bool) {
    let largest = reading.map_or(1.0, |r| r.lines.iter().copied().fold(0.0, f64::max));
    let (bottom, top) = spectrum_scale(largest, in_decibels);
    let points = reading.map_or_else(Vec::new, |r| {
        r.lines
            .iter()
            .enumerate()
            .map(|(k, &v)| {
                let y = if in_decibels {
                    decibels(v).max(bottom)
                } else {
                    v
                };
                (k as f64 * r.spacing, y)
            })
            .collect()
    });
    let x = Axis {
        label: "Frequency",
        unit: "Hz",
        log: false,
    };
    let y = Axis {
        label: if in_decibels { "dB" } else { "Volts" },
        unit: if in_decibels { "" } else { "V" },
        log: false,
    };
    let series = [Series {
        label: String::new(),
        color: SPECTRUM_COLOR,
        points,
    }];
    plot_within(ui, 280.0, &x, &y, &series, (0.0, span), (bottom, top));
}

/// A trace with many more points than the screen has columns, reduced to the
/// highest and lowest in each, in the order they came: it looks the same and is
/// quick to draw.
fn thinned(points: Vec<egui::Pos2>) -> Vec<egui::Pos2> {
    /// More than this are thinned.
    const MOST: usize = 4_000;
    if points.len() <= MOST {
        return points;
    }
    let mut thin = Vec::with_capacity(MOST);
    // Two columns to a point of width, as sharp screens have.
    for column in points.chunk_by(|a, b| (a.x * 2.0).floor() == (b.x * 2.0).floor()) {
        let by_height = |a: &&egui::Pos2, b: &&egui::Pos2| a.y.total_cmp(&b.y);
        let (Some(&top), Some(&bottom)) = (
            column.iter().min_by(by_height),
            column.iter().max_by(by_height),
        ) else {
            continue;
        };
        let (first, last) = if top.x <= bottom.x {
            (top, bottom)
        } else {
            (bottom, top)
        };
        thin.push(first);
        if last != first {
            thin.push(last);
        }
    }
    thin
}

fn draw_screen(ui: &Ui, rect: Rect, scope: &Scope) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(8, 14, 12));
    let grid = Color32::from_rgb(45, 70, 60);
    let axis = Color32::from_rgb(80, 115, 100);
    let dx = rect.width() / DIVISIONS_X as f32;
    let dy = rect.height() / DIVISIONS_Y as f32;
    for i in 0..=DIVISIONS_X as i32 {
        let x = rect.left() + i as f32 * dx;
        let color = if i == DIVISIONS_X as i32 / 2 {
            axis
        } else {
            grid
        };
        painter.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0_f32, color),
        );
    }
    for j in 0..=DIVISIONS_Y as i32 {
        let y = rect.top() + j as f32 * dy;
        let color = if j == DIVISIONS_Y as i32 / 2 {
            axis
        } else {
            grid
        };
        painter.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0_f32, color),
        );
    }
    // Minor ticks on the centre lines.
    let cx = rect.center().x;
    let cy = rect.center().y;
    for k in 0..(DIVISIONS_X as i32 * 5) {
        let x = rect.left() + k as f32 * dx / 5.0;
        painter.line_segment(
            [pos2(x, cy - 3.0), pos2(x, cy + 3.0)],
            Stroke::new(1.0_f32, axis),
        );
    }
    for k in 0..(DIVISIONS_Y as i32 * 5) {
        let y = rect.top() + k as f32 * dy / 5.0;
        painter.line_segment(
            [pos2(cx - 3.0, y), pos2(cx + 3.0, y)],
            Stroke::new(1.0_f32, axis),
        );
    }

    let window = scope.window();
    let shift: [f64; CHANNELS] = [0, 1, 2, 3].map(|ch| scope.display_offset(ch));
    let y_of = |ch: usize, v: f64| {
        let c = &scope.channels[ch];
        let divs = (v - shift[ch]) / c.volts_per_div + c.offset_div;
        cy - (divs as f32) * dy
    };

    if let Some(sweep) = scope.sweep() {
        // The number picks from several lists at once.
        #[allow(clippy::needless_range_loop)]
        for ch in 0..CHANNELS {
            if !scope.channels[ch].enabled {
                continue;
            }
            let points: Vec<_> = sweep
                .channel(ch)
                .into_iter()
                .map(|(t, v)| {
                    let x = rect.left() + ((t - sweep.start) / window) as f32 * rect.width();
                    pos2(x, y_of(ch, v).clamp(rect.top() - 2.0, rect.bottom() + 2.0))
                })
                .collect();
            let points = thinned(points);
            if points.len() >= 2 {
                painter.add(Shape::line(
                    points,
                    Stroke::new(1.6_f32, CHANNEL_COLORS[ch]),
                ));
            }
        }
    }

    // Trigger position (top) and level (right edge).
    let tx = rect.left() + dx * PRE_TRIGGER_DIVISIONS as f32;
    let trig_color = CHANNEL_COLORS[scope.trigger.source];
    painter.add(Shape::convex_polygon(
        vec![
            pos2(tx - 5.0, rect.top()),
            pos2(tx + 5.0, rect.top()),
            pos2(tx, rect.top() + 7.0),
        ],
        trig_color,
        Stroke::NONE,
    ));
    let ly = y_of(scope.trigger.source, scope.trigger_level_absolute());
    if ly >= rect.top() && ly <= rect.bottom() {
        painter.add(Shape::convex_polygon(
            vec![
                pos2(rect.right(), ly - 5.0),
                pos2(rect.right(), ly + 5.0),
                pos2(rect.right() - 7.0, ly),
            ],
            trig_color,
            Stroke::NONE,
        ));
    }
    // Ground markers on the left edge.
    // The number picks from several lists at once.
    #[allow(clippy::needless_range_loop)]
    for ch in 0..CHANNELS {
        if scope.channels[ch].enabled {
            let gy = y_of(ch, 0.0);
            if gy >= rect.top() && gy <= rect.bottom() {
                painter.text(
                    pos2(rect.left() + 2.0, gy),
                    Align2::LEFT_CENTER,
                    format!("{}▸", ch + 1),
                    FontId::monospace(10.0),
                    CHANNEL_COLORS[ch],
                );
            }
        }
    }

    let (status, color) = match scope.status() {
        ScopeStatus::Triggered => ("Trig'd", Color32::from_rgb(90, 230, 110)),
        ScopeStatus::Auto => ("Auto", Color32::from_rgb(250, 210, 30)),
        ScopeStatus::Waiting => ("Wait", Color32::from_rgb(255, 140, 60)),
        ScopeStatus::Stopped => ("Stop", Color32::from_rgb(255, 80, 80)),
    };
    painter.text(
        rect.left_top() + vec2(18.0, 6.0),
        Align2::LEFT_TOP,
        status,
        FontId::monospace(12.0),
        color,
    );
    painter.text(
        rect.right_top() + vec2(-8.0, 6.0),
        Align2::RIGHT_TOP,
        format!("{}/div", format_value(scope.time_per_div, "s")),
        FontId::monospace(12.0),
        Color32::from_rgb(200, 220, 210),
    );
    let mut label_x = rect.left() + 8.0;
    // The number picks from several lists at once.
    #[allow(clippy::needless_range_loop)]
    for ch in 0..CHANNELS {
        if scope.channels[ch].enabled {
            let r = painter.text(
                pos2(label_x, rect.bottom() - 6.0),
                Align2::LEFT_BOTTOM,
                format!(
                    "CH{} {}/div",
                    ch + 1,
                    format_value(scope.channels[ch].volts_per_div, "V")
                ),
                FontId::monospace(11.0),
                CHANNEL_COLORS[ch],
            );
            label_x = r.right() + 14.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RunWithContext as _;

    #[test]
    fn a_crowded_trace_keeps_its_height_with_few_points() {
        let points: Vec<_> = (0..100_000)
            .map(|n| pos2(n as f32 * 0.005, (n as f32 * 0.7).sin() * 50.0))
            .collect();
        let thin = thinned(points.clone());
        assert!(thin.len() <= 2_100, "{}", thin.len());
        assert!(thin.windows(2).all(|w| w[0].x <= w[1].x));
        let height = |p: &[egui::Pos2]| {
            p.iter()
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)))
        };
        assert_eq!(height(&thin), height(&points));
        // A sparse one is left as it is.
        assert_eq!(thinned(points[..100].to_vec()), points[..100]);
    }

    #[test]
    fn the_measurements_take_the_same_room_whatever_they_read() {
        let long = |v, f| measurement_line(v, f).chars().count();
        let none = long(None, None);
        for v in [0.0, 5.0, -4.5, 0.012_34, -123.4e-6, 99.99, 1.5e3] {
            for f in [0.5, 60.0, 999.9, 12.34e3, 100e6] {
                assert_eq!(long(Some([v; 3]), Some(f)), none, "{v} {f}");
            }
        }
    }

    #[test]
    fn the_scope_window_keeps_its_size_whatever_it_reads() {
        let s = crate::examples::voltage_divider();
        let netlist = dunbrec_core::build_netlist(&s);
        let map = NodeMap::new(&s, &netlist);
        let ctx = egui::Context::default();
        let mut bench = Bench {
            show_scope: true,
            ..Default::default()
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                pos2(0.0, 0.0),
                vec2(1400.0, 900.0),
            )),
            ..Default::default()
        };
        let mut sizes = Vec::new();
        for tdiv in one_two_five(1e-3, 1.0) {
            bench.scope.clear();
            bench.scope.time_per_div = tdiv;
            let (dt, mut t) = (bench.max_step(), 0.0);
            for _ in 0..60 {
                // A square wave with a ramp on it, so every reading varies.
                let end = t + bench.scope.window() / 15.0;
                while t < end {
                    let v = if (t * 0.7) % 1.0 < 0.5 {
                        6.0
                    } else {
                        3.0 + (t * 3.0) % 1.0
                    };
                    bench.scope.push(t, [v, -v / 1000.0, f64::NAN, f64::NAN]);
                    t += dt;
                }
                bench.scope.update();
                let _ = ctx.run(input.clone(), |ctx| {
                    bench.scope_window(ctx, &s, &netlist, &map, false);
                });
                let id = egui::Id::new(crate::float::OSCILLOSCOPE);
                sizes.extend(ctx.memory(|m| m.area_rect(id)).map(|r| r.size().round()));
            }
        }
        // The first frames are egui finding the size.
        let settled = &sizes[10..];
        assert!(
            settled.iter().all(|&size| size == settled[0]),
            "{:?}",
            settled.iter().fold(Vec::new(), |mut seen, size| {
                if !seen.contains(size) {
                    seen.push(*size);
                }
                seen
            })
        );
    }

    #[test]
    fn the_spectrum_scale_is_in_round_figures() {
        assert_eq!(spectrum_scale(1.27, true), (-80.0, 20.0));
        assert_eq!(spectrum_scale(0.5, true), (-100.0, 0.0));
        assert_eq!(spectrum_scale(1.27, false), (0.0, 2.0));
        assert_eq!(spectrum_scale(0.3, false), (0.0, 0.5));
    }

    #[test]
    fn the_spectrum_analyser_sets_the_step_and_the_speed_while_open() {
        let mut bench = Bench::default();
        let (step, speed) = (bench.max_step(), bench.run_speed(false));
        bench.show_spectrum = true;
        bench.spectrum.set_span(100e3);
        assert!(bench.max_step() < step);
        // A record a second.
        assert_eq!(bench.run_speed(false), bench.spectrum.record());
        assert_eq!(bench.run_speed(true), bench.spectrum.record());
        // The oscilloscope's traces come first.
        bench.show_scope = true;
        assert_eq!(bench.run_speed(false), speed);
        bench.show_scope = false;
        bench.show_spectrum = false;
        assert_eq!((bench.max_step(), bench.run_speed(false)), (step, speed));
    }

    #[test]
    fn the_spectrum_window_keeps_its_size_as_it_reads() {
        let s = crate::examples::voltage_divider();
        let netlist = dunbrec_core::build_netlist(&s);
        let map = NodeMap::new(&s, &netlist);
        let ctx = egui::Context::default();
        let mut bench = Bench {
            show_spectrum: true,
            spectrum_probe: Some(s.labels[0].position),
            ..Default::default()
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                pos2(0.0, 0.0),
                vec2(1400.0, 900.0),
            )),
            ..Default::default()
        };
        let mut sizes = Vec::new();
        let (dt, mut t) = (bench.spectrum.sample_step(), 0.0);
        for frame in 0..60 {
            let end = t + bench.spectrum.record() / 20.0;
            while t < end {
                // Louder and then quieter, with a square wave's harmonics.
                let size = if frame < 40 { 5.0 } else { 0.001 };
                let v = if (t * 997.0).fract() < 0.5 {
                    size
                } else {
                    -size
                };
                bench.spectrum.push(t, v);
                t += dt;
            }
            bench.spectrum.update();
            let _ = ctx.run(input.clone(), |ctx| {
                bench.spectrum_window(ctx, &s, &netlist, &map, false);
            });
            let id = egui::Id::new(crate::float::SPECTRUM_ANALYSER);
            sizes.extend(ctx.memory(|m| m.area_rect(id)).map(|r| r.size().round()));
        }
        assert!(bench.spectrum.reading().is_some());
        assert!(
            sizes[10..].iter().all(|&size| size == sizes[10]),
            "{sizes:?}"
        );
    }

    #[test]
    fn one_two_five_sequence() {
        let v = one_two_five(1e-3, 50.0);
        assert_eq!(v.first().copied(), Some(1e-3));
        assert_eq!(v.last().copied(), Some(50.0));
        assert_eq!(v.len(), 15);
        assert!(v.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn auto_runs_a_microcontroller_in_real_time_unless_traces_are_watched() {
        let mut bench = Bench::default();
        let slow = 4.0 * bench.scope.window();
        assert!(slow < 0.1);
        assert_eq!(bench.run_speed(true), 1.0);
        assert_eq!(bench.run_speed(false), slow, "an analog circuit");
        bench.show_scope = true;
        assert_eq!(bench.run_speed(true), slow);
        bench.show_scope = false;
        bench.show_logic = true;
        assert_eq!(bench.run_speed(true), slow);
        bench.show_logic = false;
        // The multimeter has no time base to follow.
        bench.show_meter = true;
        assert_eq!(bench.run_speed(true), 1.0);
        // A chosen speed is kept either way.
        bench.speed = Speed::Fixed(0.01);
        assert_eq!(bench.run_speed(true), 0.01);
        assert_eq!(bench.run_speed(false), 0.01);
    }

    #[test]
    fn probes_resolve_against_the_netlist() {
        let s = crate::examples::voltage_divider();
        let netlist = dunbrec_core::build_netlist(&s);
        let map = NodeMap::new(&s, &netlist);
        let mut bench = Bench {
            active: ProbeSlot::Scope(1),
            ..Default::default()
        };
        bench.connect(Point::new(7, -2), None, true).unwrap();
        bench.active = ProbeSlot::MeterPlus;
        bench.connect(Point::new(1, -2), None, true).unwrap();
        let sig = bench.resolve(&s, &netlist, &map);
        let vout = netlist.node_by_name("VOUT").unwrap();
        assert_eq!(sig.scope[1], Some(vout));
        assert_eq!(sig.scope[0], None);
        assert!(matches!(sig.meter, MeterSignal::Voltage(_, NodeId::GROUND)));

        // Current mode needs a part.
        bench.meter.mode = MeterMode::DcAmps;
        assert!(bench.connect(Point::new(1, -2), None, true).is_err());
        let r1 = s.components[1].id;
        bench.connect(Point::new(4, -2), Some(r1), false).unwrap();
        let sig = bench.resolve(&s, &netlist, &map);
        assert_eq!(sig.meter, MeterSignal::Current(1));
        assert_eq!(bench.markers(&s).len(), 2);
    }
}
