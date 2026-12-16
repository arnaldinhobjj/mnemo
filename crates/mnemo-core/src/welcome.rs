//! First-run setup (to-do item 45): on a first start (no projects, no chats), Mnemo asks
//! what the learner wants to learn and why, and how many days a week they mean to study,
//! then opens a project for it and starts a short first lesson, so the first success comes
//! within minutes. Kept in `~/Mnemo/Learner/first-run.json` once done or skipped.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE: &str = "first-run.json";

/// Reasons offered as chips; the learner can also skip it.
pub const WHYS: [&str; 5] = [
    "For an exam",
    "For work",
    "For a trip",
    "For a hobby",
    "Out of curiosity",
];

/// Longest subject kept.
const MAX_SUBJECT: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FirstRun {
    /// What the learner said they want to learn; empty when they skipped.
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub at: u64,
}

impl FirstRun {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Whether setup was done or skipped before.
    pub fn done(dir: &Path) -> bool {
        Self::path(dir).is_file()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        std::fs::write(Self::path(dir), json)
    }
}

/// The subject as typed, tidied, or why it can't be used.
pub fn check_subject(s: &str) -> Result<String, &'static str> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() < 2 {
        return Err("Say what you'd like to learn, in a few words.");
    }
    Ok(s.chars().take(MAX_SUBJECT).collect())
}

/// The first message: a short lesson on one core idea, ending with an easy check.
pub fn lesson_request(subject: &str, why: &str) -> String {
    let why = if why.is_empty() {
        String::new()
    } else {
        format!(" ({})", why.to_lowercase())
    };
    format!(
        "I'm new to Mnemo and I want to learn {subject}{why}. Give me a short first lesson, \
about five minutes, on one core idea to start with, and end with one quick check I can get \
right."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subjects_are_tidied_and_checked() {
        assert_eq!(
            check_subject("  how   car engines work "),
            Ok("how car engines work".to_string())
        );
        assert!(check_subject(" a ").is_err());
        assert_eq!(check_subject(&"x".repeat(200)).unwrap().len(), MAX_SUBJECT);
    }

    #[test]
    fn the_first_lesson_is_short_and_ends_with_a_check() {
        let r = lesson_request("Spanish", "For a trip");
        assert!(r.contains("learn Spanish (for a trip)"));
        assert!(r.contains("five minutes") && r.contains("quick check"));
        assert!(!lesson_request("Spanish", "").contains('('));
    }

    #[test]
    fn done_once_saved() {
        let dir = std::env::temp_dir().join(format!("mnemo-first-{}", std::process::id()));
        assert!(!FirstRun::done(&dir));
        FirstRun::default().save(&dir).unwrap();
        assert!(FirstRun::done(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
