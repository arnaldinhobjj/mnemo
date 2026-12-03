//! Making a lesson's explainer video in the background. Each storyboard scene becomes one
//! clip from the learner's chosen video AI: start every clip, poll them until they finish
//! (video models take a minute or more), then download each to its file. Progress comes
//! back over a channel as [`Update`]s, so the window never waits on the network.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use mnemo_core::video::{self as plan, Storyboard};
use mnemo_llm::video::{self, Clip, Poll, VideoAi};

/// Where one scene's clip stands.
#[derive(Debug, Clone, PartialEq)]
pub enum SceneState {
    /// Sent; the provider hasn't started it yet.
    Waiting,
    /// Being made; some providers report a percentage.
    Making(Option<u8>),
    Ready(PathBuf),
    /// Refused by the provider's safety filter.
    Blocked(String),
    Failed(String),
}

impl SceneState {
    pub fn is_done(&self) -> bool {
        !matches!(self, SceneState::Waiting | SceneState::Making(_))
    }

    pub fn is_ready(&self) -> bool {
        matches!(self, SceneState::Ready(_))
    }

    /// A short status line for the video card.
    pub fn label(&self) -> String {
        match self {
            SceneState::Waiting => "Waiting to start…".into(),
            SceneState::Making(None) => "Making…".into(),
            SceneState::Making(Some(p)) => format!("Making… {p}%"),
            SceneState::Ready(_) => "Ready".into(),
            SceneState::Blocked(why) => format!("Not made: {why}"),
            SceneState::Failed(e) => format!("Failed: {e}"),
        }
    }
}

/// News about one scene of one storyboard (by [`Storyboard::id`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub board: String,
    pub scene: usize,
    pub state: SceneState,
}

/// The clip request for one scene, in the fixed art style.
pub fn clip(scene: &plan::Scene) -> Clip {
    Clip {
        prompt: scene.prompt(),
        negative: plan::NEGATIVE.to_string(),
        seconds: plan::SCENE_SECONDS,
    }
}

/// How often to ask the provider whether a clip is done: every 10 s, or
/// `MNEMO_VIDEO_POLL_MS` (for tests against a local mock).
pub fn poll_interval() -> Duration {
    std::env::var("MNEMO_VIDEO_POLL_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(Duration::from_secs(10), Duration::from_millis)
}

/// Longest a clip may take before it is given up on.
pub const TIMEOUT: Duration = Duration::from_secs(20 * 60);

/// Makes the listed scenes of `board` (index and file for each) on a background thread.
pub fn spawn(
    ai: VideoAi,
    key: String,
    board: &Storyboard,
    scenes: Vec<(usize, PathBuf)>,
    tx: Sender<Update>,
) {
    let id = board.id();
    let jobs: Vec<(usize, Clip, PathBuf)> = scenes
        .into_iter()
        .filter_map(|(i, path)| board.scenes.get(i).map(|s| (i, clip(s), path)))
        .collect();
    std::thread::spawn(move || run(ai, &key, &id, jobs, &tx, poll_interval()));
}

fn run(
    ai: VideoAi,
    key: &str,
    board: &str,
    jobs: Vec<(usize, Clip, PathBuf)>,
    tx: &Sender<Update>,
    every: Duration,
) {
    let send = |scene: usize, state: SceneState| {
        let _ = tx.send(Update {
            board: board.to_string(),
            scene,
            state,
        });
    };
    // Start them all, so the provider makes them side by side.
    let mut pending: Vec<(usize, String, PathBuf)> = Vec::new();
    for (i, clip, path) in jobs {
        match video::start(ai, key, &clip) {
            Ok(id) => {
                send(i, SceneState::Waiting);
                pending.push((i, id, path));
            }
            Err(e) => send(i, SceneState::Failed(e)),
        }
    }
    let began = Instant::now();
    while !pending.is_empty() {
        std::thread::sleep(every);
        let timed_out = began.elapsed() > TIMEOUT;
        pending.retain(|(i, id, path)| {
            let state = match video::poll(ai, key, id) {
                Ok(Poll::Running(p)) if !timed_out => {
                    send(*i, SceneState::Making(p));
                    return true;
                }
                Ok(Poll::Running(_)) => SceneState::Failed("took too long".into()),
                Ok(Poll::Ready(what)) => match video::download(ai, key, &what, path) {
                    Ok(()) => SceneState::Ready(path.clone()),
                    Err(e) => SceneState::Failed(e),
                },
                Ok(Poll::Blocked(why)) => SceneState::Blocked(why),
                Ok(Poll::Failed(e)) | Err(e) => SceneState::Failed(e),
            };
            send(*i, state);
            false
        });
    }
}

/// Opens a file or folder in the system's default app (a video player for clips).
pub fn open(path: &std::path::Path) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(opener).arg(path).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_use_the_style_and_fixed_length() {
        let s = plan::Scene {
            visual: "A tiny planet spins".into(),
            narration: "Planets spin.".into(),
        };
        let c = clip(&s);
        assert!(c.prompt.contains("flat 2D vector"));
        assert!(c.negative.contains("logos"));
        assert_eq!(c.seconds, 8);
    }

    #[test]
    fn states_read_plainly() {
        assert_eq!(SceneState::Making(Some(40)).label(), "Making… 40%");
        assert!(!SceneState::Waiting.is_done());
        assert!(SceneState::Blocked("x".into()).is_done());
        assert!(SceneState::Ready(PathBuf::from("a.mp4")).is_ready());
    }

    #[test]
    fn a_failed_start_is_reported_without_polling() {
        // Nothing listens on port 9, so the start fails at once.
        std::env::set_var("GOOGLE_GEMINI_BASE_URL", "http://127.0.0.1:9");
        let (tx, rx) = std::sync::mpsc::channel();
        let c = clip(&plan::Scene {
            visual: "x".into(),
            narration: String::new(),
        });
        run(
            VideoAi::VeoFast,
            "k",
            "b1",
            vec![(0, c, PathBuf::from("/nonexistent/a.mp4"))],
            &tx,
            Duration::from_millis(1),
        );
        let u = rx.try_recv().unwrap();
        assert_eq!((u.board.as_str(), u.scene), ("b1", 0));
        assert!(matches!(u.state, SceneState::Failed(_)), "{u:?}");
        assert!(rx.try_recv().is_err());
    }
}
