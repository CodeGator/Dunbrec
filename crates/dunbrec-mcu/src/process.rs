//! Finding and running other programs.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::{Child, Command};

/// The folders of the search path (`PATH`). Only full paths: an empty or
/// relative entry would have programs looked for in whatever folder happens to
/// be current, where anything may have been put.
pub fn search_folders() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    full_paths(std::env::split_paths(&path))
}

/// Those of `folders` that are full paths.
pub fn full_paths(folders: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    folders.into_iter().filter(|f| f.is_absolute()).collect()
}

/// A command for `program` which, on Windows, opens no console window over a
/// graphical program.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

/// Stop `child` and, on Windows, the programs it started, which would
/// otherwise go on running.
pub fn stop(child: &mut Child) {
    #[cfg(windows)]
    if let Some(system) = std::env::var_os("SystemRoot") {
        let taskkill = PathBuf::from(system).join("System32").join("taskkill.exe");
        let _ = command(taskkill)
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_relative_search_folders_are_skipped() {
        let full = std::env::temp_dir();
        let listed = ["", ".", "tools", "..\\bin"].map(PathBuf::from);
        let kept = full_paths(listed.into_iter().chain([full.clone()]));
        assert_eq!(kept, [full]);
        assert!(search_folders().iter().all(|f| f.is_absolute()));
    }
}
