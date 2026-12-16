//! Playing a spoken recap (`mnemo_core::recap`): its lines said in turn by two of the
//! speaking voices on this computer, on a background thread, through the same speakers as
//! Talk with Mnemo ([`crate::talk::Player`]). With `mock` set and no voice that loads (a
//! container), each line is silence as long as it would take to say, so the rest behaves
//! the same.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mnemo_voice::speech::{Speaker, SpeechVoice};

use crate::talk::{silence_for, Player};

/// The second voice for a recap led by `host`: the same number of the other set (Female 2
/// and Male 2), so the two sound clearly apart. The Mac's voice has only itself.
pub fn guest_for(host: SpeechVoice) -> SpeechVoice {
    match host.speaker() {
        Some(i) => SpeechVoice::ALL[((i + 5) % 10) as usize],
        None => SpeechVoice::Mac,
    }
}

/// A recap being played.
pub struct Playback {
    line: Arc<AtomicUsize>,
    done: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
}

impl Playback {
    /// Starts saying `lines` (`true` for the second voice's), `host` for Mnemo's.
    pub fn start(
        lines: Vec<(bool, String)>,
        host: SpeechVoice,
        dir: PathBuf,
        language: &'static str,
        mock: bool,
    ) -> Playback {
        let p = Playback {
            line: Arc::new(AtomicUsize::new(0)),
            done: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            error: Arc::new(Mutex::new(None)),
        };
        let (line, done, stop, error) = (
            p.line.clone(),
            p.done.clone(),
            p.stop.clone(),
            p.error.clone(),
        );
        let guest = guest_for(host);
        let _ = std::thread::Builder::new()
            .name("recap".into())
            .spawn(move || {
                let speaker = match Speaker::load(host, &dir) {
                    Ok(s) => Some(s),
                    Err(_) if mock => None,
                    Err(e) => {
                        *error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                        done.store(true, Ordering::Relaxed);
                        return;
                    }
                };
                let player = Player::start();
                for (i, (second, text)) in lines.iter().enumerate() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    line.store(i, Ordering::Relaxed);
                    let voice = if *second { guest } else { host };
                    let audio = match &speaker {
                        Some(s) => s.say_as(text, language, voice),
                        None => Ok(silence_for(text)),
                    };
                    match audio {
                        Ok(a) => player.push(&a),
                        Err(e) => {
                            *error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                            break;
                        }
                    }
                    // Say the next line once this one has been heard.
                    while player.busy() && !stop.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(30));
                    }
                }
                player.close();
                done.store(true, Ordering::Relaxed);
            });
        p
    }

    /// The line being said.
    pub fn line(&self) -> usize {
        self.line.load(Ordering::Relaxed)
    }

    pub fn done(&self) -> bool {
        self.done.load(Ordering::Relaxed)
    }

    /// Why it stopped early, if it did.
    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_voice_is_from_the_other_set() {
        assert_eq!(guest_for(SpeechVoice::Female2), SpeechVoice::Male2);
        assert_eq!(guest_for(SpeechVoice::Male5), SpeechVoice::Female5);
        assert_eq!(guest_for(SpeechVoice::Mac), SpeechVoice::Mac);
    }

    #[test]
    fn a_recap_plays_line_by_line_without_a_voice_when_mocked() {
        let p = Playback::start(
            vec![(false, "One two.".into()), (true, "Three.".into())],
            SpeechVoice::Female1,
            std::env::temp_dir().join("mnemo-no-voices-here"),
            "en",
            true,
        );
        let start = std::time::Instant::now();
        while !p.done() && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(p.done());
        assert_eq!(p.line(), 1);
        assert_eq!(p.error(), None);
    }
}
