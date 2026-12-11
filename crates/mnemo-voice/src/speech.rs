//! Mnemo's speaking voice, on this computer: free open voices (Piper, Kokoro) run through
//! sherpa-onnx, or the Mac's own voice. Like Whisper, a voice is one download, kept in
//! `~/Mnemo/Models/voices`, together with the small Silero model that hears when the
//! learner stops talking ([`crate::listen`]).
//!
//! The files come from sherpa-onnx's GitHub releases, where each voice is a `.tar.bz2`
//! with the model, its tokens and the pronunciation data. [`download`] fetches one,
//! checks its SHA-1 and unpacks it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};

use crate::{download_from, DownloadError, Progress};

/// Where the voices come from (sherpa-onnx's releases). `MNEMO_VOICES_URL` replaces it,
/// for tests and mirrors: that folder then holds `<archive>.tar.bz2` and
/// `silero_vad.onnx` side by side.
pub const RELEASES_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";

/// The voice activity detector's file and its SHA-1.
pub const VAD_FILE: &str = "silero_vad.onnx";
const VAD_SHA1: &str = "f7b6152f842c088fa7cc858594b5d0c1dcc1d6c9";

/// The voices Mnemo offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpeechVoice {
    #[default]
    PiperEnglish,
    KokoroEnglish,
    PiperPortuguese,
    PiperSpanish,
    PiperFrench,
    PiperGerman,
    PiperItalian,
    /// The voice set in the Mac's System Settings, through `say`.
    Mac,
}

/// How a voice is run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A Piper (VITS) model: `onnx` is its file in the unpacked folder.
    Piper {
        onnx: &'static str,
    },
    /// Kokoro, speaking as one of its built-in speakers.
    Kokoro {
        speaker: i32,
    },
    Mac,
}

impl SpeechVoice {
    pub const ALL: [SpeechVoice; 8] = [
        SpeechVoice::PiperEnglish,
        SpeechVoice::KokoroEnglish,
        SpeechVoice::PiperPortuguese,
        SpeechVoice::PiperSpanish,
        SpeechVoice::PiperFrench,
        SpeechVoice::PiperGerman,
        SpeechVoice::PiperItalian,
        SpeechVoice::Mac,
    ];

    /// The language it speaks, as a Whisper code (`None`: the Mac's own setting).
    pub fn language(self) -> Option<&'static str> {
        match self {
            SpeechVoice::PiperEnglish | SpeechVoice::KokoroEnglish => Some("en"),
            SpeechVoice::PiperPortuguese => Some("pt"),
            SpeechVoice::PiperSpanish => Some("es"),
            SpeechVoice::PiperFrench => Some("fr"),
            SpeechVoice::PiperGerman => Some("de"),
            SpeechVoice::PiperItalian => Some("it"),
            SpeechVoice::Mac => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SpeechVoice::PiperEnglish => "English · Lessac",
            SpeechVoice::KokoroEnglish => "English · Kokoro",
            SpeechVoice::PiperPortuguese => "Português (Brasil) · Faber",
            SpeechVoice::PiperSpanish => "Español · Davefx",
            SpeechVoice::PiperFrench => "Français · Siwis",
            SpeechVoice::PiperGerman => "Deutsch · Thorsten",
            SpeechVoice::PiperItalian => "Italiano · Paola",
            SpeechVoice::Mac => "The Mac's own voice",
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            SpeechVoice::PiperEnglish => Kind::Piper {
                onnx: "en_US-lessac-medium.onnx",
            },
            SpeechVoice::KokoroEnglish => Kind::Kokoro { speaker: 0 },
            SpeechVoice::PiperPortuguese => Kind::Piper {
                onnx: "pt_BR-faber-medium.onnx",
            },
            SpeechVoice::PiperSpanish => Kind::Piper {
                onnx: "es_ES-davefx-medium.onnx",
            },
            SpeechVoice::PiperFrench => Kind::Piper {
                onnx: "fr_FR-siwis-medium.onnx",
            },
            SpeechVoice::PiperGerman => Kind::Piper {
                onnx: "de_DE-thorsten-medium.onnx",
            },
            SpeechVoice::PiperItalian => Kind::Piper {
                onnx: "it_IT-paola-medium.onnx",
            },
            SpeechVoice::Mac => Kind::Mac,
        }
    }

    /// The release archive's name without `.tar.bz2`, which is also the folder it unpacks
    /// to. `None` for the Mac's voice, which needs no download.
    pub fn archive(self) -> Option<&'static str> {
        Some(match self {
            SpeechVoice::PiperEnglish => "vits-piper-en_US-lessac-medium",
            SpeechVoice::KokoroEnglish => "kokoro-int8-en-v0_19",
            SpeechVoice::PiperPortuguese => "vits-piper-pt_BR-faber-medium",
            SpeechVoice::PiperSpanish => "vits-piper-es_ES-davefx-medium",
            SpeechVoice::PiperFrench => "vits-piper-fr_FR-siwis-medium",
            SpeechVoice::PiperGerman => "vits-piper-de_DE-thorsten-medium",
            SpeechVoice::PiperItalian => "vits-piper-it_IT-paola-medium",
            SpeechVoice::Mac => return None,
        })
    }

    /// The archive's SHA-1 (worked out from the release files on 2026-12-11).
    fn sha1(self) -> Option<&'static str> {
        Some(match self {
            SpeechVoice::PiperEnglish => "74703204c26c9c6d9cc6aa406a0bac3b462d3866",
            SpeechVoice::KokoroEnglish => "7083b7e6d3630788571788b040cbcd58090f53e1",
            SpeechVoice::PiperPortuguese => "dc7839efc3e7c95a2cf030e99069f22f6120922d",
            SpeechVoice::PiperSpanish => "4eda086b23539ed8a081daf8a910023942bd7652",
            SpeechVoice::PiperFrench => "909bf09677e9ae8fdaf883154e4bf7d69275e516",
            SpeechVoice::PiperGerman => "9e6db9a5dd29c4dc29ffcfab8c73581b6a9b457d",
            SpeechVoice::PiperItalian => "dc6de8ad0fc07f8f5c9d5085380320d0b83c3ff6",
            SpeechVoice::Mac => return None,
        })
    }

    /// The download's size in MiB (0 for the Mac's voice).
    pub fn mib(self) -> u64 {
        match self {
            SpeechVoice::KokoroEnglish => 98,
            SpeechVoice::Mac => 0,
            _ => 64,
        }
    }

    /// What the learner trades.
    pub fn note(self) -> &'static str {
        match self {
            SpeechVoice::KokoroEnglish => "most natural, slower to start",
            SpeechVoice::Mac => "no download, more robotic",
            _ => "quick and natural",
        }
    }

    /// The voice that speaks `language` (a Whisper code), if one does.
    pub fn for_language(language: &str) -> Option<SpeechVoice> {
        SpeechVoice::ALL
            .into_iter()
            .find(|v| v.language() == Some(language) && *v != SpeechVoice::KokoroEnglish)
    }

    /// Where its unpacked folder sits in `dir`.
    pub fn folder(self, dir: &Path) -> Option<PathBuf> {
        self.archive().map(|a| dir.join(a))
    }

    /// Its files are on disk (always, for the Mac's voice), with the detector's.
    pub fn installed(self, dir: &Path) -> bool {
        let voice = match self.folder(dir) {
            Some(folder) => folder.join("tokens.txt").is_file(),
            None => true,
        };
        voice && dir.join(VAD_FILE).is_file()
    }
}

impl std::fmt::Display for SpeechVoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpeechVoice::Mac => write!(f, "{} · {}", self.name(), self.note()),
            _ => write!(f, "{} · {} MB · {}", self.name(), self.mib(), self.note()),
        }
    }
}

/// The folder the files come from, and whether it is the real one (whose files have
/// known SHA-1s).
fn source() -> (String, bool) {
    match std::env::var("MNEMO_VOICES_URL") {
        Ok(url) if !url.trim().is_empty() => (url.trim().trim_end_matches('/').to_string(), false),
        _ => (RELEASES_URL.to_string(), true),
    }
}

/// Downloads `voice` (and the voice activity detector, if missing) into `dir` and unpacks
/// it. `progress.unpacking` is set while the archive is unpacked.
pub fn download(voice: SpeechVoice, dir: &Path, progress: &Progress) -> Result<(), DownloadError> {
    let fail = DownloadError::Failed;
    let (base, real) = source();
    fs::create_dir_all(dir).map_err(|e| fail(format!("Couldn't make {}: {e}", dir.display())))?;
    if !dir.join(VAD_FILE).is_file() {
        let url = if real {
            format!("{base}/asr-models/{VAD_FILE}")
        } else {
            format!("{base}/{VAD_FILE}")
        };
        download_from(
            &url,
            &dir.join(VAD_FILE),
            real.then_some(VAD_SHA1),
            progress,
        )?;
    }
    let Some(archive) = voice.archive() else {
        return Ok(());
    };
    let file = format!("{archive}.tar.bz2");
    let url = if real {
        format!("{base}/tts-models/{file}")
    } else {
        format!("{base}/{file}")
    };
    let packed = dir.join(&file);
    download_from(&url, &packed, voice.sha1().filter(|_| real), progress)?;
    if progress.cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_file(&packed);
        return Err(DownloadError::Cancelled);
    }
    progress.unpacking.store(true, Ordering::Relaxed);
    let unpacked = unpack(&packed, dir, archive);
    let _ = fs::remove_file(&packed);
    unpacked.map_err(fail)
}

/// Unpacks `packed` (a `.tar.bz2` holding the folder `name`) into `dir/name`, through a
/// scratch folder so a half-unpacked voice is never taken for a whole one.
fn unpack(packed: &Path, dir: &Path, name: &str) -> Result<(), String> {
    let scratch = dir.join(format!(".unpack-{name}"));
    let _ = fs::remove_dir_all(&scratch);
    let file = fs::File::open(packed).map_err(|e| format!("Couldn't open the download: {e}"))?;
    let mut archive = tar::Archive::new(bzip2::read::BzDecoder::new(std::io::BufReader::new(file)));
    // `unpack` refuses entries that would land outside the folder.
    let result = archive
        .unpack(&scratch)
        .map_err(|e| format!("Couldn't unpack the voice (is the disk full?): {e}"))
        .and_then(|()| {
            let inner = scratch.join(name);
            let from = if inner.is_dir() {
                inner
            } else {
                scratch.clone()
            };
            if !from.join("tokens.txt").is_file() {
                return Err("The download isn't a voice Mnemo knows. Try again.".to_string());
            }
            let dest = dir.join(name);
            let _ = fs::remove_dir_all(&dest);
            fs::rename(&from, &dest).map_err(|e| format!("Couldn't save the voice: {e}"))
        });
    let _ = fs::remove_dir_all(&scratch);
    result
}

/// Removes a voice's files. The detector stays: other voices use it.
pub fn remove(voice: SpeechVoice, dir: &Path) -> Result<(), String> {
    let Some(folder) = voice.folder(dir) else {
        return Ok(());
    };
    if let Some(a) = voice.archive() {
        let _ = fs::remove_file(dir.join(format!("{a}.tar.part")));
        let _ = fs::remove_file(dir.join(format!("{a}.tar.bz2")));
    }
    match fs::remove_dir_all(&folder) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Couldn't remove {}: {e}", folder.display())),
    }
}

/// Sound to play: mono samples at `rate` Hz.
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub samples: Vec<f32>,
    pub rate: u32,
}

impl Audio {
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.rate.max(1) as f32
    }
}

/// A loaded voice. Loading takes about a second, so it is done once per conversation.
pub struct Speaker {
    engine: Engine,
}

enum Engine {
    #[cfg(feature = "speech")]
    Sherpa {
        tts: sherpa_onnx::OfflineTts,
        speaker: i32,
    },
    Mac,
}

impl Speaker {
    /// Loads `voice` from `dir`. Slow: call it off the UI thread.
    pub fn load(voice: SpeechVoice, dir: &Path) -> Result<Speaker, String> {
        let engine = match voice.kind() {
            Kind::Mac => {
                if !cfg!(target_os = "macos") {
                    return Err("The Mac's own voice works only on a Mac.".into());
                }
                Engine::Mac
            }
            #[cfg(feature = "speech")]
            kind => load_sherpa(voice, kind, dir)?,
            #[cfg(not(feature = "speech"))]
            _ => {
                let _ = dir;
                return Err("This build of Mnemo was made without voices.".into());
            }
        };
        Ok(Speaker { engine })
    }

    /// Says `text` into sound. Takes a fraction of the sound's own length with Piper on a
    /// recent computer; call it off the UI thread.
    pub fn say(&self, text: &str) -> Result<Audio, String> {
        match &self.engine {
            #[cfg(feature = "speech")]
            Engine::Sherpa { tts, speaker } => {
                let config = sherpa_onnx::GenerationConfig {
                    sid: *speaker,
                    speed: 1.0,
                    ..Default::default()
                };
                let audio = tts
                    .generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>)
                    .ok_or("The voice couldn't say that.")?;
                Ok(Audio {
                    samples: audio.samples().to_vec(),
                    rate: audio.sample_rate().max(1) as u32,
                })
            }
            Engine::Mac => mac_say(text),
        }
    }
}

#[cfg(feature = "speech")]
fn load_sherpa(voice: SpeechVoice, kind: Kind, dir: &Path) -> Result<Engine, String> {
    use sherpa_onnx::{
        OfflineTts, OfflineTtsConfig, OfflineTtsKokoroModelConfig, OfflineTtsVitsModelConfig,
    };
    let folder = voice
        .folder(dir)
        .filter(|f| f.join("tokens.txt").is_file())
        .ok_or("The voice isn't set up yet.")?;
    let path = |name: &str| Some(folder.join(name).to_string_lossy().into_owned());
    let mut config = OfflineTtsConfig::default();
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
    config.model.num_threads = threads as i32;
    config.max_num_sentences = 1;
    let speaker = match kind {
        Kind::Piper { onnx } => {
            config.model.vits = OfflineTtsVitsModelConfig {
                model: path(onnx),
                tokens: path("tokens.txt"),
                data_dir: path("espeak-ng-data"),
                ..Default::default()
            };
            0
        }
        Kind::Kokoro { speaker } => {
            config.model.kokoro = OfflineTtsKokoroModelConfig {
                model: path("model.int8.onnx"),
                voices: path("voices.bin"),
                tokens: path("tokens.txt"),
                data_dir: path("espeak-ng-data"),
                length_scale: 1.0,
                ..Default::default()
            };
            speaker
        }
        Kind::Mac => unreachable!("handled by the caller"),
    };
    let tts = OfflineTts::create(&config)
        .ok_or("Couldn't load the voice. Remove it and set it up again.")?;
    Ok(Engine::Sherpa { tts, speaker })
}

/// The Mac's own voice: `say` writes the sentence to a WAV file, which is read back so it
/// plays (and can be interrupted) like the others.
fn mac_say(text: &str) -> Result<Audio, String> {
    let dir = std::env::temp_dir().join(format!("mnemo-say-{}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let input = dir.join(format!("{n}.txt"));
    let output = dir.join(format!("{n}.wav"));
    fs::write(&input, text).map_err(|e| e.to_string())?;
    let status = std::process::Command::new("say")
        .arg("-f")
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .arg("--file-format=WAVE")
        .arg("--data-format=LEI16@22050")
        .status();
    let _ = fs::remove_file(&input);
    let result = match status {
        Ok(s) if s.success() => fs::read(&output)
            .map_err(|e| e.to_string())
            .and_then(|bytes| read_wav(&bytes)),
        Ok(s) => Err(format!("The Mac's voice stopped ({s}).")),
        Err(e) => Err(format!("Couldn't start the Mac's voice: {e}")),
    };
    let _ = fs::remove_file(&output);
    result
}

/// A WAV file's sound as mono samples: 16-bit or 32-bit float PCM, any channel count.
pub fn read_wav(bytes: &[u8]) -> Result<Audio, String> {
    let bad = || "The voice's sound file couldn't be read.".to_string();
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad());
    }
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32_at =
        |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let mut at = 12;
    let mut format = None;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32_at(at + 4) as usize;
        let body = at + 8;
        let end = (body + len).min(bytes.len());
        if id == b"fmt " && len >= 16 && body + 16 <= bytes.len() {
            // (encoding, channels, rate, bits)
            format = Some((
                u16_at(body),
                u16_at(body + 2),
                u32_at(body + 4),
                u16_at(body + 14),
            ));
        } else if id == b"data" {
            let (encoding, channels, rate, bits) = format.ok_or_else(bad)?;
            let channels = channels.max(1) as usize;
            let data = &bytes[body..end];
            let frames: Vec<f32> = match (encoding, bits) {
                (1, 16) => data
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0)
                    .collect(),
                (3, 32) => data
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect(),
                _ => return Err(bad()),
            };
            let samples = frames
                .chunks_exact(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32)
                .collect();
            return Ok(Audio { samples, rate });
        }
        at = body + len + (len & 1);
    }
    Err(bad())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mnemo-speech-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_voice_has_what_it_needs() {
        let mut archives = Vec::new();
        for v in SpeechVoice::ALL {
            assert!(!v.name().is_empty());
            match v.archive() {
                Some(a) => {
                    archives.push(a);
                    assert_eq!(v.sha1().unwrap().len(), 40);
                    assert!(v.mib() > 0);
                    if let Kind::Piper { onnx } = v.kind() {
                        assert!(a.ends_with(onnx.trim_end_matches(".onnx")), "{a}");
                    }
                }
                None => assert_eq!(v.kind(), Kind::Mac),
            }
        }
        archives.sort();
        archives.dedup();
        assert_eq!(archives.len(), SpeechVoice::ALL.len() - 1);
        assert_eq!(
            SpeechVoice::for_language("pt"),
            Some(SpeechVoice::PiperPortuguese)
        );
        assert_eq!(
            SpeechVoice::for_language("en"),
            Some(SpeechVoice::PiperEnglish)
        );
        assert_eq!(SpeechVoice::for_language("ja"), None);
        assert_eq!(
            SpeechVoice::PiperEnglish.to_string(),
            "English · Lessac · 64 MB · quick and natural"
        );
    }

    /// A `.tar.bz2` holding `name/` with the given files.
    fn archive(name: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let bz = bzip2::write::BzEncoder::new(&mut out, bzip2::Compression::fast());
            let mut tar = tar::Builder::new(bz);
            for (path, body) in files {
                let mut header = tar::Header::new_gnu();
                header.set_size(body.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                tar.append_data(&mut header, format!("{name}/{path}"), *body)
                    .unwrap();
            }
            tar.into_inner().unwrap().finish().unwrap();
        }
        out
    }

    #[test]
    fn a_voice_archive_unpacks_into_its_folder() {
        let dir = scratch("unpack");
        let name = "vits-piper-en_US-lessac-medium";
        let packed = dir.join(format!("{name}.tar.bz2"));
        fs::File::create(&packed)
            .unwrap()
            .write_all(&archive(
                name,
                &[("tokens.txt", b"a 1"), ("espeak-ng-data/en_dict", b"x")],
            ))
            .unwrap();
        unpack(&packed, &dir, name).unwrap();
        assert_eq!(fs::read(dir.join(name).join("tokens.txt")).unwrap(), b"a 1");
        assert!(dir.join(name).join("espeak-ng-data/en_dict").is_file());
        assert!(!dir.join(format!(".unpack-{name}")).exists());
        // Not yet installed without the detector.
        assert!(!SpeechVoice::PiperEnglish.installed(&dir));
        fs::write(dir.join(VAD_FILE), b"vad").unwrap();
        assert!(SpeechVoice::PiperEnglish.installed(&dir));
        assert!(SpeechVoice::Mac.installed(&dir));
        assert!(!SpeechVoice::PiperGerman.installed(&dir));
        remove(SpeechVoice::PiperEnglish, &dir).unwrap();
        assert!(!SpeechVoice::PiperEnglish.installed(&dir));
        remove(SpeechVoice::PiperEnglish, &dir).unwrap();
        assert!(dir.join(VAD_FILE).is_file(), "the detector stays");
    }

    #[test]
    fn an_archive_without_a_voice_is_refused() {
        let dir = scratch("notvoice");
        let packed = dir.join("x.tar.bz2");
        fs::write(&packed, archive("x", &[("readme.txt", b"hi")])).unwrap();
        let err = unpack(&packed, &dir, "x").unwrap_err();
        assert!(err.contains("isn't a voice"), "{err}");
        assert!(!dir.join("x").exists());
        fs::write(&packed, b"not bzip2 at all").unwrap();
        assert!(unpack(&packed, &dir, "x").is_err());
    }

    #[test]
    fn wav_files_read_as_mono() {
        fn wav(encoding: u16, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
            let mut b = Vec::new();
            b.extend(b"RIFF");
            b.extend(((36 + data.len()) as u32).to_le_bytes());
            b.extend(b"WAVEfmt ");
            b.extend(16u32.to_le_bytes());
            b.extend(encoding.to_le_bytes());
            b.extend(channels.to_le_bytes());
            b.extend(22_050u32.to_le_bytes());
            b.extend((22_050u32 * channels as u32 * bits as u32 / 8).to_le_bytes());
            b.extend((channels * bits / 8).to_le_bytes());
            b.extend(bits.to_le_bytes());
            // A chunk to skip, as `say` writes some.
            b.extend(b"FLLR");
            b.extend(3u32.to_le_bytes());
            b.extend([0, 0, 0, 0]);
            b.extend(b"data");
            b.extend((data.len() as u32).to_le_bytes());
            b.extend(data);
            b
        }
        let pcm: Vec<u8> = [16_384i16, -16_384]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let a = read_wav(&wav(1, 1, 16, &pcm)).unwrap();
        assert_eq!(a.rate, 22_050);
        assert_eq!(a.samples, vec![0.5, -0.5]);
        let a = read_wav(&wav(1, 2, 16, &pcm)).unwrap();
        assert_eq!(a.samples, vec![0.0]);
        let float: Vec<u8> = [0.25f32].iter().flat_map(|s| s.to_le_bytes()).collect();
        assert_eq!(
            read_wav(&wav(3, 1, 32, &float)).unwrap().samples,
            vec![0.25]
        );
        assert!(read_wav(b"nonsense").is_err());
        assert!(read_wav(&wav(1, 1, 8, &[1, 2])).is_err());
    }

    #[test]
    fn the_macs_voice_is_refused_elsewhere() {
        if !cfg!(target_os = "macos") {
            assert!(Speaker::load(SpeechVoice::Mac, Path::new("/nowhere")).is_err());
        }
        assert!(Speaker::load(SpeechVoice::PiperEnglish, Path::new("/nowhere")).is_err());
    }

    /// With a real voice unpacked in `MNEMO_TEST_VOICES` (not in the repository: see the
    /// `headless-app-verification` skill), a sentence becomes a few seconds of sound,
    /// faster than it takes to say.
    #[cfg(feature = "speech")]
    #[test]
    fn a_real_voice_speaks() {
        let Ok(dir) = std::env::var("MNEMO_TEST_VOICES") else {
            return;
        };
        let speaker = Speaker::load(SpeechVoice::PiperEnglish, Path::new(&dir)).unwrap();
        let t = std::time::Instant::now();
        let audio = speaker
            .say("The camshaft turns once for every two turns of the crank.")
            .unwrap();
        let took = t.elapsed().as_secs_f32();
        assert_eq!(audio.rate, 22_050);
        assert!((2.0..6.0).contains(&audio.seconds()), "{}", audio.seconds());
        assert!(crate::peak(&audio.samples) > 0.1);
        assert!(took < audio.seconds(), "{took} s for {} s", audio.seconds());
    }
}
