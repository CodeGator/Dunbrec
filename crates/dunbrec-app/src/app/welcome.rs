//! The welcome tour: starting it, the example it opens, and putting
//! everything back when it ends. (The cards are drawn by `crate::tour`.)
//!
//! The example is a real project in a folder of its own in the temporary
//! files, so that the window looks as it does in use. It is not remembered in
//! the list of recent projects and is deleted when the tour ends.

use super::*;
use crate::tour::{Move, Tour};

/// The example the tour opens, and the name of its project.
const EXAMPLE: &str = "555 LED blinker";
const PROJECT: &str = "Welcome tour";

impl DunbrecApp {
    /// At start: show the tour to someone who has not seen it. Anyone who
    /// had made projects before there was a tour has found their way around.
    pub(super) fn start_tour_if_new(&mut self, nothing_asked: bool) {
        let seen = match self.settings.tour_seen {
            Some(seen) => seen,
            None => !self.settings.recent_projects.is_empty(),
        };
        if seen {
            self.settings.tour_seen = Some(true);
        } else if nothing_asked && self.recover_ask.is_none() {
            // Seen from now on, even if the program is closed half way.
            self.settings.tour_seen = Some(true);
            self.begin_tour();
        }
    }

    /// Start the tour, on the Projects screen. (A project that is open has
    /// been closed by now.)
    pub(super) fn begin_tour(&mut self) {
        self.tour = Some(Tour::default());
    }

    /// Draw the tour, if there is one, and do what it was asked.
    pub(super) fn show_tour(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.settings_dialog.start_tour) {
            self.request(Pending::Tour);
        }
        let Some(tour) = &self.tour else { return };
        let asked = tour.show(ctx);
        let (step, last) = (tour.step, tour.last());
        match asked {
            Move::Stay => {}
            Move::Back => self.go_to_tour_step(step.saturating_sub(1)),
            Move::Next if last => self.end_tour(),
            Move::Next => self.go_to_tour_step(step + 1),
            Move::Finish => self.end_tour(),
        }
        // The next card is drawn at once, not a frame late.
        if asked != Move::Stay {
            ctx.request_repaint();
        }
    }

    /// Show card `k`, with the screen it needs: the example project is made
    /// for the cards that point into it and put away for the others.
    fn go_to_tour_step(&mut self, k: usize) {
        let Some(tour) = &mut self.tour else { return };
        tour.step = k;
        let has_example = tour.scratch.is_some();
        if crate::tour::STEPS[k].in_project && !has_example {
            if let Err(e) = self.open_tour_example() {
                self.end_tour();
                self.message = Some(Message::error("The tour could not start", e));
            }
        } else if !crate::tour::STEPS[k].in_project && has_example {
            // Back to the Projects screen. Nothing in the example was changed.
            self.close_project();
            self.remove_tour_example();
        }
        // The Project panel and the palette share a tab strip: the one the
        // card is about is the one in front.
        match crate::tour::STEPS[k].spot {
            Some(crate::tour::Spot::Project) => dock::bring_to_front(&mut self.dock, Pane::Project),
            Some(crate::tour::Spot::Palette) => dock::bring_to_front(&mut self.dock, Pane::Palette),
            _ => {}
        }
    }

    /// Make the example project and open its circuit.
    fn open_tour_example(&mut self) -> Result<(), String> {
        // A folder of its own each time, whichever tours came before.
        static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("dunbrec-tour-{}-{n}", std::process::id()));
        // A leftover of this very folder (the process number came round).
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let made = (|| {
            let all = examples();
            let example = all.iter().find(|e| e.name == EXAMPLE).unwrap_or(&all[0]);
            let (project, circuit) =
                Project::create(&dir.join(PROJECT)).map_err(|e| e.to_string())?;
            dunbrec_io::dbr::save(&(example.build)(), &circuit).map_err(|e| e.to_string())?;
            Ok::<_, String>((project, circuit))
        })();
        let (project, circuit) = match made {
            Ok(made) => made,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(e);
            }
        };
        if let Some(tour) = &mut self.tour {
            tour.project_file = Some(project.file.clone());
            tour.scratch = Some(dir);
        }
        self.show_project(project);
        self.request(Pending::OpenPath(circuit));
        Ok(())
    }

    /// The tour is over: the example is closed and deleted, and the Projects
    /// screen is back, as when the tour began.
    fn end_tour(&mut self) {
        if self.tour.as_ref().is_some_and(|t| t.scratch.is_some()) {
            // Nothing in it was changed, so there is nothing to ask about.
            self.close_project();
        }
        self.remove_tour_example();
        self.tour = None;
    }

    /// The project file of the example, while the tour has one.
    pub(super) fn tour_project_file(&self) -> Option<PathBuf> {
        self.tour.as_ref()?.project_file.clone()
    }

    /// Delete the example, and forget it was a project.
    pub(super) fn remove_tour_example(&mut self) {
        let Some(tour) = &mut self.tour else { return };
        if let Some(file) = tour.project_file.take() {
            self.settings.forget_project(&file);
        }
        if let Some(dir) = tour.scratch.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
