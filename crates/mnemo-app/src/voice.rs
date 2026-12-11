//! Speaking instead of typing: the microphone, the one-time Whisper setup and the
//! background transcription, as one small state machine the composer draws.
//!
//! Recording, downloading and transcribing all run on their own threads; [`Voice::poll`]
//! (called on a short timer only while one of them is under way) collects what happened as
//! [`Event`]s for `main.rs` to act on. What was said is put into the composer, not sent, so
//! the learner can fix a misheard word first.
//!
//! `MNEMO_VOICE_MOCK="some text"` stands in for the microphone and the model (a container
//! has neither): recording captures nothing and "transcribing" returns that text after a
//! moment. Only for checking the screens headless.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use mnemo_voice::{DownloadError, Engine, Language, Model, Progress, VoiceSettings};

/// The longest one recording may run before it stops by itself.
pub const MAX_RECORDING: Duration = Duration::from_secs(120);

/// What the microphone thread shares with the app.
#[derive(Default)]
struct Shared {
    /// Interleaved samples as the device gives them.
    samples: Mutex<Vec<f32>>,
    /// `(channels, rate)` once the stream is open.
    format: Mutex<Option<(u16, u32)>>,
    /// Why the microphone couldn't be opened or stopped working.
    error: Mutex<Option<String>>,
    stop: AtomicBool,
    /// The loudest recent sample, as `f32` bits (for the level dots).
    level: AtomicU32,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A recording under way.
pub struct Recording {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
    started: Instant,
    mock: Option<String>,
}

impl Recording {
    fn start(mock: Option<String>) -> Recording {
        let shared = Arc::new(Shared::default());
        let thread = if mock.is_some() {
            None
        } else {
            let mic = shared.clone();
            std::thread::Builder::new()
                .name("voice-mic".into())
                .spawn(move || match open_mic(mic.clone()) {
                    // The stream lives on this thread until the recording ends.
                    Ok(_stream) => {
                        while !mic.stop.load(Ordering::Relaxed) {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                    }
                    Err(e) => *lock(&mic.error) = Some(e),
                })
                .map_err(|e| *lock(&shared.error) = Some(e.to_string()))
                .ok()
        };
        Recording {
            shared,
            thread,
            started: Instant::now(),
            mock,
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// How loud the microphone is right now, 0 to 1.
    pub fn level(&self) -> f32 {
        if self.mock.is_some() {
            // A gentle wobble so the mock's dots move.
            return 0.35 + 0.3 * (self.started.elapsed().as_secs_f32() * 5.0).sin().abs();
        }
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    fn error(&self) -> Option<String> {
        lock(&self.shared.error).clone()
    }

    /// Stops the microphone and hands back what it heard as 16 kHz mono.
    fn finish(mut self) -> Vec<f32> {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let samples = std::mem::take(&mut *lock(&self.shared.samples));
        let (channels, rate) = lock(&self.shared.format).unwrap_or((1, mnemo_voice::RATE));
        mnemo_voice::to_whisper_input(&samples, channels, rate)
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

/// Opens the default microphone and starts filling `shared.samples`.
fn open_mic(shared: Arc<Shared>) -> Result<cpal::Stream, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    const NO_MIC: &str = "No microphone was found. Plug one in, or allow Mnemo to use the \
                          microphone in System Settings › Privacy & Security › Microphone.";
    let device = cpal::default_host()
        .default_input_device()
        .ok_or(NO_MIC.to_string())?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("{NO_MIC} ({e})"))?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    *lock(&shared.format) = Some((config.channels, config.sample_rate.0));
    let on_error = {
        let shared = shared.clone();
        move |e: cpal::StreamError| {
            *lock(&shared.error) = Some(format!("The microphone stopped: {e}"));
        }
    };
    fn push(shared: &Shared, data: impl Iterator<Item = f32>) {
        let mut samples = lock(&shared.samples);
        let before = samples.len();
        samples.extend(data);
        let peak = mnemo_voice::peak(&samples[before..]);
        shared.level.store(peak.to_bits(), Ordering::Relaxed);
    }
    let stream = match format {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &config,
            move |d: &[f32], _: &cpal::InputCallbackInfo| push(&shared, d.iter().copied()),
            on_error,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &config,
            move |d: &[i16], _: &cpal::InputCallbackInfo| {
                push(&shared, d.iter().map(|s| *s as f32 / 32_768.0))
            },
            on_error,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_input_stream(
            &config,
            move |d: &[u16], _: &cpal::InputCallbackInfo| {
                push(&shared, d.iter().map(|s| (*s as f32 - 32_768.0) / 32_768.0))
            },
            on_error,
            None,
        ),
        cpal::SampleFormat::I32 => device.build_input_stream(
            &config,
            move |d: &[i32], _: &cpal::InputCallbackInfo| {
                push(&shared, d.iter().map(|s| *s as f32 / 2_147_483_648.0))
            },
            on_error,
            None,
        ),
        other => {
            return Err(format!(
                "The microphone's format ({other:?}) isn't supported."
            ))
        }
    }
    .map_err(|e| format!("{NO_MIC} ({e})"))?;
    stream.play().map_err(|e| format!("{NO_MIC} ({e})"))?;
    Ok(stream)
}

/// What the microphone button is doing.
pub enum State {
    Idle,
    Recording(Recording),
    Transcribing(mpsc::Receiver<Result<String, String>>),
}

/// Where the one-time setup stands (the model file being there is what "ready" means).
pub enum Setup {
    Idle,
    Downloading {
        model: Model,
        progress: Arc<Progress>,
        rx: mpsc::Receiver<Result<PathBuf, DownloadError>>,
    },
    Failed(String),
}

/// Something that finished, for `main.rs` to act on and log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// What the learner said, ready for the composer.
    Heard(String),
    /// Nothing usable came of the recording (silence, no microphone, a Whisper error).
    NotHeard(String),
    SetupDone(Model),
    SetupFailed(String),
    SetupCancelled,
}

/// Voice input as the app holds it.
pub struct Voice {
    pub settings: VoiceSettings,
    settings_dir: PathBuf,
    models_dir: PathBuf,
    pub state: State,
    pub setup: Setup,
    /// The settings card is showing above the composer.
    pub open: bool,
    /// Why the last recording gave nothing, shown above the composer until the next try.
    pub note: Option<String>,
    /// Whisper, with its model kept loaded between recordings.
    engine: Arc<Engine>,
    mock: Option<String>,
}

impl Voice {
    /// `models_dir` is where the Whisper models live (`~/Mnemo/Models/whisper`).
    pub fn load(settings_dir: &Path, models_dir: &Path) -> Voice {
        Voice {
            settings: VoiceSettings::load(settings_dir),
            settings_dir: settings_dir.to_path_buf(),
            models_dir: models_dir.to_path_buf(),
            state: State::Idle,
            setup: Setup::Idle,
            open: false,
            note: None,
            engine: Arc::new(Engine::new()),
            mock: std::env::var("MNEMO_VOICE_MOCK")
                .ok()
                .filter(|s| !s.is_empty()),
        }
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    /// The chosen model is on disk.
    pub fn ready(&self) -> bool {
        self.settings.model.installed(&self.models_dir)
    }

    pub fn recording(&self) -> Option<&Recording> {
        match &self.state {
            State::Recording(r) => Some(r),
            _ => None,
        }
    }

    pub fn transcribing(&self) -> bool {
        matches!(self.state, State::Transcribing(_))
    }

    /// `(bytes done, bytes in all)` while the model downloads.
    pub fn downloading(&self) -> Option<(u64, u64)> {
        match &self.setup {
            Setup::Downloading { progress, .. } => Some((
                progress.done.load(Ordering::Relaxed),
                progress.total.load(Ordering::Relaxed),
            )),
            _ => None,
        }
    }

    /// Something runs in the background, so [`Voice::poll`] should be called.
    pub fn busy(&self) -> bool {
        !matches!(self.state, State::Idle) || matches!(self.setup, Setup::Downloading { .. })
    }

    /// The microphone button: start listening, or stop and write it down. Not set up yet,
    /// it opens the settings card instead.
    pub fn mic(&mut self) {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => {
                if self.ready() {
                    self.note = None;
                    self.state = State::Recording(Recording::start(self.mock.clone()));
                    self.warm();
                } else {
                    self.open = true;
                }
            }
            State::Recording(r) => self.state = self.transcribe(r),
            busy @ State::Transcribing(_) => self.state = busy,
        }
    }

    /// Loads the model while the learner speaks, so writing it down starts at once (only
    /// the first recording after starting Mnemo, or after a change of model, waits for it).
    fn warm(&self) {
        if self.mock.is_some() {
            return;
        }
        let engine = self.engine.clone();
        let model = self.settings.model.path(&self.models_dir);
        let _ = std::thread::Builder::new()
            .name("voice-warm".into())
            .spawn(move || {
                // A failure here shows when transcribing, which tries again.
                let _ = engine.warm(&model);
            });
    }

    /// Throws the recording away.
    pub fn discard(&mut self) {
        if matches!(self.state, State::Recording(_)) {
            self.state = State::Idle;
        }
    }

    fn transcribe(&mut self, recording: Recording) -> State {
        let (tx, rx) = mpsc::channel();
        let model = self.settings.model.path(&self.models_dir);
        let language = self.settings.language();
        let engine = self.engine.clone();
        let mock = recording.mock.clone();
        let spawned = std::thread::Builder::new()
            .name("voice-whisper".into())
            .spawn(move || {
                let result = match mock {
                    Some(text) => {
                        std::thread::sleep(Duration::from_millis(1500));
                        Ok(text)
                    }
                    None => {
                        let samples = recording.finish();
                        if samples.len() < mnemo_voice::RATE as usize / 4
                            || mnemo_voice::peak(&samples) < 0.01
                        {
                            Err(
                                "I didn't hear anything. Check the microphone and try again."
                                    .to_string(),
                            )
                        } else {
                            engine.transcribe(&model, &samples, language)
                        }
                    }
                };
                let _ = tx.send(result);
            });
        if let Err(e) = spawned {
            self.note = Some(e.to_string());
            return State::Idle;
        }
        State::Transcribing(rx)
    }

    pub fn pick_model(&mut self, model: Model) -> Result<(), String> {
        if matches!(self.setup, Setup::Downloading { .. }) {
            return Ok(());
        }
        if self.settings.model != model {
            self.engine.unload();
        }
        self.settings.model = model;
        self.setup = Setup::Idle;
        self.settings.save(&self.settings_dir)
    }

    pub fn pick_language(&mut self, language: Language) -> Result<(), String> {
        self.settings.language = language.code.to_string();
        self.settings.save(&self.settings_dir)
    }

    /// Starts downloading the chosen model.
    pub fn set_up(&mut self) {
        if matches!(self.setup, Setup::Downloading { .. }) || self.ready() {
            return;
        }
        let model = self.settings.model;
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let dir = self.models_dir.clone();
        let shared = progress.clone();
        let spawned = std::thread::Builder::new()
            .name("voice-setup".into())
            .spawn(move || {
                let _ = tx.send(mnemo_voice::download(model, &dir, &shared));
            });
        self.setup = match spawned {
            Ok(_) => Setup::Downloading {
                model,
                progress,
                rx,
            },
            Err(e) => Setup::Failed(e.to_string()),
        };
    }

    pub fn cancel_setup(&mut self) {
        if let Setup::Downloading { progress, .. } = &self.setup {
            progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Deletes the chosen model's file.
    pub fn remove(&mut self) -> Result<(), String> {
        self.discard();
        self.engine.unload();
        mnemo_voice::remove(self.settings.model, &self.models_dir)
    }

    /// Collects what the background work finished since the last call.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => {}
            State::Recording(r) => {
                if let Some(e) = r.error() {
                    self.note = Some(e.clone());
                    events.push(Event::NotHeard(e));
                } else if r.elapsed() >= MAX_RECORDING {
                    self.state = self.transcribe(r);
                } else {
                    self.state = State::Recording(r);
                }
            }
            State::Transcribing(rx) => match rx.try_recv() {
                Ok(Ok(text)) if !text.trim().is_empty() => events.push(Event::Heard(text)),
                Ok(Ok(_)) => {
                    let e = "I couldn't make out any words. Try again, a little closer to the \
                             microphone."
                        .to_string();
                    self.note = Some(e.clone());
                    events.push(Event::NotHeard(e));
                }
                Ok(Err(e)) => {
                    self.note = Some(e.clone());
                    events.push(Event::NotHeard(e));
                }
                Err(mpsc::TryRecvError::Empty) => self.state = State::Transcribing(rx),
                Err(mpsc::TryRecvError::Disconnected) => {
                    let e = "Whisper stopped unexpectedly. Try again.".to_string();
                    self.note = Some(e.clone());
                    events.push(Event::NotHeard(e));
                }
            },
        }
        if let Setup::Downloading { model, rx, .. } = &self.setup {
            let model = *model;
            let done = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(DownloadError::Failed(
                    "The download stopped unexpectedly. Try again.".into(),
                ))),
            };
            match done {
                None => {}
                Some(Ok(_)) => {
                    self.setup = Setup::Idle;
                    events.push(Event::SetupDone(model));
                }
                Some(Err(DownloadError::Cancelled)) => {
                    self.setup = Setup::Idle;
                    events.push(Event::SetupCancelled);
                }
                Some(Err(DownloadError::Failed(e))) => {
                    self.setup = Setup::Failed(e.clone());
                    events.push(Event::SetupFailed(e));
                }
            }
        }
        events
    }
}

/// "0:07" for a recording's clock.
pub fn clock(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

/// "34 of 142 MB" while downloading (the total may not be known yet).
pub fn progress_text(done: u64, total: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if total == 0 {
        format!("{} MB", done / MB)
    } else {
        format!("{} of {} MB", done / MB, total.div_ceil(MB))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mnemo-voice-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn voice(name: &str, mock: Option<&str>) -> Voice {
        let dir = scratch(name);
        let mut v = Voice::load(&dir.join("Settings"), &dir.join("Models"));
        v.mock = mock.map(String::from);
        v
    }

    fn wait(v: &mut Voice) -> Vec<Event> {
        for _ in 0..400 {
            let events = v.poll();
            if !events.is_empty() {
                return events;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("nothing happened");
    }

    #[test]
    fn the_mic_opens_setup_until_whisper_is_ready() {
        let mut v = voice("unready", Some("hello"));
        assert!(!v.ready() && !v.open);
        v.mic();
        assert!(v.open && v.recording().is_none() && !v.busy());
    }

    #[test]
    fn speaking_goes_record_then_transcribe_then_heard() {
        let mut v = voice("speak", Some("How does a cam work?"));
        std::fs::create_dir_all(v.models_dir()).unwrap();
        std::fs::write(v.settings.model.path(v.models_dir()), b"model").unwrap();
        assert!(v.ready());
        v.mic();
        assert!(v.recording().is_some() && v.busy());
        assert!(v.poll().is_empty());
        v.mic();
        assert!(v.transcribing());
        // The button does nothing while Whisper works.
        v.mic();
        assert!(v.transcribing());
        assert_eq!(
            wait(&mut v),
            vec![Event::Heard("How does a cam work?".into())]
        );
        assert!(!v.busy() && v.note.is_none());
    }

    #[test]
    fn a_discarded_recording_is_not_transcribed() {
        let mut v = voice("discard", Some("x"));
        std::fs::create_dir_all(v.models_dir()).unwrap();
        std::fs::write(v.settings.model.path(v.models_dir()), b"model").unwrap();
        v.mic();
        v.discard();
        assert!(!v.busy() && v.poll().is_empty());
    }

    #[test]
    fn picking_a_model_is_saved_and_changes_what_ready_means() {
        let mut v = voice("pick", None);
        std::fs::create_dir_all(v.models_dir()).unwrap();
        std::fs::write(Model::Base.path(v.models_dir()), b"model").unwrap();
        assert!(v.ready());
        v.pick_model(Model::Small).unwrap();
        assert!(!v.ready());
        let again = Voice::load(&v.settings_dir, &v.models_dir);
        assert_eq!(again.settings.model, Model::Small);
        v.pick_language(Language::from_code("pt")).unwrap();
        let again = Voice::load(&v.settings_dir, &v.models_dir);
        assert_eq!(again.settings.language().name, "Português");
        assert_eq!(again.settings.model, Model::Small);
        v.pick_model(Model::Base).unwrap();
        v.remove().unwrap();
        assert!(!v.ready());
    }

    #[test]
    fn clocks_and_progress_read_plainly() {
        assert_eq!(clock(Duration::from_secs(7)), "0:07");
        assert_eq!(clock(Duration::from_secs(83)), "1:23");
        assert_eq!(
            progress_text(36 * 1024 * 1024, 148 * 1024 * 1024),
            "36 of 148 MB"
        );
        assert_eq!(progress_text(3 * 1024 * 1024, 0), "3 MB");
    }
}
