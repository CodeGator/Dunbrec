//! File > Parts list…: what a circuit is built from, shown in a window and
//! printed through the web browser, which has a preview, a choice of printers
//! and saving as PDF.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use dunbrec_core::units::{format_ratio, format_value};
use dunbrec_core::{ComponentKind as K, Schematic};
use egui::{Align, Layout, RichText, ScrollArea, Ui, vec2};

use crate::bom::{self, Costing, Supplier};
use crate::canvas::value_text;
use crate::dialog::{self, Dialog};
use crate::library;
use crate::properties::kind_name;

/// One line of the list: the parts that are alike.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    /// How many to get: fewer than `parts` where a chip holds several.
    pub quantity: usize,
    /// Their designators, in order.
    pub parts: Vec<String>,
    pub description: String,
    /// The value or type; empty where there is none to give.
    pub value: String,
}

impl Row {
    /// What the line's unit price is remembered by.
    pub(crate) fn key(&self) -> String {
        format!("{}|{}", self.description, self.value)
    }

    /// The link to look the part up at the chosen supplier.
    pub(crate) fn link(&self, costing: &Costing) -> String {
        costing
            .supplier
            .search_url(&bom::search_text(&self.description, &self.value))
    }

    /// What the line costs, if its unit price is known.
    pub(crate) fn cost(&self, costing: &Costing) -> Option<f64> {
        let price = costing.prices.get(&self.key())?;
        Some(price * self.quantity as f64)
    }
}

/// A circuit's parts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct PartsList {
    /// The circuit's name.
    pub circuit: String,
    /// What to buy.
    pub parts: Vec<Row>,
    /// What stands for something outside the circuit, such as its supply, or
    /// exists only in the simulator.
    pub simulation: Vec<Row>,
}

/// What one component adds to the list.
struct Item {
    buy: bool,
    description: &'static str,
    value: String,
    /// How many of it one package holds.
    per_package: usize,
}

/// `None` for what only draws the circuit: grounds and junctions. Settings
/// that change while it is used, such as a switch's position, are left out.
fn item(kind: &K) -> Option<Item> {
    let ohms = |value: f64| format_value(value, "Ω");
    let farads = |value: f64| format_value(value, "F");
    let (description, value) = match kind {
        K::Ground | K::Junction => return None,
        K::Resistor { resistance } | K::Potentiometer { resistance, .. } => {
            (kind_name(kind), ohms(*resistance))
        }
        // How lit or warm it is is a setting; its size is what is bought.
        K::Lamp { voltage, current } => (
            kind_name(kind),
            format!(
                "{}, {}",
                format_value(*voltage, "V"),
                format_value(*current, "A")
            ),
        ),
        K::Buzzer { voltage } => (kind_name(kind), format_value(*voltage, "V")),
        K::DcMotor { resistance, .. } => (kind_name(kind), ohms(*resistance) + " winding"),
        K::Ldr { .. } => (kind_name(kind), ohms(dunbrec_core::LDR_R10) + " at 10 lx"),
        K::Fuse { rating, .. } => (kind_name(kind), format_value(*rating, "A")),
        K::Thermistor { r25, beta } => (
            kind_name(kind),
            format!("{} NTC, B {}", ohms(*r25), format_value(*beta, "")),
        ),
        K::Capacitor { capacitance, .. } | K::Earphone { capacitance } => {
            (kind_name(kind), farads(*capacitance))
        }
        K::VariableCapacitor {
            minimum, maximum, ..
        } => (
            kind_name(kind),
            format!("{} to {}", farads(*minimum), farads(*maximum)),
        ),
        K::Inductor {
            inductance,
            resistance,
            ..
        } => {
            let mut value = format_value(*inductance, "H");
            if *resistance > 0.0 {
                value = format!("{value}, {} wire", ohms(*resistance));
            }
            (kind_name(kind), value)
        }
        K::Antenna { .. } => (kind_name(kind), "long wire".to_string()),
        K::Diode { model }
        | K::Bjt { model, .. }
        | K::Mosfet { model, .. }
        | K::Jfet { model, .. } => (kind_name(kind), model_text(model)),
        K::Relay {
            coil_voltage,
            coil_resistance,
            ..
        } => (
            kind_name(kind),
            format!(
                "{} coil, {}",
                format_value(*coil_voltage, "V"),
                ohms(*coil_resistance)
            ),
        ),
        K::OptoCoupler { ratio } => (
            kind_name(kind),
            format!("{}% transfer ratio", (ratio * 100.0).round()),
        ),
        K::Transformer {
            ratio,
            primary_inductance,
            ..
        } => (
            kind_name(kind),
            format!(
                "{}, {} primary",
                format_ratio(*ratio),
                format_value(*primary_inductance, "H")
            ),
        ),
        K::Speaker { impedance } => (kind_name(kind), ohms(*impedance)),
        K::Electrolytic { .. } => (kind_name(kind), value_text(kind)),
        K::Regulator { part } => (kind_name(kind), part.name().to_string()),
        // What is plugged in is not on the board.
        K::Connector { form, .. } => (kind_name(kind), crate::connectors::size(*form)),
        K::Switch { .. }
        | K::MultiSwitch { .. }
        | K::Microphone { .. }
        | K::DFlipFlop { .. }
        | K::Counter4 { .. }
        | K::Inverter { .. }
        | K::LogicLed
        | K::Scr
        | K::Triac
        | K::BridgeRectifier
        | K::Tl431
        | K::LogicSwitch { .. } => (kind_name(kind), String::new()),
        K::Mcu { chip, .. } => ("Microcontroller", chip.name().to_string()),
        K::DipSwitch { ways, .. } => (kind_name(kind), format!("{ways}-way")),
        K::Subcircuit(part) => (kind_name(kind), part.name.clone()),
        K::Cd4066 { .. } => ("Quad analog switch", value_text(kind)),
        K::Hc4051 { .. } | K::Uln2003 | K::Max7219 { .. } | K::Hc595 | K::LogicIc { .. } => {
            (kind_name(kind), value_text(kind))
        }
        K::Led { .. }
        | K::LedBar { .. }
        | K::SevenSegment { .. }
        | K::RgbLed { .. }
        | K::FourDigit { .. }
        | K::Gate { .. }
        | K::OpAmp { .. }
        | K::Timer555
        | K::Tlc555
        | K::Lm393
        | K::Lm386
        | K::Lm7805
        | K::Lm317
        | K::VoltageSource { .. }
        | K::CurrentSource { .. }
        | K::Clock { .. }
        | K::Vcvs { .. }
        | K::Vccs { .. }
        | K::Ccvs { .. }
        | K::Cccs { .. } => (kind_name(kind), value_text(kind)),
    };
    let buy = !matches!(
        kind,
        K::VoltageSource { .. }
            | K::CurrentSource { .. }
            | K::Clock { .. }
            | K::LogicSwitch { .. }
            | K::LogicLed
            | K::Vcvs { .. }
            | K::Vccs { .. }
            | K::Ccvs { .. }
            | K::Cccs { .. }
    );
    let per_package = match kind {
        K::OpAmp { part } => amplifiers_per_chip(part),
        K::Lm393 => 2,
        _ => 1,
    };
    Some(Item {
        buy,
        description,
        value,
        per_package,
    })
}

/// A model's name, or for Dunbrec's own stand-ins, which no shop sells, what
/// they are.
fn model_text(model: &str) -> String {
    match model {
        library::GENERIC_ZENER => "generic, 5.1 V zener".to_string(),
        library::GENERIC_DIODE
        | library::GENERIC_NPN
        | library::GENERIC_PNP
        | library::GENERIC_NMOS
        | library::GENERIC_PMOS
        | library::GENERIC_NJF
        | library::GENERIC_PJF => "generic".to_string(),
        other => other.to_string(),
    }
}

/// How many op-amps one chip of `part` holds.
fn amplifiers_per_chip(part: &str) -> usize {
    match part.to_ascii_lowercase().as_str() {
        "tl072" | "lm358" | "ne5532" | "ne5532a" | "sa5532" => 2,
        "tl074" => 4,
        _ => 1,
    }
}

/// Where a designator comes: by its letters, then its number, so that R2 comes
/// before R10.
fn order(designator: &str) -> (String, u64, String) {
    let letters = designator.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &designator[letters.len()..];
    let number = if digits.is_empty() {
        0
    } else {
        digits.parse().unwrap_or(u64::MAX)
    };
    (letters.to_ascii_uppercase(), number, designator.to_string())
}

/// "1 part", "2 parts".
fn counted(count: usize, thing: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {thing}{s}")
}

impl PartsList {
    /// The parts of `schematic`, a circuit called `circuit`. Rows come in the
    /// order of their first designator.
    pub(crate) fn of(circuit: &str, schematic: &Schematic) -> Self {
        let mut components: Vec<_> = schematic.components.iter().collect();
        components.sort_by_cached_key(|c| order(&c.designator));

        let mut groups: Vec<(Item, Vec<String>)> = Vec::new();
        let mut found = HashMap::new();
        for c in components {
            let Some(item) = item(&c.kind) else {
                continue;
            };
            // A chip's or model's name is the same in either case; a value is
            // not (mΩ and MΩ).
            let alike = match c.kind {
                K::OpAmp { .. }
                | K::Diode { .. }
                | K::Bjt { .. }
                | K::Mosfet { .. }
                | K::Jfet { .. } => item.value.to_lowercase(),
                _ => item.value.clone(),
            };
            let at = *found
                .entry((item.description, alike))
                .or_insert(groups.len());
            if at == groups.len() {
                groups.push((item, Vec::new()));
            }
            groups[at].1.push(c.designator.clone());
        }

        let mut list = PartsList {
            circuit: circuit.to_string(),
            ..Default::default()
        };
        for (item, parts) in groups {
            let mut description = item.description.to_string();
            if item.per_package > 1 {
                description = format!(
                    "{description} ({}, {} to a chip)",
                    counted(parts.len(), "amplifier"),
                    item.per_package
                );
            }
            let row = Row {
                quantity: parts.len().div_ceil(item.per_package),
                parts,
                description,
                value: item.value,
            };
            if item.buy {
                list.parts.push(row);
            } else {
                list.simulation.push(row);
            }
        }
        list
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.simulation.is_empty()
    }

    /// How many parts there are to buy.
    pub(crate) fn total(&self) -> usize {
        self.parts.iter().map(|r| r.quantity).sum()
    }

    /// What the parts to buy cost, and how many lines have no price (and so
    /// are not in the sum).
    pub(crate) fn cost(&self, costing: &Costing) -> (f64, usize) {
        let mut sum = 0.0;
        let mut unpriced = 0;
        for row in &self.parts {
            match row.cost(costing) {
                Some(c) => sum += c,
                None => unpriced += 1,
            }
        }
        (sum, unpriced)
    }

    /// The sentence that says what it costs; none if nothing is priced.
    pub(crate) fn cost_text(&self, costing: &Costing) -> Option<String> {
        let (sum, unpriced) = self.cost(costing);
        if unpriced == self.parts.len() {
            return None;
        }
        let mut text = format!("Cost: {}", costing.money(sum));
        if unpriced > 0 {
            text.push_str(&format!(" ({} without a price)", counted(unpriced, "line")));
        }
        Some(text)
    }

    /// The page to print. It brings up the browser's print box itself.
    pub(crate) fn html(&self, costing: &Costing) -> String {
        let name = escape(&self.circuit);
        let mut page = format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
             style-src 'unsafe-inline'; script-src '{SCRIPT_HASH}'\">\n\
             <title>Parts list — {name}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n\
             <h1>Parts list</h1>\n<p>{name}</p>\n"
        );
        if self.parts.is_empty() {
            page.push_str("<p>No parts to buy.</p>\n");
        } else {
            table(&mut page, &self.parts, Some(costing));
            page.push_str(&format!(
                "<p>Total: {}</p>\n",
                counted(self.total(), "part")
            ));
            if let Some(cost) = self.cost_text(costing) {
                page.push_str(&format!("<p>{}</p>\n", escape(&cost)));
            }
        }
        if !self.simulation.is_empty() {
            page.push_str(&format!("<h2>{OTHERS}</h2>\n<p>{OTHERS_ARE}</p>\n"));
            table(&mut page, &self.simulation, None);
        }
        page.push_str(&format!(
            "<p class=\"hint\">If the print box does not open, press Ctrl+P.</p>\n\
             <script>{SCRIPT}</script>\n</body>\n</html>\n"
        ));
        page
    }
}

const COLUMNS: [&str; 4] = ["Qty", "Parts", "Description", "Value or type"];
const OTHERS: &str = "Not parts to buy";
const OTHERS_ARE: &str = "Supplies, signals and other items of the simulation.";
/// Shown where a row has no value, or a part no designator.
const NOTHING: &str = "—";

const STYLE: &str = "\
body { font: 12pt 'Segoe UI', sans-serif; margin: 1.5cm; color: #000; background: #fff; }
h1 { font-size: 18pt; margin-bottom: 0; }
h2 { font-size: 14pt; margin-top: 1.5em; margin-bottom: 0; }
table { border-collapse: collapse; width: 100%; table-layout: fixed; }
th:nth-child(1) { width: 8%; }
th:nth-child(2) { width: 22%; }
th:nth-child(3) { width: 26%; }
th, td { border: 1px solid #888; padding: 4px 8px; text-align: left; vertical-align: top; }
td { overflow-wrap: anywhere; }
thead { display: table-header-group; }
tr { break-inside: avoid; }
.hint { color: #555; }
@page { margin: 1.5cm; }
@media print { body { margin: 0; } .hint { display: none; } }
";

/// The page's one script, and its SHA-256, by which the page's policy lets it
/// and nothing else run. Change them together.
const SCRIPT: &str = "addEventListener(\"load\", () => print());";
const SCRIPT_HASH: &str = "sha256-WS1i+QpGr+I/HNtS6OfM25xfHoQbJ35KNKzGT+wBvbc=";

/// The text of a row's four columns.
fn cells(row: &Row) -> [String; 4] {
    let parts: Vec<&str> = row
        .parts
        .iter()
        .map(|p| if p.is_empty() { NOTHING } else { p })
        .collect();
    let value = if row.value.is_empty() {
        NOTHING.to_string()
    } else {
        row.value.clone()
    };
    [
        row.quantity.to_string(),
        parts.join(", "),
        row.description.clone(),
        value,
    ]
}

/// `rows` as a table. With `costing`, it has columns for the unit price and
/// the cost where any is known, and one with the link to the supplier.
fn table(page: &mut String, rows: &[Row], costing: Option<&Costing>) {
    let priced = costing.is_some_and(|c| rows.iter().any(|r| c.prices.contains_key(&r.key())));
    let mut headings: Vec<&str> = COLUMNS.to_vec();
    if priced {
        headings.extend(["Unit price", "Cost"]);
    }
    if let Some(c) = costing {
        headings.push(c.supplier.name());
    }
    page.push_str("<table>\n<thead><tr>");
    for heading in headings {
        page.push_str(&format!("<th>{heading}</th>"));
    }
    page.push_str("</tr></thead>\n<tbody>\n");
    for row in rows {
        page.push_str("<tr>");
        for text in cells(row) {
            page.push_str(&format!("<td>{}</td>", escape(&text)));
        }
        if let Some(c) = costing {
            if priced {
                let price = c.prices.get(&row.key()).map(|p| c.unit_money(*p));
                let cost = row.cost(c).map(|v| c.money(v));
                page.push_str(&format!(
                    "<td>{}</td><td>{}</td>",
                    escape(&price.unwrap_or_else(|| NOTHING.to_string())),
                    escape(&cost.unwrap_or_else(|| NOTHING.to_string()))
                ));
            }
            page.push_str(&format!(
                "<td><a href=\"{}\">Find</a></td>",
                escape(&row.link(c))
            ));
        }
        page.push_str("</tr>\n");
    }
    page.push_str("</tbody>\n</table>\n");
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

// ----------------------------------------------------------- printing ---

/// How the name of every page written to print starts.
const PREFIX: &str = "dunbrec-parts-";
/// A page this old has been read by the browser long since.
const LEFT_BEHIND: Duration = Duration::from_secs(24 * 60 * 60);

/// Open the list's page in the web browser, to be printed there.
pub(crate) fn print(list: &PartsList, costing: &Costing) -> Result<(), String> {
    let page = write_page(&std::env::temp_dir(), &list.html(costing))
        .map_err(|e| format!("The page to print could not be written.\n\n{e}"))?;
    let path = page
        .to_str()
        .ok_or("The temporary folder's name cannot be passed to a web browser.")?;
    webbrowser::open(path).map_err(|e| format!("No web browser could be opened.\n\n{e}"))
}

/// Write `html` to a new file in `dir`. The browser reads it after this
/// returns, so it stays until a later call finds it old.
fn write_page(dir: &Path, html: &str) -> std::io::Result<PathBuf> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    remove_old_pages(dir, SystemTime::now());
    loop {
        let path = dir.join(format!(
            "{PREFIX}{}-{}.html",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        // Never over, or through a link to, a file that is there already.
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(html.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

/// Remove the pages in `dir` that are old at the time `now`.
fn remove_old_pages(dir: &Path, now: SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let ours = name.starts_with(PREFIX) && name.ends_with(".html");
        let file = entry.file_type().is_ok_and(|t| t.is_file());
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|then| now.duration_since(then).is_ok_and(|age| age > LEFT_BEHIND));
        if ours && file && old {
            // What cannot be removed now is tried again next time.
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

// ------------------------------------------------------------- window ---

/// The window's width and the most its list is tall (points), where the screen
/// has room.
const WIDTH: f32 = 900.0;
const HEIGHT: f32 = 640.0;

/// The window, while it is open.
pub(crate) struct PartsListWindow {
    list: PartsList,
    costing: Costing,
    /// What is typed in each line's price box, by the line's key.
    texts: HashMap<String, String>,
}

/// How the window was left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Print,
    Close,
}

impl PartsListWindow {
    pub(crate) fn new(list: PartsList, costing: Costing) -> Self {
        let texts = list
            .parts
            .iter()
            .filter_map(|r| Some((r.key(), costing.prices.get(&r.key())?.to_string())))
            .collect();
        Self {
            list,
            costing,
            texts,
        }
    }

    pub(crate) fn list(&self) -> &PartsList {
        &self.list
    }

    /// The supplier, currency and prices as the user left them.
    pub(crate) fn costing(&self) -> &Costing {
        &self.costing
    }

    /// Draw the window. `None` while it is open.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let screen = ctx.content_rect().size();
        let width = WIDTH.min(screen.x - 80.0).max(dialog::WIDTH);
        let height = HEIGHT.min(screen.y - 240.0).max(120.0);
        // There is nothing to print of an empty circuit.
        let empty = self.list.is_empty();
        let buttons: &[&str] = if empty {
            &["Close"]
        } else {
            &["Print…", "Close"]
        };
        let title = format!("Parts list — {}", self.list.circuit);
        let answer = Dialog {
            id: "parts_list",
            kind: dialog::Kind::Info,
            title: &title,
            buttons,
            default: 0,
            cancel: Some(buttons.len() - 1),
        }
        .show_wide(ctx, width, |ui| {
            ScrollArea::vertical()
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| self.body(ui));
        })?;
        Some(if !empty && answer == 0 {
            Answer::Print
        } else {
            Answer::Close
        })
    }

    fn body(&mut self, ui: &mut Ui) {
        if self.list.is_empty() {
            dialog::paragraph(ui, "This circuit has no parts yet.");
            return;
        }
        if self.list.parts.is_empty() {
            dialog::paragraph(ui, "No parts to buy.");
        } else {
            ui.horizontal(|ui| {
                ui.label("Look parts up at");
                egui::ComboBox::from_id_salt("bom_supplier")
                    .selected_text(self.costing.supplier.name())
                    .show_ui(ui, |ui| {
                        for s in Supplier::ALL {
                            ui.selectable_value(&mut self.costing.supplier, s, s.name());
                        }
                    });
                ui.label("Currency");
                ui.add(egui::TextEdit::singleline(&mut self.costing.currency).desired_width(36.0));
            });
            ui.add_space(8.0);
            self.buy_rows(ui);
            ui.add_space(6.0);
            dialog::paragraph(
                ui,
                &format!("Total: {}", counted(self.list.total(), "part")),
            );
            match self.list.cost_text(&self.costing) {
                Some(cost) => dialog::paragraph(ui, &cost),
                None => dialog::paragraph(ui, "Type a unit price on a line to see what it costs."),
            }
        }
        if !self.list.simulation.is_empty() {
            ui.add_space(14.0);
            ui.label(RichText::new(OTHERS).size(16.0).strong());
            dialog::paragraph(ui, OTHERS_ARE);
            ui.add_space(6.0);
            rows(ui, &self.list.simulation);
        }
    }

    /// The parts to buy: each line with a box for its unit price, what it
    /// costs, and the link to the supplier.
    fn buy_rows(&mut self, ui: &mut Ui) {
        let Self {
            list,
            costing,
            texts,
        } = self;
        let spacing = ui.spacing().item_spacing.x;
        // Room is left for the scroll bar.
        let room = ui.available_width() - 6.0 * spacing - 14.0;
        let (quantity, price, cost, find) = (40.0, 78.0, 66.0, 40.0);
        let rest = room - quantity - price - cost - find;
        let widths = [
            quantity,
            rest * 0.30,
            rest * 0.40,
            rest * 0.30,
            price,
            cost,
            find,
        ];
        let heads = [
            COLUMNS[0],
            COLUMNS[1],
            COLUMNS[2],
            COLUMNS[3],
            "Unit price",
            "Cost",
            "Find",
        ];
        let cell = |ui: &mut Ui, width: f32, add: &mut dyn FnMut(&mut Ui)| {
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                add(ui);
            });
        };
        ui.horizontal_top(|ui| {
            for (width, head) in widths.into_iter().zip(heads) {
                cell(ui, width, &mut |ui| {
                    ui.add(egui::Label::new(RichText::new(head).size(14.5).strong()).wrap());
                });
            }
        });
        for row in &list.parts {
            ui.separator();
            let key = row.key();
            let link = row.link(costing);
            let texts_of = cells(row);
            ui.horizontal_top(|ui| {
                for (i, text) in texts_of.iter().enumerate() {
                    cell(ui, widths[i], &mut |ui| {
                        ui.add(egui::Label::new(RichText::new(text).size(14.5)).wrap());
                    });
                }
                cell(ui, widths[4], &mut |ui| {
                    let typed = texts.entry(key.clone()).or_default();
                    let valid = typed.trim().is_empty() || costing.parse_price(typed).is_some();
                    let mut edit = egui::TextEdit::singleline(typed)
                        .desired_width(widths[4] - 8.0)
                        .hint_text("price");
                    if !valid {
                        edit = edit.text_color(ui.visuals().error_fg_color);
                    }
                    ui.add(edit).on_hover_text("What one costs");
                    // A price that is not one is left as it was.
                    if typed.trim().is_empty() {
                        costing.prices.remove(&key);
                    } else if let Some(p) = costing.parse_price(typed) {
                        costing.prices.insert(key.clone(), p);
                    }
                });
                cell(ui, widths[5], &mut |ui| {
                    let text = row
                        .cost(costing)
                        .map_or(NOTHING.to_string(), |c| costing.money(c));
                    ui.add(egui::Label::new(RichText::new(text).size(14.5)).wrap());
                });
                cell(ui, widths[6], &mut |ui| {
                    ui.hyperlink_to("Find", &link).on_hover_text(&link);
                });
            });
        }
    }
}

/// A table under its headings, long text wrapping within its column.
fn rows(ui: &mut Ui, rows: &[Row]) {
    // Room is left for the scroll bar.
    let room = ui.available_width() - 3.0 * ui.spacing().item_spacing.x - 14.0;
    let quantity = 40.0;
    let rest = room - quantity;
    let widths = [quantity, rest * 0.32, rest * 0.40, rest * 0.28];
    let line = |ui: &mut Ui, texts: [RichText; 4]| {
        ui.horizontal_top(|ui| {
            for (width, text) in widths.into_iter().zip(texts) {
                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    ui.add(egui::Label::new(text).wrap());
                });
            }
        });
    };
    line(ui, COLUMNS.map(|c| RichText::new(c).size(14.5).strong()));
    for row in rows {
        ui.separator();
        line(ui, cells(row).map(|c| RichText::new(c).size(14.5)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RunWithContext as _;
    use dunbrec_core::{GateOp, Point, RelayForm, Waveform};
    use egui::{Context, Event, Key, Modifiers, RawInput};

    /// A circuit with the parts given, under the designators given.
    fn circuit(parts: Vec<(&str, K)>) -> Schematic {
        let mut s = Schematic::default();
        for (i, (designator, kind)) in parts.into_iter().enumerate() {
            let id = s.add_component(kind, Point::new(i as i32 * 20, 0));
            let c = s.components.iter_mut().find(|c| c.id == id).unwrap();
            c.designator = designator.to_string();
        }
        s
    }

    fn resistor(resistance: f64) -> K {
        K::Resistor { resistance }
    }

    fn opamp(part: &str) -> K {
        K::OpAmp {
            part: part.to_string(),
        }
    }

    fn row(quantity: usize, parts: &[&str], description: &str, value: &str) -> Row {
        Row {
            quantity,
            parts: parts.iter().map(|p| p.to_string()).collect(),
            description: description.to_string(),
            value: value.to_string(),
        }
    }

    #[test]
    fn alike_parts_share_a_line_in_the_order_of_their_designators() {
        let s = circuit(vec![
            ("R10", resistor(10e3)),
            ("R2", resistor(10e3)),
            ("R1", resistor(1e-3)),
            ("R3", resistor(1e6)),
            ("", K::Ground),
            ("", K::Junction),
        ]);
        let list = PartsList::of("Test", &s);
        assert_eq!(
            list.parts,
            [
                row(1, &["R1"], "Resistor", "1 mΩ"),
                row(2, &["R2", "R10"], "Resistor", "10 kΩ"),
                row(1, &["R3"], "Resistor", "1 MΩ"),
            ]
        );
        assert!(list.simulation.is_empty());
        assert_eq!(list.total(), 4);
    }

    #[test]
    fn what_exists_for_the_simulation_is_listed_apart() {
        let s = circuit(vec![
            (
                "V1",
                K::VoltageSource {
                    waveform: Waveform::Dc(9.0),
                },
            ),
            ("SW1", K::LogicSwitch { high: true }),
            ("LED1", K::LogicLed),
            (
                "U1",
                K::Gate {
                    op: GateOp::And,
                    delay: 1e-9,
                },
            ),
        ]);
        let list = PartsList::of("Test", &s);
        assert_eq!(list.parts.len(), 1);
        assert_eq!(list.parts[0].description, "Logic gate");
        assert_eq!(list.total(), 1);
        let others: Vec<_> = list.simulation.iter().map(|r| &r.parts[0]).collect();
        assert_eq!(others, ["LED1", "SW1", "V1"]);
        assert_eq!(list.simulation[2].value, "9 V");
        // The switch's position is not part of what it is.
        assert_eq!(list.simulation[1].value, "");
    }

    #[test]
    fn two_amplifiers_of_a_dual_chip_are_one_to_buy() {
        let s = circuit(vec![
            ("U1", opamp("TL072")),
            ("U2", opamp("tl072")),
            ("U3", opamp("TL072")),
            ("U4", opamp("uA741")),
            ("U5", opamp("uA741")),
        ]);
        let list = PartsList::of("Test", &s);
        assert_eq!(
            list.parts,
            [
                row(
                    2,
                    &["U1", "U2", "U3"],
                    "Operational amplifier (3 amplifiers, 2 to a chip)",
                    "TL072"
                ),
                row(2, &["U4", "U5"], "Operational amplifier", "uA741"),
            ]
        );
        assert_eq!(list.total(), 4);
    }

    #[test]
    fn settings_are_left_out_and_stand_in_models_are_not_named() {
        let switch = |closed| K::Switch {
            closed,
            r_on: 0.1,
            r_off: 1e9,
            momentary: false,
        };
        let s = circuit(vec![
            ("S1", switch(true)),
            ("S2", switch(false)),
            (
                "RV1",
                K::Potentiometer {
                    resistance: 10e3,
                    wiper: 0.2,
                },
            ),
            (
                "RV2",
                K::Potentiometer {
                    resistance: 10e3,
                    wiper: 0.9,
                },
            ),
            (
                "D1",
                K::Diode {
                    model: library::GENERIC_ZENER.to_string(),
                },
            ),
            ("K1", K::relay(RelayForm::Spdt, 5.0)),
            ("C1", K::variable_capacitor()),
        ]);
        let list = PartsList::of("Test", &s);
        assert_eq!(
            list.parts,
            [
                row(1, &["C1"], "Variable capacitor", "15 pF to 365 pF"),
                row(1, &["D1"], "Diode", "generic, 5.1 V zener"),
                row(1, &["K1"], "SPDT relay", "5 V coil, 70 Ω"),
                row(2, &["RV1", "RV2"], "Potentiometer", "10 kΩ"),
                row(2, &["S1", "S2"], "Switch", ""),
            ]
        );
    }

    #[test]
    fn every_example_makes_a_list() {
        for example in crate::examples::examples() {
            let s = (example.build)();
            let list = PartsList::of(example.name, &s);
            assert!(!list.is_empty(), "{}", example.name);
            let listed: usize = list
                .parts
                .iter()
                .chain(&list.simulation)
                .map(|r| r.parts.len())
                .sum();
            let drawn = s
                .components
                .iter()
                .filter(|c| !matches!(c.kind, K::Ground | K::Junction))
                .count();
            assert_eq!(listed, drawn, "{}", example.name);
        }
    }

    #[test]
    fn names_from_a_circuit_file_cannot_add_to_the_page() {
        let s = circuit(vec![(
            "<img src=x>",
            K::Diode {
                model: "\"&'</td><script>alert(1)</script>".to_string(),
            },
        )]);
        let page = PartsList::of("</title><script>bad()</script>", &s).html(&Costing::default());
        assert_eq!(page.matches("<script>").count(), 1);
        assert!(page.contains(&format!("<script>{SCRIPT}</script>")));
        assert!(!page.contains("<img"));
        assert!(page.contains("&lt;img src=x&gt;"));
        assert!(page.contains("&quot;&amp;&#39;&lt;/td&gt;"));
        assert!(page.contains(SCRIPT_HASH));
    }

    #[test]
    fn the_page_holds_both_tables_and_the_total() {
        let s = circuit(vec![
            ("R1", resistor(1e3)),
            (
                "V1",
                K::VoltageSource {
                    waveform: Waveform::Dc(5.0),
                },
            ),
        ]);
        let page = PartsList::of("Divider", &s).html(&Costing::default());
        for text in ["Divider", "Total: 1 part<", OTHERS, "<td>1 kΩ</td>"] {
            assert!(page.contains(text), "{text}");
        }
        assert_eq!(page.matches("<table>").count(), 2);
    }

    #[test]
    fn a_priced_list_adds_up_and_says_what_has_no_price() {
        let s = circuit(vec![
            ("R1", resistor(1e3)),
            ("R2", resistor(1e3)),
            ("R3", resistor(2e3)),
            (
                "C1",
                K::Capacitor {
                    capacitance: 1e-6,
                    initial_voltage: None,
                },
            ),
        ]);
        let list = PartsList::of("Test", &s);
        let mut costing = Costing::default();
        assert_eq!(list.cost_text(&costing), None);
        costing.prices.insert("Resistor|1 kΩ".to_string(), 0.10);
        assert_eq!(
            list.parts[1].cost(&costing).map(|c| (c * 100.0).round()),
            Some(20.0)
        );
        let (sum, unpriced) = list.cost(&costing);
        assert!((sum - 0.20).abs() < 1e-9 && unpriced == 2);
        assert_eq!(
            list.cost_text(&costing).as_deref(),
            Some("Cost: $0.20 (2 lines without a price)")
        );
        costing.prices.insert("Resistor|2 kΩ".to_string(), 0.5);
        costing.prices.insert("Capacitor|1 µF".to_string(), 1.0);
        assert_eq!(list.cost_text(&costing).as_deref(), Some("Cost: $1.70"));
    }

    #[test]
    fn the_page_links_each_line_to_the_supplier_and_shows_prices() {
        let s = circuit(vec![("R1", resistor(1e3)), ("U1", opamp("TL072"))]);
        let list = PartsList::of("Test", &s);
        let mut costing = Costing::default();
        let page = list.html(&costing);
        assert!(page.contains("<th>Mouser</th>"));
        assert!(page.contains("href=\"https://www.mouser.com/c/?q=Resistor%201%20k%CE%A9\""));
        assert!(page.contains("q=TL072\""));
        assert!(!page.contains("Unit price"));
        costing.prices.insert("Resistor|1 kΩ".to_string(), 0.1);
        costing.supplier = Supplier::Lcsc;
        let page = list.html(&costing);
        assert!(page.contains("<th>Unit price</th><th>Cost</th>"));
        assert!(page.contains("<td>$0.10</td><td>$0.10</td>"));
        assert!(page.contains("Cost: $0.10 (1 line without a price)"));
        assert!(page.contains("https://www.lcsc.com/search?q=TL072"));
    }

    #[test]
    fn each_page_is_a_new_file_and_old_ones_are_removed() {
        let dir = std::env::temp_dir().join(format!("dunbrec-print-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let other = dir.join("notes.html");
        std::fs::write(&other, "mine").unwrap();
        let first = write_page(&dir, "one").unwrap();
        let second = write_page(&dir, "two").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "two");
        remove_old_pages(&dir, SystemTime::now());
        assert!(first.exists() && second.exists());
        remove_old_pages(&dir, SystemTime::now() + 2 * LEFT_BEHIND);
        assert!(!first.exists() && !second.exists());
        assert!(other.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn pressed(key: Key) -> RawInput {
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        input
    }

    fn answer(window: &mut PartsListWindow, input: RawInput) -> Option<Answer> {
        let ctx = Context::default();
        let mut answer = None;
        let _ = ctx.run(input, |ctx| answer = window.show(ctx));
        answer
    }

    #[test]
    fn enter_prints_and_escape_closes_but_nothing_is_not_printed() {
        let s = circuit(vec![("R1", resistor(1e3))]);
        let mut window = PartsListWindow::new(PartsList::of("Test", &s), Costing::default());
        assert_eq!(answer(&mut window, RawInput::default()), None);
        assert_eq!(
            answer(&mut window, pressed(Key::Enter)),
            Some(Answer::Print)
        );
        assert_eq!(
            answer(&mut window, pressed(Key::Escape)),
            Some(Answer::Close)
        );

        let mut empty = PartsListWindow::new(
            PartsList::of("Test", &Schematic::default()),
            Costing::default(),
        );
        assert_eq!(answer(&mut empty, pressed(Key::Enter)), Some(Answer::Close));
    }
}
