//! Check questions you answer with one click. A lesson can end with a ```` ```quiz ````
//! block: a question, two to five options with one right, and for each option one sentence
//! saying why it is right or which misconception it shows. The chat shows it as a card;
//! picking an option marks it at once and sends "My answer: “…”" as the learner's message,
//! so Claude can follow up on the exact misconception (or move on).
//!
//! What was picked is not stored separately: it is the learner's next message.

use serde::Deserialize;

/// One option of a quiz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub text: String,
    /// Why it is right, or the misconception it shows.
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quiz {
    pub question: String,
    pub options: Vec<Choice>,
    /// Index of the right option.
    pub answer: usize,
}

/// Fewest and most options a quiz may have.
pub const MIN_OPTIONS: usize = 2;
pub const MAX_OPTIONS: usize = 5;

/// How a quiz answer starts in the learner's message.
pub const ANSWER_PREFIX: &str = "My answer: ";

fn clean(s: &str, max: usize) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

/// Reads the JSON in a ```` ```quiz ```` block. `None` unless it has a question, 2 to 5
/// distinct non-empty options and a right answer among them.
pub fn parse_block(json: &str) -> Option<Quiz> {
    #[derive(Deserialize)]
    struct RawChoice {
        text: String,
        #[serde(default)]
        why: String,
    }
    #[derive(Deserialize)]
    struct Raw {
        question: String,
        options: Vec<RawChoice>,
        answer: usize,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let question = clean(&raw.question, 300);
    let options: Vec<Choice> = raw
        .options
        .iter()
        .map(|c| Choice {
            text: clean(&c.text, 160),
            why: clean(&c.why, 300),
        })
        .collect();
    let distinct = options.iter().enumerate().all(|(i, a)| {
        options[..i]
            .iter()
            .all(|b| !b.text.eq_ignore_ascii_case(&a.text))
    });
    (!question.is_empty()
        && (MIN_OPTIONS..=MAX_OPTIONS).contains(&options.len())
        && options.iter().all(|c| !c.text.is_empty())
        && distinct
        && raw.answer < options.len())
    .then_some(Quiz {
        question,
        options,
        answer: raw.answer,
    })
}

impl Quiz {
    /// The learner's message for picking option `i`.
    pub fn answer_message(&self, i: usize) -> String {
        format!("{ANSWER_PREFIX}“{}”", self.options[i].text)
    }

    /// Which option a learner's message picked, if it is an answer to this quiz.
    pub fn chosen(&self, message: &str) -> Option<usize> {
        let picked = message
            .trim()
            .strip_prefix(ANSWER_PREFIX)?
            .trim()
            .trim_start_matches('“')
            .trim_end_matches('”');
        self.options
            .iter()
            .position(|c| c.text.eq_ignore_ascii_case(picked.trim()))
    }

    pub fn is_right(&self, i: usize) -> bool {
        i == self.answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: &str = r#"{"question": "Why does the cam turn at half speed?",
        "options": [
          {"text": "Each valve opens once per cycle, which takes two crank turns", "why": "Right: one cycle, two turns."},
          {"text": "To save fuel", "why": "Speed doesn't change fuel use here."},
          {"text": "Because the cam is lighter", "why": "Weight doesn't set its speed; the gears do."}
        ], "answer": 0}"#;

    #[test]
    fn reads_and_checks_the_block() {
        let q = parse_block(BLOCK).unwrap();
        assert_eq!(q.options.len(), 3);
        assert!(q.is_right(0) && !q.is_right(2));
        assert_eq!(q.options[1].why, "Speed doesn't change fuel use here.");
        // Out-of-range answer, one option, duplicate options and an empty question fail.
        assert!(parse_block(&BLOCK.replace("\"answer\": 0", "\"answer\": 3")).is_none());
        assert!(
            parse_block(r#"{"question": "Q", "options": [{"text": "A"}], "answer": 0}"#).is_none()
        );
        assert!(parse_block(
            r#"{"question": "Q", "options": [{"text": "A"}, {"text": "a"}], "answer": 0}"#
        )
        .is_none());
        assert!(parse_block(
            r#"{"question": " ", "options": [{"text": "A"}, {"text": "B"}], "answer": 1}"#
        )
        .is_none());
        assert!(parse_block("not json").is_none());
    }

    #[test]
    fn an_answer_round_trips_through_the_message() {
        let q = parse_block(BLOCK).unwrap();
        let m = q.answer_message(2);
        assert_eq!(m, "My answer: “Because the cam is lighter”");
        assert_eq!(q.chosen(&m), Some(2));
        assert_eq!(q.chosen("my answer is the first one"), None);
        assert_eq!(q.chosen("My answer: “Something else”"), None);
    }
}
