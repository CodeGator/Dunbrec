//! Copies of unsaved work, kept so that a crash or a power cut does not lose
//! it. No user interface here.
//!
//! Each running Dunbrec has a folder of its own under the recovery folder, and
//! holds a lock on a file in it for as long as it runs. One file in the folder
//! is the copy of one open circuit or program file with unsaved changes. A
//! folder whose lock can be taken belonged to a Dunbrec that stopped without
//! saying goodbye: its copies are offered to the user.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use dunbrec_core::SourceFile;
use serde::{Deserialize, Serialize};

use crate::project::path_eq;

/// The file a running Dunbrec holds locked in its folder.
const LOCK: &str = "lock";
/// What the copies are called after their number.
const EXTENSION: &str = "copy";

/// An open circuit or program file with its unsaved changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Snapshot {
    /// The project file it was open in.
    pub project: PathBuf,
    /// Its own file, if it has one.
    pub path: Option<PathBuf>,
    /// For a program file open by itself: its name.
    pub program: Option<String>,
    /// What it is called while it has no file.
    pub title: Option<String>,
    /// What its tab showed.
    pub name: String,
    /// The circuit, as the text of a circuit file.
    pub circuit: String,
    /// The texts of its program files, which a circuit file does not hold.
    pub sources: BTreeMap<String, SourceFile>,
    /// Those of them that have no file yet.
    pub unwritten: BTreeSet<String>,
    /// What each program file held when last read or written, so that changes
    /// made by other programs are still noticed on saving.
    pub seen: Vec<(PathBuf, Option<String>)>,
    /// When its file was last changed, and how long it was.
    pub file: Option<(SystemTime, u64)>,
}

/// A copy left by a Dunbrec that stopped without saving.
#[derive(Debug)]
pub(crate) struct Left {
    pub snapshot: Snapshot,
    /// The copy's own file.
    copy: PathBuf,
    written: SystemTime,
    /// Held so that no other Dunbrec offers the same copy meanwhile.
    _claim: Rc<File>,
}

#[derive(Debug)]
struct Session {
    dir: PathBuf,
    _lock: File,
}

/// This Dunbrec's copies, and the way to those of earlier ones.
#[derive(Debug, Default)]
pub(crate) struct Recovery {
    /// The recovery folder; `None` keeps no copies.
    base: Option<PathBuf>,
    /// Made when the first copy is.
    session: Option<Session>,
    /// What each copy holds, by the circuit's id.
    kept: BTreeMap<u32, Snapshot>,
}

impl Recovery {
    /// Keep copies under `base`.
    pub(crate) fn new(base: Option<PathBuf>) -> Self {
        Self {
            base,
            ..Self::default()
        }
    }

    pub(crate) fn is_on(&self) -> bool {
        self.base.is_some()
    }

    /// Whether the circuit `id` has a copy.
    pub(crate) fn has(&self, id: u32) -> bool {
        self.kept.contains_key(&id)
    }

    /// Make the copy of the circuit `id` hold `snapshot`. Nothing is written
    /// if it does already.
    pub(crate) fn keep(&mut self, id: u32, snapshot: Snapshot) -> io::Result<()> {
        if self.base.is_none() || self.kept.get(&id) == Some(&snapshot) {
            return Ok(());
        }
        let text = ron::to_string(&snapshot).map_err(io::Error::other)?;
        let path = self.session()?.join(format!("{id}.{EXTENSION}"));
        dunbrec_io::safe::write(path, text)?;
        self.kept.insert(id, snapshot);
        Ok(())
    }

    /// Delete the copies of circuits other than `wanted`: those that were
    /// saved, or closed by choice.
    pub(crate) fn retain(&mut self, wanted: &[u32]) {
        let Some(session) = &self.session else {
            return;
        };
        self.kept.retain(|id, _| {
            // One that cannot be deleted now is tried again.
            wanted.contains(id)
                || fs::remove_file(session.dir.join(format!("{id}.{EXTENSION}")))
                    .is_err_and(|e| e.kind() != io::ErrorKind::NotFound)
        });
    }

    /// Dunbrec is closing as it should: its copies are no longer wanted.
    pub(crate) fn end(&mut self) {
        if let Some(Session { dir, _lock }) = self.session.take() {
            drop(_lock);
            // Nothing can be done about a failure on the way out.
            let _ = fs::remove_dir_all(dir);
        }
        self.kept.clear();
    }

    /// The folder of this session, made and locked if need be.
    fn session(&mut self) -> io::Result<&Path> {
        if self.session.is_none() {
            let base = self.base.as_ref().ok_or(io::ErrorKind::Unsupported)?;
            let started = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default();
            let dir = base.join(format!("{}-{}", std::process::id(), started.as_nanos()));
            fs::create_dir_all(&dir)?;
            let lock = File::create(dir.join(LOCK))?;
            lock.try_lock().map_err(io::Error::from)?;
            self.session = Some(Session { dir, _lock: lock });
        }
        match &self.session {
            Some(session) => Ok(&session.dir),
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }

    /// The copies left behind for the project `project`, the newest only of
    /// each file, in the order of their names. Folders with no copy in them
    /// are tidied away. A copy that cannot be read (from a newer Dunbrec,
    /// say) is left where it is.
    pub(crate) fn left_for(&self, project: &Path) -> Vec<Left> {
        let Some(entries) = self.base.as_ref().and_then(|b| fs::read_dir(b).ok()) else {
            return Vec::new();
        };
        let own = self.session.as_ref().map(|s| s.dir.clone());
        let mut found = Vec::new();
        for dir in entries.flatten().map(|e| e.path()) {
            if Some(&dir) == own.as_ref() {
                continue;
            }
            // Taking the lock fails while its Dunbrec runs.
            let Ok(lock) = File::options().write(true).open(dir.join(LOCK)) else {
                continue;
            };
            if lock.try_lock().is_err() {
                continue;
            }
            let claim = Rc::new(lock);
            let copies: Vec<PathBuf> = fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == EXTENSION))
                .collect();
            if copies.is_empty() {
                drop(claim);
                // Tidying only: it does not matter if it fails.
                let _ = fs::remove_dir_all(&dir);
                continue;
            }
            for copy in copies {
                let Some(snapshot) = fs::read_to_string(&copy)
                    .ok()
                    .and_then(|t| ron::from_str::<Snapshot>(&t).ok())
                else {
                    continue;
                };
                if !path_eq(&snapshot.project, project) {
                    continue;
                }
                let written = fs::metadata(&copy)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                found.push(Left {
                    snapshot,
                    copy,
                    written,
                    _claim: claim.clone(),
                });
            }
        }
        found.sort_by_key(|l| std::cmp::Reverse(l.written));
        let mut newest: Vec<Left> = Vec::new();
        for left in found {
            let older = left.snapshot.path.as_ref().is_some_and(|path| {
                newest
                    .iter()
                    .any(|n| n.snapshot.path.as_ref().is_some_and(|p| path_eq(p, path)))
            });
            if !older {
                newest.push(left);
            }
        }
        newest.sort_by(|a, b| a.snapshot.name.cmp(&b.snapshot.name));
        newest
    }
}

/// Delete a copy that was left behind: it was restored, or is not wanted.
pub(crate) fn discard(left: &Left) -> io::Result<()> {
    fs::remove_file(&left.copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("dunbrec-recovery-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn snapshot(project: &str, name: &str) -> Snapshot {
        Snapshot {
            project: project.into(),
            path: Some(format!("{name}.dbr").into()),
            program: None,
            title: None,
            name: name.into(),
            circuit: "text".into(),
            sources: BTreeMap::new(),
            unwritten: BTreeSet::new(),
            seen: vec![("a.ino".into(), None)],
            file: Some((SystemTime::UNIX_EPOCH, 3)),
        }
    }

    fn names(left: &[Left]) -> Vec<&str> {
        left.iter().map(|l| l.snapshot.name.as_str()).collect()
    }

    #[test]
    fn copies_are_offered_only_once_their_dunbrec_has_gone() {
        let base = folder("gone");
        let mut first = Recovery::new(Some(base.clone()));
        first.keep(1, snapshot("p.dbrproj", "B")).unwrap();
        first.keep(2, snapshot("p.dbrproj", "A")).unwrap();
        first.keep(3, snapshot("other.dbrproj", "C")).unwrap();
        let second = Recovery::new(Some(base.clone()));
        let project = Path::new("p.dbrproj");
        assert!(second.left_for(project).is_empty(), "still running");
        // A crash: the lock goes, the files stay.
        drop(first);
        let left = second.left_for(project);
        assert_eq!(names(&left), ["A", "B"]);
        assert_eq!(left[0].snapshot, snapshot("p.dbrproj", "A"));
        // No one else is offered them while the question is up.
        let third = Recovery::new(Some(base.clone()));
        assert!(third.left_for(project).is_empty());
        discard(&left[0]).unwrap();
        drop(left);
        assert_eq!(names(&third.left_for(project)), ["B"]);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn saving_or_closing_properly_leaves_nothing_to_offer() {
        let base = folder("clean");
        let project = Path::new("p.dbrproj");
        let mut first = Recovery::new(Some(base.clone()));
        first.keep(1, snapshot("p.dbrproj", "A")).unwrap();
        first.keep(2, snapshot("p.dbrproj", "B")).unwrap();
        first.retain(&[2]);
        assert!(!first.has(1) && first.has(2));
        drop(first);
        let second = Recovery::new(Some(base.clone()));
        assert_eq!(names(&second.left_for(project)), ["B"]);
        let mut third = Recovery::new(Some(base.clone()));
        third.keep(1, snapshot("p.dbrproj", "C")).unwrap();
        third.end();
        assert_eq!(names(&second.left_for(project)), ["B"]);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn an_unreadable_copy_is_left_alone_and_an_older_one_waits() {
        let base = folder("older");
        let project = Path::new("p.dbrproj");
        let mut old = Recovery::new(Some(base.clone()));
        old.keep(1, snapshot("p.dbrproj", "A")).unwrap();
        let dir = old.session.as_ref().unwrap().dir.clone();
        fs::write(dir.join("9.copy"), "from the future").unwrap();
        drop(old);
        std::thread::sleep(std::time::Duration::from_millis(30));
        let mut new = Recovery::new(Some(base.clone()));
        let mut newer = snapshot("p.dbrproj", "A");
        newer.circuit = "newer".into();
        new.keep(1, newer).unwrap();
        drop(new);
        let looking = Recovery::new(Some(base.clone()));
        let left = looking.left_for(project);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].snapshot.circuit, "newer");
        discard(&left[0]).unwrap();
        drop(left);
        assert_eq!(looking.left_for(project)[0].snapshot.circuit, "text");
        assert!(dir.join("9.copy").exists());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn with_no_folder_nothing_is_kept() {
        let mut off = Recovery::default();
        off.keep(1, snapshot("p.dbrproj", "A")).unwrap();
        assert!(!off.is_on() && !off.has(1));
        assert!(off.left_for(Path::new("p.dbrproj")).is_empty());
    }
}
