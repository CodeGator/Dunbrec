//! Updating Dunbrec from inside it: closing for the downloaded installer,
//! remembering what was open, and opening it again afterwards.

use super::*;
use crate::updates::Step;
use crate::updates::install::{self, OpenFile, Outcome, Report, Session};

impl DunbrecApp {
    /// The boxes of checking for, downloading and starting an update.
    pub(super) fn update_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(check) = &mut self.update_check {
            match check.show(ctx, &self.updater) {
                Step::Stay => {}
                Step::Close => self.update_check = None,
                Step::Install(ready) => {
                    self.update_check = None;
                    self.update_ready = Some(ready);
                    // Asks about unsaved work first.
                    self.request(Pending::Update);
                    ctx.request_repaint();
                }
            }
        }
        if self.update_blocked
            && let Some(again) = updates::ask_to_close_others(ctx)
        {
            self.update_blocked = false;
            if again {
                // Nothing could be changed while the box was up.
                self.install_update();
            } else {
                self.cancel_update();
            }
            ctx.request_repaint();
        }
    }

    /// Give up an update, so that nothing installs it later.
    pub(super) fn cancel_update(&mut self) {
        self.update_blocked = false;
        if let Some(ready) = self.update_ready.take() {
            updates::discard(&ready);
        }
    }

    /// An update whose question about unsaved work is no longer being asked
    /// (answered "Keep editing", or overtaken by closing the window) is given
    /// up.
    pub(super) fn drop_unwanted_update(&mut self) {
        if self.update_ready.is_some()
            && !self.update_blocked
            && self.pending != Some(Pending::Update)
        {
            self.cancel_update();
        }
    }

    /// Unsaved work is dealt with: start the helper and close.
    pub(super) fn install_update(&mut self) {
        let Some(ready) = self.update_ready.clone() else {
            return;
        };
        let failed = |why: String| {
            Message::error(
                "Could not update Dunbrec",
                "Nothing was installed. Dunbrec stays open.",
            )
            .with_detail(why)
        };
        match (self.updater.others)() {
            Ok(false) => {}
            Ok(true) => {
                self.update_blocked = true;
                return;
            }
            Err(e) => {
                self.message = Some(failed(e));
                self.cancel_update();
                return;
            }
        }
        let started = install::prepare(&ready, self.session())
            .and_then(|(helper, job)| (self.updater.launch)(&helper, &job));
        match started {
            Ok(()) => {
                // The helper has the download from here on.
                self.update_ready = None;
                self.allow_close = true;
            }
            Err(e) => {
                self.message = Some(failed(e.to_string()));
                self.cancel_update();
            }
        }
    }

    /// What is open now, to be opened again after the update.
    pub(super) fn session(&self) -> Session {
        let project = self.project.as_ref().map(|p| p.file.clone());
        // The tour's example is not the user's.
        if project.is_none() || self.tour_project_file().is_some() {
            return Session::default();
        }
        let mut session = Session {
            project,
            ..Session::default()
        };
        let front = self.circuit_open.then(|| self.active().id);
        for id in dock::circuit_order(&self.dock) {
            let Some(circuit) = self.index_of(id).map(|i| &self.circuits[i]) else {
                continue;
            };
            // One never saved has nothing to be opened from.
            let Some(path) = circuit.doc.path() else {
                continue;
            };
            if front == Some(id) {
                session.front = Some(session.files.len());
            }
            session.files.push(OpenFile {
                path: path.to_path_buf(),
                program: circuit.is_program(),
            });
        }
        session
    }

    /// Open again what was open before the update.
    fn reopen(&mut self, session: &Session) {
        let Some(project) = &session.project else {
            return;
        };
        self.open_project(project);
        if self.project.is_none() {
            return;
        }
        for file in &session.files {
            // A file that was discarded unsaved may never have been written.
            if !file.path.is_file() {
                continue;
            }
            if file.program {
                self.open_program(&file.path);
            } else {
                self.open_path(file.path.clone());
            }
        }
        if let Some(index) = session
            .front
            .and_then(|i| session.files.get(i))
            .and_then(|f| self.circuit_with_file(&f.path))
        {
            self.switch_to(index);
        }
    }

    /// Started again by the update's helper: reopen, and say how it went if
    /// not simply well.
    pub(super) fn after_update(&mut self, report: Report) {
        self.reopen(&report.session);
        let version = &report.version;
        let mut message = match report.outcome {
            Outcome::Installed => return,
            Outcome::RestartNeeded => Message::info(
                "Restart Windows to finish",
                format!("Dunbrec {version} is installed once Windows has restarted."),
            ),
            Outcome::Cancelled => Message::info(
                "The update was cancelled",
                format!(
                    "Dunbrec {version} was not installed: the installation was cancelled, or \
                     the administrator’s permission was not given. You still have the \
                     version you had."
                ),
            ),
            Outcome::Failed(why) => {
                let log = if report.log.is_file() {
                    format!("\n\nThe installer’s log:\n{}", report.log.display())
                } else {
                    String::new()
                };
                Message::error(
                    "The update failed",
                    format!(
                        "Dunbrec {version} was not installed. You still have the version you \
                         had."
                    ),
                )
                .with_detail(format!("{why}{log}"))
            }
        };
        // A file that could not be reopened is said too.
        if let Some(also) = self.message.take() {
            let mut detail = message.detail.take().unwrap_or_default();
            detail.push_str(&format!("\n\n{}: {}", also.title, also.text));
            if let Some(more) = also.detail {
                detail.push_str(&format!("\n{more}"));
            }
            message = message.with_detail(detail.trim_start().to_string());
        }
        self.message = Some(message);
    }
}
