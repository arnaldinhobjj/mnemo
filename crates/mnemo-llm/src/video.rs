//! Video generation with the learner's own API key: Google's Veo (through the Gemini API,
//! the default) or OpenAI's Sora. Both are long-running jobs: [`start`] one, [`poll`] it
//! every few seconds, then [`download`] the MP4. Everything here is blocking; run it on a
//! worker thread.
//!
//! - **Veo** (Gemini API): `POST {base}/v1beta/models/{model}:predictLongRunning` with the
//!   `x-goog-api-key` header and `{"instances":[{"prompt"}],"parameters":{"aspectRatio",
//!   "resolution","durationSeconds","negativePrompt"}}`; poll `GET {base}/v1beta/{name}`
//!   until `done`; the clip is at `response.generateVideoResponse.generatedSamples[0].video
//!   .uri`, downloaded with the same key. Clips are 4, 6 or 8 s with sound. Base URL
//!   `https://generativelanguage.googleapis.com` unless `GOOGLE_GEMINI_BASE_URL` is set.
//! - **Sora** (OpenAI): `POST {base}/videos` with a bearer key and `{"model","prompt",
//!   "seconds","size"}`; poll `GET {base}/videos/{id}` until `status` is `completed` or
//!   `failed`; download `GET {base}/videos/{id}/content`. Clips are 4, 8 or 12 s. Base URL
//!   `https://api.openai.com/v1` unless `OPENAI_BASE_URL` is set.
//!
//! Request and response shapes follow Google's and OpenAI's official SDKs (`google-genai`,
//! `openai-python`).

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::keys::Service;

/// The video models the learner can choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VideoAi {
    /// Veo 3.1 Fast through the Gemini API: the default (quicker and cheaper than full Veo).
    #[default]
    VeoFast,
    Veo,
    VeoLite,
    Sora,
    SoraPro,
}

impl VideoAi {
    pub const ALL: [VideoAi; 5] = [
        VideoAi::VeoFast,
        VideoAi::Veo,
        VideoAi::VeoLite,
        VideoAi::Sora,
        VideoAi::SoraPro,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VideoAi::VeoFast => "Gemini · Veo 3.1 Fast",
            VideoAi::Veo => "Gemini · Veo 3.1",
            VideoAi::VeoLite => "Gemini · Veo 3.1 Lite",
            VideoAi::Sora => "OpenAI · Sora 2",
            VideoAi::SoraPro => "OpenAI · Sora 2 Pro",
        }
    }

    pub fn model_id(self) -> &'static str {
        match self {
            VideoAi::VeoFast => "veo-3.1-fast-generate-preview",
            VideoAi::Veo => "veo-3.1-generate-preview",
            VideoAi::VeoLite => "veo-3.1-lite-generate-preview",
            VideoAi::Sora => "sora-2",
            VideoAi::SoraPro => "sora-2-pro",
        }
    }

    /// Whose API key it needs.
    pub fn service(self) -> Service {
        match self {
            VideoAi::VeoFast | VideoAi::Veo | VideoAi::VeoLite => Service::Gemini,
            VideoAi::Sora | VideoAi::SoraPro => Service::OpenAi,
        }
    }

    /// Stable name for settings files.
    pub fn key(self) -> &'static str {
        self.model_id()
    }

    pub fn from_key(key: &str) -> Option<VideoAi> {
        Self::ALL.into_iter().find(|v| v.key() == key)
    }

    /// Where its API key is made, for the connect form.
    pub fn key_page(self) -> &'static str {
        match self.service() {
            Service::Gemini => "https://aistudio.google.com/apikey",
            _ => "https://platform.openai.com/api-keys",
        }
    }

    fn base_url(self) -> String {
        let (var, default) = match self.service() {
            Service::Gemini => (
                "GOOGLE_GEMINI_BASE_URL",
                "https://generativelanguage.googleapis.com",
            ),
            _ => ("OPENAI_BASE_URL", "https://api.openai.com/v1"),
        };
        std::env::var(var)
            .ok()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| default.to_string())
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
    /// What must not appear (Veo takes it separately; Sora gets it in the prompt).
    pub negative: String,
    /// Length in seconds: 8 suits both (Veo: 4, 6, 8; Sora: 4, 8, 12).
    pub seconds: u32,
}

/// Where a job stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Poll {
    /// Still working; Sora reports a percentage.
    Running(Option<u8>),
    /// Finished: what to download (a URI for Veo, the job id for Sora).
    Ready(String),
    /// The provider's safety filter refused the clip.
    Blocked(String),
    Failed(String),
}

fn agent(url: &str) -> ureq::Agent {
    let local = url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost");
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(120))
        .try_proxy_from_env(!local)
        .build()
}

fn authed(ai: VideoAi, req: ureq::Request, key: &str) -> ureq::Request {
    match ai.service() {
        Service::Gemini => req.set("x-goog-api-key", key),
        _ => req.set("authorization", &format!("Bearer {key}")),
    }
}

/// The request body that starts a clip.
pub fn start_body(ai: VideoAi, clip: &Clip) -> Value {
    match ai.service() {
        Service::Gemini => {
            let seconds = match clip.seconds {
                0..=4 => 4,
                5..=6 => 6,
                _ => 8,
            };
            let mut parameters = json!({
                "aspectRatio": "16:9",
                "resolution": "720p",
                "durationSeconds": seconds,
            });
            if !clip.negative.trim().is_empty() {
                parameters["negativePrompt"] = json!(clip.negative);
            }
            json!({ "instances": [{ "prompt": clip.prompt }], "parameters": parameters })
        }
        _ => {
            let seconds = match clip.seconds {
                0..=4 => "4",
                5..=8 => "8",
                _ => "12",
            };
            let prompt = if clip.negative.trim().is_empty() {
                clip.prompt.clone()
            } else {
                format!("{}\nAvoid: {}.", clip.prompt, clip.negative)
            };
            json!({
                "model": ai.model_id(),
                "prompt": prompt,
                "seconds": seconds,
                "size": "1280x720",
            })
        }
    }
}

/// Starts a clip; returns the job to poll (Veo's operation name or Sora's video id).
pub fn start(ai: VideoAi, key: &str, clip: &Clip) -> Result<String, String> {
    let base = ai.base_url();
    let url = match ai.service() {
        Service::Gemini => format!("{base}/v1beta/models/{}:predictLongRunning", ai.model_id()),
        _ => format!("{base}/videos"),
    };
    let req = authed(ai, agent(&url).post(&url), key).set("content-type", "application/json");
    let v = send(ai, req.send_string(&start_body(ai, clip).to_string()))?;
    let id = match ai.service() {
        Service::Gemini => v["name"].as_str(),
        _ => v["id"].as_str(),
    };
    id.map(str::to_string)
        .ok_or_else(|| format!("{} didn't return a job to follow.", provider(ai)))
}

/// Asks how job `id` is going.
pub fn poll(ai: VideoAi, key: &str, id: &str) -> Result<Poll, String> {
    let base = ai.base_url();
    let url = match ai.service() {
        Service::Gemini => format!("{base}/v1beta/{id}"),
        _ => format!("{base}/videos/{id}"),
    };
    let v = send(ai, authed(ai, agent(&url).get(&url), key).call())?;
    Ok(match ai.service() {
        Service::Gemini => parse_veo(&v),
        _ => parse_sora(&v, id),
    })
}

/// Reads a Veo operation.
pub fn parse_veo(v: &Value) -> Poll {
    if let Some(msg) = v["error"]["message"].as_str() {
        return Poll::Failed(format!("Veo couldn't make this clip: {msg}"));
    }
    if v["done"].as_bool() != Some(true) {
        return Poll::Running(None);
    }
    let r = &v["response"]["generateVideoResponse"];
    if let Some(uri) = r["generatedSamples"][0]["video"]["uri"].as_str() {
        return Poll::Ready(uri.to_string());
    }
    let reasons: Vec<&str> = r["raiMediaFilteredReasons"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !reasons.is_empty() || r["raiMediaFilteredCount"].as_u64().unwrap_or(0) > 0 {
        return Poll::Blocked(if reasons.is_empty() {
            "Veo's safety filter held this clip back.".into()
        } else {
            format!(
                "Veo's safety filter held this clip back: {}",
                reasons.join(" ")
            )
        });
    }
    Poll::Failed("Veo finished without a clip.".into())
}

/// Reads a Sora video job.
pub fn parse_sora(v: &Value, id: &str) -> Poll {
    match v["status"].as_str() {
        Some("completed") => Poll::Ready(id.to_string()),
        Some("failed") => {
            let msg = v["error"]["message"].as_str().unwrap_or("no reason given");
            if v["error"]["code"]
                .as_str()
                .is_some_and(|c| c.contains("moderation") || c.contains("policy"))
            {
                Poll::Blocked(format!("Sora's safety filter held this clip back: {msg}"))
            } else {
                Poll::Failed(format!("Sora couldn't make this clip: {msg}"))
            }
        }
        _ => Poll::Running(v["progress"].as_u64().map(|p| p.min(100) as u8)),
    }
}

/// Saves a finished clip (from [`Poll::Ready`]) to `path`, via a temporary file.
pub fn download(ai: VideoAi, key: &str, what: &str, path: &Path) -> Result<(), String> {
    let url = match ai.service() {
        Service::Gemini => what.to_string(),
        _ => format!("{}/videos/{what}/content", ai.base_url()),
    };
    let r = send_raw(ai, authed(ai, agent(&url).get(&url), key).call())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("part");
    let mut bytes = Vec::new();
    r.into_reader()
        .take(500 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("The download was cut off ({e})."))?;
    if bytes.is_empty() {
        return Err(format!("{} sent an empty file.", provider(ai)));
    }
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn provider(ai: VideoAi) -> &'static str {
    match ai.service() {
        Service::Gemini => "Gemini",
        _ => "OpenAI",
    }
}

fn send_raw(ai: VideoAi, r: Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, String> {
    match r {
        Ok(r) => Ok(r),
        Err(ureq::Error::Status(code, r)) => {
            Err(http_error(ai, code, &r.into_string().unwrap_or_default()))
        }
        Err(e) => Err(format!(
            "Couldn't reach {} ({}). Check your internet connection.",
            provider(ai),
            e.to_string().chars().take(160).collect::<String>()
        )),
    }
}

fn send(ai: VideoAi, r: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    let text = send_raw(ai, r)?
        .into_string()
        .map_err(|e| format!("Couldn't read {}'s answer ({e}).", provider(ai)))?;
    serde_json::from_str(&text).map_err(|_| format!("{} sent something unexpected.", provider(ai)))
}

/// A message for an HTTP error, using the API's own message when there is one.
pub fn http_error(ai: VideoAi, code: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_default();
    let who = provider(ai);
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

    fn clip() -> Clip {
        Clip {
            prompt: "A cell divides".into(),
            negative: "text, logos".into(),
            seconds: 8,
        }
    }

    #[test]
    fn builds_veo_and_sora_requests() {
        let v = start_body(VideoAi::VeoFast, &clip());
        assert_eq!(v["instances"][0]["prompt"], "A cell divides");
        assert_eq!(v["parameters"]["durationSeconds"], 8);
        assert_eq!(v["parameters"]["aspectRatio"], "16:9");
        assert_eq!(v["parameters"]["negativePrompt"], "text, logos");
        let s = start_body(VideoAi::Sora, &clip());
        assert_eq!(s["model"], "sora-2");
        assert_eq!(s["seconds"], "8");
        assert_eq!(s["size"], "1280x720");
        assert!(s["prompt"]
            .as_str()
            .unwrap()
            .ends_with("Avoid: text, logos."));
        assert_eq!(VideoAi::default(), VideoAi::VeoFast);
        assert_eq!(VideoAi::from_key("sora-2-pro"), Some(VideoAi::SoraPro));
    }

    #[test]
    fn reads_veo_operations() {
        assert_eq!(parse_veo(&json!({"name": "op"})), Poll::Running(None));
        let done = json!({"done": true, "response": {"generateVideoResponse": {
            "generatedSamples": [{"video": {"uri": "https://x/files/a:download?alt=media"}}]}}});
        assert_eq!(
            parse_veo(&done),
            Poll::Ready("https://x/files/a:download?alt=media".into())
        );
        let blocked = json!({"done": true, "response": {"generateVideoResponse": {
            "raiMediaFilteredCount": 1, "raiMediaFilteredReasons": ["Too violent."]}}});
        assert!(matches!(parse_veo(&blocked), Poll::Blocked(m) if m.contains("Too violent")));
        let failed = json!({"done": true, "error": {"code": 3, "message": "bad prompt"}});
        assert!(matches!(parse_veo(&failed), Poll::Failed(m) if m.contains("bad prompt")));
    }

    #[test]
    fn reads_sora_jobs() {
        assert_eq!(
            parse_sora(&json!({"status": "in_progress", "progress": 40}), "v1"),
            Poll::Running(Some(40))
        );
        assert_eq!(
            parse_sora(&json!({"status": "completed"}), "v1"),
            Poll::Ready("v1".into())
        );
        assert!(matches!(
            parse_sora(
                &json!({"status": "failed", "error": {"code": "moderation_blocked", "message": "no"}}),
                "v1"
            ),
            Poll::Blocked(_)
        ));
    }

    #[test]
    fn explains_http_errors() {
        assert!(http_error(
            VideoAi::Veo,
            400,
            r#"{"error":{"message":"API key not valid."}}"#
        )
        .contains("rejected the API key"));
        assert!(http_error(VideoAi::Sora, 429, "").contains("Too many"));
    }
}
