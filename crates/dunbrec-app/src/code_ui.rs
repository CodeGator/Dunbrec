//! The editor of a circuit's firmware source files, one tab to a file.
//!
//! Each source file belongs to the schematic (`Schematic::sources`) and is
//! picked by a microcontroller's firmware field. The editor highlights
//! assembly as it is typed, builds it on every change so mistakes are marked
//! on their line at once, and lists them below the text; clicking an error
//! jumps to it. Running the circuit builds the same text again, so what the
//! editor shows is what runs. A sketch is built by its Build button, or by
//! Run if it has changed since it was last built.
//!
//! Typing edits the document directly. The first change of a typing session
//! records one undo step (not one per key), so Ctrl+Z outside the text undoes
//! the whole stretch of typing at once.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use dunbrec_core::{Chip, ComponentKind, SOURCE_PREFIX, Schematic};
use dunbrec_core::{SourceFile, SourceLanguage};
use dunbrec_mcu::arduino::{self, BuildError, BuildOutput, hash_of};
use dunbrec_mcu::asm_text::{self, AsmError, Assembled};
use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{Align, Color32, FontId, Id, RichText, Stroke, Ui};

use crate::cpp_tokens;
use crate::debugger_ui::Debugger;
use crate::document::Document;
use crate::live::LiveSim;

/// What a new project's first source file contains: a program that blinks
/// the LED on D13, about twice a second at 16 MHz.
pub(crate) const STARTER: &str = "\
; Blink the LED on D13 (PB5).
        .equ    LED = PB5

        sbi     DDRB, LED       ; PB5 is an output
loop:   sbi     PINB, LED       ; writing a 1 to PIN toggles the pin
        ldi     r18, 0x1E       ; count down 2,000,000 loops of 4 cycles:
        ldi     r19, 0x84       ; half a second at 16 MHz
        ldi     r20, 0x80
delay:  subi    r20, 1
        sbci    r19, 0
        sbci    r18, 0
        brne    delay
        rjmp    loop
";

/// What a new C++ sketch contains.
pub(crate) const STARTER_SKETCH: &str = "\
// Blink the LED on D13.
void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  delay(500);
  digitalWrite(LED_BUILTIN, LOW);
  delay(500);
}
";

/// A name for a new source *file* that no source of the schematic has:
/// `main.asm`, then `main2.asm`, and so on.
pub(crate) fn unused_file_name(
    sources: &BTreeMap<String, SourceFile>,
    base: &str,
    extension: &str,
) -> String {
    let first = format!("{base}.{extension}");
    if !sources.contains_key(&first) {
        return first;
    }
    (2..)
        .map(|n| format!("{base}{n}.{extension}"))
        .find(|name| !sources.contains_key(name))
        .expect("some number is free")
}

/// The name Arduino's tool should give the sketch built from the source
/// called `name`: the file's own name without its extension.
fn build_name(name: &str) -> String {
    std::path::Path::new(name)
        .file_stem()
        .map_or_else(|| name.to_string(), |s| s.to_string_lossy().into_owned())
}

// ---------------------------------------------------------------------------
// Highlighting

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Plain,
    Comment,
    Directive,
    Label,
    Mnemonic,
    Register,
    Constant,
    Number,
    Text,
    /// A word of C++, in a sketch.
    Keyword,
    /// A function or object of Arduino, in a sketch.
    Function,
}

/// The colored pieces of one line of assembly. Gaps are plain.
pub(crate) fn tokenize(line: &str) -> Vec<(Range<usize>, Kind)> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // True until the statement's mnemonic or directive has been seen.
    let mut at_start = true;
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b';' || (c == b'/' && b.get(i + 1) == Some(&b'/')) {
            out.push((i..b.len(), Kind::Comment));
            break;
        } else if c == b'"' {
            let start = i;
            i += 1;
            while i < b.len() && b[i] != b'"' {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(b.len());
            out.push((start..i, Kind::Text));
        } else if c == b'\'' {
            let close = if b.get(i + 1) == Some(&b'\\') {
                i + 3
            } else {
                i + 2
            };
            if b.get(close) == Some(&b'\'') {
                out.push((i..close + 1, Kind::Number));
                i = close + 1;
            } else {
                i += 1;
            }
        } else if c == b'.' && b.get(i + 1).is_some_and(|&n| n.is_ascii_alphabetic()) {
            let start = i;
            i += 1;
            while i < b.len() && ident(b[i]) {
                i += 1;
            }
            out.push((start..i, Kind::Directive));
            at_start = false;
        } else if c.is_ascii_digit()
            || (c == b'$' && b.get(i + 1).is_some_and(u8::is_ascii_hexdigit))
        {
            let start = i;
            i += 1;
            while i < b.len() && ident(b[i]) {
                i += 1;
            }
            out.push((start..i, Kind::Number));
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < b.len() && ident(b[i]) {
                i += 1;
            }
            let word = &line[start..i];
            if at_start && b.get(i) == Some(&b':') {
                out.push((start..i, Kind::Label));
                i += 1;
            } else if at_start {
                if asm_text::is_mnemonic(word) {
                    out.push((start..i, Kind::Mnemonic));
                }
                at_start = false;
            } else if asm_text::is_register(word) {
                out.push((start..i, Kind::Register));
            } else if asm_text::is_chip_name(word) {
                out.push((start..i, Kind::Constant));
            }
        } else {
            // Punctuation (and any multi-byte character).
            i += line[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

struct Palette {
    plain: Color32,
    comment: Color32,
    directive: Color32,
    label: Color32,
    mnemonic: Color32,
    register: Color32,
    constant: Color32,
    number: Color32,
    text: Color32,
}

impl Palette {
    fn new(dark: bool, plain: Color32) -> Self {
        let c = |r, g, b| Color32::from_rgb(r, g, b);
        if dark {
            Self {
                plain,
                comment: c(106, 153, 85),
                directive: c(197, 134, 192),
                label: c(220, 220, 170),
                mnemonic: c(86, 156, 214),
                register: c(156, 220, 254),
                constant: c(78, 201, 176),
                number: c(255, 160, 50),
                text: c(206, 145, 120),
            }
        } else {
            Self {
                plain,
                comment: c(0, 128, 0),
                directive: c(175, 0, 219),
                label: c(121, 94, 38),
                mnemonic: c(0, 0, 255),
                register: c(0, 16, 128),
                constant: c(38, 127, 153),
                number: c(194, 86, 0),
                text: c(163, 21, 21),
            }
        }
    }

    fn color(&self, kind: Kind) -> Color32 {
        match kind {
            Kind::Plain => self.plain,
            Kind::Comment => self.comment,
            Kind::Directive => self.directive,
            Kind::Label | Kind::Function => self.label,
            Kind::Mnemonic | Kind::Keyword => self.mnemonic,
            Kind::Register => self.register,
            Kind::Constant => self.constant,
            Kind::Number => self.number,
            Kind::Text => self.text,
        }
    }
}

const WARNING_AMBER: Color32 = Color32::from_rgb(220, 150, 30);
const ERROR_RED: Color32 = Color32::from_rgb(225, 70, 70);

/// Byte offset in `line` of the 1-based character column `col`.
fn byte_of_column(line: &str, col: usize) -> usize {
    line.char_indices()
        .nth(col.saturating_sub(1))
        .map_or(line.len(), |(i, _)| i)
}

/// A galley section's byte range, as the plain range that slices a string.
#[cfg(test)]
pub(crate) fn span(range: &egui::text::ByteRange) -> std::ops::Range<usize> {
    range.start.0..range.end.0
}

/// The text as a colored layout, with the places of `errors` underlined.
fn highlight(
    text: &str,
    language: SourceLanguage,
    font: &FontId,
    palette: &Palette,
    errors: &[AsmError],
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.text.reserve(text.len());
    // Whether a sketch's block comment is still open from an earlier line.
    let mut in_comment = false;
    for (index, raw) in text.split_inclusive('\n').enumerate() {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);
        // The span of the word an error points at.
        let underline: Vec<Range<usize>> = errors
            .iter()
            .filter(|e| e.line == index + 1)
            .map(|e| {
                let start = byte_of_column(line, e.column);
                let word = line[start..]
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(line.len() - start);
                // Not on a word: mark the one character there, all of it.
                let one = line[start..].chars().next().map_or(1, char::len_utf8);
                start..start + if word == 0 { one } else { word }
            })
            .collect();

        // Tokens, with the gaps between them filled in and the line ending.
        let mut pieces: Vec<(Range<usize>, Kind)> = Vec::new();
        let mut pos = 0;
        let tokens = match language {
            SourceLanguage::Asm => tokenize(line),
            SourceLanguage::Cpp => cpp_tokens::tokenize(line, &mut in_comment),
        };
        for (range, kind) in tokens {
            if range.start > pos {
                pieces.push((pos..range.start, Kind::Plain));
            }
            pos = range.end;
            pieces.push((range, kind));
        }
        if pos < raw.len() {
            pieces.push((pos..raw.len(), Kind::Plain));
        }

        for (range, kind) in pieces {
            // Split at the underlined spans.
            let mut cuts = vec![range.start, range.end];
            for u in &underline {
                for edge in [u.start, u.end] {
                    if range.start < edge && edge < range.end {
                        cuts.push(edge);
                    }
                }
            }
            cuts.sort_unstable();
            cuts.dedup();
            for pair in cuts.windows(2) {
                let (a, z) = (pair[0], pair[1]);
                let marked = underline.iter().any(|u| u.start <= a && z <= u.end);
                let mut format = TextFormat::simple(font.clone(), palette.color(kind));
                if marked {
                    format.underline = Stroke::new(1.5_f32, ERROR_RED);
                }
                let offset = job.text.len();
                job.text.push_str(&raw[a..z]);
                job.sections.push(egui::text::LayoutSection {
                    leading_space: 0.0,
                    byte_range: egui::text::ByteIndex(offset)
                        ..egui::text::ByteIndex(job.text.len()),
                    format,
                });
            }
        }
    }
    job
}

/// The line numbers, with the lines that have a mistake in red.
fn gutter(lines: usize, errors: &[AsmError], font: &FontId, plain: Color32) -> LayoutJob {
    let width = lines.max(1).to_string().len();
    let mut job = LayoutJob::default();
    for n in 1..=lines.max(1) {
        let bad = errors.iter().any(|e| e.line == n);
        let text = if n < lines.max(1) {
            format!("{n:>width$}\n")
        } else {
            format!("{n:>width$}")
        };
        job.append(
            &text,
            LEADING,
            TextFormat::simple(font.clone(), if bad { ERROR_RED } else { plain }),
        );
    }
    job
}

/// Space left of the line numbers for the breakpoint dots.
const LEADING: f32 = 14.0;
const BREAKPOINT: Color32 = Color32::from_rgb(220, 50, 50);
const PC_MARK: Color32 = Color32::from_rgb(255, 190, 60);

/// Character index in `text` of 1-based `line` and `column`, clamped to the
/// line.
fn char_index(text: &str, line: usize, column: usize) -> usize {
    let mut index = 0;
    for (n, l) in text.split('\n').enumerate() {
        let len = l.chars().count();
        if n + 1 == line {
            return index + column.saturating_sub(1).min(len);
        }
        index += len + 1;
    }
    index.saturating_sub(1)
}

/// The chip source file `name` is built for: that of the chip running it,
/// the one with the least memory if there are two kinds, so that whether it
/// fits is checked; the ATmega328P while none runs it.
pub(crate) fn chip_of(s: &Schematic, name: &str) -> Chip {
    s.components
        .iter()
        .filter_map(|c| match &c.kind {
            ComponentKind::Mcu { firmware, chip, .. } => {
                let firmware = firmware.trim();
                let firmware = firmware.strip_prefix(SOURCE_PREFIX).unwrap_or(firmware);
                (firmware.trim() == name).then_some(*chip)
            }
            _ => None,
        })
        .min_by_key(|chip| chip.flash_bytes())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// The panel

struct Built {
    hash: u64,
    chip: Chip,
    result: Result<Assembled, Vec<AsmError>>,
}

/// A sketch build running on a worker thread.
struct Building {
    name: String,
    chip: Chip,
    text: String,
    rx: std::sync::mpsc::Receiver<Result<BuildOutput, BuildError>>,
}

/// How the last build of a sketch ended.
struct CppBuild {
    /// Hash of the text that was built.
    hash: u64,
    chip: Chip,
    /// The size of the image, or why there is none.
    result: Result<usize, BuildError>,
}

/// Tells one editor's text boxes from another's, never reused in a session.
/// egui keeps a box's cursor and undo history by its id, and two circuits can
/// each have a file of the same name.
struct Own(u64);

impl Default for Own {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// What the editor remembers about a circuit's files. Several can be in view
/// at once, so everything is kept by file name.
#[derive(Default)]
pub(crate) struct CodeEditor {
    own: Own,
    /// The file whose typing session has already recorded its undo step.
    typing: Option<String>,
    /// The last assembly of each file.
    built: BTreeMap<String, Built>,
    /// A sketch being compiled on a worker thread.
    building: Option<Building>,
    /// The sketch whose Build button was pressed; the app saves the circuit
    /// and then has it built.
    wanted: Option<String>,
    /// The last finished build of each sketch.
    cpp: BTreeMap<String, CppBuild>,
    /// The sketch whose Build button was pressed and whose build has yet to
    /// end: if that is for want of the tools, they are offered.
    asked: Option<String>,
    /// A sketch the app is to offer the Arduino tools for.
    tools_wanted: Option<String>,
    /// A place (file, line, column) to move the cursor to on the next frame.
    jump: Option<(String, usize, usize)>,
}

impl CodeEditor {
    /// Collect a finished sketch build. Called every frame, whether or not
    /// the sketch is in view, so that it can be run as soon as it is built.
    pub(crate) fn poll_build(&mut self, ctx: &egui::Context) {
        let Some(b) = &self.building else { return };
        let finished = match b.rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err(BuildError::Other("the build stopped unexpectedly".into()))
            }
        };
        let b = self.building.take().expect("checked above");
        let result = finished.map(|out| {
            let bytes = out.image.len();
            arduino::remember(b.chip, &b.text, out.image);
            bytes
        });
        self.record(&b.name, &b.text, b.chip, result);
    }

    /// Keep how a build of sketch `name` ended.
    pub(crate) fn record(
        &mut self,
        name: &str,
        text: &str,
        chip: Chip,
        result: Result<usize, BuildError>,
    ) {
        let asked = self.asked.take_if(|a| a == name).is_some();
        if asked && matches!(result, Err(BuildError::NoToolchain(_))) {
            self.tools_wanted = Some(name.to_string());
        }
        let hash = hash_of(text);
        self.cpp
            .insert(name.to_string(), CppBuild { hash, chip, result });
    }

    /// The user pressed Build for sketch `name`.
    pub(crate) fn build_asked(&mut self, name: &str) {
        self.asked = Some(name.to_string());
    }

    /// The sketch to offer the tools for, once.
    pub(crate) fn take_tools_request(&mut self) -> Option<String> {
        self.tools_wanted.take()
    }

    /// Whether sketch `name` was last not built for want of the tools.
    pub(crate) fn lacks_tools(&self, name: &str) -> bool {
        matches!(
            self.cpp.get(name),
            Some(CppBuild {
                result: Err(BuildError::NoToolchain(_)),
                ..
            })
        )
    }

    /// Forget the builds that wanted the tools, now that they are installed.
    pub(crate) fn forget_missing_tools(&mut self) {
        self.cpp
            .retain(|_, c| !matches!(c.result, Err(BuildError::NoToolchain(_))));
        self.tools_wanted = None;
    }

    /// Compile sketch `name` on a worker thread.
    fn start_build(&mut self, ctx: &egui::Context, name: &str, text: &str, chip: Chip) {
        let Some(cli) = arduino::find_cli() else {
            let missing = BuildError::NoToolchain(arduino::SETUP_HELP.into());
            self.record(name, text, chip, Err(missing));
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let (sketch, source, ctx) = (name.to_string(), text.to_string(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(arduino::build(&cli, chip, &build_name(&sketch), &source));
            ctx.request_repaint();
        });
        self.building = Some(Building {
            name: name.to_string(),
            chip,
            text: text.to_string(),
            rx,
        });
    }

    /// The sketch the user asked to build, once.
    pub(crate) fn take_build_request(&mut self) -> Option<String> {
        self.wanted.take()
    }

    /// Whether a sketch is being compiled.
    pub(crate) fn is_building(&self) -> bool {
        self.building.is_some()
    }

    /// Why the last build of sketch `name` failed, if the text built was
    /// `text`, for `chip`.
    pub(crate) fn build_failure(&self, name: &str, text: &str, chip: Chip) -> Option<String> {
        let build = self.last_build(name, text, chip)?;
        build.result.as_ref().err().map(|e| e.to_string())
    }

    /// Forget that a build of `name` failed, so that it is tried again.
    pub(crate) fn forget_failure(&mut self, name: &str) {
        if self.cpp.get(name).is_some_and(|c| c.result.is_err()) {
            self.cpp.remove(name);
        }
    }

    /// Compile sketch `name` for `chip` now, unless a build is already
    /// running.
    pub(crate) fn build_sketch(&mut self, ctx: &egui::Context, name: &str, text: &str, chip: Chip) {
        if self.building.is_none() {
            self.start_build(ctx, name, text, chip);
        }
    }

    /// The last build of sketch `name`, if it was of `text` for `chip`.
    fn last_build(&self, name: &str, text: &str, chip: Chip) -> Option<&CppBuild> {
        let hash = hash_of(text);
        self.cpp
            .get(name)
            .filter(|c| c.hash == hash && c.chip == chip)
    }

    /// The assembly of `file`, reusing the last one if the text is unchanged.
    fn build(
        &mut self,
        name: &str,
        file: &SourceFile,
        chip: Chip,
    ) -> &Result<Assembled, Vec<AsmError>> {
        let hash = hash_of(&file.text);
        let old = |b: &Built| b.hash != hash || b.chip != chip;
        if self.built.get(name).is_none_or(old) {
            let result = asm_text::assemble_for(chip, &file.text);
            let built = Built { hash, chip, result };
            self.built.insert(name.to_string(), built);
        }
        &self.built[name].result
    }

    /// Draw the tab of the source file `name`.
    pub(crate) fn show_file(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        debugger: &mut Debugger,
        live: Option<&mut LiveSim>,
        name: &str,
    ) {
        self.poll_build(ui.ctx());
        let Some(file) = doc.schematic().sources.get(name).cloned() else {
            return;
        };
        let is_asm = file.language == SourceLanguage::Asm;
        let chip = chip_of(doc.schematic(), name);
        let errors: Vec<AsmError> = if is_asm {
            self.build(name, &file, chip)
                .as_ref()
                .err()
                .cloned()
                .unwrap_or_default()
        } else {
            match self.last_build(name, &file.text, chip) {
                Some(CppBuild {
                    result: Err(BuildError::Failed { diagnostics, .. }),
                    ..
                }) => diagnostics
                    .iter()
                    .filter(|d| d.error)
                    .map(|d| AsmError {
                        line: d.line,
                        column: d.column.max(1),
                        message: d.message.clone(),
                    })
                    .collect(),
                _ => Vec::new(),
            }
        };

        egui::Panel::top(Id::new(("code_header", name))).show(ui, |ui| {
            ui.add_space(2.0);
            self.header(ui, name, &file, chip);
            location_note(ui, doc, name);
            ui.add_space(2.0);
        });

        if !errors.is_empty() {
            egui::Panel::bottom(Id::new(("code_errors", name)))
                .resizable(true)
                .default_size(86.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for e in &errors {
                                let text = RichText::new(format!(
                                    "{}:{}  {}",
                                    e.line, e.column, e.message
                                ))
                                .monospace()
                                .color(ERROR_RED);
                                if ui
                                    .selectable_label(false, text)
                                    .on_hover_text("Go to this line")
                                    .clicked()
                                {
                                    self.jump = Some((name.to_string(), e.line, e.column));
                                }
                            }
                        });
                });
        }
        // A build that could not run (no tool, no core...) is explained in
        // full, not just flagged.
        if !is_asm
            && let Some(CppBuild {
                result: Err(e @ (BuildError::NoToolchain(_) | BuildError::Other(_))),
                ..
            }) = self.last_build(name, &file.text, chip)
        {
            let message = e.to_string();
            egui::Panel::bottom(Id::new(("code_build_note", name))).show(ui, |ui| {
                ui.label(RichText::new(message).color(ERROR_RED));
            });
        }

        egui::CentralPanel::default().show(ui, |ui| {
            self.editor(ui, doc, debugger, live, name, &file, &errors);
        });
    }

    /// What the file builds to: its size, or how many errors.
    fn header(&mut self, ui: &mut Ui, name: &str, file: &SourceFile, chip: Chip) {
        ui.horizontal_wrapped(|ui| {
            if file.language == SourceLanguage::Cpp {
                self.build_controls(ui, name, &file.text, chip);
                // A sketch has no gutter to click: say where to go instead.
                ui.separator();
                ui.label("Breakpoints: set them in the MCU debugger's listing (Instruments tab)");
                return;
            }
            match self.built.get(name) {
                Some(Built { result: Ok(a), .. }) => {
                    ui.label(
                        RichText::new(format!(
                            "{} bytes, {} of {} words of flash",
                            a.image.len(),
                            a.image.len() / 2,
                            asm_text::flash_words(chip)
                        ))
                        .weak(),
                    );
                }
                Some(Built { result: Err(e), .. }) => {
                    ui.label(
                        RichText::new(format!(
                            "{} error{}",
                            e.len(),
                            if e.len() == 1 { "" } else { "s" }
                        ))
                        .color(ERROR_RED),
                    );
                }
                None => {}
            }
        });
    }

    /// The Build button and what it last did, for a C++ sketch.
    fn build_controls(&mut self, ui: &mut Ui, name: &str, text: &str, chip: Chip) {
        let building = self.building.is_some();
        if ui
            .add_enabled(!building, egui::Button::new("Build"))
            .on_hover_text(
                "Save, then compile this sketch with arduino-cli to check it. Run also \
                 does this if the sketch has changed.",
            )
            .clicked()
        {
            self.wanted = Some(name.to_string());
        }
        if building {
            ui.spinner();
            ui.label(RichText::new("Building…").weak());
            return;
        }
        if let Some(image) = arduino::cached_image(chip, text) {
            ui.label(RichText::new(format!("Built: {} bytes", image.len())).weak());
            return;
        }
        match self.last_build(name, text, chip) {
            Some(CppBuild {
                result: Err(BuildError::Failed { diagnostics, .. }),
                ..
            }) => {
                let n = diagnostics.iter().filter(|d| d.error).count();
                ui.label(
                    RichText::new(if n == 0 {
                        "Build failed".to_string()
                    } else {
                        format!("{n} error{}", if n == 1 { "" } else { "s" })
                    })
                    .color(ERROR_RED),
                );
            }
            Some(CppBuild { result: Err(_), .. }) => {
                ui.label(RichText::new("Build could not run").color(ERROR_RED));
            }
            _ => {
                ui.label(RichText::new("Not built since the last change").weak());
            }
        }
    }

    #[allow(clippy::too_many_arguments)] // the editor needs the document, the debugger and the file
    fn editor(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        debugger: &mut Debugger,
        live: Option<&mut LiveSim>,
        name: &str,
        file: &SourceFile,
        errors: &[AsmError],
    ) {
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let row_height = ui.fonts_mut(|f| f.row_height(&font));
        let rows = ((ui.available_height() / row_height).ceil() as usize).max(8);
        // Each file has its own text box and scroll position, so switching
        // tabs keeps your place in every file.
        let id = Id::new(("code_text", self.own.0, name));
        let plain = ui.visuals().text_color();
        let palette = Palette::new(ui.visuals().dark_mode, plain);
        let weak = ui.visuals().weak_text_color();
        let language = file.language;
        let is_asm = language == SourceLanguage::Asm;
        let mut text = file.text.clone();

        let mut jumped = None;
        if let Some((_, line, column)) = self.jump.take_if(|(file, ..)| file == name) {
            let index = char_index(&text, line, column);
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(index))));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
            jumped = Some(index);
        }

        let lines = text.split('\n').count();
        let marks = if is_asm {
            debugger.source_marks(name, &file.text, live.as_deref())
        } else {
            Default::default()
        };
        let gutter_job = gutter(lines, errors, &font, weak);
        let mut clicked_line = None;
        let mut changed = false;
        let mut has_focus = false;
        egui::ScrollArea::both()
            .id_salt(("code_scroll", self.own.0, name))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let numbers = ui.add(egui::Label::new(gutter_job).selectable(false));
                    if is_asm {
                        let area = numbers.rect.expand2(egui::vec2(2.0, 0.0));
                        let click = ui.interact(area, id.with("gutter"), egui::Sense::click());
                        let top = numbers.rect.top();
                        let dot = |line: usize| {
                            egui::pos2(
                                numbers.rect.left() + 6.0,
                                top + (line as f32 - 0.5) * row_height,
                            )
                        };
                        let painter = ui.painter();
                        for &line in &marks.breakpoints {
                            painter.circle_filled(dot(line), 4.5, BREAKPOINT);
                        }
                        if let Some(line) = marks.pc_line {
                            let at = dot(line);
                            painter.add(egui::Shape::convex_polygon(
                                vec![
                                    at + egui::vec2(-4.0, -5.0),
                                    at + egui::vec2(5.0, 0.0),
                                    at + egui::vec2(-4.0, 5.0),
                                ],
                                PC_MARK,
                                Stroke::NONE,
                            ));
                        }
                        if let Some(pos) = click.hover_pos() {
                            let line = ((pos.y - top) / row_height).floor().max(0.0) as usize + 1;
                            let line = line.min(lines);
                            if !marks.breakpoints.contains(&line) {
                                painter.circle_filled(
                                    dot(line),
                                    4.5,
                                    BREAKPOINT.gamma_multiply(0.3),
                                );
                            }
                            if click.clicked() {
                                clicked_line = Some(line);
                            }
                        }
                        click.on_hover_text("Click to set or clear a breakpoint on this line");
                    }
                    let mut layouter = |ui: &Ui, buffer: &dyn egui::TextBuffer, _wrap: f32| {
                        let job = highlight(buffer.as_str(), language, &font, &palette, errors);
                        let galley: Arc<egui::Galley> = ui.fonts_mut(|f| f.layout_job(job));
                        galley
                    };
                    let output = egui::TextEdit::multiline(&mut text)
                        .id(id)
                        .font(font.clone())
                        .code_editor()
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .desired_rows(rows)
                        .layouter(&mut layouter)
                        .show(ui);
                    changed = output.response.changed();
                    has_focus = output.response.has_focus();
                    if let Some(index) = jumped {
                        let rect = output
                            .galley
                            .pos_from_cursor(CCursor::new(index))
                            .translate(output.galley_pos.to_vec2());
                        ui.scroll_to_rect(rect, Some(Align::Center));
                    }
                });
            });

        if let Some(line) = clicked_line {
            debugger.toggle_source_line(live, name, &file.text, line);
        }
        if changed {
            if self.typing.as_deref() != Some(name) {
                doc.checkpoint();
                self.typing = Some(name.to_string());
            }
            if let Some(f) = doc.continue_edit().sources.get_mut(name) {
                f.text = text;
            }
        }
        if !has_focus && self.typing.as_deref() == Some(name) {
            self.typing = None;
        }
    }
}

/// Where the file `name` lives, and whether it is on disk yet.
fn location_note(ui: &mut Ui, doc: &Document, name: &str) {
    if !crate::project::is_file_source(name) {
        ui.label(
            RichText::new(
                "Kept inside the circuit file (the older way). The Project panel's \
                 “Move to files” makes it a file of its own.",
            )
            .weak(),
        );
        return;
    }
    let path = doc.path().and_then(|p| p.parent()).map(|d| d.join(name));
    match path {
        Some(path) if path.is_file() => {
            ui.add(
                egui::Label::new(RichText::new(format!("📄 {}", path.display())).weak()).truncate(),
            )
            .on_hover_text(path.display().to_string());
        }
        Some(path) => {
            ui.colored_label(
                WARNING_AMBER,
                format!(
                    "Not on disk yet: it will be written to {} when you save.",
                    path.display()
                ),
            );
        }
        None => {
            ui.colored_label(
                WARNING_AMBER,
                "Not saved yet: this circuit has no file, so this one will be written next \
                 to it when you first save the circuit (Ctrl+S).",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RunWithContext as _;

    fn kinds(line: &str) -> Vec<(&str, Kind)> {
        tokenize(line)
            .into_iter()
            .map(|(r, k)| (&line[r], k))
            .collect()
    }

    #[test]
    fn instructions_are_colored_by_what_they_are() {
        assert_eq!(
            kinds("loop: ldi r16, 0xFF   ; set"),
            [
                ("loop", Kind::Label),
                ("ldi", Kind::Mnemonic),
                ("r16", Kind::Register),
                ("0xFF", Kind::Number),
                ("; set", Kind::Comment),
            ]
        );
        assert_eq!(
            kinds("  sbi DDRB, PB5"),
            [
                ("sbi", Kind::Mnemonic),
                ("DDRB", Kind::Constant),
                ("PB5", Kind::Constant),
            ]
        );
        assert_eq!(
            kinds(".db \"a;b\", 'x' // c"),
            [
                (".db", Kind::Directive),
                ("\"a;b\"", Kind::Text),
                ("'x'", Kind::Number),
                ("// c", Kind::Comment),
            ]
        );
        // An unknown word in the mnemonic place gets no color, and a user
        // name in an operand stays plain.
        assert_eq!(kinds("frob mine"), []);
        assert_eq!(
            kinds("a: b: nop"),
            [
                ("a", Kind::Label),
                ("b", Kind::Label),
                ("nop", Kind::Mnemonic)
            ]
        );
        // Non-ASCII text does not break the scan.
        assert_eq!(kinds("; é ü"), [("; é ü", Kind::Comment)]);
        assert_eq!(kinds("nop é"), [("nop", Kind::Mnemonic)]);
    }

    #[test]
    fn the_starter_program_assembles() {
        let built = asm_text::assemble(STARTER).expect("the starter builds");
        assert!(built.image.len() > 10);
        assert!(built.label_address("loop").is_some());
    }

    #[test]
    fn names_for_new_files_are_unique() {
        let mut sources = BTreeMap::new();
        let file = SourceFile {
            language: SourceLanguage::Asm,
            text: String::new(),
        };
        assert_eq!(unused_file_name(&sources, "main", "asm"), "main.asm");
        sources.insert("main.asm".to_string(), file.clone());
        assert_eq!(unused_file_name(&sources, "main", "asm"), "main2.asm");
        sources.insert("main2.asm".to_string(), file);
        assert_eq!(unused_file_name(&sources, "main", "asm"), "main3.asm");
        assert_eq!(build_name("fw/blink.ino"), "blink");
    }

    #[test]
    fn error_positions_become_cursor_positions() {
        let text = "nop\nldi r16, é\nx";
        assert_eq!(char_index(text, 1, 1), 0);
        assert_eq!(char_index(text, 2, 1), 4);
        assert_eq!(char_index(text, 2, 10), 4 + 9);
        // Past the end of a line stays on that line.
        assert_eq!(char_index(text, 1, 99), 3);
        assert_eq!(char_index(text, 3, 1), 4 + 10 + 1);
    }

    #[test]
    fn the_highlight_keeps_every_character() {
        let font = FontId::monospace(13.0);
        let palette = Palette::new(true, Color32::WHITE);
        for text in [
            "",
            "\n",
            "nop\n",
            "ldi r16, é\r\nbad ; c\n\nx:",
            "\"open",
            "/* a\r\nb */ int x = 1; // é\n“smart”",
        ] {
            for language in [SourceLanguage::Asm, SourceLanguage::Cpp] {
                // A mistake anywhere, including on a character of several
                // bytes and past the end.
                for (line, column) in (1..=3).flat_map(|l| (0..30).map(move |c| (l, c))) {
                    let errors = [AsmError {
                        line,
                        column,
                        message: String::new(),
                    }];
                    let job = highlight(text, language, &font, &palette, &errors);
                    assert_eq!(job.text, text);
                    for s in &job.sections {
                        assert!(job.text.get(span(&s.byte_range)).is_some(), "{text:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn numbers_are_orange_in_both_kinds_of_file() {
        let font = FontId::monospace(13.0);
        for dark in [false, true] {
            let palette = Palette::new(dark, Color32::GRAY);
            let orange = palette.color(Kind::Number);
            assert!(
                orange.r() > orange.g() && orange.g() > orange.b(),
                "{orange:?}"
            );
            for (language, text) in [
                (SourceLanguage::Asm, "ldi r16, 42"),
                (SourceLanguage::Cpp, "delay(42);"),
            ] {
                let job = highlight(text, language, &font, &palette, &[]);
                let number = job
                    .sections
                    .iter()
                    .find(|s| &job.text[span(&s.byte_range)] == "42")
                    .expect("the number is a piece of its own");
                assert_eq!(number.format.color, orange);
            }
        }
    }

    #[test]
    fn a_file_is_built_for_the_smallest_chip_that_runs_it() {
        let mut s = Schematic::new();
        let chip = |firmware: &str, chip| ComponentKind::Mcu {
            firmware: firmware.into(),
            clock: 16e6,
            chip,
        };
        let at = |x| dunbrec_core::Point::new(x, 0);
        assert_eq!(chip_of(&s, "a.asm"), Chip::Atmega328p);
        s.add_component(chip("a.asm", Chip::Atmega328p), at(0));
        assert_eq!(chip_of(&s, "a.asm"), Chip::Atmega328p);
        s.add_component(chip("source:b", Chip::Atmega168), at(40));
        assert_eq!(chip_of(&s, "b"), Chip::Atmega168);
        s.add_component(chip("a.asm", Chip::Atmega168), at(80));
        assert_eq!(chip_of(&s, "a.asm"), Chip::Atmega168);
    }

    #[test]
    fn a_sketch_comment_over_two_lines_is_all_one_color() {
        let font = FontId::monospace(13.0);
        let palette = Palette::new(false, Color32::BLACK);
        let text = "/* one\nint two\n*/ int three;";
        let job = highlight(text, SourceLanguage::Cpp, &font, &palette, &[]);
        let color_at = |word: &str| {
            let at = text.find(word).unwrap();
            let section = job
                .sections
                .iter()
                .find(|s| span(&s.byte_range).contains(&at))
                .unwrap();
            section.format.color
        };
        assert_eq!(color_at("int two"), palette.color(Kind::Comment));
        assert_eq!(color_at("int three"), palette.color(Kind::Keyword));
    }

    /// A circuit with one source file.
    fn with_file(name: &str, language: SourceLanguage, text: &str) -> Document {
        let mut doc = Document::default();
        doc.edit(|s| {
            s.sources.insert(
                name.into(),
                SourceFile {
                    language,
                    text: text.into(),
                },
            )
        });
        doc
    }

    #[test]
    fn each_file_in_view_is_drawn_and_built_for_itself() {
        let mut doc = with_file("good.asm", SourceLanguage::Asm, STARTER);
        doc.edit(|s| {
            s.sources.insert(
                "bad.asm".into(),
                SourceFile {
                    language: SourceLanguage::Asm,
                    text: "nop\nldi r16, nothing\n".into(),
                },
            )
        });
        let mut editor = CodeEditor::default();
        let mut debugger = Debugger::default();
        let ctx = egui::Context::default();
        // Side by side, as two tabs split in the circuit's row.
        for _ in 0..3 {
            let _ = ctx.run_headless(egui::RawInput::default(), |ui| {
                egui::Panel::left("left").show(ui, |ui| {
                    editor.show_file(ui, &mut doc, &mut debugger, None, "good.asm")
                });
                egui::CentralPanel::default().show(ui, |ui| {
                    editor.show_file(ui, &mut doc, &mut debugger, None, "bad.asm");
                });
            });
        }
        assert!(editor.built["good.asm"].result.is_ok());
        let errors = editor.built["bad.asm"].result.as_ref().unwrap_err();
        assert_eq!(errors[0].line, 2);
        // A file that has gone draws nothing.
        doc.edit(|s| s.sources.clear());
        let _ = ctx.run_headless(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                editor.show_file(ui, &mut doc, &mut debugger, None, "good.asm");
            });
        });
    }

    /// Two circuits can each have a program of the same name, in folders of
    /// their own. Neither's cursor or undo history may reach the other.
    #[test]
    fn files_of_one_name_in_two_circuits_share_nothing() {
        let first = "; the first program\nnop\n";
        let second = "; the second program\nnop\n";
        let mut a = with_file("blink.asm", SourceLanguage::Asm, first);
        let mut b = with_file("blink.asm", SourceLanguage::Asm, second);
        // As the app has it: an editor for each circuit.
        let mut editors = [CodeEditor::default(), CodeEditor::default()];
        let mut debugger = Debugger::default();
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut frame = |which: usize, doc: &mut Document, events: Vec<egui::Event>| {
            time += 2.0;
            let input = egui::RawInput {
                time: Some(time),
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run_headless(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    editors[which].show_file(ui, doc, &mut debugger, None, "blink.asm");
                });
            });
        };
        let click = |pressed| egui::Event::PointerButton {
            pos: egui::pos2(300.0, 300.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let focus = || {
            vec![
                egui::Event::PointerMoved(egui::pos2(300.0, 300.0)),
                click(true),
                click(false),
            ]
        };
        let undo = || {
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }]
        };
        let text = |doc: &Document| doc.schematic().sources["blink.asm"].text.clone();

        // Type in the first, leaving time for each state to be remembered.
        frame(0, &mut a, vec![]);
        frame(0, &mut a, focus());
        frame(0, &mut a, vec![]);
        frame(0, &mut a, vec![egui::Event::Text("typed".into())]);
        frame(0, &mut a, vec![]);
        frame(0, &mut a, vec![]);
        assert!(text(&a).contains("typed"));
        // Go to the second and undo there, where nothing has been typed.
        frame(1, &mut b, vec![]);
        frame(1, &mut b, focus());
        frame(1, &mut b, vec![]);
        for _ in 0..3 {
            frame(1, &mut b, undo());
            frame(1, &mut b, vec![]);
        }
        assert_eq!(text(&b), second);
    }

    #[test]
    fn the_starter_sketch_builds_and_the_result_is_kept() {
        let Some(_) = arduino::find_cli() else {
            eprintln!("arduino-cli not installed: skipped");
            return;
        };
        let ctx = egui::Context::default();
        let mut editor = CodeEditor::default();
        editor.build_sketch(
            &ctx,
            "main.ino",
            STARTER_SKETCH,
            dunbrec_core::Chip::Atmega328p,
        );
        assert!(editor.building.is_some());
        let started = std::time::Instant::now();
        while editor.building.is_some() {
            assert!(
                started.elapsed().as_secs() < 120,
                "the build never finished"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
            editor.poll_build(&ctx);
        }
        let done = editor.cpp.get("main.ino").expect("a result");
        assert!(done.result.is_ok(), "{:?}", done.result);
        assert!(arduino::cached_image(dunbrec_core::Chip::Atmega328p, STARTER_SKETCH).is_some());
        // A sketch with a mistake keeps its diagnostics for the error list.
        let bad = "void setup() {}\nvoid loop() { oops(); }\n";
        editor.build_sketch(&ctx, "main.ino", bad, dunbrec_core::Chip::Atmega328p);
        while editor.building.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(50));
            editor.poll_build(&ctx);
        }
        let Some(CppBuild {
            result: Err(BuildError::Failed { diagnostics, .. }),
            ..
        }) = editor.cpp.get("main.ino")
        else {
            panic!("expected a failed build");
        };
        assert_eq!(diagnostics.iter().find(|d| d.error).unwrap().line, 2);
    }
}
