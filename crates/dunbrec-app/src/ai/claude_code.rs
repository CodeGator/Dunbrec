//! Claude Code as a provider: the program installed on this computer is run
//! once for each question, signed in however its user signed it in. Dunbrec
//! never sees or changes the sign-in.
//!
//! It is run to talk and nothing else: no tools, none of the user's add-ons,
//! project instructions or connected services, and no saved conversation. It
//! starts in an empty folder of its own. The instructions go in a file there,
//! and the conversation on its standard input.
//!
//! Claude Code reads and sends a file whose path follows an `@` in what is
//! typed to it, tools or no tools, so every `@` typed to it is followed by an
//! invisible character ([`BREAK`]), which is taken out of the reply again.

use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

use dunbrec_mcu::process;
use serde_json::Value;

use super::{ChatMessage, Delta, Event, Request, Role, SILENCE, TICK};

/// The model names offered in Preferences.
pub(crate) const MODELS: [&str; 3] = ["sonnet", "opus", "haiku"];
pub(crate) const DEFAULT_MODEL: &str = MODELS[0];

const NOT_FOUND: &str = "Claude Code was not found on this computer. Install it, sign in, \
                         then press Test connection in Preferences.";
const NOT_SIGNED_IN: &str = "Claude Code is not signed in. Run “claude” in a terminal and \
                             type /login.";

/// The longest wait to hear whether Claude Code is signed in.
const STATUS_LIMIT: Duration = Duration::from_secs(30);

/// Zero-width space.
const BREAK: char = '\u{200b}';
/// Claude Code's program, if it is installed.
pub(crate) fn find() -> Option<PathBuf> {
    let mut folders = process::search_folders();
    // Where its installers put it, in case the search path lacks it.
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        folders.push(PathBuf::from(home).join(".local").join("bin"));
    }
    if let Some(data) = std::env::var_os("APPDATA") {
        folders.push(PathBuf::from(data).join("npm"));
    }
    find_in(&process::full_paths(folders))
}

/// The first of `folders` that holds Claude Code, and the program there.
fn find_in(folders: &[PathBuf]) -> Option<PathBuf> {
    let program = format!("claude{}", std::env::consts::EXE_SUFFIX);
    folders.iter().find_map(|folder| {
        let direct = folder.join(&program);
        if direct.is_file() {
            return Some(direct);
        }
        // npm on Windows leaves a script here that starts the program. The
        // program is run itself, so that no command shell reads the options.
        let behind = folder
            .join("node_modules")
            .join("@anthropic-ai")
            .join("claude-code")
            .join("bin")
            .join(&program);
        (folder.join("claude.cmd").is_file() && behind.is_file()).then_some(behind)
    })
}

/// The questions Claude Code is answering, so that closing Dunbrec can stop
/// them all.
#[derive(Default)]
struct Sessions {
    closing: AtomicBool,
    running: AtomicU32,
}

/// One question, counted until dropped.
struct Session<'a>(&'a Sessions);

impl Sessions {
    fn begin(&self) -> Session<'_> {
        self.running.fetch_add(1, Ordering::SeqCst);
        Session(self)
    }

    fn closing(&self) -> bool {
        self.closing.load(Ordering::SeqCst)
    }

    /// What [`closing`](Self::closing) reads, to hand to a program being run.
    fn closing_flag(&self) -> &AtomicBool {
        &self.closing
    }

    /// Tell every question to stop, and wait up to `wait` for them to.
    fn close(&self, wait: Duration) {
        self.closing.store(true, Ordering::SeqCst);
        let end = Instant::now() + wait;
        while self.running.load(Ordering::SeqCst) > 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        self.0.running.fetch_sub(1, Ordering::SeqCst);
    }
}

static SESSIONS: Sessions = Sessions {
    closing: AtomicBool::new(false),
    running: AtomicU32::new(0),
};

/// Stop Claude Code and remove what it was given, before Dunbrec ends: waits a
/// moment for that to be done.
pub(crate) fn close() {
    SESSIONS.close(Duration::from_secs(5));
}

/// How the name of every working folder starts.
const FOLDER_PREFIX: &str = "dunbrec-assistant-";
/// A working folder this old was left behind: no question lasts so long.
const LEFT_BEHIND: Duration = Duration::from_secs(24 * 60 * 60);

/// Remove the working folders that earlier runs left in the temporary folder
/// (a crash, a computer switched off), which hold what was asked.
pub(crate) fn tidy() {
    remove_left_behind(&std::env::temp_dir(), SystemTime::now());
}

/// Remove the working folders in `dir` that are old at the time `now`.
fn remove_left_behind(dir: &Path, now: SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry
            .file_name()
            .to_string_lossy()
            .starts_with(FOLDER_PREFIX);
        // Not through a link, which could lead anywhere.
        let folder = entry.file_type().is_ok_and(|t| t.is_dir());
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|then| now.duration_since(then).is_ok_and(|age| age > LEFT_BEHIND));
        if ours && folder && old {
            // What cannot be removed now is tried again next time.
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// A new empty folder to run in, removed when dropped.
struct WorkFolder(PathBuf);

impl WorkFolder {
    fn new() -> Result<WorkFolder, String> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "{FOLDER_PREFIX}{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        // Left over from an earlier run that had the same number.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)
            .map_err(|e| format!("Could not make a folder for Claude Code: {e}"))?;
        Ok(WorkFolder(path))
    }
}

impl Drop for WorkFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn command(program: &Path, folder: &Path) -> Command {
    let mut command = process::command(program);
    command.current_dir(folder);
    command
}

/// The options for one question.
fn options(model: &str, instructions: &Path) -> Vec<OsString> {
    let mut all: Vec<OsString> = [
        "--print",
        // None of the user's add-ons, instructions, hooks or services.
        "--safe-mode",
        "--strict-mcp-config",
        "--disable-slash-commands",
        // No tools at all: it can only talk.
        "--tools",
        "",
        "--no-session-persistence",
        // The reply a line at a time, as it is written.
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--model",
        model.trim(),
        "--system-prompt-file",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    all.push(OsStr::new(instructions).to_os_string());
    all
}

/// The conversation as the one text Claude Code takes.
fn typed(messages: &[ChatMessage]) -> String {
    let text = match messages {
        [only] => only.text.clone(),
        _ => {
            let mut all = String::from(
                "This is our conversation so far. Reply to my last message only, \
                 without these tags.\n",
            );
            for m in messages {
                let who = match m.role {
                    Role::User => "user",
                    Role::Assistant => "assistant",
                };
                all.push_str(&format!("\n<{who}>\n{}\n</{who}>\n", m.text));
            }
            all
        }
    };
    text.replace('@', &format!("@{BREAK}"))
}

/// One line of the reply: a JSON object per line.
fn parse_line(line: &str) -> Delta {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Delta::Nothing;
    };
    match v.get("type").and_then(Value::as_str) {
        Some("stream_event") => match v.pointer("/event/delta/text").and_then(Value::as_str) {
            Some(t) => {
                let t = t.replace(BREAK, "");
                if t.is_empty() {
                    Delta::Nothing
                } else {
                    Delta::Text(t)
                }
            }
            None => Delta::Nothing,
        },
        // The end, whether it went well or not.
        Some("result") => {
            if v.get("is_error").and_then(Value::as_bool) != Some(true) {
                return Delta::Finished;
            }
            let said = v.get("result").and_then(Value::as_str).unwrap_or("");
            Delta::Error(if said.starts_with("Not logged in") {
                NOT_SIGNED_IN.into()
            } else if said.is_empty() {
                "Claude Code reported an error.".into()
            } else {
                format!("Claude Code: {said}")
            })
        }
        _ => Delta::Nothing,
    }
}

/// Ask `request` and report the reply as it comes.
pub(super) fn run(
    request: &Request,
    tx: &Sender<Event>,
    cancel: &AtomicBool,
    repaint: &dyn Fn(),
) -> Result<(), String> {
    let program = find().ok_or(NOT_FOUND)?;
    // Declared first, so it ends last: after the folder has gone.
    let _session = SESSIONS.begin();
    if SESSIONS.closing() {
        return Ok(());
    }
    let folder = WorkFolder::new()?;
    let instructions = folder.0.join("instructions.txt");
    std::fs::write(&instructions, &request.system)
        .map_err(|e| format!("Could not write Claude Code's instructions: {e}"))?;

    let mut child = command(&program, &folder.0)
        .args(options(&request.settings.claude_code_model, &instructions))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start Claude Code: {e}"))?;
    // Each pipe has its own thread, so that none can fill up and stall it, and
    // so that Stop is noticed while it is silent.
    let text = typed(&request.messages);
    if let Some(mut input) = child.stdin.take() {
        // A write that fails shows as Claude Code ending without a reply.
        std::thread::spawn(move || input.write_all(text.as_bytes()));
    }
    let complaints = child.stderr.take().map(process::read_all);
    let (line_tx, lines) = channel();
    if let Some(output) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                if line_tx.send(line).is_err() {
                    break;
                }
            }
        });
    }

    let mut heard = Instant::now();
    let outcome = loop {
        if cancel.load(Ordering::Relaxed) || SESSIONS.closing() {
            break Ok(());
        }
        match lines.recv_timeout(TICK) {
            Ok(line) => {
                heard = Instant::now();
                match parse_line(&line) {
                    Delta::Text(t) => {
                        if tx.send(Event::Text(t)).is_err() {
                            break Ok(());
                        }
                        repaint();
                    }
                    Delta::Finished => break Ok(()),
                    Delta::Error(e) => break Err(e),
                    Delta::Nothing => {}
                }
            }
            Err(RecvTimeoutError::Timeout) if heard.elapsed() < SILENCE => {}
            Err(RecvTimeoutError::Timeout) => {
                break Err("Claude Code stopped replying.".to_string());
            }
            // It ended without saying how it went.
            Err(RecvTimeoutError::Disconnected) => {
                let _ = child.wait();
                // A program it left running could hold the pipe open.
                let said = complaints
                    .and_then(|c| c.recv_timeout(Duration::from_secs(2)).ok())
                    .unwrap_or_default();
                let said = String::from_utf8_lossy(&said);
                let said = said.trim();
                break Err(if said.is_empty() {
                    "Claude Code ended without replying.".to_string()
                } else {
                    let short: String = said.chars().take(300).collect();
                    format!("Claude Code ended without replying: {short}")
                });
            }
        }
    };
    // Nothing more is wanted from it, or from anything it started; its folder
    // can only go once they have.
    if matches!(child.try_wait(), Ok(None)) {
        process::stop(&mut child);
    }
    outcome
}

/// What `claude auth status` says, in a sentence for Preferences.
fn describe_sign_in(text: &str) -> Result<String, String> {
    // The answer comes first; anything it complains of may follow it.
    let v: Value = serde_json::Deserializer::from_str(text)
        .into_iter()
        .next()
        .and_then(Result::ok)
        .ok_or("Unexpected reply from Claude Code.")?;
    if v.get("loggedIn").and_then(Value::as_bool) != Some(true) {
        return Err(NOT_SIGNED_IN.into());
    }
    let word = |name: &str| v.get(name).and_then(Value::as_str);
    Ok(match (word("authMethod"), word("subscriptionType")) {
        (Some("claude.ai"), Some(plan)) => format!(
            "Ready: signed in with a Claude {plan} plan. Questions count against its \
             usage limits."
        ),
        (method, _) => format!(
            "Ready: signed in by {}. Questions may be charged for.",
            method.unwrap_or("another method")
        ),
    })
}

/// Whether Claude Code is installed and signed in. Takes a moment.
pub(crate) fn status() -> Result<String, String> {
    let program = find().ok_or(NOT_FOUND)?;
    let folder = WorkFolder::new()?;
    let mut asking = command(&program, &folder.0);
    asking.args(["auth", "status"]);
    // Counted as a session, so that closing the app waits for it to end.
    let _session = SESSIONS.begin();
    let (_, printed) = process::run_limited(asking, STATUS_LIMIT, SESSIONS.closing_flag())
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::TimedOut => "Claude Code did not answer.".to_string(),
            _ => format!("Could not start Claude Code: {e}"),
        })?;
    // It answers, with a failing exit code, when signed out too. Anything it
    // says besides comes after the answer.
    describe_sign_in(&printed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: Role, text: &str) -> ChatMessage {
        ChatMessage {
            role,
            text: text.into(),
        }
    }

    #[test]
    fn complaints_after_the_answer_do_not_spoil_it() {
        let text = "{\"loggedIn\": true, \"authMethod\": \"x\"}\nwarning: something\n";
        assert!(describe_sign_in(text).unwrap().starts_with("Ready"));
        assert!(describe_sign_in("nonsense").is_err());
    }

    #[test]
    fn it_is_run_to_talk_and_nothing_else() {
        let all = options(" sonnet ", Path::new("i.txt"));
        let all: Vec<&str> = all.iter().filter_map(|a| a.to_str()).collect();
        for needed in [
            "--print",
            "--safe-mode",
            "--strict-mcp-config",
            "--no-session-persistence",
        ] {
            assert!(all.contains(&needed), "{needed}");
        }
        let after = |name: &str| all[all.iter().position(|a| *a == name).unwrap() + 1];
        assert_eq!(after("--tools"), "");
        assert_eq!(after("--model"), "sonnet");
        assert_eq!(after("--system-prompt-file"), "i.txt");
        // Nothing that would keep a Claude plan from being used, or allow more.
        assert!(!all.contains(&"--bare"));
        assert!(!all.iter().any(|a| a.contains("permission")));
    }

    #[test]
    fn one_question_is_sent_as_it_is_and_more_as_a_conversation() {
        assert_eq!(typed(&[message(Role::User, "Why?")]), "Why?");
        let all = typed(&[
            message(Role::User, "first"),
            message(Role::Assistant, "second"),
            message(Role::User, "third"),
        ]);
        assert!(all.contains("<user>\nfirst\n</user>"), "{all}");
        assert!(all.contains("<assistant>\nsecond\n</assistant>"), "{all}");
        assert!(all.ends_with("<user>\nthird\n</user>\n"), "{all}");
    }

    #[test]
    fn no_path_after_an_at_sign_can_be_read() {
        let all = typed(&[
            message(Role::User, r"see @C:\notes.txt and @@x"),
            message(Role::Assistant, "@\"a b\""),
        ]);
        for (at, _) in all.match_indices('@') {
            assert!(all[at + 1..].starts_with(BREAK), "{all:?}");
        }
        // The invisible character does not come back in a reply.
        let line = format!(
            r#"{{"type":"stream_event","event":{{"delta":{{"type":"text_delta","text":"a@{BREAK}b"}}}}}}"#
        );
        assert_eq!(parse_line(&line), Delta::Text("a@b".into()));
    }

    #[test]
    fn closing_waits_for_the_questions_to_stop() {
        let sessions = Sessions::default();
        std::thread::scope(|scope| {
            let session = sessions.begin();
            let answering = &sessions;
            scope.spawn(move || {
                while !answering.closing() {
                    std::thread::sleep(Duration::from_millis(5));
                }
                std::thread::sleep(Duration::from_millis(100));
                drop(session);
            });
            sessions.close(Duration::from_secs(10));
            assert_eq!(sessions.running.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn only_old_working_folders_are_removed() {
        let dir = std::env::temp_dir().join(format!("dunbrec-tidy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let left = dir.join(format!("{FOLDER_PREFIX}1-0"));
        let other = dir.join("someone-elses");
        std::fs::create_dir_all(&left).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(left.join("instructions.txt"), "circuit").unwrap();
        // Just made: it may be in use.
        remove_left_behind(&dir, SystemTime::now());
        assert!(left.is_dir());
        remove_left_behind(&dir, SystemTime::now() + 2 * LEFT_BEHIND);
        assert!(!left.exists() && other.is_dir());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replies_are_read() {
        assert_eq!(
            parse_line(
                r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"ready Ω"}}}"#
            ),
            Delta::Text("ready Ω".into())
        );
        // Reasoning, other events and the whole message again are not text.
        for line in [
            r#"{"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":"hm"}}}"#,
            r#"{"type":"stream_event","event":{"type":"message_stop"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"ready"}]}}"#,
            r#"{"type":"system","subtype":"init"}"#,
            "garbage",
        ] {
            assert_eq!(parse_line(line), Delta::Nothing, "{line}");
        }
        assert_eq!(
            parse_line(r#"{"type":"result","subtype":"success","is_error":false,"result":"ok"}"#),
            Delta::Finished
        );
        // A failure is also called a "success"; `is_error` is what counts.
        assert_eq!(
            parse_line(
                r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login"}"#
            ),
            Delta::Error(NOT_SIGNED_IN.into())
        );
        assert_eq!(
            parse_line(r#"{"type":"result","is_error":true,"result":"No such model."}"#),
            Delta::Error("Claude Code: No such model.".into())
        );
    }

    #[test]
    fn the_sign_in_is_described() {
        let plan = describe_sign_in(
            r#"{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro"}"#,
        )
        .unwrap();
        assert!(
            plan.contains("pro plan") && plan.contains("limits"),
            "{plan}"
        );
        let other = describe_sign_in(r#"{"loggedIn":true,"authMethod":"api_key"}"#).unwrap();
        assert!(
            other.contains("api_key") && other.contains("charged"),
            "{other}"
        );
        assert_eq!(
            describe_sign_in(r#"{"loggedIn":false,"authMethod":"none"}"#),
            Err(NOT_SIGNED_IN.to_string())
        );
        assert!(describe_sign_in("nonsense").is_err());
    }

    #[test]
    fn the_program_is_found_however_it_was_installed() {
        let root = WorkFolder::new().unwrap();
        let program = format!("claude{}", std::env::consts::EXE_SUFFIX);
        let make = |path: &Path| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        };
        let (empty, npm, native) = (
            root.0.join("empty"),
            root.0.join("npm"),
            root.0.join("native"),
        );
        let behind = npm
            .join("node_modules/@anthropic-ai/claude-code/bin")
            .join(&program);
        make(&behind);
        let folders = [empty, npm.clone(), native.clone()];
        // Without its script the npm folder does not count.
        assert_eq!(find_in(&folders), None);
        make(&native.join(&program));
        assert_eq!(find_in(&folders), Some(native.join(&program)));
        make(&npm.join("claude.cmd"));
        assert_eq!(find_in(&folders), Some(behind));
    }
}
