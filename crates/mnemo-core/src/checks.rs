//! Quick checks come back later. Every quick check the learner answers in a lesson is kept
//! in a deck (`~/Mnemo/Learner/checks.json`) and asked again on the same review ladder as
//! the memory palace (1, 3, 7, 14… days while it keeps being right). A miss brings it back
//! an hour later, long enough that answering is remembering, not repeating. Reviews need
//! no AI: each card keeps its options, the right one and why, or, for a fill-in-the-blank
//! check, its sentence, accepted answers and why (graded by [`Blank::grade`]).

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::blank::Blank;
use crate::order::Order;
use crate::palace::{Grade, Recall};
use crate::quiz::Quiz;

const FILE: &str = "checks.json";

/// How long after a miss a check comes back (seconds).
pub const RETRY_AFTER: u64 = 60 * 60;

/// Most checks in one review.
pub const REVIEW_LIMIT: usize = 10;

/// What a card asks. Stored as a `"quiz"` or `"blank"` key on the card, so decks saved
/// before blanks existed load unchanged.
/// How a check was answered, for its place on the review ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Right, unaided: up one step.
    Right,
    /// Right after a hint (a ruled-out option, a first letter, a given first step): back
    /// after the same wait, without moving up, since help makes it a weaker sign.
    Helped,
    /// Not right: back in an hour.
    Missed,
}

impl Outcome {
    pub fn of(right: bool, helped: bool) -> Self {
        match (right, helped) {
            (false, _) => Outcome::Missed,
            (true, true) => Outcome::Helped,
            (true, false) => Outcome::Right,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Check {
    #[serde(rename = "quiz")]
    Choice(Quiz),
    #[serde(rename = "blank")]
    Blank(Blank),
    #[serde(rename = "order")]
    Order(Order),
}

impl Check {
    /// The question, or the blank's sentence: what makes two checks the same one.
    pub fn question(&self) -> &str {
        match self {
            Check::Choice(q) => &q.question,
            Check::Blank(b) => &b.prompt,
            Check::Order(o) => &o.prompt,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    #[serde(flatten)]
    pub check: Check,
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
        crate::store::load_json(&Self::path(dir))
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
        check: Check,
        chat: Option<String>,
        concept: &str,
        outcome: Outcome,
        now: u64,
    ) -> usize {
        let i = match self
            .cards
            .iter()
            .position(|c| c.check.question().eq_ignore_ascii_case(check.question()))
        {
            Some(i) => {
                let c = &mut self.cards[i];
                c.check = check;
                c.chat = chat.or(c.chat.take());
                if !concept.is_empty() {
                    c.concept = concept.to_string();
                }
                i
            }
            None => {
                self.cards.push(Card {
                    check,
                    chat,
                    concept: concept.to_string(),
                    added: now,
                    recall: Recall::default(),
                });
                self.cards.len() - 1
            }
        };
        self.record(i, outcome, now);
        i
    }

    /// Records an answer: right moves it up the ladder, right with help brings it back after
    /// the same wait without moving up, a miss brings it back in [`RETRY_AFTER`].
    pub fn record(&mut self, i: usize, outcome: Outcome, now: u64) {
        let Some(c) = self.cards.get_mut(i) else {
            return;
        };
        match outcome {
            Outcome::Right => c.recall.record(Grade::Remembered, now),
            Outcome::Helped => c.recall.record(Grade::Half, now),
            Outcome::Missed => {
                c.recall.record(Grade::Missed, now);
                c.recall.due = now + RETRY_AFTER;
            }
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

    /// Whether a card will come due after `now` (so a due count needs refreshing as time
    /// passes).
    pub fn due_later(&self, now: u64) -> bool {
        self.cards.iter().any(|c| !c.recall.is_due(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palace::DAY;
    use crate::quiz::Choice;

    fn quiz(q: &str) -> Check {
        Check::Choice(Quiz {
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
        })
    }

    #[test]
    fn checks_come_back_on_the_ladder() {
        let now = 1_000_000;
        let mut d = Deck::default();
        let a = d.add(
            quiz("A?"),
            Some("chat1".into()),
            "Idea A",
            Outcome::Right,
            now,
        );
        let b = d.add(quiz("B?"), None, "Idea B", Outcome::Missed, now);
        // Right: back in a day. Missed: back in an hour.
        assert_eq!(d.cards[a].recall.due, now + DAY);
        assert_eq!(d.cards[b].recall.due, now + RETRY_AFTER);
        assert!(d.due(now, 10).is_empty());
        assert!(d.due_later(now));
        assert_eq!(d.due(now + RETRY_AFTER, 10), [b]);
        assert_eq!(d.due_count(now + DAY), 2);
        assert!(!d.due_later(now + DAY), "nothing left to come due");
        assert_eq!(d.due(now + DAY, 10), [b, a], "most overdue first");
        assert_eq!(d.due(now + DAY, 1), [b]);
        // Right again: the next step (3 days).
        d.record(a, Outcome::Right, now + DAY);
        assert_eq!(d.cards[a].recall.due, now + DAY + 3 * DAY);
        // The same question again updates its card and keeps its history.
        let again = d.add(quiz("a?"), None, "", Outcome::Right, now + 2 * DAY);
        assert_eq!(again, a);
        assert_eq!(d.cards.len(), 2);
        assert_eq!(d.cards[a].recall.tries, 3);
        assert_eq!(d.cards[a].chat.as_deref(), Some("chat1"));
        assert_eq!(d.cards[a].concept, "Idea A");
    }

    #[test]
    fn a_hint_keeps_a_check_on_its_step() {
        let now = 1_000_000;
        let mut d = Deck::default();
        let a = d.add(quiz("A?"), None, "Idea", Outcome::Right, now);
        assert_eq!(d.cards[a].recall.streak, 1);
        // Right with help: back after the same wait (a day), not up to three days.
        d.record(a, Outcome::Helped, now + DAY);
        assert_eq!(d.cards[a].recall.streak, 1);
        assert_eq!(d.cards[a].recall.due, now + 2 * DAY);
        assert_eq!(Outcome::of(true, true), Outcome::Helped);
        assert_eq!(Outcome::of(false, true), Outcome::Missed);
        assert_eq!(Outcome::of(true, false), Outcome::Right);
    }

    #[test]
    fn blanks_share_the_deck() {
        let b = crate::blank::parse_block(
            r#"{"prompt": "The cam turns at ___ crank speed.", "answers": ["half"], "why": "W."}"#,
        )
        .unwrap();
        let mut d = Deck::default();
        let i = d.add(Check::Blank(b.clone()), None, "Cams", Outcome::Missed, 10);
        d.add(quiz("A?"), None, "Idea", Outcome::Right, 10);
        assert_eq!(d.due(10 + RETRY_AFTER, 10), [i]);
        // The same sentence again updates its card.
        assert_eq!(d.add(Check::Blank(b), None, "", Outcome::Right, 20), i);
        assert_eq!(d.cards.len(), 2);
        let o = crate::order::parse_block(r#"{"prompt": "Order it.", "steps": ["a", "b", "c"]}"#)
            .unwrap();
        d.add(Check::Order(o), None, "Steps", Outcome::Right, 10);
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"order\":{"));
        assert!(json.contains("\"blank\":{") && json.contains("\"quiz\":{"));
        assert_eq!(serde_json::from_str::<Deck>(&json).unwrap(), d);
    }

    #[test]
    fn decks_from_before_blanks_still_load() {
        let old = r#"{"cards": [{"quiz": {"question": "A?", "options": [
            {"text": "Yes", "why": "Right."}, {"text": "No", "why": "A mix-up."}],
            "answer": 0}, "concept": "Idea", "added": 5}]}"#;
        let d: Deck = serde_json::from_str(old).unwrap();
        assert_eq!(d.cards[0].check, quiz("A?"));
        assert_eq!(d.cards[0].concept, "Idea");
    }

    #[test]
    fn saves_and_loads() {
        let mut d = Deck::default();
        d.add(quiz("A?"), None, "Idea", Outcome::Right, 5);
        let dir = std::env::temp_dir().join(format!("mnemo-checks-{}", std::process::id()));
        d.save(&dir).unwrap();
        assert_eq!(Deck::load(&dir), d);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(Deck::load(&dir), Deck::default());
    }
}
