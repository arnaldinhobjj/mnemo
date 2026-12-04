//! Making a lesson's explainer video in the background. Each storyboard scene becomes one
//! clip from the learner's chosen video AI: start every clip, poll them until they finish
//! (video models take a minute or more), then download each to its file. Once every scene
//! is there, [`spawn_join`] joins them into one MP4 with ffmpeg. Progress comes back over a
//! channel as [`News`], so the window never waits on the network or on ffmpeg.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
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
    /// Stopped by the learner before it finished.
    Cancelled,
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
            SceneState::Cancelled => "Cancelled".into(),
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

/// Where joining a storyboard's scenes into one video stands.
#[derive(Debug, Clone, PartialEq)]
pub enum JoinState {
    Joining,
    Ready(PathBuf),
    Failed(String),
}

/// What a background job reports.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Scene(Update),
    /// Joining a storyboard's scenes into one video finished: the file, or why not.
    Joined {
        board: String,
        result: Result<PathBuf, String>,
    },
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
/// Setting the returned flag cancels the scenes not finished yet: each reports
/// [`SceneState::Cancelled`] and the provider is asked to stop it.
pub fn spawn(
    ai: VideoAi,
    key: String,
    board: &Storyboard,
    scenes: Vec<(usize, PathBuf)>,
    tx: Sender<News>,
) -> Arc<AtomicBool> {
    let id = board.id();
    let jobs: Vec<(usize, Clip, PathBuf)> = scenes
        .into_iter()
        .filter_map(|(i, path)| board.scenes.get(i).map(|s| (i, clip(s), path)))
        .collect();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    std::thread::spawn(move || run(ai, &key, &id, jobs, &tx, poll_interval(), &flag));
    cancel
}

/// Sleeps for `total`, waking early once `cancel` is set.
fn wait(total: Duration, cancel: &AtomicBool) {
    let step = Duration::from_millis(100);
    let end = Instant::now() + total;
    while !cancel.load(Ordering::Relaxed) {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        std::thread::sleep(left.min(step));
    }
}

fn run(
    ai: VideoAi,
    key: &str,
    board: &str,
    jobs: Vec<(usize, Clip, PathBuf)>,
    tx: &Sender<News>,
    every: Duration,
    cancel: &AtomicBool,
) {
    let cancelled = || cancel.load(Ordering::Relaxed);
    let send = |scene: usize, state: SceneState| {
        let _ = tx.send(News::Scene(Update {
            board: board.to_string(),
            scene,
            state,
        }));
    };
    // Start them all, so the provider makes them side by side.
    let mut pending: Vec<(usize, String, PathBuf)> = Vec::new();
    for (i, clip, path) in jobs {
        if cancelled() {
            send(i, SceneState::Cancelled);
            continue;
        }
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
        wait(every, cancel);
        if cancelled() {
            for (i, id, _) in pending.drain(..) {
                // Best effort: the scene is shown as cancelled either way.
                let _ = video::cancel(ai, key, &id);
                send(i, SceneState::Cancelled);
            }
            return;
        }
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

/// The ffmpeg program: `MNEMO_FFMPEG` if set (none if that file doesn't exist), else the first `ffmpeg` on `PATH`, else the
/// usual Homebrew and MacPorts places (apps started from the Dock don't get the shell's
/// `PATH` on macOS).
pub fn ffmpeg() -> Option<PathBuf> {
    // Set but not a file means "no ffmpeg" (how tests check that path).
    if let Some(p) = std::env::var_os("MNEMO_FFMPEG").filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let on_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default();
    on_path
        .into_iter()
        .chain(["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"].map(PathBuf::from))
        .map(|d| {
            d.join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            })
        })
        .find(|p| p.is_file())
}

/// What to tell the learner when ffmpeg is missing.
pub const NO_FFMPEG: &str = "Install ffmpeg to join the scenes into one video \
(on macOS: brew install ffmpeg). Each scene still plays on its own.";

/// The list file ffmpeg's concat demuxer reads: one `file '…'` line per clip, with single
/// quotes in paths escaped the way it expects.
pub fn concat_list(clips: &[PathBuf]) -> String {
    clips
        .iter()
        .map(|c| {
            format!(
                "file '{}'\n",
                c.display().to_string().replace('\'', "'\\''")
            )
        })
        .collect()
}

/// Joins `clips` in order into `out`. Clips from one provider share their codecs, so the
/// streams are copied (instant, no quality loss); if that fails, they are re-encoded.
/// Writes to a temporary file first, so `out` only ever holds a whole video.
pub fn join(ffmpeg: &Path, clips: &[PathBuf], out: &Path) -> Result<(), String> {
    if clips.is_empty() {
        return Err("There are no scenes to join.".into());
    }
    if let Some(missing) = clips.iter().find(|c| !c.is_file()) {
        return Err(format!("{} is missing.", missing.display()));
    }
    let list = out.with_extension("txt");
    let tmp = out.with_extension("part");
    std::fs::write(&list, concat_list(clips)).map_err(|e| e.to_string())?;
    let run = |codec: &[&str]| -> Result<(), String> {
        let o = Command::new(ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "concat",
                "-safe",
                "0",
                "-i",
            ])
            .arg(&list)
            .args(codec)
            .args(["-movflags", "+faststart", "-f", "mp4"])
            .arg(&tmp)
            .output()
            .map_err(|e| format!("Couldn't run ffmpeg ({e})."))?;
        if o.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&o.stderr);
            Err(format!(
                "ffmpeg couldn't join the scenes: {}",
                err.lines().last().unwrap_or("no reason given").trim()
            ))
        }
    };
    let result = run(&["-c", "copy"]).or_else(|_| {
        run(&[
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p", "-c:a",
            "aac", "-b:a", "160k",
        ])
    });
    let _ = std::fs::remove_file(&list);
    match result {
        Ok(()) => std::fs::rename(&tmp, out).map_err(|e| e.to_string()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Joins a storyboard's clips into `out` on a background thread, and reports
/// [`News::Joined`].
pub fn spawn_join(board: String, clips: Vec<PathBuf>, out: PathBuf, tx: Sender<News>) {
    std::thread::spawn(move || {
        let result = match ffmpeg() {
            Some(f) => join(&f, &clips, &out).map(|()| out),
            None => Err(NO_FFMPEG.to_string()),
        };
        let _ = tx.send(News::Joined { board, result });
    });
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

    /// Tests that point `GOOGLE_GEMINI_BASE_URL` somewhere take turns.
    static BASE_URL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn one_clip() -> Clip {
        clip(&plan::Scene {
            visual: "x".into(),
            narration: String::new(),
        })
    }

    fn scene_news(rx: &std::sync::mpsc::Receiver<News>) -> Vec<(usize, SceneState)> {
        rx.try_iter()
            .filter_map(|n| match n {
                News::Scene(u) => Some((u.scene, u.state)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_failed_start_is_reported_without_polling() {
        let _turn = BASE_URL.lock().unwrap_or_else(|e| e.into_inner());
        // Nothing listens on port 9, so the start fails at once.
        std::env::set_var("GOOGLE_GEMINI_BASE_URL", "http://127.0.0.1:9");
        let (tx, rx) = std::sync::mpsc::channel();
        run(
            VideoAi::OmniFlash,
            "k",
            "b1",
            vec![(0, one_clip(), PathBuf::from("/nonexistent/a.mp4"))],
            &tx,
            Duration::from_millis(1),
            &AtomicBool::new(false),
        );
        let News::Scene(u) = rx.try_recv().unwrap() else {
            panic!("expected scene news");
        };
        assert_eq!((u.board.as_str(), u.scene), ("b1", 0));
        assert!(matches!(u.state, SceneState::Failed(_)), "{u:?}");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn cancelled_before_starting_sends_nothing() {
        // No server at all: a request would fail, so Cancelled proves none was made.
        let (tx, rx) = std::sync::mpsc::channel();
        let jobs = (0..2)
            .map(|i| (i, one_clip(), PathBuf::from("/nonexistent/a.mp4")))
            .collect();
        run(
            VideoAi::OmniFlash,
            "k",
            "b",
            jobs,
            &tx,
            Duration::from_millis(1),
            &AtomicBool::new(true),
        );
        assert_eq!(
            scene_news(&rx),
            vec![(0, SceneState::Cancelled), (1, SceneState::Cancelled)]
        );
        assert!(SceneState::Cancelled.is_done() && !SceneState::Cancelled.is_ready());
    }

    #[test]
    fn cancelling_stops_running_clips_at_the_provider() {
        use std::io::{BufRead, BufReader, Write};
        let _turn = BASE_URL.lock().unwrap_or_else(|e| e.into_inner());
        // A tiny stand-in: every start returns a job, every poll says it is still running,
        // and each request line is recorded.
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for (n, conn) in server.incoming().enumerate() {
                let Ok(mut conn) = conn else { break };
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut len = 0;
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    if let Some(v) = h.to_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    if h.trim().is_empty() {
                        break;
                    }
                }
                let mut body = vec![0; len];
                std::io::Read::read_exact(&mut reader, &mut body).unwrap();
                log.lock().unwrap().push(first.trim().to_string());
                let reply = format!(r#"{{"id":"j{n}","status":"in_progress"}}"#);
                write!(
                    conn,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\
                     content-length: {}\r\nconnection: close\r\n\r\n{reply}",
                    reply.len()
                )
                .unwrap();
            }
        });
        std::env::set_var("GOOGLE_GEMINI_BASE_URL", format!("http://127.0.0.1:{port}"));
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            run(
                VideoAi::OmniFlash,
                "k",
                "b",
                vec![(0, one_clip(), PathBuf::from("/nonexistent/a.mp4"))],
                &tx,
                Duration::from_millis(50),
                &flag,
            )
        });
        std::thread::sleep(Duration::from_millis(300));
        cancel.store(true, Ordering::Relaxed);
        worker.join().unwrap();
        let news = scene_news(&rx);
        assert_eq!(news.last(), Some(&(0, SceneState::Cancelled)), "{news:?}");
        let seen = seen.lock().unwrap();
        assert!(
            seen[0].starts_with("POST /v1beta/interactions "),
            "{seen:?}"
        );
        assert!(
            seen.iter()
                .any(|l| l.starts_with("POST /v1beta/interactions/j0/cancel ")),
            "{seen:?}"
        );
    }

    #[test]
    fn concat_lists_escape_quotes() {
        assert_eq!(
            concat_list(&[PathBuf::from("/v/a.mp4"), PathBuf::from("/v/it's.mp4")]),
            "file '/v/a.mp4'\nfile '/v/it'\\''s.mp4'\n"
        );
    }

    #[test]
    fn joins_clips_into_one_video() {
        let Some(ff) = ffmpeg() else {
            eprintln!("ffmpeg not installed; skipping");
            return;
        };
        let dir = std::env::temp_dir().join(format!("mnemo-join-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Two 1 s clips with sound, like a provider's (H.264 + AAC), one with a quote in
        // its name.
        let clips: Vec<PathBuf> = ["a.mp4", "it's.mp4"].iter().map(|n| dir.join(n)).collect();
        for c in &clips {
            let ok = Command::new(&ff)
                .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i"])
                .arg("testsrc=duration=1:size=320x180:rate=24")
                .args([
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=1",
                    "-pix_fmt",
                    "yuv420p",
                ])
                .args(["-c:v", "libx264", "-c:a", "aac", "-shortest"])
                .arg(c)
                .status()
                .unwrap()
                .success();
            assert!(ok);
        }
        let out = dir.join("whole.mp4");
        join(&ff, &clips, &out).unwrap();
        assert!(out.is_file());
        assert!(!dir.join("whole.txt").exists() && !dir.join("whole.part").exists());
        let probe = Command::new(ff.with_file_name("ffprobe"))
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "csv=p=0",
            ])
            .arg(&out)
            .output();
        if let Ok(p) = probe {
            let secs: f32 = String::from_utf8_lossy(&p.stdout)
                .trim()
                .parse()
                .unwrap_or(0.0);
            assert!((1.9..2.2).contains(&secs), "joined length {secs}");
        }
        // A missing clip is reported, and nothing is written.
        let gone = dir.join("gone.mp4");
        assert!(join(&ff, &[gone], &dir.join("x.mp4")).is_err());
        assert!(!dir.join("x.mp4").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
