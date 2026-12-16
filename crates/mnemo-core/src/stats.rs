//! Review stats for the You tab: how much of what comes back is remembered, what is due
//! over the next weeks, and which days had a review.
//!
//! Worked out from the review deck and the review times [`crate::rhythm`] already reads,
//! so nothing new is saved. A card's answers are kept as totals, not one by one, so the
//! share remembered covers every answer, the lesson's first one included.

use crate::checks::Deck;
use crate::mastery::{Concepts, Status};
use crate::palace::DAY;

/// Days in the forecast, today first.
pub const FORECAST_DAYS: usize = 30;

/// Days in the calendar: four weeks, oldest first.
pub const CALENDAR_DAYS: usize = 28;

/// A card counts as settled once it was remembered this many times in a row: by then it
/// comes back weeks apart (the ladder's third step and up).
pub const SETTLED_STREAK: u32 = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeckStats {
    /// Answers given on cards that are in reviews.
    pub answers: u32,
    /// Of them, remembered (right, unaided).
    pub remembered: u32,
    /// Of them, half remembered (right after a hint, or "almost" on a memory card).
    pub half: u32,
    /// Cards in reviews.
    pub cards: usize,
    /// Of them, settled ([`SETTLED_STREAK`]).
    pub settled: usize,
    /// Hard cards, out of reviews until taught another way.
    pub hard: usize,
    /// Cards coming due on each of the next [`FORECAST_DAYS`] days; today's count holds
    /// the overdue ones too.
    pub forecast: Vec<usize>,
}

impl DeckStats {
    /// The share of answers remembered, in whole percent; `None` before any answer.
    pub fn remembered_percent(&self) -> Option<u32> {
        (self.answers > 0).then(|| (self.remembered * 100 + self.answers / 2) / self.answers)
    }

    /// The busiest day of the forecast.
    pub fn peak(&self) -> usize {
        self.forecast.iter().copied().max().unwrap_or(0)
    }

    /// Reviews due over the next week (today included).
    pub fn next_week(&self) -> usize {
        self.forecast.iter().take(7).sum()
    }

    /// One line on how much is remembered, for under the numbers.
    pub fn note(&self) -> String {
        match self.remembered_percent() {
            None => "Answer a few quick checks or memory cards and how much you remember \
shows here."
                .to_string(),
            Some(p) if p >= 85 => format!(
                "You remember {p}% of what comes back. Reviews that are nearly always right \
come back further apart, so this keeps the load small."
            ),
            Some(p) if p >= 70 => format!(
                "You remember {p}% of what comes back: about where spaced reviews work best."
            ),
            Some(p) => format!(
                "You remember {p}% of what comes back. Missed ones return sooner; reviewing \
on more days helps most."
            ),
        }
    }
}

/// The deck's stats at `now`.
pub fn deck(deck: &Deck, now: u64) -> DeckStats {
    let mut s = DeckStats {
        forecast: vec![0; FORECAST_DAYS],
        ..DeckStats::default()
    };
    for c in &deck.cards {
        if c.is_hard() {
            s.hard += 1;
        }
        if !c.asked_in_reviews() {
            continue;
        }
        s.cards += 1;
        s.answers += c.recall.tries;
        s.remembered += c.recall.remembered;
        s.half += c.recall.half;
        if c.recall.streak >= SETTLED_STREAK {
            s.settled += 1;
        }
        let day = if c.recall.due <= now {
            0
        } else {
            ((c.recall.due - now) / DAY) as usize
        };
        if let Some(n) = s.forecast.get_mut(day) {
            *n += 1;
        }
    }
    s
}

/// The last `n` days, oldest first (the last one is today): whether each had one of
/// `times`. Days are 24-hour windows counted back from now, as in [`crate::rhythm`].
pub fn days(times: &[u64], now: u64, n: usize) -> Vec<bool> {
    let mut days = vec![false; n];
    for &t in times {
        if t > now {
            continue;
        }
        let back = ((now - t) / DAY) as usize;
        if back < n {
            days[n - 1 - back] = true;
        }
    }
    days
}

/// When a review comes due, in words: "now", "within a day", "in 3 days".
pub fn due_words(due: u64, now: u64) -> String {
    if due <= now {
        return "now".to_string();
    }
    match (due - now).div_ceil(DAY) {
        1 => "within a day".to_string(),
        n => format!("in {n} days"),
    }
}

/// How far back the weekly recap looks.
pub const WEEK: u64 = 7 * DAY;

/// Moments of study further apart than this count as separate sittings.
pub const SITTING_GAP: u64 = 30 * 60;

/// Most names listed under each heading of the recap.
pub const RECAP_NAMES: usize = 5;

/// The last seven days at a glance, for the You tab: what was new, what was made solid,
/// how often the learner came back, and what is coming up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeekRecap {
    /// Ideas first taught this week, newest first.
    pub new: Vec<String>,
    /// Ideas that are solid or mastered now and were proved this week, newest first.
    pub solid: Vec<String>,
    /// Reviews answered from memory this week.
    pub reviews: usize,
    /// Days of the week with a review.
    pub review_days: usize,
    /// Separate sittings this week: moments with any answer or review, grouped when less
    /// than [`SITTING_GAP`] apart. Mnemo does not time how long the learner studies.
    pub sittings: usize,
    /// Reviews due over the next seven days.
    pub coming_up: usize,
}

impl WeekRecap {
    /// Nothing happened this week.
    pub fn is_quiet(&self) -> bool {
        self.new.is_empty() && self.solid.is_empty() && self.reviews == 0 && self.sittings == 0
    }

    /// One line that sums the week up, for under its heading.
    pub fn headline(&self) -> String {
        if self.is_quiet() {
            return match self.coming_up {
                0 => "A quiet week. Ask Mnemo about anything to start a new idea.".to_string(),
                n => format!(
                    "A quiet week. {n} {} waiting: a few minutes brings them back.",
                    plural(n, "review is", "reviews are")
                ),
            };
        }
        let mut parts = Vec::new();
        if !self.new.is_empty() {
            parts.push(format!(
                "{} new {}",
                self.new.len(),
                plural(self.new.len(), "idea", "ideas")
            ));
        }
        if !self.solid.is_empty() {
            parts.push(format!("{} made solid", self.solid.len()));
        }
        if self.reviews > 0 {
            parts.push(format!(
                "{} {} on {} {}",
                self.reviews,
                plural(self.reviews, "review", "reviews"),
                self.review_days,
                plural(self.review_days, "day", "days")
            ));
        }
        let joined = parts.join(", ");
        let mut first = joined.chars();
        let mut line = match first.next() {
            Some(c) => format!("{}{}.", c.to_uppercase(), first.as_str()),
            None => String::new(),
        };
        if self.sittings > 0 {
            line.push_str(&format!(
                " You studied in {} {}.",
                self.sittings,
                plural(self.sittings, "sitting", "sittings")
            ));
        }
        line
    }

    /// What is coming up, in words.
    pub fn ahead(&self) -> String {
        match self.coming_up {
            0 => "Nothing due over the next seven days.".to_string(),
            n => format!(
                "Coming up: {n} {} over the next seven days.",
                plural(n, "review", "reviews")
            ),
        }
    }
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 {
        one
    } else {
        many
    }
}

/// The week up to `now`. `review_times` are the moments reviewed from memory (as the
/// Coming back row reads them); `stats` gives what is due.
pub fn week(concepts: &Concepts, review_times: &[u64], stats: &DeckStats, now: u64) -> WeekRecap {
    let since = now.saturating_sub(WEEK);
    let recent = concepts.by_recent();
    let new = recent
        .iter()
        .filter(|c| c.first >= since && c.first <= now)
        .map(|c| c.name.clone())
        .collect();
    let solid = recent
        .iter()
        .filter(|c| c.status() >= Status::Solid && c.proved_since(since))
        .map(|c| c.name.clone())
        .collect();
    let week_reviews: Vec<u64> = review_times
        .iter()
        .copied()
        .filter(|&t| t >= since && t <= now)
        .collect();
    let review_days = days(&week_reviews, now, 7).iter().filter(|&&d| d).count();
    // Every moment of study: answers and explanations on ideas, and reviews.
    let mut moments: Vec<u64> = recent
        .iter()
        .flat_map(|c| c.seen.iter().map(|s| s.at).chain([c.first]))
        .chain(week_reviews.iter().copied())
        .filter(|&t| t >= since && t <= now)
        .collect();
    moments.sort_unstable();
    let sittings = moments
        .iter()
        .enumerate()
        .filter(|&(i, &t)| i == 0 || t - moments[i - 1] > SITTING_GAP)
        .count();
    WeekRecap {
        new,
        solid,
        reviews: week_reviews.len(),
        review_days,
        sittings,
        coming_up: stats.next_week(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::{Check, Outcome};
    use crate::quiz::{Choice, Quiz};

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
                    why: "Wrong.".into(),
                },
            ],
            answer: 0,
            variants: Vec::new(),
        })
    }

    #[test]
    fn stats_count_answers_and_forecast_due_days() {
        let now = 100 * DAY;
        let mut d = Deck::default();
        let a = d.add(quiz("A?"), None, "A", Outcome::Right, now - 10 * DAY);
        d.record(a, Outcome::Right, now - 9 * DAY);
        d.record(a, Outcome::Right, now - 5 * DAY);
        let b = d.add(quiz("B?"), None, "B", Outcome::Missed, now - DAY);
        d.record(b, Outcome::Helped, now - DAY / 2);
        let c = d.add(quiz("C?"), None, "C", Outcome::Right, now);
        let s = deck(&d, now);
        assert_eq!((s.answers, s.remembered, s.half), (6, 4, 1));
        assert_eq!(s.remembered_percent(), Some(67));
        assert_eq!((s.cards, s.settled, s.hard), (3, 1, 0));
        assert_eq!(s.forecast.len(), FORECAST_DAYS);
        // Every card lands on the day it comes due.
        for i in [a, b, c] {
            let due = d.cards[i].recall.due;
            let day = if due <= now {
                0
            } else {
                ((due - now) / DAY) as usize
            };
            assert!(day >= FORECAST_DAYS || s.forecast[day] > 0, "card {i}");
        }
        assert_eq!(s.forecast.iter().sum::<usize>(), 3);
        assert!(s.note().contains("67%"));
        // Flagged cards leave the stats, and a hard one is counted as such.
        for day in 1..=4 {
            d.record(c, Outcome::Missed, now + day * DAY);
        }
        let s = deck(&d, now + 5 * DAY);
        assert_eq!((s.cards, s.hard), (2, 1));
        assert_eq!(deck(&Deck::default(), now).remembered_percent(), None);
    }

    #[test]
    fn due_words_read_like_speech() {
        assert_eq!(due_words(5, 10), "now");
        assert_eq!(due_words(10 + 60, 10), "within a day");
        assert_eq!(due_words(10 + 3 * DAY, 10), "in 3 days");
        assert_eq!(due_words(10 + 2 * DAY + 1, 10), "in 3 days");
    }

    #[test]
    fn days_mark_the_days_with_a_time() {
        let now = 50 * DAY;
        let d = days(
            &[now, now - DAY - 1, now - 27 * DAY, now - 40 * DAY, now + 5],
            now,
            28,
        );
        assert_eq!(d.len(), 28);
        assert!(d[27] && d[26] && d[0]);
        assert_eq!(d.iter().filter(|x| **x).count(), 3);
    }

    #[test]
    fn week_recap_counts_new_solid_reviews_and_sittings() {
        use crate::mastery::Evidence;
        let right = || {
            Some(Evidence::Check {
                right: true,
                guessed: false,
                helped: false,
                sure: false,
            })
        };
        let now = 100 * DAY;
        let mut cs = Concepts::default();
        // Taught last month, proved three days ago: made solid this week, not new.
        cs.record("Old idea", Some("a"), right(), now - 30 * DAY);
        cs.record("Old idea", Some("a"), right(), now - 3 * DAY);
        // Taught today, right in its lesson: new, only landed.
        cs.record("Fresh idea", Some("a"), right(), now - 600);
        // Taught two weeks ago and never seen since: neither.
        cs.record("Stale idea", Some("b"), right(), now - 14 * DAY);
        let stats = DeckStats {
            forecast: vec![2, 0, 1, 0, 0, 0, 0, 5],
            ..DeckStats::default()
        };
        let times = [
            now - 3 * DAY - 60,
            now - 3 * DAY - 30,
            now - DAY,
            now - 20 * DAY,
        ];
        let r = week(&cs, &times, &stats, now);
        assert_eq!(r.new, vec!["Fresh idea".to_string()]);
        assert_eq!(r.solid, vec!["Old idea".to_string()]);
        assert_eq!((r.reviews, r.review_days), (3, 2));
        // Three days ago (answer and two reviews together), yesterday, and today.
        assert_eq!(r.sittings, 3);
        assert_eq!(r.coming_up, 3);
        assert_eq!(
            r.headline(),
            "1 new idea, 1 made solid, 3 reviews on 2 days. You studied in 3 sittings."
        );
        assert_eq!(r.ahead(), "Coming up: 3 reviews over the next seven days.");
        let quiet = week(&Concepts::default(), &[], &DeckStats::default(), now);
        assert!(quiet.is_quiet());
        assert_eq!(quiet.ahead(), "Nothing due over the next seven days.");
    }
}
