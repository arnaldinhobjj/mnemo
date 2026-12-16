//! How Mnemo looks and moves for this learner (to-do item 49): a larger text size, and
//! reduced motion, which by default follows the Mac's own Reduce motion setting. With less
//! motion, chat animations wait for Play and the memory palace cuts between stops instead
//! of gliding. Kept in `~/Mnemo/Learner/display.json`.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE: &str = "display.json";

/// How big everything is drawn: text, and the controls with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextSize {
    #[default]
    Usual,
    Large,
    Larger,
}

impl TextSize {
    pub const ALL: [TextSize; 3] = [TextSize::Usual, TextSize::Large, TextSize::Larger];

    pub fn name(self) -> &'static str {
        match self {
            TextSize::Usual => "Usual",
            TextSize::Large => "Large",
            TextSize::Larger => "Larger",
        }
    }

    /// The window's scale factor.
    pub fn scale(self) -> f32 {
        match self {
            TextSize::Usual => 1.0,
            TextSize::Large => 1.15,
            TextSize::Larger => 1.3,
        }
    }

    /// One step bigger (⌘+) or smaller (⌘−), stopping at the ends.
    pub fn step(self, bigger: bool) -> TextSize {
        let i = TextSize::ALL.iter().position(|t| *t == self).unwrap_or(0);
        let j = if bigger {
            (i + 1).min(TextSize::ALL.len() - 1)
        } else {
            i.saturating_sub(1)
        };
        TextSize::ALL[j]
    }
}

/// Whether things move on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Motion {
    /// The Mac's Reduce motion setting decides.
    #[default]
    FollowMac,
    Reduce,
    Full,
}

impl Motion {
    pub const ALL: [Motion; 3] = [Motion::FollowMac, Motion::Reduce, Motion::Full];

    pub fn name(self) -> &'static str {
        match self {
            Motion::FollowMac => "Like the Mac",
            Motion::Reduce => "Less",
            Motion::Full => "Full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Display {
    #[serde(default)]
    pub text: TextSize,
    #[serde(default)]
    pub motion: Motion,
}

impl Display {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    pub fn load(dir: &Path) -> Display {
        std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        std::fs::write(Self::path(dir), json)
    }

    /// Less motion, given whether the Mac asks for it.
    pub fn reduce_motion(&self, mac_reduces: bool) -> bool {
        match self.motion {
            Motion::FollowMac => mac_reduces,
            Motion::Reduce => true,
            Motion::Full => false,
        }
    }
}

/// Reads the Mac's Reduce motion setting (System Settings, Accessibility, Display): the
/// output of `defaults read com.apple.universalaccess reduceMotion`.
pub fn mac_setting(output: &str) -> bool {
    output.trim() == "1"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_steps_stop_at_the_ends() {
        assert_eq!(TextSize::Usual.step(true), TextSize::Large);
        assert_eq!(TextSize::Larger.step(true), TextSize::Larger);
        assert_eq!(TextSize::Usual.step(false), TextSize::Usual);
        assert!(TextSize::Larger.scale() > TextSize::Large.scale());
    }

    #[test]
    fn motion_follows_the_mac_unless_chosen() {
        let d = Display::default();
        assert!(d.reduce_motion(true));
        assert!(!d.reduce_motion(false));
        let full = Display {
            motion: Motion::Full,
            ..d
        };
        assert!(!full.reduce_motion(true));
        assert!(mac_setting("1\n"));
        assert!(!mac_setting("0"));
        assert!(!mac_setting(""));
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("mnemo-display-{}", std::process::id()));
        let d = Display {
            text: TextSize::Larger,
            motion: Motion::Reduce,
        };
        d.save(&dir).unwrap();
        assert_eq!(Display::load(&dir), d);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Display::load(&dir), Display::default());
    }
}
