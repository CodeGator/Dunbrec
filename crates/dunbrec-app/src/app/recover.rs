//! Keeping copies of unsaved work, and offering back those a crash left.

use super::*;
use crate::recovery::{self, Left};

/// How often the copies are brought up to date (seconds).
const EVERY: f64 = 5.0;

impl DunbrecApp {
    /// Bring the copies of unsaved work up to date. Called at the end of every
    /// frame, so that what the frame changed is counted.
    pub(super) fn keep_copies(&mut self, ctx: &egui::Context) {
        if !self.recovery.is_on() {
            return;
        }
        let dirty = self.dirty_circuits();
        let ids: Vec<u32> = dirty.iter().map(|&i| self.circuits[i].id).collect();
        if let Some(project) = self.project.as_ref().map(|p| p.file.clone())
            && !dirty.is_empty()
        {
            let now = ctx.input(|i| i.time);
            // The first change to a circuit is copied at once.
            if now >= self.copies_due || ids.iter().any(|&id| !self.recovery.has(id)) {
                self.copies_due = now + EVERY;
                for i in dirty {
                    self.keep_copy(i, &project);
                }
            }
            // So that the last change is copied although nothing more happens.
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                (self.copies_due - now).max(0.1),
            ));
        }
        // After writing: what moved from one circuit to another has its new
        // copy before the old one goes.
        self.recovery.retain(&ids);
    }

    fn keep_copy(&mut self, index: usize, project: &std::path::Path) {
        let circuit = &self.circuits[index];
        let kept = circuit
            .snapshot(project)
            .and_then(|s| self.recovery.keep(circuit.id, s).map_err(|e| e.to_string()));
        // Said once, not every few seconds.
        if let Err(e) = kept
            && !self.copy_failed
            && self.message.is_none()
        {
            self.copy_failed = true;
            let mut message = Message::info(
                "Crash recovery is not working",
                "No copy of your unsaved work could be kept. Save often.",
            )
            .with_detail(e);
            message.kind = dialog::Kind::Warning;
            self.message = Some(message);
        }
    }

    /// If a crash left unsaved work of the open project, ask about it.
    pub(super) fn offer_recovery(&mut self) {
        let Some(project) = &self.project else {
            return;
        };
        let left = self.recovery.left_for(&project.file);
        if !left.is_empty() {
            self.recover_ask = Some(left);
        }
    }

    pub(super) fn recovery_dialog(&mut self, ctx: &egui::Context) {
        let Some(left) = &self.recover_ask else {
            return;
        };
        let answer = Dialog {
            id: "recover",
            kind: dialog::Kind::Question,
            title: "Unsaved work",
            buttons: &["Restore", "Discard", "Not now"],
            default: 0,
            cancel: Some(2),
        }
        .show(ctx, |ui| {
            dialog::paragraph(ui, "Dunbrec closed before this was saved:");
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    for l in left {
                        dialog::paragraph(ui, &format!("•  {}{}", l.snapshot.name, note(l)));
                    }
                });
            ui.add_space(6.0);
            dialog::paragraph(
                ui,
                "Restore opens it with the changes unsaved: no file is written until you \
                 save. Discard deletes these copies. Not now asks again when the project is \
                 next opened.",
            );
        });
        let Some(answer) = answer else { return };
        let Some(left) = self.recover_ask.take() else {
            return;
        };
        match answer {
            0 => self.restore(left),
            1 => {
                let failed: Vec<String> = left
                    .iter()
                    .filter_map(|l| recovery::discard(l).err())
                    .map(|e| e.to_string())
                    .collect();
                if !failed.is_empty() {
                    self.message = Some(Message::error(
                        "Could not delete the copies",
                        failed.join("\n"),
                    ));
                }
            }
            _ => {}
        }
    }

    /// Open what was left, with its changes unsaved.
    fn restore(&mut self, left: Vec<Left>) {
        let project = self.project.as_ref().map(|p| p.file.clone());
        let Some(project) = project else {
            return;
        };
        let mut failed = Vec::new();
        for l in left {
            // The copy takes the place of the file as opened from the disk.
            if let Some(index) = l
                .snapshot
                .path
                .as_deref()
                .and_then(|p| self.circuit_with_file(p))
            {
                if self.circuits[index].doc.is_dirty() {
                    continue;
                }
                self.close_circuit_at(index);
            }
            match OpenCircuit::recovered(&l.snapshot) {
                Ok(circuit) => {
                    self.add_circuit(circuit);
                    self.keep_copy(self.active, &project);
                    // The old copy goes only once there is a new one.
                    if self.recovery.has(self.active().id) {
                        // Left behind, it would only be offered again.
                        let _ = recovery::discard(&l);
                    }
                }
                Err(e) => failed.push(format!("{}: {e}", l.snapshot.name)),
            }
        }
        if !failed.is_empty() {
            self.message = Some(
                Message::error(
                    "Not everything could be restored",
                    "The copies that could not be opened have been kept.",
                )
                .with_detail(failed.join("\n")),
            );
        }
    }
}

/// What to say after the name of `left` in the list.
fn note(left: &Left) -> &'static str {
    let snapshot = &left.snapshot;
    match &snapshot.path {
        None => " (never saved)",
        Some(path) if project::stamp_of(path) != snapshot.file => " (its file has changed since)",
        Some(_) => "",
    }
}
