//! Learn > Calculators: the small sums of electronics (Ohm's law, a voltage divider, an LED's
//! resistor, time constants, the resistor color code, series and parallel), in a tab of the
//! central area beside the circuits, with a list of calculators on the left. Typed values take engineering notation (`4k7`, `10u`, `2.2M`). The sums are in
//! `dunbrec_core::calc`; this file only asks for the figures and writes the answers.

use dunbrec_core::calc::{self, CalcError};
use dunbrec_core::units::{format_value, parse_eng};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};

/// The calculators, as listed on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Ohm,
    Divider,
    Led,
    TimeConstant,
    ColorCode,
    CapacitorCode,
    SeriesParallel,
}

impl Tab {
    /// Each with a name, and a line on what it is for.
    const ALL: [(Tab, &'static str, &'static str); 7] = [
        (
            Tab::Ohm,
            "Ohm's law",
            "Voltage, current, resistance and power: fill in any two.",
        ),
        (
            Tab::Divider,
            "Voltage divider",
            "The output of two resistors, with or without a load.",
        ),
        (
            Tab::Led,
            "LED resistor",
            "The resistor that keeps an LED to the current you want.",
        ),
        (
            Tab::TimeConstant,
            "RC and RL",
            "Time constant, cutoff and rise time of a resistor with a capacitor or inductor.",
        ),
        (
            Tab::ColorCode,
            "Color code",
            "Read a resistor's bands, or find the bands for a value.",
        ),
        (
            Tab::CapacitorCode,
            "Capacitor code",
            "Read the number printed on a capacitor, or find the number for a value.",
        ),
        (
            Tab::SeriesParallel,
            "Series and parallel",
            "The total of resistors joined end to end or side by side.",
        ),
    ];
}

/// What was typed in one box.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Typed {
    Blank,
    Value(f64),
    Bad,
}

fn typed(text: &str) -> Typed {
    if text.trim().is_empty() {
        Typed::Blank
    } else {
        parse_eng(text).map_or(Typed::Bad, Typed::Value)
    }
}

/// The answers, each a name and a value to show large, or why there are none.
type Answer = Result<Vec<(&'static str, String)>, String>;

/// Read the boxes of a calculator that needs every one of them.
fn all_of<const N: usize>(boxes: &[(&str, &String); N]) -> Result<[f64; N], String> {
    let mut out = [0.0; N];
    for (slot, (name, text)) in out.iter_mut().zip(boxes) {
        match typed(text) {
            Typed::Value(v) => *slot = v,
            Typed::Blank => return Err(format!("Type the {name}.")),
            Typed::Bad => return Err(format!("The {name} is not a value, such as 4k7 or 10u.")),
        }
    }
    Ok(out)
}

fn said(e: CalcError) -> String {
    e.to_string()
}

/// The widest the content grows, so that lines stay short enough to read.
pub(crate) const CONTENT_WIDTH: f32 = 760.0;
/// The width of the list on the left.
const LIST_WIDTH: f32 = 200.0;

/// The calculators' state: which one, and what is typed in each.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Calculators {
    /// The tab is open in the central area (it follows the dock's tab).
    pub open: bool,
    tab: Tab,
    ohm: [String; 4],
    divider: [String; 4],
    led: [String; 3],
    time: [String; 2],
    inductor: bool,
    /// The colors chosen for the first, second and third digit bands and the multiplier.
    bands: [usize; 4],
    /// How many bands the resistor has: 3, 4 or 5.
    band_count: usize,
    tolerance: usize,
    ohms_text: String,
    /// The code typed in the capacitor calculator, and a value to find the code for.
    cap_code: String,
    cap_value: String,
    list: Vec<String>,
}

impl Default for Calculators {
    fn default() -> Self {
        Self {
            open: false,
            tab: Tab::default(),
            ohm: Default::default(),
            divider: Default::default(),
            led: ["5".into(), "2".into(), "20m".into()],
            time: Default::default(),
            inductor: false,
            bands: [4, 7, 0, 2],
            band_count: 4,
            tolerance: 6,
            ohms_text: String::new(),
            cap_code: "104K".into(),
            cap_value: String::new(),
            list: vec![String::new(), String::new()],
        }
    }
}

impl Calculators {
    /// Open on `name` (`ohm`, `divider`, `led`, `rc`, `color`, `color3`, `color5` or `list`) with example figures
    /// typed in, for the screenshots. False if there is no such calculator.
    pub(crate) fn demo(&mut self, name: &str) -> bool {
        let fill = |to: &mut [String], with: &[&str]| {
            for (slot, text) in to.iter_mut().zip(with) {
                (*text).clone_into(slot);
            }
        };
        match name {
            "ohm" => {
                self.tab = Tab::Ohm;
                fill(&mut self.ohm, &["5", "", "330", ""]);
            }
            "divider" => {
                self.tab = Tab::Divider;
                fill(&mut self.divider, &["9", "10k", "4k7", "10k"]);
            }
            "led" => self.tab = Tab::Led,
            "rc" => {
                self.tab = Tab::TimeConstant;
                fill(&mut self.time, &["10k", "100n"]);
            }
            "color" => {
                self.tab = Tab::ColorCode;
                self.ohms_text = "2k2".into();
            }
            "color3" | "color5" => {
                self.tab = Tab::ColorCode;
                self.band_count = if name == "color3" { 3 } else { 5 };
                self.ohms_text = "4k99".into();
            }
            "cap" => {
                self.tab = Tab::CapacitorCode;
                self.cap_value = "47n".into();
            }
            "list" => {
                self.tab = Tab::SeriesParallel;
                self.list = ["100", "220", "4k7"].map(String::from).to_vec();
            }
            _ => return false,
        }
        self.open = true;
        true
    }

    /// Fill the tab: the list of calculators and the one chosen.
    pub(crate) fn show_tab(&mut self, ui: &mut Ui) {
        tighten(ui);
        egui::Panel::left("calc_list")
            .resizable(false)
            .exact_size(LIST_WIDTH)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("calc_list_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(8.0);
                        for (tab, name, about) in Tab::ALL {
                            let on = self.tab == tab;
                            let text = RichText::new(name).size(15.0).strong();
                            if ui.selectable_label(on, text).clicked() {
                                self.tab = tab;
                            }
                            ui.label(RichText::new(about).weak().small());
                            ui.add_space(8.0);
                        }
                    });
            });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(8.0);
                    // Room is left at the right for the scroll bar.
                    ui.set_max_width(CONTENT_WIDTH.min((ui.available_width() - 30.0).max(0.0)));
                    let (_, name, about) = Tab::ALL
                        .iter()
                        .copied()
                        .find(|t| t.0 == self.tab)
                        .unwrap_or(Tab::ALL[0]);
                    ui.heading(name);
                    ui.label(RichText::new(about).weak());
                    ui.add_space(12.0);
                    match self.tab {
                        Tab::Ohm => self.ohm_tab(ui),
                        Tab::Divider => self.divider_tab(ui),
                        Tab::Led => self.led_tab(ui),
                        Tab::TimeConstant => self.time_tab(ui),
                        Tab::ColorCode => self.color_tab(ui),
                        Tab::CapacitorCode => self.capacitor_tab(ui),
                        Tab::SeriesParallel => self.list_tab(ui),
                    }
                });
        });
    }

    fn ohm_tab(&mut self, ui: &mut Ui) {
        let mut shown = None;
        ui.columns(2, |cols| {
            cols[0].label(RichText::new("Fill in any two").strong());
            boxes(
                &mut cols[0],
                &mut self.ohm,
                &["Voltage (V)", "Current (A)", "Resistance (Ω)", "Power (W)"],
            );
            let [v, i, r, p] = &self.ohm;
            let answer = (|| -> Answer {
                let [v, i, r, p] = [v, i, r, p].map(|t| typed(t));
                if [v, i, r, p].contains(&Typed::Bad) {
                    return Err("One box is not a value, such as 4k7 or 10u.".into());
                }
                let some = |t: Typed| match t {
                    Typed::Value(x) => Some(x),
                    _ => None,
                };
                let o = calc::ohms_law(some(v), some(i), some(r), some(p)).map_err(said)?;
                shown = Some(o);
                Ok(vec![
                    ("Voltage", format_value(o.volts, "V")),
                    ("Current", format_value(o.amps, "A")),
                    ("Resistance", format_value(o.ohms, "Ω")),
                    ("Power", format_value(o.watts, "W")),
                ])
            })();
            answers(&mut cols[1], answer);
        });
        ui.add_space(14.0);
        crate::lessons::ohm(ui, shown);
    }

    fn divider_tab(&mut self, ui: &mut Ui) {
        let mut shown = None;
        ui.columns(2, |cols| {
            cols[0].label(
                RichText::new("R1 runs from the input to the output, R2 from the output to ground")
                    .strong(),
            );
            boxes(
                &mut cols[0],
                &mut self.divider,
                &[
                    "Input voltage (V)",
                    "R1 (Ω)",
                    "R2 (Ω)",
                    "Load across R2 (Ω, if any)",
                ],
            );
            let [vin, r1, r2, load] = &self.divider;
            let answer = (|| -> Answer {
                let [vin, r1, r2] = all_of(&[("input voltage", vin), ("R1", r1), ("R2", r2)])?;
                let load = match typed(load) {
                    Typed::Blank => None,
                    Typed::Value(l) => Some(l),
                    Typed::Bad => return Err("The load is not a value, such as 4k7.".into()),
                };
                let d = calc::divider(vin, r1, r2, load).map_err(said)?;
                let mut lines = vec![
                    ("Output", format_value(d.out, "V")),
                    ("Share of the input", format!("{:.1} %", d.ratio * 100.0)),
                    ("Current drawn", format_value(d.amps, "A")),
                ];
                if load.is_some() {
                    let free = calc::divider(vin, r1, r2, None).map_err(said)?;
                    lines.push(("Without the load", format_value(free.out, "V")));
                }
                shown = Some(crate::lessons::DividerFigures {
                    vin,
                    r1,
                    r2,
                    load,
                    out: d.out,
                });
                Ok(lines)
            })();
            answers(&mut cols[1], answer);
        });
        ui.add_space(14.0);
        crate::lessons::divider(ui, shown);
    }

    fn led_tab(&mut self, ui: &mut Ui) {
        let mut shown = None;
        ui.columns(2, |cols| {
            cols[0].label(
                RichText::new("A red LED drops about 2 V, green 2.2 V, blue and white 3 V")
                    .strong(),
            );
            boxes(
                &mut cols[0],
                &mut self.led,
                &["Supply (V)", "LED drop (V)", "Current wanted (A)"],
            );
            let [supply, drop, amps] = &self.led;
            let answer = (|| -> Answer {
                let [s, f, i] =
                    all_of(&[("supply", supply), ("LED drop", drop), ("current", amps)])?;
                let l = calc::led_resistor(s, f, i).map_err(said)?;
                shown = Some(crate::lessons::LedFigures {
                    supply: s,
                    forward: f,
                    wanted: i,
                    ohms: l.standard,
                    amps: l.amps,
                });
                Ok(vec![
                    ("Exact value", format_value(l.ohms, "Ω")),
                    (
                        "Use (next standard value up)",
                        format_value(l.standard, "Ω"),
                    ),
                    ("Current with that", format_value(l.amps, "A")),
                    (
                        if l.watts > 0.25 {
                            "Resistor power: more than a quarter-watt part"
                        } else {
                            "Resistor power: a quarter-watt part is enough"
                        },
                        format_value(l.watts, "W"),
                    ),
                ])
            })();
            answers(&mut cols[1], answer);
        });
        ui.add_space(14.0);
        crate::lessons::led(ui, shown);
    }

    fn time_tab(&mut self, ui: &mut Ui) {
        let mut shown = None;
        ui.columns(2, |cols| {
            cols[0].horizontal(|ui| {
                ui.radio_value(&mut self.inductor, false, "Resistor and capacitor");
                ui.radio_value(&mut self.inductor, true, "Resistor and inductor");
            });
            let second = if self.inductor {
                "Inductance (H)"
            } else {
                "Capacitance (F)"
            };
            boxes(&mut cols[0], &mut self.time, &["Resistance (Ω)", second]);
            let [r, x] = &self.time;
            let answer = (|| -> Answer {
                let [r, x] = all_of(&[("resistance", r), ("value", x)])?;
                let t = if self.inductor {
                    calc::rl(r, x)
                } else {
                    calc::rc(r, x)
                }
                .map_err(said)?;
                shown = Some(crate::lessons::TimeFigures {
                    ohms: r,
                    value: x,
                    inductor: self.inductor,
                    tau: t.tau,
                    cutoff: t.cutoff,
                });
                Ok(vec![
                    ("Time constant", format_value(t.tau, "s")),
                    ("Cutoff (−3 dB)", format_value(t.cutoff, "Hz")),
                    ("Rise from 10 % to 90 %", format_value(t.rise, "s")),
                    ("Settled to 1 % after", format_value(t.tau * 4.6, "s")),
                ])
            })();
            answers(&mut cols[1], answer);
        });
        ui.add_space(14.0);
        if let Some(f) = shown {
            crate::lessons::time_row(ui, f);
            ui.add_space(10.0);
            response_picture(ui, f.cutoff, !f.inductor);
            ui.add_space(10.0);
        }
        crate::lessons::time_notes(ui, shown);
    }

    fn color_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Number of bands").strong());
            for n in [3, 4, 5] {
                ui.radio_value(&mut self.band_count, n, n.to_string());
            }
        });
        let about = match self.band_count {
            3 => "Two digits and a multiplier. With no tolerance band, a resistor is ±20 %.",
            4 => {
                "Two digits, a multiplier and a tolerance. Gold and silver multipliers mean ×0.1 and ×0.01."
            }
            _ => "Three digits, a multiplier and a tolerance: precision resistors.",
        };
        ui.label(RichText::new(about).weak());
        ui.add_space(10.0);
        ui.label(RichText::new("From the bands to the value").strong());
        ui.add_space(4.0);
        let digit_count = if self.band_count == 5 { 3 } else { 2 };
        let has_tolerance = self.band_count >= 4;
        let multiplier = match self.bands[3] {
            10 => -1,
            11 => -2,
            n => n as i8,
        };
        let tolerance = if has_tolerance {
            calc::TOLERANCES[self.tolerance].1
        } else {
            calc::NO_TOLERANCE
        };
        let digits: Vec<u8> = self.bands[..digit_count].iter().map(|&d| d as u8).collect();
        let tolerance_color = match calc::TOLERANCES[self.tolerance].0 {
            "gold" => 10,
            "silver" => 11,
            name => calc::COLORS.iter().position(|c| *c == name).unwrap_or(0),
        };
        let percent = |share: f64| format!("±{} %", (share * 100_000.0).round() / 1000.0);
        let times = |power: i32| format!("×{}", format_value(10f64.powi(power), ""));
        let mut bands: Vec<crate::lessons::Band<'static>> = ["1st digit", "2nd digit", "3rd digit"]
            .into_iter()
            .zip(self.bands)
            .take(digit_count)
            .map(|(name, color)| (color, name, color.to_string()))
            .collect();
        bands.push((self.bands[3], "Multiplier", times(i32::from(multiplier))));
        if has_tolerance {
            bands.push((tolerance_color, "Tolerance", percent(tolerance)));
        }
        crate::lessons::color_resistor(ui, &bands, has_tolerance);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("1st");
            color_box(ui, "band0", &mut self.bands[0], 0..10);
            ui.label("2nd");
            color_box(ui, "band1", &mut self.bands[1], 0..10);
            if digit_count == 3 {
                ui.label("3rd");
                color_box(ui, "band2", &mut self.bands[2], 0..10);
            }
            ui.label("Multiplier");
            color_box(ui, "multiplier", &mut self.bands[3], 0..12);
            if has_tolerance {
                ui.label("Tolerance");
                let names: Vec<_> = calc::TOLERANCES.iter().map(|t| t.0).collect();
                egui::ComboBox::from_id_salt("tolerance")
                    .selected_text(names[self.tolerance])
                    .show_ui(ui, |ui| {
                        for (n, name) in names.iter().enumerate() {
                            ui.selectable_value(&mut self.tolerance, n, *name);
                        }
                    });
            }
        });
        let answer = calc::read_bands(&digits, multiplier, tolerance)
            .map_err(said)
            .map(|b| {
                let tolerance = if has_tolerance {
                    percent(b.tolerance)
                } else {
                    format!("{} (no band)", percent(b.tolerance))
                };
                vec![
                    ("Resistance", format_value(b.ohms, "Ω")),
                    ("Tolerance", tolerance),
                ]
            });
        answers_row(ui, answer);
        ui.add_space(8.0);
        ui.label(RichText::new("From a value to the bands").strong());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Resistance (Ω)");
            ui.add(
                egui::TextEdit::singleline(&mut self.ohms_text)
                    .hint_text("4k7")
                    .desired_width(120.0),
            );
        });
        let found = (|| -> Result<(Vec<u8>, i8), String> {
            let [ohms] = all_of(&[("resistance", &self.ohms_text)])?;
            calc::bands_for(ohms, digit_count).map_err(said)
        })();
        match found {
            Ok((digits, m)) => {
                let color_of = match m {
                    -1 => 10,
                    -2 => 11,
                    m => m as usize,
                };
                let names = ["1st digit", "2nd digit", "3rd digit"];
                let mut found: Vec<crate::lessons::Band> = digits
                    .iter()
                    .zip(names)
                    .map(|(&d, name)| (usize::from(d), name, d.to_string()))
                    .collect();
                found.push((color_of, "Multiplier", times(i32::from(m))));
                // A four-band resistor is usually gold (±5 %), a five-band one brown (±1 %).
                match self.band_count {
                    4 => found.push((10, "Tolerance", percent(0.05))),
                    5 => found.push((1, "Tolerance", percent(0.01))),
                    _ => {}
                }
                crate::lessons::color_resistor(ui, &found, has_tolerance);
                let spoken: Vec<String> = found.iter().map(|b| color_name(b.0)).collect();
                ui.label(RichText::new(spoken.join(", ")).size(16.0).strong());
            }
            Err(why) => {
                ui.label(RichText::new(why).weak());
            }
        }
    }

    fn capacitor_tab(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new(
                "Small capacitors are marked with a number: two digits and a power of ten, in                  picofarads (pF). A letter after it is the tolerance.",
            )
            .weak(),
        );
        ui.add_space(10.0);
        ui.label(RichText::new("From the code to the value").strong());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Code");
            ui.add(
                egui::TextEdit::singleline(&mut self.cap_code)
                    .hint_text("104K")
                    .desired_width(90.0),
            );
        });
        crate::lessons::capacitor_disc(ui, &self.cap_code);
        let answer = calc::read_cap_code(&self.cap_code).map_err(said).map(|c| {
            vec![
                ("Capacitance", format_value(c.farads, "F")),
                ("Worked out as", c.working),
                (
                    "Tolerance",
                    c.tolerance
                        .map_or("none printed".to_owned(), |(letter, text)| {
                            format!("{letter}: {text}")
                        }),
                ),
            ]
        });
        answers_row(ui, answer);
        ui.add_space(8.0);
        ui.label(RichText::new("From a value to the code").strong());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Capacitance (F)");
            ui.add(
                egui::TextEdit::singleline(&mut self.cap_value)
                    .hint_text("100n")
                    .desired_width(120.0),
            );
        });
        let found = all_of(&[("capacitance", &self.cap_value)])
            .and_then(|[farads]| calc::cap_code_for(farads).map_err(said));
        match found {
            Ok((code, exact)) => {
                let typed_value = parse_eng(&self.cap_value).unwrap_or(exact);
                let mut lines = vec![("Code", code)];
                if (exact - typed_value).abs() > typed_value * 1e-6 {
                    lines.push(("That code stands for", format_value(exact, "F")));
                }
                answers_row(ui, Ok(lines));
            }
            Err(why) => answers_row(ui, Err(why)),
        }
    }

    fn list_tab(&mut self, ui: &mut Ui) {
        let mut shown: Option<Vec<f64>> = None;
        ui.columns(2, |cols| {
            cols[0].label(RichText::new("Resistances").strong());
            let mut remove = None;
            egui::Grid::new("calc_list_boxes")
                .num_columns(3)
                .spacing([10.0, 6.0])
                .show(&mut cols[0], |ui| {
                    for (n, text) in self.list.iter_mut().enumerate() {
                        ui.label(format!("R{}", n + 1));
                        value_edit(ui, text, "4k7");
                        if ui
                            .add_enabled(
                                n >= 2,
                                egui::Button::new(egui_phosphor::regular::X).small(),
                            )
                            .on_hover_text("Remove this one")
                            .clicked()
                        {
                            remove = Some(n);
                        }
                        ui.end_row();
                    }
                });
            if let Some(n) = remove {
                self.list.remove(n);
            }
            if cols[0]
                .button(format!("{} Add another", egui_phosphor::regular::PLUS))
                .clicked()
            {
                self.list.push(String::new());
            }
            let answer = (|| -> Answer {
                let mut values = Vec::new();
                for text in &self.list {
                    match typed(text) {
                        Typed::Value(v) if v >= 0.0 => values.push(v),
                        Typed::Blank => {}
                        _ => return Err(format!("“{text}” is not a value, such as 4k7.")),
                    }
                }
                if values.len() < 2 {
                    return Err("Type at least two values.".into());
                }
                let lines = vec![
                    ("In series", format_value(calc::series(&values), "Ω")),
                    ("In parallel", format_value(calc::parallel(&values), "Ω")),
                ];
                shown = Some(values);
                Ok(lines)
            })();
            answers(&mut cols[1], answer);
        });
        ui.add_space(14.0);
        crate::lessons::parallel(ui, shown.as_deref());
    }
}

pub(crate) fn color_name(index: usize) -> String {
    match index {
        10 => "gold".to_owned(),
        11 => "silver".to_owned(),
        i => calc::COLORS[i].to_owned(),
    }
}

/// One box for typing a value, red while it is not one.
fn value_edit(ui: &mut Ui, text: &mut String, hint: &str) {
    let bad = typed(text) == Typed::Bad;
    let edit = egui::TextEdit::singleline(text).hint_text(hint);
    let edit = if bad {
        edit.text_color(Color32::from_rgb(225, 70, 70))
    } else {
        edit
    };
    ui.add_sized([140.0, 24.0], edit);
}

/// A column of labelled boxes for typing values.
fn boxes<const N: usize>(ui: &mut Ui, texts: &mut [String; N], labels: &[&str; N]) {
    ui.add_space(6.0);
    egui::Grid::new(("calc_boxes", N))
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            for (text, label) in texts.iter_mut().zip(labels) {
                ui.label(*label);
                value_edit(ui, text, "");
                ui.end_row();
            }
        });
}

/// The answers, large with their names above, or what is missing.
fn answers(ui: &mut Ui, answer: Answer) {
    egui::Frame::group(ui.style())
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 4.0).max(0.0));
            ui.set_min_height(90.0);
            match answer {
                Ok(lines) => {
                    for (name, value) in lines {
                        ui.label(RichText::new(name).weak().small());
                        ui.label(RichText::new(value).size(18.0).strong());
                        ui.add_space(4.0);
                    }
                }
                Err(why) => {
                    ui.label(RichText::new(why).weak());
                }
            }
        });
}

/// The answers side by side in one short row, for where there is little height.
fn answers_row(ui: &mut Ui, answer: Answer) {
    egui::Frame::group(ui.style())
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 4.0).max(0.0));
            match answer {
                Ok(lines) => {
                    ui.horizontal_wrapped(|ui| {
                        for (name, value) in lines {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(name).weak().small());
                                ui.label(RichText::new(value).size(17.0).strong());
                            });
                            ui.add_space(24.0);
                        }
                    });
                }
                Err(why) => {
                    ui.label(RichText::new(why).weak());
                }
            }
        });
}

/// The color a band is drawn in.
pub(crate) fn swatch(index: usize) -> Color32 {
    const COLORS: [(u8, u8, u8); 12] = [
        (20, 20, 20),
        (120, 70, 30),
        (210, 40, 40),
        (240, 130, 30),
        (240, 220, 40),
        (50, 160, 60),
        (50, 90, 210),
        (150, 70, 200),
        (140, 140, 140),
        (245, 245, 245),
        (212, 175, 55),
        (192, 192, 192),
    ];
    let (r, g, b) = COLORS[index.min(11)];
    Color32::from_rgb(r, g, b)
}

/// A drop-down of band colors, each with its color behind its name.
fn color_box(ui: &mut Ui, id: &str, chosen: &mut usize, range: std::ops::Range<usize>) {
    let light = matches!(*chosen, 3 | 4 | 5 | 8 | 9 | 10 | 11);
    egui::ComboBox::from_id_salt(id)
        .selected_text(
            RichText::new(color_name(*chosen))
                .background_color(swatch(*chosen))
                .color(if light {
                    Color32::BLACK
                } else {
                    Color32::WHITE
                }),
        )
        .show_ui(ui, |ui| {
            for i in range {
                ui.selectable_value(chosen, i, color_name(i));
            }
        });
}

/// The calculators sit a little smaller and closer than the rest of the program: text about a
/// tenth smaller and less space between things.
pub(crate) fn tighten(ui: &mut Ui) {
    let style = ui.style_mut();
    for font in style.text_styles.values_mut() {
        font.size *= 0.9;
    }
    style.spacing.item_spacing *= 0.8;
    style.spacing.button_padding *= 0.8;
    style.spacing.interact_size.y *= 0.9;
    // Fractional sizes are expected now; the debug build would flag each one.
    #[cfg(debug_assertions)]
    {
        style.debug.show_unaligned = false;
    }
}

// ------------------------------------------------------ pictures ---

/// Room for a picture of `size`, and a painter for it.
pub(crate) fn canvas(ui: &mut Ui, size: egui::Vec2) -> (Rect, Painter) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    (rect, ui.painter_at(rect))
}

/// A resistor drawn as a zigzag from `a` to `b`, with plain leads at each end.
pub(crate) fn zigzag(p: &Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let d = b - a;
    let len = d.length();
    let dir = d / len;
    let normal = vec2(-dir.y, dir.x);
    let lead = len * 0.2;
    let body = len - 2.0 * lead;
    let mut points = vec![a, a + dir * lead];
    let teeth = 6;
    for k in 0..teeth {
        let along = lead + body * (k as f32 + 0.5) / teeth as f32;
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        points.push(a + dir * along + normal * 7.0 * side);
    }
    points.push(b - dir * lead);
    points.push(b);
    p.add(egui::Shape::line(points, stroke));
}

pub(crate) fn ground(p: &Painter, at: Pos2, stroke: Stroke) {
    p.line_segment([at, at + vec2(0.0, 8.0)], stroke);
    for (k, half) in [14.0, 9.0, 4.0].into_iter().enumerate() {
        let y = at.y + 8.0 + 5.0 * k as f32;
        p.line_segment(
            [Pos2::new(at.x - half, y), Pos2::new(at.x + half, y)],
            stroke,
        );
    }
}

pub(crate) fn dot(p: &Painter, at: Pos2, color: Color32) {
    p.circle_filled(at, 3.5, color);
}

pub(crate) fn label(p: &Painter, at: Pos2, align: Align2, text: &str, color: Color32) {
    p.text(at, align, text, FontId::proportional(12.5), color);
}

/// The gain of a first-order filter against frequency, two decades either side of its cutoff.
fn response_picture(ui: &mut Ui, cutoff: f64, low_pass: bool) {
    let ink = ui.visuals().text_color();
    let note = ui.visuals().weak_text_color();
    let width = CONTENT_WIDTH.min(ui.available_width()).max(300.0);
    let (rect, p) = canvas(ui, vec2(width, 260.0));
    let plot = Rect::from_min_max(rect.min + vec2(60.0, 10.0), rect.max - vec2(14.0, 34.0));
    p.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.0_f32, note),
        egui::StrokeKind::Inside,
    );
    let (db_top, db_bottom) = (3.0_f64, -40.0_f64);
    let x_of = |decades: f64| plot.left() + plot.width() * ((decades + 2.0) / 4.0) as f32;
    let y_of = |db: f64| plot.top() + plot.height() * ((db_top - db) / (db_top - db_bottom)) as f32;
    // Grid: every 10 dB, and each decade.
    for db in [0.0, -10.0, -20.0, -30.0] {
        let y = y_of(db);
        p.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(0.5_f32, note),
        );
        label(
            &p,
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            &format!("{db:.0} dB"),
            note,
        );
    }
    for k in -2..=2 {
        let x = x_of(f64::from(k));
        p.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(0.5_f32, note),
        );
        let f = cutoff * 10f64.powi(k);
        let align = if k == 2 {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        label(
            &p,
            Pos2::new(x, plot.bottom() + 6.0),
            align,
            &format_value(f, "Hz"),
            note,
        );
    }
    let gain = |decades: f64| {
        let ratio = 10f64.powf(decades);
        let power = if low_pass {
            1.0 / (1.0 + ratio * ratio)
        } else {
            ratio * ratio / (1.0 + ratio * ratio)
        };
        (10.0 * power.log10()).max(db_bottom)
    };
    let points: Vec<Pos2> = (0..=200)
        .map(|k| {
            let decades = -2.0 + 4.0 * f64::from(k) / 200.0;
            Pos2::new(x_of(decades), y_of(gain(decades)))
        })
        .collect();
    p.add(egui::Shape::line(
        points,
        Stroke::new(2.2_f32, ui.visuals().selection.bg_fill),
    ));
    let corner = Pos2::new(x_of(0.0), y_of(-3.0103));
    dot(&p, corner, ink);
    label(
        &p,
        corner + vec2(10.0, -6.0),
        Align2::LEFT_BOTTOM,
        &format!("−3 dB at {}", format_value(cutoff, "Hz")),
        ink,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calculators() -> Calculators {
        Calculators::default()
    }

    #[test]
    fn typed_values_take_engineering_notation() {
        assert_eq!(typed("4k7"), Typed::Value(4700.0));
        assert_eq!(typed("  "), Typed::Blank);
        assert_eq!(typed("abc"), Typed::Bad);
    }

    #[test]
    fn the_window_starts_shut_with_an_led_worked_example_filled_in() {
        let c = calculators();
        assert!(!c.open);
        assert_eq!(c.led, ["5", "2", "20m"]);
    }

    #[test]
    fn a_calculator_that_needs_every_box_says_which_is_missing() {
        let (a, b) = ("5".to_owned(), String::new());
        assert_eq!(
            all_of(&[("supply", &a), ("current", &b)]),
            Err("Type the current.".to_owned())
        );
    }
}
