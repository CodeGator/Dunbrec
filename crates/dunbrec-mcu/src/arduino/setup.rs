//! Installing what [building sketches](super) needs: the `arduino-cli` tool,
//! with Windows' own package manager (`winget`), and then its AVR core, with
//! the tool itself. Only ever done when the user asks for it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::{BUILD_LOCK, find_cli};
use crate::process;

/// The longest either step may take: both download, over whatever connection
/// there is.
const STEP_LIMIT: Duration = Duration::from_secs(20 * 60);

/// The most lines kept of what a failed step printed.
const LINES_KEPT: usize = 12;

/// The commands that do by hand what [`install`] does.
pub const COMMANDS: &str = "winget install ArduinoSA.CLI\narduino-cli core install arduino:avr";

/// What is being done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Tool,
    Core,
}

/// What can be installed from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// The tool and its AVR core.
    ToolAndCore,
    /// The tool is there already: only its AVR core.
    Core,
    /// The tool is missing and there is no `winget` to get it with.
    ByHand,
}

/// `winget`, if this is a Windows that has it.
fn find_winget() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let apps = std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("Microsoft").join("WindowsApps"));
    // What is there is an "app execution alias", which cannot be opened like
    // a file: ask only whether the name exists.
    process::search_folders()
        .into_iter()
        .chain(process::full_paths(apps))
        .map(|folder| folder.join("winget.exe"))
        .find(|p| p.symlink_metadata().is_ok_and(|m| !m.is_dir()))
}

/// What [`install`] would do on this computer now.
pub fn plan() -> Plan {
    if find_cli().is_some() {
        Plan::Core
    } else if find_winget().is_some() {
        Plan::ToolAndCore
    } else {
        Plan::ByHand
    }
}

/// Install what is missing, telling `step` what is being done. Takes minutes,
/// so call it from a worker thread. Setting `cancel` stops it.
///
/// # Errors
///
/// What went wrong, in words for the user, followed by what the program that
/// failed printed.
pub fn install(cancel: &AtomicBool, step: impl Fn(Step)) -> Result<(), String> {
    // No build runs meanwhile, and closing the app waits for this to stop.
    let _one_at_a_time = BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let cli = match find_cli() {
        Some(cli) => cli,
        None => {
            step(Step::Tool);
            install_tool(cancel)?
        }
    };
    step(Step::Core);
    install_core(&cli, cancel)
}

fn install_tool(cancel: &AtomicBool) -> Result<PathBuf, String> {
    let winget = find_winget().ok_or("Windows' package manager (winget) was not found.")?;
    let mut command = process::command(winget);
    command.args([
        "install",
        "--exact",
        "--id",
        "ArduinoSA.CLI",
        "--source",
        "winget",
        "--accept-source-agreements",
        "--accept-package-agreements",
    ]);
    let (ok, log) = run(command, cancel)?;
    // `winget` also fails when there is nothing to do: what counts is whether
    // the tool is there now.
    find_cli().ok_or_else(|| {
        let what = if ok {
            "The Arduino tool was installed but cannot be found."
        } else {
            "The Arduino tool could not be installed."
        };
        failure(what, &log)
    })
}

fn install_core(cli: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let mut command = process::command(cli);
    command.args(["core", "install", "arduino:avr", "--no-color"]);
    match run(command, cancel)? {
        (true, _) => Ok(()),
        (false, log) => Err(failure(
            "The Arduino AVR support could not be installed.",
            &log,
        )),
    }
}

fn run(command: Command, cancel: &AtomicBool) -> Result<(bool, String), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("The installation was cancelled.".into());
    }
    process::run_limited(command, STEP_LIMIT, cancel).map_err(|e| match e.kind() {
        std::io::ErrorKind::Interrupted => "The installation was cancelled.".into(),
        std::io::ErrorKind::TimedOut => format!(
            "The installation had not finished after {} minutes, and was stopped.",
            STEP_LIMIT.as_secs() / 60
        ),
        _ => format!("A program could not be run: {e}"),
    })
}

/// `what` went wrong, with the end of what was printed. Progress bars, which
/// redraw one line again and again, are left out.
fn failure(what: &str, log: &str) -> String {
    let lines: Vec<&str> = log
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|l| l.chars().any(char::is_alphabetic) && !l.contains(['█', '▒']))
        .collect();
    let from = lines.len().saturating_sub(LINES_KEPT);
    format!("{what}\n{}", lines[from..].join("\n"))
        .trim_end()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_keeps_the_end_of_the_log_without_progress_bars() {
        let mut log = String::from("first line\r\n  -\r  \\\r  ███▒▒ 3 MB / 9 MB\r\n");
        for i in 0..20 {
            log.push_str(&format!("line {i}\n"));
        }
        let said = failure("It failed.", &log);
        assert!(said.starts_with("It failed.\nline 8\n"), "{said}");
        assert!(said.ends_with("line 19"), "{said}");
        assert_eq!(failure("It failed.", " \r\n"), "It failed.");
    }

    #[test]
    fn a_cancelled_step_runs_nothing() {
        let cancel = AtomicBool::new(true);
        let e = run(process::command("no/such/program"), &cancel).unwrap_err();
        assert!(e.contains("cancelled"), "{e}");
    }

    /// Looks only: installs nothing.
    #[test]
    fn the_plan_agrees_with_what_is_installed() {
        assert_eq!(plan() == Plan::Core, find_cli().is_some());
        eprintln!("plan: {:?}, winget: {:?}", plan(), find_winget());
    }
}
