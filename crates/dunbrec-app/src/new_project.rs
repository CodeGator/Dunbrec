//! The message box that asks what a new project is called and where it goes.

use std::path::{Path, PathBuf};

use egui::{Color32, RichText, TextEdit, TextStyle};

use crate::dialog::{self, Dialog};
use crate::fence;
use crate::project::{EXTENSION, valid_name};

/// The box, while it is open.
pub(crate) struct NewProject {
    name: String,
    location: String,
    /// Put the project in a folder of its own, made inside the location.
    own_folder: bool,
    /// The circuit file the project is made around, if it is for one.
    circuit: Option<PathBuf>,
    /// The first frame: focus the name and select it.
    fresh: bool,
}

/// What the user settled on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    /// The project file to write; its folder may not exist yet.
    pub file: PathBuf,
    pub location: PathBuf,
    pub own_folder: bool,
    pub circuit: Option<PathBuf>,
}

impl NewProject {
    /// A new project, to go in `location`.
    pub(crate) fn new(location: &Path, own_folder: bool) -> Self {
        NewProject {
            name: "My project".into(),
            location: location.display().to_string(),
            own_folder,
            circuit: None,
            fresh: true,
        }
    }

    /// A project for the circuit file `circuit`, which stays where it is: to
    /// begin with, beside it, so that the project's folder holds it.
    pub(crate) fn around(circuit: &Path) -> Self {
        let folder = circuit.parent().unwrap_or(Path::new(""));
        let name = circuit
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned());
        let mut new = Self::new(folder, false);
        new.name = name.unwrap_or(new.name);
        new.circuit = Some(circuit.to_path_buf());
        new
    }

    /// What pressing Create would make, or why it cannot be made.
    pub(crate) fn choice(&self) -> Result<Choice, String> {
        let mut name = self.name.trim();
        // The extension may be typed; it is not part of the name.
        if let Some((stem, extension)) = name.rsplit_once('.')
            && extension.eq_ignore_ascii_case(EXTENSION)
        {
            name = stem;
        }
        if name.is_empty() {
            return Err("Give the project a name.".into());
        }
        if !valid_name(name) {
            return Err("That is not a name a file can have.".into());
        }
        let location = PathBuf::from(self.location.trim());
        if !location.is_absolute() {
            return Err("Choose the folder to put it in.".into());
        }
        if !location.is_dir() {
            return Err("That folder does not exist.".into());
        }
        let folder = if self.own_folder {
            location.join(name)
        } else {
            location.clone()
        };
        let file = folder.join(format!("{name}.{EXTENSION}"));
        if self.own_folder && folder.exists() {
            // An empty folder will do; nothing is mixed in with other files.
            let empty = std::fs::read_dir(&folder).is_ok_and(|mut all| all.next().is_none());
            if !empty {
                return Err(format!(
                    "There is already something called “{name}” there. Choose another name."
                ));
            }
        } else if file.exists() {
            return Err(
                "A project of that name is there already. Use Open project to open it.".into(),
            );
        }
        Ok(Choice {
            file,
            location,
            own_folder: self.own_folder,
            circuit: self.circuit.clone(),
        })
    }

    /// Draw the box. `None` while it is open; `Some(None)` when the user
    /// cancelled; `Some(Some(choice))` when they accepted one that can be made.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Option<Choice>> {
        let title = match &self.circuit {
            Some(_) => "New project for a circuit",
            None => "New project",
        };
        let answer = Dialog {
            id: "new_project",
            kind: dialog::Kind::Question,
            title,
            buttons: &["Create", "Cancel"],
            default: 0,
            cancel: Some(1),
        }
        .show(ctx, |ui| {
            dialog::paragraph(ui, "Name:");
            let r = ui.add(
                TextEdit::singleline(&mut self.name)
                    .font(TextStyle::Heading)
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut self.fresh) {
                crate::project_ui::select_all(ui, &r, &self.name);
            }
            ui.add_space(6.0);
            dialog::paragraph(ui, "Location:");
            // One row: Browse at the right, the folder taking what is left.
            let height = 32.0;
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), height),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if ui.button(RichText::new("Browse…").size(14.5)).clicked() {
                        let mut pick = rfd::FileDialog::new().set_title("Where to put the project");
                        if Path::new(&self.location).is_dir() {
                            pick = pick.set_directory(&self.location);
                        }
                        if let Some(folder) = pick.pick_folder() {
                            self.location = folder.display().to_string();
                        }
                    }
                    ui.add(
                        TextEdit::singleline(&mut self.location)
                            .font(TextStyle::Heading)
                            .desired_width(ui.available_width()),
                    );
                },
            );
            ui.add_space(6.0);
            ui.checkbox(
                &mut self.own_folder,
                RichText::new("Create a folder for the project").size(14.5),
            );
            ui.add_space(6.0);
            match self.choice() {
                Ok(choice) => {
                    let folder = choice.file.parent().unwrap_or(Path::new(""));
                    let verb = if choice.own_folder {
                        "Will create the folder"
                    } else {
                        "Will create the project in"
                    };
                    dialog::paragraph(ui, &format!("{verb}: {}", folder.display()));
                    if let Some(circuit) = &choice.circuit
                        && !holds(folder, circuit)
                    {
                        ui.colored_label(
                            Color32::from_rgb(220, 150, 30),
                            RichText::new(
                                "The circuit stays where it is, outside that folder, so its \
                                 program files could not be used.",
                            )
                            .size(14.5),
                        );
                    }
                }
                Err(why) => {
                    ui.colored_label(
                        Color32::from_rgb(225, 70, 70),
                        RichText::new(why).size(14.5),
                    );
                }
            }
        });
        match answer {
            // With nothing that can be made, the box stays and says why.
            Some(0) => self.choice().ok().map(Some),
            Some(_) => Some(None),
            None => None,
        }
    }
}

/// Whether a project in `folder` would have `circuit` inside it. The folder
/// may not exist yet.
fn holds(folder: &Path, circuit: &Path) -> bool {
    fence::inside(folder, circuit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dunbrec-new-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn asking(location: &Path, name: &str, own_folder: bool) -> NewProject {
        let mut new = NewProject::new(location, own_folder);
        new.name = name.into();
        new
    }

    #[test]
    fn a_project_gets_a_folder_of_its_own_or_goes_where_chosen() {
        let dir = scratch("where");
        let file = |own| asking(&dir, " Amp ", own).choice().unwrap().file;
        assert_eq!(file(true), dir.join("Amp").join("Amp.dbrproj"));
        assert_eq!(file(false), dir.join("Amp.dbrproj"));
        // Typing the extension changes nothing.
        let typed = asking(&dir, "Amp.DBRPROJ", true).choice().unwrap();
        assert_eq!(typed.file, file(true));
        // Nothing is made by asking.
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_is_mixed_in_with_files_already_there() {
        let dir = scratch("taken");
        std::fs::create_dir(dir.join("Empty")).unwrap();
        std::fs::create_dir(dir.join("Full")).unwrap();
        std::fs::write(dir.join("Full").join("notes.txt"), "").unwrap();
        std::fs::write(dir.join("File"), "").unwrap();
        std::fs::write(dir.join("Old.dbrproj"), "{}").unwrap();
        assert!(asking(&dir, "Empty", true).choice().is_ok());
        assert!(asking(&dir, "Full", true).choice().is_err());
        assert!(asking(&dir, "File", true).choice().is_err());
        // Without a folder of its own, only the same project is in the way.
        assert!(asking(&dir, "Old", false).choice().is_err());
        assert!(asking(&dir, "Full", false).choice().is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_name_and_a_folder_that_exists_are_needed() {
        let dir = scratch("needed");
        for name in ["", "  ", ".dbrproj", "a/b", "..", "con"] {
            assert!(asking(&dir, name, true).choice().is_err(), "{name:?}");
        }
        for place in [PathBuf::new(), "relative".into(), dir.join("missing")] {
            assert!(asking(&place, "Amp", true).choice().is_err(), "{place:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_project_for_a_circuit_starts_beside_it() {
        let dir = scratch("around");
        let circuit = dir.join("Blinker.dbr");
        std::fs::write(&circuit, "").unwrap();
        let mut new = NewProject::around(&circuit);
        let choice = new.choice().unwrap();
        assert_eq!(choice.file, dir.join("Blinker.dbrproj"));
        assert!(holds(&dir, &circuit));
        // In a folder of its own it would not hold the circuit.
        new.own_folder = true;
        let choice = new.choice().unwrap();
        assert!(!holds(choice.file.parent().unwrap(), &circuit));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
