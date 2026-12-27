//! Dunbrec desktop application.
//!
//! Usage: `dunbrec [FILE]` (`.dbr`, a SPICE netlist, or `.kicad_sch`) or
//! `dunbrec --example <N>` (1-based index into
//! File → Add example).

// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod ai;
mod analyses_ui;
mod app;
mod assistant;
mod bom;
mod bus;
mod calculators;
mod canvas;
mod code_ui;
mod connectors;
mod cpp_tokens;
mod data_folder;
mod debugger_ui;
mod dialog;
mod dock;
mod document;
mod earphones;
mod edits;
mod examples;
mod examples_ui;
mod fence;
mod float;
mod fonts;
mod guide;
mod instruments_ui;
mod leds;
mod lessons;
mod library;
mod live;
mod logic_ui;
mod markdown;
mod math;
mod new_project;
#[cfg(test)]
mod ngspice_tests;
mod open_circuit;
mod part_edits;
mod part_search;
mod parts_list;
mod plot;
mod project;
mod project_ui;
mod projects_screen;
mod properties;
mod quiz;
mod ratings;
mod recovery;
mod serial_ui;
mod settings;
mod settings_ui;
mod speakers;
mod splash;
mod style;
mod suggest;
mod symbols;
mod tour;
mod updates;
mod user_parts;

use std::ffi::OsString;
use std::path::PathBuf;

use dunbrec_core::files::{MOST_CIRCUIT, read_text};

/// What the command line asks the app to open.
pub(crate) enum Startup {
    Nothing,
    /// A project file (given, or double-clicked).
    Project(PathBuf),
    /// A circuit file, and what it holds.
    Circuit(Box<(dunbrec_core::Schematic, PathBuf)>),
    /// A circuit with no circuit file yet, imported or an example, and what
    /// to call it.
    Unsaved(Box<(dunbrec_core::Schematic, String)>),
    /// Started again by an update: what was open, and how it went.
    Updated(Box<updates::install::Report>),
    /// A file that could not be opened, to be explained once the app is up.
    Failed {
        path: PathBuf,
        why: String,
    },
}

/// What `args`, the program's own name left out, ask for. They are taken as
/// they come: a file's name need not be text.
fn startup(args: &[OsString]) -> Startup {
    match args {
        [flag, n] if flag == "--example" => {
            let number: Option<usize> = n.to_str().and_then(|n| n.parse().ok());
            let example = number
                .and_then(|n| n.checked_sub(1))
                .and_then(|n| examples::examples().get(n));
            match example {
                Some(ex) => Startup::Unsaved(Box::new(((ex.build)(), ex.name.to_string()))),
                None => Startup::Nothing,
            }
        }
        [flag, report] if flag == updates::install::AFTER => {
            match updates::install::take_report(report.as_ref()) {
                Some(report) => Startup::Updated(Box::new(report)),
                None => Startup::Nothing,
            }
        }
        [path] => open(PathBuf::from(path)),
        _ => Startup::Nothing,
    }
}

fn open(path: PathBuf) -> Startup {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == project::EXTENSION {
        return Startup::Project(path);
    }
    // SPICE and KiCad files are imported as new, unsaved documents.
    let text = || read_text(&path, MOST_CIRCUIT).map_err(|e| e.to_string());
    let name = || {
        path.file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
    };
    let result = match ext.as_str() {
        "dbr" => dunbrec_io::dbr::load(&path)
            .map(|s| Startup::Circuit(Box::new((s, path.clone()))))
            .map_err(|e| e.to_string()),
        "kicad_sch" => text()
            .and_then(|t| dunbrec_io::kicad::import(&t).map_err(|e| e.to_string()))
            .map(|imp| Startup::Unsaved(Box::new((imp.to_schematic(), name())))),
        _ => text()
            .and_then(|t| dunbrec_io::spice::import(&t).map_err(|e| e.to_string()))
            .map(|imp| Startup::Unsaved(Box::new((imp.to_schematic(), name())))),
    };
    result.unwrap_or_else(|why| Startup::Failed { path, why })
}

fn main() -> eframe::Result {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // The copy of Dunbrec that installs an update has no window of its own.
    if let [flag, job] = args.as_slice()
        && flag == updates::install::INSTALL
    {
        updates::install::run_helper(job.as_ref());
        return Ok(());
    }
    let (shot, args) = app::Shot::take(&args);
    let initial = startup(&args);
    let [width, height] = shot.as_ref().map_or([1280.0, 800.0], app::Shot::size);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Dunbrec")
            .with_inner_size([width, height])
            .with_min_inner_size([800.0, 500.0])
            .with_icon(std::sync::Arc::new(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/dunbrec.png"))
                    .unwrap_or_default(),
            )),
        // A screenshot run does not remember where its window was.
        persist_window: shot.is_none(),
        persistence_path: match &shot {
            Some(_) => {
                let path = std::env::temp_dir().join("dunbrec-screenshot-storage.ron");
                let _ = std::fs::remove_file(&path);
                Some(path)
            }
            None => data_folder::storage("app.ron"),
        },
        ..Default::default()
    };
    // The splash screen is a program of its own, run to its end before the real window is made:
    // eframe shows a window as soon as it has painted once, so a window made first would flash.
    // (A screenshot run has no splash.)
    if shot.is_none() {
        splash::run()?;
    }
    std::thread::spawn(ai::claude_code::tidy);
    std::thread::spawn(updates::install::tidy);
    let ran = eframe::run_native(
        "Dunbrec",
        options,
        Box::new(|cc| Ok(Box::new(app::DunbrecApp::start(cc, initial, shot)))),
    );
    // An answer still being written is no longer wanted, nor a build.
    ai::claude_code::close();
    dunbrec_mcu::arduino::close();
    ran
}

/// egui 0.36 runs a frame with a root `Ui`, and wants the textures a frame
/// made to be uploaded. Tests draw nothing, so these run a frame and drop
/// them.
#[cfg(test)]
pub(crate) trait RunWithContext {
    fn run_headless(&self, input: egui::RawInput, f: impl FnMut(&mut egui::Ui))
    -> egui::FullOutput;
    fn run(&self, input: egui::RawInput, f: impl FnMut(&egui::Context)) -> egui::FullOutput;
}

#[cfg(test)]
impl RunWithContext for egui::Context {
    fn run_headless(
        &self,
        input: egui::RawInput,
        f: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput {
        let mut out = self.run_ui(input, f);
        out.textures_delta.clear();
        out
    }

    fn run(&self, input: egui::RawInput, mut f: impl FnMut(&egui::Context)) -> egui::FullOutput {
        self.run_headless(input, |ui| f(&ui.ctx().clone()))
    }
}

#[cfg(test)]
mod startup_tests {
    use super::*;

    fn asked(args: &[&str]) -> Startup {
        startup(&args.iter().map(OsString::from).collect::<Vec<_>>())
    }

    #[test]
    fn the_command_line_says_what_to_open() {
        assert!(matches!(asked(&[]), Startup::Nothing));
        assert!(matches!(
            asked(&["--example", "1"]),
            Startup::Unsaved(c) if c.1 == examples::examples()[0].name
        ));
        for bad in ["0", "999", "one"] {
            assert!(matches!(asked(&["--example", bad]), Startup::Nothing));
        }
        assert!(matches!(asked(&["a.dbrproj"]), Startup::Project(_)));
        for missing in ["no-such.dbr", "no-such.cir", "no-such.kicad_sch"] {
            match asked(&[missing]) {
                Startup::Failed { path, why } => {
                    assert_eq!(path, PathBuf::from(missing));
                    assert!(!why.is_empty());
                }
                _ => panic!("{missing} was not reported"),
            }
        }
    }

    /// A name Windows allows that is not text: half of a surrogate pair.
    #[cfg(windows)]
    #[test]
    fn a_name_that_is_not_text_is_no_trouble() {
        use std::os::windows::ffi::OsStringExt;
        let name = OsString::from_wide(&[0xd800, 0x2e, 0x64, 0x62, 0x72]);
        assert!(matches!(startup(&[name]), Startup::Failed { .. }));
    }
}
