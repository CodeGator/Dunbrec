//! Which paths named inside a file Dunbrec will act on.
//!
//! A circuit or project file may come from anyone, and the paths it holds
//! must not reach the rest of the computer. So:
//!
//! - a chip's source file is read and written only inside the open project's
//!   folder;
//! - a path to another computer or a device is not followed unless it is
//!   inside that folder;
//! - nothing outside that folder is deleted.
//!
//! The rule for what a chip runs is applied where the file is read, by
//! [`Files`], which is the only thing that reads it for the simulator. The
//! netlist is also cleared of refused programs, so that Checks says why.
//!
//! Paths are judged as written, before the disk is touched: merely asking
//! whether `\\server\share\x` exists makes Windows contact the server.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use dunbrec_core::files::read_text;
use dunbrec_core::{
    ComponentKind, Diagnostic, Netlist, SOURCE_PREFIX, SourceFile, source_language_of,
};
use dunbrec_mcu::firmware::{BUILTIN_PREFIX, FileError, FirmwareFiles};

use crate::project::{normalize, strip_prefix_ci};

/// True for a path to another computer or to a device: `\\server\share`,
/// `\\.\pipe`, `\??\`, with slashes either way.
pub(crate) fn is_remote(path: &str) -> bool {
    let mut start = path.chars();
    let slash = |c: char| c == '\\' || c == '/';
    matches!(
        (start.next(), start.next()),
        (Some(a), Some(b)) if slash(a) && (slash(b) || b == '?')
    )
}

/// True if `path` is inside the folder `root` (and is not the folder itself)
/// by a plain route: every name below it is one Windows takes as written,
/// and none of them is a link, which could lead anywhere.
pub(crate) fn inside(root: &Path, path: &Path) -> bool {
    // An empty or relative folder would take almost anything to be inside.
    if !root.is_absolute() {
        return false;
    }
    let (root, path) = (normalize(root), normalize(path));
    let Some(below) = strip_prefix_ci(&path, &root) else {
        return false;
    };
    let mut reached = root;
    let mut any = false;
    for part in below.components() {
        let Component::Normal(name) = part else {
            return false;
        };
        let text = name.to_string_lossy();
        // A colon names a hidden stream; Windows drops a final dot or space.
        if text.contains(':') || text.ends_with(['.', ' ']) {
            return false;
        }
        reached.push(name);
        if std::fs::symlink_metadata(&reached).is_ok_and(|m| m.file_type().is_symlink()) {
            return false;
        }
        any = true;
    }
    any
}

/// A source file, named here as the circuit names it, that is not inside the
/// open project's folder.
#[derive(Debug, thiserror::Error)]
#[error(
    "“{0}” is outside the project folder, so it was not used. Copy the file into \
     the project, and keep the circuit there too."
)]
pub(crate) struct OutsideProject(pub String);

/// Where the source file `name` of a circuit in the folder `dir` is, if it
/// may be used with the project in `root`; otherwise why not.
/// `root` is empty while no project is open, and then nothing is inside it.
pub(crate) fn source_path(root: &Path, dir: &Path, name: &str) -> Result<PathBuf, OutsideProject> {
    let path = normalize(&dir.join(name));
    if inside(root, &path) {
        Ok(path)
    } else {
        Err(OutsideProject(name.to_string()))
    }
}

/// Why a chip may not run `firmware`: `Some(true)` if it is on another
/// computer or a device, `Some(false)` if it is a source file outside the
/// project. `open` holds the sources the circuit already has in memory.
fn refusal(
    firmware: &str,
    root: &Path,
    dir: Option<&Path>,
    open: &BTreeMap<String, SourceFile>,
) -> Option<bool> {
    let name = firmware.trim();
    if name.is_empty() || name.starts_with(BUILTIN_PREFIX) || name.starts_with(SOURCE_PREFIX) {
        return None;
    }
    let path = dir.map_or_else(|| PathBuf::from(name), |dir| dir.join(name));
    let remote = is_remote(&path.to_string_lossy());
    if source_language_of(name).is_some() {
        // One in memory is not read from anywhere.
        let may =
            open.contains_key(name) || dir.is_some_and(|dir| source_path(root, dir, name).is_ok());
        return (!may).then_some(remote);
    }
    // A compiled image chosen from elsewhere on this computer is fine.
    let may = !remote || inside(root, &path);
    (!may).then_some(true)
}

/// Reads what the chips of one circuit may run, for the project in `root`
/// and the circuit in the folder `dir`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Files {
    root: PathBuf,
    dir: Option<PathBuf>,
}

impl Files {
    pub(crate) fn new(root: impl Into<PathBuf>, dir: Option<PathBuf>) -> Self {
        Self {
            root: root.into(),
            dir,
        }
    }
}

impl FirmwareFiles for Files {
    fn read(&self, name: &str, limit: u64) -> Result<String, FileError> {
        let (name, dir) = (name.trim(), self.dir.as_deref());
        // What the circuit holds in memory is not asked for here.
        if let Some(remote) = refusal(name, &self.root, dir, &BTreeMap::new()) {
            return Err(if remote {
                FileError::Remote(name.to_string())
            } else {
                FileError::Outside(name.to_string())
            });
        }
        let path = dir.map_or_else(|| PathBuf::from(name), |dir| dir.join(name));
        // A source file is read where it was judged to be.
        let path = if source_language_of(name).is_some() {
            normalize(&path)
        } else {
            path
        };
        read_text(&path, limit).map_err(|e| FileError::Unreadable {
            name: path.display().to_string(),
            kind: e.kind(),
            why: e.to_string(),
        })
    }
}

/// Take from the netlist every program a chip may not run, saying so under
/// Checks, so that nothing built from it reads the file.
pub(crate) fn confine(netlist: &mut Netlist, root: &Path, dir: Option<&Path>) {
    for element in &mut netlist.elements {
        let ComponentKind::Mcu { firmware, .. } = &mut element.kind else {
            continue;
        };
        if let Some(remote) = refusal(firmware, root, dir, &netlist.sources) {
            netlist.diagnostics.push(Diagnostic::FirmwareRefused {
                component: element.component,
                firmware: std::mem::take(firmware),
                remote,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dunbrec-fence-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn other_computers_and_devices_are_known() {
        for path in [
            r"\\server\share\x.ino",
            "//server/share/x.ino",
            r"\/server/share",
            r"\\.\pipe\x",
            r"\\?\C:\x",
            r"\??\C:\x",
        ] {
            assert!(is_remote(path), "{path}");
        }
        for path in ["x.ino", "../x.ino", r"C:\x.ino", r"\x.ino", "/home/x", ""] {
            assert!(!is_remote(path), "{path}");
        }
    }

    #[test]
    fn only_plain_paths_below_the_folder_are_inside() {
        let root = scratch("inside").join("project");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let ok = |p: &str| inside(&root, &root.join(p));
        assert!(ok("a.ino") && ok("sub/a.ino") && ok("sub/../a.ino") && ok("new/deep/a.ino"));
        for p in [
            "",
            "sub/..",
            "..",
            "../a.ino",
            "sub/../../a.ino",
            "../project2/a.ino",
        ] {
            assert!(!ok(p), "{p}");
        }
        let elsewhere = root.parent().unwrap().join("a.ino");
        assert!(!inside(&root, &elsewhere));
        assert!(!inside(&root, Path::new(r"\\server\share\a.ino")));
        // No folder at all lets nothing in.
        assert!(!inside(Path::new(""), &root.join("a.ino")));
        assert!(!inside(Path::new("project"), Path::new("project/a.ino")));
        if cfg!(windows) {
            for p in ["a.ino:stream.ino", ".. /a.ino", "sub./a.ino"] {
                assert!(!ok(p), "{p}");
            }
        }
        std::fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_refused_file_is_not_read_even_if_asked_for() {
        let base = scratch("files");
        let root = base.join("project");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("in.asm"), "nop").unwrap();
        std::fs::write(base.join("out.asm"), "nop").unwrap();
        std::fs::write(base.join("out.hex"), ":00000001FF").unwrap();
        let files = Files::new(&root, Some(root.clone()));
        assert_eq!(files.read("in.asm", 100).unwrap(), "nop");
        // There is a file there, and it is not given.
        let refused = |name: &str| files.read(name, 100).unwrap_err();
        assert_eq!(
            refused("../out.asm"),
            FileError::Outside("../out.asm".into())
        );
        let absolute = base.join("out.asm");
        assert!(matches!(
            refused(absolute.to_str().unwrap()),
            FileError::Outside(_)
        ));
        for name in [r"\\server\share\x.hex", r"\\server\share\x.ino"] {
            assert_eq!(refused(name), FileError::Remote(name.into()));
        }
        // A compiled image from elsewhere on this computer is fine.
        assert!(files.read("../out.hex", 100).is_ok());
        // With no project and no file, no source is read at all.
        let nowhere = Files::default();
        assert!(nowhere.read("in.asm", 100).is_err());
        assert!(matches!(
            files.read("in.asm", 2),
            Err(FileError::Unreadable { .. })
        ));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_program_from_outside_is_refused() {
        let root = scratch("refusal").join("project");
        std::fs::create_dir_all(&root).unwrap();
        let sub = root.join("sub");
        let none = BTreeMap::new();
        let at = |name: &str| refusal(name, &root, Some(&sub), &none);
        // Inside the project, from a circuit in a folder of it.
        assert_eq!(at("a.ino"), None);
        assert_eq!(at("../shared.asm"), None);
        for fine in [
            "",
            "builtin:blink",
            "source:old",
            "image.hex",
            "../../x.hex",
        ] {
            assert_eq!(at(fine), None, "{fine}");
        }
        assert_eq!(at("../../outside.ino"), Some(false));
        assert_eq!(at(r"C:\other\x.cpp"), Some(false));
        assert_eq!(at(r"\\server\share\x.ino"), Some(true));
        assert_eq!(at(r"\\server\share\x.hex"), Some(true));
        // A circuit with no file reads nothing, but runs what it holds.
        assert_eq!(refusal("a.ino", &root, None, &none), Some(false));
        let held = BTreeMap::from([(
            "a.ino".to_string(),
            SourceFile {
                language: dunbrec_core::SourceLanguage::Cpp,
                text: String::new(),
            },
        )]);
        assert_eq!(refusal("a.ino", Path::new(""), None, &held), None);
        std::fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }
}
