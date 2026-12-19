//! The property inspector for the selected component or label.

use std::collections::HashMap;

use dunbrec_core::Chip;
use dunbrec_core::{
    CommonPin, ComponentId, ComponentKind, ConnectorForm, LedColor, LogicIc, MOST_HEADER_PINS,
    ModelKind, Plug, Polarity, RegulatorPart, STATIONS, Schematic, SourceLanguage, Station,
    SwitchForm, Waveform,
    units::{format_ratio, format_value, parse_eng, parse_ratio, parse_spice},
};
use egui::{Color32, RichText, Ui};

use dunbrec_core::SOURCE_PREFIX;

use crate::canvas::Item;
use crate::document::Document;

/// Text being typed into value fields, keyed by field id. Values are only
/// applied when the user presses Enter or leaves the field.
#[derive(Default)]
pub(crate) struct Properties {
    buffers: HashMap<String, String>,
    errors: HashMap<String, String>,
    new_param: (String, String),
    /// Set while a slider is being dragged: changes apply live, and only
    /// the first frame of the drag records an undo step.
    continuous: bool,
    /// A source file the user asked to edit; the app shows its tab and
    /// clears this.
    pub open_code: Option<String>,
    /// A demo program the user asked to have a copy of; the app makes the
    /// file and clears this.
    pub demo: Option<DemoRequest>,
    /// A microcontroller the user asked to give a new source file, and in
    /// which language; the app makes it and clears this.
    pub new_file: Option<(ComponentId, SourceLanguage)>,
}

/// A microcontroller asking for its own copy of a demo program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DemoRequest {
    pub chip: ComponentId,
    /// The demo's name, as in [`dunbrec_mcu::demos`].
    pub demo: &'static str,
    pub language: SourceLanguage,
}

/// A change the panel wants to make; applied with an undo checkpoint.
type Edit = Box<dyn FnOnce(&mut Schematic)>;

impl Properties {
    pub(crate) fn show(&mut self, ui: &mut Ui, doc: &mut Document, selection: &[Item]) {
        let mut edit: Option<Edit> = None;
        self.continuous = false;
        match selection {
            [] => {
                ui.label(RichText::new("Nothing selected").weak());
                ui.add_space(6.0);
                ui.label("Pick a part from the palette and click on the canvas to place it.");
            }
            [Item::Component(id)] => {
                if let Some(c) = doc.schematic().component(*id).cloned() {
                    edit = self.component(ui, doc.schematic(), &c);
                }
            }
            [Item::Label(id)] => {
                if let Some(l) = doc.schematic().labels.iter().find(|l| l.id == *id).cloned() {
                    if doc.schematic().bus_at(l.position).is_some() {
                        ui.heading("Bus tap");
                        ui.label("Joined to the taps of the same name on this bus.");
                    } else {
                        ui.heading("Net label");
                    }
                    let key = format!("label{}", id.0);
                    if let Some(name) = self.text_field(ui, &key, "Name", &l.name)
                        && !name.trim().is_empty()
                    {
                        let id = *id;
                        edit = Some(Box::new(move |s| {
                            if let Some(l) = s.labels.iter_mut().find(|l| l.id == id) {
                                l.name = name.trim().to_string();
                            }
                        }));
                    }
                }
            }
            [Item::Wire(_)] => {
                ui.heading("Wire");
            }
            [Item::Bus(_)] => {
                ui.heading("Bus");
                ui.label("Deleting it deletes its taps.");
            }
            many => {
                ui.label(format!("{} items selected", many.len()));
            }
        }
        if let Some(f) = edit {
            if self.continuous {
                f(doc.continue_edit());
            } else {
                doc.edit(f);
            }
        }
    }

    fn component(
        &mut self,
        ui: &mut Ui,
        schematic: &Schematic,
        c: &dunbrec_core::Component,
    ) -> Option<Edit> {
        let id = c.id;
        let mut edit: Option<Edit> = None;

        ui.heading(kind_name(&c.kind));
        egui::Grid::new("props")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                edit = self.designator(ui, c);
                let mut kind = c.kind.clone();
                if self.kind_rows(ui, schematic, id, &mut kind) {
                    edit = set_kind(id, kind);
                }
            });

        if let ComponentKind::Transformer {
            ratio,
            primary_inductance,
            centre_tapped,
            ..
        } = c.kind
        {
            ui.add_space(8.0);
            // Below the fields, so that it wraps to the whole panel.
            let note = transformer_note(primary_inductance / (ratio * ratio), centre_tapped);
            ui.add(egui::Label::new(RichText::new(note).weak()).wrap());
        }

        // Model parameters, edited in place in the schematic's library.
        if let Some(model_name) = c.kind.model_name()
            && let Some(model) = schematic.models.get(model_name)
        {
            ui.add_space(8.0);
            egui::CollapsingHeader::new(format!("Model {} parameters", model.name))
                .default_open(false)
                .show(ui, |ui| {
                    if let Some(e) = self.model_params(ui, model) {
                        edit = Some(e);
                    }
                });
        }

        if !self.errors.is_empty() {
            ui.add_space(6.0);
            for e in self.errors.values() {
                ui.label(RichText::new(e).color(Color32::from_rgb(220, 60, 60)));
            }
        }
        edit
    }

    /// The designator field, which all but ground and junctions have.
    fn designator(&mut self, ui: &mut Ui, c: &dunbrec_core::Component) -> Option<Edit> {
        let id = c.id;
        if !matches!(c.kind, ComponentKind::Ground | ComponentKind::Junction)
            && let Some(d) = self.text_field(ui, &key(id, "des"), "Designator", &c.designator)
        {
            let d = d.trim().to_string();
            if !d.is_empty() {
                return Some(Box::new(move |s| {
                    if let Some(c) = s.component_mut(id) {
                        c.designator = d;
                    }
                }));
            }
        }
        None
    }

    /// The rows for what `kind` is, below the designator. True if one of them
    /// changed it.
    fn kind_rows(
        &mut self,
        ui: &mut Ui,
        schematic: &Schematic,
        id: ComponentId,
        kind: &mut ComponentKind,
    ) -> bool {
        match kind {
            ComponentKind::Ground | ComponentKind::Junction => false,
            ComponentKind::Resistor { resistance } => {
                self.value(ui, id, "Resistance", "Ω", resistance)
            }
            ComponentKind::Capacitor {
                capacitance,
                initial_voltage,
            } => {
                self.value(ui, id, "Capacitance", "F", capacitance)
                    | self.optional_value(ui, id, "Initial voltage", "V", initial_voltage)
            }
            ComponentKind::Inductor {
                inductance,
                initial_current,
                resistance,
            } => self.inductor(ui, id, inductance, initial_current, resistance),
            kind @ ComponentKind::VariableCapacitor { .. } => self.variable_capacitor(ui, id, kind),
            ComponentKind::Antenna { stations } => self.antenna(ui, id, stations),
            ComponentKind::Earphone { capacitance } => self.earphone(ui, id, capacitance),
            ComponentKind::OptoCoupler { ratio } => self.transfer_ratio(ui, id, ratio),
            ComponentKind::Transformer {
                ratio,
                primary_inductance,
                coupling,
                primary_resistance,
                secondary_resistance,
                ..
            } => {
                self.ratio(ui, id, ratio)
                    | self.value(ui, id, "Primary inductance", "H", primary_inductance)
                    | self.number(ui, id, "Coupling", coupling)
                    | self.value(ui, id, "Primary resistance", "Ω", primary_resistance)
                    | self.value(ui, id, "Secondary resistance", "Ω", secondary_resistance)
            }
            ComponentKind::VoltageSource { waveform } => self.waveform(ui, id, "V", waveform),
            ComponentKind::CurrentSource { waveform } => self.waveform(ui, id, "A", waveform),
            ComponentKind::Diode { model } => {
                self.model_choice(ui, id, schematic, ModelKind::Diode, model)
            }
            ComponentKind::Bjt { polarity, model } => {
                let mk = if *polarity == Polarity::N {
                    ModelKind::Npn
                } else {
                    ModelKind::Pnp
                };
                self.model_choice(ui, id, schematic, mk, model)
            }
            ComponentKind::Mosfet { polarity, model } => {
                let mk = if *polarity == Polarity::N {
                    ModelKind::Nmos
                } else {
                    ModelKind::Pmos
                };
                self.model_choice(ui, id, schematic, mk, model)
            }
            ComponentKind::Jfet { polarity, model } => {
                let mk = if *polarity == Polarity::N {
                    ModelKind::Njf
                } else {
                    ModelKind::Pjf
                };
                self.model_choice(ui, id, schematic, mk, model)
            }
            ComponentKind::Switch {
                closed,
                r_on,
                r_off,
                momentary,
            } => self.switch(ui, id, [closed, momentary], [r_on, r_off]),
            ComponentKind::MultiSwitch {
                thrown,
                r_on,
                r_off,
                ..
            } => self.multi_switch(ui, id, thrown, [r_on, r_off]),
            kind @ ComponentKind::Relay { .. } => self.relay(ui, id, kind),
            ComponentKind::Potentiometer { resistance, wiper } => {
                self.potentiometer(ui, id, resistance, wiper)
            }
            ComponentKind::Lamp { voltage, current } => {
                let a = self.value(ui, id, "Rated voltage", "V", voltage);
                let b = self.value(ui, id, "Rated current", "A", current);
                help_row(ui, ABOUT_LAMP);
                a | b
            }
            ComponentKind::Buzzer { voltage } => {
                let a = self.value(ui, id, "Rated voltage", "V", voltage);
                help_row(ui, ABOUT_BUZZER);
                a
            }
            ComponentKind::DcMotor {
                resistance,
                inductance,
            } => {
                let a = self.value(ui, id, "Winding resistance", "Ω", resistance);
                let b = self.value(ui, id, "Winding inductance", "H", inductance);
                help_row(ui, ABOUT_MOTOR);
                a | b
            }
            ComponentKind::Ldr { lux } => self.ldr(ui, lux),
            ComponentKind::Fuse { rating, r_on } => {
                let a = self.value(ui, id, "Rating", "A", rating);
                let b = self.value(ui, id, "Resistance", "Ω", r_on);
                help_row(ui, ABOUT_FUSE);
                a | b
            }
            ComponentKind::Thermistor { r25, beta } => {
                let a = self.value(ui, id, "Resistance at 25 °C", "Ω", r25);
                let b = self.value(ui, id, "Beta", "K", beta);
                help_row(ui, ABOUT_THERMISTOR);
                a | b
            }
            ComponentKind::Vcvs { gain } => self.value(ui, id, "Gain", "V/V", gain),
            ComponentKind::Vccs { transconductance } => {
                self.value(ui, id, "Transconductance", "S", transconductance)
            }
            ComponentKind::Ccvs { transresistance } => {
                self.value(ui, id, "Transresistance", "Ω", transresistance)
            }
            ComponentKind::Cccs { gain } => self.value(ui, id, "Gain", "A/A", gain),
            ComponentKind::Gate { op, delay } => self.gate(ui, id, op, delay),
            ComponentKind::Inverter { delay }
            | ComponentKind::DFlipFlop { delay }
            | ComponentKind::Counter4 { delay } => self.value(ui, id, "Delay", "s", delay),
            ComponentKind::Clock { frequency, duty } => self.clock(ui, id, frequency, duty),
            ComponentKind::LogicSwitch { high } => {
                ui.label("Output");
                let r = ui.checkbox(high, "high").changed();
                ui.end_row();
                r
            }
            ComponentKind::LogicLed => false,
            ComponentKind::Led { color } | ComponentKind::LedBar { color } => {
                led_color(ui, id, color)
            }
            ComponentKind::RgbLed { common } => rgb_led(ui, id, common),
            ComponentKind::DipSwitch {
                ways,
                closed,
                r_on,
                r_off,
            } => self.dip_switch(ui, id, *ways, closed, [r_on, r_off]),
            kind @ (ComponentKind::SevenSegment { .. } | ComponentKind::FourDigit { .. }) => {
                digit_display(ui, id, kind)
            }
            ComponentKind::OpAmp { part } => opamp(ui, id, part),
            ComponentKind::Cd4066 { r_on } => self.cd4066(ui, id, r_on),
            ComponentKind::Hc4051 { r_on } => {
                let changed = self.value(ui, id, "On resistance", "Ω", r_on);
                help_row(ui, ABOUT_HC4051);
                changed
            }
            ComponentKind::Uln2003 => description(ui, ABOUT_ULN2003),
            ComponentKind::Scr => description(ui, ABOUT_SCR),
            ComponentKind::Triac => description(ui, ABOUT_TRIAC),
            ComponentKind::BridgeRectifier => description(ui, ABOUT_BRIDGE),
            ComponentKind::Tl431 => description(ui, ABOUT_TL431),
            ComponentKind::Subcircuit(part) => description(
                ui,
                &format!(
                    "A part made from the SPICE subcircuit {}, with {} pins. What is inside it is \n                         simulated like the inside of any chip.",
                    part.name,
                    part.ports.len()
                ),
            ),
            ComponentKind::Max7219 { segment_current } => {
                let changed = self.value(ui, id, "Segment current", "A", segment_current);
                help_row(ui, ABOUT_MAX7219);
                changed
            }
            ComponentKind::Hc595 => description(ui, ABOUT_HC595),
            ComponentKind::LogicIc { part } => description(ui, about_logic_ic(*part)),
            ComponentKind::Microphone {
                amplitude,
                frequency,
            } => self.microphone(ui, id, amplitude, frequency),
            ComponentKind::Speaker { impedance } => speaker(ui, id, impedance),
            ComponentKind::Lm7805 => description(ui, ABOUT_7805),
            ComponentKind::Lm317 => description(ui, ABOUT_LM317),
            ComponentKind::Regulator { part } => description(ui, about_regulator(*part)),
            ComponentKind::Electrolytic {
                capacitance,
                rating,
                initial_voltage,
            } => {
                let changed = self.value(ui, id, "Capacitance", "F", capacitance)
                    | self.value(ui, id, "Voltage rating", "V", rating)
                    | self.optional_value(ui, id, "Initial voltage", "V", initial_voltage);
                help_row(ui, ABOUT_ELECTROLYTIC);
                changed
            }
            ComponentKind::Connector { form, plug } => self.connector(ui, id, form, plug),
            ComponentKind::Lm386 => description(ui, ABOUT_LM386),
            ComponentKind::Timer555 => description(ui, ABOUT_555),
            ComponentKind::Tlc555 => description(ui, ABOUT_TLC555),
            ComponentKind::Lm393 => description(ui, ABOUT_LM393),
            ComponentKind::Mcu {
                firmware,
                clock,
                chip,
            } => {
                let swapped = chip_choice(ui, id, chip);
                self.microcontroller(ui, schematic, id, firmware, clock) | swapped
            }
        }
    }

    /// A connector: what is plugged in, and that thing's figures.
    fn connector(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        form: &mut ConnectorForm,
        plug: &mut Plug,
    ) -> bool {
        let before = (*form, *plug);
        if let ConnectorForm::Header { pins } = form {
            ui.label("Pins");
            ui.add(egui::DragValue::new(pins).range(1..=MOST_HEADER_PINS));
            ui.end_row();
        }
        let choices = crate::connectors::choices(*form);
        if !choices.is_empty() {
            // The choice whose kind this is, though its figures were changed.
            let shown = choices
                .iter()
                .find(|(_, p)| p == plug)
                .map_or_else(|| crate::connectors::summary(*form, *plug), |c| c.0.into());
            ui.label("Plugged in");
            egui::ComboBox::from_id_salt(("plug", id))
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(plug, Plug::Nothing, "Nothing");
                    for &(name, choice) in &choices {
                        ui.selectable_value(plug, choice, name);
                    }
                });
            ui.end_row();
        }
        let mut changed = false;
        match plug {
            Plug::Nothing => {}
            Plug::Load { ohms } => changed |= self.value(ui, id, "Load", "Ω", ohms),
            Plug::Supply {
                volts,
                ohms,
                rating,
            }
            | Plug::Split {
                volts,
                ohms,
                rating,
            } => {
                changed |= self.value(ui, id, "Voltage", "V", volts);
                changed |= self.value(ui, id, "Resistance inside", "Ω", ohms);
                changed |= self.value(ui, id, "Made for", "A", rating);
                help_row(
                    ui,
                    "While the circuit runs, Dunbrec warns if more current than this is                      drawn. The current is not limited.",
                );
            }
        }
        if *form == ConnectorForm::BarrelJack {
            help_row(ui, "SW is joined to − while nothing is plugged in.");
        }
        changed || (*form, *plug) != before
    }

    /// A coil, and the wire it is wound from.
    fn inductor(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        inductance: &mut f64,
        initial_current: &mut Option<f64>,
        resistance: &mut f64,
    ) -> bool {
        let mut changed = self.value(ui, id, "Inductance", "H", inductance);
        changed |= self.value(ui, id, "Resistance", "Ω", resistance);
        changed |= self.optional_value(ui, id, "Initial current", "A", initial_current);
        help_row(
            ui,
            "Resistance is that of the coil's wire. In a tuned circuit, \
             more resistance makes the tuning less sharp: Q = 6.28 × \
             frequency × inductance ÷ resistance. A medium wave coil has a \
             few ohms.",
        );
        changed
    }

    /// A crystal earphone.
    fn earphone(&mut self, ui: &mut Ui, id: ComponentId, capacitance: &mut f64) -> bool {
        let changed = self.value(ui, id, "Capacitance", "F", capacitance);
        help_row(
            ui,
            "A crystal earphone draws almost no current, which suits a \
             crystal radio. Connect about 47 kΩ across it to give the \
             detector a discharge path.\n\n\
             It makes no sound. While the circuit runs, the frequency and \
             voltage of the signal are shown beside it.",
        );
        changed
    }

    /// A switch or push button.
    fn switch(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        [closed, momentary]: [&mut bool; 2],
        [r_on, r_off]: [&mut f64; 2],
    ) -> bool {
        ui.label("Closed");
        let a = ui.checkbox(closed, "").changed();
        ui.end_row();
        ui.label("Push button");
        let b = ui.checkbox(momentary, "").changed();
        ui.end_row();
        a | b
            | self.value(ui, id, "On resistance", "Ω", r_on)
            | self.value(ui, id, "Off resistance", "Ω", r_off)
    }

    /// A DIP switch: a box to tick for each of its switches.
    fn dip_switch(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        ways: u8,
        closed: &mut u8,
        [r_on, r_off]: [&mut f64; 2],
    ) -> bool {
        let mut changed = false;
        for k in 0..ways.min(8) {
            ui.label(format!("Switch {} closed", k + 1));
            let mut on = *closed >> k & 1 == 1;
            if ui.checkbox(&mut on, "").changed() {
                *closed ^= 1 << k;
                changed = true;
            }
            ui.end_row();
        }
        help_row(
            ui,
            "Each switch joins a pin on the left to the one across from it. While the \
             circuit is shown, double-click a switch to flip it.",
        );
        changed
            | self.value(ui, id, "On resistance", "Ω", r_on)
            | self.value(ui, id, "Off resistance", "Ω", r_off)
    }

    /// A switch with more than one contact.
    fn multi_switch(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        thrown: &mut bool,
        [r_on, r_off]: [&mut f64; 2],
    ) -> bool {
        ui.label("Thrown");
        let a = ui.checkbox(thrown, "").changed();
        ui.end_row();
        a | self.value(ui, id, "On resistance", "Ω", r_on)
            | self.value(ui, id, "Off resistance", "Ω", r_off)
    }

    /// A potentiometer.
    fn potentiometer(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        resistance: &mut f64,
        wiper: &mut f64,
    ) -> bool {
        let a = self.value(ui, id, "Resistance", "Ω", resistance);
        ui.label("Wiper");
        let slider = ui.add(egui::Slider::new(wiper, 0.0..=1.0).fixed_decimals(2));
        ui.end_row();
        if slider.dragged() && !slider.drag_started() {
            self.continuous = true;
        }
        a | slider.changed()
    }

    /// A light-dependent resistor: a slider for the light on it, in steps of
    /// ten.
    fn ldr(&mut self, ui: &mut Ui, lux: &mut f64) -> bool {
        ui.label("Light");
        let (least, most) = dunbrec_core::LDR_LUX_RANGE;
        let slider = ui.add(
            egui::Slider::new(lux, least..=most)
                .logarithmic(true)
                .suffix(" lx")
                .max_decimals(1),
        );
        ui.end_row();
        if slider.dragged() && !slider.drag_started() {
            self.continuous = true;
        }
        help_row(ui, ABOUT_LDR);
        slider.changed()
    }

    /// A logic gate.
    fn gate(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        op: &mut dunbrec_core::GateOp,
        delay: &mut f64,
    ) -> bool {
        ui.label("Function");
        let before = *op;
        egui::ComboBox::from_id_salt(("gate", id))
            .selected_text(op.name())
            .show_ui(ui, |ui| {
                for o in dunbrec_core::GateOp::ALL {
                    ui.selectable_value(op, o, o.name());
                }
            });
        ui.end_row();
        (*op != before) | self.value(ui, id, "Delay", "s", delay)
    }

    /// A logic clock.
    fn clock(&mut self, ui: &mut Ui, id: ComponentId, frequency: &mut f64, duty: &mut f64) -> bool {
        let a = self.value(ui, id, "Frequency", "Hz", frequency);
        ui.label("Duty cycle");
        let slider = ui.add(egui::Slider::new(duty, 0.05..=0.95).fixed_decimals(2));
        ui.end_row();
        if slider.dragged() && !slider.drag_started() {
            self.continuous = true;
        }
        a | slider.changed()
    }

    /// A CD4066.
    fn cd4066(&mut self, ui: &mut Ui, id: ComponentId, r_on: &mut f64) -> bool {
        let changed = self.value(ui, id, "On resistance", "Ω", r_on);
        help_row(
            ui,
            "CD4066B: four analog switches, 3 to 18 V supply.\n\n\
             A switch is on when its control pin is above half of VDD, \
             and off when it is below. When on, it passes signals \
             either way between its two pins. Signals must stay between \
             VSS and VDD.\n\n\
             The on resistance depends on the supply: typically 470 Ω \
             at 5 V, 180 Ω at 10 V and 125 Ω at 15 V. Connect unused \
             control pins to VSS.",
        );
        changed
    }

    /// An electret microphone.
    fn microphone(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        amplitude: &mut f64,
        frequency: &mut f64,
    ) -> bool {
        let mut changed = self.value(ui, id, "Frequency", "Hz", frequency);
        changed |= self.value(ui, id, "Signal", "A", amplitude);
        help_row(
            ui,
            "Connect a resistor, usually 2.2 kΩ, from + to a 3 to 10 V \
             supply, and connect − to ground. Take the audio from + through \
             a capacitor. The microphone draws about 0.4 mA.\n\n\
             It produces a sine wave at the set Frequency. Signal is the \
             peak change in its current: 10 µA gives 22 mV peak across 2.2 \
             kΩ. Set Signal to 0 for silence.",
        );
        changed
    }

    /// A microcontroller: where its program comes from, and its clock.
    fn microcontroller(
        &mut self,
        ui: &mut Ui,
        schematic: &Schematic,
        id: ComponentId,
        firmware: &mut String,
        clock: &mut f64,
    ) -> bool {
        let mut changed = false;
        if let Some(f) = self.text_field(ui, &key(id, "firmware"), "Firmware", firmware) {
            *firmware = f.trim().to_string();
            changed = true;
        }
        changed |= browse_for_hex(ui, firmware);
        let builtin = builtin_demo(firmware).map(str::to_string);
        self.demo_choice(ui, id, builtin.as_deref());
        changed |= self.source_choice(ui, schematic, id, firmware);
        self.edit_code(ui, id, firmware, builtin.as_deref());
        let clock_changed = self.value(ui, id, "Clock", "Hz", clock);
        ui.label("");
        ui.vertical(|ui| {
            ui.set_max_width(CONTROL_WIDTH);
            let help = "A source file is a separate file, normally in the \
                        same folder as this circuit. Pressing Run builds \
                        assembly (.asm) files, and also sketches (.ino) \
                        that have changed.\n\n\
                        To use a program compiled elsewhere, choose Sketch \
                        > Export Compiled Binary in the Arduino IDE. Then \
                        pick the .hex file without \"with_bootloader\" in \
                        its name.";
            ui.add(egui::Label::new(RichText::new(help).small().weak()).wrap());
        });
        ui.end_row();
        changed | clock_changed
    }

    /// The built-in programs, to make a copy of one.
    fn demo_choice(&mut self, ui: &mut Ui, id: ComponentId, builtin: Option<&str>) {
        ui.label("Demo");
        egui::ComboBox::from_id_salt(("demo", id))
            .width(CONTROL_WIDTH)
            // The built-in program the chip runs, if it runs one.
            .selected_text(builtin.unwrap_or("Choose…"))
            .show_ui(ui, |ui| {
                for (name, about) in dunbrec_mcu::programs::BUILTIN {
                    for &(language, label) in DEMO_LANGUAGES {
                        let hint = format!(
                            "{about}.\nMakes a copy of the program in \
                             a file that you can edit."
                        );
                        if ui
                            .selectable_label(false, format!("{name} ({label})"))
                            .on_hover_text(hint)
                            .clicked()
                        {
                            self.demo = Some(DemoRequest {
                                chip: id,
                                demo: name,
                                language,
                            });
                        }
                    }
                }
            });
        ui.end_row();
    }

    /// The source files the chip can run. True if another was chosen.
    fn source_choice(
        &mut self,
        ui: &mut Ui,
        schematic: &Schematic,
        id: ComponentId,
        firmware: &mut String,
    ) -> bool {
        let mut changed = false;
        ui.label("");
        egui::ComboBox::from_id_salt(("source", id))
            .width(CONTROL_WIDTH)
            .selected_text("Source file")
            .show_ui(ui, |ui| {
                for name in schematic.sources.keys() {
                    let reference = source_reference(name);
                    if ui.selectable_label(*firmware == reference, name).clicked() {
                        *firmware = reference;
                        changed = true;
                    }
                }
                for (language, label) in [
                    (SourceLanguage::Cpp, "New Arduino sketch…"),
                    (SourceLanguage::Asm, "New assembly file…"),
                ] {
                    if ui.selectable_label(false, label).clicked() {
                        self.new_file = Some((id, language));
                    }
                }
            });
        ui.end_row();
        changed
    }

    /// The button that shows or makes the code of the program chosen.
    fn edit_code(&mut self, ui: &mut Ui, id: ComponentId, firmware: &str, builtin: Option<&str>) {
        if let Some(name) = source_name(firmware) {
            ui.label("");
            if ui
                .button("Edit code")
                .on_hover_text("Show this source file's tab")
                .clicked()
            {
                self.open_code = Some(name);
            }
            ui.end_row();
        } else if let Some(demo) = builtin.and_then(dunbrec_mcu::demos::demo) {
            ui.label("");
            ui.menu_button("Edit code", |ui| {
                for &(language, label) in DEMO_LANGUAGES {
                    if ui.button(format!("Copy as {label}")).clicked() {
                        self.demo = Some(DemoRequest {
                            chip: id,
                            demo: demo.name,
                            language,
                        });
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("A built-in demo has no file: make your own copy to change");
            ui.end_row();
        }
    }

    /// A single-line text field; returns the new text when committed.
    fn text_field(&mut self, ui: &mut Ui, key: &str, label: &str, current: &str) -> Option<String> {
        ui.label(label);
        let buffer = self
            .buffers
            .entry(key.to_string())
            .or_insert_with(|| current.to_string());
        let response = ui.add(egui::TextEdit::singleline(buffer).desired_width(140.0));
        ui.end_row();
        let mut result = None;
        if response.lost_focus() {
            if buffer != current {
                result = Some(buffer.clone());
            }
            self.buffers.remove(key);
        } else if !response.has_focus() {
            *buffer = current.to_string();
        }
        result
    }

    /// An engineering value field ("4k7", "10u"); true if `value` changed.
    fn value(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        label: &str,
        unit: &str,
        value: &mut f64,
    ) -> bool {
        self.keyed_value(ui, key(id, label), label, unit, value)
    }

    /// [`value`](Self::value) for a field that shares its name with others,
    /// told apart by `k`.
    fn keyed_value(
        &mut self,
        ui: &mut Ui,
        k: String,
        label: &str,
        unit: &str,
        value: &mut f64,
    ) -> bool {
        let shown = format_value(*value, unit);
        let Some(text) = self.text_field(ui, &k, label, &shown) else {
            return false;
        };
        match parse_eng(&text) {
            Ok(v) if v.is_finite() => {
                self.errors.remove(&k);
                *value = v;
                true
            }
            _ => {
                self.errors.insert(
                    k,
                    format!("{label}: '{text}' is not a value (try 4k7, 10u, 2.2M)"),
                );
                false
            }
        }
    }

    /// A relay's fields: a choice of the usual coils, which fills in the
    /// values below it, and those values. True if anything changed.
    fn relay(&mut self, ui: &mut Ui, id: ComponentId, kind: &mut ComponentKind) -> bool {
        let ComponentKind::Relay {
            form,
            coil_voltage,
            coil_resistance,
            coil_inductance,
            pull_in,
            drop_out,
            operate_time,
            release_time,
        } = kind
        else {
            unreachable!("a relay");
        };
        ui.label("Coil");
        let mut chosen = None;
        egui::ComboBox::from_id_salt(("relay", id))
            .selected_text(format_value(*coil_voltage, "V"))
            .show_ui(ui, |ui| {
                for (volts, ..) in dunbrec_core::RELAY_COILS {
                    let name = format_value(volts, "V");
                    // Choosing the present one again restores its values.
                    if ui.selectable_label(*coil_voltage == volts, name).clicked() {
                        chosen = Some(volts);
                    }
                }
            });
        ui.end_row();
        if let Some(volts) = chosen {
            let form = *form;
            *kind = ComponentKind::relay(form, volts);
            return true;
        }
        // Short names: a wide first column cuts off a narrow panel.
        let mut changed = self.value(ui, id, "Resistance", "Ω", coil_resistance);
        changed |= self.value(ui, id, "Inductance", "H", coil_inductance);
        changed |= self.value(ui, id, "Pull-in", "V", pull_in);
        changed |= self.value(ui, id, "Drop-out", "V", drop_out);
        changed |= self.value(ui, id, "Operate time", "s", operate_time);
        changed |= self.value(ui, id, "Release time", "s", release_time);
        help_row(
            ui,
            "A1 and A2 are the coil, and can be connected either way round. With the coil \
             off, each common contact (C) is connected to NC.\n\n\
             When the coil voltage reaches the Pull-in value, C switches to NO. It stays \
             there until the voltage falls to the Drop-out value.\n\n\
             Connect a diode across the coil, with its cathode to the positive end. Without \
             it, switching the coil off causes a voltage spike of hundreds of volts.\n\n\
             Changing a value while the circuit is running restarts it.",
        );
        changed
    }

    /// A variable capacitor's knob and its two ends.
    fn variable_capacitor(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        kind: &mut ComponentKind,
    ) -> bool {
        let now = kind.variable_capacitance().unwrap_or_default();
        let ComponentKind::VariableCapacitor {
            minimum,
            maximum,
            setting,
        } = kind
        else {
            unreachable!("a variable capacitor");
        };
        ui.label("Capacitance");
        ui.label(format_value(now, "F"));
        ui.end_row();
        ui.label("Setting");
        let slider = ui.add(egui::Slider::new(setting, 0.0..=1.0).fixed_decimals(3));
        ui.end_row();
        if slider.dragged() && !slider.drag_started() {
            self.continuous = true;
        }
        let mut changed = slider.changed();
        changed |= self.value(ui, id, "Minimum", "F", minimum);
        changed |= self.value(ui, id, "Maximum", "F", maximum);
        help_row(
            ui,
            "To tune, drag the slider, or click it and use the arrow keys. This also works \
             while the circuit is running.",
        );
        changed
    }

    /// An antenna's stations, each with its four values.
    fn antenna(&mut self, ui: &mut Ui, id: ComponentId, stations: &mut Vec<Station>) -> bool {
        let mut changed = false;
        let mut removed = None;
        for (number, station) in stations.iter_mut().enumerate() {
            ui.strong(format!("Station {}", number + 1));
            if ui.button("Remove").clicked() {
                removed = Some(number);
            }
            ui.end_row();
            for (label, unit, value) in [
                ("Frequency", "Hz", &mut station.frequency),
                ("Strength", "V", &mut station.amplitude),
                ("Tone", "Hz", &mut station.tone),
                ("Depth", "", &mut station.depth),
            ] {
                let field = format!("{number}:{label}");
                changed |= self.keyed_value(ui, key(id, &field), label, unit, value);
            }
        }
        if let Some(number) = removed {
            stations.remove(number);
            // What was typed belonged to the station that was there.
            self.buffers.clear();
            changed = true;
        }
        if stations.len() < MOST_STATIONS {
            ui.label("");
            if ui.button("Add station").clicked() {
                stations.push(STATIONS[1]);
                changed = true;
            }
            ui.end_row();
        }
        help_row(
            ui,
            "A long wire aerial, with ground as its other end.\n\n\
             Each station is an AM carrier at the given Frequency, modulated by a Tone. \
             Strength is the carrier's peak voltage, and Depth, from 0 to 1, is the \
             modulation depth.\n\n\
             The antenna behaves like 200 pF in series with 25 Ω, so couple it to a tuned \
             circuit through a small capacitor.",
        );
        changed
    }

    /// A turns ratio field ("10:1", "1:20"); true if `ratio` changed.
    fn ratio(&mut self, ui: &mut Ui, id: ComponentId, ratio: &mut f64) -> bool {
        const LABEL: &str = "Turns ratio";
        let k = key(id, LABEL);
        let Some(text) = self.text_field(ui, &k, LABEL, &format_ratio(*ratio)) else {
            return false;
        };
        match parse_ratio(&text) {
            Some(v) => {
                self.errors.remove(&k);
                *ratio = v;
                true
            }
            None => {
                self.errors.insert(
                    k,
                    format!("{LABEL}: '{text}' is not a ratio (try 10:1, 1:20 or 4.5)"),
                );
                false
            }
        }
    }

    /// An opto-coupler's current transfer ratio, typed and shown as a
    /// percentage; true if `ratio` changed.
    fn transfer_ratio(&mut self, ui: &mut Ui, id: ComponentId, ratio: &mut f64) -> bool {
        const LABEL: &str = "Transfer ratio %";
        let k = key(id, LABEL);
        // To four figures, so that 0.07 is not shown as 7.000000000000001.
        let shown = ((*ratio * 1e6).round() / 1e4).to_string();
        let Some(text) = self.text_field(ui, &k, LABEL, &shown) else {
            return false;
        };
        match parse_eng(text.trim().trim_end_matches('%')) {
            Ok(v) if v.is_finite() && v > 0.0 => {
                self.errors.remove(&k);
                *ratio = v / 100.0;
                true
            }
            _ => {
                self.errors.insert(
                    k,
                    format!("{LABEL}: '{text}' is not a percentage above zero (try 100)"),
                );
                false
            }
        }
    }

    /// A plain number, shown without the prefixes of a quantity (0.999, not
    /// "999 m"); true if `value` changed.
    fn number(&mut self, ui: &mut Ui, id: ComponentId, label: &str, value: &mut f64) -> bool {
        let k = key(id, label);
        let Some(text) = self.text_field(ui, &k, label, &value.to_string()) else {
            return false;
        };
        match parse_eng(&text) {
            Ok(v) if v.is_finite() => {
                self.errors.remove(&k);
                *value = v;
                true
            }
            _ => {
                self.errors
                    .insert(k, format!("{label}: '{text}' is not a number"));
                false
            }
        }
    }

    fn optional_value(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        label: &str,
        unit: &str,
        value: &mut Option<f64>,
    ) -> bool {
        let mut enabled = value.is_some();
        ui.label(label);
        let toggled = ui.checkbox(&mut enabled, "set").changed();
        ui.end_row();
        if toggled {
            *value = enabled.then_some(0.0);
            return true;
        }
        match value {
            Some(v) => self.value(ui, id, &format!("  {label} value"), unit, v),
            None => false,
        }
    }

    fn waveform(&mut self, ui: &mut Ui, id: ComponentId, unit: &str, w: &mut Waveform) -> bool {
        let names = ["DC", "Sine", "Pulse", "PWL"];
        let current = match w {
            Waveform::Dc(_) => 0,
            Waveform::Sine { .. } => 1,
            Waveform::Pulse { .. } => 2,
            Waveform::Pwl(_) => 3,
        };
        let mut chosen = current;
        ui.label("Waveform");
        egui::ComboBox::from_id_salt(("wave", id))
            .selected_text(names[current])
            .show_ui(ui, |ui| {
                for (i, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut chosen, i, *n);
                }
            });
        ui.end_row();
        if chosen != current {
            let level = w.dc_value();
            *w = match chosen {
                0 => Waveform::Dc(level),
                1 => Waveform::Sine {
                    offset: 0.0,
                    amplitude: if level != 0.0 { level } else { 1.0 },
                    frequency: 1e3,
                    delay: 0.0,
                    damping: 0.0,
                    phase: 0.0,
                },
                2 => Waveform::Pulse {
                    v1: 0.0,
                    v2: if level != 0.0 { level } else { 1.0 },
                    delay: 0.0,
                    rise: 1e-6,
                    fall: 1e-6,
                    width: 0.5e-3,
                    period: 1e-3,
                },
                _ => Waveform::Pwl(vec![(0.0, 0.0), (1e-3, level)]),
            };
            return true;
        }
        match w {
            Waveform::Dc(v) => self.value(ui, id, "Value", unit, v),
            Waveform::Sine {
                offset,
                amplitude,
                frequency,
                delay,
                damping,
                phase,
            } => {
                self.value(ui, id, "Offset", unit, offset)
                    | self.value(ui, id, "Amplitude", unit, amplitude)
                    | self.value(ui, id, "Frequency", "Hz", frequency)
                    | self.value(ui, id, "Delay", "s", delay)
                    | self.value(ui, id, "Damping", "1/s", damping)
                    | self.value(ui, id, "Phase", "°", phase)
            }
            Waveform::Pulse {
                v1,
                v2,
                delay,
                rise,
                fall,
                width,
                period,
            } => {
                self.value(ui, id, "Initial", unit, v1)
                    | self.value(ui, id, "Pulsed", unit, v2)
                    | self.value(ui, id, "Delay", "s", delay)
                    | self.value(ui, id, "Rise time", "s", rise)
                    | self.value(ui, id, "Fall time", "s", fall)
                    | self.value(ui, id, "Width", "s", width)
                    | self.value(ui, id, "Period", "s", period)
            }
            Waveform::Pwl(points) => {
                let k = key(id, "pwl");
                let shown = points
                    .iter()
                    .map(|(t, v)| format!("{} {}", format_value(*t, ""), format_value(*v, "")))
                    .collect::<Vec<_>>()
                    .join(", ");
                let Some(text) = self.text_field(ui, &k, "Points (t v, …)", &shown) else {
                    return false;
                };
                match parse_pwl(&text) {
                    Some(p) => {
                        self.errors.remove(&k);
                        *points = p;
                        true
                    }
                    None => {
                        self.errors.insert(
                            k,
                            "PWL points must be 'time value' pairs with rising times".into(),
                        );
                        false
                    }
                }
            }
        }
    }

    fn model_choice(
        &mut self,
        ui: &mut Ui,
        id: ComponentId,
        schematic: &Schematic,
        kind: ModelKind,
        model: &mut String,
    ) -> bool {
        ui.label("Model");
        let before = model.clone();
        egui::ComboBox::from_id_salt(("model", id))
            .selected_text(model.as_str())
            .show_ui(ui, |ui| {
                for m in schematic.models.iter().filter(|m| m.kind == kind) {
                    ui.selectable_value(model, m.name.clone(), &m.name);
                }
                // Real parts not yet used in this schematic.
                let library: Vec<_> = dunbrec_core::parts::standard_parts()
                    .into_iter()
                    .filter(|p| {
                        p.model.kind == kind && schematic.models.get(&p.model.name).is_none()
                    })
                    .collect();
                if !library.is_empty() {
                    ui.separator();
                    ui.label(RichText::new("From the parts library").weak().small());
                    for p in library {
                        ui.selectable_value(model, p.model.name.clone(), &p.model.name)
                            .on_hover_text(p.description);
                    }
                }
            });
        ui.end_row();
        *model != before
    }

    fn model_params(&mut self, ui: &mut Ui, model: &dunbrec_core::DeviceModel) -> Option<Edit> {
        let mut edit: Option<Edit> = None;
        let name = model.name.clone();
        egui::Grid::new(("params", &model.name))
            .num_columns(3)
            .show(ui, |ui| {
                for (param, value) in &model.params {
                    let k = format!("param:{}:{param}", model.name);
                    ui.label(param);
                    let buffer = self
                        .buffers
                        .entry(k.clone())
                        .or_insert_with(|| format_value(*value, ""));
                    let response = ui.add(egui::TextEdit::singleline(buffer).desired_width(90.0));
                    if response.lost_focus() {
                        match parse_spice(buffer) {
                            Ok(v) if v != *value => {
                                let (name, param) = (name.clone(), param.clone());
                                edit = Some(Box::new(move |s| {
                                    if let Some(mut m) = s.models.get(&name).cloned() {
                                        m.set(&param, v);
                                        s.models.insert(m);
                                    }
                                }));
                            }
                            Ok(_) => {}
                            Err(_) => {
                                self.errors.insert(
                                    k.clone(),
                                    format!("{param}: '{buffer}' is not a value"),
                                );
                            }
                        }
                        self.buffers.remove(&k);
                    } else if !response.has_focus() {
                        *buffer = format_value(*value, "");
                    }
                    if ui
                        .small_button("×")
                        .on_hover_text("Remove (use the default)")
                        .clicked()
                    {
                        let (name, param) = (name.clone(), param.clone());
                        edit = Some(Box::new(move |s| {
                            if let Some(mut m) = s.models.get(&name).cloned() {
                                m.params.remove(&param);
                                s.models.insert(m);
                            }
                        }));
                    }
                    ui.end_row();
                }
            });
        ui.horizontal(|ui| {
            let (p, v) = &mut self.new_param;
            ui.add(
                egui::TextEdit::singleline(p)
                    .hint_text("PARAM")
                    .desired_width(60.0),
            );
            ui.add(
                egui::TextEdit::singleline(v)
                    .hint_text("value")
                    .desired_width(70.0),
            );
            if ui.button("Add").clicked()
                && let (false, Ok(value)) = (p.trim().is_empty(), parse_spice(v))
            {
                let (name, param) = (name.clone(), p.trim().to_ascii_uppercase());
                edit = Some(Box::new(move |s| {
                    if let Some(mut m) = s.models.get(&name).cloned() {
                        m.set(&param, value);
                        s.models.insert(m);
                    }
                }));
                self.new_param = Default::default();
            }
        });
        ui.label(
            RichText::new("Model values use SPICE units: 1M = milli, 1MEG = mega.")
                .weak()
                .small(),
        );
        edit
    }
}

/// Make the part `id` into `kind`.
fn set_kind(id: ComponentId, kind: ComponentKind) -> Option<Edit> {
    Some(Box::new(move |s: &mut Schematic| {
        // A model picked from the library is copied into the schematic.
        crate::library::ensure_model(s, &kind);
        if let Some(c) = s.component_mut(id) {
            c.kind = kind;
        }
    }))
}

/// A part with nothing to set: only what there is to know about it. It never
/// changes.
fn description(ui: &mut Ui, text: &str) -> bool {
    help_row(ui, text);
    false
}

/// What the properties panel says about a regulator.
fn about_regulator(part: RegulatorPart) -> &'static str {
    match part {
        RegulatorPart::Lm1117x33 => {
            "LM1117-3.3: holds OUT at 3.3 V above GND and supplies up to about 800 mA. A low-dropout              regulator: IN needs only about 1.2 V more than OUT, at least 4.5 V and no more than              15 V. Its pins are not in the order of a 7805: GND, OUT, IN. Heating is not              simulated.

             Add 10 µF at OUT: the real chip needs it to stay steady."
        }
        RegulatorPart::Lm7812 => {
            "7812: holds OUT at 12 V above GND. IN needs about 2 V more, at least 14 V and no \
             more than 35 V."
        }
        RegulatorPart::Lm7815 => {
            "7815: holds OUT at 15 V above GND. IN needs about 2 V more, at least 17 V and no \
             more than 35 V."
        }
        RegulatorPart::Lm7905 => {
            "7905: holds OUT at 5 V below GND, with IN about 2 V further below. Its pins are \
             not in the order of a 7805: GND, IN, OUT."
        }
        RegulatorPart::Lm7912 => {
            "7912: holds OUT at 12 V below GND, with IN about 2 V further below. Its pins are \
             not in the order of a 7812: GND, IN, OUT."
        }
        RegulatorPart::Lm7915 => {
            "7915: holds OUT at 15 V below GND, with IN about 2 V further below. Its pins are \
             not in the order of a 7815: GND, IN, OUT."
        }
        RegulatorPart::Lm337 => {
            "LM337: holds OUT at 1.25 V below ADJ. Connect R1 from OUT to ADJ and R2 from ADJ \
             to ground: OUT is -1.25 V × (1 + R2/R1). IN is further below. Its pins are not in \
             the order of an LM317: ADJ, IN, OUT."
        }
    }
}

const ABOUT_ELECTROLYTIC: &str = "The + pin must stay more positive than the other. While the \
    circuit runs, Dunbrec warns if it is connected backwards or has more than its rating \
    across it. Its series resistance and leakage are not simulated.";

const ABOUT_HC595: &str = "Each rise of SRCLK takes SER in and moves the bits along from QA \
    towards QH; a rise of RCLK puts them on the outputs. Tie /SRCLR to 5 V and /OE to ground \
    to use it: left unconnected, /SRCLR reads low and keeps it cleared. QH' feeds SER of the \
    next chip in a chain. It is powered already, from 5 V.";

fn about_logic_ic(part: LogicIc) -> &'static str {
    match part {
        LogicIc::Hc165 => {
            "Takes eight inputs at once and sends them out one at a time on Q7. /PL low loads D0 \
             to D7 at once; with /PL high, each rise of CP moves the bits along towards Q7 and \
             takes DS in at the far end, unless /CE is high. Tie /PL to 5 V to shift and /CE to \
             ground: left unconnected, /PL reads low and keeps loading. /Q7 is Q7 inverted; \
             chain Q7 to the next chip's DS. It is powered already, from 5 V."
        }
        LogicIc::Hc138 => {
            "Takes a 3-bit address on A0 to A2 and pulls the one output it names low, the rest \
             high. It works only while /E1 and /E2 are low and E3 is high: tie E3 to 5 V and the \
             other two to ground. It is powered already, from 5 V."
        }
        LogicIc::Cd4511 => {
            "Turns a 4-bit code (A the lowest bit) into the segments a to g of a common-cathode \
             digit: 0 to 9, and blank above 9. Its outputs give current for a segment with a \
             resistor. /LT low lights every segment, /BI low blanks them, and LE high holds the \
             code it had. Tie /LT and /BI to 5 V and LE to ground: left unconnected they read \
             low. It is powered already, from 5 V."
        }
        LogicIc::Hc151 => {
            "Passes the one of D0 to D7 that S0 to S2 name to Y, and its opposite to /Y. With /E \
             high, Y is low. Tie /E to ground to use it. It is powered already, from 5 V."
        }
        LogicIc::Hc157 => {
            "Four switches in one chip: with S low each output follows its A input, with S high \
             its B input. With /E high every output is low. Tie /E to ground to use it. It is \
             powered already, from 5 V."
        }
        LogicIc::Hc14 => {
            "Six inverters. Each input turns over at about 2.2 V going up and 1.4 V coming down, \
             so a slow or noisy signal gives a clean edge. Unused inputs can be left alone. It \
             is powered already, from 5 V."
        }
    }
}

const ABOUT_MAX7219: &str = "Drives up to eight common-cathode digits: A to G and DP to the \
    segments, DIG0 onwards to the digits (DIG0 is usually the rightmost). Send it 16 bits on \
    DIN, each taken on a rise of CLK, then raise LOAD. It starts shut down, so a program has \
    to wake it. The segment current is what the resistor on ISET sets on the real chip, about \
    40 mA with 10 kΩ. It is powered already, from 5 V.";

const ABOUT_ULN2003: &str = "Seven switches to ground. 5 V on IN1 lets OUT1 pull a relay, a \
    lamp or a display digit down, up to 500 mA, leaving about 1 V across the switch. Join \
    COM to the supply of a relay or motor, for the diodes that take what a coil gives back.";

const ABOUT_BRIDGE: &str = "Four diodes that turn alternating current into one-way current: \
    + is the highest of the two AC pins' voltages less two diode drops, and - the lowest. It \
    is made of 1 A rectifier diodes, with about 1 V across each at 1 A, so about 2 V is lost \
    in all. Put a smoothing capacitor across + and -, and a ground on one of them.";

const ABOUT_TL431: &str = "Draws as much current from K to A as it takes to hold REF at \
    2.495 V. With REF joined to K it holds K at 2.5 V; with a divider from K to REF to A it \
    holds K at 2.495 V times (1 + R1 / R2). It needs about 2 V across it and at least 1 mA \
    through it, and takes up to 100 mA. Feed K through a resistor from a higher supply.";

const ABOUT_LDR: &str = "Its resistance falls as the light on it rises: about 20 kΩ at 10 lux     (a dim room), 4 kΩ at 100 lux, 0.8 kΩ at 1000 lux (an overcast day), and up to 2 MΩ in the     dark. Drag the slider while the circuit runs. Put it in a divider with a fixed resistor to     turn the light into a voltage.";

const ABOUT_LAMP: &str = "A filament lamp, as a resistor of its hot resistance: rated volts \
    divided by rated amps. A real filament is about ten times lower when cold, so it takes a \
    surge at switch-on that this model does not show. Run it from a transistor or relay if \
    the current is more than a pin can give.";

const ABOUT_BUZZER: &str = "A buzzer, which draws 30 mA at its rated voltage as a resistor. \
    It sounds when it has most of that voltage; the sound waves beside it show the power it \
    gets. An active buzzer needs only DC.";

const ABOUT_MOTOR: &str = "A brushed DC motor held still: the resistance and inductance of its \
    winding. It does not turn, so there is no back-EMF: the current you see is the stall \
    current, the most it can draw. Put a diode across it, cathode to the positive side, to \
    catch the spike when a transistor switches it off.";

const ABOUT_FUSE: &str = "Carries its rating without harm. While the circuit runs, it blows when it     has carried too much for too long (twice its rating blows it in about a tenth of a second;     one and a half times, in about a quarter of a second; barely over, not at all) and then     never conducts again until the simulation is run afresh.";

const ABOUT_THERMISTOR: &str = "An NTC thermistor: its resistance falls as it warms, from     its value at 25 °C by exp(B (1/T - 1/298 K)). It is as warm as the circuit is: set that     under Simulate > Temperature, or sweep it in the DC transfer window. A 10 kΩ one with     B 3950 is 32 kΩ at 0 °C and 3.6 kΩ at 50 °C.";

const ABOUT_SCR: &str = "Blocks current from A to K until a pulse of about 1 mA into G turns \
    it on. It then stays on, with about 1 V across it, however the gate changes, until the \
    current through it falls below about 1 mA. Blocks current the other way. Use it with a \
    resistor in series, so that it is not asked to carry more than a real one could.";

const ABOUT_TRIAC: &str = "An AC switch: two SCRs back to back. Blocks current between MT1 and \
    MT2 until a pulse of about 1 mA at G, with the same sign as MT2 (both above MT1, or both \
    below it), turns it on. It then stays on, with about 1 V across it, until the current \
    through it falls below about 1 mA, which on AC happens at every zero crossing, so the gate \
    must be driven again each half cycle. A gate of the opposite sign to MT2 is not simulated \
    as a trigger. Use it with a load in series.";

const ABOUT_HC4051: &str = "While /E is low, joins Z to one of Y0 to Y7: S0, S1 and S2 give \
    its number in binary. Signals pass either way. Connect VCC and GND; VEE usually goes to \
    ground. That the real chip passes only signals between VEE and VCC is not simulated.";

/// An RGB LED: which of its ends the three LEDs share.
fn rgb_led(ui: &mut Ui, id: ComponentId, common: &mut CommonPin) -> bool {
    ui.label("Common pin");
    let before = *common;
    egui::ComboBox::from_id_salt(("common", id))
        .selected_text(common.name())
        .show_ui(ui, |ui| {
            for c in CommonPin::ALL {
                ui.selectable_value(common, c, c.name());
            }
        });
    ui.end_row();
    help_row(
        ui,
        match *common {
            CommonPin::Cathode => {
                "Connect COM to ground. To light a color, drive its pin (R, G or B) high                  through a resistor of its own: the three need different ones, as blue and                  green drop more than red."
            }
            CommonPin::Anode => {
                "Connect COM to the supply. To light a color, pull its pin (R, G or B) low                  through a resistor of its own: the three need different ones, as blue and                  green drop more than red."
            }
        },
    );
    *common != before
}

/// A 7-segment display of one digit or four.
fn digit_display(ui: &mut Ui, id: ComponentId, kind: &mut ComponentKind) -> bool {
    let digits = kind.digit_count();
    let (ComponentKind::SevenSegment { color, common }
    | ComponentKind::FourDigit { color, common }) = kind
    else {
        unreachable!("a digit display")
    };
    let recolored = led_color(ui, id, color);
    ui.label(if digits == 1 {
        "Common pin"
    } else {
        "Common pins"
    });
    let before = *common;
    egui::ComboBox::from_id_salt(("common", id))
        .selected_text(common.name())
        .show_ui(ui, |ui| {
            for c in CommonPin::ALL {
                ui.selectable_value(common, c, c.name());
            }
        });
    ui.end_row();
    help_row(
        ui,
        match (digits, *common) {
            (1, CommonPin::Cathode) => {
                "Connect COM to ground. To light a segment, drive its \
                 pin high through a resistor."
            }
            (1, CommonPin::Anode) => {
                "Connect COM to the supply. To light a segment, pull \
                 its pin low through a resistor."
            }
            (_, CommonPin::Cathode) => {
                "To light a digit, pull its pin (D1 to D4) to ground. \
                 Drive the segments high through resistors, and light \
                 one digit at a time in turn. A digit pin carries the \
                 current of all its segments, so switch it with a \
                 transistor."
            }
            (_, CommonPin::Anode) => {
                "To light a digit, connect its pin (D1 to D4) to the \
                 supply. Pull the segments low through resistors, and \
                 light one digit at a time in turn. A digit pin carries \
                 the current of all its segments, so switch it with a \
                 transistor."
            }
        },
    );
    recolored || *common != before
}

/// An op-amp and which one it is.
fn opamp(ui: &mut Ui, id: ComponentId, part: &mut String) -> bool {
    ui.label("Part");
    let before = part.clone();
    egui::ComboBox::from_id_salt(("opamp", id))
        .selected_text(part.as_str())
        .show_ui(ui, |ui| {
            for p in dunbrec_core::OPAMP_PARTS {
                ui.selectable_value(part, p.to_string(), *p);
            }
        });
    ui.end_row();
    help_row(ui, &opamp_help(part));
    *part != before
}

/// A loudspeaker.
fn speaker(ui: &mut Ui, id: ComponentId, impedance: &mut f64) -> bool {
    ui.label("Impedance");
    let before = *impedance;
    egui::ComboBox::from_id_salt(("speaker", id))
        .selected_text(format_value(*impedance, "Ω"))
        .show_ui(ui, |ui| {
            for z in dunbrec_core::SPEAKER_IMPEDANCES {
                ui.selectable_value(impedance, z, format_value(z, "Ω"));
            }
        });
    ui.end_row();
    help_row(
        ui,
        "A loudspeaker, simulated as a resistance and a small coil \
         inductance. While the circuit runs, the power it receives is \
         shown beside it.\n\n\
         A real speaker should not have DC across it. If there is a DC \
         voltage, connect the speaker through a capacitor.",
    );
    *impedance != before
}

/// Which chip a microcontroller is. Both have the same pins, so the wiring
/// stays.
fn chip_choice(ui: &mut Ui, id: ComponentId, chip: &mut Chip) -> bool {
    let before = *chip;
    ui.label("Chip");
    egui::ComboBox::from_id_salt(("chip", id))
        .width(CONTROL_WIDTH)
        .selected_text(chip.name())
        .show_ui(ui, |ui| {
            for each in Chip::ALL {
                let about = format!(
                    "{}: {} KB of flash, {} KB of RAM",
                    each.name(),
                    each.flash_bytes() / 1024,
                    each.sram_bytes() / 1024
                );
                ui.selectable_value(chip, each, about);
            }
        });
    ui.end_row();
    *chip != before
}

/// The button that picks a compiled program. True if one was picked.
fn browse_for_hex(ui: &mut Ui, firmware: &mut String) -> bool {
    let mut changed = false;
    // One control to a row, so that none is cut off in
    // a narrow panel.
    ui.label("");
    if ui
        .button("Browse…")
        .on_hover_text("Choose an Intel HEX file")
        .clicked()
        && let Some(path) = rfd::FileDialog::new()
            .add_filter("Intel HEX", &["hex", "ihx"])
            .add_filter("All files", &["*"])
            .pick_file()
    {
        *firmware = path.display().to_string();
        changed = true;
    }
    ui.end_row();
    changed
}

const ABOUT_7805: &str = "7805: holds OUT at 5 V above GND and supplies up to about 1.5 \
     A. IN must be 7 to 35 V.\n\n\
     The output current is limited, and the limit is lower when \
     there is a large voltage across the chip. Heating is not \
     simulated.\n\n\
     Add 330 nF at IN and 100 nF at OUT.";

const ABOUT_LM317: &str = "LM317: holds OUT at 1.25 V above ADJ. Connect R1 from OUT to \
     ADJ, and R2 from ADJ to ground. The output is then 1.25 V × (1 \
     + R2 / R1) + 50 µA × R2.\n\n\
     R1 is usually 240 Ω, which also draws the 4 mA the chip needs \
     in order to regulate. IN must be about 2 V above OUT. Heating \
     is not simulated.";

const ABOUT_LM386: &str = "LM386 audio power amplifier, with a single 4 to 12 V supply.\n\n\
     The gain is 20. Connect 10 µF between pins G1 and G8 to raise \
     it to 200. For a gain in between, add a resistor in series \
     with that capacitor.\n\n\
     The output rests at half the supply voltage, so connect the \
     speaker through a capacitor (e.g. 220 µF). Input signals are \
     measured from ground. A capacitor from BYP to ground keeps out \
     supply noise.";

const ABOUT_TLC555: &str = "CMOS version of the 555, 2 to 15 V supply, with the \
     same pins.\n\n\
     The output goes high (to VCC) when TRIG falls below 1/3 VCC. It goes low (to \
     GND) when THR rises above CTRL, which sits at 2/3 VCC. While the output is low, \
     DIS is shorted to GND.\n\n\
     RESET below about 1.1 V forces the output low. If you do not use RESET, connect \
     it to VCC.\n\n\
     It takes far less supply current than the NE555, and its inputs draw nothing. \
     Its output can supply much less current.";

const ABOUT_LM393: &str = "One of the two comparators in an LM393. It needs a supply \
     on V+ and V−, 2 to 36 V.\n\n\
     The output only pulls down: it connects to V− while the − input is above the + \
     input, and otherwise lets go. Connect a resistor, such as 10 kΩ, from the output \
     to a positive voltage to get a high level.\n\n\
     It answers in about 0.3 µs. Input voltage limits, input current and offset are \
     not simulated.";

const ABOUT_555: &str = "Bipolar NE555, 4.5 to 16 V supply.\n\n\
     The output goes high (VCC − 1.4 V) when TRIG falls below \
     1/3 VCC. It goes low when THR rises above CTRL, which sits \
     at 2/3 VCC. While the output is low, DIS is shorted to \
     GND.\n\n\
     RESET below 0.7 V forces the output low. If you do not use \
     RESET, connect it to VCC.";

fn key(id: ComponentId, field: &str) -> String {
    format!("{}:{field}", id.0)
}

fn parse_pwl(text: &str) -> Option<Vec<(f64, f64)>> {
    let mut points = Vec::new();
    for pair in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let mut it = pair.split_whitespace();
        let t = parse_eng(it.next()?).ok()?;
        let v = parse_eng(it.next()?).ok()?;
        if it.next().is_some() {
            return None;
        }
        points.push((t, v));
    }
    let rising = points.windows(2).all(|w| w[1].0 > w[0].0);
    (!points.is_empty() && rising).then_some(points)
}

/// The most stations an antenna can be given.
const MOST_STATIONS: usize = 8;

/// The languages a demo program comes in, and what to call them.
const DEMO_LANGUAGES: &[(SourceLanguage, &str)] = &[
    (SourceLanguage::Cpp, "Arduino"),
    (SourceLanguage::Asm, "assembly"),
];

/// Width of the controls under a microcontroller's firmware field.
const CONTROL_WIDTH: f32 = 140.0;

/// The name of the built-in program a firmware setting selects, if it does.
fn builtin_demo(firmware: &str) -> Option<&str> {
    firmware
        .trim()
        .strip_prefix(dunbrec_mcu::firmware::BUILTIN_PREFIX)
}

/// The firmware reference that selects the source called `name`: its path,
/// for a file, and `source:<name>` for a source kept inside the schematic.
fn source_reference(name: &str) -> String {
    if crate::project::is_file_source(name) {
        name.to_string()
    } else {
        format!("{SOURCE_PREFIX}{name}")
    }
}

/// The name of the source a firmware reference selects, if it selects one.
fn source_name(firmware: &str) -> Option<String> {
    let reference = firmware.trim();
    match reference.strip_prefix(SOURCE_PREFIX) {
        Some(name) => Some(name.trim().to_string()),
        None => crate::project::is_file_source(reference).then(|| reference.to_string()),
    }
}

pub(crate) fn kind_name(kind: &ComponentKind) -> &'static str {
    match kind {
        ComponentKind::Ground => "Ground",
        ComponentKind::Junction => "Junction",
        ComponentKind::Resistor { .. } => "Resistor",
        ComponentKind::Lamp { .. } => "Lamp",
        ComponentKind::Buzzer { .. } => "Buzzer",
        ComponentKind::DcMotor { .. } => "DC motor",
        ComponentKind::Ldr { .. } => "Light-dependent resistor",
        ComponentKind::Thermistor { .. } => "NTC thermistor",
        ComponentKind::Fuse { .. } => "Fuse",
        ComponentKind::Capacitor { .. } => "Capacitor",
        ComponentKind::Inductor { .. } => "Inductor",
        ComponentKind::VariableCapacitor { .. } => "Variable capacitor",
        ComponentKind::Antenna { .. } => "Antenna",
        ComponentKind::Earphone { .. } => "Crystal earphone",
        ComponentKind::VoltageSource { .. } => "Voltage source",
        ComponentKind::CurrentSource { .. } => "Current source",
        ComponentKind::Diode { .. } => "Diode",
        ComponentKind::Scr => "SCR (thyristor)",
        ComponentKind::Triac => "Triac",
        ComponentKind::BridgeRectifier => "Bridge rectifier",
        ComponentKind::Tl431 => "Adjustable shunt regulator",
        ComponentKind::Subcircuit(_) => "SPICE subcircuit part",
        ComponentKind::Bjt {
            polarity: Polarity::N,
            ..
        } => "NPN transistor",
        ComponentKind::Bjt { .. } => "PNP transistor",
        ComponentKind::Mosfet {
            polarity: Polarity::N,
            ..
        } => "N-channel MOSFET",
        ComponentKind::Mosfet { .. } => "P-channel MOSFET",
        ComponentKind::Jfet {
            polarity: Polarity::N,
            ..
        } => "N-channel JFET",
        ComponentKind::Jfet { .. } => "P-channel JFET",
        ComponentKind::Switch {
            momentary: true, ..
        } => "Push button",
        ComponentKind::Switch { .. } => "Switch",
        ComponentKind::MultiSwitch {
            form: SwitchForm::Spdt,
            ..
        } => "SPDT switch",
        ComponentKind::MultiSwitch {
            form: SwitchForm::Dpst,
            ..
        } => "DPST switch",
        ComponentKind::MultiSwitch { .. } => "DPDT switch",
        ComponentKind::Relay {
            form: dunbrec_core::RelayForm::Spdt,
            ..
        } => "SPDT relay",
        ComponentKind::Relay { .. } => "DPDT relay",
        ComponentKind::Potentiometer { .. } => "Potentiometer",
        ComponentKind::Transformer {
            centre_tapped: false,
            ..
        } => "Transformer",
        ComponentKind::Transformer { .. } => "Centre-tapped transformer",
        ComponentKind::OptoCoupler { .. } => "Opto-coupler",
        ComponentKind::Vcvs { .. } => "Voltage-controlled voltage source",
        ComponentKind::Vccs { .. } => "Voltage-controlled current source",
        ComponentKind::Ccvs { .. } => "Current-controlled voltage source",
        ComponentKind::Cccs { .. } => "Current-controlled current source",
        ComponentKind::Gate { .. } => "Logic gate",
        ComponentKind::Inverter { .. } => "Inverter (NOT)",
        ComponentKind::DFlipFlop { .. } => "D flip-flop",
        ComponentKind::Counter4 { .. } => "4-bit counter",
        ComponentKind::Clock { .. } => "Clock",
        ComponentKind::LogicSwitch { .. } => "Logic switch",
        ComponentKind::LogicLed => "Logic LED",
        ComponentKind::Led { .. } => "LED",
        ComponentKind::LedBar { .. } => "LED bar display",
        ComponentKind::SevenSegment { .. } => "7-segment display",
        ComponentKind::RgbLed { .. } => "RGB LED",
        ComponentKind::DipSwitch { .. } => "DIP switch",
        ComponentKind::FourDigit { .. } => "4-digit 7-segment display",
        ComponentKind::Mcu {
            chip: Chip::Atmega328p,
            ..
        } => "Microcontroller (ATmega328P)",
        ComponentKind::Mcu {
            chip: Chip::Atmega168,
            ..
        } => "Microcontroller (ATmega168)",
        ComponentKind::OpAmp { .. } => "Operational amplifier",
        ComponentKind::Timer555 => "NE555 timer",
        ComponentKind::Tlc555 => "CMOS 555 timer",
        ComponentKind::Lm393 => "Comparator",
        ComponentKind::Lm386 => "Audio power amplifier",
        ComponentKind::Lm7805 | ComponentKind::Lm317 | ComponentKind::Regulator { .. } => {
            "Voltage regulator"
        }
        ComponentKind::Electrolytic { .. } => "Electrolytic capacitor",
        ComponentKind::Connector { form, .. } => crate::connectors::name(*form),
        ComponentKind::Speaker { .. } => "Loudspeaker",
        ComponentKind::Microphone { .. } => "Electret microphone",
        ComponentKind::Cd4066 { .. } => "CD4066 analog switch",
        ComponentKind::Hc4051 { .. } => "Analog multiplexer",
        ComponentKind::Uln2003 => "Darlington array",
        ComponentKind::Max7219 { .. } => "LED display driver",
        ComponentKind::Hc595 => "Shift register",
        ComponentKind::LogicIc { part } => match part {
            LogicIc::Hc165 => "Shift register",
            LogicIc::Hc138 => "Decoder",
            LogicIc::Cd4511 => "Seven-segment decoder",
            LogicIc::Hc151 | LogicIc::Hc157 => "Multiplexer",
            LogicIc::Hc14 => "Schmitt-trigger inverters",
        },
    }
}

/// A description under a part's fields, wrapped to the width of a control.
fn help_row(ui: &mut Ui, text: &str) {
    ui.label("");
    ui.vertical(|ui| {
        ui.set_max_width(CONTROL_WIDTH);
        ui.add(egui::Label::new(RichText::new(text).small().weak()).wrap());
    });
    ui.end_row();
}

/// What the properties panel says about an op-amp.
fn opamp_help(part: &str) -> String {
    let about = match part {
        "TL072" => {
            "One of the two amplifiers in a TL072. Its FET inputs draw almost no current. \
             Gain-bandwidth is 3 MHz and slew rate 13 V/µs. Good for audio preamplifiers \
             and tone controls. The output reaches to within about 1.5 V of the supplies."
        }
        "LM358" => {
            "One of the two amplifiers in an LM358, made for a single supply. Its inputs \
             work down to V−, and its output goes from V− to about 1.5 V below V+. \
             Gain-bandwidth is 0.7 MHz and slew rate 0.3 V/µs. Each input gives out about \
             20 nA. The real chip pulls current in only weakly when its output is near \
             V−; the model does not show this."
        }
        "NE5532" => {
            "One of the two amplifiers in an NE5532, a low-noise audio op-amp. \
             Gain-bandwidth is 10 MHz and slew rate 9 V/µs, and it can drive 600 Ω. Each \
             input draws about 200 nA. Internal diodes keep the two inputs within 0.6 V of \
             each other. The output reaches to within about 2 V of the supplies. Noise is \
             not simulated."
        }
        _ => {
            "A general-purpose op-amp, simulated with the Boyle macromodel, which includes \
             the input transistors. Gain-bandwidth is 1 MHz and slew rate 0.5 V/µs. The \
             output current is limited, and the output reaches to within about 1 to 2 V of \
             the supplies."
        }
    };
    format!("{about} Connect V+ and V− to a supply (e.g. ±15 V).")
}

/// What to know about a transformer whose whole secondary has the inductance
/// `secondary` (H).
fn transformer_note(secondary: f64, centre_tapped: bool) -> String {
    let ratio = if centre_tapped {
        "The turns ratio and secondary values are for the whole secondary, S1 to S2. Each \
         half gives half that voltage."
    } else {
        "A ratio of 10:1 steps the voltage down, and 1:10 steps it up."
    };
    format!(
        "{ratio}\n\n\
         Secondary inductance: {}.\n\n\
         The dots mark the ends that are in phase. The transformer passes no DC, and its \
         core never saturates. Connect each side to ground.\n\n\
         Coupling can be up to 1, but values above 0.9999 are treated as 0.9999. The \
         current listed and probed is the primary current.",
        format_value(secondary, "H")
    )
}

/// The color of an LED part, and what that means for wiring it. True if it
/// was changed.
fn led_color(ui: &mut Ui, id: ComponentId, color: &mut LedColor) -> bool {
    ui.label("Color");
    let before = *color;
    egui::ComboBox::from_id_salt(("led", id))
        .selected_text(color.name())
        .show_ui(ui, |ui| {
            for c in LedColor::ALL {
                ui.selectable_value(color, c, c.name());
            }
        });
    ui.end_row();
    help_row(
        ui,
        &format!(
            "Drops about {} V when lit. Always use a series resistor: about {} Ω from a 5 V \
             supply.",
            color.forward_voltage(),
            color.resistor_from_5v()
        ),
    );
    *color != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pwl_parsing() {
        assert_eq!(
            parse_pwl("0 0, 1m 5, 2m 0"),
            Some(vec![(0.0, 0.0), (1e-3, 5.0), (2e-3, 0.0)])
        );
        assert_eq!(parse_pwl("0 0, 0 1"), None, "times must rise");
        assert_eq!(parse_pwl("0"), None);
        assert_eq!(parse_pwl(""), None);
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::RunWithContext as _;

    /// A description that does not wrap makes the panel far wider than its
    /// fields, and the end of every line is cut off.
    #[test]
    fn no_part_is_wider_than_a_narrow_panel() {
        const NARROW: f32 = 300.0;
        for entry in crate::library::palette() {
            let mut schematic = Schematic::default();
            let kind = (entry.make)();
            crate::library::ensure_model(&mut schematic, &kind);
            let id = schematic.add_component(kind, Default::default());
            let part = schematic.component(id).cloned().expect("just added");
            let mut properties = Properties::default();
            let context = egui::Context::default();
            let mut width = 0.0;
            // A grid takes a few frames to settle on its column widths.
            for _ in 0..4 {
                let _ = context.run(egui::RawInput::default(), |context| {
                    egui::Area::new(egui::Id::new("panel")).show(context, |ui| {
                        ui.set_max_width(NARROW);
                        properties.component(ui, &schematic, &part);
                        width = ui.min_rect().width();
                    });
                });
            }
            assert!(width <= NARROW, "{}: {width} wide", entry.name);
        }
    }
}
