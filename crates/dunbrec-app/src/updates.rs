//! Help > Check for updates: asks GitHub for the latest published release. An
//! installed Dunbrec offers to update itself; any other copy offers the
//! release's download page. GitHub is asked only when the user chooses the
//! item, nothing about the user or their work is sent, and nothing is
//! downloaded or installed until the user says so.

use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use egui::{Align2, Color32, FontId, RichText};

use crate::dialog::{self, Dialog};

mod download;
pub(crate) mod install;

pub(crate) use download::Ready;
use download::{Download, RELEASES};

/// Where GitHub tells of the latest release, which is never a draft or a
/// pre-release.
pub(crate) const LATEST: &str = "https://api.github.com/repos/CodeGator/Dunbrec/releases/latest";
/// The page of a release, less its tag.
const PAGES: &str = "https://github.com/CodeGator/Dunbrec/releases/tag/";
/// The version running.
const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// The longest reply that is read (bytes).
const LIMIT: u64 = 1 << 20;
/// The most shown of a release's notes (characters).
const MOST_NOTES: usize = 600;
/// The width of the window's contents, and the space around them (points).
const WIDTH: f32 = 400.0;
const MARGIN: i8 = 14;
/// The longest the whole question may take.
const PATIENCE: Duration = Duration::from_secs(20);

/// Where updates come from and how they are installed. Tests put stand-ins
/// here.
pub(crate) struct Setup {
    /// Where the latest release is asked about.
    pub latest: String,
    /// Where releases' files are, less the tag and the name.
    pub releases: String,
    /// Download only over HTTPS from this repository's releases.
    pub strict: bool,
    /// This copy was installed, so an installer can replace it.
    pub installed: bool,
    /// Whether another copy of Dunbrec is running.
    pub others: fn() -> Result<bool, String>,
    /// Start the helper with its job file.
    pub launch: fn(&Path, &Path) -> std::io::Result<()>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            latest: LATEST.to_string(),
            releases: RELEASES.to_string(),
            strict: true,
            installed: install::installed_here(),
            others: install::others_running,
            launch: install::launch,
        }
    }
}

/// Delete a downloaded update that will not be installed.
pub(crate) fn discard(ready: &Ready) {
    download::discard(&ready.folder);
}

/// Ask the user to close the other copies of Dunbrec. True to look again,
/// false to give up.
pub(crate) fn ask_to_close_others(ctx: &egui::Context) -> Option<bool> {
    Dialog {
        id: "update_others",
        kind: dialog::Kind::Warning,
        title: "Close the other copies first",
        buttons: &["Try again", "Cancel update"],
        default: 0,
        cancel: Some(1),
    }
    .show(ctx, |ui| {
        dialog::paragraph(
            ui,
            "Another copy of Dunbrec is running, perhaps for another user of this computer. \
             Save your work in it, close it, and then choose Try again.",
        );
    })
    .map(|answer| answer == 0)
}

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
pub(crate) struct Problem {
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

/// What GitHub says of the latest release.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Release {
    version: Version,
    /// What is new in it, shown as plain text; may be empty.
    notes: String,
}

/// The notes of a release's description. The line GitHub adds with a link to
/// the list of changes says nothing here.
fn notes_of(body: &str) -> String {
    let kept: Vec<&str> = body
        .lines()
        .filter(|line| !line.starts_with("**Full Changelog**"))
        .collect();
    kept.join("\n").trim().chars().take(MOST_NOTES).collect()
}

/// The latest release, from GitHub's reply.
fn read_reply(body: &str) -> Result<Release, Problem> {
    let reply: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| Problem::with("GitHub's reply could not be read.", e))?;
    let tag = reply["tag_name"].as_str().unwrap_or_default();
    let version = Version::parse(tag)
        .filter(|v| v.released)
        .ok_or_else(|| Problem::with("GitHub's reply named no version.", tag))?;
    let notes = notes_of(reply["body"].as_str().unwrap_or_default());
    Ok(Release { version, notes })
}

/// Ask `url` for the latest release.
fn ask(url: &str) -> Result<Release, Problem> {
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
    Asking(Receiver<Result<Release, Problem>>),
    Answered(Result<Release, Problem>),
    Downloading(Release, Download),
}

/// What the window asks of the app after a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    Stay,
    Close,
    /// Install what was downloaded.
    Install(Ready),
}

/// What was pressed in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pressed {
    UpdateNow,
    DownloadPage,
    CancelDownload,
    CheckAgain,
    Close,
}

/// The window that is open while updates are checked for and downloaded. It
/// looks as Adua's does.
pub(crate) struct UpdateCheck {
    state: State,
    /// Why the last try to update did not go ahead.
    problem: Option<Problem>,
}

/// The page of the release `latest`, made from its numbers: nothing GitHub
/// sent is opened as it stands.
fn open_page(ctx: &egui::Context, latest: Version) {
    let page = format!("{PAGES}v{}", latest.text());
    ctx.open_url(egui::OpenUrl::new_tab(page));
}

/// The colors of news, of good news and of trouble, readable in either
/// theme.
fn colors(ui: &egui::Ui) -> [Color32; 3] {
    if ui.visuals().dark_mode {
        [
            Color32::from_rgb(240, 180, 80),
            Color32::from_rgb(110, 200, 130),
            Color32::from_rgb(230, 120, 110),
        ]
    } else {
        [
            Color32::from_rgb(160, 95, 0),
            Color32::from_rgb(30, 125, 60),
            Color32::from_rgb(180, 45, 40),
        ]
    }
}

fn text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.5)
}

fn button(ui: &mut egui::Ui, enabled: bool, label: &str) -> egui::Response {
    ui.add_enabled(enabled, egui::Button::new(text(label)))
}

fn trouble(ui: &mut egui::Ui, problem: &Problem) {
    let red = colors(ui)[2];
    ui.label(text(&problem.text).color(red));
    if let Some(detail) = &problem.detail {
        ui.add_space(6.0);
        dialog::detail_box(ui, detail);
    }
}

/// The title in the middle, the close button at the right and a line under
/// them. True if the button was pressed.
fn title_bar(ui: &mut egui::Ui) -> bool {
    let (row, _) = ui.allocate_exact_size(egui::vec2(WIDTH, 24.0), egui::Sense::hover());
    ui.painter().text(
        row.center(),
        Align2::CENTER_CENTER,
        "Check for updates",
        FontId::proportional(19.0),
        ui.visuals().strong_text_color(),
    );
    let at = egui::Rect::from_center_size(
        egui::pos2(row.right() - 11.0, row.center().y),
        egui::Vec2::splat(22.0),
    );
    let closed = ui
        .put(
            at,
            egui::Button::new(RichText::new("×").size(24.0)).frame(false),
        )
        .clicked();
    // A line from edge to edge, as under the title of a window.
    ui.add_space(6.0);
    let (line, _) = ui.allocate_exact_size(egui::vec2(WIDTH, 1.0), egui::Sense::hover());
    ui.painter().hline(
        line.expand(f32::from(MARGIN)).x_range(),
        line.center().y,
        ui.visuals().window_stroke,
    );
    ui.add_space(8.0);
    closed
}

impl UpdateCheck {
    /// Start asking `url`, away from the screen.
    pub(crate) fn start(ctx: &egui::Context, url: &str) -> Self {
        let (sender, answer) = channel();
        let (url, repaint) = (url.to_string(), ctx.clone());
        // Left to finish by itself if the window is closed first.
        std::thread::spawn(move || {
            let _ = sender.send(ask(&url));
            repaint.request_repaint();
        });
        Self {
            state: State::Asking(answer),
            problem: None,
        }
    }

    /// Whether an answer or a download is still awaited.
    #[cfg(test)]
    pub(crate) fn busy(&self) -> bool {
        matches!(self.state, State::Asking(_) | State::Downloading(..))
    }

    /// Take in what has arrived since the last frame.
    fn receive(&mut self) -> Option<Ready> {
        match &self.state {
            State::Asking(answer) => match answer.try_recv() {
                Ok(answer) => self.state = State::Answered(answer),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.state = State::Answered(Err(Problem::new("The check ended early.")));
                }
            },
            State::Downloading(release, download) => match download.result.try_recv() {
                Ok(Ok(ready)) => return Some(ready),
                Ok(Err(problem)) => {
                    self.problem = Some(problem);
                    self.state = State::Answered(Ok(release.clone()));
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.problem = Some(Problem::new("The download ended early."));
                    self.state = State::Answered(Ok(release.clone()));
                }
            },
            State::Answered(_) => {}
        }
        None
    }

    /// What is in the window, under its title.
    fn contents(&self, ui: &mut egui::Ui, setup: &Setup) -> Option<Pressed> {
        let mut pressed = None;
        let [news, good, _] = colors(ui);
        ui.label(text(format!("You have Dunbrec {CURRENT}.")));
        ui.add_space(8.0);
        match &self.state {
            State::Asking(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(text("Looking for a newer version…"));
                });
            }
            State::Answered(Err(problem)) => trouble(ui, problem),
            State::Answered(Ok(release)) | State::Downloading(release, _) => {
                let latest = release.version;
                if Version::parse(CURRENT).is_none_or(|current| latest <= current) {
                    let said = format!(
                        "Dunbrec is up to date (the newest version is {}).",
                        latest.text()
                    );
                    ui.label(text(said).color(good));
                } else {
                    let said = format!("A new version is available: Dunbrec {}.", latest.text());
                    ui.label(text(said).color(news));
                    if !release.notes.is_empty() {
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .max_height(140.0)
                            .show(ui, |ui| {
                                ui.label(text(&release.notes).weak());
                            });
                    }
                    ui.add_space(8.0);
                    if let State::Downloading(_, download) = &self.state {
                        let (done, total) = download.progress();
                        let part = if total == 0 {
                            0.0
                        } else {
                            done as f32 / total as f32
                        };
                        ui.add(
                            egui::ProgressBar::new(part.min(1.0))
                                .text(format!("Downloading… {:.0}%", part.min(1.0) * 100.0)),
                        );
                        if button(ui, true, "Cancel").clicked() {
                            pressed = Some(Pressed::CancelDownload);
                        }
                    } else {
                        ui.horizontal(|ui| {
                            if setup.installed
                                && button(ui, true, "Update now")
                                    .on_hover_text(
                                        "Downloads and installs it, then starts Dunbrec again. \
                                         You are asked about unsaved work first.",
                                    )
                                    .clicked()
                            {
                                pressed = Some(Pressed::UpdateNow);
                            }
                            if button(ui, true, "Open the download page").clicked() {
                                pressed = Some(Pressed::DownloadPage);
                            }
                        });
                    }
                    if let Some(problem) = &self.problem {
                        ui.add_space(6.0);
                        trouble(ui, problem);
                    }
                }
            }
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let idle = matches!(self.state, State::Answered(_));
            if button(ui, idle, "Check again").clicked() {
                pressed = Some(Pressed::CheckAgain);
            }
            if button(ui, true, "Close").clicked() {
                pressed = Some(Pressed::Close);
            }
        });
        pressed
    }

    /// Start downloading, unless another copy of Dunbrec is running.
    fn update_now(&mut self, ctx: &egui::Context, setup: &Setup) {
        let State::Answered(Ok(release)) = &self.state else {
            return;
        };
        let release = release.clone();
        self.problem = match (setup.others)() {
            Ok(false) => {
                let version = release.version.text();
                let download = Download::start(ctx, &setup.releases, setup.strict, &version);
                self.state = State::Downloading(release, download);
                None
            }
            Ok(true) => Some(Problem::new(
                "Another copy of Dunbrec is running. Close it, then click Update now again.",
            )),
            Err(e) => Some(Problem::with("Windows could not list what is running.", e)),
        };
    }

    /// Draw the window. Nothing else can be used while it is open.
    pub(crate) fn show(&mut self, ctx: &egui::Context, setup: &Setup) -> Step {
        if let Some(ready) = self.receive() {
            return Step::Install(ready);
        }
        if matches!(self.state, State::Asking(_) | State::Downloading(..)) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let frame =
            egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(MARGIN));
        let mut pressed = egui::Modal::new(egui::Id::new("updates"))
            .frame(frame)
            .backdrop_color(Color32::TRANSPARENT)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                // Adua's spacing, a little airier than the panels here.
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 7.0);
                let closed = title_bar(ui);
                let pressed = self.contents(ui, setup);
                if closed {
                    Some(Pressed::Close)
                } else {
                    pressed
                }
            })
            .inner;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            pressed = Some(Pressed::Close);
        }
        let Some(pressed) = pressed else {
            return Step::Stay;
        };
        ctx.request_repaint();
        match pressed {
            // Dropping the window drops a download, which stops it.
            Pressed::Close => return Step::Close,
            Pressed::UpdateNow => self.update_now(ctx, setup),
            Pressed::DownloadPage => {
                if let State::Answered(Ok(release)) = &self.state {
                    open_page(ctx, release.version);
                }
            }
            Pressed::CancelDownload => {
                if let State::Downloading(release, _) = &self.state {
                    self.state = State::Answered(Ok(release.clone()));
                }
            }
            Pressed::CheckAgain => *self = Self::start(ctx, &setup.latest),
        }
        Step::Stay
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

/// A stand-in for GitHub's file servers: each of `files` (path, status, body,
/// or for a redirect where it leads) answers one request, in order. Gives the
/// address the paths are under.
#[cfg(test)]
pub(crate) fn stand_in_files(files: Vec<(&str, &str, Vec<u8>)>) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let files: Vec<(String, String, Vec<u8>)> = files
        .into_iter()
        .map(|(path, status, body)| (path.to_string(), status.to_string(), body))
        .collect();
    std::thread::spawn(move || {
        for (path, status, body) in files {
            let Ok((mut connection, _)) = listener.accept() else {
                return;
            };
            let mut asked = Vec::new();
            let mut buffer = [0; 1024];
            while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
                match connection.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => asked.extend_from_slice(&buffer[..n]),
                }
            }
            let asked = String::from_utf8_lossy(&asked);
            assert!(asked.starts_with(&format!("GET {path} ")), "{asked}");
            let (head, body) = if status.starts_with("30") {
                let to = String::from_utf8_lossy(&body);
                (format!("location: {to}\r\n"), Vec::new())
            } else {
                (String::new(), body)
            };
            let head = format!(
                "HTTP/1.1 {status}\r\n{head}content-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            // The asker may have stopped listening.
            let _ = connection.write_all(head.as_bytes());
            let _ = connection.write_all(&body);
        }
    });
    url
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RunWithContext as _;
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
        let reply = r#"{"tag_name":"v9.1.0","html_url":"x",
            "body":"Better wires.\r\n\r\n**Full Changelog**: https://example.com"}"#;
        let (url, server) = stand_in("200 OK", reply);
        let release = Release {
            version: version("9.1.0"),
            notes: "Better wires.".into(),
        };
        assert_eq!(ask(&url), Ok(release));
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
    fn nothing_is_opened_or_installed_by_a_key_press() {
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
        let pressed = |input: RawInput| {
            let ctx = Context::default();
            let mut check = UpdateCheck {
                state: State::Answered(Ok(Release {
                    version: version("999.0.0"),
                    notes: String::new(),
                })),
                problem: None,
            };
            let setup = Setup {
                installed: true,
                others: || panic!("an update was started"),
                ..Setup::default()
            };
            let mut step = Step::Stay;
            let out = ctx.run(input, |ctx| step = check.show(ctx, &setup));
            let opened = out
                .platform_output
                .commands
                .iter()
                .any(|c| matches!(c, OutputCommand::OpenUrl(_)));
            (step, opened)
        };
        assert_eq!(pressed(key(Key::Enter)), (Step::Stay, false));
        assert_eq!(pressed(key(Key::Escape)), (Step::Close, false));
        assert_eq!(pressed(RawInput::default()), (Step::Stay, false));
    }
}
