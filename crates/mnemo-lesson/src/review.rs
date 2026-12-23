//! A review of quick checks and memory cards: what is asked, in which order, how it went,
//! and what the learner is told about it.

/// Said under a right review answer on a check the learner once got wrong by a mix-up: the
/// old belief beside the right one, now that the right one came from memory.
pub fn put_right_words(m: &mnemo_core::mixups::Mixup) -> String {
    format!(
        "You once picked {}{} This time the right idea won.",
        m.words(),
        if m.words().ends_with(['.', '!', '?']) {
            ""
        } else {
            "."
        }
    )
}

/// Said under a wrong review answer that is the same as an earlier one.
pub fn came_back_words(m: &mnemo_core::mixups::Mixup, right: &str, now: u64) -> String {
    format!(
        "You picked this {} too. Old hunches often come back after they've been put right. \
Before you go on, say to yourself why “{right}” beats “{}”.",
        mnemo_core::mastery::ago(m.last, now),
        m.picked
    )
}

/// Why a check the learner reported is out of reviews.
pub const REPORTED: &str = "you reported a mistake in it";

/// What the learner asks Mnemo for a hard card: the idea again, another way than before,
/// then a fresh check on it. None for a card that is not hard.
pub fn rescue_message(card: &mnemo_core::checks::Card) -> Option<String> {
    if !card.is_hard() {
        return None;
    }
    let idea = if card.concept.trim().is_empty() {
        "it".to_string()
    } else {
        format!("“{}”", card.concept.trim())
    };
    Some(format!(
        "I keep missing this in my reviews: “{}” (the answer is “{}”). Teach {idea} again, \
a different way from before, then give me a fresh quick check on it.",
        card.check.question(),
        card.check.answer()
    ))
}

/// A review under way: which checks and cards are asked, and how they went.
pub struct Review {
    /// Deck indices, in the order asked. A missed check is added again at the end, so it
    /// can be got right once before the review ends (at most [`Review::MAX_ASKS`] times).
    pub queue: Vec<usize>,
    pub at: usize,
    /// How many checks the review started with; the rest of the queue are second tries.
    pub first: usize,
    /// The current check, a quiz's options shuffled.
    pub check: mnemo_core::checks::Check,
    /// The current check is another version of its card's question (`Card::asked`).
    pub fresh: bool,
    /// The option picked on a multiple-choice check.
    pub picked: Option<usize>,
    /// What was typed on a blank, once answered (`Some(None)`: "I don't know yet").
    pub typed: Option<Option<String>>,
    /// The order given on an ordering check, once answered.
    pub ordered: Option<Vec<usize>>,
    /// How sure the learner said they were about the current check's pick.
    pub sure: Option<mnemo_core::quiz::Sure>,
    /// The learner said they don't know the current multiple-choice check yet.
    pub dont_know: bool,
    /// The current check was answered after its hint (`App::check_hint`).
    pub hinted: bool,
    /// A memory card's back is showing.
    pub turned: bool,
    /// How the learner marked the memory card shown.
    pub grade: Option<mnemo_core::palace::Grade>,
    /// What the review holds, in the singular: "quick check", "memory card", or "item"
    /// when it mixes the two.
    pub what: &'static str,
    /// First tries answered right.
    pub right: usize,
    /// Of the right answers, those given after a hint: they keep their wait.
    pub helped: usize,
    /// Checks missed at first and answered right on another try in this review.
    pub relearnt: usize,
    /// Deck cards this review made hard (missed on [`mnemo_core::checks::HARD_AFTER`]
    /// days): out of reviews, offered to be taught another way.
    pub hard: Vec<usize>,
    /// Ideas this review made solid or mastered, with the new status ("solid"): said at the
    /// end, since an answer from memory on a later day is real progress.
    pub grown: Vec<(String, &'static str)>,
    /// About the answer just given: the learner's old mix-up on this check came back, or
    /// was put right (`mnemo_core::mixups`).
    pub hunch: Option<String>,
}

/// A review's Activity entry once `done` of its checks have had a first try: "Reviewed 3
/// quick checks", or "Reviewed 1 of 3…" with how many are still due when it was left
/// part-way; then the score, how many of the right ones took a hint, and how many missed
/// ones came right on another try.
pub fn review_summary(r: &Review, done: usize) -> (String, Vec<String>) {
    let (total, what) = (r.first, r.what);
    let mut detail = vec![format!("{} of {done} right", r.right)];
    if r.helped > 0 {
        detail.push(format!("{} after a hint", r.helped));
    }
    if r.relearnt > 0 {
        detail.push(format!("{} right on another try", r.relearnt));
    }
    let title = if done >= total {
        format!("Reviewed {total} {what}{}", plural(total))
    } else {
        detail.push(format!(
            "Stopped part-way: {} still due for next time",
            total - done
        ));
        format!("Reviewed {done} of {total} {what}{}", plural(total))
    };
    (title, detail)
}

impl Review {
    pub fn start(deck: &mnemo_core::checks::Deck, queue: Vec<usize>, now: u64) -> Option<Review> {
        let first = *queue.first()?;
        let (check, fresh) = Self::shown(&deck.cards[first], now);
        let cards = queue
            .iter()
            .filter(|&&i| deck.cards[i].check.is_flash())
            .count();
        Some(Review {
            what: match cards {
                0 => "quick check",
                n if n == queue.len() => "memory card",
                _ => "item",
            },
            check,
            fresh,
            first: queue.len(),
            queue,
            at: 0,
            picked: None,
            typed: None,
            ordered: None,
            sure: None,
            dont_know: false,
            hinted: false,
            turned: false,
            grade: None,
            right: 0,
            helped: 0,
            relearnt: 0,
            hard: Vec::new(),
            grown: Vec::new(),
            hunch: None,
        })
    }

    /// Most times one check is asked in a review. After two misses in a row the answer on
    /// the card is not helping: it is left for the hour-later retry, or for asking Mnemo.
    pub const MAX_ASKS: usize = 3;

    /// Whether the check shown is another try at one missed earlier in this review.
    pub fn retry(&self) -> bool {
        self.at >= self.first
    }

    /// Whether the check shown will be asked again before the review ends.
    pub fn comes_back(&self) -> bool {
        self.card()
            .is_some_and(|c| self.queue.iter().skip(self.at + 1).any(|&q| q == c))
    }

    /// How many of the review's checks have had their first try.
    pub fn done(&self) -> usize {
        (self.at + usize::from(self.answered())).min(self.first)
    }

    /// Counts the answer to the check shown, and brings a missed check back at the end of
    /// the review until it is right once: one right recall in each sitting is what makes
    /// the next sitting's recall hold. If the review is closed first, the deck's
    /// hour-later retry still stands.
    pub fn count(&mut self, right: bool, hinted: bool) {
        if self.retry() {
            self.relearnt += usize::from(right);
        } else {
            self.right += usize::from(right);
            self.helped += usize::from(right && hinted);
        }
        let Some(card) = self.card() else {
            return;
        };
        if !right && self.queue.iter().filter(|&&c| c == card).count() < Self::MAX_ASKS {
            self.queue.push(card);
        }
    }

    /// How a card is shown: the version to ask (`Card::asked`), a quiz with its options
    /// shuffled, a blank as it is. The flag says whether it is another version.
    pub fn shown(card: &mnemo_core::checks::Card, seed: u64) -> (mnemo_core::checks::Check, bool) {
        use mnemo_core::checks::Check;
        match card.asked() {
            (Check::Choice(q), fresh) => (Check::Choice(q.shuffled(seed)), fresh),
            other => other,
        }
    }

    /// The deck index of the check shown, until the review is finished.
    pub fn card(&self) -> Option<usize> {
        self.queue.get(self.at).copied()
    }

    pub fn finished(&self) -> bool {
        self.at >= self.queue.len()
    }

    pub fn answered(&self) -> bool {
        self.picked.is_some()
            || self.dont_know
            || self.typed.is_some()
            || self.ordered.is_some()
            || self.grade.is_some()
    }

    /// Whether the answer shown took help: a hint, or a memory card half remembered.
    pub fn helped(&self) -> bool {
        self.hinted || self.grade == Some(mnemo_core::palace::Grade::Half)
    }

    /// Whether the current check was answered right (a misspelt blank counts).
    pub fn was_right(&self) -> bool {
        use mnemo_core::checks::Check;
        match (&self.check, self.picked, &self.typed) {
            (Check::Choice(q), Some(k), _) => q.is_right(k),
            (Check::Blank(b), _, Some(Some(t))) => b.grade(t).counts(),
            (Check::Order(o), _, _) => self.ordered.as_ref().is_some_and(|k| o.is_right(k)),
            // A memory card is marked by the learner: half counts, as a hinted answer does.
            (Check::Flash(_), _, _) => {
                matches!(self.grade, Some(g) if g != mnemo_core::palace::Grade::Missed)
            }
            _ => false,
        }
    }

    pub fn next(&mut self, deck: &mnemo_core::checks::Deck, now: u64) {
        self.at += 1;
        self.show(deck, now);
    }

    /// Stops asking deck card `card` in this review: later tries go, and when the check
    /// shown is it and not answered yet, it goes too (from the count) and the next shows.
    pub fn drop_card(&mut self, card: usize, deck: &mnemo_core::checks::Deck, now: u64) {
        let keep_shown = self.answered();
        let from = if keep_shown { self.at + 1 } else { self.at };
        let mut k = from;
        while k < self.queue.len() {
            if self.queue[k] == card {
                self.queue.remove(k);
                if k < self.first {
                    self.first -= 1;
                }
            } else {
                k += 1;
            }
        }
        if !keep_shown {
            self.show(deck, now);
        }
    }

    /// Shows the check at `at` afresh.
    pub fn show(&mut self, deck: &mnemo_core::checks::Deck, now: u64) {
        self.picked = None;
        self.typed = None;
        self.ordered = None;
        self.sure = None;
        self.dont_know = false;
        self.hinted = false;
        self.turned = false;
        self.grade = None;
        self.hunch = None;
        if let Some(c) = self.card().and_then(|i| deck.cards.get(i)) {
            (self.check, self.fresh) = Self::shown(c, now.wrapping_add(self.at as u64));
        }
    }

    /// What the learner asks Mnemo about a check they just answered: why their answer was
    /// right (**Explain my answer**, after a right one), or help with one they missed.
    pub fn ask_about(&self) -> Option<String> {
        use mnemo_core::checks::Check;
        if self.was_right() {
            return self.explain_right();
        }
        let sure = if self.sure == Some(mnemo_core::quiz::Sure::Sure) {
            " I was sure of it."
        } else {
            ""
        };
        match (&self.check, self.picked, &self.typed) {
            (Check::Choice(q), None, _) if self.dont_know => Some(format!(
                "I didn't know a quick check in my review: “{}” (the answer is “{}”). Can you \
help me understand it?",
                q.question, q.options[q.answer].text
            )),
            (Check::Choice(q), Some(k), _) => Some(format!(
                "I got a quick check wrong in my review: “{}” I picked “{}”, but the answer is “{}”.\
{sure} Can you explain it another way?",
                q.question, q.options[k].text, q.options[q.answer].text
            )),
            (Check::Blank(b), _, Some(Some(t))) => Some(format!(
                "I got a fill-in-the-blank wrong in my review: “{}” I wrote “{t}”, but the answer \
is “{}”. Can you explain it another way?",
                b.prompt, b.answers[0]
            )),
            (Check::Blank(b), _, Some(None)) => Some(format!(
                "I couldn't fill in a blank in my review: “{}” (the answer is “{}”). Can you \
help me remember it?",
                b.prompt, b.answers[0]
            )),
            (Check::Flash(f), _, _) => Some(format!(
                "I couldn't remember one of my memory cards: “{}” (the answer is “{}”). Can \
you help me remember it?",
                f.front, f.back
            )),
            (Check::Order(o), _, _) => {
                let given = self.ordered.as_ref()?;
                let names = |k: &[usize]| {
                    k.iter()
                        .map(|&i| o.steps[i].as_str())
                        .collect::<Vec<_>>()
                        .join(" → ")
                };
                let right: Vec<usize> = (0..o.steps.len()).collect();
                Some(format!(
                    "I got the order wrong in my review: “{}” I put {}, but it is {}. Can you \
explain why it goes in that order?",
                    o.prompt,
                    names(given),
                    names(&right)
                ))
            }
            _ => None,
        }
    }

    /// Asking why a right answer is right (and, for a quick check, why the others are
    /// wrong): a right answer can be half a guess, and the reason is what lasts. None for a
    /// memory card, which the learner marks themselves.
    pub fn explain_right(&self) -> Option<String> {
        use mnemo_core::checks::Check;
        let guessed = if self.sure == Some(mnemo_core::quiz::Sure::Guessing) {
            " I was guessing."
        } else {
            ""
        };
        match (&self.check, self.picked, &self.typed) {
            (Check::Choice(q), Some(k), _) => Some(format!(
                "Explain my answer: in my review, “{}” I picked “{}”, which is right.{guessed} \
Why is it right, and why are the other options wrong?",
                q.question, q.options[k].text
            )),
            (Check::Blank(b), _, Some(Some(t))) => Some(format!(
                "Explain my answer: in my review, “{}” I wrote “{t}”, which is right.{guessed} \
Why is that the answer?",
                b.prompt
            )),
            (Check::Order(o), _, _) => Some(format!(
                "Explain my answer: in my review I put “{}” in the right order: {}. Why does \
it have to go in that order?",
                o.prompt,
                o.steps.join(" → ")
            )),
            _ => None,
        }
    }
}

/// The ideas a review made solid or mastered, in one line; `None` when there were none.
/// Positive feedback on real progress (an answer from memory a day later) is what keeps
/// people wanting to come back, unlike a reward for showing up.
pub fn grown_words(grown: &[(String, &str)]) -> Option<String> {
    let (first, rest) = grown.split_first()?;
    let one = |(n, s): &(String, &str)| format!("“{n}” is now {s}");
    Some(match rest.len() {
        0 => format!(
            "{}: you remembered it a day or more after learning it.",
            one(first)
        ),
        _ => {
            let mut all: Vec<String> = grown.iter().map(one).collect();
            let last = all.pop().unwrap_or_default();
            format!(
                "{} and {last}: you remembered them a day or more after learning them.",
                all.join(", ")
            )
        }
    })
}

/// The last line of a finished review: whether that was everything due, and when the
/// next comes back. A session with a clear end, rather than an endless queue.
pub fn done_words(left: usize, objects: usize, next: Option<u64>, now: u64) -> String {
    use mnemo_core::palace::DAY;
    if left == 0 && objects > 0 {
        return format!(
            "That's every card due. {objects} memory palace object{} {} due too: walk the \
palace when you're ready.",
            if objects == 1 { "" } else { "s" },
            if objects == 1 { "is" } else { "are" }
        );
    }
    if left > 0 {
        return format!(
            "{left} more {} due. Take a break first, or start another review when you're ready.",
            if left == 1 { "is" } else { "are" }
        );
    }
    match next {
        Some(t) if t.saturating_sub(now) <= 2 * 60 * 60 => {
            "That's everything due for now. The ones to try again come back in about an hour."
                .to_string()
        }
        Some(t) if t.saturating_sub(now) < DAY / 2 => {
            "That's everything due for now. A few come back later today.".to_string()
        }
        Some(t) => format!(
            "That's everything due. You're done for today: the next review is {}.",
            mnemo_core::stats::due_words(t, now)
        ),
        None => "That's everything due. You're done for today.".to_string(),
    }
}

/// When a finished review's checks come back: ones still missed in an hour, ones missed
/// and then got right on another try (`relearnt`) the next day, ones answered after a hint
/// at the same gap (they have to be got without it to move on), the rest later.
pub fn review_finish_note(total: usize, right: usize, helped: usize, relearnt: usize) -> String {
    let missed = total - right;
    let still = missed.saturating_sub(relearnt);
    let clean = right - helped;
    if missed == 0 && helped == 0 {
        return "Each comes back a little later next time, so it sticks.".to_string();
    }
    let the = |n: usize| if n == 1 { ("one", "s") } else { ("ones", "") };
    let mut parts = Vec::new();
    if still > 0 {
        let (w, s) = the(still);
        parts.push(if relearnt > 0 {
            format!("the {w} still missed come{s} back in an hour")
        } else {
            format!("the {w} you missed come{s} back in an hour")
        });
    }
    if relearnt > 0 {
        let (w, s) = the(relearnt);
        parts.push(format!(
            "the {w} you got on another try come{s} back tomorrow"
        ));
    }
    if helped > 0 {
        let (w, s) = the(helped);
        parts.push(format!(
            "the {w} you needed a hint for come{s} back at the same gap, to try without it"
        ));
    }
    if clean > 0 {
        let who = if clean == 1 { "other" } else { "others" };
        parts.push(format!("the {who} a little later each time"));
    }
    let mut note = parts.join("; ");
    if let Some(first) = note.get(..1) {
        note.replace_range(..1, &first.to_uppercase());
    }
    note + "."
}

/// "s" unless there is exactly one.
fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn review(total: usize, at: usize, right: usize, helped: usize) -> Review {
        let blank = mnemo_core::blank::parse_block(
            r#"{"prompt": "The cam turns at ___ speed.", "answers": ["half"]}"#,
        )
        .unwrap();
        Review {
            queue: (0..total).collect(),
            at,
            first: total,
            check: mnemo_core::checks::Check::Blank(blank),
            fresh: false,
            picked: None,
            typed: None,
            ordered: None,
            sure: None,
            dont_know: false,
            hinted: false,
            turned: false,
            grade: None,
            what: "quick check",
            right,
            helped,
            relearnt: 0,
            hard: Vec::new(),
            grown: Vec::new(),
            hunch: None,
        }
    }

    #[test]
    fn a_hard_card_asks_for_another_way_with_its_answer() {
        use mnemo_core::checks::{Deck, Outcome};
        use mnemo_core::palace::DAY;
        let blank = mnemo_core::blank::parse_block(
            r#"{"prompt": "The cam turns at ___ speed.", "answers": ["half"]}"#,
        )
        .unwrap();
        let mut d = Deck::default();
        let i = d.add(
            mnemo_core::checks::Check::Blank(blank),
            None,
            "Cam speed",
            Outcome::Right,
            0,
        );
        assert_eq!(rescue_message(&d.cards[i]), None);
        for day in 1..=4 {
            d.record(i, Outcome::Missed, day * DAY);
        }
        let ask = rescue_message(&d.cards[i]).unwrap();
        assert!(ask.starts_with("I keep missing this in my reviews: “The cam turns at ___ speed.”"));
        assert!(ask.contains("(the answer is “half”)"));
        assert!(ask.contains("Teach “Cam speed” again, a different way"));
    }

    /// Finished, or left after the last answer, reads as a whole review; left earlier, it
    /// says how many are still due. Hinted rights are counted.
    #[test]
    fn review_summary_counts_what_was_done() {
        assert_eq!(
            review_summary(&review(1, 1, 1, 0), 1),
            (
                "Reviewed 1 quick check".to_string(),
                vec!["1 of 1 right".to_string()]
            )
        );
        assert_eq!(
            review_summary(&review(3, 2, 2, 1), 3),
            (
                "Reviewed 3 quick checks".to_string(),
                vec!["2 of 3 right".to_string(), "1 after a hint".to_string()]
            )
        );
        assert_eq!(
            review_summary(&review(3, 0, 1, 0), 1),
            (
                "Reviewed 1 of 3 quick checks".to_string(),
                vec![
                    "1 of 1 right".to_string(),
                    "Stopped part-way: 2 still due for next time".to_string()
                ]
            )
        );
    }

    /// A missed check comes back at the end of the review until it is right once, and at
    /// most three times in all; second tries are counted apart from the score.
    #[test]
    fn a_missed_check_comes_back_until_it_is_right() {
        let mut r = review(3, 0, 0, 0);
        r.count(false, false);
        assert_eq!(r.queue, [0, 1, 2, 0]);
        assert!(r.comes_back() && !r.retry());
        r.at = 1;
        r.count(true, false);
        r.at = 2;
        r.count(true, true);
        assert_eq!((r.right, r.helped, r.queue.len()), (2, 1, 4));
        assert!(!r.comes_back());
        // The second try: missed again, so once more; then it is left for later.
        r.at = 3;
        assert!(r.retry());
        assert_eq!(r.done(), 3, "every check has had its first try");
        r.count(false, false);
        assert_eq!(r.queue, [0, 1, 2, 0, 0]);
        r.at = 4;
        r.count(false, false);
        assert_eq!(r.queue.len(), 5, "asked three times at most");
        assert!(!r.comes_back());
        assert_eq!(
            (r.right, r.relearnt),
            (2, 0),
            "second tries don't change the score"
        );
        r.at = 5;
        assert!(r.finished());

        // Right on the second try: counted as relearnt, and not asked again.
        let mut r = review(2, 0, 0, 0);
        r.count(false, false);
        r.at = 1;
        r.count(false, false);
        assert_eq!(r.queue, [0, 1, 0, 1]);
        r.at = 2;
        r.count(true, false);
        r.at = 3;
        r.count(true, true);
        assert_eq!((r.right, r.helped, r.relearnt, r.queue.len()), (0, 0, 2, 4));
        assert_eq!(
            review_summary(&r, r.first),
            (
                "Reviewed 2 quick checks".to_string(),
                vec![
                    "0 of 2 right".to_string(),
                    "2 right on another try".to_string()
                ]
            )
        );
        // Left during the second tries, it still reads as a whole review.
        r.at = 2;
        assert_eq!(r.done(), 2);
    }

    /// A reported check leaves the review: shown and unanswered, it goes from the count
    /// and the next one shows; answered, only its later tries go.
    #[test]
    fn a_reported_check_leaves_the_review() {
        let deck = mnemo_core::checks::Deck::default();
        let mut r = review(3, 0, 0, 0);
        r.count(false, false);
        assert_eq!(r.queue, [0, 1, 2, 0]);
        r.at = 1;
        r.drop_card(1, &deck, 0);
        assert_eq!((r.queue.clone(), r.first, r.at), (vec![0, 2, 0], 2, 1));
        r.picked = Some(0);
        assert!(r.answered());
        r.at = 0;
        r.drop_card(0, &deck, 0);
        assert_eq!(
            (r.queue.clone(), r.first),
            (vec![0, 2], 2),
            "its retry goes"
        );
    }
}
