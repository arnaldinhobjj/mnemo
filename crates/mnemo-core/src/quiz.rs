//! Check questions you answer with one click. A lesson can end with a ```` ```quiz ````
//! block: a question, two to five options with one right, and for each option one sentence
//! saying why it is right or which misconception it shows. The chat shows it as a card;
//! picking an option marks it at once and sends "My answer: “…”" as the learner's message,
//! so Claude can follow up on the exact misconception (or move on).
//!
//! What was picked is not stored separately: it is the learner's next message.

use serde::{Deserialize, Serialize};

/// One option of a quiz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub text: String,
    /// Why it is right, or the misconception it shows.
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// The learner's message for "I don't know yet" on a quick check: an honest gap, not a
/// wrong pick. It names no option, so `Quiz::chosen` reads nothing from it.
pub const DONT_KNOW: &str = "My answer: I don't know yet";

/// Whether a learner's message says they don't know a quick check's answer yet.
pub fn dont_know(message: &str) -> bool {
    message.trim() == DONT_KNOW
}

/// How sure the learner said they were before picking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sure {
    Sure,
    Guessing,
}

impl Sure {
    pub const ALL: [Sure; 2] = [Sure::Sure, Sure::Guessing];

    pub fn label(self) -> &'static str {
        match self {
            Sure::Sure => "Sure",
            Sure::Guessing => "Guessing",
        }
    }

    /// The end of the answer message: " · I'm sure" or " · just guessing".
    fn suffix(self) -> &'static str {
        match self {
            Sure::Sure => " · I'm sure",
            Sure::Guessing => " · just guessing",
        }
    }
}

/// How the answer message says how many options a hint ruled out: " · 1 ruled out".
const RULED_OUT: &str = " ruled out";

/// How many options the learner ruled out with hints before picking (0 if none).
pub fn ruled_out(message: &str) -> usize {
    let mut m = message.trim_end();
    if let Some(sure) = confidence(m) {
        m = m.strip_suffix(sure.suffix()).unwrap_or(m);
    }
    m.strip_suffix(RULED_OUT)
        .and_then(|m| m.rsplit_once(" · "))
        .and_then(|(_, n)| n.trim().parse().ok())
        .unwrap_or(0)
}

/// How sure an answer message said the learner was, if it said.
pub fn confidence(message: &str) -> Option<Sure> {
    let m = message.trim_end();
    Sure::ALL.into_iter().find(|s| m.ends_with(s.suffix()))
}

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
        self.answer_message_with(i, None)
    }

    /// The answer message, saying how sure the learner was when they said.
    pub fn answer_message_with(&self, i: usize, sure: Option<Sure>) -> String {
        self.answer_message_full(i, sure, 0)
    }

    /// The answer message, also saying how many options hints ruled out first.
    pub fn answer_message_full(&self, i: usize, sure: Option<Sure>, ruled: usize) -> String {
        let hints = if ruled > 0 {
            format!(" · {ruled}{RULED_OUT}")
        } else {
            String::new()
        };
        format!(
            "{ANSWER_PREFIX}“{}”{hints}{}",
            self.options[i].text,
            sure.map_or("", Sure::suffix)
        )
    }

    /// A wrong option to rule out as a hint, other than those already `ruled`, chosen by
    /// `seed`. `None` once only two options would be left, so a pick still means something.
    pub fn rule_out(&self, ruled: &[usize], seed: u64) -> Option<usize> {
        let left = (0..self.options.len())
            .filter(|k| !ruled.contains(k))
            .count();
        let wrong: Vec<usize> = (0..self.options.len())
            .filter(|&k| k != self.answer && !ruled.contains(&k))
            .collect();
        (left > 2 && !wrong.is_empty()).then(|| wrong[(seed % wrong.len() as u64) as usize])
    }

    /// Which option a learner's message picked, if it is an answer to this quiz.
    pub fn chosen(&self, message: &str) -> Option<usize> {
        if dont_know(message) {
            return None;
        }
        let mut message = message.trim();
        if let Some(sure) = confidence(message) {
            message = message.strip_suffix(sure.suffix()).unwrap_or(message);
        }
        if ruled_out(message) > 0 {
            message = message.rsplit_once(" · ").map_or(message, |(m, _)| m);
        }
        let picked = message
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

    /// The same quiz with its options in another order (chosen by `seed`), so a review
    /// can't be answered by remembering where the right one sat.
    pub fn shuffled(&self, seed: u64) -> Quiz {
        let mut order: Vec<usize> = (0..self.options.len()).collect();
        let mut s = seed ^ 0x9e37_79b9_7f4a_7c15;
        for i in (1..order.len()).rev() {
            // xorshift64*
            s ^= s >> 12;
            s ^= s << 25;
            s ^= s >> 27;
            let r = s.wrapping_mul(0x2545_f491_4f6c_dd1d);
            order.swap(i, (r % (i as u64 + 1)) as usize);
        }
        Quiz {
            question: self.question.clone(),
            options: order.iter().map(|&i| self.options[i].clone()).collect(),
            answer: order.iter().position(|&i| i == self.answer).unwrap_or(0),
        }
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
    fn i_dont_know_yet_picks_nothing() {
        let q = parse_block(
            r#"{"question": "Q?", "options": [{"text": "I don't know yet"}, {"text": "B"}],
                "answer": 1}"#,
        )
        .unwrap();
        assert!(dont_know(DONT_KNOW) && dont_know(&format!(" {DONT_KNOW}\n")));
        // Even an option worded like it is not picked by the button's message.
        assert_eq!(q.chosen(DONT_KNOW), None);
        assert!(!dont_know(&q.answer_message(0)));
        assert_eq!(q.chosen(&q.answer_message(0)), Some(0));
    }

    #[test]
    fn answers_can_say_how_sure() {
        let q = parse_block(
            r#"{"question": "Q?", "options": [{"text": "A"}, {"text": "B"}], "answer": 1}"#,
        )
        .unwrap();
        let sure = q.answer_message_with(0, Some(Sure::Sure));
        assert_eq!(sure, "My answer: “A” · I'm sure");
        assert_eq!(
            (q.chosen(&sure), confidence(&sure)),
            (Some(0), Some(Sure::Sure))
        );
        let guess = q.answer_message_with(1, Some(Sure::Guessing));
        assert_eq!(
            (q.chosen(&guess), confidence(&guess)),
            (Some(1), Some(Sure::Guessing))
        );
        assert_eq!(confidence(&q.answer_message(1)), None);
        assert_eq!(q.chosen(&q.answer_message(1)), Some(1));
    }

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
    fn shuffling_keeps_the_right_answer() {
        let q = parse_block(BLOCK).unwrap();
        let mut moved = false;
        for seed in 0..20 {
            let s = q.shuffled(seed);
            assert_eq!(s.options.len(), 3);
            assert_eq!(s.options[s.answer], q.options[q.answer]);
            moved |= s.answer != q.answer;
        }
        assert!(moved, "the right one changes place for some seeds");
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

    #[test]
    fn hints_rule_out_wrong_options() {
        let q = parse_block(
            r#"{"question": "Q", "options": [{"text": "a"}, {"text": "b"}, {"text": "c"}, {"text": "d"}], "answer": 2}"#,
        )
        .unwrap();
        let mut ruled = Vec::new();
        for seed in [7, 3] {
            let k = q.rule_out(&ruled, seed).expect("more than two left");
            assert!(k != 2 && !ruled.contains(&k));
            ruled.push(k);
        }
        assert_eq!(q.rule_out(&ruled, 1), None, "two left");
        let m = q.answer_message_full(1, Some(Sure::Sure), 2);
        assert_eq!(m, "My answer: “b” · 2 ruled out · I'm sure");
        assert_eq!(q.chosen(&m), Some(1));
        assert_eq!(ruled_out(&m), 2);
        assert_eq!(confidence(&m), Some(Sure::Sure));
        let m = q.answer_message_full(0, None, 1);
        assert_eq!((q.chosen(&m), ruled_out(&m)), (Some(0), 1));
        assert_eq!(ruled_out(&q.answer_message(0)), 0);
    }
}
