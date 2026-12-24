//! Projects: a file that lists a design's schematics and firmware source
//! files, so they are kept together.
//!
//! A project is a small file (`My amp.dbrproj`) that the user makes wherever
//! they like. It holds the list of the files that belong to the project,
//! as paths relative to the project file's own folder. Anything else in that
//! folder is simply not part of the project and is never shown. The files
//! themselves are ordinary files (`.dbr` schematics, `.asm` and `.ino`
//! sources), so other editors, version control and `arduino-cli` see them as
//! they are.
//!
//! A firmware source is known to a schematic by its path relative to the
//! schematic's own folder, with `/` separators (`main.asm`, `fw/blink.ino`).
//! A microcontroller's firmware field holds that path, and while the schematic
//! is open the file's text sits in [`Schematic::sources`] under the same
//! name, where the editor, the debugger and the simulator find it. The
//! `.dbr` file does not store those texts (see [`for_saving`]); saving writes
//! them to their files ([`write_sources`]). Sources kept inside a schematic
//! by older versions (`source:<name>`) still work, and [`extract_embedded`]
//! moves them out into files.

use dunbrec_core::files::{MOST_SOURCE, read_text};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use dunbrec_core::{
    ComponentId, ComponentKind, SOURCE_PREFIX, Schematic, SourceFile, SourceLanguage,
    source_language_of,
};
use dunbrec_io::dbr::DbrError;
use serde::{Deserialize, Serialize};

use crate::fence;

/// Extension of a project file.
pub(crate) const EXTENSION: &str = "dbrproj";

/// What an entry of the project is, for the icon and for what a
/// double-click does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryKind {
    Folder,
    /// A `.dbr` schematic.
    Schematic,
    /// A firmware source file the simulator builds.
    Source(SourceLanguage),
    /// A header or other source text (not firmware by itself).
    Header,
    /// A compiled image.
    Hex,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub kind: EntryKind,
    /// The folder's contents (empty for files).
    pub children: Vec<Entry>,
    /// The project lists it, but it is not on the disk.
    pub missing: bool,
}

/// What an entry named `name` is, going by its extension.
pub(crate) fn kind_of(name: &str) -> EntryKind {
    if let Some(language) = source_language_of(name) {
        return EntryKind::Source(language);
    }
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "dbr" => EntryKind::Schematic,
        "h" | "hpp" | "c" | "inc" => EntryKind::Header,
        "hex" => EntryKind::Hex,
        _ => EntryKind::Other,
    }
}

/// Every schematic under `entries`, depth first.
pub(crate) fn schematics(entries: &[Entry]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in entries {
        match e.kind {
            EntryKind::Schematic => out.push(e.path.clone()),
            EntryKind::Folder => out.extend(schematics(&e.children)),
            _ => {}
        }
    }
    out
}

/// Why something could not be done with a project or its files. Each message
/// is what the user is shown.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ProjectError {
    #[error("cannot read {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("cannot create {}: {source}", path.display())]
    CreateFolder { path: PathBuf, source: io::Error },
    #[error("cannot rename {}: {source}", path.display())]
    Rename { path: PathBuf, source: io::Error },
    /// A file or folder that was to be deleted is still there.
    #[error("cannot move {} to the Recycle Bin: {source}", path.display())]
    Delete {
        path: PathBuf,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("{} is not a Dunbrec project file ({source})", short_name(path))]
    NotAProject {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("{} was made by a newer Dunbrec; update the program to open it", .0.display())]
    Newer(PathBuf),
    #[error("cannot write the project file: {0}")]
    Serialise(serde_json::Error),
    #[error("“{0}” cannot be used as a file name")]
    BadName(String),
    /// Something is at the path already.
    #[error("{} already exists", short_name(.0))]
    Exists(PathBuf),
    /// A new project was given the name of a file that is there.
    #[error("{} already exists. Use Open project to open it.", short_name(.0))]
    ProjectExists(PathBuf),
    #[error("{} does not exist", .0.display())]
    Missing(PathBuf),
    /// A file that was there a moment ago is not.
    #[error("{} no longer exists", .0.display())]
    Gone(PathBuf),
    #[error(
        "{} cannot be part of the project: it is on another computer or a device, \
         or it holds the project’s own folder.",
        .0.display()
    )]
    NotAllowed(PathBuf),
    #[error("{0} is not a source file")]
    NotASource(String),
    /// A source file that may not be read or written.
    #[error(transparent)]
    Outside(#[from] fence::OutsideProject),
    #[error(
        "{} is outside the project folder, so Dunbrec will not delete it. Use Remove \
         from project.",
        .0.display()
    )]
    WillNotDelete(PathBuf),
    #[error(transparent)]
    Circuit(#[from] DbrError),
}

/// The file's own name, or all of `path` if it has none.
fn short_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// What the project file holds.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
struct ProjectData {
    version: u32,
    /// The project's files, relative to the project file's folder (`/`).
    files: Vec<String>,
    /// Folders to show even with nothing in them (relative, `/`).
    folders: Vec<String>,
}

const FORMAT_VERSION: u32 = 1;

/// When a file was last written, and its size: while both are the same, it
/// is taken to hold what it held.
type Stamp = (SystemTime, u64);

pub(crate) fn stamp_of(path: &Path) -> Option<(SystemTime, u64)> {
    let about = std::fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

/// The circuits read from the disk, so that one that has not changed is not
/// read and parsed again. `None` for one that could not be read.
type Circuits = BTreeMap<PathBuf, (Stamp, Option<Schematic>)>;

/// An open project: its file, and the tree of what it lists.
#[derive(Debug, Clone)]
pub(crate) struct Project {
    /// The project file.
    pub file: PathBuf,
    /// The folder the project file is in; listed paths are relative to it.
    pub root: PathBuf,
    data: ProjectData,
    pub entries: Vec<Entry>,
    /// What each listed circuit's microcontrollers run, as its file on the
    /// disk says (read again by [`refresh`](Self::refresh)).
    pub code: Vec<CircuitCode>,
    /// Entries of the project file that are not used: other computers and
    /// devices, folders outside the project's own, and anything holding it.
    pub refused: Vec<String>,
    /// The listed circuits, as last read.
    read: Circuits,
}

/// The project that lists the circuit file `circuit`, looked for in the
/// circuit's folder and then in each folder above it, the nearest first. One
/// folder's projects are tried in order of their names; a project file that
/// cannot be read is passed over.
pub(crate) fn listing(circuit: &Path) -> Option<Project> {
    let circuit = normalize(&std::path::absolute(circuit).ok()?);
    circuit.ancestors().skip(1).find_map(|dir| {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .ok()?
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
            })
            .collect();
        files.sort();
        files
            .iter()
            .filter_map(|file| Project::open(file).ok())
            .find(|project| project.contains(&circuit))
    })
}

/// True if `path` is `base` or inside it, by reading the paths.
fn under(path: &Path, base: &Path) -> bool {
    starts_with_ci(path, base)
}

impl Project {
    fn from_data(file: &Path, data: ProjectData) -> Self {
        let mut p = Self {
            file: file.to_path_buf(),
            // Written in full, so that what is inside it can be told.
            root: std::path::absolute(file)
                .unwrap_or_else(|_| file.to_path_buf())
                .parent()
                .unwrap_or(Path::new(""))
                .to_path_buf(),
            data,
            entries: Vec::new(),
            code: Vec::new(),
            refused: Vec::new(),
            read: Circuits::new(),
        };
        p.tidy();
        p.refresh();
        p
    }

    /// Write every listed path in its simplest relative form, so one that
    /// wanders out of the folder and back in (`../../x/Folder/a.txt`) goes
    /// back to `Folder/a.txt`, and repeats are dropped.
    fn tidy(&mut self) {
        let root = self.root.clone();
        let simple = |listed: &String| relative_to(&root, &root.join(listed));
        let mut seen = BTreeSet::new();
        self.data.files = self
            .data
            .files
            .iter()
            .map(simple)
            .filter(|f| seen.insert(f.to_lowercase()))
            .collect();
        let mut seen = BTreeSet::new();
        self.data.folders = self
            .data
            .folders
            .iter()
            .map(simple)
            .filter(|f| seen.insert(f.to_lowercase()))
            .collect();
    }

    /// Read a project file.
    pub(crate) fn open(file: &Path) -> Result<Self, ProjectError> {
        let text = read_text(file, MOST_SOURCE).map_err(|source| ProjectError::Read {
            path: file.to_path_buf(),
            source,
        })?;
        let data: ProjectData =
            serde_json::from_str(&text).map_err(|source| ProjectError::NotAProject {
                path: file.to_path_buf(),
                source,
            })?;
        if data.version > FORMAT_VERSION {
            return Err(ProjectError::Newer(file.to_path_buf()));
        }
        Ok(Self::from_data(file, data))
    }

    /// The project file a name stands for: the project extension is added if
    /// missing, the name must be usable, and nothing may be there already.
    fn new_file_path(file: &Path) -> Result<PathBuf, ProjectError> {
        let mut file = file.to_path_buf();
        if file
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case(EXTENSION))
        {
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned());
            if let Some(name) = name {
                file.set_file_name(with_extension(&name, EXTENSION));
            }
        }
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !valid_name(&name) {
            return Err(ProjectError::BadName(name));
        }
        if file.exists() {
            return Err(ProjectError::ProjectExists(file));
        }
        Ok(file)
    }

    /// Make a new project: write the project file `file` (the extension is
    /// added if missing) and a first, empty circuit beside it, `Circuit 1` or
    /// the next name nothing there has. Returns the project and the circuit.
    pub(crate) fn create(file: &Path) -> Result<(Self, PathBuf), ProjectError> {
        let file = Self::new_file_path(file)?;
        let dir = file.parent().unwrap_or(Path::new("")).to_path_buf();
        let circuit = free_circuit_in(&dir);
        dunbrec_io::dbr::save(&Schematic::new(), &circuit)?;
        let mut project = Self::from_data(
            &file,
            ProjectData {
                version: FORMAT_VERSION,
                ..ProjectData::default()
            },
        );
        project.add_file(&circuit)?;
        Ok((project, circuit))
    }

    /// Make a new project around a circuit file that exists already: the
    /// project file `file` is written and lists `circuit` where it is. The
    /// circuit file is not moved or copied, and no new circuit is made.
    pub(crate) fn create_for(file: &Path, circuit: &Path) -> Result<Self, ProjectError> {
        if !circuit.is_file() {
            return Err(ProjectError::Missing(circuit.to_path_buf()));
        }
        let file = Self::new_file_path(file)?;
        let mut project = Self::from_data(
            &file,
            ProjectData {
                version: FORMAT_VERSION,
                ..ProjectData::default()
            },
        );
        project.add_file(circuit)?;
        project.save()?;
        Ok(project)
    }

    /// Write the project file.
    pub(crate) fn save(&self) -> Result<(), ProjectError> {
        let mut data = self.data.clone();
        data.version = FORMAT_VERSION;
        let text = serde_json::to_string_pretty(&data).map_err(ProjectError::Serialise)?;
        write_file(&self.file, text + "\n")
    }

    /// The project's name: its file's name without the extension.
    pub(crate) fn name(&self) -> String {
        self.file.file_stem().map_or_else(
            || self.file.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    /// Where a listed path really is.
    fn absolute(&self, listed: &str) -> PathBuf {
        normalize(&self.root.join(listed))
    }

    fn listed(&self, path: &Path) -> String {
        relative_to(&self.root, path)
    }

    /// Every listed file that is used, as a path.
    pub(crate) fn files(&self) -> Vec<PathBuf> {
        self.data
            .files
            .iter()
            .filter(|f| self.allows_file(f))
            .map(|f| self.absolute(f))
            .collect()
    }

    /// Whether the project may list this file. One inside its folder must be
    /// there by a plain route. One elsewhere on this computer may be listed;
    /// one on another computer or a device may not, nor anything that holds
    /// the project's folder.
    fn allows_file(&self, listed: &str) -> bool {
        let path = self.absolute(listed);
        if starts_with_ci(&path, &self.root) {
            fence::inside(&self.root, &path)
        } else {
            !fence::is_remote(&path.to_string_lossy()) && !starts_with_ci(&self.root, &path)
        }
    }

    /// Whether the project may show this folder: only one inside its own.
    fn allows_folder(&self, listed: &str) -> bool {
        fence::inside(&self.root, &self.root.join(listed))
    }

    /// The listed `.dbr` schematics.
    pub(crate) fn schematics(&self) -> Vec<PathBuf> {
        schematics(&self.entries)
    }

    /// True if the project lists `path`.
    pub(crate) fn contains(&self, path: &Path) -> bool {
        self.files().iter().any(|f| path_eq(f, path))
    }

    /// List the files (those not listed yet). Returns how many were new.
    pub(crate) fn add_files(&mut self, paths: &[PathBuf]) -> Result<usize, ProjectError> {
        let mut added = 0;
        if let Some(path) = paths.iter().find(|p| !self.allows_file(&self.listed(p))) {
            return Err(ProjectError::NotAllowed(path.clone()));
        }
        for path in paths {
            let listed = self.listed(path);
            if !self
                .data
                .files
                .iter()
                .any(|f| f.eq_ignore_ascii_case(&listed))
            {
                self.data.files.push(listed);
                added += 1;
            }
        }
        if added > 0 {
            self.refresh();
            self.save()?;
        }
        Ok(added)
    }

    /// List `paths` and look at the disk again, once: for after files have
    /// been written, when what is listed already may have changed too.
    pub(crate) fn list(&mut self, paths: &[PathBuf]) -> Result<(), ProjectError> {
        if self.add_files(paths)? == 0 {
            self.refresh();
        }
        Ok(())
    }

    /// List one file. Returns true if it was new.
    pub(crate) fn add_file(&mut self, path: &Path) -> Result<bool, ProjectError> {
        Ok(self.add_files(&[path.to_path_buf()])? > 0)
    }

    /// Show a folder, even while nothing in it is listed. Nothing makes such
    /// folders any more, but older projects have them.
    #[cfg(test)]
    pub(crate) fn add_folder(&mut self, path: &Path) -> Result<(), ProjectError> {
        let listed = self.listed(path);
        if !self.data.folders.contains(&listed) {
            self.data.folders.push(listed);
            self.refresh();
            self.save()?;
        }
        Ok(())
    }

    /// Take `path` out of the project: the file, or the folder with
    /// everything listed under it. The disk is not touched. Returns how many
    /// listed files went.
    pub(crate) fn remove(&mut self, path: &Path) -> Result<usize, ProjectError> {
        self.remove_all(&[path])
    }

    /// [`remove`](Self::remove) for several, writing the project once.
    pub(crate) fn remove_all(&mut self, paths: &[&Path]) -> Result<usize, ProjectError> {
        let before = self.data.files.len();
        let root = self.root.clone();
        let gone = |listed: &String| paths.iter().any(|p| under(&root.join(listed), p));
        self.data.files.retain(|f| !gone(f));
        self.data.folders.retain(|f| !gone(f));
        let removed = before - self.data.files.len();
        self.refresh();
        self.save()?;
        Ok(removed)
    }

    /// Follow a file or folder that was renamed or moved on the disk: what
    /// the project listed at or under `from` is now under `to`.
    pub(crate) fn moved(&mut self, from: &Path, to: &Path) -> Result<(), ProjectError> {
        let (from, to) = (normalize(from), normalize(to));
        let root = self.root.clone();
        let remap = |listed: &mut String| {
            let abs = normalize(&root.join(&*listed));
            if let Some(rest) = strip_prefix_ci(&abs, &from) {
                let new = if rest.as_os_str().is_empty() {
                    to.clone()
                } else {
                    to.join(rest)
                };
                *listed = relative_to(&root, &new);
            }
        };
        self.data.files.iter_mut().for_each(remap);
        self.data.folders.iter_mut().for_each(remap);
        self.refresh();
        self.save()
    }

    /// Rebuild the tree from the list (and look again at what is on disk).
    pub(crate) fn refresh(&mut self) {
        let mut entries = Vec::new();
        let (folders, bad_folders): (Vec<_>, Vec<_>) = self
            .data
            .folders
            .iter()
            .partition(|f| self.allows_folder(f));
        let (files, bad_files): (Vec<_>, Vec<_>) =
            self.data.files.iter().partition(|f| self.allows_file(f));
        let refused: Vec<String> = bad_folders.into_iter().chain(bad_files).cloned().collect();
        for folder in folders {
            let parts: Vec<&str> = folder
                .split('/')
                .filter(|p| !p.is_empty() && *p != ".")
                .collect();
            insert(&mut entries, &self.root, &parts, false);
        }
        for file in files {
            let parts: Vec<&str> = file
                .split('/')
                .filter(|p| !p.is_empty() && *p != ".")
                .collect();
            // A file outside the project's folder has no folders to sit in: it
            // is listed by its own name.
            if parts.contains(&"..") || Path::new(file).is_absolute() {
                let path = self.absolute(file);
                let name = path
                    .file_name()
                    .map_or_else(|| file.clone(), |n| n.to_string_lossy().into_owned());
                entries.push(Entry {
                    kind: kind_of(&name),
                    missing: !path.exists(),
                    name,
                    path,
                    children: Vec::new(),
                });
            } else {
                insert(&mut entries, &self.root, &parts, true);
            }
        }
        sort_entries(&mut entries);
        self.entries = entries;
        self.refused = refused;
        self.read_code();
    }

    /// Find what each listed circuit's microcontrollers run, reading only the
    /// circuits that have changed on the disk.
    fn read_code(&mut self) {
        let mut before = std::mem::take(&mut self.read);
        let mut code = Vec::new();
        for path in self.schematics() {
            // The stamp is taken first: a file written while it is being read
            // is then read again next time.
            let stamp = stamp_of(&path);
            let circuit = match before.remove(&path) {
                Some((then, circuit)) if Some(then) == stamp => circuit,
                _ => dunbrec_io::dbr::load(&path).ok(),
            };
            // Worked out every time: it also depends on what else is on disk.
            if let Some(s) = &circuit {
                code.push(code_of(s, &path, &self.root));
            }
            if let Some(stamp) = stamp {
                self.read.insert(path, (stamp, circuit));
            }
        }
        self.code = code;
    }

    /// True if the project was given `path` as a folder to show, even empty.
    pub(crate) fn lists_folder(&self, path: &Path) -> bool {
        self.data
            .folders
            .iter()
            .any(|f| path_eq(&self.absolute(f), path))
    }

    /// Read the project file again (it was edited by hand or by another
    /// program).
    pub(crate) fn reload(&mut self) -> Result<(), ProjectError> {
        *self = Self::open(&self.file)?;
        Ok(())
    }
}

/// Put the file or folder `parts` (below `dir`) into the tree.
fn insert(entries: &mut Vec<Entry>, dir: &Path, parts: &[&str], is_file: bool) {
    let Some((first, rest)) = parts.split_first() else {
        return;
    };
    let path = dir.join(first);
    if rest.is_empty() && is_file {
        entries.push(Entry {
            name: first.to_string(),
            kind: kind_of(first),
            missing: !path.exists(),
            path,
            children: Vec::new(),
        });
        return;
    }
    let at = match entries
        .iter()
        .position(|e| e.kind == EntryKind::Folder && e.name == *first)
    {
        Some(i) => i,
        None => {
            entries.push(Entry {
                name: first.to_string(),
                kind: EntryKind::Folder,
                missing: !path.is_dir(),
                path: path.clone(),
                children: Vec::new(),
            });
            entries.len() - 1
        }
    };
    if !rest.is_empty() {
        insert(&mut entries[at].children, &path, rest, is_file);
    }
}

/// Folders first, then files, each alphabetical without regard to case.
fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        let file = |e: &Entry| e.kind != EntryKind::Folder;
        file(a)
            .cmp(&file(b))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    for e in entries {
        sort_entries(&mut e.children);
    }
}

/// `Circuit 1.dbr`, or the next number, in `dir`: a path nothing is at.
fn free_circuit_in(dir: &Path) -> PathBuf {
    (1..)
        .map(|n| dir.join(format!("Circuit {n}.dbr")))
        .find(|p| !p.exists())
        .expect("a free number")
}

// ----------------------------------------------------------- paths ---

/// `path` with `.` and `..` resolved by reading it, without touching the
/// disk.
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// True if two path components name the same thing: ignoring case where the
/// file system does (Windows, macOS), so `Projects` and `projects` match.
fn same_component(a: Component, b: Component) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.as_os_str().to_string_lossy().to_lowercase()
            == b.as_os_str().to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// What is left of `path` below `base`, if `path` is `base` or inside it.
/// Like `Path::strip_prefix`, but ignoring case where the file system does,
/// and reading `.` and `..` first.
pub(crate) fn strip_prefix_ci(path: &Path, base: &Path) -> Option<PathBuf> {
    let (path, base) = (normalize(path), normalize(base));
    let (p, b): (Vec<_>, Vec<_>) = (path.components().collect(), base.components().collect());
    if b.len() > p.len() || !p.iter().zip(&b).all(|(x, y)| same_component(*x, *y)) {
        return None;
    }
    Some(p[b.len()..].iter().map(|c| c.as_os_str()).collect())
}

/// True if `path` is `base` or inside it (see [`strip_prefix_ci`]).
pub(crate) fn starts_with_ci(path: &Path, base: &Path) -> bool {
    strip_prefix_ci(path, base).is_some()
}

/// True if the two paths are the same place (see [`strip_prefix_ci`]).
pub(crate) fn path_eq(a: &Path, b: &Path) -> bool {
    strip_prefix_ci(a, b).is_some_and(|rest| rest.as_os_str().is_empty())
        && strip_prefix_ci(b, a).is_some()
}

/// The path of `target` relative to the folder `from`, with `/` separators
/// (`../main.asm`, `fw/blink.ino`). If the two share no root (another
/// drive), the full path of `target`.
pub(crate) fn relative_to(from: &Path, target: &Path) -> String {
    let (from, target) = (normalize(from), normalize(target));
    let (a, b): (Vec<_>, Vec<_>) = (from.components().collect(), target.components().collect());
    let common = a
        .iter()
        .zip(&b)
        .take_while(|(x, y)| same_component(**x, **y))
        .count();
    if common == 0 {
        return slashes(&target);
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..a.len() {
        parts.push("..".into());
    }
    for c in &b[common..] {
        parts.push(c.as_os_str().to_string_lossy().into_owned());
    }
    parts.join("/")
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// A name for a file or folder: no separators or characters Windows rejects,
/// no trailing dot or space, not a reserved name.
pub(crate) fn valid_name(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.len() > 120 {
        return false;
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return false;
    }
    if name
        .chars()
        .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or("").trim_end();
    !reserved(&stem.to_ascii_uppercase())
}

/// Whether Windows keeps the name `stem` (in capitals) for a device: the
/// console, printer and null devices and the numbered serial and parallel ports.
fn reserved(stem: &str) -> bool {
    let port = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    matches!(stem, "CON" | "PRN" | "AUX" | "NUL")
        || port.is_some_and(|n| {
            // Windows counts superscript one, two and three as digits too.
            let mut digits = n.chars();
            matches!(
                (digits.next(), digits.next()),
                (Some('1'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None)
            )
        })
}

// ------------------------------------------- circuits and their code ---

/// A source file a circuit's microcontrollers run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Use {
    /// The name the circuit knows it by: its path from the circuit's folder.
    pub name: String,
    /// Where it is.
    pub path: PathBuf,
    /// The designators of the chips that run it.
    pub chips: Vec<String>,
}

/// A microcontroller and what it is set to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chip {
    pub id: ComponentId,
    pub designator: String,
    pub firmware: String,
}

/// The microcontrollers of a circuit file and the source files they run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CircuitCode {
    /// The circuit file.
    pub circuit: PathBuf,
    /// In the order of their names.
    pub uses: Vec<Use>,
    pub chips: Vec<Chip>,
}

impl CircuitCode {
    /// The circuit's name, as the Project panel and its tab show it.
    pub(crate) fn name(&self) -> String {
        self.circuit.file_stem().map_or_else(
            || self.circuit.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    /// How the circuit uses the file at `path`, if it does.
    pub(crate) fn use_of(&self, path: &Path) -> Option<&Use> {
        self.uses.iter().find(|u| path_eq(&u.path, path))
    }
}

/// What the circuit `s`, whose file is `circuit`, runs, for the project in
/// `root`: a source file outside it is not one of the circuit's. The chips'
/// firmware settings are the one link between a circuit and a source file.
pub(crate) fn code_of(s: &Schematic, circuit: &Path, root: &Path) -> CircuitCode {
    let dir = circuit.parent().unwrap_or(Path::new(""));
    let chips: Vec<Chip> = s
        .components
        .iter()
        .filter_map(|c| match &c.kind {
            ComponentKind::Mcu { firmware, .. } => Some(Chip {
                id: c.id,
                designator: c.designator.clone(),
                firmware: firmware.trim().to_string(),
            }),
            _ => None,
        })
        .collect();
    let uses = referenced_files(s)
        .into_iter()
        .filter_map(|name| Some((fence::source_path(root, dir, &name).ok()?, name)))
        .map(|(path, name)| Use {
            path,
            chips: chips
                .iter()
                .filter(|c| c.firmware == name)
                .map(|c| c.designator.clone())
                .collect(),
            name,
        })
        .collect();
    CircuitCode {
        circuit: circuit.to_path_buf(),
        uses,
        chips,
    }
}

/// Give `s`, a circuit in the folder `dir`, a copy of its own of each source
/// file in `names`: the file is copied beside it under a free name, and the
/// chips that ran the old one run the copy. Returns the new files.
pub(crate) fn copy_sources(
    s: &mut Schematic,
    root: &Path,
    dir: &Path,
    names: &[String],
) -> Result<Vec<PathBuf>, ProjectError> {
    let mut made = Vec::new();
    for name in names {
        attach(s, root, dir, name)?;
        let (Some(file), Some((base, extension))) =
            (s.sources.get(name).cloned(), name.rsplit_once('.'))
        else {
            continue;
        };
        let taken = |n: &str| s.sources.keys().any(|k| k.eq_ignore_ascii_case(n));
        let copy = new_source_copy(root, dir, base, extension, &file.text, taken)?;
        for firmware in firmware_refs(s) {
            if firmware.trim() == name {
                firmware.clone_from(&copy);
            }
        }
        s.sources.remove(name);
        s.sources.insert(copy.clone(), file);
        made.push(dir.join(copy));
    }
    Ok(made)
}

/// Take the source file `gone`, or every one in the folder `gone`, away from
/// `s`, a circuit in the folder `dir`: the chips that ran one are left with no
/// program. Returns how many chips that was.
pub(crate) fn forget_sources(s: &mut Schematic, dir: &Path, gone: &Path) -> usize {
    let gone = normalize(gone);
    let lost =
        |name: &str| is_file_source(name) && starts_with_ci(&normalize(&dir.join(name)), &gone);
    let mut chips = 0;
    for firmware in firmware_refs(s) {
        if lost(firmware.trim()) {
            firmware.clear();
            chips += 1;
        }
    }
    s.sources.retain(|name, _| !lost(name));
    chips
}

/// What goes along when circuits leave the project or the disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Removal {
    /// Source files that only those circuits use, which go with them.
    pub extra: Vec<PathBuf>,
    /// Source files of theirs that stay, each with the names of the other
    /// circuits that use it.
    pub kept: Vec<(PathBuf, Vec<String>)>,
}

/// What goes with the circuits in `going` (a circuit file, or a folder holding
/// some), given what every circuit runs. Files inside `going` go anyway, and
/// are in neither list.
pub(crate) fn removal(code: &[CircuitCode], going: &Path) -> Removal {
    let going = normalize(going);
    let leaves = |path: &Path| starts_with_ci(path, &going);
    let mut out = Removal::default();
    for u in code
        .iter()
        .filter(|c| leaves(&c.circuit))
        .flat_map(|c| &c.uses)
        .filter(|u| !leaves(&u.path))
    {
        let known = out.extra.iter().any(|p| path_eq(p, &u.path))
            || out.kept.iter().any(|(p, _)| path_eq(p, &u.path));
        if known {
            continue;
        }
        let others: Vec<String> = code
            .iter()
            .filter(|c| !leaves(&c.circuit) && c.use_of(&u.path).is_some())
            .map(CircuitCode::name)
            .collect();
        if others.is_empty() {
            out.extra.push(u.path.clone());
        } else {
            out.kept.push((u.path.clone(), others));
        }
    }
    out
}

// -------------------------------------------------------- creating ---

/// What a new source file starts as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NewSource {
    Assembly,
    Sketch,
}

impl NewSource {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            NewSource::Assembly => "asm",
            NewSource::Sketch => "ino",
        }
    }

    /// The starting text: the blink program for the first assembly file,
    /// an empty one after that, and the blink sketch for a sketch.
    pub(crate) fn starter(self, name: &str, first: bool) -> String {
        match self {
            NewSource::Assembly if first => crate::code_ui::STARTER.to_string(),
            NewSource::Assembly => format!("; {name}\n"),
            NewSource::Sketch => crate::code_ui::STARTER_SKETCH.to_string(),
        }
    }
}

/// `name` with `ext` appended unless it already ends with it.
pub(crate) fn with_extension(name: &str, ext: &str) -> String {
    let name = name.trim();
    if name.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
        name.to_string()
    } else {
        format!("{name}.{ext}")
    }
}

fn ensure_free(path: &Path) -> Result<(), ProjectError> {
    if path.exists() {
        Err(ProjectError::Exists(path.to_path_buf()))
    } else {
        Ok(())
    }
}

/// [`dunbrec_io::safe::write`], saying which file could not be written.
fn write_file(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), ProjectError> {
    dunbrec_io::safe::write(path, contents).map_err(|source| ProjectError::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// Rename the project file `file` to `name` (the extension is added if
/// missing), in the same folder. Only the project's own file changes: the
/// circuit files it lists, and their folder, are left alone. Returns the new
/// path.
pub(crate) fn rename_file(file: &Path, name: &str) -> Result<PathBuf, ProjectError> {
    let name = with_extension(name, EXTENSION);
    if !valid_name(&name) {
        return Err(ProjectError::BadName(name));
    }
    if !file.is_file() {
        return Err(ProjectError::Gone(file.to_path_buf()));
    }
    let to = file.with_file_name(&name);
    if file == to {
        return Ok(to);
    }
    // A different spelling of the same name (only the case changes) is fine
    // on a case-insensitive disk; anything else must not exist already.
    let case_only = file
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&name));
    if !case_only {
        ensure_free(&to)?;
    }
    std::fs::rename(file, &to).map_err(|source| ProjectError::Rename {
        path: file.to_path_buf(),
        source,
    })?;
    Ok(to)
}

/// Create an empty schematic `name` (`.dbr` added) in `dir`.
pub(crate) fn new_schematic(dir: &Path, name: &str) -> Result<PathBuf, ProjectError> {
    if !valid_name(name) {
        return Err(ProjectError::BadName(name.trim().to_string()));
    }
    let path = dir.join(with_extension(name, "dbr"));
    ensure_free(&path)?;
    dunbrec_io::dbr::save(&Schematic::new(), &path)?;
    Ok(path)
}

/// Create a source file `name` (its extension added unless it has one that
/// says it is a source) in `dir`.
pub(crate) fn new_source(
    root: &Path,
    dir: &Path,
    name: &str,
    kind: NewSource,
) -> Result<PathBuf, ProjectError> {
    if !valid_name(name) {
        return Err(ProjectError::BadName(name.trim().to_string()));
    }
    let name = name.trim();
    let name = match source_language_of(name) {
        Some(_) => name.to_string(),
        None => with_extension(name, kind.extension()),
    };
    let path = dir.join(&name);
    fence::source_path(root, dir, &name)?;
    ensure_free(&path)?;
    let first = !has_source(dir);
    write_file(&path, kind.starter(&name, first))?;
    Ok(path)
}

/// Write `text` to a new source file in `dir` called `base.extension`, or
/// `base2.extension` and so on: never over a file that exists, nor under a
/// name that is `taken`. Returns the file's name.
pub(crate) fn new_source_copy(
    root: &Path,
    dir: &Path,
    base: &str,
    extension: &str,
    text: &str,
    taken: impl Fn(&str) -> bool,
) -> Result<String, ProjectError> {
    use std::io::Write;
    for n in 1u32.. {
        let number = if n == 1 { String::new() } else { n.to_string() };
        let name = format!("{base}{number}.{extension}");
        if taken(&name) {
            continue;
        }
        let path = dir.join(&name);
        fence::source_path(root, dir, &name)?;
        let failed = |source| ProjectError::Write {
            path: path.clone(),
            source,
        };
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                let written = file
                    .write_all(text.as_bytes())
                    .and_then(|()| file.sync_all());
                if let Err(e) = written {
                    // Half a file is worse than none.
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(failed(e));
                }
                return Ok(name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
    }
    unreachable!("some number is free")
}

fn has_source(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|r| {
        r.flatten()
            .any(|e| source_language_of(&e.file_name().to_string_lossy()).is_some())
    })
}

// ---------------------------------------------- sources and schematics ---

/// Make the folder `path` and any above it that are missing.
pub(crate) fn make_folders(path: &Path) -> Result<(), ProjectError> {
    std::fs::create_dir_all(path).map_err(|source| ProjectError::CreateFolder {
        path: path.to_path_buf(),
        source,
    })
}

/// True if the source called `name` is a file (named like one) rather than
/// text kept inside the schematic.
pub(crate) fn is_file_source(name: &str) -> bool {
    source_language_of(name).is_some()
}

/// The firmware reference of every microcontroller, mutably.
fn firmware_refs(s: &mut Schematic) -> impl Iterator<Item = &mut String> {
    s.components.iter_mut().filter_map(|c| match &mut c.kind {
        ComponentKind::Mcu { firmware, .. } => Some(firmware),
        _ => None,
    })
}

/// The names of the source files the microcontrollers of `s` refer to.
pub(crate) fn referenced_files(s: &Schematic) -> BTreeSet<String> {
    s.components
        .iter()
        .filter_map(|c| match &c.kind {
            ComponentKind::Mcu { firmware, .. } => Some(firmware.trim().to_string()),
            _ => None,
        })
        .filter(|f| is_file_source(f))
        .collect()
}

fn read_source(root: &Path, dir: &Path, name: &str) -> Result<SourceFile, ProjectError> {
    let language =
        source_language_of(name).ok_or_else(|| ProjectError::NotASource(name.to_string()))?;
    let path = fence::source_path(root, dir, name)?;
    let text = read_text(&path, MOST_SOURCE).map_err(|source| ProjectError::Read {
        path: path.clone(),
        source,
    })?;
    Ok(SourceFile { language, text })
}

/// Open the source files `s` refers to: read each one from beside the
/// schematic (`dir`) into `s.sources`. Returns what could not be read.
pub(crate) fn hydrate(s: &mut Schematic, root: &Path, dir: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    for name in referenced_files(s) {
        if s.sources.contains_key(&name) {
            continue;
        }
        match read_source(root, dir, &name) {
            Ok(file) => {
                s.sources.insert(name, file);
            }
            Err(e) => problems.push(e.to_string()),
        }
    }
    problems
}

/// Open the source file `name` (relative to `dir`) in `s`, if it is not
/// open already.
pub(crate) fn attach(
    s: &mut Schematic,
    root: &Path,
    dir: &Path,
    name: &str,
) -> Result<(), ProjectError> {
    if s.sources.contains_key(name) {
        return Ok(());
    }
    let file = read_source(root, dir, name)?;
    s.sources.insert(name.to_string(), file);
    Ok(())
}

/// The schematic as the `.dbr` file keeps it: without the texts of the
/// source files, which have files of their own.
pub(crate) fn for_saving(s: &Schematic) -> Schematic {
    let mut out = s.clone();
    out.sources.retain(|name, _| !is_file_source(name));
    out
}

/// Write the open source files to their files beside the schematic (`dir`),
/// leaving alone those that already hold the same text. Returns the names
/// written. If any of them is outside the project in `root`, none is written.
pub(crate) fn write_sources(
    s: &Schematic,
    root: &Path,
    dir: &Path,
) -> Result<Vec<String>, ProjectError> {
    let mut files = Vec::new();
    for (name, file) in &s.sources {
        if is_file_source(name) {
            files.push((fence::source_path(root, dir, name)?, name, file));
        }
    }
    let mut written = Vec::new();
    for (path, name, file) in files {
        if read_text(&path, MOST_SOURCE).is_ok_and(|disk| disk == file.text) {
            continue;
        }
        if let Some(parent) = path.parent() {
            make_folders(parent)?;
        }
        write_file(&path, &file.text)?;
        written.push(name.clone());
    }
    Ok(written)
}

/// Point microcontrollers at a renamed or moved file. `dbr_dir_old` and
/// `dbr_dir_new` are the folder of the schematic before and after (the
/// same unless the schematic's own folder was renamed); `from` and `to` are
/// the file or folder before and after. References and open sources that
/// named something under `from` are rewritten. Returns how many changed.
pub(crate) fn rewrite_refs(
    s: &mut Schematic,
    dbr_dir_old: &Path,
    dbr_dir_new: &Path,
    from: &Path,
    to: &Path,
) -> usize {
    let (from, to) = (normalize(from), normalize(to));
    let mut count = 0;
    let mapping = |name: &str| -> Option<String> {
        let old_abs = normalize(&dbr_dir_old.join(name));
        let rest = strip_prefix_ci(&old_abs, &from)?;
        let new_abs = if rest.as_os_str().is_empty() {
            to.clone()
        } else {
            to.join(rest)
        };
        let new_ref = relative_to(dbr_dir_new, &new_abs);
        (new_ref != name).then_some(new_ref)
    };
    for firmware in firmware_refs(s) {
        let current = firmware.trim().to_string();
        if !is_file_source(&current) {
            continue;
        }
        if let Some(new_ref) = mapping(&current) {
            *firmware = new_ref;
            count += 1;
        }
    }
    let renames: Vec<(String, String)> = s
        .sources
        .keys()
        .filter(|n| is_file_source(n))
        .filter_map(|n| mapping(n).map(|new| (n.clone(), new)))
        .collect();
    for (old, new) in renames {
        if let Some(file) = s.sources.remove(&old) {
            s.sources.insert(new, file);
            count += 1;
        }
    }
    count
}

/// What renaming a file or folder did to the project's schematics.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Renamed {
    /// Schematic files rewritten on disk to follow the rename.
    pub rewritten: Vec<PathBuf>,
    /// Schematic files that are there but could not be read, and so may still
    /// refer to the old name.
    pub unread: Vec<PathBuf>,
}

/// Rename `from` to `to` on the disk (in the same folder, or any other free
/// path), make the project list the new place, and make every schematic of
/// the project that referred to it, or to something in it, refer to the new
/// place. `open` is the schematic open in the app, which is left alone: the
/// caller updates it in memory with [`rewrite_refs`].
pub(crate) fn rename(
    project: &mut Project,
    from: &Path,
    to: &Path,
    open: &[PathBuf],
) -> Result<Renamed, ProjectError> {
    ensure_free(to)?;
    if let Some(parent) = to.parent() {
        make_folders(parent)?;
    }
    std::fs::rename(from, to).map_err(|source| ProjectError::Rename {
        path: from.to_path_buf(),
        source,
    })?;
    project.moved(from, to)?;
    let (from_n, to_n) = (normalize(from), normalize(to));
    let mut out = Renamed::default();
    for dbr_new in project.schematics() {
        if open.iter().any(|o| path_eq(o, &dbr_new)) {
            continue;
        }
        // Where this schematic was before the rename (it moves with a
        // renamed folder).
        let dbr_old = match strip_prefix_ci(&dbr_new, &to_n) {
            Some(rest) if rest.as_os_str().is_empty() => from_n.clone(),
            Some(rest) => from_n.join(rest),
            None => dbr_new.clone(),
        };
        let none = Path::new("");
        let (old_dir, new_dir) = (
            dbr_old.parent().unwrap_or(none).to_path_buf(),
            dbr_new.parent().unwrap_or(none).to_path_buf(),
        );
        let Ok(mut s) = dunbrec_io::dbr::load(&dbr_new) else {
            // One that is missing is marked as such in the project already.
            if dbr_new.exists() {
                out.unread.push(dbr_new);
            }
            continue;
        };
        if rewrite_refs(&mut s, &old_dir, &new_dir, &from_n, &to_n) > 0 {
            dunbrec_io::dbr::save(&s, &dbr_new)?;
            out.rewritten.push(dbr_new);
        }
    }
    // Those circuits now name the file differently.
    project.refresh();
    Ok(out)
}

/// Delete a file, or a folder with everything in it (if it is still there),
/// by moving it to the Recycle Bin, and take it out of the project. The
/// circuits that used it are the caller's to change (see [`forget_sources`]).
pub(crate) fn delete(project: &mut Project, path: &Path) -> Result<(), ProjectError> {
    if !fence::inside(&project.root, path) {
        return Err(ProjectError::WillNotDelete(path.to_path_buf()));
    }
    if path.exists() {
        discard(path)?;
    }
    project.remove(path)?;
    Ok(())
}

/// Move a file or folder to the system's Recycle Bin, from which it can be got
/// back. One that cannot go there is not deleted.
#[cfg(not(test))]
fn discard(path: &Path) -> Result<(), ProjectError> {
    trash::delete(path).map_err(|e| ProjectError::Delete {
        path: path.to_path_buf(),
        source: e.into(),
    })
}

/// Tests must not fill the Recycle Bin of whoever runs them.
#[cfg(test)]
fn discard(path: &Path) -> Result<(), ProjectError> {
    let result = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    result.map_err(|e| ProjectError::Delete {
        path: path.to_path_buf(),
        source: e.into(),
    })
}

/// Move the sources kept inside `s` by older versions into files in `dir`:
/// each `source:<name>` becomes `<name>.asm` or `<name>.ino` (a number is
/// added if a different file has that name already), the microcontrollers
/// are pointed at it, and the embedded text is dropped. Returns
/// `(old name, file name)` pairs.
pub(crate) fn extract_embedded(
    s: &mut Schematic,
    root: &Path,
    dir: &Path,
) -> Result<Vec<(String, String)>, ProjectError> {
    let embedded: Vec<String> = s
        .sources
        .keys()
        .filter(|n| !is_file_source(n))
        .cloned()
        .collect();
    let mut moved = Vec::new();
    for name in embedded {
        let file = s.sources[&name].clone();
        let ext = match file.language {
            SourceLanguage::Asm => "asm",
            SourceLanguage::Cpp => "ino",
        };
        let mut candidate = format!("{name}.{ext}");
        let mut n = 2;
        loop {
            // The name comes from the circuit file: it may point anywhere.
            fence::source_path(root, dir, &candidate)?;
            let there = dir.join(&candidate);
            // A file that cannot be read as text is someone's all the same.
            let taken = s.sources.contains_key(&candidate)
                || there.exists()
                    && read_text(&there, MOST_SOURCE).map_or(true, |t| t != file.text);
            if !taken {
                break;
            }
            candidate = format!("{name}{n}.{ext}");
            n += 1;
        }
        let path = dir.join(&candidate);
        write_file(&path, &file.text)?;
        let reference = format!("{SOURCE_PREFIX}{name}");
        for firmware in firmware_refs(s) {
            if firmware.trim() == reference {
                firmware.clone_from(&candidate);
            }
        }
        s.sources.remove(&name);
        s.sources.insert(candidate.clone(), file);
        moved.push((name, candidate));
    }
    Ok(moved)
}

/// How many sources `s` keeps inside itself (older style).
pub(crate) fn embedded_count(s: &Schematic) -> usize {
    s.sources.keys().filter(|n| !is_file_source(n)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::Point;

    /// A fresh scratch folder.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dunbrec-proj-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_error_says_which_file_and_why() {
        let path = PathBuf::from("x.asm");
        let source = io::Error::other("the disk is full");
        assert_eq!(
            ProjectError::Write { path, source }.to_string(),
            "cannot write x.asm: the disk is full"
        );
        // Only the file's own name where the folder is not the point.
        assert_eq!(
            ProjectError::Exists(PathBuf::from("a/b.dbr")).to_string(),
            "b.dbr already exists"
        );
    }

    #[test]
    fn moving_a_source_out_leaves_a_file_that_is_not_text_alone() {
        let root = scratch("not-text");
        let theirs = root.join("main.asm");
        std::fs::write(&theirs, [0xff, 0xfe]).unwrap();
        let mut s = Schematic::new();
        let file = SourceFile {
            language: SourceLanguage::Asm,
            text: "; ours
"
            .into(),
        };
        s.sources.insert("main".into(), file);
        let moved = extract_embedded(&mut s, &root, &root).unwrap();
        assert_eq!(moved, vec![("main".into(), "main2.asm".into())]);
        assert_eq!(std::fs::read(&theirs).unwrap(), [0xff, 0xfe]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_project_is_made_around_a_circuit_file_where_it_is() {
        let dir = scratch("around");
        let circuit_dir = dir.join("circuits");
        std::fs::create_dir_all(&circuit_dir).unwrap();
        let circuit = circuit_dir.join("amp.dbr");
        dunbrec_io::dbr::save(&Schematic::new(), &circuit).unwrap();
        // The project goes in another folder; the circuit file is not moved.
        let file = dir.join("work").join("Amp project");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let project = Project::create_for(&file, &circuit).unwrap();
        assert!(circuit.is_file());
        assert_eq!(project.name(), "Amp project");
        assert!(project.contains(&circuit));
        assert_eq!(project.files().len(), 1, "no new circuit is made");
        // Opening it again lists the same circuit.
        let again = Project::open(&project.file).unwrap();
        assert_eq!(again.schematics(), vec![normalize(&circuit)]);
        // Not over an existing project, and not around a file that is not there.
        assert!(Project::create_for(&file, &circuit).is_err());
        assert!(Project::create_for(&dir.join("x"), &dir.join("nope.dbr")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_circuit_files_project_is_found_beside_it_or_above() {
        let dir = scratch("listing");
        let below = dir.join("circuits");
        std::fs::create_dir_all(&below).unwrap();
        let circuit = below.join("amp.dbr");
        let other = below.join("other.dbr");
        for file in [&circuit, &other] {
            dunbrec_io::dbr::save(&Schematic::new(), file).unwrap();
        }
        assert!(listing(&circuit).is_none());
        // Above the circuit, listing it.
        let above = Project::create_for(&dir.join("above"), &circuit).unwrap();
        assert_eq!(listing(&circuit).unwrap().file, above.file);
        // A nearer one that does not list it, and one that cannot be read, are
        // passed over...
        Project::create_for(&below.join("a"), &other).unwrap();
        std::fs::write(below.join("0.dbrproj"), "not a project").unwrap();
        assert_eq!(listing(&circuit).unwrap().file, above.file);
        // ...and a nearer one that does list it comes first.
        let beside = Project::create_for(&below.join("b"), &circuit).unwrap();
        assert_eq!(listing(&circuit).unwrap().file, beside.file);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn renaming_a_project_file_leaves_its_circuits_alone() {
        let dir = scratch("rename-file");
        let (project, circuit) = Project::create(&dir.join("Old")).unwrap();
        let new = rename_file(&project.file, "New name").unwrap();
        assert_eq!(new, dir.join("New name.dbrproj"));
        assert!(new.is_file() && !project.file.is_file());
        assert!(circuit.is_file());
        assert_eq!(Project::open(&new).unwrap().name(), "New name");
        // Not onto a file that exists, and not to an unusable name.
        let (other, _) = Project::create(&dir.join("Other")).unwrap();
        assert!(rename_file(&new, "Other").is_err());
        assert!(rename_file(&new, "a/b").is_err());
        assert!(other.file.is_file() && new.is_file());
        // Only the case changing works too.
        let upper = rename_file(&new, "NEW NAME").unwrap();
        assert_eq!(
            upper.file_name().unwrap().to_string_lossy(),
            "NEW NAME.dbrproj"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn mcu(firmware: &str) -> ComponentKind {
        ComponentKind::Mcu {
            firmware: firmware.into(),
            clock: 16e6,
            chip: Default::default(),
        }
    }

    fn schematic_with(firmware: &str) -> Schematic {
        let mut s = Schematic::new();
        s.add_component(mcu(firmware), Point::new(0, 0));
        s
    }

    fn firmware_of(s: &Schematic) -> String {
        s.components
            .iter()
            .find_map(|c| match &c.kind {
                ComponentKind::Mcu { firmware, .. } => Some(firmware.clone()),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn paths_are_made_relative_with_slashes() {
        let base = Path::new("/p/sub");
        assert_eq!(relative_to(base, Path::new("/p/sub/main.asm")), "main.asm");
        assert_eq!(relative_to(base, Path::new("/p/main.asm")), "../main.asm");
        assert_eq!(
            relative_to(base, Path::new("/p/fw/x/blink.ino")),
            "../fw/x/blink.ino"
        );
        assert_eq!(
            relative_to(Path::new("/p"), Path::new("/p/./a/../b.asm")),
            "b.asm"
        );
        assert_eq!(
            normalize(Path::new("/a/b/../c/./d")),
            PathBuf::from("/a/c/d")
        );
    }

    #[test]
    fn names_are_checked() {
        assert!(valid_name("main.asm"));
        assert!(valid_name("my project"));
        for bad in [
            "", " ", ".", "..", "a/b", "a\\b", "a:b", "x?", "con", "NUL.txt", "a.",
        ] {
            assert!(!valid_name(bad), "{bad:?}");
        }
        // Every serial and parallel port Windows reserves.
        for port in ["COM", "lpt"] {
            for n in ["1", "4", "5", "9", "\u{b2}"] {
                assert!(!valid_name(&format!("{port}{n}")), "{port}{n}");
                assert!(!valid_name(&format!("{port}{n}.asm")), "{port}{n}.asm");
            }
            for fine in ["", "10", "x", "0"] {
                assert!(valid_name(&format!("{port}{fine}")), "{port}{fine}");
            }
        }
        assert!(!valid_name("aux .txt") && valid_name("console"));
        assert_eq!(with_extension("blink", "asm"), "blink.asm");
        assert_eq!(with_extension("Blink.ASM", "asm"), "Blink.ASM");
    }

    #[test]
    fn new_files_get_the_right_extension_and_starter() {
        let root = scratch("create");
        let a = new_source(&root, &root, "blink", NewSource::Assembly).unwrap();
        assert_eq!(a, root.join("blink.asm"));
        assert_eq!(
            std::fs::read_to_string(&a).unwrap(),
            crate::code_ui::STARTER
        );
        // The second assembly file starts empty.
        let b = new_source(&root, &root, "second.asm", NewSource::Assembly).unwrap();
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "; second.asm\n");
        let c = new_source(&root, &root, "fade", NewSource::Sketch).unwrap();
        assert_eq!(c, root.join("fade.ino"));
        assert!(matches!(
            new_source(&root, &root, "blink", NewSource::Assembly),
            Err(ProjectError::Exists(_))
        ));
        assert!(new_source(&root, &root, "a/b", NewSource::Assembly).is_err());
        let d = new_schematic(&root, "amp").unwrap();
        assert_eq!(d, root.join("amp.dbr"));
        assert!(new_schematic(&root, "amp.dbr").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn source_files_are_opened_saved_and_kept_out_of_the_dbr() {
        let root = scratch("sources");
        std::fs::create_dir_all(root.join("fw")).unwrap();
        std::fs::write(root.join("fw").join("main.asm"), "nop\n").unwrap();
        let mut s = schematic_with("fw/main.asm");
        // Opening reads the file the microcontroller refers to.
        assert!(hydrate(&mut s, &root, &root).is_empty());
        assert_eq!(s.sources["fw/main.asm"].text, "nop\n");
        assert_eq!(s.sources["fw/main.asm"].language, SourceLanguage::Asm);
        // A file that is not there is reported, not fatal.
        let mut missing = schematic_with("gone.asm");
        let problems = hydrate(&mut missing, &root, &root);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("cannot read"));
        // An old-style source stays inside the schematic.
        s.sources.insert(
            "old".into(),
            SourceFile {
                language: SourceLanguage::Asm,
                text: "ret\n".into(),
            },
        );
        let saved = for_saving(&s);
        assert!(!saved.sources.contains_key("fw/main.asm"));
        assert!(saved.sources.contains_key("old"));
        // Editing and saving writes the file, and only when it changed.
        s.sources.get_mut("fw/main.asm").unwrap().text = "nop\nnop\n".into();
        assert_eq!(write_sources(&s, &root, &root).unwrap(), ["fw/main.asm"]);
        assert_eq!(
            std::fs::read_to_string(root.join("fw").join("main.asm")).unwrap(),
            "nop\nnop\n"
        );
        assert!(write_sources(&s, &root, &root).unwrap().is_empty());
        // A new file in a new folder gets the folder.
        s.sources.insert(
            "deep/er/x.ino".into(),
            SourceFile {
                language: SourceLanguage::Cpp,
                text: "void setup(){}".into(),
            },
        );
        assert_eq!(write_sources(&s, &root, &root).unwrap(), ["deep/er/x.ino"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_schematic_opened_from_disk_builds_its_firmware_from_the_files() {
        let root = scratch("firmware");
        let text = "sbi DDRB, PB5
loop: rjmp loop
";
        std::fs::write(root.join("main.asm"), text).unwrap();
        let path = root.join("x.dbr");
        dunbrec_io::dbr::save(&for_saving(&schematic_with("main.asm")), &path).unwrap();
        // The .dbr holds only the name; opening brings the file in.
        let mut loaded = dunbrec_io::dbr::load(&path).unwrap();
        assert!(loaded.sources.is_empty());
        assert!(hydrate(&mut loaded, &root, &root).is_empty());
        let netlist = dunbrec_core::build_netlist(&loaded);
        let files = fence::Files::new(&root, Some(root.clone()));
        let image = dunbrec_sim::load_firmware(
            dunbrec_core::Chip::Atmega328p,
            "main.asm",
            &files,
            &netlist.sources,
        )
        .unwrap();
        assert_eq!(image, dunbrec_mcu::asm_text::assemble(text).unwrap().image);
        // Edited in memory, the new text is what runs.
        loaded.sources.get_mut("main.asm").unwrap().text = "nop
loop: rjmp loop
"
        .into();
        let netlist = dunbrec_core::build_netlist(&loaded);
        let edited = dunbrec_sim::load_firmware(
            dunbrec_core::Chip::Atmega328p,
            "main.asm",
            &files,
            &netlist.sources,
        )
        .unwrap();
        assert_ne!(edited, image);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn old_embedded_sources_move_out_into_files() {
        let root = scratch("extract");
        let mut s = schematic_with("source:main");
        s.add_component(mcu("source:main"), Point::new(5, 0));
        s.add_component(mcu("source:fade"), Point::new(9, 0));
        s.add_component(mcu("builtin:blink"), Point::new(13, 0));
        for (name, language, text) in [
            ("main", SourceLanguage::Asm, "nop\n"),
            ("fade", SourceLanguage::Cpp, "void setup(){}"),
        ] {
            s.sources.insert(
                name.into(),
                SourceFile {
                    language,
                    text: text.into(),
                },
            );
        }
        // A different file is in the way of the first name.
        std::fs::write(root.join("main.asm"), "something else\n").unwrap();
        assert_eq!(embedded_count(&s), 2);
        let moved = extract_embedded(&mut s, &root, &root).unwrap();
        assert_eq!(
            moved,
            [
                ("fade".to_string(), "fade.ino".to_string()),
                ("main".to_string(), "main2.asm".to_string())
            ]
        );
        assert_eq!(
            std::fs::read_to_string(root.join("main2.asm")).unwrap(),
            "nop\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("fade.ino")).unwrap(),
            "void setup(){}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("main.asm")).unwrap(),
            "something else\n"
        );
        let refs: Vec<String> = s
            .components
            .iter()
            .filter_map(|c| match &c.kind {
                ComponentKind::Mcu { firmware, .. } => Some(firmware.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            refs,
            ["main2.asm", "main2.asm", "fade.ino", "builtin:blink"]
        );
        assert_eq!(embedded_count(&s), 0);
        assert!(s.sources.contains_key("main2.asm") && s.sources.contains_key("fade.ino"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A project in a scratch folder, with `Circuit 1` and the files named.
    fn project_in(root: &Path, files: &[&str]) -> Project {
        let file = root.join("Test.dbrproj");
        let (mut project, _) = Project::create(&file).unwrap();
        for name in files {
            let path = root.join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            if !path.exists() {
                std::fs::write(&path, "").unwrap();
            }
            project.add_file(&path).unwrap();
        }
        project
    }

    #[test]
    fn a_circuit_is_read_again_only_when_its_file_changes() {
        let root = scratch("reread");
        let path = root.join("x.dbr");
        let write = |firmware: &str| {
            dunbrec_io::dbr::save(&schematic_with(firmware), &path).unwrap();
        };
        // The new project has a circuit of its own too.
        let ours = |p: &Project| p.code.iter().position(|c| c.circuit.ends_with("x.dbr"));
        let runs = |p: &Project| p.code[ours(p).unwrap()].chips[0].firmware.clone();
        write("one.asm");
        let mut project = project_in(&root, &["x.dbr"]);
        assert_eq!(runs(&project), "one.asm");

        // Other text of the same size, with the old time put back: not read.
        let then = std::fs::metadata(&path).unwrap().modified().unwrap();
        write("two.asm");
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(then).unwrap();
        drop(file);
        project.refresh();
        assert_eq!(runs(&project), "one.asm");

        // A new time, or a new size, and it is read.
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(then + std::time::Duration::from_secs(2))
            .unwrap();
        drop(file);
        project.refresh();
        assert_eq!(runs(&project), "two.asm");
        write("longer.asm");
        project.refresh();
        assert_eq!(runs(&project), "longer.asm");

        // One that is gone is forgotten.
        std::fs::remove_file(&path).unwrap();
        project.refresh();
        assert_eq!(ours(&project), None);
        assert!(project.read.keys().all(|p| !p.ends_with("x.dbr")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_project_file_cannot_reach_where_it_should_not() {
        let root = scratch("reach");
        let inner = root.join("inner");
        std::fs::create_dir_all(inner.join("sub")).unwrap();
        std::fs::write(root.join("elsewhere.txt"), "").unwrap();
        let file = inner.join("p.dbrproj");
        std::fs::write(
            &file,
            r#"{"version":1,
                "folders":["..","../..","sub","//dunbrec.invalid/share"],
                "files":["..","../elsewhere.txt","//dunbrec.invalid/share/c.dbr",
                         "\\\\.\\pipe\\x.dbr"]}"#,
        )
        .unwrap();
        let mut project = Project::open(&file).unwrap();
        let mut shown: Vec<&str> = project.entries.iter().map(|e| e.name.as_str()).collect();
        shown.sort();
        // A file elsewhere on this computer may be listed.
        assert_eq!(shown, ["elsewhere.txt", "sub"]);
        assert_eq!(project.files(), [root.join("elsewhere.txt")]);
        assert_eq!(project.refused.len(), 6, "{:?}", project.refused);
        // It is not deleted, nor anything above the project.
        for path in [root.join("elsewhere.txt"), root.clone(), inner] {
            let e = delete(&mut project, &path).unwrap_err();
            assert!(matches!(e, ProjectError::WillNotDelete(_)), "{e}");
        }
        assert!(root.join("elsewhere.txt").is_file() && file.is_file());
        assert!(
            project
                .add_files(&[PathBuf::from(r"\\dunbrec.invalid\share\d.dbr")])
                .is_err()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_circuit_reads_and_writes_no_source_outside_the_project() {
        let root = scratch("outside");
        let inner = root.join("inner");
        std::fs::create_dir_all(inner.join("sub")).unwrap();
        std::fs::write(root.join("secret.cpp"), "secret").unwrap();
        std::fs::write(inner.join("shared.asm"), "nop\n").unwrap();
        // From a folder in the project, one shared file inside it and one out.
        let mut s = schematic_with("../shared.asm");
        s.add_component(mcu("../../secret.cpp"), Default::default());
        let dir = inner.join("sub");
        let problems = hydrate(&mut s, &inner, &dir);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(s.sources.keys().collect::<Vec<_>>(), ["../shared.asm"]);
        assert_eq!(code_of(&s, &dir.join("a.dbr"), &inner).uses.len(), 1);
        // Nothing is written if any of it would go outside.
        s.sources.get_mut("../shared.asm").unwrap().text = "changed".into();
        s.sources.insert(
            "../../secret.cpp".into(),
            SourceFile {
                language: SourceLanguage::Cpp,
                text: "planted".into(),
            },
        );
        assert!(write_sources(&s, &inner, &dir).is_err());
        // Nor may text kept inside a circuit be moved out to a file there.
        let mut old = Schematic::new();
        old.sources.insert(
            "../../planted".into(),
            SourceFile {
                language: SourceLanguage::Cpp,
                text: "planted".into(),
            },
        );
        assert!(extract_embedded(&mut old, &inner, &dir).is_err());
        assert!(new_source(&inner, &root, "x", NewSource::Sketch).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("secret.cpp")).unwrap(),
            "secret"
        );
        assert!(!root.join("planted.ino").exists() && !root.join("x.ino").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_new_project_is_a_file_with_a_first_circuit_beside_it() {
        let root = scratch("new");
        let file = root.join("Blinker");
        let (project, circuit) = Project::create(&file).unwrap();
        // The extension is added, and the circuit sits beside the project file.
        assert_eq!(project.file, root.join("Blinker.dbrproj"));
        assert_eq!(circuit, root.join("Circuit 1.dbr"));
        assert!(project.file.is_file() && circuit.is_file());
        assert_eq!(project.name(), "Blinker");
        assert!(
            dunbrec_io::dbr::load(&circuit)
                .unwrap()
                .components
                .is_empty()
        );
        assert_eq!(project.files(), std::slice::from_ref(&circuit));
        // Open again: the same list.
        let again = Project::open(&project.file).unwrap();
        assert_eq!(again.files(), project.files());
        // Never on top of an existing project, and never over other files in
        // the folder: the next circuit name is used.
        assert!(matches!(
            Project::create(&root.join("Blinker.dbrproj")),
            Err(ProjectError::ProjectExists(_))
        ));
        let (_, second) = Project::create(&root.join("Second")).unwrap();
        assert_eq!(second, root.join("Circuit 2.dbr"));
        assert!(Project::create(&root.join("bad:name")).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_project_file_is_readable_and_checked() {
        let root = scratch("file");
        let (project, _) = Project::create(&root.join("P")).unwrap();
        let text = std::fs::read_to_string(&project.file).unwrap();
        assert!(
            text.contains("\"files\"") && text.contains("Circuit 1.dbr"),
            "{text}"
        );
        // Not a project file, and one from the future.
        std::fs::write(root.join("junk.dbrproj"), "hello").unwrap();
        assert!(matches!(
            Project::open(&root.join("junk.dbrproj")),
            Err(ProjectError::NotAProject { .. })
        ));
        std::fs::write(root.join("new.dbrproj"), "{\"version\": 99}").unwrap();
        assert!(matches!(
            Project::open(&root.join("new.dbrproj")),
            Err(ProjectError::Newer(_))
        ));
        assert!(matches!(
            Project::open(&root.join("missing.dbrproj")),
            Err(ProjectError::Read { .. })
        ));
        // A project file with only some fields still opens.
        std::fs::write(root.join("min.dbrproj"), "{}").unwrap();
        assert!(
            Project::open(&root.join("min.dbrproj"))
                .unwrap()
                .files()
                .is_empty()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    #[cfg(any(windows, target_os = "macos"))]
    fn a_path_in_other_letter_case_is_the_same_place() {
        assert!(path_eq(
            Path::new("/A/Projects/x"),
            Path::new("/a/projects/X")
        ));
        assert!(starts_with_ci(
            Path::new("/A/Projects/Test 1/f"),
            Path::new("/a/projects/test 1")
        ));
        assert_eq!(
            relative_to(
                Path::new("/a/Projects/Test 1"),
                Path::new("/a/projects/Test 1/Folder 1/n.txt")
            ),
            "Folder 1/n.txt"
        );
        assert!(!path_eq(Path::new("/a/b"), Path::new("/a/c")));
    }

    #[test]
    fn a_wandering_path_in_the_project_file_is_tidied_into_its_folder() {
        let root = scratch("tidy");
        std::fs::create_dir_all(root.join("Folder 1")).unwrap();
        std::fs::write(root.join("Folder 1").join("n.txt"), "").unwrap();
        let name = root.file_name().unwrap().to_string_lossy().into_owned();
        // As if the file had been added by a path that went up and back down.
        let wander = format!("../{name}/Folder 1/n.txt");
        let file = root.join("T.dbrproj");
        std::fs::write(
            &file,
            format!("{{\"version\": 1, \"files\": [\"{wander}\", \"Folder 1/n.txt\"]}}"),
        )
        .unwrap();
        let project = Project::open(&file).unwrap();
        // One entry, in its folder, by its own name.
        assert_eq!(project.entries.len(), 1);
        assert_eq!(project.entries[0].name, "Folder 1");
        let inner: Vec<&str> = project.entries[0]
            .children
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(inner, ["n.txt"]);
        assert!(!project.entries[0].children[0].missing);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_listed_files_show_and_the_tree_follows_their_folders() {
        let root = scratch("tree");
        std::fs::write(root.join("not mine.txt"), "").unwrap();
        std::fs::write(root.join("other.dbr"), "").unwrap();
        let mut project = project_in(
            &root,
            &[
                "fw/blink.ino",
                "fw/blink.hex",
                "fw/util.h",
                "main.asm",
                "notes.txt",
                "Aaa.dbr",
            ],
        );
        let names: Vec<&str> = project.entries.iter().map(|e| e.name.as_str()).collect();
        // Folders first; the files the folder holds that are not listed are absent.
        assert_eq!(
            names,
            ["fw", "Aaa.dbr", "Circuit 1.dbr", "main.asm", "notes.txt"]
        );
        let inner: Vec<(&str, EntryKind)> = project.entries[0]
            .children
            .iter()
            .map(|e| (e.name.as_str(), e.kind))
            .collect();
        assert_eq!(
            inner,
            [
                ("blink.hex", EntryKind::Hex),
                ("blink.ino", EntryKind::Source(SourceLanguage::Cpp)),
                ("util.h", EntryKind::Header),
            ]
        );
        assert_eq!(project.schematics().len(), 2);
        assert!(project.contains(&root.join("fw").join("blink.ino")));
        assert!(!project.contains(&root.join("other.dbr")));
        // A listed file that is gone shows as missing; a folder with
        // nothing listed shows when it was added.
        std::fs::remove_file(root.join("main.asm")).unwrap();
        std::fs::create_dir(root.join("empty")).unwrap();
        project.add_folder(&root.join("empty")).unwrap();
        let find = |p: &Project, name: &str| p.entries.iter().find(|e| e.name == name).cloned();
        assert!(find(&project, "main.asm").unwrap().missing);
        assert!(!find(&project, "notes.txt").unwrap().missing);
        assert_eq!(find(&project, "empty").unwrap().kind, EntryKind::Folder);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn files_are_added_and_removed_without_touching_the_disk() {
        let root = scratch("addremove");
        let mut project = project_in(&root, &["a.asm", "sub/b.asm", "sub/c.ino"]);
        assert_eq!(project.files().len(), 4);
        // Adding what is listed already changes nothing.
        assert!(!project.add_file(&root.join("a.asm")).unwrap());
        std::fs::write(root.join("new.asm"), "").unwrap();
        assert_eq!(
            project
                .add_files(&[root.join("a.asm"), root.join("new.asm")])
                .unwrap(),
            1
        );
        // Remove one file, then a folder with what is listed in it.
        assert_eq!(project.remove(&root.join("a.asm")).unwrap(), 1);
        assert!(root.join("a.asm").is_file(), "the file stays on disk");
        assert_eq!(project.remove(&root.join("sub")).unwrap(), 2);
        assert!(root.join("sub").join("b.asm").is_file());
        assert!(project.entries.iter().all(|e| e.name != "sub"));
        // The list is saved each time.
        let again = Project::open(&project.file).unwrap();
        assert_eq!(again.files(), project.files());
        // A file outside the project's folder is listed with a relative path.
        let outside = root.parent().unwrap().join("outside-dunbrec.asm");
        std::fs::write(&outside, "").unwrap();
        project.add_file(&outside).unwrap();
        assert!(project.contains(&outside));
        // ... and shows by its own name, with no path.
        assert!(
            project
                .entries
                .iter()
                .any(|e| e.name == "outside-dunbrec.asm")
        );
        std::fs::remove_file(&outside).unwrap();
        // Delete takes it off the disk too.
        delete(&mut project, &root.join("new.asm")).unwrap();
        assert!(!root.join("new.asm").exists() && !project.contains(&root.join("new.asm")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn renaming_a_source_keeps_the_project_and_every_schematic_pointing_at_it() {
        let root = scratch("rename");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("main.asm"), "nop\n").unwrap();
        // Schematics using main.asm: two beside it, one in a subfolder; plus
        // one that does not use it.
        let top = root.join("top.dbr");
        let other = root.join("other.dbr");
        let deep = root.join("sub").join("deep.dbr");
        let unrelated = root.join("unrelated.dbr");
        dunbrec_io::dbr::save(&schematic_with("main.asm"), &top).unwrap();
        dunbrec_io::dbr::save(&schematic_with("main.asm"), &other).unwrap();
        dunbrec_io::dbr::save(&schematic_with("../main.asm"), &deep).unwrap();
        dunbrec_io::dbr::save(&schematic_with("builtin:blink"), &unrelated).unwrap();
        let mut project = project_in(&root, &[]);
        let all = [&top, &other, &deep, &unrelated, &root.join("main.asm")];
        project.add_files(&all.map(|p| p.to_path_buf())).unwrap();

        let renamed = rename(
            &mut project,
            &root.join("main.asm"),
            &root.join("blink.asm"),
            std::slice::from_ref(&top),
        )
        .unwrap();
        assert!(root.join("blink.asm").is_file() && !root.join("main.asm").exists());
        // The project lists the new name.
        assert!(
            project.contains(&root.join("blink.asm")) && !project.contains(&root.join("main.asm"))
        );
        assert!(
            Project::open(&project.file)
                .unwrap()
                .contains(&root.join("blink.asm"))
        );
        // The open schematic is left for the caller; the others follow.
        let mut files: Vec<_> = renamed
            .rewritten
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(files, ["deep.dbr", "other.dbr"]);
        assert_eq!(
            firmware_of(&dunbrec_io::dbr::load(&other).unwrap()),
            "blink.asm"
        );
        assert_eq!(
            firmware_of(&dunbrec_io::dbr::load(&deep).unwrap()),
            "../blink.asm"
        );
        assert_eq!(
            firmware_of(&dunbrec_io::dbr::load(&unrelated).unwrap()),
            "builtin:blink"
        );
        assert_eq!(
            firmware_of(&dunbrec_io::dbr::load(&top).unwrap()),
            "main.asm"
        );

        // The caller does the open one in memory, with its open source.
        let mut s = dunbrec_io::dbr::load(&top).unwrap();
        s.sources.insert(
            "main.asm".into(),
            SourceFile {
                language: SourceLanguage::Asm,
                text: "nop\n".into(),
            },
        );
        let n = rewrite_refs(
            &mut s,
            &root,
            &root,
            &root.join("main.asm"),
            &root.join("blink.asm"),
        );
        assert_eq!(n, 2);
        assert_eq!(firmware_of(&s), "blink.asm");
        assert!(s.sources.contains_key("blink.asm") && !s.sources.contains_key("main.asm"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn renaming_a_folder_updates_the_list_and_references_into_it() {
        let root = scratch("rename-dir");
        std::fs::create_dir_all(root.join("fw")).unwrap();
        std::fs::write(root.join("fw").join("blink.asm"), "nop\n").unwrap();
        std::fs::write(root.join("lib.asm"), "nop\n").unwrap();
        // One schematic outside the folder, one inside it using a file
        // outside the folder and one inside.
        let outside = root.join("a.dbr");
        let inside = root.join("fw").join("b.dbr");
        let mut both = schematic_with("blink.asm");
        both.add_component(mcu("../lib.asm"), Point::new(10, 0));
        dunbrec_io::dbr::save(&schematic_with("fw/blink.asm"), &outside).unwrap();
        dunbrec_io::dbr::save(&both, &inside).unwrap();
        let mut project = project_in(&root, &[]);
        project
            .add_files(&[
                outside.clone(),
                inside,
                root.join("fw").join("blink.asm"),
                root.join("lib.asm"),
            ])
            .unwrap();

        let r = rename(&mut project, &root.join("fw"), &root.join("firmware"), &[]).unwrap();
        assert_eq!(r.rewritten, std::slice::from_ref(&outside));
        assert_eq!(
            firmware_of(&dunbrec_io::dbr::load(&outside).unwrap()),
            "firmware/blink.asm"
        );
        // The list followed the folder.
        assert!(project.contains(&root.join("firmware").join("b.dbr")));
        assert!(!project.contains(&root.join("fw").join("b.dbr")));
        // Inside the folder both references still work unchanged.
        let moved = dunbrec_io::dbr::load(root.join("firmware").join("b.dbr")).unwrap();
        assert_eq!(
            referenced_files(&moved),
            BTreeSet::from(["blink.asm".to_string(), "../lib.asm".to_string()])
        );
        assert!(
            rename(
                &mut project,
                &root.join("a.dbr"),
                &root.join("firmware"),
                &[]
            )
            .is_err()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_circuit_takes_the_files_only_it_uses() {
        let circuit = |name: &str, files: &[&str]| CircuitCode {
            circuit: PathBuf::from("p").join(name),
            uses: files
                .iter()
                .map(|f| Use {
                    name: f.to_string(),
                    path: normalize(&PathBuf::from("p").join(f)),
                    chips: vec!["U1".into()],
                })
                .collect(),
            chips: Vec::new(),
        };
        let code = [
            circuit("a.dbr", &["own.asm", "both.asm"]),
            circuit("b.dbr", &["both.asm", "other.asm"]),
            circuit("sub/c.dbr", &["sub/in.asm", "far.asm"]),
        ];
        let p = |f: &str| normalize(&PathBuf::from("p").join(f));
        let a = removal(&code, &p("a.dbr"));
        assert_eq!(a.extra, [p("own.asm")]);
        assert_eq!(a.kept, [(p("both.asm"), vec!["b".to_string()])]);
        // A folder: what is inside it goes anyway.
        let folder = removal(&code, &p("sub"));
        assert_eq!(folder.extra, [p("far.asm")]);
        assert!(folder.kept.is_empty());
        // A source file takes nothing with it.
        assert_eq!(removal(&code, &p("own.asm")), Removal::default());
    }

    /// Puts a file of its own in the real Recycle Bin and takes it out again;
    /// run by hand: `cargo test -p dunbrec-app recycle -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore = "uses the real Recycle Bin"]
    fn a_file_goes_to_the_recycle_bin() {
        let name = format!("dunbrec-recycle-test-{}.txt", std::process::id());
        let file = std::env::temp_dir().join(&name);
        std::fs::write(&file, "a test of deleting to the Recycle Bin").unwrap();
        trash::delete(&file).unwrap();
        assert!(!file.exists());
        let mine: Vec<_> = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .filter(|item| item.name.to_string_lossy().contains(&name))
            .collect();
        let found = mine.len();
        trash::os_limited::purge_all(mine).unwrap();
        assert_eq!(found, 1, "it is in the bin");
    }

    #[test]
    fn a_deleted_file_is_taken_from_the_chips_that_ran_it() {
        let dir = Path::new("proj");
        let mut s = Schematic::new();
        for firmware in ["a.asm", "fw/b.ino", "fw/c.ino", "builtin:blink"] {
            s.add_component(
                ComponentKind::Mcu {
                    firmware: firmware.into(),
                    clock: 16e6,
                    chip: Default::default(),
                },
                Default::default(),
            );
        }
        for name in ["a.asm", "fw/b.ino", "kept"] {
            let file = SourceFile {
                language: SourceLanguage::Asm,
                text: "nop".into(),
            };
            s.sources.insert(name.into(), file);
        }
        let ran = |s: &Schematic| -> Vec<String> {
            code_of(s, Path::new("proj/x.dbr"), Path::new(""))
                .chips
                .into_iter()
                .map(|c| c.firmware)
                .collect()
        };
        assert_eq!(forget_sources(&mut s, dir, &dir.join("other.asm")), 0);
        assert_eq!(forget_sources(&mut s, dir, &dir.join("a.asm")), 1);
        assert_eq!(ran(&s), ["", "fw/b.ino", "fw/c.ino", "builtin:blink"]);
        // A folder takes everything in it.
        assert_eq!(forget_sources(&mut s, dir, &dir.join("fw")), 2);
        assert_eq!(ran(&s), ["", "", "", "builtin:blink"]);
        assert_eq!(s.sources.keys().collect::<Vec<_>>(), ["kept"]);
    }

    #[test]
    fn the_chips_say_which_circuit_a_source_file_belongs_to() {
        let root = scratch("code");
        let chip = |firmware: &str| ComponentKind::Mcu {
            firmware: firmware.into(),
            clock: 16e6,
            chip: Default::default(),
        };
        let mut s = Schematic::new();
        for firmware in [
            " main.asm ",
            "main.asm",
            "fw/b.ino",
            "builtin:blink",
            "x.hex",
        ] {
            s.add_component(chip(firmware), Default::default());
        }
        let circuit = root.join("a.dbr");
        let code = code_of(&s, &circuit, &root);
        assert_eq!(code.name(), "a");
        assert_eq!(code.chips.len(), 5);
        let uses: Vec<(&str, Vec<&str>)> = code
            .uses
            .iter()
            .map(|u| {
                (
                    u.name.as_str(),
                    u.chips.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            uses,
            [("fw/b.ino", vec!["U3"]), ("main.asm", vec!["U1", "U2"])]
        );
        assert!(code.use_of(&root.join("fw").join("b.ino")).is_some());
        assert!(code.use_of(&root.join("b.ino")).is_none());

        // A project reads this from the circuit files it lists.
        std::fs::create_dir_all(&root).unwrap();
        dunbrec_io::dbr::save(&s, &circuit).unwrap();
        let (mut project, _) = Project::create(&root.join("P")).unwrap();
        project.add_file(&circuit).unwrap();
        let read = project.code.iter().find(|c| c.name() == "a").unwrap();
        assert_eq!(read, &code);
        assert!(!project.lists_folder(&root.join("fw")));
        project.add_folder(&root.join("fw")).unwrap();
        assert!(project.lists_folder(&root.join("fw")));

        // A copy of its own for a shared file, without writing over any.
        std::fs::write(root.join("main.asm"), "nop\n").unwrap();
        std::fs::write(root.join("main2.asm"), "mine\n").unwrap();
        let made = copy_sources(&mut s, &root, &root, &["main.asm".to_string()]).unwrap();
        assert_eq!(made, [root.join("main3.asm")]);
        assert_eq!(s.sources["main3.asm"].text, "nop\n");
        assert!(!s.sources.contains_key("main.asm"));
        assert_eq!(code_of(&s, &circuit, &root).uses[1].name, "main3.asm");
        assert_eq!(
            std::fs::read_to_string(root.join("main2.asm")).unwrap(),
            "mine\n"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
