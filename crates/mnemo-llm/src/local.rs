//! A model running on the learner's own computer, through the OpenAI-compatible chat API
//! that local servers speak (`POST <base>/chat/completions`, streamed): Ollama
//! (`http://localhost:11434/v1`), LM Studio (`http://localhost:1234/v1`), llama.cpp's server
//! and others.
//!
//! It takes the same [`Request`] as Claude and reports the same [`Event`]s, so the app's
//! chat does not care which one answers. What a local model cannot do here: web search (the
//! request's `web_search` is ignored, so Research first stays with Claude), prompt caching
//! and fallbacks. Blocking, like [`crate::anthropic::stream`].
//!
//! A busy server (429, 502, 503 or 504, as a server still loading its model may send, or
//! a stream that drops before any words) is asked again like a busy Claude
//! ([`Retry::chat`], [`Event::Retrying`]). A server that can't be reached at all is not:
//! it is most likely not running, and waiting won't start it. A reasoning model's
//! thinking is reported as [`Event::Thinking`], never as text, and the token counts as
//! [`Event::Usage`] when the server sends them.

use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{json, Value};

use crate::anthropic::{messages, Event, Request, Usage};
use crate::video::{jitter, nap, Retry};

/// Ollama's address, the default.
pub const DEFAULT_BASE_URL: &str = "http://localhost:11434/v1";
/// LM Studio's address.
pub const LM_STUDIO_BASE_URL: &str = "http://localhost:1234/v1";
/// A key for servers that ask for one (Ollama and LM Studio do not), when none is saved
/// from the app (`keys::Service::Local`).
pub const KEY_VAR: &str = "MNEMO_LOCAL_API_KEY";

/// Where the local server is and which of its models to use.
#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    /// The server's OpenAI-compatible address, ending in `/v1` for most servers.
    pub base_url: String,
    /// The model's name as the server lists it (`llama3.2`, `qwen3:8b`, …).
    pub model: String,
    /// The key sent as `Authorization: Bearer …`, for servers that ask for one. `None`
    /// falls back to [`KEY_VAR`].
    pub api_key: Option<String>,
}

impl std::fmt::Debug for Config {
    // Never print the key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key.as_ref().map(|_| "…"))
            .finish()
    }
}

impl Config {
    pub fn new(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Config {
            base_url: clean_url(&base_url.into()),
            model: model.into().trim().to_string(),
            api_key: None,
        }
    }

    /// The same, sending `key` (blank means none).
    pub fn with_key(mut self, key: Option<&str>) -> Self {
        self.api_key = key
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_string);
        self
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base_url)
    }
}

/// A typed address made usable: trimmed, `http://` added when no scheme was given, no
/// trailing slash, and the default when empty.
pub fn clean_url(typed: &str) -> String {
    let t = typed.trim().trim_end_matches('/');
    if t.is_empty() {
        DEFAULT_BASE_URL.to_string()
    } else if t.starts_with("http://") || t.starts_with("https://") {
        t.to_string()
    } else {
        format!("http://{t}")
    }
}

/// The JSON body for a request: the two system parts as one system message, then the
/// conversation.
pub fn body(config: &Config, req: &Request) -> Value {
    let mut system = req.system.trim().to_string();
    if !req.context.trim().is_empty() {
        system.push_str("\n\n");
        system.push_str(req.context.trim());
    }
    let mut all = Vec::new();
    if !system.is_empty() {
        all.push(json!({"role": "system", "content": system}));
    }
    all.extend(messages(&req.turns));
    let mut body = json!({
        "model": config.model,
        "stream": true,
        // Token counts in a last chunk; servers that don't know it leave it out.
        "stream_options": {"include_usage": true},
        "messages": all,
    });
    // A small limit is worth passing on (a routing decision); the tutor's large one is
    // more than most local models can hold, so the server's own limit applies.
    if req.max_tokens <= 8_192 {
        body["max_tokens"] = json!(req.max_tokens);
    }
    body
}

fn agent(read_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        // A local model can take a while to load before its first word.
        .timeout_read(Duration::from_secs(read_secs))
        // The server is on this computer or this network: never through a proxy.
        .try_proxy_from_env(false)
        .build()
}

/// The key to send: the config's, else [`KEY_VAR`], else none.
fn key(config: &Config) -> Option<String> {
    config.api_key.clone().or_else(|| {
        std::env::var(KEY_VAR)
            .ok()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
    })
}

fn with_key(call: ureq::Request, config: &Config) -> ureq::Request {
    match key(config) {
        Some(k) => call.set("authorization", &format!("Bearer {k}")),
        None => call,
    }
}

/// Sends `req` to the local model and calls `on_event` for each event until the reply ends,
/// fails, or `cancel` is set. Always ends with [`Event::Done`] or [`Event::Failed`] unless
/// cancelled. A busy server is asked again ([`Retry::chat`]), each wait announced with
/// [`Event::Retrying`].
pub fn stream(
    config: &Config,
    req: &Request,
    cancel: &AtomicBool,
    mut on_event: impl FnMut(Event),
) {
    stream_with(config, req, cancel, Retry::chat(), &mut on_event);
}

/// [`stream`] with a chosen retry policy.
pub fn stream_with(
    config: &Config,
    req: &Request,
    cancel: &AtomicBool,
    retry: Retry,
    on_event: &mut impl FnMut(Event),
) {
    if config.model.is_empty() {
        on_event(Event::Failed(
            "No local model is chosen yet. Pick one in AI team.".into(),
        ));
        return;
    }
    let body = body(config, req).to_string();
    let tries = retry.tries.max(1);
    let mut n = 0;
    loop {
        let Some(failure) = try_once(config, &body, cancel, on_event) else {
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

/// Why one try failed, and whether trying again may work.
struct Failure {
    message: String,
    /// The server was busy, and nothing of the reply was shown yet.
    passing: bool,
    /// How long the server asked to wait (`Retry-After`).
    retry_after: Option<Duration>,
}

impl Failure {
    fn last(message: String) -> Self {
        Failure {
            message,
            passing: false,
            retry_after: None,
        }
    }
}

/// HTTP statuses a local server sends when it is busy or still loading its model. A 500 is
/// left out: llama.cpp's server, for one, uses it for requests that will never work (a
/// prompt longer than the model's context).
fn passing_status(code: u16) -> bool {
    matches!(code, 429 | 502 | 503 | 504)
}

/// One request. `None` when the reply ended (done, or cancelled); otherwise why it failed.
fn try_once(
    config: &Config,
    body: &str,
    cancel: &AtomicBool,
    on_event: &mut impl FnMut(Event),
) -> Option<Failure> {
    let call = with_key(
        agent(600)
            .post(&config.url("chat/completions"))
            .set("content-type", "application/json"),
        config,
    );
    match call.send_string(body) {
        Ok(r) => read(r.into_reader(), &config.model, cancel, on_event),
        Err(ureq::Error::Status(code, r)) => {
            let retry_after = r
                .header("retry-after")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(Duration::from_secs);
            let text = r.into_string().unwrap_or_default();
            Some(Failure {
                message: http_error(config, code, &text),
                passing: passing_status(code),
                retry_after,
            })
        }
        // Nothing listening: the server isn't running, and waiting won't start it.
        Err(e) => Some(Failure::last(unreachable(config, &e.to_string()))),
    }
}

/// The names of the models the server offers (`GET <base>/models`), sorted. `key` is sent
/// to servers that ask for one.
pub fn models(base_url: &str, key: Option<&str>) -> Result<Vec<String>, String> {
    let config = Config::new(base_url, "").with_key(key);
    let response = match with_key(agent(15).get(&config.url("models")), &config).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let text = r.into_string().unwrap_or_default();
            return Err(http_error(&config, code, &text));
        }
        Err(e) => return Err(unreachable(&config, &e.to_string())),
    };
    let text = response.into_string().map_err(|e| short(&e.to_string()))?;
    let mut names = model_names(&text);
    if names.is_empty() {
        return Err(format!(
            "The server at {} answered, but listed no models. Download one first (with \
Ollama: `ollama pull llama3.2`).",
            config.base_url
        ));
    }
    names.sort();
    names.dedup();
    Ok(names)
}

/// The model ids in a `/models` reply (`{"data": [{"id": …}]}`).
pub fn model_names(reply: &str) -> Vec<String> {
    serde_json::from_str::<Value>(reply)
        .ok()
        .and_then(|v| v["data"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|m| m["id"].as_str())
        .filter(|id| !id.trim().is_empty())
        .map(str::to_string)
        .collect()
}

fn unreachable(config: &Config, detail: &str) -> String {
    // ureq's own words repeat the address and add little: only a timeout is worth telling
    // apart from "nothing is listening".
    let slow = detail.to_lowercase().contains("timed out");
    format!(
        "{} a local AI at {}. Start Ollama or LM Studio, or check the address under AI team.",
        if slow {
            "No answer in time from"
        } else {
            "Couldn't reach"
        },
        config.base_url
    )
}

/// A message for an HTTP error status, using the server's own message when there is one.
pub fn http_error(config: &Config, code: u16, body: &str) -> String {
    let parsed = serde_json::from_str::<Value>(body).ok();
    // OpenAI's shape is {"error": {"message": …}}; some servers send {"error": "…"}.
    let detail = parsed
        .as_ref()
        .and_then(|v| {
            v["error"]["message"]
                .as_str()
                .or_else(|| v["error"].as_str())
        })
        .unwrap_or_default();
    let what = match code {
        404 if config.model.is_empty() => format!(
            "Nothing answers at {}. Most servers' address ends in /v1.",
            config.base_url
        ),
        404 => format!(
            "The local AI doesn't have the model “{}”. Pick another in AI team.",
            config.model
        ),
        401 | 403 if key(config).is_some() => {
            "The local AI refused the key. Check it in AI team.".to_string()
        }
        401 | 403 => "The local AI asked for a key. Type it in AI team's Key box, then look again."
            .to_string(),
        429 | 503 => "The local AI is busy or still loading its model.".to_string(),
        _ => format!("The local AI returned an error (HTTP {code})."),
    };
    if detail.is_empty() {
        what
    } else {
        format!("{what} ({})", short(detail))
    }
}

/// Reads a chat-completions SSE body and turns it into [`Event`]s.
pub fn read_events(
    body: impl Read,
    model: &str,
    cancel: &AtomicBool,
    on_event: &mut impl FnMut(Event),
) {
    if let Some(f) = read(body, model, cancel, on_event) {
        on_event(Event::Failed(f.message));
    }
}

/// [`read_events`], handing back a failure instead of reporting it. A dropped stream counts
/// as passing only while no words of the reply have been shown.
fn read(
    body: impl Read,
    model: &str,
    cancel: &AtomicBool,
    on_event: &mut impl FnMut(Event),
) -> Option<Failure> {
    let mut started = false;
    let mut shown = false;
    // Thinking is reported once each time it starts, not for every piece of it.
    let mut thinking = false;
    let mut stop: Option<String> = None;
    let mut usage: Option<Usage> = None;
    let mut answered_by = model.to_string();
    let mut thoughts = Thoughts::default();
    for line in BufReader::new(body).lines() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                return Some(Failure {
                    message: format!(
                        "The connection to the local AI dropped ({}).",
                        short(&e.to_string())
                    ),
                    passing: !shown,
                    retry_after: None,
                });
            }
        };
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data == "[DONE]" {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(message) = v["error"]["message"]
            .as_str()
            .or_else(|| v["error"].as_str())
        {
            return Some(Failure::last(format!(
                "The local AI stopped with an error: {}",
                short(message)
            )));
        }
        if !started {
            started = true;
            answered_by = v["model"]
                .as_str()
                .filter(|m| !m.is_empty())
                .unwrap_or(model)
                .to_string();
            on_event(Event::Started {
                model: answered_by.clone(),
            });
        }
        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        // Thinking in a field of its own (LM Studio, Ollama, vLLM name it differently).
        let reasoning = ["reasoning_content", "reasoning", "thinking"]
            .iter()
            .any(|f| delta[*f].as_str().is_some_and(|t| !t.is_empty()));
        if reasoning && !thinking {
            thinking = true;
            on_event(Event::Thinking);
        }
        if let Some(t) = delta["content"].as_str() {
            let shown_now = thoughts.filter(t);
            if thoughts.thinking && !thinking {
                thinking = true;
                on_event(Event::Thinking);
            }
            if !shown_now.is_empty() {
                thinking = false;
                shown = true;
                on_event(Event::Text(shown_now));
            }
        }
        if let Some(r) = choice["finish_reason"].as_str() {
            stop = Some(r.to_string());
        }
        let counts = &v["usage"];
        if let (Some(input), Some(output)) = (
            counts["prompt_tokens"].as_u64(),
            counts["completion_tokens"].as_u64(),
        ) {
            usage = Some(Usage {
                model: String::new(),
                input,
                cache_read: 0,
                cache_write: 0,
                output,
                local: true,
            });
        }
    }
    let rest = thoughts.finish();
    if !rest.is_empty() {
        on_event(Event::Text(rest));
    }
    if !started {
        return Some(Failure {
            message: "The local AI sent an empty reply.".into(),
            passing: false,
            retry_after: None,
        });
    }
    if let Some(mut usage) = usage {
        usage.model = answered_by;
        on_event(Event::Usage(usage));
    }
    on_event(Event::Done {
        // The names Claude uses, so the app reads one vocabulary.
        stop_reason: match stop.as_deref() {
            Some("length") => "max_tokens".into(),
            Some("content_filter") => "refusal".into(),
            _ => "end_turn".into(),
        },
    });
    None
}

/// Leaves out a reasoning model's thinking when it arrives inside the reply as
/// `<think>…</think>` (some servers send it that way, others in a field of its own), even
/// when a tag is split between two pieces of the stream.
#[derive(Default)]
struct Thoughts {
    /// Text held back because it may be the start of a tag.
    held: String,
    thinking: bool,
    /// A thought just ended: the blank lines after it are not part of the answer.
    after_thought: bool,
}

const OPEN: &str = "<think>";
const CLOSE: &str = "</think>";

impl Thoughts {
    fn filter(&mut self, piece: &str) -> String {
        self.held.push_str(piece);
        let mut out = String::new();
        loop {
            let tag = if self.thinking { CLOSE } else { OPEN };
            match self.held.find(tag) {
                Some(i) => {
                    if !self.thinking {
                        out.push_str(&self.held[..i]);
                    }
                    self.held.drain(..i + tag.len());
                    self.thinking = !self.thinking;
                    self.after_thought = !self.thinking;
                }
                None => {
                    // Keep back only an ending that could still grow into the tag.
                    let keep = (1..tag.len())
                        .rev()
                        .find(|&n| self.held.ends_with(&tag[..n]))
                        .unwrap_or(0);
                    let cut = self.held.len() - keep;
                    if !self.thinking {
                        out.push_str(&self.held[..cut]);
                    }
                    self.held.drain(..cut);
                    break;
                }
            }
        }
        if self.after_thought {
            out = out.trim_start().to_string();
            self.after_thought = out.is_empty();
        }
        out
    }

    /// What was still held back when the stream ended.
    fn finish(&mut self) -> String {
        if self.thinking {
            String::new()
        } else {
            std::mem::take(&mut self.held)
        }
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
mod tests {
    use super::*;
    use crate::anthropic::{Effort, Model, Role, Turn};
    use std::io::Write;
    use std::net::TcpListener;

    fn request(max_tokens: u32) -> Request {
        Request {
            model: Model::Haiku,
            system: "You are a tutor.".into(),
            context: "On screen: an engine.".into(),
            turns: vec![
                Turn {
                    role: Role::Assistant,
                    text: "Hello!".into(),
                },
                Turn {
                    role: Role::User,
                    text: "What is a cam?".into(),
                },
            ],
            effort: Effort::Low,
            max_tokens,
            web_search: Some(3),
        }
    }

    fn events(sse: &str) -> Vec<Event> {
        let mut out = Vec::new();
        read_events(
            sse.as_bytes(),
            "llama3.2",
            &AtomicBool::new(false),
            &mut |e| out.push(e),
        );
        out
    }

    #[test]
    fn addresses_are_tidied() {
        assert_eq!(clean_url("  "), DEFAULT_BASE_URL);
        assert_eq!(clean_url("localhost:1234/v1/"), LM_STUDIO_BASE_URL);
        assert_eq!(clean_url("https://box.local/v1"), "https://box.local/v1");
        let c = Config::new("localhost:11434/v1/", " llama3.2 ");
        assert_eq!(c.url("models"), "http://localhost:11434/v1/models");
        assert_eq!(c.model, "llama3.2");
    }

    #[test]
    fn body_is_openai_shaped() {
        let config = Config::new("", "llama3.2");
        let b = body(&config, &request(64_000));
        assert_eq!(b["model"], "llama3.2");
        assert_eq!(b["stream"], true);
        assert_eq!(b["messages"][0]["role"], "system");
        assert_eq!(
            b["messages"][0]["content"],
            "You are a tutor.\n\nOn screen: an engine."
        );
        // The leading assistant turn is dropped, as for Claude.
        assert_eq!(b["messages"][1]["role"], "user");
        assert_eq!(b["messages"].as_array().unwrap().len(), 2);
        assert!(
            b.get("max_tokens").is_none(),
            "the tutor's limit is not sent"
        );
        assert!(b.get("tools").is_none(), "no web search on a local model");
        assert_eq!(b["stream_options"]["include_usage"], true);
        assert_eq!(body(&config, &request(300))["max_tokens"], 300);
    }

    #[test]
    fn a_stream_becomes_events() {
        let sse = "data: {\"model\":\"llama3.2:latest\",\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"A cam \"}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"content\":\"is a bump.\"}}]}\n\n\
data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
data: [DONE]\n\n";
        assert_eq!(
            events(sse),
            vec![
                Event::Started {
                    model: "llama3.2:latest".into()
                },
                Event::Text("A cam ".into()),
                Event::Text("is a bump.".into()),
                Event::Done {
                    stop_reason: "end_turn".into()
                },
            ]
        );
        // Cut off by the length limit, and a stream that ends without [DONE].
        let cut =
            "data: {\"choices\":[{\"delta\":{\"content\":\"A\"},\"finish_reason\":\"length\"}]}\n";
        assert_eq!(
            events(cut).last(),
            Some(&Event::Done {
                stop_reason: "max_tokens".into()
            })
        );
        assert_eq!(
            events(""),
            vec![Event::Failed("The local AI sent an empty reply.".into())]
        );
        let failed = events("data: {\"error\":{\"message\":\"out of memory\"}}\n");
        assert_eq!(
            failed,
            vec![Event::Failed(
                "The local AI stopped with an error: out of memory".into()
            )]
        );
    }

    #[test]
    fn thinking_is_reported_and_tokens_counted() {
        // A thought inside the reply, then the answer, then the token counts.
        let sse = "data: {\"model\":\"qwen3:8b\",\"choices\":[{\"delta\":{\"content\":\"<think>Hmm\"}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"content\":\" still</think>A cam.\"},\"finish_reason\":\"stop\"}]}\n\n\
data: {\"choices\":[],\"usage\":{\"prompt_tokens\":310,\"completion_tokens\":42}}\n\n\
data: [DONE]\n\n";
        assert_eq!(
            events(sse),
            vec![
                Event::Started {
                    model: "qwen3:8b".into()
                },
                Event::Thinking,
                Event::Text("A cam.".into()),
                Event::Usage(Usage {
                    model: "qwen3:8b".into(),
                    input: 310,
                    cache_read: 0,
                    cache_write: 0,
                    output: 42,
                    local: true,
                }),
                Event::Done {
                    stop_reason: "end_turn".into()
                },
            ]
        );
        // Thinking in a field of its own is reported once, however many pieces it has.
        let sse = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"Let me\"}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"reasoning_content\":\" see\"}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"content\":\"Yes.\"}}]}\n\n";
        let got = events(sse);
        assert_eq!(got.iter().filter(|e| **e == Event::Thinking).count(), 1);
        assert_eq!(got[2], Event::Text("Yes.".into()));
    }

    #[test]
    fn a_busy_local_server_is_asked_again_but_a_missing_one_is_not() {
        use crate::anthropic::tests::{ok, serve, status};
        let quick = Retry {
            tries: 3,
            first: Duration::from_millis(5),
            longest: Duration::from_millis(20),
        };
        let run = |url: String| {
            let mut got = Vec::new();
            stream_with(
                &Config::new(format!("{url}/v1"), "llama3.2"),
                &request(300),
                &AtomicBool::new(false),
                quick,
                &mut |e| got.push(e),
            );
            got
        };
        let answer = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: [DONE]\n\n";
        // Still loading the model, then busy, then an answer.
        let (url, server) = serve(vec![
            status(503, "", r#"{"error":"Loading model"}"#),
            status(429, "retry-after: 0\r\n", "{}"),
            ok(answer),
        ]);
        let got = run(url);
        assert_eq!(server.join().unwrap(), 3);
        let waits: Vec<_> = got
            .iter()
            .filter_map(|e| match e {
                Event::Retrying { attempt, tries, .. } => Some((*attempt, *tries)),
                _ => None,
            })
            .collect();
        assert_eq!(waits, [(2, 3), (3, 3)]);
        assert!(got.contains(&Event::Text("Hi".into())));
        assert!(matches!(got.last(), Some(Event::Done { .. })));

        // Busy every time: it gives up after the last try with the server's words.
        let busy = || status(503, "", r#"{"error":"Loading model"}"#);
        let (url, server) = serve(vec![busy(), busy(), busy()]);
        let got = run(url);
        assert_eq!(server.join().unwrap(), 3);
        assert!(matches!(
            got.last(),
            Some(Event::Failed(m)) if m == "The local AI is busy or still loading its model. (Loading model)"
        ));

        // A request that will never work (a missing model) is not sent again.
        let (url, server) = serve(vec![status(404, "", "{}")]);
        let got = run(url);
        assert_eq!(server.join().unwrap(), 1);
        assert!(!got.iter().any(|e| matches!(e, Event::Retrying { .. })));

        // Nothing listening: the server isn't running, so it says so straight away.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let got = run(format!("http://127.0.0.1:{port}"));
        assert_eq!(got.len(), 1);
        assert!(matches!(&got[0], Event::Failed(m) if m.starts_with("Couldn't reach")));

        // A stream that drops before any words is asked again; after words it is not.
        let dropped = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: 500\r\n\r\ndata: {\"model\":\"llama3.2\",\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n".to_string();
        let (url, server) = serve(vec![dropped, ok(answer)]);
        let got = run(url);
        assert_eq!(server.join().unwrap(), 2);
        assert!(got.iter().any(|e| matches!(e, Event::Retrying { .. })));
        assert!(matches!(got.last(), Some(Event::Done { .. })));
    }

    #[test]
    fn thinking_is_left_out_even_when_a_tag_is_split() {
        let mut t = Thoughts::default();
        let mut out = String::new();
        for piece in [
            "<thi",
            "nk>Let me see",
            "… ok</th",
            "ink>\n\n",
            "A cam ",
            "< b",
        ] {
            out.push_str(&t.filter(piece));
        }
        out.push_str(&t.finish());
        assert_eq!(out, "A cam < b");

        // No thinking: text passes through, a lone "<" included.
        let mut t = Thoughts::default();
        let mut out = String::new();
        for piece in ["2 <", " 3 and <b>", "bold"] {
            out.push_str(&t.filter(piece));
        }
        out.push_str(&t.finish());
        assert_eq!(out, "2 < 3 and <b>bold");

        // A thought that never closes shows nothing.
        let mut t = Thoughts::default();
        assert_eq!(t.filter("<think>hmm"), "");
        assert_eq!(t.finish(), "");
    }

    #[test]
    fn model_lists_and_errors_read_plainly() {
        assert_eq!(
            model_names(
                "{\"object\":\"list\",\"data\":[{\"id\":\"qwen3:8b\"},{\"id\":\"llama3.2\"}]}"
            ),
            ["qwen3:8b", "llama3.2"]
        );
        assert!(model_names("not json").is_empty());
        let c = Config::new("", "nope");
        let e = http_error(
            &c,
            404,
            "{\"error\":{\"message\":\"model 'nope' not found\"}}",
        );
        assert!(e.starts_with("The local AI doesn't have the model “nope”."));
        assert!(e.ends_with("(model 'nope' not found)"));
        assert!(http_error(&Config::new("", ""), 404, "").contains("ends in /v1"));
        assert!(http_error(&c, 500, "{\"error\":\"boom\"}").ends_with("(boom)"));
    }

    /// A one-request server: answers `reply` to whatever arrives and returns what it got.
    fn serve_once(reply: String) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = socket.read(&mut buf).unwrap();
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).to_string();
                if let Some(head_end) = text.find("\r\n\r\n") {
                    let length = text
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|n| n.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if got.len() >= head_end + 4 + length {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            socket.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&got).to_string()
        });
        (address, handle)
    }

    #[test]
    fn streams_from_a_local_server_and_lists_its_models() {
        let sse = "data: {\"model\":\"llama3.2\",\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: [DONE]\n\n";
        let (address, server) = serve_once(format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{sse}"
        ));
        let mut got = Vec::new();
        stream(
            &Config::new(address, "llama3.2"),
            &request(300),
            &AtomicBool::new(false),
            |e| got.push(e),
        );
        assert_eq!(got[1], Event::Text("Hi".into()));
        assert!(matches!(got.last(), Some(Event::Done { .. })));
        let sent = server.join().unwrap();
        assert!(sent.starts_with("POST /v1/chat/completions "));
        assert!(sent.contains("\"model\":\"llama3.2\""));

        let list = "{\"data\":[{\"id\":\"b\"},{\"id\":\"a\"},{\"id\":\"b\"}]}";
        let (address, server) = serve_once(format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{list}",
            list.len()
        ));
        assert_eq!(models(&address, None).unwrap(), ["a", "b"]);
        assert!(server.join().unwrap().starts_with("GET /v1/models "));

        // Nothing listening: the message says what to start.
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://{}/v1", free.local_addr().unwrap());
        drop(free);
        let e = models(&dead, None).unwrap_err();
        assert!(e.contains("Start Ollama or LM Studio"), "{e}");
        let mut got = Vec::new();
        stream(
            &Config::new(dead, ""),
            &request(300),
            &AtomicBool::new(false),
            |e| got.push(e),
        );
        assert!(matches!(&got[0], Event::Failed(m) if m.starts_with("No local model")));
    }

    #[test]
    fn a_key_is_sent_as_a_bearer_token_and_never_printed() {
        let list = "{\"data\":[{\"id\":\"m\"}]}";
        let (address, server) = serve_once(format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{list}",
            list.len()
        ));
        assert_eq!(models(&address, Some(" sk-local-1 ")).unwrap(), ["m"]);
        let head = server.join().unwrap().to_ascii_lowercase();
        assert!(
            head.contains("authorization: bearer sk-local-1\r\n"),
            "{head}"
        );

        let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: [DONE]\n\n";
        let (address, server) = serve_once(format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{sse}"
        ));
        let config = Config::new(address, "m").with_key(Some("sk-local-2"));
        assert!(!format!("{config:?}").contains("sk-local"));
        stream(&config, &request(300), &AtomicBool::new(false), |_| {});
        assert!(server
            .join()
            .unwrap()
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-local-2\r\n"));

        // A blank key is no key.
        assert_eq!(Config::new("", "m").with_key(Some("  ")).api_key, None);
    }

    #[test]
    fn a_refusal_says_whether_to_type_a_key_or_check_it() {
        let asked = http_error(&Config::new("", "m"), 401, "");
        let refused = http_error(&Config::new("", "m").with_key(Some("k")), 401, "");
        if std::env::var(KEY_VAR).is_err() {
            assert!(asked.contains("Key box"), "{asked}");
        }
        assert!(refused.contains("refused the key"), "{refused}");
    }
}
