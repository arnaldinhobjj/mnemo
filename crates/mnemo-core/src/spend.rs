//! What Claude costs each month, and the learner's monthly limit for it.
//!
//! Each reply's cost (from its token counts at list prices; a local AI costs nothing) is
//! added to the month it was made in. With a limit set, a new request is not sent once
//! the month has reached it, and the learner is warned as it gets close. Videos keep
//! their own limit ([`crate::video::VideoSettings`]), since their price is known before
//! they start. Kept in `spending.json` in the settings folder.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE: &str = "spending.json";

/// The limits offered, in US dollars a month; `None` is no limit.
pub const CAPS: [Option<u32>; 6] = [None, Some(5), Some(10), Some(20), Some(50), Some(100)];

/// From this share of the limit on, the learner is told how much is left.
pub const WARN_AT: f64 = 0.8;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Spending {
    /// Month (`YYYY-MM`, UTC) → US dollars spent on Claude that month.
    #[serde(default)]
    pub spent: BTreeMap<String, f64>,
    /// The most to spend on Claude in one month; `None` means no limit.
    #[serde(default)]
    pub monthly_cap: Option<f64>,
}

/// Where the month stands against the limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Standing {
    /// No limit, or well under it.
    Fine,
    /// Past [`WARN_AT`] of the limit: (spent, cap).
    Close(f64, f64),
    /// At or past the limit: (spent, cap). New requests wait for next month.
    Reached(f64, f64),
}

impl Spending {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Loads the record in `dir`; a missing or unreadable file gives an empty one.
    pub fn load(dir: &Path) -> Spending {
        std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(format!(".{FILE}.tmp"));
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, Self::path(dir))
    }

    /// Adds `dollars` to `month`.
    pub fn add(&mut self, month: &str, dollars: f64) {
        if dollars > 0.0 {
            *self.spent.entry(month.to_string()).or_insert(0.0) += dollars;
        }
    }

    pub fn spent_in(&self, month: &str) -> f64 {
        self.spent.get(month).copied().unwrap_or(0.0)
    }

    /// Where `month` stands against the limit.
    pub fn standing(&self, month: &str) -> Standing {
        let Some(cap) = self.monthly_cap else {
            return Standing::Fine;
        };
        let spent = self.spent_in(month);
        if spent >= cap - 1e-9 {
            Standing::Reached(spent, cap)
        } else if spent >= cap * WARN_AT {
            Standing::Close(spent, cap)
        } else {
            Standing::Fine
        }
    }

    /// What to tell the learner, if anything: close to the limit, or at it.
    pub fn note(&self, month: &str) -> Option<String> {
        match self.standing(month) {
            Standing::Fine => None,
            Standing::Close(spent, cap) => Some(format!(
                "${spent:.2} of your ${cap:.0} monthly Claude limit used. A long lesson or a \
research run could pass it."
            )),
            Standing::Reached(spent, cap) => Some(format!(
                "This month's Claude spending (${spent:.2}) has reached your ${cap:.0} limit, \
so nothing more is sent to Claude until next month. Raise the limit under API key, or use \
a local AI, which costs nothing."
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_warns_then_stops() {
        let mut s = Spending::default();
        s.add("2026-12", 7.0);
        s.add("2026-12", 0.0);
        assert_eq!(s.standing("2026-12"), Standing::Fine, "no limit by default");
        assert_eq!(s.note("2026-12"), None);
        s.monthly_cap = Some(10.0);
        assert_eq!(s.standing("2026-12"), Standing::Fine);
        s.add("2026-12", 1.5);
        assert_eq!(s.standing("2026-12"), Standing::Close(8.5, 10.0));
        assert!(s.note("2026-12").unwrap().starts_with("$8.50 of your $10"));
        s.add("2026-12", 1.5);
        assert!(matches!(s.standing("2026-12"), Standing::Reached(..)));
        assert!(s.note("2026-12").unwrap().contains("until next month"));
        assert_eq!(
            s.standing("2027-01"),
            Standing::Fine,
            "a new month starts again"
        );
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("mnemo-spend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Spending::load(&dir), Spending::default());
        let mut s = Spending {
            monthly_cap: Some(20.0),
            ..Spending::default()
        };
        s.add("2026-12", 0.25);
        s.save(&dir).unwrap();
        assert_eq!(Spending::load(&dir), s);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
