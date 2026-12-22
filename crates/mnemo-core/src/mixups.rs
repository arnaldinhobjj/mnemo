//! Old mix-ups: the wrong belief a learner held about an idea, kept so Mnemo can notice if
//! it comes back. Putting a mistake right does not erase it: after a week some corrected
//! errors return as the very same error, most often the ones the learner was sure of, and
//! what brings them back is forgetting the correction
//! (`docs/research/how-the-brain-keeps-what-it-learns.md`).
//!
//! One wrong pick is weak evidence of a belief, so a mix-up counts as *held* only when the
//! learner said they were sure, or picked it on two separate occasions. No study found shows
//! that remembering which mistake it was teaches more than asking again on a schedule; the
//! schedule stays what it was, and this only makes the later checks and words more exact.
//! It is a private note, said neutrally, and never changes an idea's status.

use serde::{Deserialize, Serialize};

use crate::checks::LAPSE_GAP;
use crate::mastery::{ago, Concept, Concepts, LATER};

/// Most mix-ups kept per idea.
pub const KEEP: usize = 6;
/// Most mix-ups of one idea told to Claude, and most ideas they are told for.
const TOLD: usize = 3;
const TOLD_IDEAS: usize = 4;

/// A wrong option the learner picked on an idea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mixup {
    /// The check it was picked on (a card's own question, not another version of it).
    pub question: String,
    /// The option picked, and what it shows.
    pub picked: String,
    #[serde(default)]
    pub why: String,
    pub first: u64,
    pub last: u64,
    /// Separate occasions it was picked on ([`LAPSE_GAP`] apart).
    pub times: u32,
    /// They said they were sure of it at least once.
    #[serde(default)]
    pub sure: bool,
    /// When the same check was next answered right, unaided, a day or more later; 0 while
    /// it has not been. Picking it again clears it.
    #[serde(default)]
    pub fixed: u64,
}

impl Mixup {
    /// Whether it is likely a belief and not a slip.
    pub fn held(&self) -> bool {
        self.sure || self.times >= 2
    }

    /// "“100”: That would open each valve twice per cycle."
    pub fn words(&self) -> String {
        if self.why.is_empty() {
            format!("“{}”", self.picked)
        } else {
            format!("“{}”: {}", self.picked, self.why)
        }
    }

    /// Where it stands, for the You tab.
    pub fn state(&self, now: u64) -> String {
        if self.fixed > 0 {
            format!("put right {}", ago(self.fixed, now))
        } else if self.times > 1 {
            format!("came up {} times, last {}", self.times, ago(self.last, now))
        } else {
            format!("came up {}", ago(self.last, now))
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl Concept {
    /// The mix-ups likely to be beliefs, the ones not put right yet first, then the latest.
    pub fn held_mixups(&self) -> Vec<&Mixup> {
        let mut held: Vec<&Mixup> = self.mixups.iter().filter(|m| m.held()).collect();
        held.sort_by_key(|m| (m.fixed > 0, std::cmp::Reverse(m.last)));
        held
    }
}

impl Concepts {
    /// Notes that the learner picked a wrong option on idea `name`. When they had picked the
    /// same one on an earlier occasion, returns it as it was before: the mix-up came back.
    pub fn mixed_up(
        &mut self,
        name: &str,
        question: &str,
        (picked, why): (&str, &str),
        sure: bool,
        now: u64,
    ) -> Option<Mixup> {
        let c = self.get_mut(name)?;
        let found = c.mixups.iter_mut().find(|m| {
            same(&m.picked, picked) && same(&m.question, question)
                || (!why.is_empty() && same(&m.why, why))
        });
        let Some(m) = found else {
            c.mixups.push(Mixup {
                question: question.to_string(),
                picked: picked.to_string(),
                why: why.to_string(),
                first: now,
                last: now,
                times: 1,
                sure,
                fixed: 0,
            });
            if c.mixups.len() > KEEP {
                // The least telling goes first: a single slip, then the oldest.
                let drop = (0..c.mixups.len() - 1)
                    .min_by_key(|&i| (c.mixups[i].held(), c.mixups[i].last))
                    .unwrap_or(0);
                c.mixups.remove(drop);
            }
            return None;
        };
        let before = m.clone();
        let again = now.saturating_sub(m.last) >= LAPSE_GAP;
        if again {
            m.times += 1;
        }
        m.last = now;
        m.sure |= sure;
        m.fixed = 0;
        again.then_some(before)
    }

    /// Notes that the check `question` on idea `name` was answered right without help.
    /// Mix-ups made on it a day or more ago count as put right; returns the latest of those
    /// that was held and not put right before, to set beside the right answer. Nothing is put
    /// right while the idea was in sight within the day (a lesson, or a memory card's answer):
    /// that right answer isn't from memory.
    pub fn put_right(&mut self, name: &str, question: &str, now: u64) -> Option<Mixup> {
        let c = self.get_mut(name)?;
        if c.out_of_sight(now) < LATER {
            return None;
        }
        let mut held: Option<Mixup> = None;
        for m in &mut c.mixups {
            if m.fixed > 0 || !same(&m.question, question) || now.saturating_sub(m.last) < LATER {
                continue;
            }
            m.fixed = now;
            if m.held() && held.as_ref().is_none_or(|h| h.last < m.last) {
                held = Some(m.clone());
            }
        }
        held
    }

    /// What Claude is told about old mix-ups: those held on the ideas in play (the one
    /// being taught, `current`, and any named in the learner's `message`). Empty when none.
    pub fn mixups_context(&self, current: Option<&str>, message: &str, now: u64) -> String {
        let said = message.to_lowercase();
        let lines: Vec<String> = self
            .concepts
            .values()
            .filter(|c| {
                current.is_some_and(|n| same(n, &c.name)) || said.contains(&c.name.to_lowercase())
            })
            .filter(|c| !c.held_mixups().is_empty())
            .take(TOLD_IDEAS)
            .map(|c| {
                let list: Vec<String> = c
                    .held_mixups()
                    .into_iter()
                    .take(TOLD)
                    .map(|m| format!("{} ({})", m.words(), m.state(now)))
                    .collect();
                format!("- {}: {}", c.name, list.join(" / "))
            })
            .collect();
        if lines.is_empty() {
            return String::new();
        }
        format!(
            "Mix-ups this learner has held on these ideas (see \"Old mix-ups\"):\n{}",
            lines.join("\n")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = crate::palace::DAY;
    const T0: u64 = 1_000_000;
    const Q: &str = "How many cam turns?";
    const PICK: (&str, &str) = ("100", "That opens each valve twice.");

    fn known() -> Concepts {
        let mut cs = Concepts::default();
        cs.record("Half speed", None, None, T0);
        cs
    }

    fn held(cs: &Concepts) -> usize {
        cs.get("Half speed").unwrap().held_mixups().len()
    }

    #[test]
    fn one_unsure_pick_is_a_slip_not_a_belief() {
        let mut cs = known();
        assert!(cs.mixed_up("half speed", Q, PICK, false, T0).is_none());
        // Again in the same review: still one occasion.
        assert!(cs.mixed_up("Half speed", Q, PICK, false, T0 + 60).is_none());
        assert_eq!(held(&cs), 0);
        assert!(cs.mixups_context(Some("Half speed"), "", T0).is_empty());
        // Another day: it came back, so it is held.
        let back = cs.mixed_up("Half speed", Q, PICK, false, T0 + 2 * DAY);
        assert_eq!(back.map(|m| m.last), Some(T0 + 60));
        assert_eq!(held(&cs), 1);
        assert!(cs.mixed_up("Unknown", Q, PICK, true, T0).is_none());
    }

    #[test]
    fn a_sure_miss_is_held_and_put_right_only_on_a_later_day() {
        let mut cs = known();
        cs.mixed_up("Half speed", Q, PICK, true, T0);
        assert_eq!(held(&cs), 1);
        assert!(cs.put_right("Half speed", Q, T0 + 60).is_none(), "too soon");
        assert!(
            cs.put_right("Half speed", "Another check", T0 + DAY)
                .is_none(),
            "another question says nothing about it"
        );
        let mut told = cs.clone();
        told.explained("Half speed", T0 + DAY - 9);
        assert!(
            told.put_right("Half speed", Q, T0 + DAY).is_none(),
            "a card showed the answer seconds before"
        );
        let m = cs.put_right("Half speed", Q, T0 + DAY).unwrap();
        assert_eq!(m.words(), "“100”: That opens each valve twice.");
        assert!(
            cs.put_right("Half speed", Q, T0 + 2 * DAY).is_none(),
            "said once"
        );
        let told = cs.mixups_context(None, "Refresher · Half speed", T0 + DAY);
        assert!(
            told.contains("“100”") && told.contains("put right just now"),
            "{told}"
        );
        // Picked again weeks later: back, and no longer put right.
        assert!(cs
            .mixed_up("Half speed", Q, PICK, false, T0 + 30 * DAY)
            .is_some_and(|m| m.fixed > 0));
        assert_eq!(cs.get("Half speed").unwrap().mixups[0].fixed, 0);
    }

    #[test]
    fn the_same_belief_on_another_question_is_one_mixup() {
        let mut cs = known();
        cs.mixed_up("Half speed", Q, PICK, false, T0);
        let back = cs.mixed_up("Half speed", "Fresh case", ("60", PICK.1), false, T0 + DAY);
        assert!(back.is_some());
        assert_eq!(cs.get("Half speed").unwrap().mixups.len(), 1);
    }

    #[test]
    fn keeps_a_few_dropping_slips_before_beliefs() {
        let mut cs = known();
        cs.mixed_up("Half speed", Q, ("sure", ""), true, T0);
        for i in 0..KEEP as u64 {
            cs.mixed_up(
                "Half speed",
                Q,
                (&format!("slip {i}"), ""),
                false,
                T0 + 1 + i,
            );
        }
        let kept = &cs.get("Half speed").unwrap().mixups;
        assert_eq!(kept.len(), KEEP);
        assert_eq!(kept[0].picked, "sure");
        assert_eq!(kept[1].picked, "slip 1");
        let json = serde_json::to_string(&cs).unwrap();
        assert_eq!(serde_json::from_str::<Concepts>(&json).unwrap(), cs);
    }
}
