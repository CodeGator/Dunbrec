use super::*;
use crate::RunWithContext as _;
use crate::settings::BarSize;

/// The whole app in a headless context, clicked by the labels it shows.
struct Rig {
    ctx: egui::Context,
    app: DunbrecApp,
    time: f64,
    seen: Vec<(String, egui::Rect)>,
}

impl Rig {
    fn frame(&mut self, events: Vec<egui::Event>) {
        use eframe::App as _;
        self.time += 0.1;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0));
        let mut input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        self.app.raw_input_hook(&self.ctx, &mut input);
        let app = &mut self.app;
        let mut frame = eframe::Frame::_new_kittest();
        let out = self.ctx.run_headless(input, |ui| app.ui(ui, &mut frame));
        if let Some(update) = out.platform_output.accesskit_update {
            // The nodes come in no fixed order, and a word can be shown
            // twice: "Delete" is a dialog's title and its button. Buttons
            // go first, so that a click finds the one that can be clicked.
            let mut nodes: Vec<_> = update.nodes.iter().collect();
            nodes.sort_by_key(|(id, n)| (n.role() != egui::accesskit::Role::Button, id.0));
            self.seen = nodes
                .into_iter()
                .filter_map(|(_, n)| {
                    let text = n.label().or_else(|| n.value())?.to_string();
                    let b = n.bounds()?;
                    let min = egui::pos2(b.x0 as f32, b.y0 as f32);
                    let max = egui::pos2(b.x1 as f32, b.y1 as f32);
                    Some((text, egui::Rect::from_min_max(min, max)))
                })
                .collect();
        }
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }

    /// Click the thing labelled `label`, or failing that one whose label
    /// ends with it.
    fn click(&mut self, label: &str) {
        let at = self
            .seen
            .iter()
            .find(|(text, _)| text == label)
            .or_else(|| self.seen.iter().find(|(text, _)| text.ends_with(label)))
            .unwrap_or_else(|| panic!("nothing labelled {label:?} is shown"))
            .1
            .center();
        self.click_at(at, egui::PointerButton::Primary);
    }

    fn button(at: egui::Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn click_at(&mut self, at: egui::Pos2, button: egui::PointerButton) {
        self.frame(vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.frame(vec![Self::button(at, button, pressed)]);
        }
        self.settle();
    }

    fn drag(&mut self, from: egui::Pos2, to: egui::Pos2) {
        let primary = egui::PointerButton::Primary;
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.frame(vec![Self::button(from, primary, true)]);
        for i in 1..=20 {
            let at = from + (to - from) * (i as f32 / 20.0);
            self.frame(vec![egui::Event::PointerMoved(at)]);
        }
        for _ in 0..8 {
            self.frame(vec![egui::Event::PointerMoved(to)]);
        }
        self.frame(vec![Self::button(to, primary, false)]);
        self.settle();
    }

    /// The middle of the tab of the open circuit called `name`.
    fn circuit_tab(&self, name: &str) -> egui::Pos2 {
        let circuit = self
            .app
            .circuits
            .iter()
            .find(|c| c.name() == name)
            .unwrap_or_else(|| panic!("{name} is not open"));
        self.app
            .circuit_tab_rects
            .iter()
            .find(|(id, _)| *id == circuit.id)
            .unwrap_or_else(|| panic!("{name} has no tab"))
            .1
            .center()
    }

    fn click_circuit(&mut self, name: &str) {
        self.click_at(self.circuit_tab(name), egui::PointerButton::Primary);
    }

    /// The middle of a tab in the active circuit's own row.
    fn file_tab(&self, tab: &DocTab) -> egui::Pos2 {
        self.app
            .file_tab_rects
            .iter()
            .find(|(t, _)| t == tab)
            .unwrap_or_else(|| panic!("no tab {tab:?}"))
            .1
            .center()
    }

    fn active_name(&self) -> String {
        self.app.active().name()
    }

    /// The names of the circuits that have tabs.
    fn open_names(&self) -> Vec<String> {
        self.app
            .open_ids()
            .iter()
            .map(|&id| {
                let i = self.app.index_of(id).unwrap();
                assert!(dock::is_open(&self.app.dock, Pane::Circuit(id)));
                self.app.circuits[i].name()
            })
            .collect()
    }
}

#[test]
fn choosing_a_demo_adds_a_file_to_the_project_and_it_runs_in_real_time() {
    let dir = std::env::temp_dir().join(format!("dunbrec-usedemo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (project, circuit) = Project::create(&dir.join("P")).unwrap();
    let blink = examples()
        .iter()
        .find(|e| e.name == "Arduino blink")
        .expect("the blink example");
    let schematic = (blink.build)();
    let chip = schematic
        .components
        .iter()
        .find(|c| matches!(c.kind, dunbrec_core::ComponentKind::Mcu { .. }))
        .unwrap()
        .id;
    dunbrec_io::dbr::save(&schematic, &circuit).unwrap();

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = DunbrecApp::new(&cc, None, Some(project.file.clone()));
    app.open_path(circuit);
    app.active_mut().canvas.selection = [Item::Component(chip)].into_iter().collect();
    let mut rig = Rig {
        ctx,
        app,
        time: 0.0,
        seen: Vec::new(),
    };
    rig.settle();

    rig.click("Choose…");
    rig.click("blink (assembly)");
    let root = project.root;
    assert!(
        root.join("blink.asm").is_file(),
        "written beside the circuit"
    );
    let app = &rig.app;
    assert!(
        app.project
            .as_ref()
            .unwrap()
            .contains(&root.join("blink.asm"))
    );
    assert!(
        app.active()
            .is_in_front(&DocTab::Source("blink.asm".into())),
        "shown for editing"
    );
    assert!(
        app.active()
            .doc
            .schematic()
            .sources
            .contains_key("blink.asm")
    );

    // On "Auto" it runs as a board would: the light changes every half
    // second of real time (later, on a busy machine).
    rig.click(" Run");
    assert!(
        rig.app.simulation.run().is_some(),
        "{:?}",
        rig.app.simulation.error()
    );
    assert_eq!(rig.app.simulation.run().unwrap().speed, 1.0);
    let mut states = Vec::new();
    let started = std::time::Instant::now();
    // Far sooner than the 12 s a change would take at four scope screens
    // a second, unless the machine is very busy.
    while states.len() < 3 && started.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(30));
        rig.frame(vec![]);
        let lit = rig.app.lit_leds().len();
        if states.last() != Some(&lit) {
            states.push(lit);
        }
    }
    assert!(states.len() >= 3, "the light went on and off: {states:?}");
    // Opening the oscilloscope slows it, and closing it speeds it up.
    rig.app.bench.show_scope = true;
    rig.settle();
    assert!(rig.app.simulation.run().unwrap().speed < 0.1);
    rig.app.bench.show_scope = false;
    rig.settle();
    assert_eq!(rig.app.simulation.run().unwrap().speed, 1.0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A project in a scratch folder with "Blink" (the Arduino blink example)
/// and "Divider" (the first example), and the app with it open.
struct Fixture {
    rig: Rig,
    root: PathBuf,
    blink: PathBuf,
    divider: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn example(name: &str) -> Schematic {
    (examples()
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no example {name}"))
        .build)()
}

fn fixture(tag: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("dunbrec-tabs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (mut project, _) = Project::create(&root.join("P")).unwrap();
    let blink = root.join("Blink.dbr");
    let divider = root.join("Divider.dbr");
    // Its chip runs a compiled program: no source file to begin with.
    let mut s = example("Arduino blink");
    for c in &mut s.components {
        if let dunbrec_core::ComponentKind::Mcu { firmware, .. } = &mut c.kind {
            *firmware = "blink.hex".into();
        }
    }
    let image = dunbrec_mcu::programs::builtin("blink").unwrap();
    std::fs::write(root.join("blink.hex"), dunbrec_mcu::hex::write(&image)).unwrap();
    dunbrec_io::dbr::save(&s, &blink).unwrap();
    dunbrec_io::dbr::save(&(examples()[0].build)(), &divider).unwrap();
    project
        .add_files(&[blink.clone(), divider.clone()])
        .unwrap();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let app = DunbrecApp::new(&cc, None, Some(project.file.clone()));
    let mut rig = Rig {
        ctx,
        app,
        time: 0.0,
        seen: Vec::new(),
    };
    rig.settle();
    Fixture {
        rig,
        root,
        blink,
        divider,
    }
}

impl Fixture {
    fn open(&mut self, path: &std::path::Path) {
        self.rig.app.request(Pending::OpenPath(path.to_path_buf()));
        self.rig.settle();
    }

    fn open_both(&mut self) {
        self.open(&self.blink.clone());
        self.open(&self.divider.clone());
    }

    /// Leave a circuit that is new to the project open and unsaved, as one
    /// whose save failed is.
    fn leave_unsaved(&mut self) {
        assert!(self.rig.app.name_prompt.take().is_some(), "was asked");
        self.rig.settle();
    }

    fn add_a_resistor(&mut self) {
        self.rig.app.active_mut().doc.edit(|s| {
            s.add_component(
                dunbrec_core::ComponentKind::Resistor { resistance: 1e3 },
                dunbrec_core::Point::new(60, 60),
            )
        });
        self.rig.settle();
    }

    fn parts(path: &std::path::Path) -> usize {
        dunbrec_io::dbr::load(path).unwrap().components.len()
    }

    fn chip(&self) -> dunbrec_core::ComponentId {
        self.rig
            .app
            .active()
            .doc
            .schematic()
            .components
            .iter()
            .find(|c| matches!(c.kind, dunbrec_core::ComponentKind::Mcu { .. }))
            .expect("a microcontroller")
            .id
    }

    /// Give the active circuit's chip its own assembly blink.
    fn give_the_chip_a_file(&mut self) {
        let request = DemoRequest {
            chip: self.chip(),
            demo: "blink",
            language: SourceLanguage::Asm,
        };
        let ctx = self.rig.ctx.clone();
        self.rig.app.use_demo(&ctx, request);
        self.rig.settle();
    }
}

#[test]
fn each_open_circuit_has_a_tab_and_its_own_schematic() {
    let mut f = fixture("two");
    assert!(f.rig.open_names().is_empty());
    f.open_both();
    assert_eq!(f.rig.open_names(), ["Blink", "Divider"]);
    assert_eq!(f.rig.active_name(), "Divider", "the one just opened");
    let divider = f.rig.app.active().doc.schematic().clone();
    f.rig.click_circuit("Blink");
    assert_eq!(f.rig.active_name(), "Blink");
    assert_ne!(f.rig.app.active().doc.schematic(), &divider);
    assert_eq!(f.rig.app.title, "Blink — Dunbrec");
    assert!(!f.rig.app.file_tab_rects.is_empty(), "its second row");
    f.rig.click_circuit("Divider");
    assert_eq!(f.rig.app.active().doc.schematic(), &divider);
    // Opening one that is open goes to its tab.
    f.open(&f.blink.clone());
    assert_eq!(f.rig.open_names(), ["Blink", "Divider"]);
    assert_eq!(f.rig.active_name(), "Blink");
    // An example has no file, and is named after what it is.
    f.rig.app.request(Pending::Example(0));
    f.rig.settle();
    assert_eq!(f.rig.active_name(), examples()[0].name);
    assert_eq!(f.rig.open_names().len(), 3);
}

#[test]
fn a_circuit_tab_cannot_be_dragged_out_of_the_row() {
    let mut f = fixture("drag");
    f.open_both();
    let before = format!("{:?}", f.rig.app.dock.iter_all_tabs().count());
    for to in [
        egui::pos2(800.0, 450.0),
        egui::pos2(1150.0, 450.0),
        egui::pos2(60.0, 60.0),
    ] {
        let from = f.rig.circuit_tab("Blink");
        f.rig.drag(from, to);
        let central = f.rig.app.dock.find_tab(&Pane::Workspace).unwrap();
        for id in f.rig.app.open_ids() {
            let at = f.rig.app.dock.find_tab(&Pane::Circuit(id)).unwrap();
            assert_eq!(
                (at.surface, at.node),
                (central.surface, central.node),
                "dropped at {to:?}"
            );
        }
        assert_eq!(
            format!("{:?}", f.rig.app.dock.iter_all_tabs().count()),
            before
        );
        assert_eq!(f.rig.app.dock.surfaces_count(), 1);
    }
}

#[test]
fn only_the_active_circuit_runs() {
    let mut f = fixture("run");
    f.open_both();
    f.rig.click_circuit("Blink");
    f.rig.click(" Run");
    assert!(
        f.rig.app.simulation.run().is_some(),
        "{:?}",
        f.rig.app.simulation.error()
    );
    // Its own tabs do not stop it.
    let at = f.rig.file_tab(&DocTab::Schematic);
    f.rig.click_at(at, egui::PointerButton::Primary);
    assert!(f.rig.app.simulation.run().is_some());
    f.rig.click_circuit("Divider");
    assert!(f.rig.app.simulation.run().is_none(), "stopped on leaving");
    f.rig.click_circuit("Blink");
    assert!(f.rig.app.simulation.run().is_none(), "and stays stopped");
}

#[test]
fn instruments_follow_the_circuit_and_copies_cross_over() {
    let mut f = fixture("tools");
    f.open_both();
    f.rig.click_circuit("Blink");
    f.rig.app.bench.show_scope = true;
    f.rig.app.bench.scope_probes[0] = Some(dunbrec_core::Point::new(1, 2));
    f.rig.app.active_mut().select_all();
    f.rig.app.active_mut().copy();
    let copied = f.rig.app.active().doc.schematic().components.len();
    f.rig.settle();
    f.rig.click_circuit("Divider");
    assert!(f.rig.app.bench.show_scope, "the window stays up");
    assert_eq!(f.rig.app.bench.scope_probes[0], None, "other probes");
    let before = f.rig.app.active().doc.schematic().components.len();
    f.rig.app.active_mut().paste();
    assert_eq!(
        f.rig.app.active().doc.schematic().components.len(),
        before + copied
    );
    f.rig.app.bench.show_scope = false;
    f.rig.settle();
    f.rig.click_circuit("Blink");
    assert!(!f.rig.app.bench.show_scope);
    assert_eq!(
        f.rig.app.bench.scope_probes[0],
        Some(dunbrec_core::Point::new(1, 2))
    );
}

#[test]
fn closing_a_tab_asks_only_about_that_circuit() {
    let mut f = fixture("close");
    f.open_both();
    // A saved circuit that is not in front just goes, and nothing else
    // changes.
    f.rig.click_circuit("Blink");
    f.rig.click(" Run");
    let middle = egui::PointerButton::Middle;
    f.rig.click_at(f.rig.circuit_tab("Divider"), middle);
    assert_eq!(f.rig.open_names(), ["Blink"]);
    assert!(f.rig.app.pending.is_none() && f.rig.app.simulation.run().is_some());
    // An unsaved one is brought to the front to be asked about.
    f.open(&f.divider.clone());
    f.add_a_resistor();
    f.rig.click_circuit("Blink");
    f.rig.click_at(f.rig.circuit_tab("Divider"), middle);
    assert_eq!(f.rig.active_name(), "Divider");
    assert!(f.rig.app.pending.is_some());
    f.rig.click("Keep editing");
    assert_eq!(f.rig.open_names(), ["Blink", "Divider"]);
    f.rig.click_at(f.rig.circuit_tab("Divider"), middle);
    f.rig.click("Discard changes");
    assert_eq!(f.rig.open_names(), ["Blink"]);
    // The last one leaves the central area empty.
    f.rig.click_at(f.rig.circuit_tab("Blink"), middle);
    assert!(f.rig.open_names().is_empty() && !f.rig.app.circuit_open);
    assert!(dock::is_open(&f.rig.app.dock, Pane::Workspace));
    assert_eq!(f.rig.app.title, "P — Dunbrec");
}

#[test]
fn leaving_with_several_unsaved_circuits_asks_once_and_saves_them_all() {
    let mut f = fixture("quit");
    f.open_both();
    let (blink, divider) = (Fixture::parts(&f.blink), Fixture::parts(&f.divider));
    f.add_a_resistor();
    f.rig.click_circuit("Blink");
    f.add_a_resistor();
    f.rig.app.request(Pending::Quit);
    f.rig.settle();
    assert!(!f.rig.app.allow_close);
    f.rig.click("Cancel");
    assert!(f.rig.app.pending.is_none() && !f.rig.app.allow_close);
    f.rig.app.request(Pending::Quit);
    f.rig.settle();
    f.rig.click("Save all");
    assert!(f.rig.app.allow_close);
    assert_eq!(Fixture::parts(&f.blink), blink + 1);
    assert_eq!(Fixture::parts(&f.divider), divider + 1);
}

#[test]
fn closing_the_project_closes_every_circuit() {
    let mut f = fixture("project");
    f.open_both();
    f.add_a_resistor();
    let parts = Fixture::parts(&f.divider);
    f.rig.app.request(Pending::CloseProject);
    f.rig.settle();
    // One unsaved circuit, so it is named.
    f.rig.click("Discard changes");
    assert!(f.rig.app.project.is_none() && !f.rig.app.circuit_open);
    assert_eq!(f.rig.app.circuits.len(), 1);
    assert_eq!(Fixture::parts(&f.divider), parts);
}

#[test]
fn deleting_a_circuit_file_closes_its_tab() {
    let mut f = fixture("delete");
    f.open_both();
    f.rig.app.delete_in_project(&f.divider.clone());
    f.rig.settle();
    assert_eq!(f.rig.open_names(), ["Blink"]);
    assert!(!f.divider.exists());
}

#[test]
fn a_source_file_has_a_named_tab_beside_its_schematic() {
    let mut f = fixture("files");
    f.open_both();
    f.rig.click_circuit("Blink");
    f.give_the_chip_a_file();
    let file = DocTab::Source("blink.asm".into());
    assert!(f.rig.app.active().is_in_front(&file));
    assert_eq!(
        source_title(f.rig.app.active().doc.schematic(), "blink.asm"),
        "U1: blink.asm"
    );
    let at = f.rig.file_tab(&DocTab::Schematic);
    f.rig.click_at(at, egui::PointerButton::Primary);
    assert!(f.rig.app.active().is_in_front(&DocTab::Schematic));
    let at = f.rig.file_tab(&file);
    f.rig.click_at(at, egui::PointerButton::Primary);
    assert!(f.rig.app.active().is_in_front(&file));
    // Closing the file's tab keeps the file with the circuit.
    f.rig
        .click_at(f.rig.file_tab(&file), egui::PointerButton::Middle);
    assert!(f.rig.app.active().tabs.find_tab(&file).is_none());
    assert!(
        f.rig
            .app
            .active()
            .doc
            .schematic()
            .sources
            .contains_key("blink.asm")
    );
    // The other circuit has no such tab; picking the file in the project
    // goes to the circuit that has it.
    f.rig.click_circuit("Divider");
    assert!(f.rig.app.file_tab_rects.iter().all(|(t, _)| *t != file));
    f.rig
        .app
        .run_project_command(project_ui::Command::OpenCircuitSource {
            circuit: f.blink.clone(),
            name: "blink.asm".into(),
        });
    f.rig.settle();
    assert_eq!(f.rig.active_name(), "Blink");
    assert!(f.rig.app.active().is_in_front(&file));
}

#[test]
fn two_circuits_never_share_a_source_file() {
    let mut f = fixture("shared");
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    assert!(f.rig.app.save(false));
    // A second circuit whose chip names the same file.
    let copy = f.root.join("Copy.dbr");
    std::fs::copy(&f.blink, &copy).unwrap();
    f.rig.app.project.as_mut().unwrap().add_file(&copy).unwrap();
    f.open(&copy);
    assert_eq!(f.rig.open_names(), ["Blink"], "asked first");
    f.rig.click("Cancel");
    assert!(f.rig.app.shared_ask.is_none());
    assert_eq!(f.rig.open_names(), ["Blink"]);

    f.open(&copy);
    f.rig.click("Make a copy");
    assert_eq!(f.rig.open_names(), ["Blink", "Copy"]);
    let circuit = f.rig.app.active();
    assert!(circuit.doc.is_dirty(), "the new name is not saved yet");
    assert!(!circuit.doc.can_undo(), "undo cannot share the file again");
    let sources: Vec<&String> = circuit.doc.schematic().sources.keys().collect();
    assert_eq!(sources, ["blink2.asm"]);
    assert_eq!(
        source_title(circuit.doc.schematic(), "blink2.asm"),
        "U1: blink2.asm"
    );
    let new = f.root.join("blink2.asm");
    assert!(new.is_file());
    assert!(f.rig.app.project.as_ref().unwrap().contains(&new));
    // Once saved, the circuit opens again without a question.
    assert!(f.rig.app.save(false));
    assert!(!f.rig.app.active().doc.is_dirty());
    let id = f.rig.app.active().id;
    f.rig.app.request(Pending::CloseCircuit(id));
    f.open(&copy);
    assert!(f.rig.app.shared_ask.is_none());
    assert_eq!(f.rig.open_names(), ["Blink", "Copy"]);
}

/// Draw frames until the run that is waiting has started or given up.
fn wait_for_the_build(rig: &mut Rig) {
    let started = std::time::Instant::now();
    while rig.app.simulation.is_building() {
        assert!(started.elapsed().as_secs() < 180, "the build never ended");
        std::thread::sleep(std::time::Duration::from_millis(50));
        rig.frame(vec![]);
    }
    rig.settle();
}

/// Runs the real Arduino tool, and does nothing on a machine without it.
#[test]
fn run_builds_a_changed_sketch_before_it_starts() {
    if dunbrec_mcu::arduino::find_cli().is_none() {
        eprintln!("arduino-cli not installed: skipped");
        return;
    }
    let mut f = fixture("autobuild");
    f.open(&f.blink.clone());
    let chip = f.chip();
    let ctx = f.rig.ctx.clone();
    f.rig.app.use_demo(
        &ctx,
        DemoRequest {
            chip,
            demo: "blink",
            language: SourceLanguage::Cpp,
        },
    );
    f.rig.settle();
    let set = |f: &mut Fixture, from: &str, to: &str| {
        f.rig.app.active_mut().doc.edit(|s| {
            let file = s.sources.get_mut("blink.ino").unwrap();
            assert!(file.text.contains(from), "{from}");
            file.text = file.text.replacen(from, to, 1);
        });
        f.rig.settle();
    };
    // A change, then straight to Run (a time no other test builds).
    set(&mut f, "ON_MS = 500", "ON_MS = 137");
    f.rig.click(" Run");
    assert!(
        f.rig.app.simulation.run().is_none(),
        "not before it is built"
    );
    assert!(f.rig.app.simulation.is_building());
    wait_for_the_build(&mut f.rig);
    assert!(
        f.rig.app.simulation.run().is_some(),
        "{:?}",
        f.rig.app.simulation.error()
    );

    // A mistake: nothing starts, and the file with it is shown.
    f.rig.app.stop_sim();
    set(&mut f, "digitalWrite(LED_PIN, HIGH);", "oops();");
    let at = f.rig.file_tab(&DocTab::Schematic);
    f.rig.click_at(at, egui::PointerButton::Primary);
    f.rig.click(" Run");
    wait_for_the_build(&mut f.rig);
    assert!(f.rig.app.simulation.run().is_none());
    let why = f
        .rig
        .app
        .simulation
        .error()
        .map(str::to_string)
        .expect("said");
    assert!(
        why.contains("blink.ino did not build") && why.contains("oops"),
        "{why}"
    );
    assert!(
        f.rig
            .app
            .active()
            .is_in_front(&DocTab::Source("blink.ino".into()))
    );
    assert!(f.rig.app.message.is_some());
    f.rig.click("OK");

    // Stopping when nothing runs does not take back why it did not start.
    f.rig.app.stop_sim();
    assert!(f.rig.app.simulation.error().is_some());

    // Corrected, and Run again; then a run that is called off.
    set(&mut f, "oops();", "digitalWrite(LED_PIN, HIGH);");
    set(&mut f, "ON_MS = 137", "ON_MS = 139");
    f.rig.click(" Run");
    assert!(f.rig.app.simulation.is_building());
    f.rig.click(" Stop");
    assert!(!f.rig.app.simulation.is_building() && f.rig.app.simulation.run().is_none());
    f.rig.click(" Run");
    wait_for_the_build(&mut f.rig);
    assert!(
        f.rig.app.simulation.run().is_some(),
        "{:?}",
        f.rig.app.simulation.error()
    );
}

/// Whether some label on screen is exactly `label`.
fn shows(f: &Fixture, label: &str) -> bool {
    f.rig.seen.iter().any(|(text, _)| text == label)
}

fn double_click(rig: &mut Rig, label: &str) {
    let at = rig
        .seen
        .iter()
        .find(|(text, _)| text == label)
        .unwrap_or_else(|| panic!("nothing labelled {label:?} is shown"))
        .1
        .center();
    let primary = egui::PointerButton::Primary;
    rig.frame(vec![egui::Event::PointerMoved(at)]);
    for pressed in [true, false, true, false] {
        rig.frame(vec![Rig::button(at, primary, pressed)]);
    }
    rig.settle();
}

fn firmware_of(f: &Fixture) -> String {
    let code = f.rig.app.active().code().expect("a circuit file");
    code.chips[0].firmware.clone()
}

fn set_firmware(f: &mut Fixture, to: &str) {
    let chip = f.chip();
    f.rig.app.active_mut().doc.edit(|s| {
        if let dunbrec_core::ComponentKind::Mcu { firmware, .. } =
            &mut s.component_mut(chip).unwrap().kind
        {
            *firmware = to.into();
        }
    });
    f.rig.settle();
}

#[test]
fn the_project_panel_follows_what_the_chips_run() {
    let mut f = fixture("panel");
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    // Under its circuit at once, before anything is saved.
    assert!(shows(&f, "📝 U1: blink.asm"));
    assert!(!shows(&f, "📝 blink.asm"));
    // Without its chip, the file is no circuit's.
    let chip = f.chip();
    f.rig.app.active_mut().canvas.selection = [Item::Component(chip)].into_iter().collect();
    f.rig.app.active_mut().delete_selection();
    f.rig.settle();
    assert!(shows(&f, "📝 blink.asm"), "at the bottom");
    assert!(!shows(&f, "📝 U1: blink.asm"));
    f.rig.app.active_mut().doc.undo();
    f.rig.settle();
    assert!(shows(&f, "📝 U1: blink.asm") && !shows(&f, "📝 blink.asm"));
    // A chip pointed at a file nothing lists: listed, and given a tab.
    std::fs::write(f.root.join("typed.asm"), "nop\n").unwrap();
    set_firmware(&mut f, "typed.asm");
    let project = f.rig.app.project.as_ref().unwrap();
    assert!(project.contains(&f.root.join("typed.asm")));
    assert!(
        f.rig
            .app
            .active()
            .doc
            .schematic()
            .sources
            .contains_key("typed.asm")
    );
    assert!(shows(&f, "📝 U1: typed.asm"));
    assert!(shows(&f, "📝 blink.asm"), "at the bottom again");
    assert!(f.rig.app.shared_edit.is_none());
    // Double-clicking a file shows its tab, from another circuit too.
    f.open(&f.divider.clone());
    double_click(&mut f.rig, "📝 U1: typed.asm");
    assert_eq!(f.rig.active_name(), "Blink");
    assert!(
        f.rig
            .app
            .active()
            .is_in_front(&DocTab::Source("typed.asm".into()))
    );
    // A file the disk has lost shows as such.
    std::fs::remove_file(f.root.join("typed.asm")).unwrap();
    f.rig.settle();
    assert!(shows(&f, "⚠ U1: typed.asm"));
}

#[test]
fn a_spare_file_is_given_to_the_chip_the_user_picks() {
    let mut f = fixture("assign");
    std::fs::write(f.root.join("spare.asm"), "nop\n").unwrap();
    let spare = f.root.join("spare.asm");
    f.rig
        .app
        .project
        .as_mut()
        .unwrap()
        .add_file(&spare)
        .unwrap();
    f.rig.settle();
    // No circuit is open: choosing one opens it.
    menu_of(&mut f, "📝 spare.asm");
    f.rig.click("Assign to a chip…");
    assert!(f.rig.app.assign_ask.is_some());
    f.rig.click("Cancel");
    assert!(f.rig.app.assign_ask.is_none() && !f.rig.app.circuit_open);
    menu_of(&mut f, "📝 spare.asm");
    f.rig.click("Assign to a chip…");
    f.rig.click("Use it");
    assert_eq!(f.rig.open_names(), ["Blink"]);
    assert_eq!(firmware_of(&f), "spare.asm");
    assert!(f.rig.app.active().doc.is_dirty());
    assert!(
        f.rig
            .app
            .active()
            .is_in_front(&DocTab::Source("spare.asm".into()))
    );
    assert!(shows(&f, "📝 U1: spare.asm") && !shows(&f, "📝 spare.asm"));
    assert!(f.rig.app.shared_edit.is_none());
}

#[test]
fn unsaved_text_moves_with_a_file_to_another_circuit() {
    let mut f = fixture("move");
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    assert!(f.rig.app.save(false));
    // Edit it, then stop using it, without saving.
    f.rig
        .app
        .active_mut()
        .doc
        .edit(|s| s.sources.get_mut("blink.asm").unwrap().text = "; edited\nnop\n".into());
    set_firmware(&mut f, "blink.hex");
    let other = f.root.join("Other.dbr");
    dunbrec_io::dbr::save(&example("Arduino blink"), &other).unwrap();
    f.rig
        .app
        .project
        .as_mut()
        .unwrap()
        .add_file(&other)
        .unwrap();
    let chip = f.chip();
    f.rig.app.assign(&f.root.join("blink.asm"), other, chip);
    f.rig.settle();
    assert_eq!(f.rig.active_name(), "Other");
    assert_eq!(
        f.rig.app.active().doc.schematic().sources["blink.asm"].text,
        "; edited\nnop\n"
    );
    let first = &f.rig.app.circuits[0];
    assert!(!first.doc.schematic().sources.contains_key("blink.asm"));
}

#[test]
fn a_chip_given_another_circuits_file_is_asked_about() {
    let mut f = fixture("steal");
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    assert!(f.rig.app.save(false));
    let id = f.rig.app.active().id;
    f.rig.app.request(Pending::CloseCircuit(id));
    // The owner is closed: its file says it uses blink.asm.
    let other = f.root.join("Other.dbr");
    dunbrec_io::dbr::save(&example("Arduino blink"), &other).unwrap();
    f.rig
        .app
        .project
        .as_mut()
        .unwrap()
        .add_file(&other)
        .unwrap();
    f.open(&other);
    set_firmware(&mut f, "blink.asm");
    assert!(f.rig.app.shared_edit.is_some());
    f.rig.click("Undo the change");
    assert_eq!(firmware_of(&f), "blink.ino", "its own, as it opened");
    assert!(f.rig.app.shared_edit.is_none());
    set_firmware(&mut f, "blink.asm");
    f.rig.click("Make a copy");
    assert_eq!(firmware_of(&f), "blink2.asm");
    assert!(f.root.join("blink2.asm").is_file());
    assert!(f.rig.app.shared_edit.is_none());
    assert!(shows(&f, "📝 U1: blink2.asm") && shows(&f, "📝 U1: blink.asm"));
}

#[test]
fn circuits_that_already_share_a_file_can_still_open() {
    let mut f = fixture("old-share");
    std::fs::write(f.root.join("both.asm"), "nop\n").unwrap();
    let mut s = example("Arduino blink");
    for c in &mut s.components {
        if let dunbrec_core::ComponentKind::Mcu { firmware, .. } = &mut c.kind {
            *firmware = "both.asm".into();
        }
    }
    let other = f.root.join("Other.dbr");
    dunbrec_io::dbr::save(&s, &f.blink).unwrap();
    dunbrec_io::dbr::save(&s, &other).unwrap();
    let project = f.rig.app.project.as_mut().unwrap();
    project.add_file(&other).unwrap();
    f.rig.app.refresh_project();
    f.rig.settle();
    assert!(shows(&f, "📝 U1: both.asm") && !shows(&f, "⚠ U1: both.asm"));
    f.open(&f.blink.clone());
    assert!(f.rig.app.shared_ask.is_some());
    f.rig.click("Open as it is");
    assert_eq!(f.rig.open_names(), ["Blink"]);
    assert!(!f.rig.app.active().doc.is_dirty());
    assert!(shows(&f, "⚠ U1: both.asm"), "marked once open");
    // The other cannot also be open without its own copy.
    f.open(&other);
    assert!(!shows(&f, "Open as it is"));
    f.rig.click("Make a copy");
    assert_eq!(f.rig.open_names(), ["Blink", "Other"]);
    assert_eq!(firmware_of(&f), "both2.asm");
    assert!(f.rig.app.shared_edit.is_none());
}

#[test]
fn deleting_a_used_file_names_the_chips_that_use_it() {
    let mut f = fixture("warn");
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    f.rig
        .app
        .run_project_command(project_ui::Command::AskDelete(f.root.join("blink.asm")));
    f.rig.settle();
    assert!(shows(&f, "U1 in Blink uses blink.asm."), "{:?}", f.rig.seen);
    f.rig.click("Cancel");
    assert!(f.root.join("blink.asm").is_file());
}

#[test]
fn nothing_is_reported_about_circuits_that_are_not_open() {
    let mut f = fixture("quiet");
    // A circuit whose chip names a file that is not there.
    let mut s = example("Arduino blink");
    for c in &mut s.components {
        if let dunbrec_core::ComponentKind::Mcu { firmware, .. } = &mut c.kind {
            *firmware = "lost.asm".into();
        }
    }
    dunbrec_io::dbr::save(&s, &f.blink).unwrap();
    f.rig.app.refresh_project();
    f.rig.settle();
    assert!(shows(&f, "📝 U1: lost.asm") && !shows(&f, "⚠ U1: lost.asm"));
    // The default layout shows Checks and Values: they have no circuit.
    assert!(shows(&f, "No circuit open"));
    let complains = |f: &Fixture| {
        f.rig
            .seen
            .iter()
            .any(|(text, _)| text.contains("Place some parts") || text.contains("wiring problems"))
    };
    assert!(!complains(&f), "{:?}", f.rig.seen);
    // Opening it says what is wrong.
    f.open(&f.blink.clone());
    assert!(f.rig.app.message.is_some());
    f.rig.click("OK");
    assert!(shows(&f, "⚠ U1: lost.asm"));
    assert!(!shows(&f, "No circuit open"));
}

#[test]
fn a_missing_file_can_be_removed_from_the_panel() {
    let mut f = fixture("lost");
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    assert!(f.rig.app.save(false));
    let id = f.rig.app.active().id;
    f.rig.app.request(Pending::CloseCircuit(id));
    std::fs::remove_file(f.root.join("blink.asm")).unwrap();
    f.open(&f.blink.clone());
    f.rig.click("OK");
    let secondary = egui::PointerButton::Secondary;
    let row = |f: &Fixture| {
        f.rig
            .seen
            .iter()
            .find(|(text, _)| text == "⚠ U1: blink.asm")
            .expect("the missing file is shown")
            .1
            .center()
    };
    f.rig.click_at(row(&f), secondary);
    f.rig.click("Remove from project");
    assert!(shows(&f, "U1 in Blink uses blink.asm."), "{:?}", f.rig.seen);
    assert!(shows(&f, "Nothing is deleted from the disk."));
    f.rig.click("Remove");
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
    assert_eq!(firmware_of(&f), "");
    assert!(!shows(&f, "⚠ U1: blink.asm") && !shows(&f, "📝 blink.asm"));
    assert!(
        !f.rig
            .app
            .project
            .as_ref()
            .unwrap()
            .contains(&f.root.join("blink.asm"))
    );
    assert!(f.rig.app.active().doc.is_dirty());
    f.rig.app.active_mut().doc.undo();
    f.rig.settle();
    assert_eq!(firmware_of(&f), "blink.asm");
}

#[test]
fn deleting_a_file_leaves_no_closed_circuit_asking_for_it() {
    let mut f = fixture("forget");
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    assert!(f.rig.app.save(false));
    let id = f.rig.app.active().id;
    f.rig.app.request(Pending::CloseCircuit(id));
    f.rig.app.delete_in_project(&f.root.join("blink.asm"));
    f.rig.settle();
    assert!(!f.root.join("blink.asm").exists());
    let saved = dunbrec_io::dbr::load(&f.blink).unwrap();
    let code = project::code_of(&saved, &f.blink, &f.root);
    assert_eq!(code.chips[0].firmware, "");
    f.open(&f.blink.clone());
    assert!(f.rig.app.message.is_none());
}

/// Right-click the row labelled `label`.
fn menu_of(f: &mut Fixture, label: &str) {
    let at = f
        .rig
        .seen
        .iter()
        .find(|(text, _)| text == label)
        .unwrap_or_else(|| panic!("no row {label:?}: {:?}", f.rig.seen))
        .1
        .center();
    f.rig.click_at(at, egui::PointerButton::Secondary);
}

/// "Blink" with its own assembly file, saved and closed.
fn blink_with_a_file(tag: &str) -> Fixture {
    let mut f = fixture(tag);
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    assert!(f.rig.app.save(false));
    let id = f.rig.app.active().id;
    f.rig.app.request(Pending::CloseCircuit(id));
    f.rig.settle();
    f
}

#[test]
fn circuits_and_source_files_have_the_same_menu() {
    let mut f = blink_with_a_file("menus");
    for row in ["⚡ Blink", "📝 U1: blink.asm"] {
        menu_of(&mut f, row);
        for item in [
            "Open",
            "Open file location",
            "Rename…",
            "Remove from project",
            "Delete from disk…",
        ] {
            assert!(shows(&f, item), "{row}: {item}");
        }
        for gone in ["New", "Folder…", "Add existing file…"] {
            assert!(!shows(&f, gone), "{row}: {gone}");
        }
        f.rig
            .click_at(egui::pos2(900.0, 500.0), egui::PointerButton::Primary);
    }
}

#[test]
fn deleting_a_circuit_deletes_its_source_files() {
    let mut f = blink_with_a_file("delete-all");
    // One file another circuit also uses, and one no circuit uses.
    std::fs::write(f.root.join("spare.asm"), "nop\n").unwrap();
    let spare = f.root.join("spare.asm");
    f.rig
        .app
        .project
        .as_mut()
        .unwrap()
        .add_file(&spare)
        .unwrap();
    f.rig.settle();
    menu_of(&mut f, "⚡ Blink");
    f.rig.click("Delete from disk…");
    assert!(shows(
        &f,
        "Delete the circuit “Blink” and its source files?"
    ));
    assert!(shows(&f, "•  blink.asm"), "{:?}", f.rig.seen);
    assert!(shows(
        &f,
        "They go to the Recycle Bin, so you can get them back."
    ));
    f.rig.click("Cancel");
    assert!(f.blink.is_file() && f.root.join("blink.asm").is_file());
    menu_of(&mut f, "⚡ Blink");
    f.rig.click("Delete from disk…");
    f.rig.click("Delete");
    assert!(!f.blink.exists() && !f.root.join("blink.asm").exists());
    assert!(spare.is_file(), "not the circuit's");
    let project = f.rig.app.project.as_ref().unwrap();
    assert!(!project.contains(&f.root.join("blink.asm")) && project.contains(&spare));
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
}

#[test]
fn a_shared_file_outlives_one_of_its_circuits() {
    let mut f = blink_with_a_file("delete-shared");
    let twin = f.root.join("Twin.dbr");
    std::fs::copy(&f.blink, &twin).unwrap();
    f.rig.app.project.as_mut().unwrap().add_file(&twin).unwrap();
    f.rig.settle();
    f.rig
        .app
        .run_project_command(project_ui::Command::AskDelete(f.blink.clone()));
    f.rig.settle();
    assert!(shows(&f, "Delete the circuit “Blink”?"), "{:?}", f.rig.seen);
    assert!(shows(&f, "•  blink.asm  (Twin)"));
    f.rig.click("Delete");
    assert!(!f.blink.exists() && f.root.join("blink.asm").is_file());
}

#[test]
fn removing_a_circuit_takes_its_files_out_and_leaves_the_disk_alone() {
    let mut f = blink_with_a_file("remove-circuit");
    menu_of(&mut f, "⚡ Blink");
    f.rig.click("Remove from project");
    assert!(f.rig.app.confirm_delete.is_none(), "nothing to ask");
    let source = f.root.join("blink.asm");
    assert!(f.blink.is_file() && source.is_file());
    let project = f.rig.app.project.as_ref().unwrap();
    assert!(!project.contains(&f.blink) && !project.contains(&source));
    assert!(!shows(&f, "📝 blink.asm"));
}

#[test]
fn a_new_file_is_made_from_the_chips_properties() {
    let mut f = fixture("new-for-chip");
    // A chip without a file is nothing to show in the project.
    let under_blink = |f: &Fixture| {
        f.rig
            .seen
            .iter()
            .any(|(text, _)| text.contains("U1:") || text.contains("no program"))
    };
    assert!(!under_blink(&f), "{:?}", f.rig.seen);
    f.open(&f.blink.clone());
    let chip = f.chip();
    f.rig.app.active_mut().canvas.selection = [Item::Component(chip)].into_iter().collect();
    f.rig.settle();
    for (item, file) in [
        ("New assembly file…", "main.asm"),
        ("New Arduino sketch…", "sketch.ino"),
    ] {
        f.rig.click("Source file");
        f.rig.click(item);
        assert!(shows(&f, "Name of the new file for U1 in Blink:"));
        f.rig.click("Create");
        assert_eq!(firmware_of(&f), file);
        assert!(f.root.join(file).is_file());
        assert!(
            f.rig
                .app
                .project
                .as_ref()
                .unwrap()
                .contains(&f.root.join(file))
        );
        assert!(f.rig.app.active().is_in_front(&DocTab::Source(file.into())));
        assert!(shows(&f, &format!("📝 U1: {file}")));
        assert!(f.rig.app.shared_edit.is_none() && f.rig.app.message.is_none());
    }
    // Removing the file leaves just the circuit.
    menu_of(&mut f, "📝 U1: sketch.ino");
    f.rig.click("Remove from project");
    f.rig.click("Remove");
    assert!(!under_blink(&f), "{:?}", f.rig.seen);
    assert!(shows(&f, "📝 main.asm") && !shows(&f, "📝 sketch.ino"));
    assert_eq!(firmware_of(&f), "");
    assert!(f.root.join("sketch.ino").is_file());
    // A circuit with no file yet keeps the new one until it is saved.
    f.rig.app.request(Pending::Example(8));
    f.rig.settle();
    f.leave_unsaved();
    let chip = f.chip();
    f.rig.app.new_source_for(chip, SourceLanguage::Asm);
    assert!(f.rig.app.name_prompt.is_none(), "no name is asked for");
    assert!(
        f.rig
            .app
            .active()
            .doc
            .schematic()
            .sources
            .contains_key("main.asm")
    );
}

fn ctrl_tab(rig: &mut Rig, shift: bool) {
    let modifiers = Modifiers {
        ctrl: true,
        command: true,
        shift,
        ..Default::default()
    };
    for pressed in [true, false] {
        rig.frame(vec![egui::Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }]);
    }
    rig.settle();
}

/// "Blink", "Divider" and an example, in that order, the last in front.
fn three_open(tag: &str) -> (Fixture, String) {
    let mut f = fixture(tag);
    f.open_both();
    f.rig.app.request(Pending::Example(1));
    f.rig.settle();
    f.leave_unsaved();
    let third = f.rig.active_name();
    (f, third)
}

#[test]
fn ctrl_tab_goes_round_the_circuits_in_tab_order() {
    let (mut f, third) = three_open("cycle");
    ctrl_tab(&mut f.rig, false);
    assert_eq!(f.rig.active_name(), "Blink", "round from the last");
    ctrl_tab(&mut f.rig, false);
    assert_eq!(f.rig.active_name(), "Divider");
    ctrl_tab(&mut f.rig, true);
    ctrl_tab(&mut f.rig, true);
    assert_eq!(f.rig.active_name(), third, "and back round");
    // The order is the tabs', wherever they have been dragged.
    let from = f.rig.circuit_tab(&third);
    let to = f.rig.circuit_tab("Blink") - egui::vec2(20.0, 0.0);
    f.rig.drag(from, to);
    assert_eq!(
        dock::circuit_order(&f.rig.app.dock)[0],
        f.rig.app.active().id
    );
    ctrl_tab(&mut f.rig, false);
    assert_eq!(f.rig.active_name(), "Blink");
}

#[test]
fn ctrl_tab_leaves_the_text_alone_stops_the_run_and_waits_for_questions() {
    let mut f = fixture("cycle-typing");
    f.open_both();
    f.rig.click_circuit("Blink");
    f.give_the_chip_a_file();
    let text = f.rig.app.active().doc.schematic().sources["blink.asm"]
        .text
        .clone();
    // Put the cursor in the source file.
    f.rig
        .click_at(egui::pos2(700.0, 400.0), egui::PointerButton::Primary);
    assert!(f.rig.ctx.egui_wants_keyboard_input(), "typing");
    ctrl_tab(&mut f.rig, false);
    assert_eq!(f.rig.active_name(), "Divider");
    ctrl_tab(&mut f.rig, false);
    assert_eq!(
        f.rig.app.active().doc.schematic().sources["blink.asm"].text,
        text
    );
    f.rig.click(" Run");
    assert!(
        f.rig.app.simulation.run().is_some(),
        "{:?}",
        f.rig.app.simulation.error()
    );
    ctrl_tab(&mut f.rig, false);
    assert!(f.rig.app.simulation.run().is_none());
    // Not while a question is up.
    f.add_a_resistor();
    f.rig.app.request(Pending::Quit);
    f.rig.settle();
    let before = f.rig.active_name();
    ctrl_tab(&mut f.rig, false);
    assert_eq!(f.rig.active_name(), before);
}

#[test]
fn the_window_tab_lists_the_circuits_and_goes_to_them() {
    let (mut f, third) = three_open("window");
    f.rig.click("Window");
    for item in [
        "Next circuit",
        "Previous circuit",
        "Close all but this one",
        "Close all circuits",
        "Open circuits",
    ] {
        assert!(shows(&f, item), "{item}: {:?}", f.rig.seen);
    }
    f.rig.click("Open circuits");
    for name in ["Blink", "Divider", &third] {
        assert!(shows(&f, name), "{name}: {:?}", f.rig.seen);
    }
    f.rig.click("Divider");
    assert_eq!(f.rig.active_name(), "Divider");
    f.rig.click("Close all but this one");
    assert_eq!(f.rig.open_names(), ["Divider"]);
    f.rig.click("Close all circuits");
    assert!(f.rig.open_names().is_empty());
}

#[test]
fn a_tab_menu_closes_the_others_or_all_asking_once() {
    let (mut f, third) = three_open("tab-menu");
    let secondary = egui::PointerButton::Secondary;
    // Two unsaved circuits; keeping one of them asks only about the other.
    f.rig.click_circuit("Blink");
    f.add_a_resistor();
    f.rig.click_circuit("Divider");
    f.add_a_resistor();
    let at = f.rig.circuit_tab("Divider");
    f.rig.click_at(at, secondary);
    f.rig.click("Close all but this one");
    assert!(shows(
        &f,
        "“Blink” has unsaved changes. Keep editing or discard those changes?"
    ));
    f.rig.click("Keep editing");
    assert_eq!(f.rig.open_names().len(), 3);
    // Closing all asks about both together.
    let at = f.rig.circuit_tab(&third);
    f.rig.click_at(at, secondary);
    f.rig.click("Close all");
    assert!(shows(&f, "These circuits have unsaved changes:"));
    f.rig.click("Cancel");
    assert_eq!(f.rig.open_names().len(), 3);
    let blink = Fixture::parts(&f.blink);
    let at = f.rig.circuit_tab(&third);
    f.rig.click_at(at, secondary);
    f.rig.click("Close all");
    f.rig.click("Save all");
    assert!(f.rig.open_names().is_empty() && !f.rig.app.circuit_open);
    assert_eq!(Fixture::parts(&f.blink), blink + 1);
}

/// What the bar along the bottom shows in a window `width` wide: each
/// text and where it starts and ends.
fn bottom_bar(app: &mut DunbrecApp, width: f32) -> Vec<(String, f64, f64)> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shown = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 600.0),
            )),
            ..Default::default()
        };
        let out = ctx.run_headless(input, |ui| app.status_bar(ui));
        if let Some(update) = out.platform_output.accesskit_update {
            shown = update
                .nodes
                .iter()
                // Not the runs of text inside each label, which are
                // placed as if every line began at its left edge.
                .filter(|(_, n)| n.role() != egui::accesskit::Role::TextRun)
                .filter_map(|(_, n)| {
                    let text = n.label().or_else(|| n.value())?.to_string();
                    let b = n.bounds()?;
                    Some((text, b.x0, b.x1))
                })
                .collect();
        }
    }
    shown
}

#[test]
fn a_chosen_speed_is_kept_with_its_circuit() {
    use crate::instruments_ui::Speed;
    let mut f = fixture("speed");
    let (blink, divider) = (f.blink.clone(), f.root.join("Divider.dbr"));
    f.open(&blink);
    assert!(!f.rig.app.active().doc.is_dirty());
    f.rig.click("Auto");
    f.rig.click("Real time (1 s/s)");
    f.rig.settle();
    assert_eq!(f.rig.app.active().doc.schematic().speed, Some(1.0));
    assert!(f.rig.app.active().doc.is_dirty(), "it is a change to save");

    // Another circuit has its own.
    f.open(&divider);
    f.rig.settle();
    assert_eq!(f.rig.app.bench.speed, Speed::Auto);
    f.open(&blink);
    f.rig.settle();
    assert_eq!(f.rig.app.bench.speed, Speed::Fixed(1.0));
    // And it can be undone like any change.
    f.rig.app.active_mut().doc.undo();
    f.rig.settle();
    assert_eq!(f.rig.app.bench.speed, Speed::Auto);
}

#[test]
fn the_bottom_bar_says_only_what_helps() {
    let mut f = fixture("status");
    assert!(bottom_bar(&mut f.rig.app, 1000.0).is_empty(), "no circuit");
    f.open(&f.blink.clone());
    let selecting = bottom_bar(&mut f.rig.app, 1000.0);
    let mut texts: Vec<&str> = selecting.iter().map(|(text, ..)| text.as_str()).collect();
    texts.sort_unstable();
    assert_eq!(texts, ["+", "100%", "Actual size", "Fit", "\u{2212}"]);
    f.rig.app.active_mut().canvas.tool = Tool::Wire;
    for width in [300.0, 1000.0] {
        let shown = bottom_bar(&mut f.rig.app, width);
        assert_eq!(shown.len(), 6, "{shown:?}");
        let of = |start: &str| {
            shown
                .iter()
                .find(|(text, ..)| text.starts_with(start))
                .unwrap_or_else(|| panic!("no {start:?} at {width}: {shown:?}"))
        };
        let (hint, out) = (of("Wire: click to start"), of("\u{2212}"));
        assert!(hint.2 <= out.1, "{width}: {shown:?}");
        assert!(
            of("Actual size").2 <= f64::from(width),
            "{width}: {shown:?}"
        );
    }
}

#[test]
fn the_toolbar_is_large_and_all_of_it_fits_a_narrow_window() {
    // At the middle size, which is what a new user gets.
    let mut f = fixture("toolbar");
    f.open(&f.blink.clone());
    for width in [640.0_f32, 1600.0] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut shown: Vec<(String, egui::accesskit::Rect)> = Vec::new();
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 600.0),
                )),
                ..Default::default()
            };
            let app = &mut f.rig.app;
            let out = ctx.run_headless(input, |ui| app.run_toolbar(ui));
            if let Some(update) = out.platform_output.accesskit_update {
                shown = update
                    .nodes
                    .iter()
                    .filter(|(_, n)| n.role() != egui::accesskit::Role::TextRun)
                    .filter_map(|(_, n)| {
                        let text = n.label().or_else(|| n.value())?.to_string();
                        Some((text, n.bounds()?))
                    })
                    .collect();
            }
        }
        let of = |end: &str| {
            shown
                .iter()
                .find(|(text, _)| text.ends_with(end))
                .unwrap_or_else(|| panic!("no {end:?} at {width}: {shown:?}"))
                .1
        };
        let run = of(" Run");
        assert!(run.y1 - run.y0 >= 24.0, "{run:?}");
        for end in [
            " Run",
            "Speed",
            "Oscilloscope",
            "Multimeter",
            "Function gen",
        ] {
            let r = of(end);
            assert!(
                r.x0 >= 0.0 && r.x1 <= f64::from(width),
                "{width}: {end} {r:?}"
            );
        }
        // One line when there is room, more when there is not.
        let wrapped = of("Function gen").y0 > run.y1;
        assert_eq!(wrapped, width < 1000.0, "{width}: {shown:?}");
    }
}

/// How tall the thing labelled exactly or lastly `label` is drawn.
fn height_of(rig: &Rig, label: &str) -> f32 {
    rig.seen
        .iter()
        .find(|(text, _)| text == label)
        .or_else(|| rig.seen.iter().find(|(text, _)| text.starts_with(label)))
        .unwrap_or_else(|| panic!("no {label:?}: {:?}", rig.seen))
        .1
        .height()
}

#[test]
fn the_chosen_size_changes_the_ribbon_the_backstage_and_the_toolbar() {
    let mut f = fixture("bar-size");
    f.open(&f.blink.clone());
    // A tab, a button of the ribbon, a line of the backstage, and the toolbar.
    let heights: Vec<[f32; 4]> = BarSize::ALL
        .into_iter()
        .map(|size| {
            f.rig.app.settings.bar_size = size;
            f.rig.settle();
            let tab = height_of(&f.rig, "Edit");
            let button = height_of(&f.rig, "Undo");
            let run = f
                .rig
                .seen
                .iter()
                .find(|(text, _)| text.ends_with(" Run"))
                .unwrap()
                .1
                .height();
            f.rig.click("File");
            let line = height_of(&f.rig, "Open… Ctrl+O");
            f.rig.click("File");
            [tab, button, line, run]
        })
        .collect();
    for part in 0..4 {
        let [small, medium, large] = [heights[0][part], heights[1][part], heights[2][part]];
        assert!(small < medium && medium < large, "{part}: {heights:?}");
    }
}

#[test]
fn the_size_is_chosen_in_the_settings() {
    let mut f = fixture("bar-setting");
    f.rig.app.settings_dialog.open();
    f.rig.settle();
    // The dialog opens on General.
    assert!(!shows(&f, "Menu and toolbar size"));
    f.rig.click("Appearance");
    assert!(shows(&f, "Menu and toolbar size"));
    f.rig.click("Medium");
    f.rig.click("Large");
    assert_eq!(f.rig.app.settings.bar_size, BarSize::Large);
}

#[test]
fn another_model_clears_every_circuits_conversation_when_settings_close() {
    let mut f = fixture("model");
    f.open_both();
    f.rig.app.settings.ai.ollama_model = "one".into();
    let ai = f.rig.app.settings.ai.clone();
    let active = f.rig.app.active;
    f.rig.app.assistant.pretend_asked(&ai);
    f.rig.app.circuits[1 - active]
        .tools
        .assistant
        .pretend_asked(&ai);
    let kept = |f: &Fixture| {
        (
            !f.rig.app.assistant.is_empty(),
            !f.rig.app.circuits[1 - active].tools.assistant.is_empty(),
        )
    };
    f.rig.app.settings_dialog.open();
    f.rig.app.settings.ai.ollama_model = "two".into();
    f.rig.settle();
    assert_eq!(kept(&f), (true, true));
    f.rig.app.settings_dialog.open = false;
    f.rig.settle();
    assert_eq!(kept(&f), (false, false));
}

#[test]
fn an_led_is_lit_by_its_current_stopped_and_running() {
    use dunbrec_core::{ComponentKind as K, Point};
    let mut f = fixture("led");
    f.rig.app.request(Pending::Example(0));
    f.rig.settle();
    // 5 V, a resistor and a red LED, joined by labels.
    let (mut led, mut resistor) = (None, None);
    f.rig.app.active_mut().doc.edit(|s| {
        *s = Default::default();
        let supply = K::VoltageSource {
            waveform: dunbrec_core::Waveform::Dc(5.0),
        };
        s.add_component(supply, Point::new(0, 0));
        s.add_component(K::Ground, Point::new(0, 2));
        s.add_label("A", Point::new(0, -2));
        let r = K::Resistor { resistance: 220.0 };
        resistor = Some(s.add_component(r, Point::new(10, 0)));
        s.add_label("A", Point::new(8, 0));
        s.add_label("B", Point::new(12, 0));
        let color = dunbrec_core::LedColor::Red;
        led = Some(s.add_component(K::Led { color }, Point::new(20, 0)));
        s.add_label("B", Point::new(18, 0));
        s.add_component(K::Ground, Point::new(22, 0));
    });
    f.rig.settle();
    let led = led.unwrap();
    let near = |i: Option<&Vec<f64>>| i.is_some_and(|i| (0.012..0.016).contains(&i[0]));
    let stopped = f.rig.app.led_currents();
    assert!(near(stopped.get(&led)), "{stopped:?}");

    f.rig.app.run_pressed(false);
    let started = std::time::Instant::now();
    while f
        .rig
        .app
        .simulation
        .run()
        .unwrap()
        .led_meter
        .currents()
        .is_empty()
    {
        assert!(started.elapsed().as_secs() < 30, "no current arrived");
        std::thread::sleep(std::time::Duration::from_millis(20));
        f.rig.frame(vec![]);
    }
    let running = f.rig.app.led_currents();
    assert!(near(running.get(&led)), "{running:?}");

    // A much smaller resistor, while it runs: too much current.
    f.rig.app.active_mut().doc.edit(|s| {
        s.component_mut(resistor.unwrap()).unwrap().kind = K::Resistor { resistance: 10.0 };
    });
    let started = std::time::Instant::now();
    while f
        .rig
        .app
        .led_currents()
        .get(&led)
        .is_none_or(|i| i[0] <= crate::leds::MOST_CURRENT)
    {
        assert!(started.elapsed().as_secs() < 30, "the change never showed");
        std::thread::sleep(std::time::Duration::from_millis(20));
        f.rig.frame(vec![]);
    }
    f.rig.app.stop_sim();
}

/// Open the "Arduino blink" example, as File > Add example does.
fn open_blink_example(f: &mut Fixture) {
    let index = examples()
        .iter()
        .position(|e| e.name == "Arduino blink")
        .unwrap();
    f.rig.app.request(Pending::Example(index));
    f.rig.settle();
}

#[test]
fn the_junction_is_a_tool_and_only_the_first_part_groups_start_open() {
    let mut f = fixture("palette");
    f.open(&f.divider.clone());
    // The ribbon folded up, as the old menu bar was, leaves the palette room.
    f.rig.click("Edit");
    // The project's files share the palette's place.
    crate::dock::bring_to_front(&mut f.rig.app.dock, Pane::Palette);
    // The panels along the bottom give the palette room to show a whole group.
    crate::dock::close(&mut f.rig.app.dock, Pane::Checks);
    crate::dock::close(&mut f.rig.app.dock, Pane::Values);
    f.rig.settle();
    // Headings are shown shut, but for the first two.
    assert!(shows(&f, "Controlled sources"));
    assert!(shows(&f, "Ground") && shows(&f, "Resistor"));
    assert!(!shows(&f, "Zener diode"));
    f.rig.click("Diodes");
    assert!(shows(&f, "Zener diode"));
    // The Tools entry picks what the J key picks.
    f.rig.click(JUNCTION_TOOL);
    assert_eq!(f.rig.app.active().canvas.tool, junction_tool());
}

#[test]
fn a_new_chip_has_no_program_until_one_is_chosen() {
    let chip = palette_groups("arduino")
        .into_iter()
        .flat_map(|(_, entries)| entries)
        .map(|e| (e.make)())
        .find(|k| matches!(k, dunbrec_core::ComponentKind::Mcu { .. }))
        .unwrap();
    assert!(matches!(
        chip,
        dunbrec_core::ComponentKind::Mcu { firmware, .. } if firmware.is_empty()
    ));
}

#[test]
fn an_example_opens_with_its_own_sketch_and_saving_it_joins_the_project() {
    let mut f = fixture("example");
    let root = f.rig.app.project.as_ref().unwrap().root.clone();
    open_blink_example(&mut f);
    let circuit = f.rig.app.active();
    // Its chip already runs the sketch, though the circuit has no file.
    assert!(circuit.doc.schematic().components.iter().any(|c| matches!(
        &c.kind,
        dunbrec_core::ComponentKind::Mcu { firmware, .. } if firmware == "blink.ino"
    )));
    assert!(
        circuit.doc.schematic().sources["blink.ino"]
            .text
            .contains("setup")
    );
    assert!(
        circuit
            .tabs
            .find_tab(&DocTab::Source("blink.ino".into()))
            .is_some()
    );
    assert!(circuit.is_in_front(&DocTab::Schematic));
    // Nothing has been written, and there is nothing to lose yet.
    assert!(!circuit.doc.is_dirty() && !root.join("blink.ino").exists());

    let saved = root.join("Arduino blink.dbr");
    assert!(f.rig.app.save_to(f.rig.app.active, saved.clone()));
    f.rig.settle();
    let project = f.rig.app.project.as_ref().unwrap();
    assert!(project.contains(&saved));
    assert!(project.contains(&root.join("blink.ino")));
    assert!(shows(&f, "📝 U1: blink.ino"), "{:?}", f.rig.seen);
    assert!(f.rig.app.message.is_none());
}

#[test]
fn a_second_new_sketch_never_writes_over_or_shares_the_first() {
    let mut f = fixture("twice");
    let root = f.rig.app.project.as_ref().unwrap().root.clone();
    // Someone's own file is already there.
    std::fs::write(root.join("blink.ino"), "// mine").unwrap();
    for (name, file) in [("One", "blink2.ino"), ("Two", "blink3.ino")] {
        open_blink_example(&mut f);
        assert!(
            f.rig
                .app
                .save_to(f.rig.app.active, root.join(format!("{name}.dbr")))
        );
        f.rig.settle();
        assert_eq!(firmware_of(&f), file);
        assert!(root.join(file).is_file());
        assert!(
            f.rig
                .app
                .active()
                .tabs
                .find_tab(&DocTab::Source(file.into()))
                .is_some()
        );
        assert!(f.rig.app.message.is_none() && f.rig.app.shared_edit.is_none());
    }
    assert_eq!(
        std::fs::read_to_string(root.join("blink.ino")).unwrap(),
        "// mine"
    );
    // Saving again keeps the name.
    f.add_a_resistor();
    assert!(f.rig.app.save(false));
    assert_eq!(firmware_of(&f), "blink3.ino");
    assert!(!root.join("blink4.ino").exists());
}

#[test]
fn an_older_circuit_gets_its_sketch_as_an_unsaved_change() {
    let mut f = fixture("older");
    let old = f.root.join("Old.dbr");
    dunbrec_io::dbr::save(&example("Arduino blink"), &old).unwrap();
    f.open(&old);
    assert_eq!(firmware_of(&f), "blink.ino");
    assert!(f.rig.app.active().doc.is_dirty());
    // Not on the disk, nor in the circuit file, until saved.
    assert!(!f.root.join("blink.ino").exists());
    assert!(!f.rig.app.active_mut().doc.undo(), "no step to undo");
    assert!(f.rig.app.save(false));
    assert!(f.root.join("blink.ino").is_file());
    let saved = dunbrec_io::dbr::load(&old).unwrap();
    assert_eq!(
        project::code_of(&saved, &old, &f.root).chips[0].firmware,
        "blink.ino"
    );
    // Saving elsewhere, where a different file has that name, copies the
    // sketch under another.
    let other = f.root.join("sub");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("blink.ino"), "// another").unwrap();
    assert!(f.rig.app.save_to(f.rig.app.active, other.join("Old.dbr")));
    assert_eq!(firmware_of(&f), "blink2.ino");
    assert!(other.join("blink2.ino").is_file());
    assert_eq!(
        std::fs::read_to_string(other.join("blink.ino")).unwrap(),
        "// another"
    );
}

#[test]
fn every_tool_but_selecting_has_a_hint() {
    assert_eq!(tool_hint(&Tool::Select), None);
    for tool in [Tool::Wire, Tool::Label, Tool::Probe, junction_tool()] {
        assert!(tool_hint(&tool).is_some_and(|h| h.ends_with("Esc to stop.")));
    }
}

fn ctrl_s(rig: &mut Rig) {
    let modifiers = Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    for pressed in [true, false] {
        rig.frame(vec![egui::Event::Key {
            key: Key::S,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }]);
    }
    rig.settle();
}

/// "Blink" with its chip's program in a file, saved, that file's tab in
/// front.
fn typing_fixture(tag: &str) -> Fixture {
    let mut f = fixture(tag);
    f.open_both();
    f.rig.click_circuit("Blink");
    f.give_the_chip_a_file();
    let index = f.rig.app.active;
    assert!(f.rig.app.save_circuit(index, false));
    f.rig.settle();
    f
}

/// Put the cursor in the file in front, and type.
fn type_in_the_file(f: &mut Fixture, text: &str) {
    f.rig
        .click_at(egui::pos2(700.0, 400.0), egui::PointerButton::Primary);
    assert!(f.rig.ctx.egui_wants_keyboard_input(), "typing");
    f.rig.frame(vec![egui::Event::Text(text.into())]);
    f.rig.settle();
}

fn blink_shown(f: &Fixture) -> String {
    let s = f.rig.app.active().doc.schematic();
    s.sources["blink.asm"].text.clone()
}

fn blink_on_disk(f: &Fixture) -> String {
    std::fs::read_to_string(f.root.join("blink.asm")).unwrap()
}

#[test]
fn ctrl_s_saves_while_typing_and_later_text_is_unsaved() {
    let mut f = typing_fixture("save-typing");
    type_in_the_file(&mut f, "; first");
    ctrl_s(&mut f.rig);
    assert!(blink_on_disk(&f).contains("; first"));
    assert!(!f.rig.app.active().doc.is_dirty());
    // The cursor stays, and typing goes on.
    assert!(f.rig.ctx.egui_wants_keyboard_input(), "still typing");
    f.rig.frame(vec![egui::Event::Text("; second".into())]);
    f.rig.settle();
    assert!(f.rig.app.active().doc.is_dirty(), "not saved yet");
    // Coming back from another window keeps it.
    f.rig.app.refresh_project();
    assert!(blink_shown(&f).contains("; second"), "{}", blink_shown(&f));
    // Undo goes back to what was saved, and so to nothing unsaved.
    assert!(f.rig.app.active_mut().doc.undo());
    assert!(!f.rig.app.active().doc.is_dirty());
    assert_eq!(blink_shown(&f), blink_on_disk(&f));
    assert!(f.rig.app.active_mut().doc.redo());
    ctrl_s(&mut f.rig);
    assert!(blink_on_disk(&f).contains("; second"));
    assert!(!f.rig.app.active().doc.is_dirty());
}

#[test]
fn a_circuit_cannot_use_a_program_outside_the_project() {
    let mut f = fixture("outside");
    let name = format!("dunbrec-victim-{}.cpp", std::process::id());
    let victim = f.root.parent().unwrap().join(&name);
    std::fs::write(&victim, "// MY OWN WORK").unwrap();
    let mut s = example("Arduino blink");
    for c in &mut s.components {
        if let dunbrec_core::ComponentKind::Mcu { firmware, .. } = &mut c.kind {
            *firmware = format!("../{name}");
        }
    }
    // And text planted in the circuit file for the same path.
    s.sources.insert(
        format!("../{name}"),
        dunbrec_core::SourceFile {
            language: SourceLanguage::Cpp,
            text: "PLANTED".into(),
        },
    );
    let evil = f.root.join("evil.dbr");
    dunbrec_io::dbr::save(&s, &evil).unwrap();
    f.open(&evil);
    let circuit = f.rig.app.active();
    assert!(circuit.doc.schematic().sources.is_empty(), "nothing read");
    // Checks say why, and it cannot run.
    assert!(circuit.netlist.1.diagnostics.iter().any(|d| matches!(
        d,
        dunbrec_core::Diagnostic::FirmwareRefused { remote: false, .. }
    )));
    assert!(f.rig.app.message.is_some(), "the user is told");
    f.rig.app.message = None;
    f.rig.app.run_pressed(false);
    assert!(f.rig.app.simulation.run().is_none());
    f.add_a_resistor();
    ctrl_s(&mut f.rig);
    assert!(!f.rig.app.active().doc.is_dirty(), "the circuit is saved");
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "// MY OWN WORK");
    std::fs::remove_file(&victim).unwrap();
}

/// Another program writes the chip's file.
fn write_elsewhere(f: &Fixture, text: &str) {
    std::fs::write(f.root.join("blink.asm"), text).unwrap();
}

#[test]
fn a_file_changed_only_elsewhere_is_taken_up_not_written_over() {
    // Found by saving, with no return to the window in between.
    let mut f = typing_fixture("outside-save");
    f.add_a_resistor();
    write_elsewhere(&f, "; theirs\n");
    ctrl_s(&mut f.rig);
    assert!(f.rig.app.overwrite_ask.is_none());
    assert_eq!(blink_on_disk(&f), "; theirs\n");
    assert_eq!(blink_shown(&f), "; theirs\n");
    assert!(!f.rig.app.active().doc.is_dirty());

    // Found on coming back, although the circuit has unsaved changes.
    f.add_a_resistor();
    write_elsewhere(&f, "; theirs again\n");
    f.rig.app.refresh_project();
    assert_eq!(blink_shown(&f), "; theirs again\n");
    assert!(f.rig.app.active().doc.is_dirty());
    // Undoing the other change does not bring the old text back.
    assert!(f.rig.app.active_mut().doc.undo());
    assert_eq!(blink_shown(&f), "; theirs again\n");
    ctrl_s(&mut f.rig);
    assert_eq!(blink_on_disk(&f), "; theirs again\n");
}

/// The chip's file changed here and elsewhere, and Ctrl+S pressed.
fn changed_both_ways(tag: &str) -> Fixture {
    let mut f = typing_fixture(tag);
    type_in_the_file(&mut f, "; mine");
    write_elsewhere(&f, "; theirs\n");
    f.rig.app.refresh_project();
    assert!(blink_shown(&f).contains("; mine"), "kept for now");
    ctrl_s(&mut f.rig);
    assert!(f.rig.app.overwrite_ask.is_some(), "asked");
    assert_eq!(blink_on_disk(&f), "; theirs\n", "nothing written yet");
    assert!(shows(&f, "•  blink.asm"), "{:?}", f.rig.seen);
    f
}

#[test]
fn a_file_changed_both_ways_is_asked_about() {
    // Cancel loses nothing, and the next save asks again.
    let mut f = changed_both_ways("both-cancel");
    f.rig.click("Cancel");
    assert!(f.rig.app.overwrite_ask.is_none());
    assert_eq!(blink_on_disk(&f), "; theirs\n");
    assert!(blink_shown(&f).contains("; mine"));
    assert!(f.rig.app.active().doc.is_dirty());
    ctrl_s(&mut f.rig);
    assert!(f.rig.app.overwrite_ask.is_some());

    let mut f = changed_both_ways("both-mine");
    f.rig.click("Keep mine");
    assert!(blink_on_disk(&f).contains("; mine"));
    assert!(!f.rig.app.active().doc.is_dirty());

    let mut f = changed_both_ways("both-theirs");
    f.rig.click("Use the other");
    assert_eq!(blink_shown(&f), "; theirs\n");
    assert_eq!(blink_on_disk(&f), "; theirs\n");
    assert!(!f.rig.app.active().doc.is_dirty());
    assert!(f.rig.app.active_mut().doc.undo());
    assert!(blink_shown(&f).contains("; mine"), "brought back");
}

#[test]
fn a_change_made_while_the_question_is_up_is_asked_about_again() {
    let mut f = changed_both_ways("both-again");
    write_elsewhere(&f, "; theirs, newer\n");
    f.rig.click("Keep mine");
    assert!(f.rig.app.overwrite_ask.is_some());
    assert_eq!(blink_on_disk(&f), "; theirs, newer\n");
}

#[test]
fn what_is_not_text_is_not_written_over_unasked() {
    let mut f = typing_fixture("both-binary");
    f.add_a_resistor();
    std::fs::write(f.root.join("blink.asm"), [0xff, 0xfe, 0x41, 0x00]).unwrap();
    ctrl_s(&mut f.rig);
    assert!(f.rig.app.overwrite_ask.is_some());
    assert!(!shows(&f, "Use the other"));
    assert_eq!(std::fs::read(f.root.join("blink.asm")).unwrap()[0], 0xff);
}

#[test]
fn closing_waits_for_the_answer_and_then_goes_on() {
    let mut f = typing_fixture("both-close");
    type_in_the_file(&mut f, "; mine");
    write_elsewhere(&f, "; theirs\n");
    let id = f.rig.app.active().id;
    f.rig.app.request(Pending::CloseCircuit(id));
    f.rig.settle();
    f.rig.click("Save");
    assert!(f.rig.app.overwrite_ask.is_some());
    assert!(f.rig.app.index_of(id).is_some(), "still open");
    f.rig.click("Keep mine");
    f.rig.settle();
    assert!(f.rig.app.index_of(id).is_none(), "closed");
    assert!(blink_on_disk(&f).contains("; mine"));
}

#[test]
fn renaming_a_file_keeps_what_is_known_of_it() {
    let mut f = typing_fixture("both-rename");
    type_in_the_file(&mut f, "; mine");
    write_elsewhere(&f, "; theirs\n");
    let (from, to) = (f.root.join("blink.asm"), f.root.join("flash.asm"));
    f.rig.app.rename_in_project(&from, &to);
    f.rig.settle();
    let index = f.rig.app.active;
    assert!(!f.rig.app.save_circuit(index, false));
    assert!(f.rig.app.overwrite_ask.is_some());
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "; theirs\n");
}

/// Change the active circuit's source file `name` as typing would.
fn type_into(f: &mut Fixture, name: &str, line: &str) {
    f.rig.app.active_mut().doc.edit(|s| {
        s.sources.get_mut(name).unwrap().text.push_str(line);
    });
    f.rig.settle();
}

#[test]
fn run_saves_the_circuit_and_its_files_first() {
    let mut f = fixture("save-run");
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    type_into(&mut f, "blink.asm", "; typed\n");
    assert!(f.rig.app.active().doc.is_dirty());
    f.rig.click(" Run");
    assert!(
        f.rig.app.simulation.run().is_some(),
        "{:?}",
        f.rig.app.simulation.error()
    );
    assert!(!f.rig.app.active().doc.is_dirty());
    let file = f.root.join("blink.asm");
    let on_disk = || std::fs::read_to_string(&file).unwrap();
    assert!(on_disk().ends_with("; typed\n"));
    let saved = dunbrec_io::dbr::load(&f.blink).unwrap();
    assert_eq!(
        project::code_of(&saved, &f.blink, &f.root).chips[0].firmware,
        "blink.asm"
    );
    // A restart the app makes by itself, for new wiring, saves nothing.
    let parts = Fixture::parts(&f.blink);
    f.add_a_resistor();
    f.rig.settle();
    assert!(f.rig.app.active().doc.is_dirty());
    assert_eq!(Fixture::parts(&f.blink), parts);
    // Restart is the user's doing.
    f.rig.app.run_pressed(false);
    f.rig.settle();
    assert_eq!(Fixture::parts(&f.blink), parts + 1);
}

#[test]
fn build_saves_first_even_if_the_build_then_fails() {
    let mut f = fixture("save-build");
    f.open(&f.blink.clone());
    let chip = f.chip();
    let ctx = f.rig.ctx.clone();
    f.rig.app.use_demo(
        &ctx,
        DemoRequest {
            chip,
            demo: "blink",
            language: SourceLanguage::Cpp,
        },
    );
    // The build the demo starts has to be over for the button to work.
    let started = std::time::Instant::now();
    while f.rig.app.active().code.is_building() {
        assert!(started.elapsed().as_secs() < 180, "the build never ended");
        std::thread::sleep(std::time::Duration::from_millis(50));
        f.rig.frame(vec![]);
    }
    type_into(&mut f, "blink.ino", "this is not C++\n");
    assert!(f.rig.app.active().doc.is_dirty());
    f.rig.click("Build");
    assert!(!f.rig.app.active().doc.is_dirty());
    let on_disk = std::fs::read_to_string(f.root.join("blink.ino")).unwrap();
    assert!(on_disk.ends_with("this is not C++\n"));
}

#[test]
fn nothing_runs_if_the_circuit_cannot_be_saved() {
    let mut f = fixture("save-fails");
    f.open(&f.blink.clone());
    f.add_a_resistor();
    let nowhere = f.root.join("no such folder").join("x.dbr");
    f.rig.app.active_mut().doc.set_path(nowhere);
    f.rig.app.run_pressed(false);
    assert!(f.rig.app.simulation.run().is_none());
    assert!(f.rig.app.message.is_some());
}

#[test]
fn a_circuit_never_saved_runs_without_asking_for_a_name() {
    let mut f = fixture("save-untitled");
    f.rig.app.request(Pending::Example(0));
    f.rig.settle();
    f.add_a_resistor();
    // A Save dialog here would hang the test.
    assert!(f.rig.app.save_before_build());
    assert!(f.rig.app.active().doc.path().is_none());
}

// ------------------------------- the menu without a project ---

#[test]
fn with_no_project_the_ribbon_offers_only_what_makes_sense() {
    let mut f = fixture("screen-menu");
    // In a project, File makes and opens projects too.
    f.rig.click("File");
    assert!(shows(&f, "Open project…"), "{:?}", f.rig.seen);
    f.rig.click("New project…");
    assert!(f.rig.app.new_project_box.take().is_some());
    f.rig.settle();
    f.rig.click("File");
    f.rig.click("Close project");
    assert!(f.rig.app.project.is_none());
    // Only File and Help are left; the tabs for working on a circuit are not.
    for tab in ["File", "Help"] {
        assert!(shows(&f, tab), "{tab}: {:?}", f.rig.seen);
    }
    for tab in ["Edit", "Simulate", "Instruments", "Learn", "View", "Window"] {
        assert!(!shows(&f, tab), "{tab}");
    }
    // The screen has no buttons of its own for what the backstage does.
    assert!(!shows(&f, "Preferences…") && !shows(&f, "Quit"));
    // The greyed items of File do nothing.
    for item in ["New circuit… Ctrl+N", "Close project", "Save Ctrl+S"] {
        choose_in_file_menu(&mut f, item);
        assert!(!f.rig.app.asking() && !f.rig.app.circuit_open, "{item}");
    }
    choose_in_file_menu(&mut f, "Add example…");
    assert!(!shows(&f, examples()[0].name), "{:?}", f.rig.seen);
    choose_in_file_menu(&mut f, "Preferences…");
    assert!(f.rig.app.settings_dialog.open);
    f.rig.app.settings_dialog.open = false;
    f.rig.settle();
    f.rig.click("Help");
    f.rig.click("About Dunbrec");
    assert!(f.rig.app.show_about);
}

/// Click `item` of the File backstage, opening it if a click has closed it.
fn choose_in_file_menu(f: &mut Fixture, item: &str) {
    if !shows(f, item) {
        f.rig.click("File");
    }
    assert!(shows(f, item), "{item}: {:?}", f.rig.seen);
    f.rig.click(item);
}

// ------------------------------------- new to the project ---

#[test]
fn a_circuit_new_to_the_project_is_saved_into_it_when_asked() {
    let mut f = fixture("ask-save");
    // A circuit opened from its file is in no doubt.
    f.open_both();
    assert!(f.rig.app.name_prompt.is_none());
    open_blink_example(&mut f);
    let question = "“Arduino blink” and its source file “blink.ino” are not part of P until \
                    the circuit is saved. Save it as:";
    assert!(shows(&f, question), "{:?}", f.rig.seen);
    f.rig.click("Save");
    let circuit = f.root.join("Arduino blink.dbr");
    assert!(f.rig.app.name_prompt.is_none() && f.rig.app.message.is_none());
    assert_eq!(f.rig.app.active().doc.path(), Some(circuit.as_path()));
    assert!(!f.rig.app.active().doc.is_dirty());
    let project = f.rig.app.project.as_ref().unwrap();
    for file in [circuit, f.root.join("blink.ino")] {
        assert!(file.is_file() && project.contains(&file), "{file:?}");
    }
    // Opened again, it suggests a name that is free.
    open_blink_example(&mut f);
    f.rig.click("Save");
    assert!(f.root.join("Arduino blink 2.dbr").is_file());
}

#[test]
fn cancel_closes_an_added_example_and_nothing_joins_the_project() {
    let mut f = fixture("cancel-new");
    open_blink_example(&mut f);
    let files = std::fs::read_dir(&f.root).unwrap().count();
    f.rig.click("Cancel");
    assert!(f.rig.app.name_prompt.is_none() && !f.rig.app.asking());
    assert!(!f.rig.app.circuit_open);
    assert_eq!(std::fs::read_dir(&f.root).unwrap().count(), files);
}

#[test]
fn a_circuit_left_unsaved_is_asked_about_again_only_for_a_new_source_file() {
    let mut f = fixture("ask-later");
    open_blink_example(&mut f);
    f.leave_unsaved();
    // Neither later frames nor changes to the drawing bring it back.
    f.add_a_resistor();
    assert!(f.rig.app.name_prompt.is_none());
    f.give_the_chip_a_file();
    let question = "The new file “blink.asm” is not written, or part of P, until the \
                    circuit “Arduino blink” is saved. Save the circuit as:";
    assert!(shows(&f, question), "{:?}", f.rig.seen);
    assert!(!f.root.join("blink.asm").exists());
    f.rig.click("Save");
    let file = f.root.join("blink.asm");
    assert!(file.is_file() && f.rig.app.project.as_ref().unwrap().contains(&file));
    // Saved, it is not asked about again.
    f.give_the_chip_a_file();
    assert!(f.rig.app.name_prompt.is_none());
}

#[test]
fn a_circuit_given_at_start_is_asked_about_once_there_is_a_project() {
    let root = std::env::temp_dir().join(format!("dunbrec-ask-start-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (project, _) = Project::create(&root.join("P")).unwrap();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let initial = Some((example("Arduino blink"), None));
    let app = DunbrecApp::new(&cc, initial, None);
    let mut rig = Rig {
        ctx,
        app,
        time: 0.0,
        seen: Vec::new(),
    };
    rig.settle();
    assert!(rig.app.name_prompt.is_none(), "no project to save it in");
    rig.app.open_project(&project.file);
    rig.settle();
    rig.click("Save");
    let circuit = rig.app.active();
    assert!(circuit.doc.path().is_some_and(|p| p.starts_with(&root)));
    // The circuit knows the project's folder: a file made for its chip is
    // inside it.
    let chip = circuit.doc.schematic().components.iter();
    let chip = chip
        .filter(|c| matches!(c.kind, dunbrec_core::ComponentKind::Mcu { .. }))
        .map(|c| c.id)
        .next()
        .expect("a microcontroller");
    let request = DemoRequest {
        chip,
        demo: "blink",
        language: SourceLanguage::Asm,
    };
    let ctx = rig.ctx.clone();
    rig.app.use_demo(&ctx, request);
    rig.settle();
    assert!(rig.app.message.is_none(), "{:?}", rig.app.message);
    assert!(root.join("blink.asm").is_file());
    std::fs::remove_dir_all(&root).unwrap();
}

/// A new program the assistant suggested is a file beside the circuit, listed
/// in the project and run by the chip; a file of that name is left alone.
#[test]
fn the_assistants_new_program_is_made_beside_the_circuit() {
    let mut f = fixture("assistant-program");
    f.open(&f.blink.clone());
    std::fs::write(f.root.join("mine.asm"), "; theirs\n").unwrap();
    let program = crate::edits::parse_new_file("mine.asm U1", "nop\n").unwrap();
    let ctx = f.rig.ctx.clone();
    let said = f.rig.app.make_program(&ctx, &program).unwrap();
    f.rig.settle();
    assert_eq!(
        said,
        "Made mine2.asm (mine.asm was taken) and gave it to U1."
    );
    let read = |name: &str| std::fs::read_to_string(f.root.join(name)).unwrap();
    assert_eq!(read("mine.asm"), "; theirs\n");
    assert_eq!(read("mine2.asm"), "nop\n");
    let s = f.rig.app.active().doc.schematic();
    assert!(s.components.iter().any(|c| matches!(
        &c.kind,
        dunbrec_core::ComponentKind::Mcu { firmware, .. } if firmware == "mine2.asm"
    )));
    assert_eq!(s.sources["mine2.asm"].text, "nop\n");
    let project = f.rig.app.project.as_ref().unwrap();
    let listed = std::fs::read_to_string(&project.file).unwrap();
    assert!(listed.contains("mine2.asm"), "{listed}");

    // One undo step takes it off the chip; the file stays.
    assert!(f.rig.app.active_mut().doc.undo());
    f.rig.settle();
    let s = f.rig.app.active().doc.schematic();
    assert!(s.components.iter().any(|c| matches!(
        &c.kind,
        dunbrec_core::ComponentKind::Mcu { firmware, .. } if firmware == "blink.hex"
    )));
    assert!(f.root.join("mine2.asm").is_file());

    let nobody = crate::edits::parse_new_file("x.asm U9", "nop").unwrap();
    assert!(f.rig.app.make_program(&ctx, &nobody).is_err());
    assert!(!f.root.join("x.asm").exists());
    std::fs::remove_dir_all(&f.root).unwrap();
}

// --------------------------------- program files by themselves ---

/// A project listing "spare.asm", which no chip runs.
fn with_a_spare_file(tag: &str) -> Fixture {
    let mut f = fixture(tag);
    let spare = f.root.join("spare.asm");
    std::fs::write(&spare, "nop\n").unwrap();
    f.rig
        .app
        .project
        .as_mut()
        .unwrap()
        .add_file(&spare)
        .unwrap();
    f.rig.settle();
    f
}

fn spare_on_disk(f: &Fixture) -> String {
    std::fs::read_to_string(f.root.join("spare.asm")).unwrap()
}

/// The text of the source `name` in the tab in front.
fn text_of(f: &Fixture, name: &str) -> String {
    f.rig.app.active().doc.schematic().sources[name]
        .text
        .clone()
}

/// The spare file open in its own tab, with "; mine" typed into it.
fn typing_in_a_spare_file(tag: &str) -> Fixture {
    let mut f = with_a_spare_file(tag);
    double_click(&mut f.rig, "📝 spare.asm");
    type_in_the_file(&mut f, "; mine");
    f
}

#[test]
fn a_spare_file_opens_in_a_tab_of_its_own_and_is_saved() {
    let mut f = with_a_spare_file("spare-open");
    double_click(&mut f.rig, "📝 spare.asm");
    assert_eq!(f.rig.open_names(), ["spare.asm"]);
    assert!(f.rig.app.assign_ask.is_none() && f.rig.app.message.is_none());
    assert_eq!(f.rig.app.title, "spare.asm — Dunbrec");
    assert!(shows(&f, "A program file is in front, not a circuit"));
    // Opening it again goes to the same tab.
    double_click(&mut f.rig, "📝 spare.asm");
    assert_eq!(f.rig.open_names(), ["spare.asm"]);
    type_in_the_file(&mut f, "; mine");
    assert_eq!(f.rig.app.title, "spare.asm • — Dunbrec");
    assert_eq!(spare_on_disk(&f), "nop\n");
    ctrl_s(&mut f.rig);
    assert!(!f.rig.app.active().doc.is_dirty());
    assert_eq!(f.rig.app.title, "spare.asm — Dunbrec");
    // The file holds the text, not a circuit, and is not a recent one.
    assert_eq!(spare_on_disk(&f), text_of(&f, "spare.asm"));
    assert!(spare_on_disk(&f).contains("; mine"));
    let spare = f.root.join("spare.asm");
    assert!(!f.rig.app.settings.recent.contains(&spare));
    assert!(shows(&f, "📝 spare.asm"), "still spare");
}

#[test]
fn a_circuits_commands_leave_a_program_file_alone() {
    let mut f = with_a_spare_file("spare-commands");
    double_click(&mut f.rig, "📝 spare.asm");
    f.rig.click("▶ Run");
    assert!(f.rig.app.simulation.run().is_none() && !f.rig.app.simulation.is_building());
    // "Save as" saves it where it is: a dialog here would hang.
    type_in_the_file(&mut f, "; mine");
    let index = f.rig.app.active;
    assert!(f.rig.app.save_circuit(index, true));
    assert!(spare_on_disk(&f).contains("; mine"));
}

#[test]
fn closing_a_changed_program_file_asks() {
    let mut f = typing_in_a_spare_file("spare-close");
    let id = f.rig.app.active().id;
    f.rig.app.request(Pending::CloseCircuit(id));
    f.rig.settle();
    assert!(f.rig.app.pending.is_some());
    f.rig.click("Save");
    assert!(f.rig.open_names().is_empty());
    assert!(spare_on_disk(&f).contains("; mine"));

    let mut f = typing_in_a_spare_file("spare-discard");
    let id = f.rig.app.active().id;
    f.rig.app.request(Pending::CloseCircuit(id));
    f.rig.settle();
    f.rig.click("Discard changes");
    assert!(f.rig.open_names().is_empty());
    assert_eq!(spare_on_disk(&f), "nop\n");
}

#[test]
fn a_program_file_changed_both_ways_is_asked_about() {
    let mut f = typing_in_a_spare_file("spare-both");
    std::fs::write(f.root.join("spare.asm"), "; theirs\n").unwrap();
    f.rig.app.refresh_project();
    ctrl_s(&mut f.rig);
    assert!(f.rig.app.overwrite_ask.is_some());
    f.rig.click("Use the other");
    assert_eq!(text_of(&f, "spare.asm"), "; theirs\n");
    assert!(f.rig.app.active_mut().doc.undo());
    assert!(text_of(&f, "spare.asm").contains("; mine"));
}

#[test]
fn giving_a_program_file_to_a_chip_moves_it_with_unsaved_text() {
    let mut f = typing_in_a_spare_file("spare-give");
    menu_of(&mut f, "📝 spare.asm");
    f.rig.click("Assign to a chip…");
    f.rig.click("Use it");
    assert_eq!(f.rig.open_names(), ["Blink"]);
    assert_eq!(firmware_of(&f), "spare.asm");
    assert!(text_of(&f, "spare.asm").contains("; mine"));
    assert!(f.rig.app.active().doc.is_dirty());
    assert!(f.rig.app.active().changed_both_ways().is_empty());
}

#[test]
fn a_circuit_that_comes_to_use_an_open_program_file_takes_it() {
    let mut f = typing_in_a_spare_file("spare-gather");
    f.open(&f.blink.clone());
    assert_eq!(f.rig.open_names(), ["spare.asm", "Blink"]);
    // Its chip is set to the file by hand.
    set_firmware(&mut f, "spare.asm");
    assert_eq!(f.rig.open_names(), ["Blink"]);
    assert!(text_of(&f, "spare.asm").contains("; mine"));
    assert!(f.rig.app.shared_edit.is_none());
    ctrl_s(&mut f.rig);
    assert!(f.rig.app.overwrite_ask.is_none());
    assert!(spare_on_disk(&f).contains("; mine"));
}

#[test]
fn a_spare_file_a_circuit_still_has_is_shown_there() {
    let mut f = fixture("spare-held");
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    assert!(f.rig.app.save(false));
    set_firmware(&mut f, "blink.hex");
    f.open(&f.divider.clone());
    double_click(&mut f.rig, "📝 blink.asm");
    assert_eq!(f.rig.open_names(), ["Blink", "Divider"]);
    assert_eq!(f.rig.active_name(), "Blink");
    assert!(
        f.rig
            .app
            .active()
            .is_in_front(&DocTab::Source("blink.asm".into()))
    );
}

#[test]
fn renaming_an_open_program_file_keeps_its_unsaved_text() {
    let mut f = typing_in_a_spare_file("spare-rename");
    let (spare, flash) = (f.root.join("spare.asm"), f.root.join("flash.ino"));
    // Not to a name that is no program's, which could not be saved.
    f.rig
        .app
        .rename_in_project(&spare, &f.root.join("notes.txt"));
    assert!(f.rig.app.message.take().is_some());
    assert!(spare.is_file());
    f.rig.app.rename_in_project(&spare, &flash);
    f.rig.settle();
    assert_eq!(f.rig.open_names(), ["flash.ino"]);
    let file = &f.rig.app.active().doc.schematic().sources["flash.ino"];
    assert_eq!(file.language, SourceLanguage::Cpp);
    assert!(file.text.contains("; mine"));
    // Undo brings back the text, never the old name.
    assert!(f.rig.app.active_mut().doc.undo());
    assert!(f.rig.app.active_mut().doc.redo());
    ctrl_s(&mut f.rig);
    assert!(!spare.exists());
    assert!(std::fs::read_to_string(&flash).unwrap().contains("; mine"));
}

#[test]
fn deleting_an_open_program_file_asks_and_closes_it() {
    let mut f = typing_in_a_spare_file("spare-delete");
    let spare = f.root.join("spare.asm");
    f.rig
        .app
        .run_project_command(project_ui::Command::AskDelete(spare.clone()));
    f.rig.settle();
    f.rig.click("Discard changes");
    f.rig.click("Delete");
    assert!(!spare.exists());
    assert!(f.rig.open_names().is_empty());
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
}

#[test]
fn a_refused_export_says_why() {
    let mut f = fixture("export");
    let out = f.root.join("out.cir");
    // A microcontroller has no SPICE form, though nothing is wrong.
    f.open(&f.blink.clone());
    f.rig.app.export_to(&out);
    f.rig.settle();
    assert!(!out.exists());
    assert!(
        f.rig
            .seen
            .iter()
            .any(|(text, _)| text.ends_with("This circuit has: U1, LED1.")),
        "{:?}",
        f.rig.seen
    );
    f.rig.click("OK");
    f.open(&f.divider.clone());
    f.rig.app.export_to(&out);
    assert!(f.rig.app.message.is_none());
    assert!(out.is_file());
}

#[test]
fn failures_with_files_are_reported() {
    // A chip given a file that is not text.
    let mut f = fixture("unread-source");
    std::fs::write(f.root.join("odd.asm"), [0xff, 0xfe, 0x41]).unwrap();
    f.open(&f.blink.clone());
    set_firmware(&mut f, "odd.asm");
    assert!(f.rig.app.message.is_some());

    // A rename while another circuit cannot be read.
    let mut f = blink_with_a_file("unread-circuit");
    std::fs::write(&f.divider, "damaged").unwrap();
    let (from, to) = (f.root.join("blink.asm"), f.root.join("flash.asm"));
    f.rig.app.rename_in_project(&from, &to);
    f.rig.settle();
    assert!(to.is_file());
    assert!(shows(&f, "Renamed, but not everywhere"), "{:?}", f.rig.seen);
    let saved = dunbrec_io::dbr::load(&f.blink).unwrap();
    let code = project::code_of(&saved, &f.blink, &f.root);
    assert_eq!(code.chips[0].firmware, "flash.asm", "the rest follow");
}

#[test]
fn a_new_project_is_made_from_its_message_box() {
    let mut f = fixture("new-box");
    // Somewhere for it to go, as if the last one had been put there.
    let place = f.root.join("Projects");
    std::fs::create_dir(&place).unwrap();
    f.rig.app.settings.project_location = Some(place.clone());
    f.rig.app.settings.no_project_folder = false;
    f.rig
        .app
        .run_project_command(project_ui::Command::NewProject);
    f.rig.settle();
    assert!(f.rig.app.new_project_box.is_some());
    f.rig.click("Cancel");
    assert!(f.rig.app.new_project_box.is_none());
    assert!(std::fs::read_dir(&place).unwrap().next().is_none());

    // With a folder of its own, which is the suggestion.
    f.rig.app.new_project();
    f.rig.settle();
    f.rig.click("Create");
    let folder = place.join("My project");
    let file = folder.join("My project.dbrproj");
    assert!(file.is_file() && folder.join("Circuit 1.dbr").is_file());
    assert_eq!(f.rig.app.project.as_ref().unwrap().file, file);

    // The same name again cannot be made: the box stays, and says why.
    f.rig.app.new_project();
    f.rig.settle();
    f.rig.click("Create");
    assert!(f.rig.app.new_project_box.is_some());
    assert!(
        f.rig
            .seen
            .iter()
            .any(|(text, _)| text.contains("already something called")),
        "{:?}",
        f.rig.seen
    );
    // Unticked: straight into the location, and remembered.
    f.rig.click("Create a folder for the project");
    f.rig.click("Create");
    assert!(place.join("My project.dbrproj").is_file());
    assert!(f.rig.app.settings.no_project_folder);
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
}

#[test]
fn the_j_key_is_listed_in_the_shortcuts() {
    assert!(SHORTCUTS.iter().any(|(key, _)| *key == "J"));
}

#[test]
fn an_example_is_chosen_by_category_from_the_file_menu() {
    let mut f = fixture("examples");
    f.rig.click("File");
    f.rig.click("Add example…");
    assert!(f.rig.app.examples_window.is_some() && f.rig.app.asking());
    // It fits the window it is in.
    f.rig.settle();
    let button = f.rig.seen.iter().find(|(text, _)| text == "Add");
    let bottom = button.expect("the Add button").1.bottom();
    assert!(bottom < 800.0, "{bottom}");
    // The first category is listed to begin with.
    assert!(shows_part(&f, "Voltage divider"), "{:?}", f.rig.seen);
    assert!(!shows_part(&f, "Zener regulator"), "{:?}", f.rig.seen);
    f.rig.click("Power supplies");
    assert!(!shows_part(&f, "Voltage divider"), "{:?}", f.rig.seen);
    f.rig.click("A zener holds 4.7 V from a 12 V supply");
    // Choosing is not opening.
    assert!(f.rig.app.examples_window.is_some());
    f.rig.click("Add");
    assert!(f.rig.app.examples_window.is_none());
    assert_eq!(f.rig.active_name(), "Zener regulator");
    f.leave_unsaved();

    // It opens again where it was left, and a double click opens at once.
    f.rig.click("File");
    f.rig.click("Add example…");
    assert!(shows_part(&f, "Half-wave rectifier"), "{:?}", f.rig.seen);
    let entry = f
        .rig
        .seen
        .iter()
        .find(|(text, _)| text.starts_with("Half-wave rectifier\n"))
        .map(|(text, _)| text.clone())
        .expect("the rectifier");
    double_click(&mut f.rig, &entry);
    assert!(f.rig.app.examples_window.is_none());
    assert_eq!(f.rig.active_name(), "Half-wave rectifier");
    f.leave_unsaved();

    // Cancel opens nothing.
    let open = f.rig.open_names().len();
    f.rig.click("File");
    f.rig.click("Add example…");
    f.rig.click("Cancel");
    assert!(f.rig.app.examples_window.is_none());
    assert_eq!(f.rig.open_names().len(), open);
}

#[test]
fn the_projects_menu_leads_to_the_examples() {
    let mut f = fixture("examples-menu");
    let name = f.rig.seen.iter().find(|(text, _)| text.starts_with("📁 "));
    let at = name.expect("the project's name").1.center();
    f.rig.click_at(at, egui::PointerButton::Secondary);
    f.rig.click("Add example…");
    assert!(f.rig.app.examples_window.is_some() && f.rig.app.asking());
}

#[test]
fn the_file_menu_shows_the_parts_list_of_the_circuit_in_front() {
    let mut f = fixture("parts-list");
    f.open_both();
    f.rig.click("File");
    f.rig.click("Parts list…");
    assert!(f.rig.app.asking());
    f.rig.settle();
    for shown in [
        "Parts list — Divider",
        "R1, R2",
        "Not parts to buy",
        "Total: 2 parts",
    ] {
        assert!(shows_part(&f, shown), "{shown}: {:?}", f.rig.seen);
    }
    // It fits the window it is in.
    let button = f.rig.seen.iter().find(|(text, _)| text == "Print…");
    let bottom = button.expect("the Print button").1.bottom();
    assert!(bottom < 900.0, "{bottom}");
    f.rig.click("Close");
    assert!(f.rig.app.parts_list.is_none() && !f.rig.app.asking());
    assert!(f.rig.app.message.is_none());
}

/// Whether anything shown holds `text`.
fn shows_part(f: &Fixture, text: &str) -> bool {
    f.rig.seen.iter().any(|(seen, _)| seen.contains(text))
}

#[test]
fn a_running_speaker_shows_the_power_reaching_it() {
    let mut f = fixture("speaker-power");
    let index = examples()
        .iter()
        .position(|e| e.name == "LM386 speaker amplifier")
        .unwrap();
    f.rig.app.request(Pending::Example(index));
    f.rig.settle();
    f.leave_unsaved();
    assert!(f.rig.app.speaker_powers().is_empty(), "stopped");
    f.rig.app.run_pressed(false);
    let started = std::time::Instant::now();
    // 2 V peak into 8 ohms: about a quarter of a watt, once a few cycles
    // have passed.
    let near = |p: &f64| (0.18..0.32).contains(p);
    while !f.rig.app.speaker_powers().values().any(near) {
        assert!(
            started.elapsed().as_secs() < 60,
            "{:?} {:?}",
            f.rig.app.speaker_powers(),
            f.rig.app.simulation.error()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        f.rig.frame(vec![]);
    }
}

#[test]
fn a_relay_is_shown_pulled_in_while_its_coil_holds_it() {
    let mut f = fixture("relay-shown");
    let index = examples()
        .iter()
        .position(|e| e.name == "Relay driver")
        .unwrap();
    f.rig.app.request(Pending::Example(index));
    f.rig.settle();
    f.leave_unsaved();
    // The switch is open: at rest, stopped and running.
    assert!(f.rig.app.pulled_in_relays().is_empty());
    let doc = &mut f.rig.app.active_mut().doc;
    let switch = doc
        .schematic()
        .components
        .iter()
        .find(|c| matches!(c.kind, dunbrec_core::ComponentKind::Switch { .. }))
        .unwrap()
        .id;
    doc.edit(|s| crate::canvas::toggle_switch(s, switch));
    f.rig.settle();
    f.rig.app.run_pressed(false);
    let started = std::time::Instant::now();
    while f.rig.app.pulled_in_relays().len() != 1 {
        assert!(
            started.elapsed().as_secs() < 60,
            "{:?}",
            f.rig.app.simulation.error()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        f.rig.frame(vec![]);
    }
}

#[test]
fn updates_are_checked_for_from_the_help_menu_even_with_no_project() {
    let mut f = fixture("updates");
    let (url, server) = crate::updates::stand_in("200 OK", r#"{"tag_name":"v999.0.0"}"#);
    f.rig.app.updater.latest = url;
    f.rig.app.close_project();
    f.rig.settle();
    assert!(f.rig.app.project.is_none());
    // Nothing is asked until the item is chosen.
    assert!(f.rig.app.update_check.is_none() && !server.is_finished());
    f.rig.click("Help");
    f.rig.click("Check for updates…");
    assert!(f.rig.app.asking());
    let started = std::time::Instant::now();
    while f.rig.app.update_check.as_ref().is_some_and(|c| c.busy()) {
        assert!(started.elapsed().as_secs() < 30, "no answer");
        std::thread::sleep(std::time::Duration::from_millis(20));
        f.rig.frame(vec![]);
    }
    server.join().unwrap();
    f.rig.settle();
    assert!(
        shows_part(&f, "A new version is available: Dunbrec 999.0.0."),
        "{:?}",
        f.rig.seen
    );
    f.rig.click("Close");
    assert!(f.rig.app.update_check.is_none() && !f.rig.app.asking());
}

mod tools;
mod updating;

#[test]
fn the_about_box_lists_the_contributors() {
    let mut f = fixture("about");
    f.rig.click("Help");
    f.rig.click("About Dunbrec");
    assert!(shows_part(&f, "2026 by CodeGator."), "{:?}", f.rig.seen);
    for gone in ["All rights reserved", "Free software:"] {
        assert!(!shows_part(&f, gone), "{gone}");
    }
    f.rig.app.about.tab = 1;
    f.rig.settle();
    for shown in ["PEOPLE  (1)", "@martycook", "AI MODELS", "Claude Opus 5.5"] {
        assert!(shows_part(&f, shown), "{shown}: {:?}", f.rig.seen);
    }
}

#[test]
fn the_help_menu_leads_to_the_user_guide() {
    let mut f = fixture("guide");
    f.rig.click("Help");
    for label in [
        "About Dunbrec",
        "User guide",
        "Keyboard shortcuts",
        "Check for updates…",
    ] {
        assert!(shows(&f, label), "{label}: {:?}", f.rig.seen);
    }
    f.rig.click("User guide");
    f.rig.settle();
    assert!(
        f.rig.app.guide.open && !f.rig.app.asking(),
        "it is not a question"
    );
    assert!(shows_part(&f, "Getting started"), "{:?}", f.rig.seen);
    f.rig.click("Instruments");
    assert!(f.rig.app.guide.open);
}

#[test]
fn f1_opens_the_user_guide_with_or_without_a_project() {
    let mut f = fixture("f1");
    let press = |rig: &mut Rig| {
        rig.frame(vec![egui::Event::Key {
            key: egui::Key::F1,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        rig.settle();
    };
    assert!(!f.rig.app.guide.open);
    press(&mut f.rig);
    assert!(f.rig.app.guide.open);
    assert!(shows_part(&f, "Getting started"), "{:?}", f.rig.seen);
    // Pressed again it stays open.
    press(&mut f.rig);
    assert!(f.rig.app.guide.open);

    f.rig.app.guide.open = false;
    f.rig.app.close_project();
    f.rig.settle();
    assert!(f.rig.app.project.is_none());
    press(&mut f.rig);
    assert!(f.rig.app.guide.open);
    assert!(shows_part(&f, "Getting started"), "{:?}", f.rig.seen);
}

#[test]
fn a_circuit_given_at_start_opens_in_the_project_that_lists_it() {
    let mut f = fixture("listed");
    f.rig.app.close_project();
    // One no project lists waits on the Projects screen.
    let stray = f.root.join("Stray.dbr");
    dunbrec_io::dbr::save(&(examples()[0].build)(), &stray).unwrap();
    f.rig.app.waiting_circuit = Some(stray.clone());
    f.rig.app.open_waiting_in_its_project();
    f.rig.settle();
    assert!(f.rig.app.project.is_none() && !f.rig.app.circuit_open);
    assert_eq!(f.rig.app.waiting_circuit, Some(stray));
    // A listed one opens its project, and itself in it.
    f.rig.app.waiting_circuit = Some(f.blink.clone());
    f.rig.app.open_waiting_in_its_project();
    f.rig.settle();
    assert_eq!(f.rig.app.project.as_ref().unwrap().name(), "P");
    assert!(f.rig.app.waiting_circuit.is_none() && f.rig.app.circuit_open);
    assert_eq!(f.rig.app.active().doc.path(), Some(f.blink.as_path()));
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
}

// ------------------------------------------------------ crash recovery ---

use crate::recovery::Recovery;

impl Fixture {
    /// Keep copies of unsaved work, as the real app does.
    fn keep_copies(&mut self) {
        self.rig.app.recovery = Recovery::new(Some(self.root.join("recovery")));
    }

    /// Dunbrec stops dead, and another is started on the same project.
    fn crash(&mut self) {
        let file = self.rig.app.project.as_ref().unwrap().file.clone();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        // The old app is dropped without being told it is closing.
        self.rig.app = DunbrecApp::new(&cc, None, Some(file));
        self.rig.ctx = ctx;
        self.rig.seen.clear();
        self.keep_copies();
        self.rig.app.offer_recovery();
        self.rig.settle();
    }

    /// How many copies are on the disk.
    fn copies(&self) -> usize {
        std::fs::read_dir(self.root.join("recovery"))
            .into_iter()
            .flatten()
            .flatten()
            .flat_map(|session| std::fs::read_dir(session.path()).into_iter().flatten())
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "copy"))
            .count()
    }
}

#[test]
fn a_copy_is_kept_only_while_there_is_unsaved_work() {
    let mut f = fixture("copies");
    f.keep_copies();
    f.open_both();
    assert_eq!(f.copies(), 0);
    f.add_a_resistor();
    assert_eq!(f.copies(), 1);
    f.rig.app.save(false);
    f.rig.settle();
    assert_eq!(f.copies(), 0, "saved");
    f.add_a_resistor();
    f.rig.app.active_mut().doc.undo();
    f.rig.settle();
    assert_eq!(f.copies(), 0, "back as saved");
    f.add_a_resistor();
    let id = f.rig.app.active().id;
    f.rig.app.request(Pending::CloseCircuit(id));
    f.rig.settle();
    f.rig.click("Discard changes");
    assert_eq!(f.copies(), 0, "discarded");
    // Closing Dunbrec as it should leaves nothing behind.
    f.open(&f.divider.clone());
    f.add_a_resistor();
    use eframe::App as _;
    f.rig.app.on_exit();
    assert_eq!(f.copies(), 0);
}

#[test]
fn a_later_change_is_copied_a_few_seconds_on() {
    let mut f = fixture("later");
    f.keep_copies();
    f.open(&f.divider.clone());
    let parts = f.rig.app.active().doc.schematic().components.len();
    f.add_a_resistor();
    f.add_a_resistor();
    for _ in 0..60 {
        f.rig.frame(vec![]);
    }
    f.crash();
    f.rig.click("Restore");
    assert_eq!(
        f.rig.app.active().doc.schematic().components.len(),
        parts + 2
    );
}

#[test]
fn work_a_crash_left_can_be_restored_without_touching_its_file() {
    let mut f = fixture("restore");
    f.keep_copies();
    f.open_both();
    let parts = Fixture::parts(&f.divider);
    f.add_a_resistor();
    f.crash();
    assert!(f.rig.app.recover_ask.is_some() && !f.rig.app.circuit_open);
    f.rig.click("Restore");
    assert_eq!(f.rig.open_names(), ["Divider"], "only what was unsaved");
    assert!(f.rig.app.active().doc.is_dirty());
    assert_eq!(
        f.rig.app.active().doc.schematic().components.len(),
        parts + 1
    );
    assert_eq!(Fixture::parts(&f.divider), parts, "not written");
    assert_eq!(f.copies(), 1, "the new copy, not the old one");
    // And it survives a second crash.
    f.crash();
    f.rig.click("Restore");
    f.rig.app.save(false);
    f.rig.settle();
    assert_eq!(Fixture::parts(&f.divider), parts + 1);
    assert_eq!(f.copies(), 0);
}

#[test]
fn not_now_asks_again_and_discard_does_not() {
    let mut f = fixture("notnow");
    f.keep_copies();
    f.open(&f.divider.clone());
    f.add_a_resistor();
    f.crash();
    f.rig.click("Not now");
    assert!(f.rig.app.recover_ask.is_none() && !f.rig.app.circuit_open);
    f.crash();
    f.rig.click("Discard");
    assert!(!f.rig.app.circuit_open);
    assert_eq!(f.copies(), 0);
    f.crash();
    assert!(f.rig.app.recover_ask.is_none());
}

#[test]
fn a_restored_program_and_a_circuit_never_saved_come_back() {
    let mut f = fixture("program");
    f.keep_copies();
    f.open(&f.blink.clone());
    f.give_the_chip_a_file();
    f.rig.app.save(false);
    f.rig.settle();
    let file = f.root.join("blink.asm");
    let was = std::fs::read_to_string(&file).unwrap();
    f.rig.app.active_mut().doc.edit(|s| {
        s.sources
            .get_mut("blink.asm")
            .unwrap()
            .text
            .push_str("; more\n");
    });
    f.rig.settle();
    f.rig.app.request(Pending::Example(0));
    f.rig.settle();
    f.leave_unsaved();
    f.add_a_resistor();
    f.crash();
    f.rig.click("Restore");
    // The never saved one is asked about, as any new circuit is. Cancel does
    // not throw restored work away without asking.
    f.rig.click("Cancel");
    assert!(f.rig.app.pending.is_some(), "asked before it is lost");
    f.rig.click("Keep editing");
    assert!(f.rig.app.pending.is_none() && !f.rig.app.asking());
    assert_eq!(f.rig.open_names().len(), 2);
    let example = &f.rig.app.circuits[0];
    let blink = &f.rig.app.circuits[1];
    let (example, blink) = if blink.name() == "Blink" {
        (example, blink)
    } else {
        (blink, example)
    };
    assert!(example.doc.path().is_none() && example.doc.is_dirty());
    assert_eq!(example.name(), examples()[0].name);
    assert!(
        blink.doc.schematic().sources["blink.asm"]
            .text
            .ends_with("; more\n")
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), was, "not written");
}

/// An app with nothing open, as at start, and nothing stored.
fn bare_rig() -> Rig {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let app = DunbrecApp::new(&cc, None, None);
    let mut rig = Rig {
        ctx,
        app,
        time: 0.0,
        seen: Vec::new(),
    };
    rig.settle();
    rig
}

#[test]
fn the_welcome_tour_is_shown_to_whoever_has_not_seen_it() {
    let started = |seen: Option<bool>, recent: bool, nothing_asked: bool| {
        let mut rig = bare_rig();
        rig.app.settings.tour_seen = seen;
        if recent {
            rig.app
                .settings
                .remember_project(std::path::Path::new("P.dbrproj"));
        }
        rig.app.start_tour_if_new(nothing_asked);
        (rig.app.tour.is_some(), rig.app.settings.tour_seen)
    };
    // Someone new: shown once, and counted as seen from then on.
    assert_eq!(started(None, false, true), (true, Some(true)));
    // Settings from before the tour: those who have made projects know their
    // way around, and are not shown it.
    assert_eq!(started(None, true, true), (false, Some(true)));
    assert_eq!(started(Some(true), false, true), (false, Some(true)));
    // Reset in Preferences: shown again, whatever has been made since.
    assert_eq!(started(Some(false), true, true), (true, Some(true)));
    // Started to open a file: not interrupted, and still to be shown.
    assert_eq!(started(None, false, false), (false, None));
    assert_eq!(started(Some(false), false, false), (false, Some(false)));
}

#[test]
fn the_welcome_tour_opens_an_example_and_puts_everything_back() {
    let mut rig = bare_rig();
    rig.app.begin_tour();
    rig.settle();
    assert!(
        rig.app.project.is_none(),
        "the first card is on the Projects screen"
    );

    // The second card points at the Projects screen's buttons.
    rig.click("Next");
    assert!(rig.app.project.is_none() && rig.app.tour.as_ref().unwrap().step == 1);
    assert!(crate::tour::place_of(&rig.ctx, crate::tour::Spot::Projects).is_some());
    // The third needs the example.
    rig.click("Next");
    let dir = rig.app.tour.as_ref().unwrap().scratch.clone().unwrap();
    assert!(rig.app.project.is_some() && rig.app.circuit_open);
    assert_eq!(rig.active_name(), "Circuit 1");
    assert!(dir.is_dir());
    assert!(
        !rig.app.settings.recent_projects.is_empty() && rig.app.tour_project_file().is_some(),
        "the example is a project while the tour lasts"
    );

    // Every card has what it points at, drawn in this window.
    let mut shown = crate::tour::STEPS
        .iter()
        .position(|s| s.in_project)
        .unwrap();
    loop {
        let tour = rig.app.tour.as_ref().unwrap();
        let step = &crate::tour::STEPS[tour.step];
        if let Some(spot) = step.spot {
            assert!(
                crate::tour::place_of(&rig.ctx, spot).is_some(),
                "{} points at nothing",
                step.title
            );
        }
        if tour.last() {
            break;
        }
        rig.click("Next");
        shown += 1;
    }
    assert_eq!(shown + 1, crate::tour::STEPS.len());
    // Back goes back, to the Projects screen too (which puts the example away),
    // and the end of the tour closes the example.
    while rig.app.tour.as_ref().unwrap().step > 1 {
        rig.click("Back");
    }
    assert!(rig.app.project.is_none() && rig.app.tour.as_ref().unwrap().scratch.is_none());
    assert!(!dir.exists(), "put away with the project");
    assert!(rig.app.settings.recent_projects.is_empty());
    while !rig.app.tour.as_ref().unwrap().last() {
        rig.click("Next");
    }
    let dir = rig.app.tour.as_ref().unwrap().scratch.clone().unwrap();
    rig.click("Back");
    assert_eq!(
        rig.app.tour.as_ref().unwrap().step,
        crate::tour::STEPS.len() - 2
    );
    rig.click("Next");
    rig.click("Done");
    assert!(rig.app.tour.is_none() && rig.app.project.is_none());
    assert!(
        rig.app.settings.recent_projects.is_empty(),
        "not remembered"
    );
    assert!(!dir.exists(), "deleted");
}

#[test]
fn escape_leaves_the_welcome_tour_wherever_it_is() {
    let escape = || {
        vec![egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    };
    // On the first card, before any example is made.
    let mut rig = bare_rig();
    rig.app.begin_tour();
    rig.settle();
    rig.frame(escape());
    assert!(rig.app.tour.is_none());
    // And with the example open.
    rig.app.begin_tour();
    rig.settle();
    rig.click("Next");
    rig.click("Next");
    let dir = rig.app.tour.as_ref().unwrap().scratch.clone().unwrap();
    rig.frame(escape());
    rig.settle();
    assert!(rig.app.tour.is_none() && rig.app.project.is_none() && !dir.exists());
    assert!(rig.app.settings.recent_projects.is_empty());
}

#[test]
fn the_welcome_tour_can_be_asked_for_from_preferences_and_help() {
    let mut rig = bare_rig();
    // Preferences: the button, and the choice for the next start.
    rig.app.settings_dialog.open();
    rig.app.settings.tour_seen = Some(true);
    rig.settle();
    rig.click("General");
    rig.click("Show the welcome tour when Dunbrec starts");
    assert_eq!(rig.app.settings.tour_seen, Some(false));
    rig.click("Show the welcome tour now");
    assert!(rig.app.tour.is_some() && !rig.app.settings_dialog.open);
    rig.frame(vec![]);
    assert!(rig.app.tour.as_ref().is_some_and(|t| t.step == 0));
}

#[test]
fn the_welcome_tour_from_help_asks_about_unsaved_changes_first() {
    let mut f = fixture("tour");
    f.open_both();
    f.add_a_resistor();
    f.rig.app.request(Pending::Tour);
    f.rig.settle();
    assert!(f.rig.app.pending.is_some() && f.rig.app.tour.is_none());
    f.rig.click("Keep editing");
    assert!(f.rig.app.pending.is_none() && f.rig.app.tour.is_none());
    assert!(f.rig.app.project.is_some());
    f.rig.app.request(Pending::Tour);
    f.rig.settle();
    f.rig.click("Discard changes");
    assert!(f.rig.app.tour.is_some() && f.rig.app.project.is_none());
}

#[test]
fn an_example_given_at_start_waits_and_is_said_to_until_a_project_is_open() {
    let f = fixture("waiting-example");
    let project = f.root.join("P").with_extension(crate::project::EXTENSION);
    let start = || {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let given = (
            example("RC low-pass filter"),
            "RC low-pass filter".to_string(),
        );
        let app = DunbrecApp::opened(&cc, Startup::Unsaved(Box::new(given)));
        let mut rig = Rig {
            ctx,
            app,
            time: 0.0,
            seen: Vec::new(),
        };
        rig.settle();
        rig
    };
    let said = "“RC low-pass filter” is waiting";
    let says = |rig: &Rig| rig.seen.iter().any(|(text, _)| text == said);

    let mut rig = start();
    assert!(says(&rig), "{:?}", rig.seen);
    rig.app.open_project(&project);
    rig.settle();
    assert!(!says(&rig));
    assert_eq!(rig.app.active().name(), "RC low-pass filter");
    assert!(rig.app.name_prompt.is_some(), "asked to save it");

    let mut rig = start();
    rig.click("Dismiss");
    assert!(!says(&rig));
    assert!(!rig.app.circuit_open);
}

#[test]
fn tidying_a_circuit_is_one_step_that_undo_takes_back() {
    let mut f = fixture("tidy");
    f.open_both();
    f.rig.click_circuit("Divider");
    let before = f.rig.app.active().doc.schematic().clone();
    f.rig.app.tidy_circuit();
    let after = f.rig.app.active().doc.schematic();
    assert_eq!(
        dunbrec_core::build_netlist(after).elements.len(),
        dunbrec_core::build_netlist(&before).elements.len()
    );
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
    assert!(f.rig.app.active_mut().doc.undo());
    assert_eq!(*f.rig.app.active().doc.schematic(), before);
}

#[test]
fn probes_follow_their_nets_when_a_circuit_is_tidied() {
    let mut f = fixture("tidy-probes");
    f.open_both();
    f.rig.click_circuit("Divider");
    let s = f.rig.app.active().doc.schematic().clone();
    // The first pin on the net at a point: the same net has the same one.
    let net = |s: &dunbrec_core::Schematic, at| {
        let n = dunbrec_core::build_netlist(s);
        let node = crate::canvas::NodeMap::new(s, &n).node_at(s, &n, at)?;
        n.elements.iter().find_map(|e| {
            e.nodes
                .iter()
                .position(|x| *x == node)
                .map(|i| (e.component, i))
        })
    };
    let at = s.components[0].pin_positions().nth(1).unwrap().1;
    let before = net(&s, at).expect("on a net");
    f.rig.app.bench.scope_probes[0] = Some(at);
    f.rig.app.tidy_circuit();
    let now = f.rig.app.active().doc.schematic().clone();
    let moved = f.rig.app.bench.scope_probes[0].expect("kept");
    assert_eq!(net(&now, moved), Some(before));
}

#[test]
fn the_temperature_window_stays_up_over_a_circuit_and_changes_nothing_by_itself() {
    let mut f = fixture("temperature-window");
    f.open_both();
    f.rig.click_circuit("Divider");
    f.rig.app.temperature_open = true;
    f.rig.settle();
    assert!(f.rig.app.temperature_open);
    assert_eq!(f.rig.app.active().doc.schematic().temperature, None);
}

#[test]
fn the_calculators_are_a_tab_beside_the_circuits() {
    let mut f = fixture("calculators-tab");
    f.open_both();
    f.rig.click_circuit("Divider");
    assert!(f.rig.app.circuit_in_front());
    f.rig.app.calculators.open = true;
    f.rig.settle();
    assert!(dock::is_open(&f.rig.app.dock, Pane::Calculators));
    // The circuit's commands have nothing to act on while they are in front.
    assert!(!f.rig.app.circuit_in_front());
    let id = f.rig.app.active().id;
    dock::bring_to_front(&mut f.rig.app.dock, Pane::Circuit(id));
    f.rig.settle();
    assert!(f.rig.app.circuit_in_front());
    assert!(f.rig.app.calculators.open);
    // Shutting them takes the tab away, and it stays away.
    f.rig.app.calculators.open = false;
    dock::close(&mut f.rig.app.dock, Pane::Calculators);
    f.rig.settle();
    assert!(!f.rig.app.calculators.open);
    assert!(!dock::is_open(&f.rig.app.dock, Pane::Calculators));
}

#[test]
fn the_quizzes_are_a_tab_beside_the_circuits() {
    let mut f = fixture("quizzes-tab");
    f.open_both();
    f.rig.click_circuit("Divider");
    f.rig.app.quizzes.open = true;
    f.rig.settle();
    assert!(dock::is_open(&f.rig.app.dock, Pane::Quizzes));
    assert!(dock::quizzes_in_front(&f.rig.app.dock));
    assert!(!f.rig.app.circuit_in_front());
    // Shutting it takes the tab away, and it stays away.
    f.rig.app.quizzes.open = false;
    dock::close(&mut f.rig.app.dock, Pane::Quizzes);
    f.rig.settle();
    assert!(!f.rig.app.quizzes.open);
    assert!(!dock::is_open(&f.rig.app.dock, Pane::Quizzes));
}

/// How the tidy router does on every example. `cargo test -p dunbrec-app
/// tidy_routing_of_the_examples -- --nocapture` prints the report. History:
/// 24 drawn and 52 crossings before the router could try other net orders;
/// 25 and 42 after; 33 once parts of more than 8 pins were let in (the
/// crossings of those, mostly the CD4511 and 74HC157, are for stage 2); 70 once
/// the parts that hang from one pin of a chip were put in a column beside it
/// (the CD4511 from 35 crossings to 16, the 74HC157 from 29 to 7), at the price of
/// one more among the small circuits, as one-pin parts now keep wires out; and
/// 47 once chips were put in the order their pins say (left pins in, right pins
/// out), which took both of those to no crossings at all; and 55 with relays and
/// the Arduino counter drawn too, more room between columns that many nets run
/// between, and the parts of a chain kept together (depth first); and 57 with the
/// three examples that have buses drawn too, so that all 38 are; and 53 once a
/// small circuit is drawn with its parts met both ways and the neater kept; and 42 once
/// neighbouring columns of a circuit of up to 24 parts are tried the other way round.
/// 43 with 826 wires instead of 905 once parts with two pins, one on a chip pin, hang beside the
/// chip like parts of one pin (one more crossing in the CD4066, and fewer, shorter wires).
#[test]
fn tidy_routing_of_the_examples() {
    let (mut drawn, mut small_crossings, mut crossings, mut wires) = (0, 0, 0, 0);
    let mut chips = Vec::new();
    for (i, e) in crate::examples::examples().iter().enumerate() {
        let s = (e.build)();
        let small = s.components.iter().all(|c| c.kind.pins().len() <= 8);
        let start = std::time::Instant::now();
        let result = dunbrec_io::tidy::tidy_schematic(&s);
        let ms = start.elapsed().as_millis();
        match result {
            Ok(t) => {
                let x = dunbrec_io::tidy::wire_crossings(&t);
                println!(
                    "{:>2} {:<34} ok  crossings {x:>3}  wires {:>4}  {ms} ms",
                    i + 1,
                    e.name,
                    t.wires.len()
                );
                drawn += 1;
                crossings += x;
                if small {
                    small_crossings += x;
                }
                chips.push((e.name, x));
                wires += t.wires.len();
            }
            Err(why) => {
                println!("{:>2} {:<34} NO  {why}  {ms} ms", i + 1, e.name);
                panic!("{}: {why}", e.name);
            }
        }
    }
    println!("drawn {drawn}, crossings {crossings}, wires {wires}");
    assert!(drawn == 39, "{drawn} drawn");
    assert!(
        small_crossings <= 43,
        "{small_crossings} crossings among the small circuits"
    );
    assert!(crossings <= 43, "{crossings} crossings in all");
    for (name, most) in [("CD4511 digit counter", 0), ("74HC157 source selector", 0)] {
        let (_, x) = chips.iter().find(|c| c.0 == name).expect(name);
        assert!(*x <= most, "{name}: {x} crossings");
    }
}

#[test]
fn every_example_that_can_be_laid_out_can_be_laid_out_in_each_style() {
    use dunbrec_io::tidy::{Flow, Labels, Options, tidy_schematic_with};
    let styles = [
        Options::default(),
        Options {
            flow: Flow::TopToBottom,
            labels: Labels::Named,
        },
        Options {
            flow: Flow::LeftToRight,
            labels: Labels::All,
        },
        Options {
            flow: Flow::TopToBottom,
            labels: Labels::None,
        },
    ];
    for e in crate::examples::examples() {
        let s = (e.build)();
        let results: Vec<bool> = styles
            .iter()
            .map(|&o| tidy_schematic_with(&s, o).is_ok())
            .collect();
        assert!(
            results.iter().all(|&ok| ok == results[0]),
            "{}: {results:?}",
            e.name
        );
    }
}

#[test]
fn no_laid_out_wire_dangles_in_any_style() {
    use dunbrec_io::tidy::{Flow, Labels, Options, tidy_schematic_with};
    let mut bad = Vec::new();
    for e in crate::examples::examples() {
        let s = (e.build)();
        for flow in [Flow::LeftToRight, Flow::TopToBottom] {
            let options = Options {
                flow,
                labels: Labels::Named,
            };
            let Ok(t) = tidy_schematic_with(&s, options) else {
                continue;
            };
            for w in &t.wires {
                for end in [w.a, w.b] {
                    let held = t
                        .components
                        .iter()
                        .any(|c| c.pin_positions().any(|(_, q)| q == end))
                        || t.labels.iter().any(|l| l.position == end)
                        || t.buses.iter().any(|b| b.contains(end))
                        || t.wires.iter().any(|o| {
                            o.id != w.id && (o.a == end || o.b == end || o.contains_interior(end))
                        });
                    if !held {
                        bad.push(format!(
                            "{} {flow:?}: wire {:?}-{:?} ends at {end:?}",
                            e.name, w.a, w.b
                        ));
                    }
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{}",
        bad.join(
            "
"
        )
    );
}

/// Writes the examples laid out each way into `target/layouts`, to open and look at:
/// `cargo test -p dunbrec-app write_the_layouts -- --ignored`.
#[test]
#[ignore = "writes files for a person to look at"]
fn write_the_layouts() {
    use dunbrec_io::tidy::{Flow, Labels, Options, tidy_schematic_with};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/layouts");
    std::fs::create_dir_all(&dir).unwrap();
    for e in crate::examples::examples() {
        let s = (e.build)();
        for (flow, tag) in [(Flow::LeftToRight, "across"), (Flow::TopToBottom, "down")] {
            let options = Options {
                flow,
                labels: Labels::Named,
            };
            if let Ok(t) = tidy_schematic_with(&s, options) {
                let name = e.name.replace(['/', '±', ' '], "_");
                let text = dunbrec_io::dbr::to_string(&t).unwrap();
                std::fs::write(dir.join(format!("{name}-{tag}.dbr")), text).unwrap();
            }
        }
    }
}

#[test]
fn the_layout_window_lays_out_with_the_chosen_style_and_remembers_it() {
    use dunbrec_io::tidy::{Flow, Labels};
    let mut f = fixture("layout-window");
    f.open_both();
    f.rig.click_circuit("Divider");
    let before = f.rig.app.active().doc.schematic().clone();
    f.rig.app.layout_open = true;
    f.rig.settle();
    // Opening it changes nothing by itself.
    assert!(f.rig.app.layout_open);
    assert_eq!(*f.rig.app.active().doc.schematic(), before);
    f.rig.app.settings.layout.flow = Flow::TopToBottom;
    f.rig.app.settings.layout.labels = Labels::None;
    f.rig.click("Lay out");
    assert!(!f.rig.app.layout_open);
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
    assert_ne!(*f.rig.app.active().doc.schematic(), before);
    assert_eq!(f.rig.app.settings.layout.flow, Flow::TopToBottom);
}

#[test]
fn a_group_is_one_box_that_leaves_the_circuit_as_it_was() {
    use crate::canvas::{self, Item};
    let mut f = fixture("group-box");
    f.open_both();
    f.rig.click_circuit("Divider");
    let before = f.rig.app.active().doc.schematic().clone();
    let parts = before.components.len();
    assert!(parts >= 2);
    f.rig.app.active_mut().select_all();
    assert!(f.rig.app.active().can_group());
    f.rig.app.active_mut().group_selection("Divider");
    let s = f.rig.app.active().doc.schematic().clone();
    assert_eq!(s.groups.len(), 1);
    assert!(s.groups[0].collapsed);
    assert_eq!(s.components, before.components, "no part moved");
    assert_eq!(s.wires, before.wires);
    // The box is what is found where the parts are, and it is what is selected.
    let gid = s.groups[0].id;
    let area = canvas::group_box(&s, &s.groups[0]).expect("a box");
    assert_eq!(canvas::hit_test(&s, area.center()), Some(Item::Group(gid)));
    assert_eq!(
        f.rig.app.active().canvas.selection,
        std::collections::BTreeSet::from([Item::Group(gid)])
    );
    // A box in a box-select takes its parts with it, once.
    assert_eq!(
        canvas::items_in_rect(&s, area.expand(1.0)),
        vec![Item::Group(gid)]
    );
    // Expanded, the parts can be picked again.
    f.rig.app.active_mut().toggle_group();
    assert!(!f.rig.app.active().doc.schematic().groups[0].collapsed);
    f.rig.app.active_mut().toggle_group();
    // Deleting the box deletes what is in it, and the group with it.
    f.rig.app.active_mut().delete_selection();
    let s = f.rig.app.active().doc.schematic();
    assert!(s.components.is_empty() && s.groups.is_empty());
    f.rig.app.active_mut().doc.undo();
    assert_eq!(f.rig.app.active().doc.schematic().groups.len(), 1);
    f.rig.app.active_mut().canvas.selection = std::collections::BTreeSet::from([Item::Group(gid)]);
    f.rig.app.active_mut().ungroup_selection();
    assert!(f.rig.app.active().doc.schematic().groups.is_empty());
}

#[test]
fn laying_out_a_circuit_keeps_its_groups_but_opens_them() {
    let mut f = fixture("group-layout");
    f.open_both();
    f.rig.click_circuit("Divider");
    f.rig.app.active_mut().select_all();
    f.rig.app.active_mut().group_selection("Amp");
    let parts: Vec<_> = f.rig.app.active().doc.schematic().groups[0]
        .components
        .clone();
    let laid =
        dunbrec_io::tidy::tidy_schematic(f.rig.app.active().doc.schematic()).expect("lays out");
    assert_eq!(laid.groups.len(), 1);
    assert!(!laid.groups[0].collapsed);
    assert!(laid.groups[0].wires.is_empty());
    assert!(laid.groups[0].components.iter().all(|c| parts.contains(c)));
    assert!(laid.groups[0].components.len() >= 2);
}

#[test]
fn laying_out_with_no_labels_draws_a_bus_as_plain_wires() {
    use dunbrec_io::tidy::{Flow, Labels, Options, tidy_schematic_with};
    let e = crate::examples::examples()
        .iter()
        .find(|e| e.name == "74HC138 chaser")
        .expect("the example");
    let s = (e.build)();
    assert!(!s.buses.is_empty());
    let options = Options {
        flow: Flow::LeftToRight,
        labels: Labels::None,
    };
    let t = tidy_schematic_with(&s, options).expect("laid out");
    assert!(t.buses.is_empty() && t.labels.is_empty());
}

#[test]
fn a_bus_between_two_chips_is_laid_out_as_plain_wires() {
    use dunbrec_core::{ComponentKind, Point, Schematic};
    let mut s = Schematic::new();
    let a = s.add_component(ComponentKind::Hc595, Point::new(0, 0));
    let b = s.add_component(ComponentKind::Hc595, Point::new(40, 0));
    let pins = |s: &Schematic, id, right: bool| -> Vec<Point> {
        let c = s.component(id).unwrap();
        c.pin_positions()
            .filter(|&(_, p)| (p.x > c.position.x) == right && p.x != c.position.x)
            .map(|(_, p)| p)
            .take(3)
            .collect()
    };
    let (from, to) = (pins(&s, a, true), pins(&s, b, false));
    assert_eq!((from.len(), to.len()), (3, 3));
    s.add_bus(Point::new(20, -20), Point::new(20, 40));
    for (i, (p, q)) in from.iter().zip(&to).enumerate() {
        for end in [*p, *q] {
            let tap = Point::new(20, end.y);
            s.add_wire(end, tap);
            s.add_label(format!("N{i}"), tap);
        }
    }
    let laid = dunbrec_io::tidy::tidy_schematic(&s).expect("is laid out, not refused");
    assert!(laid.buses.is_empty(), "drawn as plain wires");
    let before = dunbrec_core::netlist::build_netlist(&s);
    let after = dunbrec_core::netlist::build_netlist(&laid);
    assert_eq!(before.elements.len(), after.elements.len());
}

#[test]
fn a_chip_is_drawn_between_what_feeds_it_and_what_it_feeds() {
    let e = crate::examples::examples()
        .iter()
        .find(|e| e.name == "CD4511 digit counter")
        .expect("the example");
    let t = dunbrec_io::tidy::tidy_schematic(&(e.build)()).expect("laid out");
    let x = |name: &str| {
        t.components
            .iter()
            .find(|c| c.designator == name)
            .map(|c| c.position.x)
            .expect(name)
    };
    // The counter feeds the decoder, which feeds the display.
    assert!(
        x("U2") < x("U1") && x("U1") < x("DS1"),
        "{} {} {}",
        x("U2"),
        x("U1"),
        x("DS1")
    );
    // The clock is on the left of the counter, as it feeds it.
    assert!(x("CLK1") < x("U2"));
}

#[test]
fn laying_out_an_example_adds_no_problem_the_example_did_not_have() {
    for e in crate::examples::examples() {
        let s = (e.build)();
        let Ok(t) = dunbrec_io::tidy::tidy_schematic(&s) else {
            continue;
        };
        let before = dunbrec_core::build_netlist(&s).diagnostics;
        for problem in dunbrec_core::build_netlist(&t).diagnostics {
            assert!(before.contains(&problem), "{}: {problem:?}", e.name);
        }
    }
}

#[test]
fn a_circuit_with_buses_keeps_them_when_laid_out() {
    for name in [
        "74HC165 parallel to serial",
        "74HC138 chaser",
        "74HC151 serialiser",
    ] {
        let e = crate::examples::examples()
            .iter()
            .find(|e| e.name == name)
            .expect(name);
        let s = (e.build)();
        let t = dunbrec_io::tidy::tidy_schematic(&s).expect(name);
        assert_eq!(t.buses.len(), s.buses.len(), "{name}");
        // Every tap stands on a bus, and the nets are the ones there were.
        let nets = |s: &dunbrec_core::Schematic| {
            let n = dunbrec_core::build_netlist(s);
            let mut v: Vec<String> = n
                .nodes
                .iter()
                .filter(|x| x.tap)
                .map(|x| x.name.clone())
                .collect();
            v.sort();
            v
        };
        assert_eq!(nets(&t), nets(&s), "{name}");
        assert!(
            t.labels
                .iter()
                .filter(|l| t.bus_at(l.position).is_some())
                .count()
                >= 2,
            "{name}"
        );
    }
}
