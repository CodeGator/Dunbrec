//! Writing a file so that it is never left half-written.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Make `path` hold `contents`. They are written to a new file beside it,
/// flushed to the disk, and that file is then renamed over `path`: whatever
/// goes wrong, `path` holds all of the old contents or all of the new.
///
/// A read-only file is not replaced. A link at `path` is replaced itself, not
/// written through.
///
/// # Errors
///
/// If the file is read-only, or the new one cannot be made, written or renamed
/// over it. `path` is then as it was.
pub fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    let path = path.as_ref();
    // Renaming over a file can succeed where writing into it would not.
    let old = fs::metadata(path).ok().map(|m| m.permissions());
    if old.as_ref().is_some_and(fs::Permissions::readonly) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the file is read-only",
        ));
    }
    let (temp, mut file) = new_beside(path)?;
    let written = file
        .write_all(contents.as_ref())
        .and_then(|()| match old {
            Some(permissions) => file.set_permissions(permissions),
            None => Ok(()),
        })
        .and_then(|()| file.sync_all());
    drop(file);
    let done = written.and_then(|()| replace(&temp, path));
    if done.is_err() {
        // The failure is what matters, not whether this tidying works.
        let _ = fs::remove_file(&temp);
    }
    done
}

/// A new file in the folder of `path`, under a name nothing there has.
fn new_beside(path: &Path) -> io::Result<(PathBuf, File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_file_name(format!(".dunbrec-{}-{n}.tmp", std::process::id()));
        match File::create_new(&temp) {
            Ok(file) => return Ok((temp, file)),
            // Left by an earlier run: never write over it.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

/// Rename `from` over `to`. On Windows another program (a virus scanner, a
/// file synchroniser) may have `to` open for a moment, which refuses the
/// rename, so it is tried again for about half a second.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let mut wait = Duration::from_millis(10);
    loop {
        match fs::rename(from, to) {
            Err(e) if in_use(&e) && wait <= Duration::from_millis(320) => {
                std::thread::sleep(wait);
                wait *= 2;
            }
            result => return result,
        }
    }
}

/// Whether `e` may be another program holding the file: access denied, a
/// sharing violation or a lock violation.
fn in_use(e: &io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty folder for one test.
    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dunbrec-safe-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn makes_and_replaces_a_file_leaving_nothing_else() {
        let dir = folder("replace");
        let path = dir.join("a.asm");
        write(&path, "first, and longer").unwrap();
        write(&path, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        assert_eq!(names(&dir), ["a.asm"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn files_that_look_temporary_are_left_alone() {
        let dir = folder("taken");
        // The names about to be used, whatever the counter has reached.
        let mine: Vec<PathBuf> = (0..200)
            .map(|n| dir.join(format!(".dunbrec-{}-{n}.tmp", std::process::id())))
            .collect();
        for path in &mine {
            fs::write(path, "not to be touched").unwrap();
        }
        write(dir.join("a.asm"), "new").unwrap();
        for path in &mine {
            assert_eq!(fs::read_to_string(path).unwrap(), "not to be touched");
        }
        assert_eq!(names(&dir).len(), mine.len() + 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_read_only_file_is_not_replaced() {
        let dir = folder("readonly");
        let path = dir.join("a.asm");
        fs::write(&path, "old").unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions.clone()).unwrap();
        assert!(write(&path, "new").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(names(&dir), ["a.asm"]);
        #[allow(clippy::permissions_set_readonly_false)] // a scratch file
        permissions.set_readonly(false);
        fs::set_permissions(&path, permissions).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failure_leaves_no_temporary_file() {
        let dir = folder("failure");
        // A folder cannot be replaced by a file.
        let path = dir.join("taken");
        fs::create_dir(&path).unwrap();
        assert!(write(&path, "new").is_err());
        assert_eq!(names(&dir), ["taken"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Open `path` as a program that will not have it replaced meanwhile.
    #[cfg(windows)]
    fn hold(path: &Path) -> File {
        use std::os::windows::fs::OpenOptionsExt;
        // Others may read and write it, but not rename or delete it.
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(path)
            .unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_keeps_its_old_contents() {
        let dir = folder("held");
        let path = dir.join("a.asm");
        fs::write(&path, "old").unwrap();
        let held = hold(&path);
        assert!(write(&path, "new").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        drop(held);
        assert_eq!(names(&dir), ["a.asm"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_only_for_a_moment_is_replaced() {
        let dir = folder("moment");
        let path = dir.join("a.asm");
        fs::write(&path, "old").unwrap();
        let held = hold(&path);
        let letting_go = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            drop(held);
        });
        write(&path, "new").unwrap();
        letting_go.join().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        fs::remove_dir_all(&dir).unwrap();
    }
}
