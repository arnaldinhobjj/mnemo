//! A spoken recap (to-do item 18): a short two-voice conversation going back over a
//! lesson, played with the speaking voices on this computer, so it costs nothing to listen
//! to and needs no internet once written. Mnemo asks the questions a learner would and
//! the second voice answers, so the recap is retrieval in another form rather than the
//! lesson read out again.
//!
//! Claude writes it as a ```` ```recap ```` block; the learner asks for one with
//! [`request`], naming what to focus on if they like.

use serde::Deserialize;

/// Most lines in a recap.
pub const MAX_LINES: usize = 24;

/// Longest line kept, in characters.
pub const MAX_LINE: usize = 400;

/// How a learner message asking for a recap begins (the mock matches it).
pub const ASK: &str = "Make a spoken recap of this lesson";

/// Who says a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voice {
    /// Mnemo, who leads and asks.
    Host,
    /// The second voice, who answers and wonders.
    Guest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub voice: Voice,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recap {
    pub title: String,
    pub lines: Vec<Line>,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    title: String,
    #[serde(default)]
    lines: Vec<RawLine>,
}

#[derive(Deserialize)]
struct RawLine {
    #[serde(default)]
    who: String,
    #[serde(default)]
    text: String,
}

/// Reads a ```` ```recap ```` block: `{"title": "...", "lines": [{"who": "A", "text":
/// "..."}]}`, where `who` is `A` (Mnemo) or `B` (the second voice). Empty lines are
/// dropped; `None` unless both voices speak.
pub fn parse_block(json: &str) -> Option<Recap> {
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let lines: Vec<Line> = raw
        .lines
        .into_iter()
        .filter_map(|l| {
            let text: String = l
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(MAX_LINE)
                .collect();
            let voice = match l.who.trim().to_ascii_uppercase().as_str() {
                "A" | "MNEMO" | "HOST" => Voice::Host,
                "B" | "GUEST" => Voice::Guest,
                _ => return None,
            };
            (!text.is_empty()).then_some(Line { voice, text })
        })
        .take(MAX_LINES)
        .collect();
    let both = lines.iter().any(|l| l.voice == Voice::Host)
        && lines.iter().any(|l| l.voice == Voice::Guest);
    both.then(|| Recap {
        title: raw.title.split_whitespace().collect::<Vec<_>>().join(" "),
        lines,
    })
}

/// The learner's message asking for a recap, on `focus` when one is given.
pub fn request(focus: &str) -> String {
    let focus = focus.split_whitespace().collect::<Vec<_>>().join(" ");
    if focus.is_empty() {
        format!("{ASK}.")
    } else {
        format!("{ASK}, focusing on {focus}.")
    }
}

impl Recap {
    /// About how long it takes to say, in seconds (three words a second).
    pub fn seconds(&self) -> usize {
        let words: usize = self
            .lines
            .iter()
            .map(|l| l.text.split_whitespace().count())
            .sum();
        words.div_ceil(3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recap_needs_both_voices() {
        let r = parse_block(
            r#"{"title": " Engines  recap", "lines": [
                {"who": "A", "text": "So, why  half speed?"},
                {"who": "b", "text": "Each valve opens once per cycle."},
                {"who": "C", "text": "Dropped: nobody."},
                {"who": "A", "text": "   "}
            ]}"#,
        )
        .unwrap();
        assert_eq!(r.title, "Engines recap");
        assert_eq!(r.lines.len(), 2);
        assert_eq!(r.lines[0].text, "So, why half speed?");
        assert_eq!(r.lines[1].voice, Voice::Guest);
        assert_eq!(r.seconds(), 4);
        assert_eq!(
            parse_block(r#"{"lines": [{"who": "A", "text": "Alone"}]}"#),
            None
        );
        assert_eq!(request(""), "Make a spoken recap of this lesson.");
        assert_eq!(
            request(" the  firing order "),
            "Make a spoken recap of this lesson, focusing on the firing order."
        );
    }
}
