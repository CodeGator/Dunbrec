//! `--screenshot <file.png>`: draw the app in a scene the command line sets up, save a picture
//! of the window and quit. For the README's and the guide's pictures, as in Adua.
//!
//! The scene starts from the settings a new person would have (nothing is read from or written
//! to the person's own), in a scratch project that is deleted again.
//!
//! | Option | Meaning |
//! |---|---|
//! | `--example <n>` | Opens example `n` (counting from 1) in the scratch project |
//! | `--width <px>`, `--height <px>` | The window's size (800 by 500 at least) |
//! | `--show <names>` | Comma-separated: a ribbon tab (`edit`, `simulate`, `instruments`, `view`, `window`, `help`), `file` (the backstage), `fold` (the ribbon folded up), an instrument (`scope`, `meter`, `logic`, `spectrum`, `fgen`, `serial`, `debugger`, `bode`, `transfer`, `tracer`), `code` (the first source file beside the schematic), `run` (start the simulation), `guide`, `about`, `shortcuts`, `quizzes` (or `quiz-` and a kind, such as `quiz-bias`), `calculators` (or `calc-ohm`, `calc-divider`, `calc-led`, `calc-rc`, `calc-color`, `calc-list`, with figures typed in) |
//! | `--probe <slot>=<part>.<pin>` | Connects a probe: slot `scope1` to `scope4`, `logic1` to `logic8` or `spectrum`; for example `scope2=U1.out` |

use std::ffi::OsString;
use std::path::PathBuf;

use dunbrec_core::Point;

use super::*;

/// Frames to draw before the picture is taken: time for the layout to settle.
const SETTLE: usize = 120;
/// Frames when a simulation runs, so that it has something to show.
const RUNNING: usize = 400;
/// Frames after which a picture that never came is given up.
const GIVE_UP: usize = 1500;

/// What the command line asked for, and how far the scene has got.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Shot {
    pub file: PathBuf,
    pub width: Option<f32>,
    pub height: Option<f32>,
    example: Option<usize>,
    show: Vec<String>,
    probes: Vec<(String, String)>,
    frame: usize,
    asked: bool,
    scratch: Option<PathBuf>,
}

impl Shot {
    /// Take the screenshot options out of `args`: the options, if `--screenshot` is there, and
    /// the arguments that are left.
    pub(crate) fn take(args: &[OsString]) -> (Option<Shot>, Vec<OsString>) {
        let mut shot = Shot::default();
        let mut wanted = false;
        let mut rest = Vec::new();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let text = arg.to_str().unwrap_or_default();
            let mut value = || args.next().and_then(|v| v.to_str().map(str::to_owned));
            match text {
                "--screenshot" => {
                    wanted = true;
                    shot.file = value().map(PathBuf::from).unwrap_or_default();
                }
                "--width" => shot.width = value().and_then(|v| v.parse().ok()),
                "--height" => shot.height = value().and_then(|v| v.parse().ok()),
                "--example" => shot.example = value().and_then(|v| v.parse().ok()),
                "--show" => {
                    let names = value().unwrap_or_default();
                    shot.show
                        .extend(names.split(',').map(|n| n.trim().to_lowercase()));
                }
                "--probe" => {
                    let both = value().unwrap_or_default();
                    if let Some((slot, pin)) = both.split_once('=') {
                        shot.probes
                            .push((slot.trim().to_lowercase(), pin.trim().to_owned()));
                    }
                }
                _ => rest.push(arg.clone()),
            }
        }
        if !wanted || shot.file.as_os_str().is_empty() {
            // `--example` on its own still opens an example, as it always did.
            let mut again = rest;
            if let Some(n) = shot.example {
                again.insert(0, OsString::from(n.to_string()));
                again.insert(0, OsString::from("--example"));
            }
            return (None, again);
        }
        (Some(shot), rest)
    }

    /// The window's size.
    pub(crate) fn size(&self) -> [f32; 2] {
        [
            self.width.unwrap_or(1440.0).max(800.0),
            self.height.unwrap_or(900.0).max(500.0),
        ]
    }

    fn running(&self) -> bool {
        self.show.iter().any(|n| n == "run")
    }
}

impl DunbrecApp {
    /// The app as a screenshot run has it: new-person settings, nothing remembered.
    pub(crate) fn for_screenshot(cc: &eframe::CreationContext<'_>, shot: Shot) -> Self {
        let mut app = Self::new(cc, None, None);
        app.settings = Settings::default();
        app.settings.tour_seen = Some(true);
        app.dock = dock::default_layout();
        cc.egui_ctx.set_theme(app.settings.theme.preference());
        cc.egui_ctx.set_zoom_factor(app.settings.text_size.factor());
        app.shot = Some(shot);
        app
    }

    /// Set the scene up frame by frame, ask for the picture, save it and quit. Called at the
    /// start of every frame.
    pub(super) fn drive_screenshot(&mut self, ctx: &egui::Context) {
        let Some(mut shot) = self.shot.take() else {
            return;
        };
        shot.frame += 1;
        ctx.request_repaint();
        match shot.frame {
            2 => self.shot_project(&mut shot),
            6 if shot.example.is_some() => self.shot_example(&shot),
            9 => {
                self.name_prompt.take();
            }
            12 => self.shot_scene(ctx, &shot),
            _ => {}
        }
        let wait = if shot.running() { RUNNING } else { SETTLE };
        if shot.frame >= wait && !shot.asked {
            shot.asked = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let picture = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        let mut done = shot.frame > GIVE_UP;
        if let Some(image) = picture {
            save_picture(&shot.file, &image);
            done = true;
        }
        if done {
            // The scratch project goes, and with it what the example saved there.
            if let Some(dir) = shot.scratch.take() {
                let _ = std::fs::remove_dir_all(dir);
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.shot = Some(shot);
    }

    /// A project of its own to open the example in.
    fn shot_project(&mut self, shot: &mut Shot) {
        let dir = std::env::temp_dir().join(format!("dunbrec-screenshot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let Ok((project, _)) = Project::create(&dir.join("Demo")) else {
            return;
        };
        shot.scratch = Some(dir);
        self.open_project(&project.file);
    }

    fn shot_example(&mut self, shot: &Shot) {
        let Some(number) = shot.example else { return };
        let Some(index) = number.checked_sub(1).filter(|&i| i < examples().len()) else {
            eprintln!("There is no example {number}");
            return;
        };
        self.request(Pending::Example(index));
    }

    /// What `--show` and `--probe` ask for.
    fn shot_scene(&mut self, ctx: &egui::Context, shot: &Shot) {
        use ribbon::Tab;
        for name in &shot.show {
            match name.as_str() {
                "edit" => self.ribbon.tab = Tab::Edit,
                "simulate" => self.ribbon.tab = Tab::Simulate,
                "instruments" => self.ribbon.tab = Tab::Instruments,
                "learn" => self.ribbon.tab = Tab::Learn,
                "view" => self.ribbon.tab = Tab::View,
                "window" => self.ribbon.tab = Tab::Window,
                "help" => self.ribbon.tab = Tab::Help,
                "file" => self.ribbon.backstage = true,
                "fold" => self.ribbon.minimized = true,
                "scope" => self.bench.show_scope = true,
                "meter" => self.bench.show_meter = true,
                "logic" => self.bench.show_logic = true,
                "spectrum" => self.bench.show_spectrum = true,
                "fgen" => self.analyses.show_fgen = true,
                "serial" => self.serial.show = true,
                "debugger" => self.debugger.show = true,
                "bode" => self.analyses.show_bode = true,
                "transfer" => self.analyses.show_transfer = true,
                "tracer" => self.analyses.show_tracer = true,
                "code" => self.shot_code(),
                "guide" => self.guide.bring_up(ctx),
                "about" => self.show_about = true,
                "shortcuts" => self.show_shortcuts = true,
                "calculators" => self.calculators.open = true,
                "quizzes" => self.quizzes.open = true,
                name if name.starts_with("quiz-") => {
                    self.quizzes.demo(&name["quiz-".len()..]);
                }
                name if name.starts_with("calc-") => {
                    self.calculators.demo(&name["calc-".len()..]);
                }
                "run" => {}
                other => eprintln!("Nothing to show called {other:?}"),
            }
        }
        for (slot, pin) in &shot.probes {
            if !self.shot_probe(slot, pin) {
                eprintln!("Could not probe {slot}={pin}");
            }
        }
        self.bench.probe_revision += 1;
        if shot.running() {
            self.run_pressed(false);
        }
    }

    /// The first source file of the circuit in front, beside its schematic.
    fn shot_code(&mut self) {
        let Some(name) = self.active().doc.schematic().sources.keys().next().cloned() else {
            return;
        };
        self.active_mut().tabs.main_surface_mut().split_right(
            egui_dock::NodeIndex::root(),
            0.5,
            vec![DocTab::Source(name)],
        );
    }

    /// Connect the probe `slot` to the pin `part.pin` (`U1.out`). False if there is no such.
    fn shot_probe(&mut self, slot: &str, pin: &str) -> bool {
        let Some((designator, pin)) = pin.rsplit_once('.') else {
            return false;
        };
        let at: Option<Point> = self
            .active()
            .doc
            .schematic()
            .components
            .iter()
            .filter(|c| c.designator == designator)
            .flat_map(|c| c.pin_positions())
            .find(|(def, _)| def.name == pin)
            .map(|(_, at)| at);
        let Some(at) = at else { return false };
        let index = |prefix: &str, count: usize| {
            slot.strip_prefix(prefix)
                .and_then(|n| n.parse::<usize>().ok())
                .and_then(|n| n.checked_sub(1))
                .filter(|&i| i < count)
        };
        if let Some(i) = index("scope", self.bench.scope_probes.len()) {
            self.bench.scope_probes[i] = Some(at);
        } else if let Some(i) = index("logic", self.bench.logic_probes.len()) {
            self.bench.logic_probes[i] = Some(at);
        } else if slot == "spectrum" {
            self.bench.spectrum_probe = Some(at);
        } else {
            return false;
        }
        true
    }
}

fn save_picture(file: &std::path::Path, image: &egui::ColorImage) {
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let [w, h] = image.size;
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
    let saved = image::RgbaImage::from_raw(w as u32, h as u32, bytes)
        .ok_or_else(|| "the picture had an unexpected size".to_string())
        .and_then(|picture| picture.save(file).map_err(|e| e.to_string()));
    if let Err(why) = saved {
        eprintln!("Could not save the screenshot: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_options_are_taken_out_and_the_rest_is_left() {
        let (shot, rest) = Shot::take(&args(&[
            "--screenshot",
            "a.png",
            "--example",
            "12",
            "--width",
            "1000",
            "--show",
            "Scope,run",
            "--probe",
            "scope2=U1.out",
            "x.dbr",
        ]));
        let shot = shot.unwrap();
        assert_eq!(shot.file, PathBuf::from("a.png"));
        assert_eq!(
            (shot.width, shot.height, shot.example),
            (Some(1000.0), None, Some(12))
        );
        assert_eq!(shot.show, ["scope", "run"]);
        assert_eq!(shot.probes, [("scope2".to_string(), "U1.out".to_string())]);
        assert_eq!(rest, args(&["x.dbr"]));
        assert_eq!(shot.size(), [1000.0, 900.0]);
    }

    #[test]
    fn without_screenshot_the_arguments_are_left_as_they_were() {
        for list in [&["--example", "3"][..], &["a.dbrproj"], &[]] {
            let (shot, rest) = Shot::take(&args(list));
            assert!(shot.is_none());
            assert_eq!(rest, args(list));
        }
    }

    #[test]
    fn the_window_is_never_smaller_than_the_app_allows() {
        let shot = Shot {
            width: Some(100.0),
            height: Some(100.0),
            ..Shot::default()
        };
        assert_eq!(shot.size(), [800.0, 500.0]);
    }
}
