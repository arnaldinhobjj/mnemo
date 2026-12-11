//! Mixed practice (interleaving): a few quick checks on ideas from different lessons, in a
//! mixed order, without saying which idea each question is about. Telling the ideas
//! apart is part of the practice, and mixing them makes learning last longer than doing
//! one topic at a time.
//!
//! The request is an ordinary message with a heading line ("Mixed practice · 3 ideas");
//! each check Claude asks is a normal ```` ```quiz ```` block, recorded as usual against
//! the concept its teaching block names.

use crate::mastery::{Concept, Concepts, Status};

/// How a mixed-practice message starts.
pub const HEADING: &str = "Mixed practice · ";

/// Ideas in one practice.
pub const SIZE: usize = 3;

/// Ideas seen this recently are left out: practice should need a little remembering.
pub const RESTED: u64 = 3600;

/// Up to [`SIZE`] ideas to practise: shaky first, then landed ones (an answer from memory
/// is what proves them), then fading, then solid ones seen longest ago, then mastered;
/// ideas from different lessons before a second from the same one. Empty when fewer than
/// two ideas qualify (nothing to mix).
pub fn pick(concepts: &Concepts, now: u64) -> Vec<&Concept> {
    let rank = |c: &Concept| match c.status() {
        Status::Shaky => 0,
        Status::Landed => 1,
        _ if c.fading(now) => 2,
        Status::Solid => 3,
        Status::Mastered => 4,
        Status::Learning => 5,
    };
    let mut pool: Vec<&Concept> = concepts
        .by_recent()
        .into_iter()
        .filter(|c| !c.seen.is_empty() && now.saturating_sub(c.last) >= RESTED)
        .filter(|c| c.status() != Status::Learning)
        .collect();
    pool.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.last.cmp(&b.last)));
    let mut out: Vec<&Concept> = Vec::new();
    // First pass: one per lesson; second: fill up.
    for c in &pool {
        if out.len() < SIZE && !out.iter().any(|o| o.chat.is_some() && o.chat == c.chat) {
            out.push(c);
        }
    }
    for c in &pool {
        if out.len() < SIZE && !out.iter().any(|o| std::ptr::eq(*o, *c)) {
            out.push(c);
        }
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

/// The learner's message asking to practise `ideas`.
pub fn message(ideas: &[&str]) -> String {
    format!(
        "{HEADING}{} ideas\n\nGive me a short mixed practice on ideas from different \
lessons: {}. One quick check at a time, in a mixed order, without telling me which idea \
each question is about. After each answer, a line or two on why, then the next.",
        ideas.len(),
        ideas.join("; ")
    )
}

/// The count line ("3 ideas") and the rest, if `message` asks for mixed practice.
pub fn read(message: &str) -> Option<(&str, &str)> {
    let rest = message.strip_prefix(HEADING)?;
    let (count, body) = rest.split_once('\n').unwrap_or((rest, ""));
    Some((count.trim(), body.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mastery::Evidence;
    use crate::teaching::Signal;

    const DAY: u64 = crate::palace::DAY;

    fn right() -> Option<Evidence> {
        Some(Evidence::Check {
            right: true,
            guessed: false,
            helped: false,
            sure: false,
        })
    }

    #[test]
    fn mixes_lessons_and_puts_weak_ideas_first() {
        let now = 60 * DAY;
        let mut cs = Concepts::default();
        assert!(pick(&cs, now).is_empty());
        // Lesson a: two landed ideas; lesson b: one shaky; lesson c: one still learning;
        // lesson e: one solid (right again a day after its lesson).
        cs.record("A1", Some("a"), right(), now - 5 * DAY);
        cs.record("A2", Some("a"), right(), now - 9 * DAY);
        cs.record("E1", Some("e"), right(), now - 20 * DAY);
        cs.record("E1", Some("e"), right(), now - 19 * DAY);
        assert_eq!(cs.get("E1").unwrap().status(), Status::Solid);
        cs.record("B1", Some("b"), right(), now - 2 * DAY);
        cs.record(
            "B1",
            Some("b"),
            Evidence::taught(Signal::Confused),
            now - 2 * DAY,
        );
        cs.record(
            "C1",
            Some("c"),
            Evidence::taught(Signal::Confused),
            now - DAY,
        );
        cs.record("Fresh", Some("d"), right(), now - 60);
        let names: Vec<&str> = pick(&cs, now).iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            ["B1", "A2", "E1"],
            "shaky, then landed, then solid; one per lesson first"
        );
        let m = message(&names);
        assert!(m.starts_with("Mixed practice · 3 ideas\n\nGive me a short mixed practice"));
        assert!(m.contains("B1; A2; E1"));
        assert_eq!(read(&m).unwrap().0, "3 ideas");
        // One idea is nothing to mix.
        let mut one = Concepts::default();
        one.record("Only", Some("a"), right(), now - DAY);
        assert!(pick(&one, now).is_empty());
    }
}
