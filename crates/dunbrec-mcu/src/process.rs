//! Finding and running other programs.

use std::ffi::OsStr;
use std::io::{ErrorKind, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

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

/// Run `command` to its end: whether it succeeded, and what it printed, its
/// errors after the rest. One still going after `limit` is stopped, with the
/// programs it started, and the error is `TimedOut`; once `cancel` says so it
/// is stopped likewise, with `Interrupted`.
///
/// # Errors
///
/// If the program cannot be started or waited for, runs past `limit`
/// (`TimedOut`) or is cancelled (`Interrupted`).
pub fn run_limited(
    mut command: Command,
    limit: Duration,
    cancel: &AtomicBool,
) -> std::io::Result<(bool, String)> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // Each pipe is read on a thread of its own, so that neither fills up.
    let printed = child.stdout.take().map(read_all);
    let complained = child.stderr.take().map(read_all);
    let deadline = Instant::now() + limit;
    let too_long = || std::io::Error::from(ErrorKind::TimedOut);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.load(Ordering::Relaxed) {
            stop(&mut child);
            return Err(ErrorKind::Interrupted.into());
        }
        if Instant::now() >= deadline {
            stop(&mut child);
            return Err(too_long());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut log = String::new();
    for pipe in [printed, complained].into_iter().flatten() {
        // A program it left running could hold a pipe open.
        let left = deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_secs(5));
        let bytes = pipe.recv_timeout(left).map_err(|_| too_long())?;
        log.push_str(&String::from_utf8_lossy(&bytes));
    }
    Ok((status.success(), log))
}

/// The most kept of what a program prints (bytes).
const MOST_PRINTED: u64 = 4 << 20;

/// What `pipe` gives, sent once it closes: the first [`MOST_PRINTED`] bytes,
/// the rest being read and let go.
pub fn read_all(mut pipe: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = (&mut pipe).take(MOST_PRINTED).read_to_end(&mut all);
        let _ = std::io::copy(&mut pipe, &mut std::io::sink());
        let _ = tx.send(all);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that takes half a minute, on Windows.
    #[cfg(windows)]
    fn slow() -> Command {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let mut c = command(system.join("System32").join("ping.exe"));
        c.args(["-n", "30", "127.0.0.1"]);
        c
    }

    #[cfg(windows)]
    #[test]
    fn a_program_is_stopped_when_its_time_is_up_or_it_is_not_wanted() {
        let begun = Instant::now();
        let never = AtomicBool::new(false);
        let late = run_limited(slow(), Duration::from_millis(300), &never).unwrap_err();
        assert_eq!(late.kind(), ErrorKind::TimedOut);
        let cancel = AtomicBool::new(true);
        let dropped = run_limited(slow(), Duration::from_secs(60), &cancel).unwrap_err();
        assert_eq!(dropped.kind(), ErrorKind::Interrupted);
        assert!(begun.elapsed() < Duration::from_secs(15));
    }

    #[test]
    fn empty_and_relative_search_folders_are_skipped() {
        let full = std::env::temp_dir();
        let listed = ["", ".", "tools", "..\\bin"].map(PathBuf::from);
        let kept = full_paths(listed.into_iter().chain([full.clone()]));
        assert_eq!(kept, [full]);
        assert!(search_folders().iter().all(|f| f.is_absolute()));
    }
}
