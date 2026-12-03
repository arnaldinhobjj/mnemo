//! Explainer videos for lessons. When Claude teaches a school subject (any on
//! [`SUBJECTS`] except English Language and English Literature), its reply ends with a
//! fenced ```` ```video ```` block: a short storyboard of scenes, each with what is seen and
//! what the narrator says. The app sends each scene to the learner's chosen video AI in one
//! fixed look ([`STYLE`]): flat, bold, rounded vector motion graphics like a modern science
//! explainer channel.
//!
//! The style is described in words rather than by naming any studio, so clips get the look
//! without copying anyone's characters, logos or branding.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// The school subjects that get videos (English Language and English Literature are left
/// out on purpose; see [`video_subject`]).
pub const SUBJECTS: &[&str] = &[
    "Mathematics",
    "Science",
    "Biology",
    "Chemistry",
    "Physics",
    "History",
    "Geography",
    "Physical Education",
    "Art and Design",
    "Music",
    "Computing",
    "Computer Science",
    "Information Technology",
    "Religious Education",
    "Modern Foreign Languages",
    "Design and Technology",
    "Drama",
    "Philosophy",
    "Sociology",
    "Psychology",
    "Economics",
    "Business Studies",
    "Politics",
    "Food Technology",
    "Media Studies",
    "Citizenship",
    "Environmental Science",
    "Statistics",
    "Accounting",
    "Photography",
    "Health and Social Care",
    "Personal, Social, Health and Economic Education",
];

/// Short names and spellings people use, mapped to the subject they stand for.
const ALIASES: &[(&str, &str)] = &[
    ("maths", "Mathematics"),
    ("math", "Mathematics"),
    ("pe", "Physical Education"),
    ("art", "Art and Design"),
    ("it", "Information Technology"),
    ("ict", "Information Technology"),
    ("cs", "Computer Science"),
    ("re", "Religious Education"),
    ("religious studies", "Religious Education"),
    ("mfl", "Modern Foreign Languages"),
    ("foreign languages", "Modern Foreign Languages"),
    ("languages", "Modern Foreign Languages"),
    ("french", "Modern Foreign Languages"),
    ("spanish", "Modern Foreign Languages"),
    ("german", "Modern Foreign Languages"),
    ("dt", "Design and Technology"),
    ("d&t", "Design and Technology"),
    ("business", "Business Studies"),
    ("food tech", "Food Technology"),
    ("food preparation and nutrition", "Food Technology"),
    ("media", "Media Studies"),
    ("pshe", "Personal, Social, Health and Economic Education"),
    ("stats", "Statistics"),
    ("environmental studies", "Environmental Science"),
];

fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace(" & ", " and ")
}

/// The subject a lesson's subject name stands for, if it gets a video. English (language
/// or literature) never does.
pub fn video_subject(name: &str) -> Option<&'static str> {
    let n = norm(name);
    // Drop a bracketed short form: "Physical Education (PE)".
    let n = match n.find(" (") {
        Some(i) => n[..i].to_string(),
        None => n,
    };
    if n.starts_with("english") {
        return None;
    }
    SUBJECTS
        .iter()
        .find(|s| norm(s) == n)
        .copied()
        .or_else(|| ALIASES.iter().find(|(a, _)| *a == n).map(|(_, s)| *s))
}

/// The look every clip is made in, added to each scene's prompt.
pub const STYLE: &str = "Visual style: flat 2D vector motion graphics in the manner of a \
modern animated science explainer. Bold, saturated colours on deep navy, indigo or purple \
backgrounds, with bright teal, orange, coral, pink and yellow accents. Simple rounded \
geometric shapes with no outlines, soft gradients, a gentle glow on light sources and a \
fine grain texture. Cute minimal characters and creatures with round heads and small dot \
eyes. Clean, uncluttered compositions with a clear focal point, smooth parallax camera \
moves and playful, precise motion. Bright, optimistic and scientifically accurate.";

/// What must not appear in a clip.
pub const NEGATIVE: &str = "photorealism, live action, real people, 3D render, on-screen \
text, captions, subtitles, letters, numbers written on screen, logos, watermarks, brand \
names";

/// Most scenes one lesson's video has (each is one clip, so this caps the cost).
pub const MAX_SCENES: usize = 3;
/// Length of each clip in seconds.
pub const SCENE_SECONDS: u32 = 8;

/// One scene: what is seen and what the narrator says over it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene {
    pub visual: String,
    #[serde(default)]
    pub narration: String,
}

impl Scene {
    /// The full prompt for this scene's clip: the picture, the look and the voice-over.
    pub fn prompt(&self) -> String {
        let mut p = format!("{}\n\n{STYLE}", self.visual.trim());
        if !self.narration.trim().is_empty() {
            p.push_str(&format!(
                "\n\nAudio: a calm, warm, curious narrator says: \"{}\" Soft ambient \
                 electronic music underneath; no other speech.",
                self.narration.trim().replace('"', "'")
            ));
        }
        p
    }
}

/// A lesson's video plan, from a ```` ```video ```` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Storyboard {
    /// One of [`SUBJECTS`].
    pub subject: &'static str,
    pub title: String,
    pub scenes: Vec<Scene>,
}

#[derive(Deserialize)]
struct RawBoard {
    #[serde(default)]
    subject: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    scenes: Vec<Scene>,
}

/// Reads the JSON inside a ```` ```video ```` block:
/// `{"subject": "Biology", "title": "...", "scenes": [{"visual": "...", "narration": "..."}]}`.
/// `None` when it isn't valid, has no scenes, or its subject doesn't get videos (English, or
/// anything not on the list). Keeps at most [`MAX_SCENES`] scenes.
pub fn parse_block(json: &str) -> Option<Storyboard> {
    let raw: RawBoard = serde_json::from_str(json.trim()).ok()?;
    let subject = video_subject(&raw.subject)?;
    let scenes: Vec<Scene> = raw
        .scenes
        .into_iter()
        .filter(|s| !s.visual.trim().is_empty())
        .take(MAX_SCENES)
        .collect();
    (!scenes.is_empty()).then(|| Storyboard {
        subject,
        title: if raw.title.trim().is_empty() {
            subject.to_string()
        } else {
            raw.title.trim().to_string()
        },
        scenes,
    })
}

/// Which video AI to use and whether to make videos without asking, kept in
/// `video.json` in the settings folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoSettings {
    /// The chosen model's id (e.g. `veo-3.1-fast-generate-preview`); empty means the default
    /// (Gemini's Veo).
    #[serde(default)]
    pub model: String,
    /// Start making a lesson's video as soon as the reply ends (on), or wait for "Make
    /// video" (off).
    #[serde(default = "yes")]
    pub automatic: bool,
}

fn yes() -> bool {
    true
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            model: String::new(),
            automatic: true,
        }
    }
}

impl VideoSettings {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("video.json")
    }

    pub fn load(dir: &Path) -> VideoSettings {
        std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(".video.json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, Self::path(dir))
    }
}

impl Storyboard {
    /// A short id from the storyboard's content (stable across runs and Rust versions), so
    /// a changed storyboard never reuses an old clip.
    pub fn id(&self) -> String {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |s: &str| {
            for b in s.bytes().chain([0]) {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        };
        eat(self.subject);
        eat(&self.title);
        for s in &self.scenes {
            eat(&s.visual);
            eat(&s.narration);
        }
        format!("{:08x}", h as u32 ^ (h >> 32) as u32)
    }
}

/// The folder a chat's clips go in: `<videos_dir>/<chat>`, with the chat id made safe.
fn chat_dir(videos_dir: &Path, chat: &str) -> PathBuf {
    let safe: String = chat
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    videos_dir.join(if safe.is_empty() { "chat".into() } else { safe })
}

/// Where scene `scene` of a storyboard from chat `chat` is saved:
/// `<videos_dir>/<chat>/<storyboard id>-scene<n>.mp4`.
pub fn clip_path(videos_dir: &Path, chat: &str, board: &Storyboard, scene: usize) -> PathBuf {
    chat_dir(videos_dir, chat).join(format!("{}-scene{}.mp4", board.id(), scene + 1))
}

/// Where the whole video (every scene joined, in order) is saved:
/// `<videos_dir>/<chat>/<storyboard id>.mp4`.
pub fn video_path(videos_dir: &Path, chat: &str, board: &Storyboard) -> PathBuf {
    chat_dir(videos_dir, chat).join(format!("{}.mp4", board.id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_subject_but_english_gets_videos() {
        for s in SUBJECTS {
            assert_eq!(video_subject(s), Some(*s));
        }
        assert_eq!(video_subject("  maths "), Some("Mathematics"));
        assert_eq!(
            video_subject("Physical Education (PE)"),
            Some("Physical Education")
        );
        assert_eq!(video_subject("PSHE"), Some(SUBJECTS[31]));
        assert_eq!(video_subject("Art & Design"), Some("Art and Design"));
        assert_eq!(video_subject("French"), Some("Modern Foreign Languages"));
        assert_eq!(video_subject("English Language"), None);
        assert_eq!(video_subject("English Literature"), None);
        assert_eq!(video_subject("english"), None);
        assert_eq!(video_subject("Cooking with cats"), None);
    }

    #[test]
    fn parses_storyboards() {
        let b = parse_block(
            r#"{"subject": "Biology", "title": "How cells divide", "scenes": [
                {"visual": "A round cell copies its DNA", "narration": "Every cell starts as one."},
                {"visual": "  ", "narration": "dropped"},
                {"visual": "Two cells", "narration": "Then there are two."},
                {"visual": "Four", "narration": ""},
                {"visual": "Eight", "narration": ""}
            ]}"#,
        )
        .unwrap();
        assert_eq!(b.subject, "Biology");
        assert_eq!(b.scenes.len(), MAX_SCENES);
        assert_eq!(b.scenes[1].visual, "Two cells");
        assert!(
            parse_block(r#"{"subject":"English Literature","scenes":[{"visual":"x"}]}"#).is_none()
        );
        assert!(parse_block(r#"{"subject":"Physics","scenes":[]}"#).is_none());
        assert!(parse_block("nope").is_none());
    }

    #[test]
    fn prompts_carry_the_style_and_the_voice_over() {
        let s = Scene {
            visual: "A comet swings past the Sun".into(),
            narration: "Comets are \"dirty snowballs\".".into(),
        };
        let p = s.prompt();
        assert!(p.starts_with("A comet swings past the Sun"));
        assert!(p.contains("flat 2D vector motion graphics"));
        assert!(p.contains("narrator says: \"Comets are 'dirty snowballs'.\""));
        assert!(
            !p.to_lowercase().contains("kurzgesagt"),
            "no studio is named"
        );
    }

    #[test]
    fn settings_and_paths() {
        let dir = std::env::temp_dir().join(format!("mnemo-video-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(VideoSettings::load(&dir).automatic);
        let s = VideoSettings {
            model: "sora-2".into(),
            automatic: false,
        };
        s.save(&dir).unwrap();
        assert_eq!(VideoSettings::load(&dir), s);
        std::fs::remove_dir_all(&dir).unwrap();
        let mut b = parse_block(r#"{"subject":"Physics","scenes":[{"visual":"x"}]}"#).unwrap();
        let id = b.id();
        assert_eq!(id.len(), 8);
        assert_eq!(
            clip_path(Path::new("/v"), "chat 1/../x", &b, 2),
            Path::new(&format!("/v/chat_1____x/{id}-scene3.mp4"))
        );
        assert_eq!(
            video_path(Path::new("/v"), "c", &b),
            Path::new(&format!("/v/c/{id}.mp4"))
        );
        b.scenes[0].narration = "changed".into();
        assert_ne!(b.id(), id, "a changed storyboard gets new files");
    }
}
