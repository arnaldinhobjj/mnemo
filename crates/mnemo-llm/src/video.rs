//! Video generation with the learner's own Gemini API key, through Google's Interactions
//! API. A clip is a background job: [`start`] it, [`poll`] it every few seconds, then
//! [`download`] the MP4. Everything here is blocking; run it on a worker thread.
//!
//! - Start: `POST {base}/v1beta/interactions` with the `x-goog-api-key` header and
//!   `{"model","input","background":true,"response_modalities":["video"],
//!   "response_format":{"type":"video","aspect_ratio","resolution","duration","delivery"},
//!   "generation_config":{"video_config":{"task":"text_to_video"}}}`. The answer's `id` is
//!   the job.
//! - Poll: `GET {base}/v1beta/interactions/{id}` until `status` is `completed` (or
//!   `failed`, `cancelled`, `incomplete`, `budget_exceeded`). The clip is the last content
//!   item with `type: "video"` in the last `model_output` step: base64 `data` when
//!   delivered inline, else a `uri` downloaded with the same key.
//! - Cancel: `POST {base}/v1beta/interactions/{id}/cancel` stops a job still running.
//! - Base URL `https://generativelanguage.googleapis.com` unless `GOOGLE_GEMINI_BASE_URL`
//!   is set.
//!
//! The shapes come from Google's Python SDK (`google-genai`, its generated Interactions
//! types), because Google's documentation pages couldn't be reached when this was written.
//! Google retired the older `predictLongRunning` video endpoint (Veo) in October 2026, and
//! OpenAI shut down its Videos API (Sora) in September 2026, so neither is offered.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::keys::Service;

/// The video models the learner can choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VideoAi {
    /// Gemini Omni 1.2 Flash: Google's current video model in the Gemini API.
    #[default]
    OmniFlash,
}

/// When [`VideoAi::price_per_second`] was last checked, and where.
pub const PRICE_CHECKED: &str = "December 2026";
pub const PRICE_SOURCE: &str =
    "news coverage of Google's price list (Google's own pricing page couldn't be reached)";

impl VideoAi {
    pub const ALL: [VideoAi; 1] = [VideoAi::OmniFlash];

    pub fn label(self) -> &'static str {
        match self {
            VideoAi::OmniFlash => "Gemini · Omni 1.2 Flash",
        }
    }

    pub fn model_id(self) -> &'static str {
        match self {
            VideoAi::OmniFlash => "gemini-omni-1.2-flash",
        }
    }

    /// Whose API key it needs.
    pub fn service(self) -> Service {
        Service::Gemini
    }

    /// Stable name for settings files.
    pub fn key(self) -> &'static str {
        self.model_id()
    }

    /// The model saved in the settings. Models that are no longer offered (Veo, Sora) fall
    /// back to the default, so old settings keep working.
    pub fn from_key(key: &str) -> Option<VideoAi> {
        Self::ALL.into_iter().find(|v| v.key() == key)
    }

    /// Where its API key is made, for the connect form.
    pub fn key_page(self) -> &'static str {
        "https://aistudio.google.com/apikey"
    }

    /// Who bills for it.
    pub fn provider(self) -> &'static str {
        "Gemini"
    }

    /// What one second of 720p video with sound costs, in US dollars. An estimate: see
    /// [`PRICE_CHECKED`] and [`PRICE_SOURCE`].
    pub fn price_per_second(self) -> f64 {
        match self {
            VideoAi::OmniFlash => 0.07,
        }
    }

    /// The estimated cost of `seconds` of video, in US dollars.
    pub fn estimate(self, seconds: u32) -> f64 {
        self.price_per_second() * f64::from(seconds)
    }

    fn base_url(self) -> String {
        std::env::var("GOOGLE_GEMINI_BASE_URL")
            .ok()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| "https://generativelanguage.googleapis.com".to_string())
            .trim_end_matches('/')
            .to_string()
    }
}

impl std::fmt::Display for VideoAi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// One clip to make.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub prompt: String,
    /// What must not appear (added to the prompt: the model has no separate field for it).
    pub negative: String,
    /// Length in seconds (the model makes up to 15).
    pub seconds: u32,
}

/// Where a job stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Poll {
    /// Still working, with a percentage when the API gives one.
    Running(Option<u8>),
    /// Finished: what to download.
    Ready(Output),
    /// The provider's safety filter refused the clip.
    Blocked(String),
    Failed(String),
}

/// A finished clip.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// The MP4, base64-encoded in the answer.
    Inline(String),
    /// A link to fetch with the same key.
    Uri(String),
}

fn agent(url: &str) -> ureq::Agent {
    let local = url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost");
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(120))
        .try_proxy_from_env(!local)
        .build()
}

/// The request body that starts a clip.
pub fn start_body(ai: VideoAi, clip: &Clip) -> Value {
    let seconds = clip.seconds.clamp(1, 15);
    let prompt = if clip.negative.trim().is_empty() {
        clip.prompt.clone()
    } else {
        format!("{}\nAvoid: {}.", clip.prompt, clip.negative)
    };
    json!({
        "model": ai.model_id(),
        "input": prompt,
        "background": true,
        "response_modalities": ["video"],
        "response_format": {
            "type": "video",
            "aspect_ratio": "16:9",
            "resolution": "720p",
            "duration": format!("{seconds}s"),
            "delivery": "inline",
        },
        "generation_config": { "video_config": { "task": "text_to_video" } },
    })
}

/// Starts a clip; returns the interaction id to poll.
pub fn start(ai: VideoAi, key: &str, clip: &Clip) -> Result<String, String> {
    let url = format!("{}/v1beta/interactions", ai.base_url());
    let req = agent(&url)
        .post(&url)
        .set("x-goog-api-key", key)
        .set("content-type", "application/json");
    let v = send(ai, req.send_string(&start_body(ai, clip).to_string()))?;
    if let Some(Poll::Blocked(m) | Poll::Failed(m)) = finished_badly(ai, &v) {
        return Err(m);
    }
    v["id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{} didn't return a job to follow.", ai.provider()))
}

/// Asks how job `id` is going.
pub fn poll(ai: VideoAi, key: &str, id: &str) -> Result<Poll, String> {
    let url = format!("{}/v1beta/interactions/{id}", ai.base_url());
    let v = send(ai, agent(&url).get(&url).set("x-goog-api-key", key).call())?;
    Ok(parse(ai, &v))
}

/// Asks the provider to stop job `id`. Only a job still running can be stopped; one that
/// already finished is left as it is.
pub fn cancel(ai: VideoAi, key: &str, id: &str) -> Result<(), String> {
    let url = format!("{}/v1beta/interactions/{id}/cancel", ai.base_url());
    let req = agent(&url)
        .post(&url)
        .set("x-goog-api-key", key)
        .set("content-type", "application/json");
    send(ai, req.send_string("{}")).map(|_| ())
}

/// The errors an interaction reports, joined.
fn errors(v: &Value) -> String {
    let mut out: Vec<String> = v["errors"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| e["message"].as_str().or(e["code"].as_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    for step in v["steps"].as_array().into_iter().flatten() {
        if let Some(m) = step["error"]["message"].as_str() {
            out.push(m.to_string());
        }
    }
    out.join(" ")
}

fn is_safety(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "safety",
        "policy",
        "blocked",
        "prohibited",
        "responsible ai",
    ]
    .iter()
    .any(|w| t.contains(w))
}

fn finished_badly(ai: VideoAi, v: &Value) -> Option<Poll> {
    let why = errors(v);
    let status = v["status"].as_str().unwrap_or("");
    let failed = matches!(
        status,
        "failed" | "cancelled" | "incomplete" | "budget_exceeded"
    );
    if !failed {
        return None;
    }
    if is_safety(&why) {
        return Some(Poll::Blocked(format!(
            "{}'s safety filter held this clip back: {why}",
            ai.provider()
        )));
    }
    let what = match status {
        "budget_exceeded" => "the spending limit on this key was reached".to_string(),
        "cancelled" => "the job was cancelled".to_string(),
        _ if why.is_empty() => "no reason given".to_string(),
        _ => why,
    };
    Some(Poll::Failed(format!(
        "{} couldn't make this clip: {what}",
        ai.provider()
    )))
}

/// Reads an interaction.
pub fn parse(ai: VideoAi, v: &Value) -> Poll {
    if let Some(p) = finished_badly(ai, v) {
        return p;
    }
    if v["status"].as_str() != Some("completed") {
        return Poll::Running(None);
    }
    // The last video in the model's output, like the SDK's `output_video`.
    let video = v["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .filter(|s| s["type"] == "model_output")
        .flat_map(|s| s["content"].as_array().into_iter().flatten().rev())
        .find(|c| c["type"] == "video")
        .or_else(|| Some(&v["output_video"]).filter(|o| o["type"] == "video"));
    if let Some(video) = video {
        if let Some(data) = video["data"].as_str().filter(|d| !d.is_empty()) {
            return Poll::Ready(Output::Inline(data.to_string()));
        }
        if let Some(uri) = video["uri"].as_str().filter(|u| !u.is_empty()) {
            return Poll::Ready(Output::Uri(uri.to_string()));
        }
    }
    let why = errors(v);
    if is_safety(&why) {
        return Poll::Blocked(format!(
            "{}'s safety filter held this clip back: {why}",
            ai.provider()
        ));
    }
    Poll::Failed(format!("{} finished without a clip.", ai.provider()))
}

/// Saves a finished clip (from [`Poll::Ready`]) to `path`, via a temporary file.
pub fn download(ai: VideoAi, key: &str, what: &Output, path: &Path) -> Result<(), String> {
    let bytes = match what {
        Output::Inline(data) => {
            decode_base64(data).ok_or_else(|| format!("{} sent a damaged clip.", ai.provider()))?
        }
        Output::Uri(url) => {
            let r = send_raw(ai, agent(url).get(url).set("x-goog-api-key", key).call())?;
            let mut bytes = Vec::new();
            r.into_reader()
                .take(500 * 1024 * 1024)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("The download was cut off ({e})."))?;
            bytes
        }
    };
    if bytes.is_empty() {
        return Err(format!("{} sent an empty file.", ai.provider()));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Decodes standard or URL-safe base64, with or without padding and line breaks.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    fn value(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in text.as_bytes() {
        if c == b'=' {
            break;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        acc = (acc << 6) | value(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn send_raw(ai: VideoAi, r: Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, String> {
    match r {
        Ok(r) => Ok(r),
        Err(ureq::Error::Status(code, r)) => {
            Err(http_error(ai, code, &r.into_string().unwrap_or_default()))
        }
        Err(e) => Err(format!(
            "Couldn't reach {} ({}). Check your internet connection.",
            ai.provider(),
            e.to_string().chars().take(160).collect::<String>()
        )),
    }
}

fn send(ai: VideoAi, r: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    let r = send_raw(ai, r)?;
    let mut text = String::new();
    r.into_reader()
        .take(500 * 1024 * 1024)
        .read_to_string(&mut text)
        .map_err(|e| format!("Couldn't read {}'s answer ({e}).", ai.provider()))?;
    serde_json::from_str(&text).map_err(|_| format!("{} sent something unexpected.", ai.provider()))
}

/// A message for an HTTP error, using the API's own message when there is one.
pub fn http_error(ai: VideoAi, code: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_default();
    let who = ai.provider();
    let what = match code {
        400 if detail.to_lowercase().contains("api key") => {
            format!("{who} rejected the API key. Check it in the video settings.")
        }
        401 | 403 => format!(
            "{who} rejected the API key, or it can't use {}.",
            ai.label()
        ),
        404 => format!("{who} doesn't offer {} to this key.", ai.model_id()),
        429 => format!("Too many video requests to {who} right now, or the quota is used up."),
        402 => format!("{who} needs billing set up to make videos."),
        _ => format!("{who} returned an error (HTTP {code})."),
    };
    if detail.is_empty() {
        what
    } else {
        format!(
            "{what} ({})",
            detail.chars().take(200).collect::<String>().trim()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AI: VideoAi = VideoAi::OmniFlash;

    fn clip() -> Clip {
        Clip {
            prompt: "A cell divides".into(),
            negative: "text, logos".into(),
            seconds: 8,
        }
    }

    #[test]
    fn builds_the_interaction_request() {
        let v = start_body(AI, &clip());
        assert_eq!(v["model"], "gemini-omni-1.2-flash");
        assert_eq!(v["background"], true);
        assert!(v["input"]
            .as_str()
            .unwrap()
            .ends_with("Avoid: text, logos."));
        assert_eq!(v["response_format"]["type"], "video");
        assert_eq!(v["response_format"]["duration"], "8s");
        assert_eq!(v["response_format"]["aspect_ratio"], "16:9");
        assert_eq!(v["response_format"]["resolution"], "720p");
        assert_eq!(
            v["generation_config"]["video_config"]["task"],
            "text_to_video"
        );
        assert_eq!(VideoAi::default(), AI);
        // Retired models in old settings fall back to the default.
        assert_eq!(VideoAi::from_key("veo-3.1-fast-generate-preview"), None);
        assert_eq!(VideoAi::from_key("gemini-omni-1.2-flash"), Some(AI));
    }

    #[test]
    fn estimates_cost() {
        assert!((AI.estimate(24) - 1.68).abs() < 1e-9);
        assert_eq!(AI.estimate(0), 0.0);
    }

    #[test]
    fn reads_interactions() {
        assert_eq!(
            parse(AI, &json!({"id": "i1", "status": "in_progress"})),
            Poll::Running(None)
        );
        let inline = json!({"status": "completed", "steps": [
            {"type": "user_input", "content": [{"type": "text", "text": "hi"}]},
            {"type": "model_output", "content": [
                {"type": "text", "text": "Here it is"},
                {"type": "video", "data": "AAEC", "mime_type": "video/mp4"}]}]});
        assert_eq!(
            parse(AI, &inline),
            Poll::Ready(Output::Inline("AAEC".into()))
        );
        let uri = json!({"status": "completed", "steps": [{"type": "model_output",
            "content": [{"type": "video", "uri": "https://x/files/a"}]}]});
        assert_eq!(
            parse(AI, &uri),
            Poll::Ready(Output::Uri("https://x/files/a".into()))
        );
        let blocked = json!({"status": "failed",
            "errors": [{"code": "SAFETY", "message": "Blocked by the safety policy."}]});
        assert!(matches!(parse(AI, &blocked), Poll::Blocked(m) if m.contains("safety")));
        let failed = json!({"status": "failed", "errors": [{"message": "bad prompt"}]});
        assert!(matches!(parse(AI, &failed), Poll::Failed(m) if m.contains("bad prompt")));
        let budget = json!({"status": "budget_exceeded"});
        assert!(matches!(parse(AI, &budget), Poll::Failed(m) if m.contains("spending limit")));
        let empty = json!({"status": "completed", "steps": []});
        assert!(matches!(parse(AI, &empty), Poll::Failed(_)));
    }

    #[test]
    fn decodes_base64() {
        assert_eq!(decode_base64("AAEC").unwrap(), vec![0, 1, 2]);
        assert_eq!(decode_base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(decode_base64("aGVs\nbG8").unwrap(), b"hello");
        assert_eq!(decode_base64("_-8").unwrap(), vec![0xff, 0xef]);
        assert!(decode_base64("a*b").is_none());
    }

    #[test]
    fn explains_http_errors() {
        assert!(
            http_error(AI, 400, r#"{"error":{"message":"API key not valid."}}"#)
                .contains("rejected the API key")
        );
        assert!(http_error(AI, 429, "").contains("Too many"));
    }
}
