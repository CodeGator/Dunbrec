//! Talking to a language model: Ollama (running on this computer or
//! another one), Claude (Anthropic's service), or the Claude Code installed
//! on this computer ([`claude_code`]).
//!
//! Everything slow happens on a worker thread; the interface only sees
//! [`Event`]s arriving on a channel. Building requests and reading the
//! replies are plain functions, so they are tested without a network.

use std::io::{BufRead, BufReader, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) mod claude_code;

pub(crate) const DEFAULT_OLLAMA_URL: &str = "http://localhost:11434";
/// Tokens of text an Ollama model may read at once. Ollama's own default is
/// far too small for a circuit and its firmware.
pub(crate) const DEFAULT_OLLAMA_CONTEXT: u32 = 16_384;
pub(crate) const DEFAULT_CLAUDE_MODEL: &str = "claude-sonnet-5-5";
const CLAUDE_URL: &str = "https://api.anthropic.com";
const CLAUDE_VERSION: &str = "2023-06-01";
/// Most tokens Claude may write in one answer.
const CLAUDE_MAX_TOKENS: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum Provider {
    #[default]
    Ollama,
    Claude,
    ClaudeCode,
}

impl Provider {
    pub(crate) const ALL: [Provider; 3] =
        [Provider::Ollama, Provider::Claude, Provider::ClaudeCode];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Provider::Ollama => "Ollama",
            Provider::Claude => "Claude",
            Provider::ClaudeCode => "Claude Code",
        }
    }
}

/// What the user chose in Preferences (the Claude API key is not here: it is
/// kept in the Windows Credential Manager, see [`key`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AiSettings {
    pub provider: Provider,
    pub ollama_url: String,
    pub ollama_model: String,
    pub ollama_context: u32,
    pub claude_model: String,
    pub claude_code_model: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        AiSettings {
            provider: Provider::Ollama,
            ollama_url: DEFAULT_OLLAMA_URL.into(),
            ollama_model: String::new(),
            ollama_context: DEFAULT_OLLAMA_CONTEXT,
            claude_model: DEFAULT_CLAUDE_MODEL.into(),
            claude_code_model: claude_code::DEFAULT_MODEL.into(),
        }
    }
}

impl AiSettings {
    /// The model of the chosen provider.
    pub(crate) fn model(&self) -> &str {
        match self.provider {
            Provider::Ollama => &self.ollama_model,
            Provider::Claude => &self.claude_model,
            Provider::ClaudeCode => &self.claude_code_model,
        }
    }

    /// What is missing before a chat can start, if anything.
    pub(crate) fn problem(&self) -> Option<&'static str> {
        match self.provider {
            Provider::Ollama if self.ollama_url.trim().is_empty() => {
                Some("Enter the address of your Ollama server in Preferences.")
            }
            Provider::Ollama if self.ollama_model.trim().is_empty() => {
                Some("Choose an Ollama model in Preferences.")
            }
            Provider::Claude if self.claude_model.trim().is_empty() => {
                Some("Choose a Claude model in Preferences.")
            }
            Provider::Claude if !key::exists() => Some("Enter your Claude API key in Preferences."),
            Provider::ClaudeCode if self.claude_code_model.trim().is_empty() => {
                Some("Choose a Claude Code model in Preferences.")
            }
            _ => None,
        }
    }
}

/// Whether what is sent to the server at `url` crosses a network where it can
/// be read: it is on another computer, and the address is not `https`.
pub(crate) fn unencrypted_elsewhere(url: &str) -> bool {
    let url = url.trim();
    let rest = match url.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => rest,
        Some(_) => return false,
        None => url,
    };
    let server = rest.split(['/', '?', '#']).next().unwrap_or("");
    let server = server.rsplit('@').next().unwrap_or("");
    let host = match server.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or(""),
        None => server.split(':').next().unwrap_or(""),
    };
    let this_computer = host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified());
    !host.is_empty() && !this_computer
}

/// The Claude API key, in the Windows Credential Manager.
pub(crate) mod key {
    use std::sync::atomic::{AtomicU8, Ordering};

    const SERVICE: &str = "Dunbrec";
    const USER: &str = "claude-api-key";

    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, USER).map_err(|e| e.to_string())
    }

    /// Whether a key was there when last looked, so that the question can be
    /// asked every frame without fetching the secret each time.
    static SAVED: Remembered = Remembered::new();

    pub(crate) fn get() -> Option<String> {
        let key = entry().ok()?.get_password().ok().filter(|k| !k.is_empty());
        SAVED.set(key.is_some());
        key
    }

    pub(crate) fn exists() -> bool {
        SAVED.get_or(|| get().is_some())
    }

    /// [`exists`], asking the Credential Manager again: the key may have been
    /// changed there.
    pub(crate) fn look_again() -> bool {
        SAVED.forget();
        exists()
    }

    pub(crate) fn set(key: &str) -> Result<(), String> {
        SAVED.forget();
        entry()?.set_password(key.trim()).map_err(|e| e.to_string())
    }

    pub(crate) fn remove() -> Result<(), String> {
        SAVED.forget();
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// A yes or no that is asked once, and again after it is forgotten.
    pub(super) struct Remembered(AtomicU8);

    const UNKNOWN: u8 = 0;
    const NO: u8 = 1;
    const YES: u8 = 2;

    impl Remembered {
        pub(super) const fn new() -> Self {
            Remembered(AtomicU8::new(UNKNOWN))
        }

        pub(super) fn set(&self, answer: bool) {
            self.0
                .store(if answer { YES } else { NO }, Ordering::Relaxed);
        }

        pub(super) fn forget(&self) {
            self.0.store(UNKNOWN, Ordering::Relaxed);
        }

        pub(super) fn get_or(&self, ask: impl FnOnce() -> bool) -> bool {
            match self.0.load(Ordering::Relaxed) {
                UNKNOWN => {
                    let answer = ask();
                    self.set(answer);
                    answer
                }
                known => known == YES,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    User,
    Assistant,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChatMessage {
    pub role: Role,
    pub text: String,
}

/// What a worker thread reports.
#[derive(Debug)]
pub(crate) enum Event {
    /// More of the answer.
    Text(String),
    /// The answer is complete.
    Done,
    Failed(String),
}

/// Everything one request needs, copied so the worker owns it.
#[derive(Debug, Clone)]
pub(crate) struct Request {
    pub settings: AiSettings,
    pub system: String,
    pub messages: Vec<ChatMessage>,
}

/// A running request: read its events, or cancel it.
pub(crate) struct Chat {
    pub events: Receiver<Event>,
    cancel: Arc<AtomicBool>,
}

impl Chat {
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// The switch [`Chat::cancel`] throws, to watch it in a test.
    #[cfg(test)]
    pub(crate) fn stop_switch(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// A chat fed by hand, for tests.
    #[cfg(test)]
    pub(crate) fn from_events(events: Receiver<Event>) -> Chat {
        Chat {
            events,
            cancel: Arc::default(),
        }
    }
}

/// Start `request` on a worker thread. `repaint` is called whenever
/// something arrives, so the interface redraws.
pub(crate) fn start(request: Request, repaint: impl Fn() + Send + 'static) -> Chat {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    std::thread::spawn(move || {
        let result = match request.settings.provider {
            Provider::ClaudeCode => claude_code::run(&request, &tx, &flag, &repaint),
            Provider::Ollama => run(Web::Ollama, &request, &tx, &flag, &repaint),
            Provider::Claude => run(Web::Claude, &request, &tx, &flag, &repaint),
        };
        let _ = tx.send(match result {
            Ok(()) => Event::Done,
            Err(e) => Event::Failed(e),
        });
        repaint();
    });
    Chat { events: rx, cancel }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        // A local model can take a while to load before the first word.
        .timeout_recv_response(Some(SILENCE))
        // Longer than any answer: it only ends a connection left behind.
        .timeout_recv_body(Some(Duration::from_secs(1800)))
        .build()
        .into()
}

/// The most of a reply that is read (bytes): far more than any answer, and a
/// server that never ends a line cannot take all the memory.
const REPLY_LIMIT: u64 = 16 << 20;
/// The longest wait for the next thing a model says.
const SILENCE: Duration = Duration::from_secs(300);
/// How often to look whether the user pressed Stop.
const TICK: Duration = Duration::from_millis(100);

/// A provider reached over the web.
#[derive(Debug, Clone, Copy)]
enum Web {
    Ollama,
    Claude,
}

impl Web {
    fn name(self) -> &'static str {
        match self {
            Web::Ollama => Provider::Ollama.name(),
            Web::Claude => Provider::Claude.name(),
        }
    }

    /// What one line of the reply says.
    fn parse_line(self, line: &str) -> Delta {
        match self {
            Web::Ollama => parse_ollama_line(line),
            Web::Claude => parse_claude_line(line),
        }
    }
}

/// A request ready to be sent.
struct Post {
    url: String,
    headers: Vec<(&'static str, String)>,
    body: String,
}

fn run(
    web: Web,
    request: &Request,
    tx: &Sender<Event>,
    cancel: &AtomicBool,
    repaint: &dyn Fn(),
) -> Result<(), String> {
    let post = match web {
        Web::Ollama => Post {
            url: format!(
                "{}/api/chat",
                request.settings.ollama_url.trim().trim_end_matches('/')
            ),
            headers: Vec::new(),
            body: ollama_body(request).to_string(),
        },
        Web::Claude => Post {
            url: format!("{CLAUDE_URL}/v1/messages"),
            headers: vec![
                (
                    "x-api-key",
                    key::get().ok_or("No Claude API key is saved.")?,
                ),
                ("anthropic-version", CLAUDE_VERSION.to_string()),
            ],
            body: claude_body(request).to_string(),
        },
    };
    converse(web, post, SILENCE, tx, cancel, repaint)
}

/// Send `post` and report the reply as it comes. The connection has a thread
/// of its own, so that Stop is noticed however long the server is silent; a
/// thread left waiting goes when the server speaks or its time is up.
fn converse(
    web: Web,
    post: Post,
    silence: Duration,
    tx: &Sender<Event>,
    cancel: &AtomicBool,
    repaint: &dyn Fn(),
) -> Result<(), String> {
    let (line_tx, lines) = channel();
    std::thread::spawn(move || {
        if let Err(e) = fetch(web, post, REPLY_LIMIT, &line_tx) {
            let _ = line_tx.send(Err(e));
        }
    });
    let mut heard = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let line = match lines.recv_timeout(TICK) {
            Ok(line) => line?,
            Err(RecvTimeoutError::Timeout) if heard.elapsed() < silence => continue,
            Err(RecvTimeoutError::Timeout) => {
                return Err(format!("{} stopped replying.", web.name()));
            }
            // The reply ended.
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        heard = Instant::now();
        match web.parse_line(&line) {
            Delta::Text(t) => {
                if tx.send(Event::Text(t)).is_err() {
                    return Ok(());
                }
                repaint();
            }
            Delta::Finished => return Ok(()),
            Delta::Error(e) => return Err(e),
            Delta::Nothing => {}
        }
    }
}

/// Send `post` and pass on each line of the reply, until it ends or no one
/// is listening.
fn fetch(
    web: Web,
    post: Post,
    limit: u64,
    lines: &Sender<Result<String, String>>,
) -> Result<(), String> {
    let mut sending = agent()
        .post(&post.url)
        .header("content-type", "application/json");
    for (name, value) in &post.headers {
        sending = sending.header(*name, value);
    }
    let mut response = sending
        .send(post.body)
        .map_err(|e| format!("Could not reach {}: {e}", web.name()))?;
    let status = response.status().as_u16();
    if status != 200 {
        let text = response.body_mut().read_to_string().unwrap_or_default();
        return Err(http_error(status, &text));
    }
    let mut reader = BufReader::new(response.into_body().into_reader().take(limit));
    for line in (&mut reader).lines() {
        let line = line.map_err(|e| format!("The connection was interrupted: {e}"))?;
        if lines.send(Ok(line)).is_err() {
            return Ok(());
        }
    }
    if reader.get_ref().limit() == 0 {
        return Err(format!(
            "{} sent more than Dunbrec reads, and was stopped.",
            web.name()
        ));
    }
    Ok(())
}

// ---- requests ----

fn ollama_body(request: &Request) -> Value {
    let mut messages = vec![json!({"role": "system", "content": request.system})];
    messages.extend(
        request
            .messages
            .iter()
            .map(|m| json!({"role": m.role.name(), "content": m.text})),
    );
    json!({
        "model": request.settings.ollama_model,
        "messages": messages,
        "stream": true,
        "options": {"num_ctx": request.settings.ollama_context},
    })
}

fn claude_body(request: &Request) -> Value {
    let messages: Vec<Value> = request
        .messages
        .iter()
        .map(|m| json!({"role": m.role.name(), "content": m.text}))
        .collect();
    json!({
        "model": request.settings.claude_model,
        "max_tokens": CLAUDE_MAX_TOKENS,
        "system": request.system,
        "messages": messages,
        "stream": true,
    })
}

// ---- replies ----

#[derive(Debug, PartialEq, Eq)]
enum Delta {
    Text(String),
    Finished,
    Error(String),
    Nothing,
}

/// What to say when a model stops because its context is full.
const OUT_OF_ROOM: &str = "The model ran out of room before finishing its answer \
                           (its reasoning takes room too). Ask again, or raise the \
                           context size in Preferences.";

/// One line of Ollama's reply: a JSON object per line.
fn parse_ollama_line(line: &str) -> Delta {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Delta::Nothing;
    };
    if let Some(e) = v.get("error").and_then(Value::as_str) {
        return Delta::Error(e.to_string());
    }
    if v.get("done").and_then(Value::as_bool) == Some(true) {
        return match v.get("done_reason").and_then(Value::as_str) {
            Some("length") => Delta::Error(OUT_OF_ROOM.into()),
            _ => Delta::Finished,
        };
    }
    match v.pointer("/message/content").and_then(Value::as_str) {
        Some(t) if !t.is_empty() => Delta::Text(t.to_string()),
        _ => Delta::Nothing,
    }
}

/// One line of Claude's event stream; only `data:` lines matter.
fn parse_claude_line(line: &str) -> Delta {
    let Some(data) = line.strip_prefix("data:") else {
        return Delta::Nothing;
    };
    let Ok(v) = serde_json::from_str::<Value>(data.trim()) else {
        return Delta::Nothing;
    };
    match v.get("type").and_then(Value::as_str) {
        Some("content_block_delta") => match v.pointer("/delta/text").and_then(Value::as_str) {
            Some(t) if !t.is_empty() => Delta::Text(t.to_string()),
            _ => Delta::Nothing,
        },
        Some("message_stop") => Delta::Finished,
        Some("error") => Delta::Error(
            v.pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("Claude reported an error.")
                .to_string(),
        ),
        _ => Delta::Nothing,
    }
}

/// A readable message for a failed HTTP request.
fn http_error(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body).ok().and_then(|v| {
        v.pointer("/error/message")
            .or_else(|| v.get("error"))
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    let hint = match status {
        401 | 403 => " Check the API key in Preferences.",
        404 => " Check the model name in Preferences.",
        429 => " Too many requests; wait a moment and try again.",
        _ => "",
    };
    match detail {
        Some(d) => format!("The server answered {status}: {d}{hint}"),
        None => format!("The server answered {status}.{hint}"),
    }
}

// ---- model lists (also used by Preferences → Test) ----

/// Names of the models an Ollama server has.
pub(crate) fn ollama_models(url: &str) -> Result<Vec<String>, String> {
    let url = format!("{}/api/tags", url.trim().trim_end_matches('/'));
    let text = get(&url, &[])?;
    parse_ollama_models(&text)
}

/// Names of the models Claude offers this key.
pub(crate) fn claude_models() -> Result<Vec<String>, String> {
    let key = key::get().ok_or("No Claude API key is saved.")?;
    let text = get(
        &format!("{CLAUDE_URL}/v1/models?limit=100"),
        &[("x-api-key", &key), ("anthropic-version", CLAUDE_VERSION)],
    )?;
    parse_claude_models(&text)
}

fn get(url: &str, headers: &[(&str, &str)]) -> Result<String, String> {
    let mut request = agent().get(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request
        .call()
        .map_err(|e| format!("Could not connect: {e}"))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    if status == 200 {
        Ok(text)
    } else {
        Err(http_error(status, &text))
    }
}

fn parse_ollama_models(text: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(text).map_err(|_| "Unexpected reply.".to_string())?;
    let mut names: Vec<String> = v
        .get("models")
        .and_then(Value::as_array)
        .ok_or("Unexpected reply: is this an Ollama server?")?
        .iter()
        .filter_map(|m| m.get("name").and_then(Value::as_str).map(str::to_string))
        .collect();
    names.sort();
    Ok(names)
}

fn parse_claude_models(text: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(text).map_err(|_| "Unexpected reply.".to_string())?;
    Ok(v.get("data")
        .and_then(Value::as_array)
        .ok_or("Unexpected reply.")?
        .iter()
        .filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_string))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            settings: AiSettings {
                provider: Provider::Ollama,
                ollama_model: "llama3".into(),
                ..AiSettings::default()
            },
            system: "be brief".into(),
            messages: vec![
                ChatMessage {
                    role: Role::User,
                    text: "hi".into(),
                },
                ChatMessage {
                    role: Role::Assistant,
                    text: "hello".into(),
                },
            ],
        }
    }

    #[test]
    fn a_question_is_asked_once_until_it_is_forgotten() {
        let saved = key::Remembered::new();
        let mut asked = 0;
        let mut ask = |answer| {
            saved.get_or(|| {
                asked += 1;
                answer
            })
        };
        assert!(ask(true));
        assert!(ask(false), "the first answer is kept");
        saved.forget();
        assert!(!ask(false));
        assert_eq!(asked, 2);
    }

    #[test]
    fn ollama_request_puts_the_system_text_first() {
        let b = ollama_body(&request());
        assert_eq!(b["model"], "llama3");
        assert_eq!(b["stream"], true);
        assert_eq!(b["options"]["num_ctx"], DEFAULT_OLLAMA_CONTEXT);
        assert_eq!(b["messages"][0]["role"], "system");
        assert_eq!(b["messages"][0]["content"], "be brief");
        assert_eq!(b["messages"][2]["role"], "assistant");
    }

    #[test]
    fn claude_request_keeps_the_system_text_apart() {
        let b = claude_body(&request());
        assert_eq!(b["system"], "be brief");
        assert_eq!(b["messages"].as_array().unwrap().len(), 2);
        assert_eq!(b["messages"][0]["role"], "user");
        assert!(b["max_tokens"].as_u64().unwrap() > 0);
    }

    #[test]
    fn ollama_lines_are_read() {
        assert_eq!(
            parse_ollama_line(r#"{"message":{"role":"assistant","content":"Hi"},"done":false}"#),
            Delta::Text("Hi".into())
        );
        assert_eq!(
            parse_ollama_line(r#"{"message":{"content":""},"done":true}"#),
            Delta::Finished
        );
        assert_eq!(
            parse_ollama_line(r#"{"message":{"content":""},"done":true,"done_reason":"stop"}"#),
            Delta::Finished
        );
        assert_eq!(
            parse_ollama_line(r#"{"message":{"content":""},"done":true,"done_reason":"length"}"#),
            Delta::Error(OUT_OF_ROOM.into())
        );
        assert_eq!(
            parse_ollama_line(r#"{"error":"model not found"}"#),
            Delta::Error("model not found".into())
        );
        assert_eq!(parse_ollama_line("garbage"), Delta::Nothing);
    }

    #[test]
    fn claude_lines_are_read() {
        assert_eq!(parse_claude_line("event: ping"), Delta::Nothing);
        assert_eq!(
            parse_claude_line(
                r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}"#
            ),
            Delta::Text("Hel".into())
        );
        assert_eq!(
            parse_claude_line(r#"data: {"type":"message_stop"}"#),
            Delta::Finished
        );
        assert_eq!(
            parse_claude_line(
                r#"data: {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#
            ),
            Delta::Error("Overloaded".into())
        );
    }

    #[test]
    fn http_errors_are_explained() {
        let m = http_error(401, r#"{"error":{"message":"invalid x-api-key"}}"#);
        assert!(m.contains("invalid x-api-key") && m.contains("API key"));
        assert!(http_error(404, r#"{"error":"model 'x' not found"}"#).contains("not found"));
        assert!(http_error(500, "<html>").contains("500"));
    }

    #[test]
    fn an_unencrypted_server_elsewhere_is_noticed() {
        for url in [
            "http://192.168.1.20:11434",
            " HTTP://server.local/ ",
            "server:11434",
            "http://localhost.example.com",
            "http://localhost@evil.example",
            "http://[fe80::1]:11434",
        ] {
            assert!(unencrypted_elsewhere(url), "{url}");
        }
        for url in [
            DEFAULT_OLLAMA_URL,
            "localhost:11434",
            "http://127.0.0.1:11434",
            "http://127.1.2.3",
            "http://[::1]:11434",
            "http://0.0.0.0:11434",
            "https://server.example",
            "",
        ] {
            assert!(!unencrypted_elsewhere(url), "{url}");
        }
    }

    #[test]
    fn model_lists_are_read() {
        let o = parse_ollama_models(r#"{"models":[{"name":"b:7b"},{"name":"a:1b"}]}"#).unwrap();
        assert_eq!(o, ["a:1b", "b:7b"]);
        assert!(parse_ollama_models(r#"{"x":1}"#).is_err());
        let c = parse_claude_models(r#"{"data":[{"id":"claude-sonnet-5-5"}]}"#).unwrap();
        assert_eq!(c, ["claude-sonnet-5-5"]);
    }

    /// A server on this computer that sends `reply` to one request and then
    /// says nothing more, keeping the connection open.
    fn stalling_server(reply: &'static str) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let _ = connection.read(&mut [0; 4096]);
            let _ = connection.write_all(reply.as_bytes());
            std::thread::sleep(Duration::from_secs(60));
        });
        url
    }

    /// The head of a reply, and one piece of an answer.
    const STARTED: &str = "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n\
                           {\"message\":{\"content\":\"Hi\"},\"done\":false}\n";

    #[test]
    fn stop_works_while_the_server_is_silent() {
        // Silent after part of an answer, and silent from the start.
        for reply in [STARTED, ""] {
            let mut asking = request();
            asking.settings.ollama_url = stalling_server(reply);
            let chat = start(asking, || {});
            let next = || chat.events.recv_timeout(Duration::from_secs(10));
            if !reply.is_empty() {
                assert!(matches!(next(), Ok(Event::Text(t)) if t == "Hi"));
            }
            let pressed = Instant::now();
            chat.cancel();
            assert!(matches!(next(), Ok(Event::Done)));
            assert!(pressed.elapsed() < Duration::from_secs(5));
        }
    }

    #[test]
    fn a_server_that_falls_silent_is_given_up_on() {
        let post = Post {
            url: stalling_server(STARTED),
            headers: Vec::new(),
            body: String::new(),
        };
        let (tx, _events) = channel();
        let result = converse(
            Web::Ollama,
            post,
            Duration::from_millis(500),
            &tx,
            &AtomicBool::new(false),
            &|| {},
        );
        assert_eq!(result, Err("Ollama stopped replying.".to_string()));
    }

    #[test]
    fn a_reply_without_end_is_cut_off_and_said_to_be() {
        let post = || Post {
            url: stalling_server(STARTED),
            headers: Vec::new(),
            body: String::new(),
        };
        let (tx, lines) = channel();
        let result = fetch(Web::Ollama, post(), 20, &tx);
        assert!(result.unwrap_err().contains("more than Dunbrec reads"));
        let read: usize = lines.try_iter().map(|line| line.unwrap().len()).sum();
        assert!(read <= 20, "{read}");
    }

    #[test]
    fn old_settings_without_ai_fields_still_load() {
        let s: AiSettings = serde_json::from_str(r#"{"provider":"Claude"}"#).unwrap();
        assert_eq!(s.provider, Provider::Claude);
        assert_eq!(s.ollama_url, DEFAULT_OLLAMA_URL);
        assert_eq!(s.claude_code_model, claude_code::DEFAULT_MODEL);
    }
}
