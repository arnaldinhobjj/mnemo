//! Quick checks come back later. Every quick check the learner answers in a lesson is kept
//! in a deck (`~/Mnemo/Learner/checks.json`) and asked again on the same review ladder as
//! the memory palace (1, 3, 7, 14… days while it keeps being right). A miss brings it back
//! an hour later, long enough that answering is remembering, not repeating. Reviews need
//! no AI: each card keeps its options, the right one and why, or, for a fill-in-the-blank
//! check, its sentence, accepted answers and why (graded by [`Blank::grade`]).
//!
//! Memory cards ([`crate::flash`]) live in the same deck: the learner's own and the ones
//! Claude makes while teaching. They wait there unanswered until their first review, and
//! the learner marks their own answer.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::blank::Blank;
use crate::flash::Flash;
use crate::order::Order;
use crate::palace::{Grade, Recall};
use crate::quiz::Quiz;

const FILE: &str = "checks.json";

/// How long after a miss a check comes back (seconds).
pub const RETRY_AFTER: u64 = 60 * 60;

/// Most checks in one review.
pub const REVIEW_LIMIT: usize = 10;

/// From this many due, the review invite says the learner is catching up after time
/// away: the most overdue come first, [`REVIEW_LIMIT`] a review, with no pressure to
/// clear them all at once.
pub const CATCH_UP_AT: usize = 3 * REVIEW_LIMIT;

/// A card waits this long after its sibling ([`Deck::siblings`]) was answered right: it
/// comes back on another day, not straight after the answer that gives it away.
pub const SIBLING_REST: u64 = 16 * 60 * 60;

/// The furthest [`Deck::even_out`] moves a review, in days.
pub const MAX_SHIFT_DAYS: u64 = 4;

const DAY: u64 = crate::palace::DAY;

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

/// Right answers in a row after which a multiple-choice check is asked with the answer
/// typed (when it is short enough to type), and after which it is asked as free recall:
/// the question alone, the answer turned over and marked by the learner.
pub const TYPE_FROM: u32 = 2;
pub const RECALL_FROM: u32 = 4;
/// Longest right option that is asked typed (in words, and in characters).
const TYPED_WORDS: usize = 3;
const TYPED_CHARS: usize = 24;

/// How the end of a question asked with its answer typed reads (`Blank::prompt`).
pub const TYPED_GAP: &str = "Answer: ___";

/// A multiple-choice question asked with its answer typed, if the right option is short.
pub fn typed_form(q: &Quiz) -> Option<Blank> {
    let right = q.options.get(q.answer)?;
    let answer = right.text.trim().trim_end_matches('.').to_string();
    if answer.is_empty()
        || answer.split_whitespace().count() > TYPED_WORDS
        || answer.chars().count() > TYPED_CHARS
    {
        return None;
    }
    Some(Blank {
        prompt: format!("{} {TYPED_GAP}", q.question.trim()),
        answers: vec![answer],
        why: right.why.clone(),
        task: String::new(),
        before: Vec::new(),
        after: Vec::new(),
    })
}

/// A multiple-choice question asked as free recall: the question on the front, the right
/// answer and why on the back.
pub fn recall_form(q: &Quiz) -> Option<Flash> {
    let right = q.options.get(q.answer)?;
    // The option's note is written for someone who just picked it ("Right: …").
    let why = right.why.trim();
    let why = ["Right:", "Right.", "Right,", "Yes:", "Yes."]
        .iter()
        .find_map(|p| why.strip_prefix(p))
        .unwrap_or(why)
        .trim();
    let back = if why.is_empty() {
        right.text.clone()
    } else {
        let mut why = why.to_string();
        if let Some(first) = why.get(..1) {
            why = first.to_uppercase() + &why[1..];
        }
        format!("{}\n\n{why}", right.text)
    };
    Flash::new(&q.question, &back, "", None)
}

/// What a card asks. Stored as a `"quiz"`, `"blank"`, `"order"` or `"card"` key on the card,
/// so decks saved before the newer kinds existed load unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Check {
    #[serde(rename = "quiz")]
    Choice(Quiz),
    #[serde(rename = "blank")]
    Blank(Blank),
    #[serde(rename = "order")]
    Order(Order),
    /// A memory card: front and back, marked by the learner.
    #[serde(rename = "card")]
    Flash(Flash),
}

impl Card {
    /// Whether reviews ask it: not taken out as possibly wrong.
    pub fn asked_in_reviews(&self) -> bool {
        self.flagged.is_none()
    }

    /// Out of reviews because it was missed again and again ([`HARD_AFTER`]).
    pub fn is_hard(&self) -> bool {
        self.flagged.as_deref() == Some(HARD)
    }

    /// What a review asks: once a multiple-choice question has been answered right, one
    /// of its other versions if it has any ([`Quiz::fresh`]), so the answer can't come
    /// from remembering the question. The flag says whether it is such a version.
    pub fn asked(&self) -> (Check, bool) {
        match &self.check {
            Check::Choice(q) => {
                let (q, fresh) = match q.fresh(self.recall.remembered) {
                    Some(v) => (v, true),
                    None => (q, false),
                };
                // As the idea gets stronger the same question asks for more: the answer
                // typed instead of picked, then recalled with nothing to pick from.
                let streak = self.recall.streak;
                if streak >= RECALL_FROM {
                    if let Some(f) = recall_form(q) {
                        return (Check::Flash(f), true);
                    }
                }
                if streak >= TYPE_FROM {
                    if let Some(b) = typed_form(q) {
                        return (Check::Blank(b), true);
                    }
                }
                (Check::Choice(q.clone()), fresh)
            }
            _ => (self.check.clone(), false),
        }
    }
}

impl Check {
    /// The question, or the blank's sentence: what makes two checks the same one.
    pub fn question(&self) -> &str {
        match self {
            Check::Choice(q) => &q.question,
            Check::Blank(b) => &b.prompt,
            Check::Order(o) => &o.prompt,
            Check::Flash(f) => &f.front,
        }
    }

    pub fn is_flash(&self) -> bool {
        matches!(self, Check::Flash(_))
    }

    /// The right answer in words: the right option, the blank's word, the steps in order,
    /// or the card's back.
    pub fn answer(&self) -> String {
        match self {
            Check::Choice(q) => q
                .options
                .get(q.answer)
                .map(|o| o.text.clone())
                .unwrap_or_default(),
            Check::Blank(b) => b.answers.first().cloned().unwrap_or_default(),
            Check::Order(o) => o.steps.join(" → "),
            Check::Flash(f) => f.back.clone(),
        }
    }
}

/// What is due, in words: "2 quick checks", "1 memory card", or "2 quick checks and 1
/// memory card". Empty when nothing is.
pub fn due_words(checks: usize, cards: usize) -> String {
    let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    match (checks, cards) {
        (0, 0) => String::new(),
        (n, 0) => count(n, "quick check"),
        (0, n) => count(n, "memory card"),
        (a, b) => format!(
            "{} and {}",
            count(a, "quick check"),
            count(b, "memory card")
        ),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Why it was taken out of reviews ("Reported by you", or Claude answered it
    /// differently without the key); `None` while it is asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flagged: Option<String>,
    /// Days it was missed on (a miss counts once in [`LAPSE_GAP`], so the tries again
    /// inside one review don't add up): at [`HARD_AFTER`] it is a hard card.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lapses: u32,
    /// When the last counted miss was (seconds since the epoch).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub lapsed: u64,
    /// The memory as FSRS models it, updated on every answer whichever schedule is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<crate::fsrs::Memory>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_zero_u64(n: &u64) -> bool {
    *n == 0
}

/// Days a card can be missed on before it leaves reviews as a hard card, to be taught
/// another way rather than shown again unchanged (Anki's "leech", which waits for 8).
pub const HARD_AFTER: u32 = 4;

/// Misses closer together than this count once towards [`HARD_AFTER`] (seconds).
pub const LAPSE_GAP: u64 = 12 * 60 * 60;

/// Why a hard card is out of reviews.
pub const HARD: &str = "you missed it on 4 different days, so it needs teaching another way";

/// After a hard card is re-taught, how long before it comes back in reviews (seconds): the
/// fresh check from the new lesson comes first.
pub const RESCUED_AFTER: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    #[serde(default)]
    pub cards: Vec<Card>,
    /// How reviews are spaced: the fixed gaps (the default) or FSRS.
    #[serde(default)]
    pub schedule: crate::fsrs::Schedule,
    /// How well FSRS has predicted the review answers so far (kept whichever is on).
    #[serde(default)]
    pub fsrs: crate::fsrs::Tally,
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
                // The same question asked again without other versions keeps the ones it had.
                let kept = match (&mut c.check, &check) {
                    (Check::Choice(old), Check::Choice(new)) if new.variants.is_empty() => {
                        std::mem::take(&mut old.variants)
                    }
                    _ => Vec::new(),
                };
                c.check = check;
                if let (Check::Choice(q), false) = (&mut c.check, kept.is_empty()) {
                    q.variants = kept;
                }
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
                    flagged: None,
                    lapses: 0,
                    lapsed: 0,
                    memory: None,
                });
                self.cards.len() - 1
            }
        };
        self.record(i, outcome, now);
        i
    }

    /// Keeps a memory card that has not been answered yet, first due at `due`. Returns its
    /// index, or `None` when a card with the same front is already kept (it is left as it
    /// is, history and all).
    pub fn add_card(
        &mut self,
        card: Flash,
        chat: Option<String>,
        concept: &str,
        due: u64,
        now: u64,
    ) -> Option<usize> {
        if self.find(&card.front).is_some() {
            return None;
        }
        self.cards.push(Card {
            check: Check::Flash(card),
            chat,
            concept: concept.to_string(),
            added: now,
            recall: Recall {
                due,
                ..Recall::default()
            },
            flagged: None,
            lapses: 0,
            lapsed: 0,
            memory: None,
        });
        Some(self.cards.len() - 1)
    }

    /// Rewrites memory card `i`, keeping its review history. Refused (`false`) when `i`
    /// is not a memory card or another card already has that front.
    pub fn edit_card(&mut self, i: usize, card: Flash) -> bool {
        if self.find(&card.front).is_some_and(|k| k != i) {
            return false;
        }
        match self.cards.get_mut(i) {
            Some(Card {
                check: Check::Flash(old),
                ..
            }) => {
                // Who made a card doesn't change when it is reworded.
                // Nor does its picture: the form edits only the words.
                let (mine, picture) = (old.mine, old.picture.take());
                *old = Flash {
                    mine,
                    picture: card.picture.or(picture),
                    ..card
                };
                true
            }
            _ => false,
        }
    }

    /// Removes memory card `i` for good.
    pub fn remove_card(&mut self, i: usize) -> bool {
        let found = self.cards.get(i).is_some_and(|c| c.check.is_flash());
        if found {
            self.cards.remove(i);
        }
        found
    }

    /// The memory cards, as deck indices, newest first.
    pub fn flash_cards(&self) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.cards.len())
            .filter(|&i| self.cards[i].check.is_flash())
            .collect();
        all.reverse();
        all
    }

    /// Whether memory card `i` is the learner's own: written by them or kept as theirs.
    /// A card from before this was recorded is theirs when it came from no chat.
    pub fn is_mine(&self, i: usize) -> bool {
        match self.cards.get(i) {
            Some(Card {
                check: Check::Flash(f),
                chat,
                ..
            }) => f.mine || chat.is_none(),
            _ => false,
        }
    }

    /// Keeps generated card `i` as the learner's own. `false` when it already was.
    pub fn keep_as_mine(&mut self, i: usize) -> bool {
        if self.is_mine(i) {
            return false;
        }
        match self.cards.get_mut(i).map(|c| &mut c.check) {
            Some(Check::Flash(f)) => {
                f.mine = true;
                true
            }
            _ => false,
        }
    }

    /// The pack memory card `i` is kept in ("" for none, and for anything else).
    pub fn pack_of(&self, i: usize) -> &str {
        match self.cards.get(i).map(|c| &c.check) {
            Some(Check::Flash(f)) => &f.pack,
            _ => "",
        }
    }

    /// The packs memory cards are kept in, by name (each as first spelt).
    pub fn packs(&self) -> Vec<String> {
        let mut packs: Vec<String> = Vec::new();
        for i in 0..self.cards.len() {
            let pack = self.pack_of(i);
            if !pack.is_empty() && !packs.iter().any(|p| crate::flash::same_pack(p, pack)) {
                packs.push(pack.to_string());
            }
        }
        packs.sort_by_key(|p| p.to_lowercase());
        packs
    }

    /// The memory cards in `pack` ("" for the ones in none), newest first.
    pub fn in_pack(&self, pack: &str) -> Vec<usize> {
        self.flash_cards()
            .into_iter()
            .filter(|&i| crate::flash::same_pack(self.pack_of(i), pack))
            .collect()
    }

    /// The cards for a review of one pack: its `limit` most overdue cards, mixed like
    /// [`Self::due`].
    pub fn due_in_pack(&self, pack: &str, now: u64, limit: usize) -> Vec<usize> {
        let pack = self.in_pack(pack);
        let mut due: Vec<usize> = self
            .available(now)
            .into_iter()
            .filter(|i| pack.contains(i))
            .collect();
        due.truncate(limit);
        self.interleave(due)
    }

    /// How many quick checks and how many memory cards are due.
    pub fn due_kinds(&self, now: u64) -> (usize, usize) {
        let due = self.available(now);
        let cards = due
            .iter()
            .filter(|&&i| self.cards[i].check.is_flash())
            .count();
        (due.len() - cards, cards)
    }

    /// When card `i` would come back if the learner marked it `grade` now (with a hint or
    /// not), without recording anything.
    pub fn back_after(&self, i: usize, grade: Grade, hinted: bool, now: u64) -> u64 {
        let outcome = match grade {
            Grade::Missed => Outcome::Missed,
            Grade::Half => Outcome::Helped,
            Grade::Remembered if hinted => Outcome::Helped,
            Grade::Remembered => Outcome::Right,
        };
        let mut deck = self.clone();
        deck.record(i, outcome, now);
        deck.cards.get(i).map_or(now, |c| c.recall.due)
    }

    /// Records an answer: right moves it up the ladder, right with help brings it back after
    /// the same wait without moving up, a miss brings it back in [`RETRY_AFTER`]. A miss on
    /// the [`HARD_AFTER`]th different day takes the card out of reviews as a hard card;
    /// returns true when that happens.
    pub fn record(&mut self, i: usize, outcome: Outcome, now: u64) -> bool {
        let Some(c) = self.cards.get_mut(i) else {
            return false;
        };
        // FSRS's view, kept whichever schedule is on: its prediction is scored on a real
        // review (a day or more after the last answer), then the memory is updated.
        let days = if c.recall.tries == 0 {
            0.0
        } else {
            now.saturating_sub(c.recall.last) as f64 / DAY as f64
        };
        if let (Some(m), true) = (c.memory, days >= 1.0) {
            self.fsrs.add(
                crate::fsrs::retrievability(days, m.stability),
                outcome == Outcome::Right,
            );
        }
        let rating = match outcome {
            Outcome::Right => crate::fsrs::Rating::Good,
            Outcome::Helped => crate::fsrs::Rating::Hard,
            Outcome::Missed => crate::fsrs::Rating::Again,
        };
        let memory = crate::fsrs::next(c.memory, rating, days);
        c.memory = Some(memory);
        let fsrs_wait = match self.schedule {
            crate::fsrs::Schedule::Fsrs { .. } => {
                Some(crate::fsrs::wait(memory, self.schedule.retention()))
            }
            crate::fsrs::Schedule::Fixed => None,
        };
        match outcome {
            Outcome::Right => {
                c.recall.record(Grade::Remembered, now);
                if let Some(w) = fsrs_wait {
                    c.recall.due = now + w;
                }
                self.even_out(i, now);
            }
            Outcome::Helped => {
                c.recall.record(Grade::Half, now);
                if let Some(w) = fsrs_wait {
                    c.recall.due = now + w;
                }
                self.even_out(i, now);
            }
            Outcome::Missed => {
                c.recall.record(Grade::Missed, now);
                c.recall.due = now + RETRY_AFTER;
                if c.lapses == 0 || now >= c.lapsed + LAPSE_GAP {
                    c.lapses += 1;
                    c.lapsed = now;
                }
                if c.lapses >= HARD_AFTER && c.flagged.is_none() {
                    c.flagged = Some(HARD.to_string());
                    return true;
                }
            }
        }
        false
    }

    /// The hard cards: out of reviews until they are taught another way.
    pub fn hard(&self) -> Vec<usize> {
        (0..self.cards.len())
            .filter(|&i| self.cards[i].is_hard())
            .collect()
    }

    /// A hard card is being taught another way: it goes back in reviews with its misses
    /// forgotten, from the bottom of the ladder, due in [`RESCUED_AFTER`] so the new
    /// lesson's own check comes first. False if it is not a hard card.
    pub fn rescue(&mut self, i: usize, now: u64) -> bool {
        let Some(c) = self.cards.get_mut(i).filter(|c| c.is_hard()) else {
            return false;
        };
        c.flagged = None;
        c.lapses = 0;
        c.lapsed = 0;
        c.recall.streak = 0;
        c.recall.due = now + RESCUED_AFTER;
        true
    }

    /// The cards for a review: the `limit` most overdue, mixed so that checks on the same
    /// idea are spread apart (see `interleave`).
    pub fn due(&self, now: u64, limit: usize) -> Vec<usize> {
        let mut due = self.available(now);
        due.truncate(limit);
        self.interleave(due)
    }

    /// The cards that can be asked now, most overdue first: in reviews and due, leaving
    /// out a card whose sibling ([`Self::siblings`]) was answered right in the last
    /// [`SIBLING_REST`] (that answer would give it away; a missed one doesn't), a quick check
    /// on an idea one of whose memory cards was turned in that time (its back gives the check
    /// away, however it was marked), and a cloze card whose sibling is already on the list
    /// (its front shows the other's answer).
    fn available(&self, now: u64) -> Vec<usize> {
        let mut due: Vec<usize> = (0..self.cards.len())
            .filter(|&i| self.cards[i].asked_in_reviews() && self.cards[i].recall.is_due(now))
            .collect();
        due.sort_by_key(|&i| (self.cards[i].recall.due, i));
        let rested = |i: usize| {
            !(0..self.cards.len()).any(|k| {
                k != i
                    && now.saturating_sub(self.cards[k].recall.last) < SIBLING_REST
                    && (self.cards[k].recall.last_ok && self.siblings(i, k)
                        || self.gives_away(k, i))
            })
        };
        let mut out: Vec<usize> = Vec::new();
        for i in due {
            let cloze_shown =
                self.cards[i].check.is_flash() && out.iter().any(|&k| self.siblings(i, k));
            if rested(i) && !cloze_shown {
                out.push(i);
            }
        }
        out
    }

    /// Whether cards `a` and `b` ask the same thing in two ways, so one answer gives the
    /// other away: two quick checks (choice, fill-in or ordering) on the same idea, or two
    /// cloze cards cut from the same sentence.
    pub fn siblings(&self, a: usize, b: usize) -> bool {
        let (Some(x), Some(y)) = (self.cards.get(a), self.cards.get(b)) else {
            return false;
        };
        if a == b {
            return false;
        }
        match (&x.check, &y.check) {
            (Check::Flash(f), Check::Flash(g)) => {
                f.front.contains(crate::flash::GAP)
                    && g.front.contains(crate::flash::GAP)
                    && f.front.replacen(crate::flash::GAP, &f.back, 1)
                        == g.front.replacen(crate::flash::GAP, &g.back, 1)
            }
            (Check::Flash(_), _) | (_, Check::Flash(_)) => false,
            _ => {
                let key = idea_key(&x.concept);
                !key.is_empty() && key == idea_key(&y.concept)
            }
        }
    }

    /// Whether turning memory card `card` can give away quick check `check`: both are on the
    /// same idea.
    fn gives_away(&self, card: usize, check: usize) -> bool {
        self.cards[card].check.is_flash()
            && !self.cards[check].check.is_flash()
            && self.idea(card) == self.idea(check)
    }

    /// After an answer moved card `i`'s next review `interval` ahead: moves it a day or
    /// two either way (about a tenth of the interval, for waits of a week or more) to the
    /// day with the fewest other reviews, so no day piles up. Ties keep the day closest to
    /// the one planned.
    fn even_out(&mut self, i: usize, now: u64) {
        let due = self.cards[i].recall.due;
        let interval = due.saturating_sub(now);
        if interval < 7 * DAY {
            return;
        }
        let reach = ((interval / DAY) / 10).clamp(1, MAX_SHIFT_DAYS) as i64;
        let load = |day: u64| {
            self.cards
                .iter()
                .enumerate()
                .filter(|&(k, c)| k != i && c.asked_in_reviews() && c.recall.due / DAY == day / DAY)
                .count()
        };
        let best = (-reach..=reach)
            .map(|d| (due as i64 + d * DAY as i64) as u64)
            .min_by_key(|&t| (load(t), t.abs_diff(due)))
            .unwrap_or(due);
        self.cards[i].recall.due = best;
    }

    /// How many different ideas the next review's cards come from.
    pub fn due_ideas(&self, now: u64, limit: usize) -> usize {
        let mut keys: Vec<String> = self
            .due(now, limit)
            .into_iter()
            .map(|i| self.idea(i))
            .collect();
        keys.sort();
        keys.dedup();
        keys.len()
    }

    /// The idea a card checks, as a key: its concept without case or extra spaces (as
    /// concepts are matched), or the card itself when it has none.
    fn idea(&self, i: usize) -> String {
        let concept = idea_key(&self.cards[i].concept);
        if concept.is_empty() {
            format!("\u{0}{i}")
        } else {
            concept
        }
    }

    /// Whether a card checks `concept`: the idea will come back in a review by itself.
    pub fn covers(&self, concept: &str) -> bool {
        let key = idea_key(concept);
        !key.is_empty()
            && self
                .cards
                .iter()
                .any(|c| c.asked_in_reviews() && idea_key(&c.concept) == key)
    }

    /// Orders review cards (given most overdue first) so that two checks on the same idea
    /// never come one after the other while another idea is left. A check straight after
    /// one on the same idea is answered from what was just seen, not from memory; switching
    /// between ideas (interleaving) keeps each recall effortful and helps tell similar
    /// ideas apart. The idea with the most cards left goes next (so none is left bunched
    /// at the end), the most overdue first on a tie; within an idea the quick checks come
    /// before the memory cards, whose backs would give them away, and the order is kept
    /// otherwise.
    fn interleave(&self, cards: Vec<usize>) -> Vec<usize> {
        let mut groups: Vec<(String, std::collections::VecDeque<usize>)> = Vec::new();
        for i in cards {
            let key = self.idea(i);
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, q)) => q.push_back(i),
                None => groups.push((key, [i].into())),
            }
        }
        for (_, q) in &mut groups {
            q.make_contiguous()
                .sort_by_key(|&i| self.cards[i].check.is_flash());
        }
        let mut order = Vec::new();
        let mut last = None;
        loop {
            let left: Vec<usize> = (0..groups.len())
                .filter(|&g| !groups[g].1.is_empty())
                .collect();
            let others: Vec<usize> = left.iter().copied().filter(|&g| Some(g) != last).collect();
            let pool = if others.is_empty() { left } else { others };
            let Some(g) = pool.into_iter().min_by_key(|&g| {
                let q = &groups[g].1;
                (std::cmp::Reverse(q.len()), self.cards[q[0]].recall.due, g)
            }) else {
                break;
            };
            order.extend(groups[g].1.pop_front());
            last = Some(g);
        }
        order
    }

    /// For a study plan's goal day: brings every card in reviews that would next come back
    /// after the day before `deadline` to that day, so what was learnt is fresh on the day.
    /// Does nothing once that day has come. Returns how many cards moved.
    pub fn peak_by(&mut self, deadline: u64, now: u64) -> usize {
        let eve = deadline.saturating_sub(crate::palace::DAY);
        if eve <= now {
            return 0;
        }
        let mut moved = 0;
        for c in &mut self.cards {
            if c.asked_in_reviews() && c.recall.due > eve {
                c.recall.due = eve;
                moved += 1;
            }
        }
        moved
    }

    pub fn due_count(&self, now: u64) -> usize {
        self.available(now).len()
    }

    /// The card asking `question` (as cards are matched: without case).
    pub fn find(&self, question: &str) -> Option<usize> {
        self.cards
            .iter()
            .position(|c| c.check.question().eq_ignore_ascii_case(question))
    }

    /// Takes a card out of reviews, saying why. Its history is kept.
    pub fn flag(&mut self, i: usize, why: &str) {
        if let Some(c) = self.cards.get_mut(i) {
            c.flagged = Some(why.to_string());
        }
    }

    /// When the next card in reviews comes due after `now`, if any is waiting.
    pub fn next_due(&self, now: u64) -> Option<u64> {
        self.cards
            .iter()
            .filter(|c| c.asked_in_reviews() && !c.recall.is_due(now))
            .map(|c| c.recall.due)
            .min()
    }

    /// Whether a card will come due after `now` (so a due count needs refreshing as time
    /// passes).
    pub fn due_later(&self, now: u64) -> bool {
        self.cards
            .iter()
            .any(|c| c.asked_in_reviews() && !c.recall.is_due(now))
    }
}

/// A concept name as ideas are matched: without case or extra spaces.
fn idea_key(concept: &str) -> String {
    concept
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {

    #[test]
    fn fsrs_sets_the_wait_when_chosen_and_is_scored_either_way() {
        let now = 1_000 * DAY;
        let mut fixed = Deck::default();
        let a = fixed.add(quiz("A?"), None, "A", Outcome::Right, now);
        assert_eq!(fixed.cards[a].recall.due, now + DAY, "fixed: the first gap");
        assert!(fixed.cards[a].memory.is_some(), "FSRS follows along");
        assert_eq!(fixed.fsrs.reviews, 0, "a first answer is not a review");
        let later = now + 3 * DAY;
        fixed.record(a, Outcome::Right, later);
        assert_eq!(fixed.fsrs.reviews, 1);
        assert_eq!(fixed.fsrs.right, 1);

        let mut fsrs = Deck {
            schedule: crate::fsrs::Schedule::Fsrs { retention: 0.9 },
            ..Deck::default()
        };
        let b = fsrs.add(quiz("B?"), None, "B", Outcome::Right, now);
        let first = fsrs.cards[b].memory.unwrap();
        assert_eq!(
            fsrs.cards[b].recall.due,
            now + crate::fsrs::wait(first, 0.9),
            "FSRS: the wait from its memory model"
        );
        let mut keen = Deck {
            schedule: crate::fsrs::Schedule::Fsrs { retention: 0.95 },
            ..Deck::default()
        };
        let c = keen.add(quiz("C?"), None, "C", Outcome::Right, now);
        assert!(keen.cards[c].recall.due <= fsrs.cards[b].recall.due);
        // A miss still comes back soon, whichever schedule.
        fsrs.record(b, Outcome::Missed, later);
        assert_eq!(fsrs.cards[b].recall.due, later + RETRY_AFTER);
    }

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
            variants: Vec::new(),
        })
    }

    #[test]
    fn a_review_asks_another_version_once_the_question_went_right() {
        let version = |q: &str| match quiz(q) {
            Check::Choice(q) => q,
            _ => unreachable!(),
        };
        let mut with = version("Q?");
        with.variants = vec![version("Same idea, new case?")];
        let mut d = Deck::default();
        // Missed in the lesson: the review asks the question itself.
        let i = d.add(
            Check::Choice(with.clone()),
            None,
            "Idea",
            Outcome::Missed,
            10,
        );
        assert_eq!(d.cards[i].asked(), (Check::Choice(with.clone()), false));
        // Got right: next time the other version, then the question itself again.
        d.record(i, Outcome::Right, 20);
        let (asked, fresh) = d.cards[i].asked();
        assert!(fresh);
        assert_eq!(asked.question(), "Same idea, new case?");
        // A right answer after a hint doesn't move it on: the same version comes back.
        d.record(i, Outcome::Helped, 30);
        assert!(d.cards[i].asked().1);
        d.record(i, Outcome::Right, 40);
        // Two right in a row: the question itself again, now with its answer typed.
        let (asked, _) = d.cards[i].asked();
        assert_eq!(asked.question(), "Q? Answer: ___");
        // The same question asked again in a lesson without versions keeps the ones it had.
        let j = d.add(quiz("q?"), None, "Idea", Outcome::Right, 50);
        assert_eq!((i, d.cards.len()), (j, 1));
        assert!(matches!(&d.cards[i].check, Check::Choice(q) if q.variants.len() == 1));
    }

    #[test]
    fn a_card_missed_on_four_days_becomes_hard_and_can_be_rescued() {
        let mut d = Deck::default();
        let i = d.add(quiz("Q?"), None, "Idea", Outcome::Right, 0);
        // Missed three times in one review: one day of misses.
        for k in 0..3 {
            assert!(!d.record(i, Outcome::Missed, DAY + k * 60));
        }
        assert_eq!(d.cards[i].lapses, 1);
        assert!(!d.record(i, Outcome::Missed, 2 * DAY));
        assert!(!d.record(i, Outcome::Right, 2 * DAY + 60));
        assert!(!d.record(i, Outcome::Missed, 3 * DAY));
        assert!(d.hard().is_empty());
        // The fourth day takes it out of reviews, once.
        assert!(d.record(i, Outcome::Missed, 4 * DAY));
        assert!(!d.record(i, Outcome::Missed, 5 * DAY));
        assert_eq!(d.hard(), vec![i]);
        assert!(d.due(9 * DAY, 10).is_empty());
        assert_eq!(d.cards[i].check.answer(), "Yes");
        // Re-taught: back in reviews a day later, its misses forgotten.
        assert!(d.rescue(i, 6 * DAY));
        assert!(!d.rescue(i, 6 * DAY));
        assert!(d.hard().is_empty());
        assert_eq!(d.cards[i].lapses, 0);
        assert!(d.due(6 * DAY + 60, 10).is_empty());
        assert_eq!(d.due(7 * DAY, 10), vec![i]);
        // A reported check is not a hard card and can't be rescued.
        let j = d.add(quiz("R?"), None, "Idea", Outcome::Right, 0);
        d.flag(j, "you reported a mistake in it");
        assert!(!d.cards[j].is_hard());
        assert!(!d.rescue(j, 6 * DAY));
    }

    #[test]
    fn a_flagged_check_leaves_reviews() {
        let mut d = Deck::default();
        let i = d.add(quiz("Q?"), None, "Idea", Outcome::Missed, 10);
        let now = 10 + RETRY_AFTER;
        assert_eq!((d.due_count(now), d.due(now, 10).len()), (1, 1));
        assert!(d.covers("idea"));
        assert_eq!(d.find("q?"), Some(i));
        d.flag(i, "Reported by you");
        assert_eq!((d.due_count(now), d.due(now, 10).len()), (0, 0));
        assert!(!d.covers("Idea") && !d.due_later(0));
        // Kept, with its reason, through a save.
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("Reported by you"));
        assert_eq!(serde_json::from_str::<Deck>(&json).unwrap(), d);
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
    fn a_stronger_idea_is_asked_typed_then_from_memory() {
        let mut d = Deck::default();
        d.add(
            quiz("Does the cam turn at half speed?"),
            None,
            "Cams",
            Outcome::Right,
            0,
        );
        let card = &mut d.cards[0];
        assert!(matches!(card.asked(), (Check::Choice(_), false)));
        card.recall.streak = TYPE_FROM;
        let (Check::Blank(b), true) = card.asked() else {
            panic!("typed at {TYPE_FROM} in a row")
        };
        assert_eq!(b.prompt, "Does the cam turn at half speed? Answer: ___");
        assert!(b.grade("yes").counts());
        card.recall.streak = RECALL_FROM;
        let (Check::Flash(f), true) = card.asked() else {
            panic!("free recall at {RECALL_FROM} in a row")
        };
        assert_eq!(f.front, "Does the cam turn at half speed?");
        assert_eq!(f.back, "Yes", "a bare \"Right.\" note is left off");
        let Check::Choice(mut q) = quiz("Speed?") else {
            unreachable!()
        };
        q.options[0].why = "Right: it turns once every two crank turns.".into();
        assert_eq!(
            recall_form(&q).unwrap().back,
            "Yes\n\nIt turns once every two crank turns."
        );
        // A long answer is never typed: it stays a choice until free recall.
        let Check::Choice(mut q) = quiz("Why?") else {
            unreachable!()
        };
        q.options[0].text = "Because each valve opens once per cycle".into();
        assert!(typed_form(&q).is_none());
        assert!(recall_form(&q).is_some());
    }

    #[test]
    fn reviews_mix_ideas() {
        let now = 1_000_000;
        let mut d = Deck::default();
        // Three checks on idea A, one on B and one on C, all missed in turn.
        let a1 = d.add(quiz("A1?"), None, "Idea A", Outcome::Missed, now);
        let a2 = d.add(quiz("A2?"), None, "idea  a", Outcome::Missed, now + 1);
        let a3 = d.add(quiz("A3?"), None, "Idea A", Outcome::Missed, now + 2);
        let b = d.add(quiz("B?"), None, "Idea B", Outcome::Missed, now + 3);
        let c = d.add(quiz("C?"), None, "Idea C", Outcome::Missed, now + 4);
        let later = now + 2 * RETRY_AFTER;
        // Never A twice in a row while B or C is left; A first, as it has most left.
        assert_eq!(d.due(later, 10), [a1, b, a2, c, a3]);
        assert_eq!(d.due_ideas(later, 10), 3);
        // The limit still takes the most overdue cards, then mixes them.
        assert_eq!(d.due(later, 3), [a1, a2, a3]);
        assert_eq!(d.due_ideas(later, 3), 1);
        // Two ideas with two cards each alternate; checks with no concept are their own.
        let mut e = Deck::default();
        let x1 = e.add(quiz("X1?"), None, "X", Outcome::Missed, now);
        let x2 = e.add(quiz("X2?"), None, "X", Outcome::Missed, now + 1);
        let y1 = e.add(quiz("Y1?"), None, "Y", Outcome::Missed, now + 2);
        let y2 = e.add(quiz("Y2?"), None, "Y", Outcome::Missed, now + 3);
        let n1 = e.add(quiz("N1?"), None, "", Outcome::Missed, now + 4);
        let n2 = e.add(quiz("N2?"), None, " ", Outcome::Missed, now + 5);
        assert_eq!(e.due(later, 10), [x1, y1, x2, y2, n1, n2]);
        assert_eq!(e.due_ideas(later, 10), 4);
        // A card covers its idea, however the name is spaced or capitalised.
        assert!(d.covers("idea  A") && d.covers("Idea B"));
        assert!(!d.covers("Idea D") && !d.covers("") && !e.covers(" "));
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
    fn memory_cards_share_the_deck() {
        let now = 1_000_000;
        let card = |front: &str| Flash::new(front, "Back", "", None).unwrap();
        let mut d = Deck::default();
        d.add(quiz("A?"), None, "Idea", Outcome::Missed, now);
        // The learner's own card is due at once; one made in a lesson waits an hour.
        let mine = d.add_card(card("Mine?"), None, "", now, now).unwrap();
        let made = d
            .add_card(
                card("Made?"),
                Some("chat1".into()),
                "Idea",
                now + RETRY_AFTER,
                now,
            )
            .unwrap();
        assert_eq!(d.add_card(card("mine?"), None, "", now, now), None);
        assert_eq!(d.due(now, 10), [mine]);
        assert_eq!(d.due_kinds(now), (0, 1));
        assert_eq!(d.due_kinds(now + RETRY_AFTER), (1, 2));
        assert_eq!(d.flash_cards(), [made, mine]);
        // Marked like a palace object: remembered moves up, half stays, missed comes back.
        d.record(mine, Outcome::Right, now);
        assert_eq!(d.cards[mine].recall.due, now + DAY);
        d.record(mine, Outcome::Helped, now + DAY);
        assert_eq!(d.cards[mine].recall.due, now + 2 * DAY);
        d.record(mine, Outcome::Missed, now + 2 * DAY);
        assert_eq!(d.cards[mine].recall.due, now + 2 * DAY + RETRY_AFTER);
        // Editing keeps the history; a front another card has is refused, as is a check.
        assert!(d.edit_card(mine, card("Mine, reworded?")));
        assert_eq!(d.cards[mine].recall.tries, 3);
        assert!(!d.edit_card(mine, card("made?")) && !d.edit_card(0, card("X?")));
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"card\":{"));
        assert_eq!(serde_json::from_str::<Deck>(&json).unwrap(), d);
        assert!(!d.remove_card(0), "a quick check is not removed this way");
        assert!(d.remove_card(mine));
        assert_eq!(d.flash_cards(), [1]);
        // Packs: by name whatever the case, a review of one takes only its due cards.
        let mut p = Deck::default();
        let bio = p
            .add_card(card("Cell?").in_pack("Biology"), None, "", now, now)
            .unwrap();
        let later = p
            .add_card(card("Leaf?").in_pack(" biology"), None, "", now + DAY, now)
            .unwrap();
        let cars = p
            .add_card(card("Cam?").in_pack("Cars"), None, "", now, now)
            .unwrap();
        let loose = p.add_card(card("Loose?"), None, "", now, now).unwrap();
        assert_eq!(p.packs(), ["Biology", "Cars"]);
        assert_eq!(p.in_pack("BIOLOGY"), [later, bio]);
        assert_eq!(p.in_pack(""), [loose]);
        assert_eq!(p.due_in_pack("Biology", now, 10), [bio]);
        assert_eq!(p.due_in_pack("Cars", now, 10), [cars]);
        assert_eq!(p.due(now, 10).len(), 3);
        // Who made a card: a generated one can be kept as the learner's, and stays theirs
        // or generated when reworded.
        let made = p
            .add_card(
                card("Made?").in_pack("Cars"),
                Some("c".into()),
                "",
                now + DAY,
                now,
            )
            .unwrap();
        let own = p
            .add_card(card("Own?").by_me(), Some("c".into()), "", now + DAY, now)
            .unwrap();
        assert!(!p.is_mine(made) && p.is_mine(own) && p.is_mine(loose));
        assert!(p.edit_card(made, card("Made, reworded?").by_me()));
        assert!(!p.is_mine(made), "rewording keeps who made it");
        assert!(p.keep_as_mine(made) && p.is_mine(made) && !p.keep_as_mine(made));
        assert_eq!(due_words(2, 0), "2 quick checks");
        assert_eq!(due_words(0, 1), "1 memory card");
        assert_eq!(due_words(1, 3), "1 quick check and 3 memory cards");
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

    #[test]
    fn a_goal_day_pulls_later_reviews_in_to_its_eve() {
        let now = 100 * DAY;
        let mut d = Deck::default();
        let soon = d.add(quiz("Soon?"), None, "A", Outcome::Missed, now);
        let late = d.add(quiz("Late?"), None, "B", Outcome::Right, now);
        d.cards[late].recall.due = now + 40 * DAY;
        let soon_due = d.cards[soon].recall.due;
        assert!(soon_due < now + 9 * DAY);
        assert_eq!(d.peak_by(now + 10 * DAY, now), 1);
        assert_eq!(d.cards[late].recall.due, now + 9 * DAY);
        assert_eq!(d.cards[soon].recall.due, soon_due);
        // Once the eve has come, nothing moves.
        assert_eq!(d.peak_by(now + DAY, now + DAY), 0);
    }

    fn cloze_card(front: &str, back: &str) -> Flash {
        Flash::new(front, back, "", None).unwrap()
    }

    #[test]
    fn a_memory_card_never_gives_away_the_check_after_it() {
        let now = 100 * DAY;
        let mut d = Deck::default();
        // The card is the more overdue, yet the check on its idea is asked first.
        let card = d
            .add_card(
                cloze_card("How fast does the camshaft turn?", "Half the crank's speed"),
                None,
                "Half speed",
                now - DAY,
                now - DAY,
            )
            .unwrap();
        let check = d.add(
            quiz("Why half speed?"),
            None,
            "half speed",
            Outcome::Missed,
            now,
        );
        let later = now + 2 * RETRY_AFTER;
        assert_eq!(d.due(later, 10), [check, card]);
        // Turned in a review of its own, however it was marked: the check waits a day.
        d.record(card, Outcome::Missed, later);
        assert!(!d.due(later + 60, 10).contains(&check));
        assert!(d.due(later + SIBLING_REST, 10).contains(&check));
        // A card on another idea holds nothing back.
        d.cards[card].concept = "Valves".into();
        assert!(d.due(later + 60, 10).contains(&check));
    }

    #[test]
    fn siblings_wait_for_another_day() {
        use crate::flash::GAP;
        let now = 100 * DAY;
        let mut d = Deck::default();
        // Two checks on one idea and one on another, all due.
        let a1 = d.add(quiz("A1?"), None, "Idea A", Outcome::Missed, now);
        let a2 = d.add(quiz("A2?"), None, "idea a", Outcome::Missed, now);
        let b = d.add(quiz("B?"), None, "Idea B", Outcome::Missed, now);
        let later = now + 2 * RETRY_AFTER;
        assert!(d.siblings(a1, a2) && !d.siblings(a1, b));
        // Missed ones come back together: relearning needs them.
        assert_eq!(d.due_count(later), 3);
        // A right answer on A1 holds A2 back until the next day.
        d.record(a1, Outcome::Right, later);
        assert_eq!(d.due(later + 60, 10), [b]);
        assert_eq!(d.due_count(later + 60), 1);
        assert!(d.due(later + SIBLING_REST, 10).contains(&a2));
        // Cloze cards from one sentence: one per review, the other another day.
        let mut e = Deck::default();
        let s1 = e
            .add_card(
                cloze_card(&format!("The {GAP} turns at half speed."), "camshaft"),
                None,
                "",
                now,
                now,
            )
            .unwrap();
        let s2 = e
            .add_card(
                cloze_card(&format!("The camshaft turns at {GAP}."), "half speed"),
                None,
                "",
                now,
                now,
            )
            .unwrap();
        let other = e
            .add_card(
                cloze_card(&format!("A {GAP} opens once a cycle."), "valve"),
                None,
                "",
                now,
                now,
            )
            .unwrap();
        assert!(e.siblings(s1, s2) && !e.siblings(s1, other));
        assert_eq!(e.due(now, 10), [s1, other]);
        assert_eq!(e.due_count(now), 2);
    }

    #[test]
    fn long_waits_move_to_the_quietest_nearby_day() {
        let now = 100 * DAY;
        let mut d = Deck::default();
        // Five cards already due 30 days out, none the day after.
        for k in 0..5 {
            let i = d.add(quiz(&format!("Q{k}?")), None, "", Outcome::Right, now);
            d.cards[i].recall.due = now + 30 * DAY;
        }
        // A card one step from a 30-day wait.
        let c = d.add(quiz("C?"), None, "C", Outcome::Right, now);
        d.cards[c].recall.streak = 4;
        d.record(c, Outcome::Right, now);
        let day = (d.cards[c].recall.due - now) / DAY;
        assert_ne!(day, 30, "moved off the busy day");
        assert!((27..=33).contains(&day), "{day}");
        // Short waits stay as they are.
        let s = d.add(quiz("S?"), None, "S", Outcome::Right, now);
        assert_eq!(d.cards[s].recall.due, now + DAY);
    }
}
