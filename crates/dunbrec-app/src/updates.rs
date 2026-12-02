//! Help > Check for updates: asks GitHub for the latest published release and
//! offers its download page. GitHub is asked only when the user chooses the
//! item, nothing about the user or their work is sent, and nothing is
//! downloaded or installed.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use crate::dialog::{self, Dialog};

/// Where GitHub tells of the latest release, which is never a draft or a
/// pre-release.
pub(crate) const LATEST: &str = "https://api.github.com/repos/CodeGator/Dunbrec/releases/latest";
/// The page of a release, less its tag.
const PAGES: &str = "https://github.com/CodeGator/Dunbrec/releases/tag/";
/// The version running.
const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// The longest reply that is read (bytes).
const LIMIT: u64 = 1 << 20;
/// The longest the whole question may take.
const PATIENCE: Duration = Duration::from_secs(20);

/// A version number, ordered as versions are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    numbers: [u64; 3],
    /// False for a pre-release, which comes before the release of the same
    /// numbers.
    released: bool,
}

impl Version {
    /// Read `1.2.3`, with or without a leading `v`, `-rc.1` or `+build`.
    fn parse(text: &str) -> Option<Version> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let text = text.split_once('+').map_or(text, |(v, _)| v);
        let (numbers, released) = match text.split_once('-') {
            Some((numbers, label)) if !label.is_empty() => (numbers, false),
            Some(_) => return None,
            None => (text, true),
        };
        let mut parts = numbers.split('.').map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| part.parse::<u64>().ok()).flatten()
        });
        let numbers = [parts.next()??, parts.next()??, parts.next()??];
        parts
            .next()
            .is_none()
            .then_some(Version { numbers, released })
    }

    fn text(self) -> String {
        let [major, minor, patch] = self.numbers;
        format!("{major}.{minor}.{patch}")
    }
}

/// Why the question went unanswered.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Problem {
    text: String,
    detail: Option<String>,
}

impl Problem {
    fn new(text: impl Into<String>) -> Self {
        Problem {
            text: text.into(),
            detail: None,
        }
    }

    fn with(text: &str, detail: impl std::fmt::Display) -> Self {
        Problem {
            text: text.into(),
            detail: Some(detail.to_string()),
        }
    }
}

/// The latest release's version, from GitHub's reply.
fn read_reply(body: &str) -> Result<Version, Problem> {
    let reply: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| Problem::with("GitHub's reply could not be read.", e))?;
    let tag = reply["tag_name"].as_str().unwrap_or_default();
    Version::parse(tag)
        .filter(|v| v.released)
        .ok_or_else(|| Problem::with("GitHub's reply named no version.", tag))
}

/// Ask `url` for the latest release.
fn ask(url: &str) -> Result<Version, Problem> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(PATIENCE))
        .build()
        .into();
    let unreachable = "Dunbrec could not reach GitHub. Check your internet connection.";
    let mut reply = agent
        .get(url)
        // GitHub refuses a request that does not say what is asking.
        .header("user-agent", "Dunbrec")
        .header("accept", "application/vnd.github+json")
        .call()
        .map_err(|e| Problem::with(unreachable, e))?;
    match reply.status().as_u16() {
        200 => {}
        404 => return Err(Problem::new("No published release was found.")),
        403 | 429 => {
            return Err(Problem::new(
                "GitHub is limiting how often it can be asked. Try again later.",
            ));
        }
        code => return Err(Problem::new(format!("GitHub answered with error {code}."))),
    }
    let body = reply
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_string()
        .map_err(|e| Problem::with("GitHub's reply could not be read.", e))?;
    read_reply(&body)
}

enum State {
    Asking(Receiver<Result<Version, Problem>>),
    Answered(Result<Version, Problem>),
}

/// The box that is open while updates are checked for.
pub(crate) struct UpdateCheck {
    state: State,
}

impl UpdateCheck {
    /// Start asking `url`, away from the screen.
    pub(crate) fn start(ctx: &egui::Context, url: &str) -> Self {
        let (sender, answer) = channel();
        let (url, repaint) = (url.to_string(), ctx.clone());
        // Left to finish by itself if the box is closed first.
        std::thread::spawn(move || {
            let _ = sender.send(ask(&url));
            repaint.request_repaint();
        });
        Self {
            state: State::Asking(answer),
        }
    }

    /// Whether the answer is still awaited.
    #[cfg(test)]
    pub(crate) fn asking(&self) -> bool {
        matches!(self.state, State::Asking(_))
    }

    /// Draw the box. True once it has been closed.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> bool {
        if let State::Asking(answer) = &self.state {
            match answer.try_recv() {
                Ok(answer) => self.state = State::Answered(answer),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.state = State::Answered(Err(Problem::new("The check ended early.")));
                }
            }
        }
        let latest = match &self.state {
            State::Asking(_) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return Dialog {
                    id: "updates",
                    kind: dialog::Kind::Info,
                    title: "Check for updates",
                    buttons: &["Cancel"],
                    default: 0,
                    cancel: Some(0),
                }
                .show(ctx, |ui| {
                    dialog::paragraph(ui, "Asking GitHub for the latest release…");
                    ui.add_space(8.0);
                    ui.spinner();
                })
                .is_some();
            }
            State::Answered(Err(problem)) => {
                return Dialog {
                    id: "updates",
                    kind: dialog::Kind::Error,
                    title: "Could not check for updates",
                    buttons: &["OK"],
                    default: 0,
                    cancel: Some(0),
                }
                .show(ctx, |ui| {
                    dialog::paragraph(ui, &problem.text);
                    if let Some(detail) = &problem.detail {
                        ui.add_space(10.0);
                        dialog::detail_box(ui, detail);
                    }
                })
                .is_some();
            }
            State::Answered(Ok(latest)) => *latest,
        };
        let current = Version::parse(CURRENT);
        if current.is_some_and(|current| latest > current) {
            let answer = Dialog {
                id: "updates",
                kind: dialog::Kind::Info,
                title: "A newer version is available",
                buttons: &["Open download page", "Not now"],
                default: 0,
                cancel: Some(1),
            }
            .show(ctx, |ui| {
                dialog::paragraph(
                    ui,
                    &format!(
                        "Dunbrec {} has been released. You have {CURRENT}.",
                        latest.text()
                    ),
                );
            });
            if answer == Some(0) {
                // Made from the version's numbers: nothing GitHub sent is
                // opened as it stands.
                let page = format!("{PAGES}v{}", latest.text());
                ctx.open_url(egui::OpenUrl::new_tab(page));
            }
            return answer.is_some();
        }
        Dialog {
            id: "updates",
            kind: dialog::Kind::Info,
            title: "Dunbrec is up to date",
            buttons: &["OK"],
            default: 0,
            cancel: Some(0),
        }
        .show(ctx, |ui| {
            let said = if current == Some(latest) {
                format!("You have {CURRENT}, the latest release.")
            } else {
                format!(
                    "You have {CURRENT}, which is newer than the latest release, {}.",
                    latest.text()
                )
            };
            dialog::paragraph(ui, &said);
        })
        .is_some()
    }
}

/// A stand-in for GitHub on this computer, which answers one request.
#[cfg(test)]
pub(crate) fn stand_in(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/latest", listener.local_addr().unwrap());
    let reply = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let server = std::thread::spawn(move || {
        let (mut connection, _) = listener.accept().unwrap();
        let mut asked = Vec::new();
        let mut buffer = [0; 1024];
        while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
            match connection.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => asked.extend_from_slice(&buffer[..n]),
            }
        }
        // The asker may stop reading a reply that is too long.
        let _ = connection.write_all(reply.as_bytes());
        String::from_utf8_lossy(&asked).into_owned()
    });
    (url, server)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Key, Modifiers, OutputCommand, RawInput};

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap_or_else(|| panic!("{text}"))
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let ascending = ["0.7.0", "v0.8.0-rc.1", "0.8.0", "0.8.1", "0.10.0", "1.0.0"];
        for pair in ascending.windows(2) {
            assert!(version(pair[0]) < version(pair[1]), "{pair:?}");
        }
        assert_eq!(version("v1.2.3+build.5"), version("1.2.3"));
        for bad in [
            "", "v", "1.2", "1.2.3.4", "1.2.x", "1.2.-3", "1.2.3-", "+1.2.3",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert!(Version::parse(CURRENT).is_some());
    }

    #[test]
    fn github_is_asked_for_the_latest_release_and_told_only_the_name() {
        let (url, server) = stand_in("200 OK", r#"{"tag_name":"v9.1.0","html_url":"x"}"#);
        assert_eq!(ask(&url), Ok(version("9.1.0")));
        let asked = server.join().unwrap().to_ascii_lowercase();
        assert!(asked.starts_with("get /latest http/1.1"), "{asked}");
        assert!(asked.contains("user-agent: dunbrec\r\n"), "{asked}");
    }

    #[test]
    fn a_check_that_fails_says_why() {
        let long = format!(r#"{{"tag_name":"{}"}}"#, "1".repeat(LIMIT as usize));
        for (status, body, why) in [
            ("404 Not Found", "{}", "No published release"),
            ("403 Forbidden", "{}", "limiting"),
            ("500 Oops", "", "error 500"),
            ("200 OK", "<html>", "could not be read"),
            ("200 OK", "{}", "named no version"),
            ("200 OK", r#"{"tag_name":"nightly"}"#, "named no version"),
            (
                "200 OK",
                r#"{"tag_name":"v9.0.0-rc.1"}"#,
                "named no version",
            ),
            ("200 OK", long.as_str(), "could not be read"),
        ] {
            let (url, server) = stand_in(status, body);
            let problem = ask(&url).expect_err(why);
            assert!(problem.text.contains(why), "{why}: {problem:?}");
            server.join().unwrap();
        }
        // Nothing is listening.
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let problem = ask(&format!("http://127.0.0.1:{port}/")).unwrap_err();
        assert!(problem.text.contains("could not reach"), "{problem:?}");
    }

    #[test]
    fn the_download_page_is_opened_only_for_a_newer_version_when_asked() {
        let key = |key| {
            let mut input = RawInput::default();
            input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            input
        };
        let pressed = |latest: &str, input: RawInput| {
            let ctx = Context::default();
            let mut check = UpdateCheck {
                state: State::Answered(Ok(version(latest))),
            };
            let mut closed = false;
            let out = ctx.run(input, |ctx| closed = check.show(ctx));
            let opened = out
                .platform_output
                .commands
                .into_iter()
                .find_map(|c| match c {
                    OutputCommand::OpenUrl(open) => Some(open.url),
                    _ => None,
                });
            (closed, opened)
        };
        let page = "https://github.com/CodeGator/Dunbrec/releases/tag/v999.0.0";
        assert_eq!(
            pressed("999.0.0", key(Key::Enter)),
            (true, Some(page.to_string()))
        );
        assert_eq!(pressed("999.0.0", key(Key::Escape)), (true, None));
        assert_eq!(pressed("999.0.0", RawInput::default()), (false, None));
        // Up to date, or ahead: there is only OK.
        for latest in [CURRENT, "0.0.1"] {
            assert_eq!(pressed(latest, key(Key::Enter)), (true, None), "{latest}");
        }
    }
}
