//! The offer to install the Arduino tools, with a stand-in for installing.

use super::*;
use dunbrec_mcu::arduino::BuildError;
use dunbrec_mcu::arduino::setup::Plan;

/// A chip running a sketch whose build has just found no tools.
fn missing_tools(tag: &str) -> Fixture {
    let mut f = fixture(tag);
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
    // A computer with the tools builds it: let that end, then change it so
    // that it counts as not built.
    let started = std::time::Instant::now();
    while f.rig.app.active().code.is_building() {
        assert!(started.elapsed().as_secs() < 180, "the build never ended");
        std::thread::sleep(std::time::Duration::from_millis(50));
        f.rig.frame(vec![]);
    }
    f.rig.settle();
    f.rig.app.tools_window = None;
    f.rig.app.message = None;
    f.rig.app.installer.plan = || Plan::ToolAndCore;
    f.rig.app.active_mut().doc.edit(|s| {
        let file = s.sources.get_mut("blink.ino").unwrap();
        file.text.push_str("// not built\n");
    });
    f.rig.settle();
    f
}

fn fail_the_build(f: &mut Fixture) {
    let circuit = f.rig.app.active_mut();
    circuit.code.build_asked("blink.ino");
    let text = circuit.doc.schematic().sources["blink.ino"].text.clone();
    circuit.code.record(
        "blink.ino",
        &text,
        dunbrec_core::Chip::Atmega328p,
        Err(BuildError::NoToolchain("none".into())),
    );
}

fn wait_for_the_installer(f: &mut Fixture, label: &str) {
    let started = std::time::Instant::now();
    while !f.rig.seen.iter().any(|(text, _)| text == label) {
        assert!(started.elapsed().as_secs() < 20, "no {label:?}");
        std::thread::sleep(std::time::Duration::from_millis(10));
        f.rig.frame(vec![]);
    }
}

#[test]
fn a_run_without_the_tools_offers_them_and_does_not_blame_the_sketch() {
    let mut f = missing_tools("tools-run");
    // What `continue_run` finds once the build of a run has failed.
    fail_the_build(&mut f);
    f.rig.app.simulation = Simulation::Building {
        start_paused: false,
    };
    f.rig.settle();
    assert!(f.rig.app.tools_window.is_some());
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
    assert!(!f.rig.app.simulation.is_building());

    // A failure says why, and can be tried again.
    f.rig.click("Install");
    wait_for_the_installer(&mut f, "Try again");
    // Once installed, the run asked for goes on.
    f.rig.app.installer.install = |_, _| Ok(());
    f.rig.click("Try again");
    // The stand-in installed nothing, so on a computer without the tools the
    // run that goes on asks for them afresh; with them, it builds and starts.
    let started = std::time::Instant::now();
    while !(f.rig.app.simulation.run().is_some()
        || f.rig.seen.iter().any(|(text, _)| text == "Install"))
    {
        assert!(started.elapsed().as_secs() < 180, "the run did not go on");
        std::thread::sleep(std::time::Duration::from_millis(10));
        f.rig.frame(vec![]);
    }
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
}

#[test]
fn a_build_without_the_tools_offers_them_and_can_be_declined() {
    let mut f = missing_tools("tools-build");
    fail_the_build(&mut f);
    f.rig.settle();
    assert!(f.rig.app.tools_window.is_some());
    f.rig.click("Cancel");
    assert!(f.rig.app.tools_window.is_none());
    assert!(f.rig.app.message.is_none(), "{:?}", f.rig.app.message);
}

#[test]
fn without_a_way_to_install_only_the_commands_are_given() {
    let mut f = missing_tools("tools-by-hand");
    f.rig.app.installer.plan = || Plan::ByHand;
    fail_the_build(&mut f);
    f.rig.settle();
    assert!(!f.rig.seen.iter().any(|(text, _)| text == "Install"));
    f.rig.click("Close");
    assert!(f.rig.app.tools_window.is_none());
    // Not offered again until another build.
    f.rig.settle();
    assert!(f.rig.app.tools_window.is_none());
}
