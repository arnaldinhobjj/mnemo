//! Quick checks come back later. Every quick check the learner answers in a lesson is kept
//! in a deck (`~/Mnemo/Learner/checks.json`) and asked again on the same review ladder as
//! the memory palace (1, 3, 7, 14… days while it keeps being right). A miss brings it back
//! an hour later, long enough that answering is remembering, not repeating. Reviews need
//! no AI: each card keeps its options, the right one and why.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::palace::{Grade, Recall};
use crate::quiz::Quiz;

const FILE: &str = "checks.json";

/// How long after a miss a check comes back (seconds).
pub const RETRY_AFTER: u64 = 60 * 60;

/// Most checks in one review.
pub const REVIEW_LIMIT: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub quiz: Quiz,
    /// The chat the check came from, to open its lesson.
    #[serde(default)]
    pub chat: Option<String>,
    /// The idea it checks, from the lesson's teaching note.
    #[serde(default)]
    pub concept: String,
    /// When it was first answered (seconds since the epoch).
    pub added: u64,
    #[serde(default)]
    pub recall: Recall,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deck {
    #[serde(default)]
    pub cards: Vec<Card>,
}

impl Deck {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Loads the deck in `dir`; a missing or unreadable file gives an empty one.
    pub fn load(dir: &Path) -> Deck {
        std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, Self::path(dir))
    }

    /// Keeps a check answered in a lesson, counting that answer as its first review. The
    /// same question asked again updates its card (keeping its history). Returns its index.
    pub fn add(
        &mut self,
        quiz: Quiz,
        chat: Option<String>,
        concept: &str,
        right: bool,
        now: u64,
    ) -> usize {
        let i = match self
            .cards
            .iter()
            .position(|c| c.quiz.question.eq_ignore_ascii_case(&quiz.question))
        {
            Some(i) => {
                let c = &mut self.cards[i];
                c.quiz = quiz;
                c.chat = chat.or(c.chat.take());
                if !concept.is_empty() {
                    c.concept = concept.to_string();
                }
                i
            }
            None => {
                self.cards.push(Card {
                    quiz,
                    chat,
                    concept: concept.to_string(),
                    added: now,
                    recall: Recall::default(),
                });
                self.cards.len() - 1
            }
        };
        self.record(i, right, now);
        i
    }

    /// Records a review answer: right moves it up the ladder, a miss brings it back in
    /// [`RETRY_AFTER`].
    pub fn record(&mut self, i: usize, right: bool, now: u64) {
        let Some(c) = self.cards.get_mut(i) else {
            return;
        };
        if right {
            c.recall.record(Grade::Remembered, now);
        } else {
            c.recall.record(Grade::Missed, now);
            c.recall.due = now + RETRY_AFTER;
        }
    }

    /// The due cards, most overdue first, at most `limit`.
    pub fn due(&self, now: u64, limit: usize) -> Vec<usize> {
        let mut due: Vec<usize> = (0..self.cards.len())
            .filter(|&i| self.cards[i].recall.is_due(now))
            .collect();
        due.sort_by_key(|&i| self.cards[i].recall.due);
        due.truncate(limit);
        due
    }

    pub fn due_count(&self, now: u64) -> usize {
        self.cards.iter().filter(|c| c.recall.is_due(now)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palace::DAY;
    use crate::quiz::Choice;

    fn quiz(q: &str) -> Quiz {
        Quiz {
            question: q.into(),
            options: vec![
                Choice {
                    text: "Yes".into(),
                    why: "Right.".into(),
                },
                Choice {
                    text: "No".into(),
                    why: "A mix-up.".into(),
                },
            ],
            answer: 0,
        }
    }

    #[test]
    fn checks_come_back_on_the_ladder() {
        let now = 1_000_000;
        let mut d = Deck::default();
        let a = d.add(quiz("A?"), Some("chat1".into()), "Idea A", true, now);
        let b = d.add(quiz("B?"), None, "Idea B", false, now);
        // Right: back in a day. Missed: back in an hour.
        assert_eq!(d.cards[a].recall.due, now + DAY);
        assert_eq!(d.cards[b].recall.due, now + RETRY_AFTER);
        assert!(d.due(now, 10).is_empty());
        assert_eq!(d.due(now + RETRY_AFTER, 10), [b]);
        assert_eq!(d.due_count(now + DAY), 2);
        assert_eq!(d.due(now + DAY, 10), [b, a], "most overdue first");
        assert_eq!(d.due(now + DAY, 1), [b]);
        // Right again: the next step (3 days).
        d.record(a, true, now + DAY);
        assert_eq!(d.cards[a].recall.due, now + DAY + 3 * DAY);
        // The same question again updates its card and keeps its history.
        let again = d.add(quiz("a?"), None, "", true, now + 2 * DAY);
        assert_eq!(again, a);
        assert_eq!(d.cards.len(), 2);
        assert_eq!(d.cards[a].recall.tries, 3);
        assert_eq!(d.cards[a].chat.as_deref(), Some("chat1"));
        assert_eq!(d.cards[a].concept, "Idea A");
    }

    #[test]
    fn saves_and_loads() {
        let mut d = Deck::default();
        d.add(quiz("A?"), None, "Idea", true, 5);
        let dir = std::env::temp_dir().join(format!("mnemo-checks-{}", std::process::id()));
        d.save(&dir).unwrap();
        assert_eq!(Deck::load(&dir), d);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(Deck::load(&dir), Deck::default());
    }
}
