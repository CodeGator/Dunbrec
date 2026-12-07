//! Updating from inside the app, with stand-ins for GitHub and the helper.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use super::*;
use crate::updates::install::{Job, Outcome, Report, Session};
use crate::updates::stand_in_files;

thread_local! {
    /// The job files of the helpers "started".
    static LAUNCHED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    static OTHERS: Cell<bool> = const { Cell::new(false) };
}

fn launched() -> usize {
    LAUNCHED.with_borrow(Vec::len)
}

/// Make `f` an installed copy for which version 999.0.0 can be had, choose
/// Check for updates and then Update now.
fn update_now(f: &mut Fixture) {
    const MSI: &[u8] = b"installer";
    // SHA-256 of `MSI`.
    let sums = format!(
        "{}  Dunbrec-999.0.0-x64.msi\n",
        "9c0d294c05fc1d88d698034609bb81c0c69196327594e4c69d2915c80fd9850c"
    );
    let (latest, _) = crate::updates::stand_in("200 OK", r#"{"tag_name":"v999.0.0"}"#);
    let releases = stand_in_files(vec![
        ("/v999.0.0/SHA256SUMS.txt", "200 OK", sums.into_bytes()),
        ("/v999.0.0/Dunbrec-999.0.0-x64.msi", "200 OK", MSI.to_vec()),
    ]);
    let updater = &mut f.rig.app.updater;
    updater.latest = latest;
    updater.releases = format!("{releases}/");
    updater.strict = false;
    updater.installed = true;
    updater.others = || Ok(OTHERS.get());
    updater.launch = |_, job| {
        LAUNCHED.with_borrow_mut(|l| l.push(job.to_path_buf()));
        Ok(())
    };
    f.rig.click("Help");
    f.rig.click("Check for updates…");
    wait(f);
    f.rig.click("Update now");
    wait(f);
}

/// Until GitHub's stand-in has answered.
fn wait(f: &mut Fixture) {
    let started = std::time::Instant::now();
    while f.rig.app.update_check.as_ref().is_some_and(|c| c.busy()) {
        assert!(started.elapsed().as_secs() < 30, "no answer");
        std::thread::sleep(std::time::Duration::from_millis(20));
        f.rig.frame(vec![]);
    }
    f.rig.settle();
}

fn edit(f: &mut Fixture) {
    f.rig
        .app
        .active_mut()
        .doc
        .edit(|s| s.add_label("X", dunbrec_core::Point::new(0, 0)));
    f.rig.settle();
}

fn job() -> Job {
    let file = LAUNCHED.with_borrow(|l| l.last().unwrap().clone());
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

/// Delete what an update made.
fn remove(installer: &Path) {
    std::fs::remove_dir_all(installer.parent().unwrap()).unwrap();
}

#[test]
fn update_now_downloads_and_hands_over_to_the_helper_with_what_is_open() {
    let mut f = fixture("update-clean");
    f.open_both();
    f.rig.click_circuit("Blink");
    assert_eq!(launched(), 0);
    update_now(&mut f);
    assert!(launched() == 1 && f.rig.app.allow_close, "{:?}", f.rig.seen);
    let job = job();
    assert_eq!(job.version, "999.0.0");
    assert_eq!(std::fs::read(&job.installer).unwrap(), b"installer");
    let files: Vec<&Path> = job.session.files.iter().map(|f| f.path.as_path()).collect();
    assert_eq!(files, [f.blink.as_path(), f.divider.as_path()]);
    assert_eq!(job.session.front, Some(0));
    remove(&job.installer);
}

#[test]
fn keeping_editing_gives_the_update_up_so_a_later_quit_does_not_install_it() {
    let mut f = fixture("update-keep");
    f.open_both();
    edit(&mut f);
    update_now(&mut f);
    assert_eq!(f.rig.app.pending, Some(Pending::Update));
    let installer = f.rig.app.update_ready.clone().unwrap().installer;
    f.rig.click("Keep editing");
    assert!(f.rig.app.pending.is_none() && f.rig.app.update_ready.is_none());
    assert!(!installer.exists(), "the download is deleted");
    f.rig.app.request(Pending::Quit);
    f.rig.settle();
    f.rig.click("Discard changes");
    assert!(f.rig.app.allow_close);
    assert_eq!(launched(), 0);
}

#[test]
fn closing_the_window_at_the_question_gives_the_update_up() {
    let mut f = fixture("update-close");
    f.open_both();
    edit(&mut f);
    update_now(&mut f);
    // What closing the window does while there is unsaved work.
    f.rig.app.pending = Some(Pending::Quit);
    f.rig.settle();
    assert!(f.rig.app.update_ready.is_none());
    f.rig.click("Discard changes");
    assert!(f.rig.app.allow_close);
    assert_eq!(launched(), 0);
}

#[test]
fn a_save_that_fails_gives_the_update_up() {
    let mut f = fixture("update-fail");
    f.open(&f.divider.clone());
    edit(&mut f);
    update_now(&mut f);
    // A folder where the circuit file was cannot be written over.
    std::fs::remove_file(&f.divider).unwrap();
    std::fs::create_dir(&f.divider).unwrap();
    f.rig.click("Save");
    assert!(f.rig.app.message.is_some(), "the failure is said");
    assert!(f.rig.app.pending.is_none() && f.rig.app.update_ready.is_none());
    assert!(!f.rig.app.allow_close);
    assert_eq!(launched(), 0);
}

#[test]
fn saving_or_discarding_goes_on_with_the_update() {
    for (tag, answer) in [("update-save", "Save"), ("update-drop", "Discard changes")] {
        let mut f = fixture(tag);
        f.open(&f.divider.clone());
        let before = std::fs::read(&f.divider).unwrap();
        edit(&mut f);
        update_now(&mut f);
        let launches = launched();
        f.rig.click(answer);
        assert_eq!(launched(), launches + 1, "{answer}");
        assert!(f.rig.app.allow_close);
        let saved = std::fs::read(&f.divider).unwrap() != before;
        assert_eq!(saved, answer == "Save");
        remove(&job().installer);
    }
}

#[test]
fn other_copies_must_be_closed_first() {
    let mut f = fixture("update-others");
    f.open(&f.divider.clone());
    OTHERS.set(true);
    update_now(&mut f);
    assert!(shows_part(&f, "Another copy of Dunbrec is running"));
    assert_eq!(launched(), 0);
    OTHERS.set(false);
    f.rig.click("Update now");
    wait(&mut f);
    assert_eq!(launched(), 1);
    remove(&job().installer);
}

#[test]
fn a_copy_opened_during_the_download_is_asked_about_before_closing() {
    let mut f = fixture("update-late");
    f.open(&f.divider.clone());
    edit(&mut f);
    update_now(&mut f);
    OTHERS.set(true);
    f.rig.click("Discard changes");
    assert!(f.rig.app.update_blocked && !f.rig.app.allow_close);
    assert_eq!(launched(), 0);
    let installer = f.rig.app.update_ready.clone().unwrap().installer;
    f.rig.click("Cancel update");
    assert!(!f.rig.app.update_blocked && f.rig.app.update_ready.is_none());
    assert!(!installer.exists());
    OTHERS.set(false);
}

#[test]
fn a_portable_or_development_copy_is_offered_the_download_page_only() {
    let mut f = fixture("update-portable");
    let (url, _) = crate::updates::stand_in("200 OK", r#"{"tag_name":"v999.0.0"}"#);
    f.rig.app.updater.latest = url;
    // The tests are a development copy.
    assert!(!f.rig.app.updater.installed);
    f.rig.click("Help");
    f.rig.click("Check for updates…");
    wait(&mut f);
    assert!(
        f.rig
            .seen
            .iter()
            .any(|(t, _)| t == "Open the download page")
    );
    assert!(!f.rig.seen.iter().any(|(t, _)| t == "Update now"));
}

#[test]
fn a_download_that_fails_is_explained_in_the_window() {
    let mut f = fixture("update-broken");
    let (latest, _) = crate::updates::stand_in("200 OK", r#"{"tag_name":"v999.0.0"}"#);
    let releases = stand_in_files(vec![(
        "/v999.0.0/SHA256SUMS.txt",
        "404 Not Found",
        Vec::new(),
    )]);
    let updater = &mut f.rig.app.updater;
    updater.latest = latest;
    updater.releases = format!("{releases}/");
    updater.strict = false;
    updater.installed = true;
    updater.others = || Ok(false);
    f.rig.click("Help");
    f.rig.click("Check for updates…");
    wait(&mut f);
    f.rig.click("Update now");
    wait(&mut f);
    assert!(
        shows_part(&f, "The release is missing a file."),
        "{:?}",
        f.rig.seen
    );
    // It can be tried again, or the window closed.
    assert!(f.rig.seen.iter().any(|(t, _)| t == "Update now"));
    f.rig.click("Close");
    assert!(f.rig.app.update_check.is_none() && launched() == 0);
}

#[test]
fn after_an_update_the_files_are_reopened_and_a_failure_is_explained() {
    let mut f = fixture("update-after");
    f.open_both();
    f.rig.click_circuit("Blink");
    let session = f.rig.app.session();
    for (outcome, said) in [
        (Outcome::Installed, None),
        (Outcome::Cancelled, Some("The update was cancelled")),
        (
            Outcome::Failed("error 1603".into()),
            Some("The update failed"),
        ),
        (Outcome::RestartNeeded, Some("Restart Windows to finish")),
    ] {
        f.rig.app.close_project();
        f.rig.app.message = None;
        f.rig.app.after_update(Report {
            version: "999.0.0".into(),
            outcome,
            log: f.root.join("install.log"),
            session: session.clone(),
        });
        f.rig.settle();
        assert_eq!(f.rig.open_names(), ["Blink", "Divider"]);
        assert_eq!(f.rig.active_name(), "Blink");
        let title = f.rig.app.message.as_ref().map(|m| m.title.as_str());
        assert_eq!(title, said);
    }
    // Nothing was open: nothing is reopened.
    f.rig.app.close_project();
    f.rig.app.message = None;
    f.rig.app.after_update(Report {
        version: "999.0.0".into(),
        outcome: Outcome::Installed,
        log: PathBuf::new(),
        session: Session::default(),
    });
    assert!(f.rig.app.project.is_none() && f.rig.app.message.is_none());
}
