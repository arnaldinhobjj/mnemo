//! The FSRS scheduler (Free Spaced Repetition Scheduler, version 5 with its published
//! default weights), offered beside the fixed review gaps.
//!
//! Every card keeps an FSRS memory state (how stable the memory is and how hard the card
//! is) whichever schedule is on, and every review adds FSRS's prediction to a [`Tally`]
//! before the answer is known. That is the measure the research asks for before FSRS could
//! become the default: the evidence that per-learner models beat fixed spacing is weak, so
//! Mnemo shows how well FSRS predicted this learner's own answers and keeps fixed gaps as
//! the default.

use serde::{Deserialize, Serialize};

use crate::palace::DAY;

/// FSRS-5's default weights.
const W: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925,
    1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898, 0.51655, 0.6621,
];
const DECAY: f64 = -0.5;
/// Chosen so that recall is 90% when the time passed equals the stability.
const FACTOR: f64 = 19.0 / 81.0;
/// The longest wait FSRS may set, in days.
const MAX_DAYS: f64 = 36_500.0;

/// The retention targets the learner can pick.
pub const RETENTIONS: [f64; 4] = [0.80, 0.85, 0.90, 0.95];

/// How reviews are spaced.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Schedule {
    /// The fixed ladder of gaps (1, 3, 7, 14, 30, 60, 120 days).
    #[default]
    Fixed,
    /// FSRS, aiming to keep `retention` of the cards remembered when they come due.
    Fsrs { retention: f64 },
}

impl Schedule {
    pub fn is_fsrs(self) -> bool {
        matches!(self, Schedule::Fsrs { .. })
    }

    /// The retention FSRS aims for (90% when it is off, for its predictions).
    pub fn retention(self) -> f64 {
        match self {
            Schedule::Fixed => 0.9,
            Schedule::Fsrs { retention } => retention.clamp(0.7, 0.97),
        }
    }
}

/// How an answer went, in FSRS's grades.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
}

/// A card's memory as FSRS models it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    /// Days until recall falls to 90%.
    pub stability: f64,
    /// 1 (easy) to 10 (hard).
    pub difficulty: f64,
}

/// The chance of recalling a memory of `stability` days after `days`.
pub fn retrievability(days: f64, stability: f64) -> f64 {
    (1.0 + FACTOR * days.max(0.0) / stability.max(0.01)).powf(DECAY)
}

fn init_difficulty(g: f64) -> f64 {
    W[4] - (W[5] * (g - 1.0)).exp() + 1.0
}

/// The memory after an answer graded `rating`, given the memory before it (`None` for a
/// first answer) and the days since the last answer.
pub fn next(memory: Option<Memory>, rating: Rating, days: f64) -> Memory {
    let g = rating as u8 as f64;
    let Some(m) = memory else {
        return Memory {
            stability: W[rating as usize - 1],
            difficulty: init_difficulty(g).clamp(1.0, 10.0),
        };
    };
    let d = {
        let delta = -W[6] * (g - 3.0);
        let damped = m.difficulty + delta * (10.0 - m.difficulty) / 9.0;
        (W[7] * init_difficulty(4.0) + (1.0 - W[7]) * damped).clamp(1.0, 10.0)
    };
    let s = m.stability.max(0.01);
    let stability = if days < 1.0 {
        // Asked again the same day.
        s * (W[17] * (g - 3.0 + W[18])).exp()
    } else {
        let r = retrievability(days, s);
        match rating {
            Rating::Again => (W[11]
                * m.difficulty.powf(-W[12])
                * ((s + 1.0).powf(W[13]) - 1.0)
                * (W[14] * (1.0 - r)).exp())
            .min(s),
            Rating::Hard | Rating::Good => {
                let hard = if rating == Rating::Hard { W[15] } else { 1.0 };
                s * (W[8].exp()
                    * (11.0 - m.difficulty)
                    * s.powf(-W[9])
                    * ((W[10] * (1.0 - r)).exp() - 1.0)
                    * hard
                    + 1.0)
            }
        }
    };
    Memory {
        stability: stability.clamp(0.01, MAX_DAYS),
        difficulty: d,
    }
}

/// The wait, in seconds, that brings recall down to `retention` (at least a day).
pub fn wait(memory: Memory, retention: f64) -> u64 {
    let days = memory.stability / FACTOR * (retention.powf(1.0 / DECAY) - 1.0);
    (days.round().clamp(1.0, MAX_DAYS) as u64) * DAY
}

/// How well FSRS has predicted this learner's review answers: the sum of its predictions
/// made before each answer, against how many were right.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Tally {
    pub reviews: u32,
    pub predicted: f64,
    pub right: u32,
    /// The sum of squared errors (the Brier score times `reviews`).
    #[serde(default)]
    pub squared: f64,
}

impl Tally {
    /// Adds one review: FSRS's chance `p` that it would be recalled, and whether it was.
    pub fn add(&mut self, p: f64, right: bool) {
        self.reviews += 1;
        self.predicted += p;
        let hit = if right { 1.0 } else { 0.0 };
        if right {
            self.right += 1;
        }
        self.squared += (p - hit).powi(2);
    }

    /// Enough reviews to say anything.
    pub fn enough(&self) -> bool {
        self.reviews >= 20
    }

    /// The share of reviews FSRS expected right, and the share that were.
    pub fn rates(&self) -> (f64, f64) {
        let n = f64::from(self.reviews.max(1));
        (self.predicted / n, f64::from(self.right) / n)
    }

    /// One line for the You tab.
    pub fn summary(&self) -> String {
        if !self.enough() {
            return format!(
                "After 20 reviews Mnemo shows how well FSRS predicts your answers ({} so far).",
                self.reviews
            );
        }
        let (p, r) = self.rates();
        let brier = self.squared / f64::from(self.reviews);
        format!(
            "Over your {} reviews so far FSRS expected {:.0}% right and you got {:.0}% (error score {:.2}; 0.25 is a coin toss).",
            self.reviews,
            p * 100.0,
            r * 100.0,
            brier
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_answer_grows_the_memory_and_a_miss_shrinks_it() {
        let first = next(None, Rating::Good, 0.0);
        assert!((first.stability - W[2]).abs() < 1e-9);
        assert!(first.difficulty > 1.0 && first.difficulty < 10.0);
        let wait1 = wait(first, 0.9) / DAY;
        assert_eq!(wait1, 3, "at 90% the wait is about the stability");
        let second = next(Some(first), Rating::Good, wait1 as f64);
        assert!(second.stability > first.stability * 2.0, "{second:?}");
        let hard = next(Some(first), Rating::Hard, wait1 as f64);
        assert!(hard.stability < second.stability && hard.difficulty > second.difficulty);
        let missed = next(Some(second), Rating::Again, 10.0);
        assert!(missed.stability < second.stability);
        assert!(missed.difficulty > second.difficulty);
    }

    #[test]
    fn a_higher_retention_target_means_shorter_waits() {
        let m = Memory {
            stability: 20.0,
            difficulty: 5.0,
        };
        assert!(wait(m, 0.95) < wait(m, 0.9));
        assert!(wait(m, 0.9) < wait(m, 0.8));
        assert_eq!(wait(m, 0.9) / DAY, 20);
        assert!((retrievability(20.0, 20.0) - 0.9).abs() < 1e-9);
    }

    #[test]
    fn the_tally_compares_predictions_with_answers() {
        let mut t = Tally::default();
        for i in 0..20 {
            t.add(0.9, i % 5 != 0);
        }
        assert!(t.enough());
        let (p, r) = t.rates();
        assert!((p - 0.9).abs() < 1e-9 && (r - 0.8).abs() < 1e-9);
        assert!(t.summary().contains("expected 90% right and you got 80%"));
        assert_eq!(Schedule::default(), Schedule::Fixed);
        let json = serde_json::to_string(&Schedule::Fsrs { retention: 0.85 }).unwrap();
        assert_eq!(json, r#"{"fsrs":{"retention":0.85}}"#);
    }
}
