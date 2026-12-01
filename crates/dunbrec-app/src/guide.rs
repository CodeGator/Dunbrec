//! Help > User guide: a window with the contents at the left and the guide
//! beside it. It is built into the program, ends with the list of keys, and is
//! to be kept in step with the program.

use std::collections::HashMap;

use egui::{Align, Layout, RichText, ScrollArea, TextureHandle, Ui, Vec2, vec2};

/// The window's title, which also identifies it.
const TITLE: &str = "Dunbrec user guide";
/// The width of the list of contents (points).
const CONTENTS: f32 = 220.0;
/// The title of the last section, the keys.
const KEYS: &str = "Keyboard and mouse";

/// A picture under a section, from the README's own.
struct Picture {
    name: &'static str,
    png: &'static [u8],
}

macro_rules! picture {
    ($name:literal) => {
        Picture {
            name: $name,
            png: include_bytes!(concat!("../../../docs/images/", $name, ".png")),
        }
    };
}

struct Section {
    title: &'static str,
    /// Paragraphs; one starting with "• " is an item of a list.
    text: &'static [&'static str],
    pictures: &'static [Picture],
}

const GUIDE: &[Section] = &[
    Section {
        title: "Getting started",
        text: &[
            "Dunbrec is a toolbox for circuit designers: draw a circuit, run it, and watch it \
             work with virtual instruments. Press F1 at any time for this guide.",
            "All work belongs to a project. With no project open, the Projects screen offers New \
             project… and Open project…, and lists recent projects, which you can search, sort, \
             rename or remove from the list.",
            "A new project gets a folder of its own unless you untick that choice. Dunbrec does \
             not reopen anything by itself when it starts.",
            "To try something that already works, open a project and choose File > Open \
             example…. Examples are grouped by category, each with a line saying what it shows. \
             Open one, press Run, and change it as you like.",
        ],
        pictures: &[],
    },
    Section {
        title: "The window",
        text: &[
            "The menu bar and toolbar are at the top. The palette of parts and the project's \
             files are at the left, the schematic is in the middle with a tab for each open \
             circuit, the properties of what is selected are at the right, and the checks and \
             values are below.",
            "Panels can be dragged to other places or closed. View > Panels shows them again, \
             and View > Reset layout puts everything back.",
            "File > Settings… chooses a light or dark theme, a text size that makes everything \
             larger, and a size for the menus and toolbar alone.",
        ],
        pictures: &[],
    },
    Section {
        title: "Projects and files",
        text: &[
            "The Project panel lists the project's circuit files and program files. Use + Add, \
             or right-click in it, to make a new circuit or add files that exist already. A new \
             program file is made from the properties of the chip that is to run it.",
            "Right-click a file to rename it, remove it from the project, delete it (it goes to \
             the Recycle Bin) or show it in its folder. A program file can also be given to a \
             chip.",
            "A new circuit, or a new program file, asks at once to be saved into the project: \
             choose Save, or Not now to decide later. Save with Ctrl+S. Building and running \
             save first.",
            "Program files are read, written and deleted only inside the project folder. A file \
             no chip runs is listed greyed at the bottom, and can still be edited.",
        ],
        pictures: &[],
    },
    Section {
        title: "Drawing a circuit",
        text: &[
            "• Place a part: click it in the palette and then click on the schematic, or drag it \
             there. The tool stays, so you can place more.",
            "• Find a part: click a heading in the palette to open or close it (Dunbrec \
             remembers which are open), or type in the search box, which also knows other names \
             and uses, such as battery, coil, chip or radio. Enter picks the first match.",
            "• Turn it: R rotates and X mirrors, both the part being placed and a selection.",
            "• Wire: click a pin to start a wire and click another pin or a wire to finish it. \
             Holding Ctrl wires for as long as the key is held.",
            "• Join crossing wires with a junction (J, or Junction under Tools). Wires that only \
             cross are not joined.",
            "• Name a net with a label (L). Nets with the same name are joined, however far \
             apart.",
            "• Change a value in the Properties panel. Values may be written like 4k7, 10u or \
             2.2M.",
            "Give a circuit a ground, found under Sources and ground: voltages are measured from \
             it. The Checks panel lists what is wrong, and pins joined to nothing are circled.",
        ],
        pictures: &[],
    },
    Section {
        title: "Parts",
        text: &[
            "The palette groups the parts. Select a placed part to read in Properties how to use \
             it; many parts say how they must be wired.",
            "• Sources and ground: ground; voltage, sine, pulse and current sources; and the              antenna (see Radio circuits).",
            "• Passive: resistors, potentiometers, capacitors (fixed and variable), inductors              and transformers.",
            "• Switches and relays: double-click a switch to flip it, also while running; a push              button is pressed for as long as the mouse is held on it. The CD4066 analog switch              is here too.",
            "• Relays: current in the coil (A1 and A2, either way round) moves each common              contact, C, from NC to NO. Choose a 5, 12 or 24 V coil in Properties. It pulls in              at three quarters of that voltage, holds until it falls to a tenth, and takes a few              milliseconds to move; while it is pulled in its coil is filled with colour. Put a              diode across the coil, cathode to the positive end, or switching it off makes a              spike of hundreds of volts. A 5 V coil takes about 70 mA, more than a              microcontroller pin can give: use a transistor. Not simulated: contact bounce and              latching relays. A DC transfer analysis shows where a relay pulls in, but not that              it holds on below that.",
            "• Diodes and Transistors: generic parts and some real ones.",
            "• LEDs and displays: LEDs, a bar and number displays. An LED needs a resistor in              series.",
            "• Sound: a loudspeaker, which shows the power reaching it but makes no sound; an              electret microphone, which hears a sine wave and is powered through a resistor; and              a crystal earphone.",
            "• Amplifiers: the 741, TL072 and NE5532 op-amps (one triangle is one amplifier,              also of a chip that holds two) and the LM386 audio amplifier.",
            "• Voltage regulators: the 7805 and LM317.",
            "• Timers and clocks: the 555 timer and a clock.",
            "• Digital: gates, an inverter, a flip-flop, a counter, logic switches and logic              LEDs.",
            "• Microcontrollers: the ATmega328P of an Arduino Uno or Nano.",
            "• Controlled sources: the four ideal controlled sources.",
        ],
        pictures: &[],
    },
    Section {
        title: "Running a circuit",
        text: &[
            "Press Run, or Space. Pause, Stop and Restart are in the toolbar while it runs. You \
             can flip switches, move potentiometers and change values as it goes; rewiring \
             starts the simulation again.",
            "Speed chooses how much of the circuit's time passes in a second of yours. Auto \
             suits the oscilloscope. If a circuit takes longer to simulate than the speed \
             allows, the toolbar says what share of it is reached.",
            "When stopped, the steady (DC) voltages can be shown on the schematic: see the \
             Simulate menu. The Values panel lists voltages and currents.",
        ],
        pictures: &[],
    },
    Section {
        title: "Instruments",
        text: &[
            "Open instruments from the Instruments menu or the toolbar. To connect an input, \
             press its Probe button and then click a wire or pin.",
            "• Oscilloscope: four channels. Choose the time per division and each channel's \
             volts per division; AC hides a steady level. The trigger can be Auto, Normal or \
             Single. Each channel shows its peak-to-peak, average and RMS voltage and its \
             frequency.",
            "• Multimeter: DC or AC volts between its probe and COM (ground if COM is not \
             connected), or amps through the part you click.",
            "• Function generator: drives a voltage source that you have placed.",
            "• Logic analyser: eight channels of digital signals.",
            "Pop out moves an instrument into a window of its own, which can leave the main \
             window; Instruments > Dock all instruments brings them back.",
        ],
        pictures: &[picture!("oscilloscope"), picture!("logic")],
    },
    Section {
        title: "Analyses",
        text: &[
            "• Bode plotter: gain and phase against frequency, worked out around the circuit's \
             DC operating point. Connect its output probe and choose the source.",
            "• DC transfer: sweeps a source and plots an output.",
            "• Curve tracer: the characteristic curves of a diode, transistor or MOSFET, tested \
             by itself.",
        ],
        pictures: &[],
    },
    Section {
        title: "Microcontrollers",
        text: &[
            "Place an ATmega328P (Arduino). It is powered at 5 V by itself. In Properties, give \
             it a program: a new Arduino sketch or assembly file, a demo, or a .hex file \
             compiled elsewhere (in the Arduino IDE: Sketch > Export Compiled Binary, and take \
             the file without “with_bootloader”).",
            "Program files open beside the circuit. They are built when you press Run, or with \
             Build. Sketches need the Arduino command-line tool and its AVR core: install them \
             with “winget install ArduinoSA.CLI” and then “arduino-cli core install \
             arduino:avr”. Assembly needs nothing else.",
            "Not simulated: SPI, I²C, EEPROM, the watchdog and receiving on the serial port.",
        ],
        pictures: &[picture!("arduino")],
    },
    Section {
        title: "Debugging and serial output",
        text: &[
            "Instruments > MCU debugger sets breakpoints (click beside a line), starts paused at \
             reset, steps one instruction at a time, and shows registers and memory.",
            "Instruments > Serial monitor shows what each microcontroller sends on its TX pin, \
             D1.",
        ],
        pictures: &[],
    },
    Section {
        title: "Radio circuits",
        text: &[
            "Open the Crystal radio example, press Run, select the variable capacitor and drag \
             its Setting in Properties. Beside the earphone the pitch and strength of what \
             reaches it appear: 500 Hz at about 0.30, 800 Hz at 0.07 and 300 Hz at 0.70. \
             There is no sound.",
            "• Antenna: there are no radio waves to catch, so it makes up its stations, up to \
             eight of them at up to 100 MHz, and Properties lists them. Its other end is ground. It looks like 200 pF in series \
             with 25 Ω, which detunes a circuit joined straight to it: couple it through a \
             small capacitor, about 30 pF.",
            "• Variable capacitor: the tuning knob, 15 to 365 pF unless changed.",
            "• Coils: give an inductor the Resistance of its wire, a few ohms. Without any, a \
             tuned circuit is sharper than a real one.",
            "• Detector: the 1N34A germanium diode, under Diodes, works on signals far weaker \
             than a silicon diode needs.",
            "• Crystal earphone: put about 47 kΩ across it.",
            "A radio runs far slower than real time, often a hundred times or more, because \
             every cycle of the carrier is worked out. Allow a second or two before the \
             earphone shows anything, and after turning the knob. On the oscilloscope, \
             1 µs a division shows the carrier and 1 ms a division the audio. The Bode \
             plotter can use the antenna as its input to show how a circuit tunes.",
        ],
        pictures: &[],
    },
    Section {
        title: "Parts list",
        text: &[
            "File > Parts list… lists what the circuit in front is built from: how many of each \
             part, their designators and their values or types. Parts that are alike share a \
             line.",
            "Print… opens the list in your web browser and brings up its print box, where you \
             choose a printer or save a PDF. If the box does not appear, press Ctrl+P there.",
            "• Not parts to buy: voltage and current sources, controlled sources, clocks, logic \
             switches and logic LEDs are listed apart. Ground symbols and junctions are left out.",
            "• Chips: two TL072 or NE5532 op-amps count as one chip, which holds two amplifiers. \
             Logic gates, flip-flops and counters are listed by what they do, not as chips.",
            "• Left out: switch positions, where a potentiometer or variable capacitor is turned, \
             and ratings such as wattage and voltage, which Dunbrec does not record.",
        ],
        pictures: &[],
    },
    Section {
        title: "Importing and exporting",
        text: &[
            "File > Import SPICE netlist… and Import KiCad schematic… bring in other designs. \
             They are drawn with wires if there are up to 60 parts, and otherwise joined by net \
             labels. KiCad's own arrangement is not kept.",
            "File > Export SPICE netlist… writes the circuit for other simulators. Logic parts, \
             microcontrollers, 555 timers and CD4066 switches cannot be exported. A relay is \
             exported with its contacts at rest: they do not move there. For now, Dunbrec \
             cannot import its own export if it holds a chip such as an op-amp.",
        ],
        pictures: &[],
    },
    Section {
        title: "The assistant",
        text: &[
            "The assistant is optional: it answers questions about the circuit and programs, and \
             can suggest changes. Show it with View > Panels.",
            "In Settings, choose Ollama (a model on your own computer), Claude (with your API \
             key, kept in the Windows Credential Manager) or Claude Code (your own \
             installation and sign-in). Your question and the circuit are sent to the one you \
             choose.",
            "Enter sends; Shift+Enter starts a new line. Nothing changes until you press Apply \
             on a suggestion, and Undo takes an applied change back.",
        ],
        pictures: &[],
    },
    Section {
        title: "Updates",
        text: &[
            "Help > Check for updates… asks whether a newer Dunbrec has been released, and \
             offers its download page. Dunbrec asks only when you do, and installs nothing \
             itself.",
        ],
        pictures: &[],
    },
];

/// The guide's window and where the reader is in it.
#[derive(Default)]
pub struct Guide {
    pub open: bool,
    /// A section chosen in the contents, until it has been scrolled to.
    wanted: Option<usize>,
    /// The section being read.
    reading: usize,
    pictures: HashMap<&'static str, TextureHandle>,
}

/// Every section's title, the keys last.
fn titles() -> impl Iterator<Item = &'static str> {
    GUIDE.iter().map(|s| s.title).chain([KEYS])
}

impl Guide {
    /// Open the window, in front of any other.
    pub fn bring_up(&mut self, ctx: &egui::Context) {
        self.open = true;
        let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::new(TITLE));
        ctx.move_to_top(layer);
    }

    /// Draw the window, if it is open. `keys` are the shortcuts and what they
    /// do.
    pub fn show(&mut self, ctx: &egui::Context, keys: &[(&str, &str)]) {
        if !self.open {
            return;
        }
        let screen = ctx.content_rect();
        // Large, for reading, with room around it where there is any.
        let size = vec2(
            (screen.width() - 80.0).clamp(360.0, 920.0),
            (screen.height() - 120.0).max(260.0),
        );
        let mut open = true;
        egui::Window::new(TITLE)
            .open(&mut open)
            .collapsible(false)
            .default_size(size)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(screen.center())
            .show(ctx, |ui| {
                let row = ui.available_size().max(vec2(360.0, 200.0));
                ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Min), |ui| {
                    ui.set_height(row.y);
                    ui.vertical(|ui| {
                        ui.set_width(CONTENTS);
                        self.contents(ui, row.y);
                    });
                    ui.separator();
                    ui.vertical(|ui| self.text(ui, row.y, keys));
                });
            });
        self.open = open;
    }

    fn contents(&mut self, ui: &mut Ui, height: f32) {
        ui.label(RichText::new("Contents").strong().size(16.0));
        ui.add_space(4.0);
        ScrollArea::vertical()
            .id_salt("guide-contents")
            .max_height(height - 28.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, title) in titles().enumerate() {
                    let text = RichText::new(title).size(14.5);
                    if ui.selectable_label(self.reading == i, text).clicked() {
                        self.wanted = Some(i);
                    }
                }
            });
    }

    fn text(&mut self, ui: &mut Ui, height: f32, keys: &[(&str, &str)]) {
        ScrollArea::vertical()
            .id_salt("guide-text")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // A margin before the window's edge and the scroll bar.
                ui.set_max_width(ui.available_width() - 14.0);
                // The section being read is the last whose title has reached
                // the top.
                let top = ui.clip_rect().top() + 40.0;
                let mut reading = 0;
                for (i, title) in titles().enumerate() {
                    let heading = ui.label(RichText::new(title).strong().size(19.0));
                    if heading.rect.top() <= top {
                        reading = i;
                    }
                    if self.wanted == Some(i) {
                        heading.scroll_to_me(Some(Align::TOP));
                        self.wanted = None;
                    }
                    ui.add_space(4.0);
                    match GUIDE.get(i) {
                        Some(section) => self.section(ui, section),
                        None => key_list(ui, keys),
                    }
                    ui.add_space(18.0);
                }
                // So that the last sections can be brought to the top too.
                ui.add_space(height * 0.7);
                self.reading = reading;
            });
    }

    fn section(&mut self, ui: &mut Ui, section: &Section) {
        for paragraph in section.text {
            ui.label(RichText::new(*paragraph).size(14.5));
            ui.add_space(5.0);
        }
        for picture in section.pictures {
            self.picture(ui, picture);
            ui.add_space(6.0);
        }
    }

    /// A picture no wider than the text, read when first shown.
    fn picture(&mut self, ui: &mut Ui, picture: &Picture) {
        let texture = self.pictures.entry(picture.name).or_insert_with(|| {
            // Smoothed, as it is shown smaller than it is.
            let smooth =
                egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            ui.ctx()
                .load_texture(picture.name, decode(picture.png), smooth)
        });
        let full: Vec2 = texture.size_vec2();
        let width = full.x.min(ui.available_width());
        let size = full * (width / full.x.max(1.0));
        ui.add(egui::Image::new((texture.id(), size)));
    }
}

fn decode(png: &[u8]) -> egui::ColorImage {
    let image = image::load_from_memory(png)
        .map(|i| i.to_rgba8())
        .unwrap_or_default();
    let size = [image.width() as usize, image.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

fn key_list(ui: &mut Ui, keys: &[(&str, &str)]) {
    egui::Grid::new("guide-keys")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (key, what) in keys {
                ui.label(RichText::new(*key).monospace().size(13.5));
                ui.label(RichText::new(*what).size(14.5));
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_has_text_and_a_title_of_its_own() {
        let mut all: Vec<&str> = titles().collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        for section in GUIDE {
            assert!(!section.text.is_empty(), "{}", section.title);
        }
    }

    #[test]
    fn the_pictures_can_be_read() {
        let pictures: Vec<&Picture> = GUIDE.iter().flat_map(|s| s.pictures).collect();
        assert_eq!(pictures.len(), 3);
        for picture in pictures {
            let [width, height] = decode(picture.png).size;
            assert!(width > 800 && height > 500, "{}", picture.name);
        }
    }

    #[test]
    fn the_parts_section_names_every_palette_group() {
        let parts = GUIDE.iter().find(|s| s.title == "Parts").unwrap();
        let text = parts.text.join(" ");
        for (group, _) in crate::library::palette_groups("") {
            assert!(text.contains(group), "{group}");
        }
    }
}
