//! Using an idea somewhere new. Being right about an idea in the setting it was taught in
//! does not show that the learner would think of it anywhere else, and usually they don't
//! (`docs/research/how-the-brain-keeps-what-it-learns.md`). So once an idea is solid Mnemo
//! can set a problem from a situation the learner hasn't met it in, without saying which
//! idea it needs: spotting that is half the practice. The hint ladder is the cue ladder:
//! first "something you have learnt helps here", then the idea's name.
//!
//! The request is an ordinary message with a heading line that names no idea. Claude
//! grades the answer with a ```` ```transfer ```` block, kept on the idea as a [`Use`].
//! A try that fails is never held against the idea: knowing something and thinking of it
//! somewhere new are different things, and only the first is what its status says.

use serde::{Deserialize, Serialize};

use crate::feedback::parse_level;
use crate::mastery::{BackLevel, Concept, Concepts, Status, REVISIT_AFTER};

/// How a new-situation request starts.
pub const HEADING: &str = "New situation · ";

/// New situations to use an idea in, unaided, before Mnemo stops offering it. A judgement
/// (more than one, so it isn't luck), not a number the research gives.
pub const PLACES: usize = 3;

/// Most uses kept per idea (the oldest goes first).
pub const KEEP_USES: usize = 12;

/// One try at using an idea in a situation the learner hadn't met it in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Use {
    pub at: u64,
    /// The situation in a few words ("A queue at an airport").
    pub situation: String,
    pub level: BackLevel,
    /// Hints taken first: from the second on, the idea was named.
    #[serde(default)]
    pub hints: usize,
}

impl Use {
    /// The idea was spotted and used right with no hint at all.
    pub fn alone(&self) -> bool {
        self.level == BackLevel::Solid && self.hints == 0
    }

    /// How it went, in a few words.
    pub fn words(&self) -> &'static str {
        match (self.level, self.hints) {
            (BackLevel::Solid, 0) => "on your own",
            (BackLevel::Solid, _) => "after a hint",
            (BackLevel::Partial, _) => "partly",
            (BackLevel::NotYet, _) => "not yet",
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// How many different situations the idea was used in unaided.
pub fn places(c: &Concept) -> usize {
    let mut seen: Vec<&str> = Vec::new();
    for u in c.uses.iter().filter(|u| u.alone()) {
        if !seen.iter().any(|s| same(s, &u.situation)) {
            seen.push(&u.situation);
        }
    }
    seen.len()
}

/// The ideas ready for a new situation: solid or mastered, not seen for
/// [`REVISIT_AFTER`], and not yet used in [`PLACES`] of them. The one used least comes
/// first, then the one not seen for longest.
pub fn ready(concepts: &Concepts, now: u64) -> Vec<&Concept> {
    let mut out: Vec<&Concept> = concepts
        .concepts
        .values()
        .filter(|c| c.status() >= Status::Solid)
        .filter(|c| now.saturating_sub(c.last) >= REVISIT_AFTER)
        .filter(|c| places(c) < PLACES)
        .collect();
    out.sort_by_key(|c| (places(c), c.last));
    out
}

/// The learner's message asking for one. It names no idea, since the chat shows it.
pub fn message() -> String {
    format!(
        "{HEADING}one of my solid ideas\n\nGive me a problem from somewhere I haven't met \
the idea, and don't tell me which idea it needs: I want to spot it myself."
    )
}

/// The rest of the heading line and the text, if `message` asks for a new situation.
pub fn read(message: &str) -> Option<(&str, &str)> {
    let rest = message.strip_prefix(HEADING)?;
    let (what, body) = rest.split_once('\n').unwrap_or((rest, ""));
    Some((what.trim(), body.trim()))
}

/// What Claude is told when the learner asks: which idea to set the problem on, and the
/// situations to stay away from.
pub fn context(idea: Option<&Concept>) -> String {
    let Some(c) = idea else {
        return "The learner asked for a new situation, but none of their ideas is ready for \
one (an idea must be solid and rested since it was last seen). Say so in a sentence and \
offer to go over an idea instead; set no problem."
            .to_string();
    };
    let mut out = format!(
        "The idea for this new situation is “{}”. The learner has not been told: do not name \
it, and do not say that you are keeping it back.",
        c.name
    );
    if !c.uses.is_empty() {
        let used: Vec<&str> = c.uses.iter().map(|u| u.situation.as_str()).collect();
        out.push_str(&format!(
            " They have already met it in: {}. Choose somewhere different.",
            used.join("; ")
        ));
    }
    out
}

/// Claude's grading of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graded {
    pub concept: String,
    pub situation: String,
    pub level: BackLevel,
    /// What the situation and the lesson have in common.
    pub shared: String,
}

/// Reads the JSON in a ```` ```transfer ```` block: `{"concept", "situation", "level",
/// "shared"}`. `None` without a concept, a situation or a known level.
pub fn parse_block(json: &str) -> Option<Graded> {
    #[derive(Deserialize)]
    struct Raw {
        concept: String,
        situation: String,
        level: String,
        #[serde(default)]
        shared: String,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let clean = |s: &str, max: usize| -> String {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(max)
            .collect()
    };
    let (concept, situation) = (clean(&raw.concept, 80), clean(&raw.situation, 60));
    (!concept.is_empty() && !situation.is_empty()).then_some(())?;
    Some(Graded {
        concept,
        situation,
        level: parse_level(&raw.level)?.into(),
        shared: clean(&raw.shared, 240),
    })
}

impl Concepts {
    /// Keeps a try at using idea `name` somewhere new. Returns whether the idea is known.
    pub fn record_use(&mut self, name: &str, used: Use) -> bool {
        let Some(c) = self.get_mut(name) else {
            return false;
        };
        c.uses.push(used);
        if c.uses.len() > KEEP_USES {
            c.uses.remove(0);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mastery::Evidence;

    const DAY: u64 = crate::palace::DAY;
    const T0: u64 = 1_000_000;

    fn solid(cs: &mut Concepts, name: &str, at: u64) {
        cs.record(name, None, None, at);
        cs.explained(name, at);
        cs.record(
            name,
            None,
            Some(Evidence::Check {
                right: true,
                guessed: false,
                helped: false,
                sure: false,
            }),
            at + DAY,
        );
        assert_eq!(cs.get(name).unwrap().status(), Status::Solid);
    }

    fn used(situation: &str, level: BackLevel, hints: usize) -> Use {
        Use {
            at: T0,
            situation: situation.into(),
            level,
            hints,
        }
    }

    #[test]
    fn the_request_names_no_idea_and_round_trips() {
        let (what, body) = read(&message())
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .unwrap();
        assert_eq!(what, "one of my solid ideas");
        assert!(body.starts_with("Give me a problem"));
        assert!(read("Refresher · Cam").is_none());
        assert!(crate::chat::headed(&message()));
    }

    #[test]
    fn offers_rested_solid_ideas_until_used_in_enough_places() {
        let mut cs = Concepts::default();
        solid(&mut cs, "A", T0);
        solid(&mut cs, "B", T0 + 100);
        cs.record("New", None, None, T0);
        let now = T0 + 3 * DAY;
        let names = |cs: &Concepts, now| -> Vec<String> {
            ready(cs, now).iter().map(|c| c.name.clone()).collect()
        };
        assert_eq!(names(&cs, now), ["A", "B"], "longest unseen first");
        assert!(names(&cs, T0 + DAY + 200).is_empty(), "just seen");
        cs.record_use("a", used("Bakery", BackLevel::Solid, 0));
        assert_eq!(names(&cs, now), ["B", "A"], "least used first");
        // Hinted, failed and repeated situations don't count as new places.
        cs.record_use("A", used("Harbour", BackLevel::Solid, 1));
        cs.record_use("A", used("Farm", BackLevel::NotYet, 0));
        cs.record_use("A", used("bakery", BackLevel::Solid, 0));
        assert_eq!(places(cs.get("A").unwrap()), 1);
        cs.record_use("A", used("Clock", BackLevel::Solid, 0));
        cs.record_use("A", used("Orchestra", BackLevel::Solid, 0));
        assert_eq!(names(&cs, now), ["B"], "used in three places");
        assert!(!cs.record_use("Unknown", used("X", BackLevel::Solid, 0)));
    }

    #[test]
    fn a_failed_try_leaves_the_status_alone_and_shows_in_the_history() {
        let mut cs = Concepts::default();
        solid(&mut cs, "A", T0);
        cs.record_use("A", used("Farm", BackLevel::NotYet, 2));
        let c = cs.get("A").unwrap();
        assert_eq!(c.status(), Status::Solid);
        assert!(c
            .history()
            .iter()
            .any(|e| e.what == "Used somewhere new (Farm): not yet" && e.sign == 0));
        let json = serde_json::to_string(&cs).unwrap();
        assert_eq!(serde_json::from_str::<Concepts>(&json).unwrap(), cs);
    }

    #[test]
    fn claude_is_told_the_idea_and_where_it_was_used() {
        let mut cs = Concepts::default();
        solid(&mut cs, "Half speed", T0);
        assert!(!context(cs.get("Half speed")).contains("already met"));
        cs.record_use("Half speed", used("Bakery", BackLevel::Partial, 0));
        let told = context(cs.get("Half speed"));
        assert!(told.contains("“Half speed”") && told.contains("already met it in: Bakery"));
        assert!(context(None).contains("set no problem"));
    }

    #[test]
    fn reads_the_grading() {
        let g = parse_block(
            r#"{"concept": "Half speed", "situation": "A  music box", "level": "solid",
"shared": "One turn of the slow part for two of the fast one."}"#,
        )
        .unwrap();
        assert_eq!(
            (g.situation.as_str(), g.level),
            ("A music box", BackLevel::Solid)
        );
        assert!(parse_block(r#"{"concept": "", "situation": "x", "level": "solid"}"#).is_none());
        assert!(parse_block(r#"{"concept": "a", "situation": "x", "level": "?"}"#).is_none());
    }
}
