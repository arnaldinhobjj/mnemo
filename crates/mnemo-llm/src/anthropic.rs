//! Claude through Anthropic's Messages API (`POST /v1/messages`), streamed.
//!
//! There is no official Anthropic SDK for Rust, so this speaks raw HTTP with server-sent
//! events (SSE). It is blocking: run [`stream`] on a worker thread and pass events to the
//! UI through a channel.
//!
//! Request shape (API version `2026-10-21`): the model, `max_tokens`, `stream: true`, the
//! system prompt as two blocks (a stable one marked for prompt caching, then the current
//! context), the conversation, and `output_config.effort`. Thinking is left out, which
//! means adaptive thinking on current models. Opus and Sonnet ask for server-side
//! fallbacks (`fallbacks: "default"`), so a request a safety classifier declines is
//! answered by a fallback model instead of failing.
//!
//! A request that finds Claude busy (overloaded, rate limited, a passing server error or no
//! connection) is sent again after a growing wait, as long as nothing of the reply has been
//! shown yet: see [`Retry::chat`] and [`Event::Retrying`].
//!
//! While Claude thinks before its first words the stream says so ([`Event::Thinking`]):
//! thinking text is omitted by default on current models, so only the block's start is
//! seen. Each reply ends with what it used ([`Event::Usage`]), priced by [`price`].

use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{json, Value};

#[cfg(not(target_arch = "wasm32"))]
use crate::video::{jitter, nap, Retry};

pub const API_VERSION: &str = "2026-10-21";
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";
/// Beta that turns on server-side refusal fallbacks.
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// Where to send requests and the key to send.
#[derive(Clone)]
pub struct Config {
    pub api_key: String,
    /// `https://api.anthropic.com` unless `ANTHROPIC_BASE_URL` says otherwise (tests point it
    /// at a local server).
    pub base_url: String,
}

impl std::fmt::Debug for Config {
    // Never print the key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("api_key", &"…")
            .field("base_url", &self.base_url)
            .finish()
    }
}

impl Config {
    pub fn new(api_key: impl Into<String>) -> Self {
        Config {
            api_key: api_key.into(),
            base_url: std::env::var("ANTHROPIC_BASE_URL")
                .ok()
                .filter(|u| !u.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
        }
    }
}

/// The Claude models offered in the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Opus,
    Sonnet,
    Haiku,
}

impl Model {
    pub fn id(self) -> &'static str {
        match self {
            Model::Opus => "claude-opus-5-6",
            Model::Sonnet => "claude-sonnet-5-5",
            Model::Haiku => "claude-haiku-5-5",
        }
    }

    /// Haiku has no server-side fallback.
    pub fn has_fallbacks(self) -> bool {
        !matches!(self, Model::Haiku)
    }
}

/// How hard the model thinks before answering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub struct Turn {
    pub role: Role,
    pub text: String,
    /// Pictures sent with the text (a photo of a problem, a screenshot).
    pub images: Vec<Image>,
}

impl Turn {
    pub fn new(role: Role, text: impl Into<String>) -> Turn {
        Turn {
            role,
            text: text.into(),
            images: Vec::new(),
        }
    }
}

/// A picture for Claude to look at: PNG, JPEG, GIF or WebP, base64-encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub media_type: &'static str,
    pub data: String,
}

/// Largest picture Claude takes.
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;

impl Image {
    /// The media type for a file extension Claude reads, if it is one.
    pub fn media_type(ext: &str) -> Option<&'static str> {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Some("image/png"),
            "jpg" | "jpeg" => Some("image/jpeg"),
            "gif" => Some("image/gif"),
            "webp" => Some("image/webp"),
            _ => None,
        }
    }

    /// A picture from a file's bytes and extension, or why it can't be sent.
    pub fn from_file(bytes: &[u8], ext: &str) -> Result<Image, String> {
        let media_type = Image::media_type(ext)
            .ok_or_else(|| "Claude reads PNG, JPEG, GIF and WebP pictures.".to_string())?;
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(format!(
                "The picture is {} MB; Claude takes up to 5 MB.",
                bytes.len().div_ceil(1024 * 1024)
            ));
        }
        Ok(Image {
            media_type,
            data: crate::base64::encode(bytes),
        })
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    pub model: Model,
    /// Instructions that stay the same between requests (cached).
    pub system: String,
    /// What is on screen right now (sent after the cached part).
    pub context: String,
    pub turns: Vec<Turn>,
    pub effort: Effort,
    pub max_tokens: u32,
    /// Lets Claude search the web, at most this many times in the request (`None`: no
    /// search). Each page a search returns is reported as [`Event::Source`].
    pub web_search: Option<u32>,
}

/// What the stream reports, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The model that is answering (it can differ from the one asked after a fallback).
    Started { model: String },
    /// The model started thinking (its thoughts are not shown, only that it is thinking).
    Thinking,
    /// A piece of the reply's text.
    Text(String),
    /// A model declined and a fallback model carried on.
    FellBack { from: String, to: String },
    /// Claude started a web search.
    Searching,
    /// A page a web search returned.
    Source { title: String, url: String },
    /// The reply is complete. `stop_reason` is `end_turn`, `max_tokens`, `refusal`, ….
    Done { stop_reason: String },
    /// Claude was busy (or out of reach) before any of the reply arrived; the same request
    /// goes again after `wait`. `attempt` is the try about to start (2 for the first
    /// retry) of `tries` in all; `reason` is fit to show to the user.
    Retrying {
        wait: Duration,
        attempt: u32,
        tries: u32,
        reason: String,
    },
    /// What the reply used, sent once just before [`Event::Done`] when the server says.
    Usage(Usage),
    /// The request failed; the message is fit to show to the user.
    Failed(String),
}

/// The tokens one reply used.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    /// The model that answered (after a fallback, the fallback).
    pub model: String,
    /// Input read at the full price.
    pub input: u64,
    /// Input read back from the prompt cache.
    pub cache_read: u64,
    /// Input written to the prompt cache.
    pub cache_write: u64,
    /// The reply, thinking included.
    pub output: u64,
    /// A model on the learner's own computer: nothing to pay.
    pub local: bool,
}

impl Usage {
    /// All the input, whatever it cost.
    pub fn prompt(&self) -> u64 {
        self.input + self.cache_read + self.cache_write
    }

    /// What it cost in US dollars, at the list prices in [`price`]; zero for a local model,
    /// `None` for a model whose price isn't known.
    pub fn cost(&self) -> Option<f64> {
        if self.local {
            return Some(0.0);
        }
        let p = price(&self.model, self.prompt())?;
        let m = |tokens: u64, per_million: f64| tokens as f64 * per_million / 1_000_000.0;
        Some(
            m(self.input, p.input)
                + m(self.cache_read, p.cache_read)
                + m(self.cache_write, p.input * 1.25)
                + m(self.output, p.output),
        )
    }
}

/// When the prices in [`price`] were last checked against Anthropic's list.
pub const PRICES_CHECKED: &str = "2026-11-03";

/// A model's list price in US dollars per million tokens. Writing to the 5-minute prompt
/// cache costs 1.25 times the input price.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
}

/// The price of `model` (an API model id, as [`Event::Started`] names it) for a request
/// whose whole prompt is `prompt` tokens (Haiku costs more past 100,000). The app's three
/// models and the ones their fallbacks may hand over to; `None` for any other.
pub fn price(model: &str, prompt: u64) -> Option<Price> {
    let p = |input: f64, output: f64, cache_read: f64| Price {
        input,
        output,
        cache_read,
    };
    // Longest ids first, so "claude-opus-5-5" isn't read as "claude-opus-5".
    Some(match model {
        m if m.starts_with("claude-opus-5-6") => p(4.0, 20.0, 0.20),
        m if m.starts_with("claude-opus-5-5") => p(4.0, 20.0, 0.20),
        m if m.starts_with("claude-sonnet-5-5") => p(2.0, 10.0, 0.10),
        m if m.starts_with("claude-haiku-5-5") && prompt > 100_000 => p(0.50, 2.50, 0.05),
        m if m.starts_with("claude-haiku-5-5") => p(0.10, 0.50, 0.01),
        m if m.starts_with("claude-opus-5") => p(5.0, 25.0, 0.50),
        m if m.starts_with("claude-opus-4-8") => p(5.0, 25.0, 0.50),
        m if m.starts_with("claude-sonnet-5") => p(2.0, 10.0, 0.20),
        _ => return None,
    })
}

/// Builds the JSON body for a request.
pub fn body(req: &Request) -> Value {
    let mut system = vec![json!({
        "type": "text",
        "text": req.system,
        "cache_control": {"type": "ephemeral"},
    })];
    if !req.context.trim().is_empty() {
        system.push(json!({"type": "text", "text": req.context}));
    }
    let mut body = json!({
        "model": req.model.id(),
        "max_tokens": req.max_tokens,
        "stream": true,
        "system": system,
        "messages": messages(&req.turns),
        "output_config": {"effort": req.effort.as_str()},
    });
    if req.model.has_fallbacks() {
        body["fallbacks"] = json!("default");
    }
    if let Some(max_uses) = req.web_search {
        // The basic search tool on purpose: its results arrive as blocks in the reply, so
        // the app can see exactly which pages were returned. The newer versions filter
        // results in a sandbox first, and the pages may then not be listed.
        body["tools"] = json!([{
            "type": "web_search_20250305",
            "name": "web_search",
            "max_uses": max_uses,
        }]);
    }
    body
}

/// The conversation as API messages: empty turns dropped, neighbouring turns from the same
/// side merged (roles must alternate), and leading assistant turns removed (the first
/// message must be the user's).
pub fn messages(turns: &[Turn]) -> Vec<Value> {
    let mut out: Vec<(Role, String, Vec<&Image>)> = Vec::new();
    for t in turns {
        let text = t.text.trim();
        if text.is_empty() && t.images.is_empty() {
            continue;
        }
        if out.is_empty() && t.role == Role::Assistant {
            continue;
        }
        match out.last_mut() {
            Some((role, prev, images)) if *role == t.role => {
                if !text.is_empty() {
                    prev.push_str("\n\n");
                    prev.push_str(text);
                }
                images.extend(&t.images);
            }
            _ => out.push((t.role, text.to_string(), t.images.iter().collect())),
        }
    }
    out.into_iter()
        .map(|(role, text, images)| {
            let role = if role == Role::User {
                "user"
            } else {
                "assistant"
            };
            if images.is_empty() {
                return json!({ "role": role, "content": text });
            }
            // Pictures first, then the words about them.
            let mut content: Vec<Value> = images
                .iter()
                .map(|i| {
                    json!({
                        "type": "image",
                        "source": { "type": "base64", "media_type": i.media_type, "data": i.data },
                    })
                })
                .collect();
            if !text.is_empty() {
                content.push(json!({ "type": "text", "text": text }));
            }
            json!({ "role": role, "content": content })
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
impl Retry {
    /// How patient a Claude request is: four tries, waiting about 2, 4 and 8 s between
    /// them, or what the API's `Retry-After` asks for (at most 32 s).
    /// `MNEMO_CLAUDE_RETRY_MS` sets the first wait, for tests.
    pub fn chat() -> Retry {
        let first = std::env::var("MNEMO_CLAUDE_RETRY_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .map_or(Duration::from_secs(2), Duration::from_millis);
        Retry {
            tries: 4,
            first,
            longest: (first * 8).max(Duration::from_millis(1)),
        }
    }
}

/// Why one try failed, and whether trying again may work.
#[derive(Debug, Clone, PartialEq)]
struct Failure {
    message: String,
    /// Busy, rate limited, a passing server error, or no connection; and nothing of the
    /// reply was shown yet, so sending the request again repeats nothing.
    passing: bool,
    /// How long the API asked to wait (`Retry-After`).
    retry_after: Option<Duration>,
}

impl Failure {
    fn last(message: impl Into<String>) -> Self {
        Failure {
            message: message.into(),
            passing: false,
            retry_after: None,
        }
    }
}

/// HTTP statuses that say "not now" rather than "never": rate limited, server trouble,
/// overloaded.
pub fn passing_status(code: u16) -> bool {
    matches!(code, 429 | 500 | 502 | 503 | 504 | 529)
}

/// Sends `req` and calls `on_event` for each event until the reply ends, fails, or `cancel`
/// is set. Blocking. Always ends with [`Event::Done`] or [`Event::Failed`] unless cancelled.
/// A busy Claude is asked again ([`Retry::chat`]), each wait announced with
/// [`Event::Retrying`].
#[cfg(not(target_arch = "wasm32"))]
pub fn stream(
    config: &Config,
    req: &Request,
    cancel: &AtomicBool,
    mut on_event: impl FnMut(Event),
) {
    stream_with(config, req, cancel, Retry::chat(), &mut on_event);
}

/// [`stream`] with a chosen retry policy.
#[cfg(not(target_arch = "wasm32"))]
pub fn stream_with(
    config: &Config,
    req: &Request,
    cancel: &AtomicBool,
    retry: Retry,
    on_event: &mut impl FnMut(Event),
) {
    let url = format!("{}/v1/messages", config.base_url.trim_end_matches('/'));
    let local = url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost");
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        // A long answer can pause while the model thinks; keep reading.
        .timeout_read(Duration::from_secs(300))
        .try_proxy_from_env(!local)
        .build();
    let body = body(req).to_string();
    let tries = retry.tries.max(1);
    let mut n = 0;
    loop {
        let Some(failure) = try_once(config, req, &agent, &url, &body, cancel, on_event) else {
            return;
        };
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if !failure.passing || n + 1 >= tries {
            on_event(Event::Failed(failure.message));
            return;
        }
        let wait = match failure.retry_after {
            Some(_) => retry.delay(n, failure.retry_after),
            None => jitter(retry.delay(n, None)),
        };
        on_event(Event::Retrying {
            wait,
            attempt: n + 2,
            tries,
            reason: failure.message,
        });
        if !nap(wait, cancel) {
            return;
        }
        n += 1;
    }
}

/// One request. `None` when the reply ended (done, or cancelled); otherwise why it failed.
#[cfg(not(target_arch = "wasm32"))]
fn try_once(
    config: &Config,
    req: &Request,
    agent: &ureq::Agent,
    url: &str,
    body: &str,
    cancel: &AtomicBool,
    on_event: &mut impl FnMut(Event),
) -> Option<Failure> {
    let mut call = agent
        .post(url)
        .set("content-type", "application/json")
        .set("x-api-key", &config.api_key)
        .set("anthropic-version", API_VERSION);
    if req.model.has_fallbacks() {
        call = call.set("anthropic-beta", FALLBACK_BETA);
    }
    match call.send_string(body) {
        Ok(r) => read(r.into_reader(), cancel, on_event),
        Err(ureq::Error::Status(code, r)) => {
            let retry_after = r
                .header("retry-after")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(Duration::from_secs);
            let text = r.into_string().unwrap_or_default();
            Some(Failure {
                message: http_error(code, &text),
                passing: passing_status(code),
                retry_after,
            })
        }
        Err(e) => Some(Failure {
            message: format!(
                "Couldn't reach Claude ({}). Check your internet connection.",
                short(&e.to_string())
            ),
            passing: true,
            retry_after: None,
        }),
    }
}

/// Reads an SSE body and turns it into [`Event`]s.
pub fn read_events(body: impl Read, cancel: &AtomicBool, on_event: &mut impl FnMut(Event)) {
    if let Some(f) = read(body, cancel, on_event) {
        on_event(Event::Failed(f.message));
    }
}

/// [`read_events`], handing back a failure instead of reporting it. A failure counts as
/// passing only while nothing of the reply (text, a search, a fallback) has been shown.
fn read(body: impl Read, cancel: &AtomicBool, on_event: &mut impl FnMut(Event)) -> Option<Failure> {
    let mut shown = false;
    let mut forward = |e: Event| {
        shown |= !matches!(e, Event::Started { .. } | Event::Thinking | Event::Usage(_));
        on_event(e);
    };
    let failure = read_inner(body, cancel, &mut forward);
    failure.map(|mut f| {
        f.passing &= !shown;
        f
    })
}

fn read_inner(
    body: impl Read,
    cancel: &AtomicBool,
    on_event: &mut impl FnMut(Event),
) -> Option<Failure> {
    let mut parser = Parser::default();
    let mut data = String::new();
    for line in BufReader::new(body).lines() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                return Some(Failure {
                    message: format!(
                        "The connection to Claude dropped ({}).",
                        short(&e.to_string())
                    ),
                    passing: true,
                    retry_after: None,
                });
            }
        };
        if let Some(d) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(d.trim_start());
        } else if line.is_empty() && !data.is_empty() {
            let finished = parser.handle(&data, on_event);
            data.clear();
            if finished {
                return parser.failure;
            }
        }
    }
    if !data.is_empty() && parser.handle(&data, on_event) {
        return parser.failure;
    }
    if cancel.load(Ordering::Relaxed) || parser.done {
        return None;
    }
    Some(Failure {
        message: "The reply ended early.".into(),
        passing: true,
        retry_after: None,
    })
}

/// Turns the `data:` payloads of a stream into events.
#[derive(Default)]
struct Parser {
    model: String,
    /// What the server reported so far (`message_start`, then `message_delta`).
    usage: Option<Usage>,
    stop_reason: Option<String>,
    done: bool,
    /// The stream's own `error` event, if it sent one.
    failure: Option<Failure>,
}

impl Parser {
    /// Takes in a `usage` object. `message_delta`'s counts are running totals for the
    /// whole reply, so each one given replaces the one before.
    fn count(&mut self, usage: &Value) {
        if !usage.is_object() {
            return;
        }
        let u = self.usage.get_or_insert_with(Usage::default);
        let set = |field: &str, slot: &mut u64| {
            if let Some(n) = usage[field].as_u64() {
                *slot = n;
            }
        };
        set("input_tokens", &mut u.input);
        set("cache_read_input_tokens", &mut u.cache_read);
        set("cache_creation_input_tokens", &mut u.cache_write);
        set("output_tokens", &mut u.output);
    }

    /// Returns true once the stream is over.
    fn handle(&mut self, data: &str, on_event: &mut impl FnMut(Event)) -> bool {
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            return false;
        };
        match v["type"].as_str().unwrap_or_default() {
            "message_start" => {
                self.model = v["message"]["model"].as_str().unwrap_or_default().into();
                self.count(&v["message"]["usage"]);
                on_event(Event::Started {
                    model: self.model.clone(),
                });
            }
            "content_block_start" => {
                let block = &v["content_block"];
                if block["type"] == "fallback" {
                    let name = |side: &str| {
                        block[side]["model"]
                            .as_str()
                            .unwrap_or("another model")
                            .to_string()
                    };
                    on_event(Event::FellBack {
                        from: name("from"),
                        to: name("to"),
                    });
                } else if block["type"] == "thinking" || block["type"] == "redacted_thinking" {
                    on_event(Event::Thinking);
                } else if block["type"] == "text" {
                    if let Some(t) = block["text"].as_str().filter(|t| !t.is_empty()) {
                        on_event(Event::Text(t.into()));
                    }
                } else if block["type"] == "server_tool_use" && block["name"] == "web_search" {
                    on_event(Event::Searching);
                } else if block["type"] == "web_search_tool_result" {
                    // A list of results; a failed search has an error object instead.
                    for r in block["content"].as_array().into_iter().flatten() {
                        if let Some(url) = r["url"].as_str().filter(|u| !u.is_empty()) {
                            on_event(Event::Source {
                                title: r["title"].as_str().unwrap_or_default().into(),
                                url: url.into(),
                            });
                        }
                    }
                }
            }
            "content_block_delta" => {
                if v["delta"]["type"] == "text_delta" {
                    if let Some(t) = v["delta"]["text"].as_str() {
                        on_event(Event::Text(t.into()));
                    }
                }
            }
            "message_delta" => {
                if let Some(r) = v["delta"]["stop_reason"].as_str() {
                    self.stop_reason = Some(r.into());
                }
                self.count(&v["usage"]);
            }
            "message_stop" => {
                self.done = true;
                if let Some(mut usage) = self.usage.take() {
                    usage.model = self.model.clone();
                    on_event(Event::Usage(usage));
                }
                on_event(Event::Done {
                    stop_reason: self.stop_reason.take().unwrap_or_else(|| "end_turn".into()),
                });
                return true;
            }
            "error" => {
                self.done = true;
                let kind = v["error"]["type"].as_str().unwrap_or_default();
                let message = v["error"]["message"].as_str().unwrap_or_default();
                self.failure = Some(match kind {
                    "overloaded_error" | "rate_limit_error" | "api_error" => Failure {
                        message: if kind == "rate_limit_error" {
                            "Too many requests for this API key right now. Wait a moment and try again.".into()
                        } else {
                            "Claude is overloaded right now. Try again in a moment.".into()
                        },
                        passing: true,
                        retry_after: None,
                    },
                    _ => Failure::last(format!("Claude stopped with an error: {}", short(message))),
                });
                return true;
            }
            _ => {}
        }
        false
    }
}

/// Reads a stream that arrives in pieces, for a caller that does its own networking (the
/// web version, where the browser fetches). Feed it the body as it comes, then call
/// [`Feed::end`].
#[derive(Default)]
pub struct Feed {
    parser: Parser,
    /// A line still arriving.
    rest: Vec<u8>,
    data: String,
    shown: bool,
}

/// How a fed stream went wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    pub message: String,
    /// Asking again may work, and repeats nothing: none of the reply was shown yet.
    pub passing: bool,
}

impl Feed {
    /// Takes the next bytes. Returns true once the reply is over (done or failed).
    pub fn push(&mut self, bytes: &[u8], on_event: &mut impl FnMut(Event)) -> bool {
        self.rest.extend_from_slice(bytes);
        while let Some(end) = self.rest.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.rest.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end_matches(['\n', '\r']);
            if let Some(d) = line.strip_prefix("data:") {
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(d.trim_start());
            } else if line.is_empty() && self.handle(on_event) {
                return true;
            }
        }
        false
    }

    fn handle(&mut self, on_event: &mut impl FnMut(Event)) -> bool {
        let data = std::mem::take(&mut self.data);
        if data.is_empty() {
            return false;
        }
        let shown = &mut self.shown;
        self.parser.handle(&data, &mut |e: Event| {
            *shown |= !matches!(e, Event::Started { .. } | Event::Thinking | Event::Usage(_));
            on_event(e);
        })
    }

    /// The body ended. `None` when the reply was complete, otherwise why it failed.
    pub fn end(&mut self, on_event: &mut impl FnMut(Event)) -> Option<Stopped> {
        self.push(b"\n\n", on_event);
        let f = match self.parser.failure.take() {
            Some(f) => f,
            None if self.parser.done => return None,
            None => Failure {
                message: "The reply ended early.".into(),
                passing: true,
                retry_after: None,
            },
        };
        Some(Stopped {
            message: f.message,
            passing: f.passing && !self.shown,
        })
    }
}

/// A message for an HTTP error status, using the API's own message when there is one.
pub fn http_error(code: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_default();
    let what = match code {
        401 => "The API key was rejected. Check it in Connect Claude.".to_string(),
        403 => "This API key isn't allowed to use that model.".to_string(),
        429 => "Too many requests for this API key right now. Wait a moment and try again.".into(),
        529 | 503 => "Claude is overloaded right now. Try again in a moment.".into(),
        400 => "Claude couldn't accept the request.".into(),
        _ => format!("Claude returned an error (HTTP {code})."),
    };
    if detail.is_empty() {
        what
    } else {
        format!("{what} ({})", short(&detail))
    }
}

fn short(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() > 200 {
        s.chars().take(200).collect::<String>() + "…"
    } else {
        s.to_string()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn a_reply_fed_in_small_pieces_reads_the_same() {
        let sse = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"model\":\"m\"}}\n\n\
            data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"H\u{e9}llo\"}}\r\n\r\n\
            data: {\"type\":\"message_stop\"}\n\n";
        for size in [1, 3, 7, 1000] {
            let (mut feed, mut events) = (Feed::default(), Vec::new());
            for piece in sse.as_bytes().chunks(size) {
                feed.push(piece, &mut |e| events.push(e));
            }
            assert_eq!(feed.end(&mut |e| events.push(e)), None);
            assert!(
                events.contains(&Event::Text("H\u{e9}llo".into())),
                "{events:?}"
            );
            assert_eq!(events.len(), 3);
        }
        let mut feed = Feed::default();
        feed.push(&sse.as_bytes()[..80], &mut |_| {});
        let stopped = feed.end(&mut |_| {}).unwrap();
        assert!(stopped.passing);
        let mut feed = Feed::default();
        let end = sse.find("data: {\"type\":\"message_stop").unwrap();
        feed.push(&sse.as_bytes()[..end], &mut |_| {});
        assert!(!feed.end(&mut |_| {}).unwrap().passing);
    }

    fn turn(role: Role, text: &str) -> Turn {
        Turn::new(role, text)
    }

    #[test]
    fn pictures_go_before_the_words_in_their_message() {
        let png = Image::from_file(b"\x89PNG", "PNG").unwrap();
        assert_eq!(png.media_type, "image/png");
        let mut asked = turn(Role::User, "Help me with this");
        asked.images.push(png);
        let m = messages(&[
            asked,
            turn(Role::Assistant, "Sure."),
            turn(Role::User, "Next"),
        ]);
        assert_eq!(m[0]["content"][0]["type"], "image");
        assert_eq!(m[0]["content"][0]["source"]["media_type"], "image/png");
        assert_eq!(m[0]["content"][1]["text"], "Help me with this");
        assert_eq!(m[2]["content"], "Next", "plain text without pictures");
        assert!(Image::from_file(b"x", "bmp").is_err());
        assert!(Image::from_file(&vec![0; MAX_IMAGE_BYTES + 1], "png").is_err());
    }

    fn request(model: Model) -> Request {
        Request {
            model,
            system: "You are a tutor.".into(),
            context: "On screen: an engine.".into(),
            turns: vec![turn(Role::User, "What is a cam?")],
            effort: Effort::Low,
            max_tokens: 64000,
            web_search: None,
        }
    }

    #[test]
    fn body_has_model_caching_effort_and_fallbacks() {
        let b = body(&request(Model::Opus));
        assert_eq!(b["model"], "claude-opus-5-6");
        assert_eq!(b["stream"], true);
        assert_eq!(b["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(b["system"][1]["text"], "On screen: an engine.");
        assert_eq!(b["output_config"]["effort"], "low");
        assert_eq!(b["fallbacks"], "default");
        assert!(b.get("thinking").is_none(), "adaptive thinking by default");
        assert!(body(&request(Model::Haiku)).get("fallbacks").is_none());
    }

    #[test]
    fn messages_alternate_and_start_with_the_user() {
        let m = messages(&[
            turn(Role::Assistant, "Hello!"),
            turn(Role::User, "first"),
            turn(Role::Assistant, ""),
            turn(Role::User, "second"),
            turn(Role::Assistant, "answer"),
            turn(Role::User, "  third "),
        ]);
        let roles: Vec<&str> = m.iter().map(|v| v["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["user", "assistant", "user"]);
        assert_eq!(m[0]["content"], "first\n\nsecond");
        assert_eq!(m[2]["content"], "third");
    }

    const SSE: &str = "event: message_start\n\
data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"model\":\"claude-opus-5-5\",\"usage\":{\"input_tokens\":1200,\"cache_read_input_tokens\":8000,\"cache_creation_input_tokens\":0,\"output_tokens\":1}}}\n\n\
event: content_block_start\n\
data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n\
event: content_block_start\n\
data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n\
event: content_block_delta\n\
data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"A cam \"}}\n\n\
event: ping\n\
data: {\"type\":\"ping\"}\n\n\
event: content_block_delta\n\
data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"pushes.\"}}\n\n\
event: message_delta\n\
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":4}}\n\n\
event: message_stop\n\
data: {\"type\":\"message_stop\"}\n\n";

    fn collect(body: &str) -> Vec<Event> {
        let mut out = Vec::new();
        read_events(body.as_bytes(), &AtomicBool::new(false), &mut |e| {
            out.push(e)
        });
        out
    }

    #[test]
    fn parses_a_streamed_reply() {
        assert_eq!(
            collect(SSE),
            vec![
                Event::Started {
                    model: "claude-opus-5-5".into()
                },
                Event::Thinking,
                Event::Text("A cam ".into()),
                Event::Text("pushes.".into()),
                Event::Usage(Usage {
                    model: "claude-opus-5-5".into(),
                    input: 1200,
                    cache_read: 8000,
                    cache_write: 0,
                    output: 4,
                    local: false,
                }),
                Event::Done {
                    stop_reason: "end_turn".into()
                },
            ]
        );
    }

    #[test]
    fn a_reply_is_priced_by_the_model_that_answered() {
        let usage = |model: &str| Usage {
            model: model.into(),
            input: 1_000_000,
            cache_read: 1_000_000,
            cache_write: 1_000_000,
            output: 1_000_000,
            local: false,
        };
        // Opus 5.5: $4 in, $0.20 cached, $5 written to the cache, $20 out.
        let opus = usage("claude-opus-5-5").cost().unwrap();
        assert!((opus - 29.20).abs() < 1e-9, "{opus}");
        let sonnet = usage("claude-sonnet-5-5").cost().unwrap();
        assert!((sonnet - 14.60).abs() < 1e-9, "{sonnet}");
        // Haiku past 100,000 prompt tokens costs five times as much.
        let small = Usage {
            input: 1000,
            output: 1000,
            ..usage("claude-haiku-5-5")
        };
        let small = Usage {
            cache_read: 0,
            cache_write: 0,
            ..small
        };
        assert!((small.cost().unwrap() - 0.0006).abs() < 1e-12);
        assert_eq!(price("claude-haiku-5-5", 200_000).unwrap().input, 0.50);
        // A fallback is priced as itself, not as the model asked for.
        assert_eq!(price("claude-opus-5", 0).unwrap().input, 5.0);
        assert_eq!(price("claude-opus-5-6", 0).unwrap().input, 4.0);
        assert_eq!(price("claude-opus-5-5", 0).unwrap().input, 4.0);
        assert_eq!(usage("some-new-model").cost(), None);
        let local = Usage {
            local: true,
            ..usage("llama3.2")
        };
        assert_eq!(local.cost(), Some(0.0));
        assert_eq!(local.prompt(), 3_000_000);
    }

    #[test]
    fn web_search_is_asked_for_and_its_pages_reported() {
        assert!(body(&request(Model::Opus)).get("tools").is_none());
        let mut req = request(Model::Opus);
        req.web_search = Some(6);
        let b = body(&req);
        assert_eq!(b["tools"][0]["type"], "web_search_20250305");
        assert_eq!(b["tools"][0]["name"], "web_search");
        assert_eq!(b["tools"][0]["max_uses"], 6);

        let sse = concat!(
            "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":",
            "{\"type\":\"server_tool_use\",\"id\":\"s1\",\"name\":\"web_search\",\"input\":{}}}\n\n",
            "data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":",
            "{\"type\":\"web_search_tool_result\",\"tool_use_id\":\"s1\",\"content\":[",
            "{\"type\":\"web_search_result\",\"title\":\"Camshaft\",\"url\":\"https://example.org/cam\"},",
            "{\"type\":\"web_search_result\",\"title\":\"No address\",\"url\":\"\"}]}}\n\n",
            "data: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":",
            "{\"type\":\"web_search_tool_result\",\"tool_use_id\":\"s2\",\"content\":",
            "{\"type\":\"web_search_tool_result_error\",\"error_code\":\"max_uses_exceeded\"}}}\n\n",
            "data: {\"type\":\"message_stop\"}\n\n",
        );
        assert_eq!(
            collect(sse),
            vec![
                Event::Searching,
                Event::Source {
                    title: "Camshaft".into(),
                    url: "https://example.org/cam".into()
                },
                Event::Done {
                    stop_reason: "end_turn".into()
                },
            ]
        );
    }

    #[test]
    fn reports_fallbacks_errors_and_cut_off_streams() {
        let fallback = "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"fallback\",\"from\":{\"model\":\"claude-opus-5-5\"},\"to\":{\"model\":\"claude-opus-4-8\"}}}\n\n";
        assert_eq!(
            collect(fallback)[0],
            Event::FellBack {
                from: "claude-opus-5-5".into(),
                to: "claude-opus-4-8".into()
            }
        );
        let error = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
        assert!(matches!(&collect(error)[0], Event::Failed(m) if m.contains("overloaded")));
        let cut = &SSE[..SSE.find("event: message_delta").unwrap()];
        assert!(matches!(collect(cut).last(), Some(Event::Failed(_))));
    }

    #[test]
    fn http_errors_read_well() {
        let body = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
        let m = http_error(401, body);
        assert!(m.contains("API key was rejected") && m.contains("invalid x-api-key"));
        assert!(http_error(500, "not json").contains("HTTP 500"));
    }

    /// End to end against a local server that checks the headers and plays back a stream.
    #[test]
    fn streams_from_a_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(sock.try_clone().unwrap());
            let mut head = String::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                head.push_str(&line);
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            write!(
                sock,
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{SSE}"
            )
            .unwrap();
            (head, String::from_utf8(body).unwrap())
        });
        let config = Config {
            api_key: "test-key".into(),
            base_url: format!("http://127.0.0.1:{port}"),
        };
        let mut events = Vec::new();
        stream(
            &config,
            &request(Model::Sonnet),
            &AtomicBool::new(false),
            |e| events.push(e),
        );
        let (head, body) = server.join().unwrap();
        let head = head.to_ascii_lowercase();
        assert!(head.starts_with("post /v1/messages"));
        assert!(head.contains("x-api-key: test-key"));
        assert!(head.contains(&format!("anthropic-version: {API_VERSION}")));
        assert!(head.contains(FALLBACK_BETA));
        assert!(body.contains("claude-sonnet-5-5"));
        assert_eq!(events.len(), 6, "{events:?}");
        assert!(matches!(events.last(), Some(Event::Done { .. })));
    }

    /// Serves one canned answer per connection, in order, and reports how many requests came.
    pub(crate) fn serve(answers: Vec<String>) -> (String, std::thread::JoinHandle<usize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let server = std::thread::spawn(move || {
            let mut count = 0;
            for answer in answers {
                let (mut sock, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(sock.try_clone().unwrap());
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                sock.write_all(answer.as_bytes()).unwrap();
                count += 1;
            }
            count
        });
        (url, server)
    }

    pub(crate) fn status(code: u16, extra: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {code} Busy\r\ncontent-type: application/json\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    pub(crate) fn ok(sse: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{sse}"
        )
    }

    const QUICK: Retry = Retry {
        tries: 4,
        first: Duration::from_millis(5),
        longest: Duration::from_millis(40),
    };

    fn run(url: String, retry: Retry) -> Vec<Event> {
        let config = Config {
            api_key: "test-key".into(),
            base_url: url,
        };
        let mut events = Vec::new();
        stream_with(
            &config,
            &request(Model::Opus),
            &AtomicBool::new(false),
            retry,
            &mut |e| events.push(e),
        );
        events
    }

    const OVERLOADED: &str =
        r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;

    #[test]
    fn a_busy_claude_is_asked_again_until_it_answers() {
        let (url, server) = serve(vec![
            status(529, "", OVERLOADED),
            status(429, "retry-after: 0\r\n", "{}"),
            ok(SSE),
        ]);
        let events = run(url, QUICK);
        assert_eq!(server.join().unwrap(), 3);
        let waits: Vec<(u32, u32)> = events
            .iter()
            .filter_map(|e| match e {
                Event::Retrying { attempt, tries, .. } => Some((*attempt, *tries)),
                _ => None,
            })
            .collect();
        assert_eq!(waits, [(2, 4), (3, 4)]);
        assert!(
            matches!(&events[0], Event::Retrying { reason, .. } if reason.contains("overloaded"))
        );
        // The API's Retry-After is followed (0 s here), not the doubled wait.
        assert!(matches!(&events[1], Event::Retrying { wait, .. } if wait.is_zero()));
        assert!(matches!(events.last(), Some(Event::Done { .. })));
        assert!(!events.iter().any(|e| matches!(e, Event::Failed(_))));
    }

    #[test]
    fn gives_up_after_the_last_try_and_never_retries_a_bad_key() {
        let busy = (0..3).map(|_| status(529, "", OVERLOADED)).collect();
        let (url, server) = serve(busy);
        let events = run(url, Retry { tries: 3, ..QUICK });
        assert_eq!(server.join().unwrap(), 3);
        assert_eq!(events.len(), 3, "{events:?}");
        assert!(matches!(&events[2], Event::Failed(m) if m.contains("overloaded")));

        let bad = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
        let (url, server) = serve(vec![status(401, "", bad)]);
        let events = run(url, QUICK);
        assert_eq!(server.join().unwrap(), 1);
        assert!(matches!(&events[..], [Event::Failed(m)] if m.contains("rejected")));
    }

    #[test]
    fn an_overload_mid_stream_is_retried_only_before_any_text() {
        let start =
            "data: {\"type\":\"message_start\",\"message\":{\"model\":\"claude-opus-5-5\"}}\n\n";
        let error = "data: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
        let text = "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"A cam \"}}\n\n";

        // Nothing shown yet: asked again, and the second answer arrives.
        let (url, server) = serve(vec![ok(&format!("{start}{error}")), ok(SSE)]);
        let events = run(url, QUICK);
        assert_eq!(server.join().unwrap(), 2);
        assert!(events.iter().any(|e| matches!(e, Event::Retrying { .. })));
        assert!(matches!(events.last(), Some(Event::Done { .. })));

        // Thinking shows no words, so an overload while thinking is asked again too.
        let thinking = "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n";
        let (url, server) = serve(vec![ok(&format!("{start}{thinking}{error}")), ok(SSE)]);
        let events = run(url, QUICK);
        assert_eq!(server.join().unwrap(), 2);
        assert!(events.iter().any(|e| matches!(e, Event::Retrying { .. })));
        assert!(matches!(events.last(), Some(Event::Done { .. })));

        // Half a reply shown: sending again would repeat it, so it fails as before.
        let (url, server) = serve(vec![ok(&format!("{start}{text}{error}"))]);
        let events = run(url, QUICK);
        assert_eq!(server.join().unwrap(), 1);
        assert!(!events.iter().any(|e| matches!(e, Event::Retrying { .. })));
        assert!(matches!(events.last(), Some(Event::Failed(m)) if m.contains("overloaded")));
    }

    #[test]
    fn cancelling_during_a_wait_ends_quietly() {
        let (url, server) = serve(vec![status(529, "", OVERLOADED)]);
        let config = Config {
            api_key: "test-key".into(),
            base_url: url,
        };
        let cancel = AtomicBool::new(false);
        let mut events = Vec::new();
        stream_with(
            &config,
            &request(Model::Opus),
            &cancel,
            Retry {
                tries: 4,
                first: Duration::from_secs(30),
                longest: Duration::from_secs(30),
            },
            &mut |e| {
                if matches!(e, Event::Retrying { .. }) {
                    cancel.store(true, Ordering::Relaxed);
                }
                events.push(e);
            },
        );
        assert_eq!(server.join().unwrap(), 1);
        assert_eq!(events.len(), 1, "{events:?}");
    }

    #[test]
    fn chat_retries_wait_two_four_then_eight_seconds() {
        let r = Retry {
            tries: 4,
            first: Duration::from_secs(2),
            longest: Duration::from_secs(16),
        };
        let waits: Vec<u64> = (0..3).map(|n| r.delay(n, None).as_secs()).collect();
        assert_eq!(waits, [2, 4, 8]);
        assert_eq!(r.delay(0, Some(Duration::from_secs(90))).as_secs(), 32);
        assert!(passing_status(529) && passing_status(429) && !passing_status(400));
    }
}
