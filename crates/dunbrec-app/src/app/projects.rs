//! The open project and what its panel asks for.

use super::*;

impl DunbrecApp {
    // ------------------------------------------------------ projects ---

    /// Make the project file `file` the open project and show its panel. No
    /// circuit is opened: the user picks one from the panel.
    pub(super) fn open_project(&mut self, file: &std::path::Path) {
        match Project::open(file) {
            Ok(p) => self.show_project(p),
            Err(e) => {
                self.settings.forget_project(file);
                self.message = Some(Message::error("Could not open the project", e));
            }
        }
    }

    /// If a project lists the circuit file that is waiting, open that project
    /// and the circuit in it.
    pub(super) fn open_waiting_in_its_project(&mut self) {
        let Some(circuit) = &self.waiting_circuit else {
            return;
        };
        // In full, as the project lists it: it may have been given relative.
        let Ok(circuit) = std::path::absolute(circuit) else {
            return;
        };
        let Some(project) = project::listing(&circuit) else {
            return;
        };
        self.waiting_circuit = None;
        self.show_project(project);
        self.request(Pending::OpenPath(circuit));
    }

    /// Close the project, and with it every open circuit (the user was asked
    /// about unsaved changes first): with no project open only the Projects
    /// screen is shown.
    pub(super) fn close_project(&mut self) {
        self.project = None;
        self.name_prompt = None;
        self.shared_ask = None;
        self.overwrite_ask = None;
        self.shared_edit = None;
        self.assign_ask = None;
        // Its copies stay, to be asked about another time.
        self.recover_ask = None;
        self.close_all_circuits();
    }

    pub(super) fn show_project(&mut self, project: Project) {
        if !project.refused.is_empty() {
            let mut message = Message::info(
                "Some entries of the project are not used",
                "A project may not list files on another computer or a device, folders \
                 outside its own, or anything holding its own folder. Nothing was changed.",
            )
            .with_detail(project.refused.join("\n"));
            message.kind = dialog::Kind::Warning;
            self.message = Some(message);
        }
        self.settings.remember_project(&project.file);
        self.project = Some(project);
        // A circuit given at start was opened before there was a project.
        if self.circuit_open {
            let root = self.project_root();
            for circuit in &mut self.circuits {
                circuit.set_root(root.clone());
            }
        }
        dock::open(&mut self.dock, Pane::Project);
        if let Some(at) = self.dock.find_tab(&Pane::Project) {
            let _ = self.dock.set_active_tab(at);
        }
        self.offer_recovery();
    }

    pub(super) fn pick_and_open_project(&mut self) {
        if let Some(file) = rfd::FileDialog::new()
            .set_title("Open project")
            .add_filter("Dunbrec project", &[project::EXTENSION])
            .pick_file()
        {
            self.switch_project(ProjectTarget::Open(file));
        }
    }

    /// Ask what a new project is called and where it goes.
    pub(super) fn new_project(&mut self) {
        self.new_project_box = Some(NewProject::new(
            &self.settings.new_project_location(),
            !self.settings.no_project_folder,
        ));
    }

    /// Make a circuit in the open project: ask for its name, then list it and
    /// open it.
    pub(super) fn new_circuit(&mut self) {
        if let Some(project) = &self.project {
            let dir = project.root.clone();
            self.run_project_command(project_ui::Command::AskCircuit(dir));
        }
    }

    /// Ask the same for a project around the circuit file `circuit`, which
    /// stays where it is and is listed by its path.
    pub(super) fn new_project_for(&mut self, circuit: &std::path::Path) {
        self.new_project_box = Some(NewProject::around(circuit));
    }

    /// Make the project the user settled on in the new-project box.
    pub(super) fn make_project(&mut self, choice: Choice) {
        let Some(circuit) = choice.circuit else {
            // Offer the same next time.
            self.settings.project_location = Some(choice.location);
            self.settings.no_project_folder = !choice.own_folder;
            self.switch_project(ProjectTarget::Create(choice.file));
            return;
        };
        match make_folder(&choice.file).and_then(|()| Project::create_for(&choice.file, &circuit)) {
            Ok(project) => {
                self.waiting_circuit = None;
                self.show_project(project);
                self.request(Pending::OpenPath(circuit));
            }
            Err(e) => self.message = Some(Message::error("Could not make the project", e)),
        }
    }

    /// What the user chose on the Projects screen.
    pub(super) fn run_screen_command(&mut self, command: crate::projects_screen::Command) {
        use crate::projects_screen::Command as S;
        match command {
            S::NewProject => self.new_project(),
            S::OpenProject => self.pick_and_open_project(),
            S::OpenRecent(file) => self.open_project(&file),
            S::Forget(file) => self.settings.forget_project(&file),
            S::ClearRecent => self.settings.clear_recent_projects(),
            S::Rename { from, to } => {
                let name = to
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match project::rename_file(&from, &name) {
                    Ok(new) => self.settings.rename_project(&from, &new),
                    Err(e) => self.message = Some(Message::error("Could not rename it", e)),
                }
            }
            S::ShowFolder(file) => {
                if let Err(e) = crate::projects_screen::show_in_folder(&file) {
                    self.message = Some(Message::error("Could not show the folder", e));
                }
            }
            S::ProjectForWaiting => {
                if let Some(circuit) = self.waiting_circuit.clone() {
                    self.new_project_for(&circuit);
                }
            }
            S::DismissWaiting => self.waiting_circuit = None,
            S::DismissUnsaved => self.close_all_circuits(),
        }
    }

    /// Go to another project. The circuits that are open go with the project
    /// that is open now; if any has unsaved changes the user is asked about
    /// them first.
    pub(super) fn switch_project(&mut self, to: ProjectTarget) {
        let target = match &to {
            ProjectTarget::Open(file) | ProjectTarget::Create(file) => file,
        };
        let leaving = self
            .project
            .as_ref()
            .is_some_and(|p| !project::path_eq(&p.file, target));
        if leaving {
            self.request(Pending::SwitchProject(to));
        } else {
            self.go_to_project(to);
        }
    }

    pub(super) fn go_to_project(&mut self, to: ProjectTarget) {
        match to {
            ProjectTarget::Open(file) => self.open_project(&file),
            ProjectTarget::Create(file) => {
                match make_folder(&file).and_then(|()| Project::create(&file)) {
                    // The first circuit is made and listed, but it is not opened:
                    // no circuit is shown until the user opens one.
                    Ok((project, _first)) => self.show_project(project),
                    Err(e) => {
                        self.message = Some(Message::error("Could not create the project", e));
                    }
                }
            }
        }
    }

    /// Carry out what the Project panel asked for.
    pub(super) fn run_project_command(&mut self, command: project_ui::Command) {
        use project_ui::Command as C;
        match command {
            C::NewProject => self.new_project(),
            C::OpenProject => self.pick_and_open_project(),
            C::OpenProjectPath(root) => self.switch_project(ProjectTarget::Open(root)),
            // The open circuit goes with the project, so ask first if it has
            // unsaved changes.
            C::CloseProject => self.request(Pending::CloseProject),
            C::OpenSchematic(path) => self.request(Pending::OpenPath(path)),
            C::OpenCircuitSource { circuit, name } => self.open_circuit_source(circuit, &name),
            C::OpenProgram(file) => self.open_program(&file),
            C::AskAssign(file) => self.ask_assign(file),
            C::CreateForChip {
                circuit,
                chip,
                name,
                what,
            } => self.create_for_chip(circuit, chip, &name, what),
            C::CreateCircuit { dir, name } => match project::new_schematic(&dir, &name) {
                Ok(path) => {
                    // What is made here belongs to the project.
                    if let Some(p) = &mut self.project
                        && let Err(e) = p.add_file(&path)
                    {
                        self.message = Some(Message::error("Could not update the project file", e));
                    }
                    self.request(Pending::OpenPath(path));
                }
                Err(e) => self.message = Some(Message::error("Could not create it", e)),
            },
            C::SaveNew { circuit, path } => {
                if let Some(index) = self.index_of(circuit) {
                    self.save_to(index, path);
                }
            }
            C::AddExisting => self.add_existing_files(),
            C::AddExample => self.choose_example(),
            C::ShowInFolder(path) => {
                if let Err(e) = crate::projects_screen::show_in_folder(&path) {
                    self.message = Some(Message::error("Could not show the folder", e));
                }
            }
            C::RemoveFromProject(path) => self.ask_remove(path),
            C::Rename { from, to } => self.rename_in_project(&from, &to),
            C::AskCircuit(dir) => {
                self.name_prompt = Some(project_ui::NamePrompt::circuit(&dir));
            }
            C::AskRename(path) => self.name_prompt = Some(project_ui::NamePrompt::rename(&path)),
            C::AskDelete(path) => {
                let discard_first = self
                    .circuits_in(&path)
                    .iter()
                    .any(|&i| self.circuits[i].doc.is_dirty());
                self.confirm_delete = Some(DeleteAsk {
                    path,
                    discard_first,
                    remove_only: false,
                });
            }
            C::Refresh => self.refresh_project(),
            C::MoveSourcesToFiles => self.move_sources_to_files(),
            C::ForgetProject(path) => self.settings.forget_project(&path),
            C::ClearRecentProjects => self.settings.clear_recent_projects(),
        }
    }

    /// Ask the user to save a circuit that has no file, which is not in the
    /// project until it has one: when it is first opened, and when it is given
    /// a source file. The circuit in front is asked about first.
    pub(super) fn offer_to_save(&mut self) {
        if self.project.is_none() || self.asking() || self.settings_dialog.open {
            return;
        }
        let found = std::iter::once(self.active)
            .chain(0..self.open_ids().len())
            .filter(|_| self.circuit_open)
            .find_map(|i| Some((i, self.circuits[i].unasked()?)));
        let Some((index, new)) = found else {
            return;
        };
        self.switch_to(index);
        let root = self.project_root();
        let circuit = &mut self.circuits[index];
        circuit.mark_asked();
        self.name_prompt = Some(project_ui::NamePrompt::save_new(
            &root,
            circuit.id,
            &circuit.name(),
            new,
        ));
    }

    /// The user would not save a circuit that has no file, so it is closed
    /// and nothing joins the project. Work that was here before the question,
    /// restored or left over from a save that failed, is not thrown away
    /// without asking.
    pub(super) fn cancel_new(&mut self, circuit: u32, again: bool) {
        let Some(index) = self.index_of(circuit) else {
            return;
        };
        if again || self.circuits[index].restored {
            self.request(Pending::CloseCircuit(circuit));
        } else {
            self.close_circuit_at(index);
        }
    }

    /// Pick files that exist and list them in the project.
    pub(super) fn add_existing_files(&mut self) {
        let Some(project) = self.project.as_mut() else {
            return;
        };
        let Some(paths) = rfd::FileDialog::new()
            .set_title("Add files to the project")
            .set_directory(&project.root)
            .pick_files()
        else {
            return;
        };
        if let Err(e) = project.add_files(&paths) {
            self.message = Some(Message::error("Could not update the project file", e));
        }
    }

    /// Make a new source file beside `circuit` and have its chip run it.
    pub(super) fn create_for_chip(
        &mut self,
        circuit: PathBuf,
        chip: dunbrec_core::ComponentId,
        name: &str,
        what: project_ui::Create,
    ) {
        let kind = match what {
            project_ui::Create::Sketch => project::NewSource::Sketch,
            _ => project::NewSource::Assembly,
        };
        let dir = circuit.parent().unwrap_or(std::path::Path::new(""));
        match project::new_source(&self.project_root(), dir, name, kind) {
            Ok(file) => {
                self.list_in_project(&circuit, std::slice::from_ref(&file));
                self.assign(&file, circuit, chip);
            }
            Err(e) => self.message = Some(Message::error("Could not create it", e)),
        }
    }

    /// What every circuit runs: those of the project, and any open one that is
    /// not in it.
    pub(super) fn all_code(&self) -> Vec<CircuitCode> {
        let mut code = self.project_code();
        for circuit in self.circuits.iter().take(self.open_ids().len()) {
            if let Some(open) = circuit.code()
                && !code
                    .iter()
                    .any(|c| project::path_eq(&c.circuit, &open.circuit))
            {
                code.push(open);
            }
        }
        code
    }

    /// The chips outside `going` that would be left without their program if
    /// the files `gone` went.
    pub(super) fn left_without(
        code: &[CircuitCode],
        gone: &[PathBuf],
        going: &std::path::Path,
    ) -> Vec<String> {
        let going = project::normalize(going);
        let lost = |path: &std::path::Path| {
            gone.iter()
                .any(|g| project::starts_with_ci(path, &project::normalize(g)))
        };
        code.iter()
            .filter(|c| !project::starts_with_ci(&c.circuit, &going))
            .flat_map(|c| {
                c.uses
                    .iter()
                    .filter(|u| lost(&u.path))
                    .map(|u| format!("{} in {} uses {}.", u.chips.join(", "), c.name(), u.name))
            })
            .collect()
    }

    /// Take a file, circuit or folder out of the project, asking first if a
    /// chip would be left without its program.
    pub(super) fn ask_remove(&mut self, path: PathBuf) {
        let code = self.all_code();
        if Self::left_without(&code, std::slice::from_ref(&path), &path).is_empty() {
            self.remove_from_project(&path);
        } else {
            self.confirm_delete = Some(DeleteAsk {
                path,
                discard_first: false,
                remove_only: true,
            });
        }
    }

    /// Take `path` out of the project, and with a circuit the source files
    /// only it uses. Nothing is deleted from the disk.
    pub(super) fn remove_from_project(&mut self, path: &std::path::Path) {
        let removal = project::removal(&self.all_code(), path);
        self.forget_in_circuits(path);
        let Some(project) = self.project.as_mut() else {
            return;
        };
        let gone: Vec<&std::path::Path> = std::iter::once(path)
            .chain(removal.extra.iter().map(PathBuf::as_path))
            .collect();
        if let Err(e) = project.remove_all(&gone) {
            self.message = Some(Message::error("Could not update the project file", e));
        }
        self.refresh_project();
    }

    /// Open the circuit in `circuit` and show the tab of its source `name`.
    pub(super) fn open_circuit_source(&mut self, circuit: PathBuf, name: &str) {
        self.request(Pending::OpenPath(circuit.clone()));
        if let Some(index) = self.circuit_with_file(&circuit) {
            self.switch_to(index);
            self.active_mut().show_source(name);
        }
    }

    pub(super) fn rename_in_project(&mut self, from: &std::path::Path, to: &std::path::Path) {
        let open: Vec<PathBuf> = (0..self.open_ids().len())
            .filter_map(|i| self.circuits[i].doc.path().map(|p| p.to_path_buf()))
            .collect();
        // A program open by itself cannot hold unsaved text under a name that
        // is no program's: it would never be written.
        let unsaved = self
            .circuits_in(from)
            .into_iter()
            .find(|&i| self.circuits[i].is_program() && self.circuits[i].doc.is_dirty());
        if let Some(index) = unsaved
            && from.is_file()
            && !project::is_file_source(&to.to_string_lossy())
        {
            let name = self.circuits[index].name();
            self.message = Some(Message::info(
                "Save it first",
                format!("“{name}” has unsaved changes. Save it, then rename it."),
            ));
            return;
        }
        let Some(project) = self.project.as_mut() else {
            return;
        };
        let unread = match project::rename(project, from, to, &open) {
            Ok(renamed) => renamed.unread,
            Err(e) => {
                self.message = Some(Message::error("Could not rename it", e));
                return;
            }
        };
        if !unread.is_empty() {
            let list: Vec<String> = unread.iter().map(|p| p.display().to_string()).collect();
            let mut message = Message::info(
                "Renamed, but not everywhere",
                "These circuits could not be read, so any that used the old name still ask \
                 for it.",
            )
            .with_detail(list.join("\n"));
            message.kind = dialog::Kind::Warning;
            self.message = Some(message);
        }
        // The open circuits follow in memory: their own files may have moved,
        // and their references to the renamed file change.
        let mut no_longer_programs = Vec::new();
        for index in 0..self.open_ids().len() {
            let Some(old) = self.circuits[index].doc.path().map(|p| p.to_path_buf()) else {
                continue;
            };
            let none = std::path::Path::new("");
            let old_dir = old.parent().unwrap_or(none).to_path_buf();
            let new = match project::strip_prefix_ci(&old, from) {
                Some(rest) if rest.as_os_str().is_empty() => to.to_path_buf(),
                Some(rest) => to.join(rest),
                None => old.clone(),
            };
            let new_dir = new.parent().unwrap_or(none).to_path_buf();
            if self.circuits[index].is_program() {
                if new == old {
                    continue;
                }
                if project::is_file_source(&new.to_string_lossy()) {
                    self.circuits[index].program_moved(&new);
                } else {
                    no_longer_programs.push(self.circuits[index].id);
                }
                continue;
            }
            let doc = &mut self.circuits[index].doc;
            let mut probe = doc.schematic().clone();
            if project::rewrite_refs(&mut probe, &old_dir, &new_dir, from, to) > 0 {
                doc.edit(|s| {
                    project::rewrite_refs(s, &old_dir, &new_dir, from, to);
                });
            }
            if new != old {
                doc.set_path(new.clone());
                self.settings.forget(&old);
                self.settings.remember(&new);
            }
        }
        for circuit in &mut self.circuits {
            circuit.files_moved(from, to);
        }
        for id in no_longer_programs {
            if let Some(index) = self.index_of(id) {
                self.close_circuit_at(index);
            }
        }
        self.refresh_project();
    }

    /// The open circuits whose file is `path` or inside the folder `path`.
    pub(super) fn circuits_in(&self, path: &std::path::Path) -> Vec<usize> {
        let folder = project::normalize(path);
        (0..self.open_ids().len())
            .filter(|&i| {
                self.circuits[i]
                    .doc
                    .path()
                    .is_some_and(|p| project::starts_with_ci(p, &folder))
            })
            .collect()
    }

    /// The questions before a file or folder is deleted from the disk: first,
    /// if open circuits in it have unsaved changes, whether to lose those;
    /// then whether to delete.
    pub(super) fn confirm_delete_dialog(&mut self, ctx: &egui::Context, ask: DeleteAsk) {
        let circuit = ask
            .path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dbr"));
        let name = if circuit {
            ask.path.file_stem()
        } else {
            ask.path.file_name()
        }
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
        if ask.discard_first {
            let names: Vec<String> = self
                .circuits_in(&ask.path)
                .into_iter()
                .filter(|&i| self.circuits[i].doc.is_dirty())
                .map(|i| self.circuits[i].name())
                .collect();
            let answer = match names.as_slice() {
                [] => Some(Unsaved::Discard),
                [name] => dialog::unsaved_changes(ctx, name, false),
                many => dialog::unsaved_list(ctx, many, false),
            };
            match answer {
                Some(Unsaved::Discard) => {
                    self.confirm_delete = Some(DeleteAsk {
                        discard_first: false,
                        ..ask
                    });
                }
                Some(_) => self.confirm_delete = None,
                None => {}
            }
            return;
        }
        let code = self.all_code();
        let removal = project::removal(&code, &ask.path);
        let root = self.project.as_ref().map(|p| p.root.clone());
        let short = |path: &std::path::Path| match &root {
            Some(root) => project::relative_to(root, path),
            None => path.display().to_string(),
        };
        // The source files that go with a circuit, and those that stay.
        let (mut going, mut kept) = (Vec::new(), Vec::new());
        let mut gone = vec![ask.path.clone()];
        if !ask.remove_only {
            gone.extend(removal.extra.iter().cloned());
            going = removal
                .extra
                .iter()
                .filter(|p| p.exists())
                .map(|p| short(p))
                .collect();
            kept = removal
                .kept
                .iter()
                .map(|(p, others)| format!("{}  ({})", short(p), others.join(", ")))
                .collect();
        }
        let users = Self::left_without(&code, &gone, &ask.path);
        let folder = ask.path.is_dir();
        let what = if ask.remove_only {
            format!("Remove “{name}” from the project?")
        } else if folder {
            format!("Delete the folder “{name}” and everything in it?")
        } else if circuit && !going.is_empty() {
            format!("Delete the circuit “{name}” and its source files?")
        } else if circuit {
            format!("Delete the circuit “{name}”?")
        } else {
            format!("Delete “{name}”?")
        };
        let fate = if ask.remove_only {
            "Nothing is deleted from the disk."
        } else if folder || !going.is_empty() {
            "They go to the Recycle Bin, so you can get them back."
        } else {
            "It goes to the Recycle Bin, so you can get it back."
        };
        let buttons: &[&str] = if ask.remove_only {
            &["Remove", "Cancel"]
        } else {
            &["Delete", "Cancel"]
        };
        // Cancel is the highlighted button: Enter must not delete anything.
        let answer = Dialog {
            id: "confirm_delete",
            kind: dialog::Kind::Warning,
            title: if ask.remove_only {
                "Remove from project"
            } else {
                "Delete"
            },
            buttons,
            default: 1,
            cancel: Some(1),
        }
        .show(ctx, |ui| {
            dialog::paragraph(ui, &what);
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    for file in &going {
                        dialog::paragraph(ui, &format!("•  {file}"));
                    }
                    if !kept.is_empty() {
                        ui.add_space(6.0);
                        dialog::paragraph(ui, "Kept, because another circuit also uses it:");
                        for file in &kept {
                            dialog::paragraph(ui, &format!("•  {file}"));
                        }
                    }
                    for user in &users {
                        ui.add_space(4.0);
                        dialog::paragraph(ui, user);
                    }
                });
            if !users.is_empty() {
                ui.add_space(4.0);
                dialog::paragraph(ui, "A chip that uses it is left with no program.");
            }
            ui.add_space(4.0);
            dialog::paragraph(ui, fate);
        });
        match answer {
            Some(0) => {
                self.confirm_delete = None;
                if ask.remove_only {
                    self.remove_from_project(&ask.path);
                } else {
                    self.delete_in_project(&ask.path);
                }
            }
            Some(_) => self.confirm_delete = None,
            None => {}
        }
    }

    /// Delete `path` (to the Recycle Bin), and with a circuit the source
    /// files only it uses.
    pub(super) fn delete_in_project(&mut self, path: &std::path::Path) {
        // Worked out while the circuits can still be read.
        let removal = project::removal(&self.all_code(), path);
        let Some(project) = self.project.as_mut() else {
            return;
        };
        if let Err(e) = project::delete(project, path) {
            self.message = Some(Message::error("Could not delete it", e));
            return;
        }
        // A circuit that was deleted cannot be edited or simulated: it is
        // closed.
        let doomed: Vec<u32> = self
            .circuits_in(path)
            .into_iter()
            .map(|i| self.circuits[i].id)
            .collect();
        for id in doomed {
            if let Some(index) = self.index_of(id) {
                self.close_circuit_at(index);
            }
        }
        self.forget_in_circuits(path);
        for file in &removal.extra {
            let Some(project) = self.project.as_mut() else {
                break;
            };
            match project::delete(project, file) {
                Ok(()) => self.forget_in_circuits(file),
                Err(e) => self.message = Some(Message::error("Could not delete it", e)),
            }
        }
        self.refresh_project();
    }

    /// Take the deleted source file (or folder of them) `gone` away from the
    /// circuits: in an open one as an edit, to be saved or undone, and in the
    /// others in their files, so that none is left asking for it.
    pub(super) fn forget_in_circuits(&mut self, gone: &std::path::Path) {
        let going = self.circuits_in(gone);
        for index in (0..self.open_ids().len()).filter(|i| !going.contains(i)) {
            let Some(dir) = self.circuits[index].firmware_dir() else {
                continue;
            };
            let doc = &mut self.circuits[index].doc;
            let mut changed = doc.schematic().clone();
            let chips = project::forget_sources(&mut changed, &dir, gone);
            if chips > 0 {
                doc.edit(|s| *s = changed);
            } else if changed.sources.len() != doc.schematic().sources.len() {
                // Only a tab to close: nothing of the circuit changes.
                *doc.schematic_mut() = changed;
            }
        }
        let closed: Vec<PathBuf> = self
            .project_code()
            .into_iter()
            .filter(|c| self.circuit_with_file(&c.circuit).is_none())
            .filter(|c| !project::starts_with_ci(&c.circuit, &project::normalize(gone)))
            .filter(|c| {
                c.uses
                    .iter()
                    .any(|u| project::starts_with_ci(&u.path, &project::normalize(gone)))
            })
            .map(|c| c.circuit)
            .collect();
        for path in closed {
            let dir = path.parent().unwrap_or(std::path::Path::new(""));
            let result = dunbrec_io::dbr::load(&path).and_then(|mut s| {
                project::forget_sources(&mut s, dir, gone);
                dunbrec_io::dbr::save(&s, &path)
            });
            if let Err(e) = result {
                self.message = Some(Message::file_error(
                    "Could not change the circuit",
                    &path,
                    e,
                ));
            }
        }
    }

    /// Rescan the project folder, and take up edits made elsewhere to the
    /// open circuits' source files, except to those also changed here, which
    /// are asked about on saving.
    pub(super) fn refresh_project(&mut self) {
        if let Some(p) = &mut self.project
            && let Err(e) = p.reload()
        {
            // Keep what is open; say why it could not be read again.
            p.refresh();
            self.message = Some(Message::error("Could not read the project file", e));
        }
        for (index, circuit) in self.circuits.iter_mut().enumerate() {
            if circuit.take_outside_changes() && index == self.active {
                // The debugger lists the new text.
                self.debug_loaded = None;
            }
        }
    }

    /// Move the sources an older version kept inside the schematic out into
    /// files beside it.
    pub(super) fn move_sources_to_files(&mut self) {
        let Some(dir) = self.firmware_dir() else {
            self.message = Some(Message::info(
                "Save the schematic first",
                "The source files are written beside the schematic, so it needs a place on \
                 the disk first. Save it (Ctrl+S) and try again.",
            ));
            return;
        };
        let mut copy = self.active().doc.schematic().clone();
        match project::extract_embedded(&mut copy, &self.project_root(), &dir) {
            Ok(moved) if moved.is_empty() => {}
            Ok(moved) => {
                self.active_mut().doc.edit(|s| *s = copy);
                let mut unlisted = None;
                if let Some(p) = &mut self.project
                    && self.circuits[self.active]
                        .doc
                        .path()
                        .is_some_and(|d| p.contains(d))
                {
                    let files: Vec<PathBuf> = moved.iter().map(|(_, f)| dir.join(f)).collect();
                    unlisted = p.add_files(&files).err();
                }
                let list: Vec<String> = moved
                    .iter()
                    .map(|(old, file)| format!("• {old} → {file}"))
                    .collect();
                self.message = Some(
                    Message::info(
                        "Sources moved to files",
                        "Each source is now a file beside the schematic. Save the schematic \
                         to keep the new firmware names.",
                    )
                    .with_detail(list.join("\n")),
                );
                if let Some(e) = unlisted {
                    self.message = Some(Message::error("Could not update the project file", e));
                }
                self.refresh_project();
            }
            Err(e) => {
                self.message = Some(Message::error("Could not move the sources", e));
            }
        }
    }
}

/// Make the folder the new project file `file` goes in, if it is not there.
fn make_folder(file: &std::path::Path) -> Result<(), project::ProjectError> {
    file.parent().map_or(Ok(()), project::make_folders)
}
