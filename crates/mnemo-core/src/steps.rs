//! Step check: the learner works a problem out in their own steps, and Claude marks the
//! first step that goes wrong and says why, instead of only judging the final answer.
//!
//! Feedback at each step, explaining why, did much better than feedback on the answer
//! alone in the evidence review (0.76 against 0.31), so a problem with several steps gets
//! its mistake found where it happens.
//!
//! Claude sets the problem with a ```` ```problem ```` block:
//!
//! ```json
//! {"task": "The crank turns 600 times. How many times does each intake valve open?"}
//! ```
//!
//! The learner's steps are an ordinary message headed "My steps · <concept>", one numbered
//! step per line, so the chat shows them and Claude reads them as typed. Claude answers
//! with a ```` ```stepcheck ```` block:
//!
//! ```json
//! {"concept": "Half speed", "first_wrong": 2,
//!  "why": "Each cycle takes two crank turns, so 600 turns are 300 cycles, not 1200.",
//!  "next": "What do you get when you divide by the turns per cycle instead?",
//!  "solved": false}
//! ```
//!
//! `first_wrong` counts from 1 and is left out (or `null`) when every step holds; `solved`
//! says the steps reach the answer. Steps after the first wrong one are not marked: the
//! learner fixes that step and goes on from there.

use serde::Deserialize;

/// How a steps message starts, before the concept.
pub const HEADING: &str = "My steps · ";

/// Most steps kept from one message; any more are joined onto the last.
pub const MAX_STEPS: usize = 12;

/// A problem to work out step by step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub task: String,
}

/// Reads a ```` ```problem ```` block; None without a task.
pub fn parse_problem(json: &str) -> Option<Problem> {
    #[derive(Deserialize)]
    struct Raw {
        task: String,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let task = raw.task.trim().to_string();
    (!task.is_empty()).then_some(Problem { task })
}

/// The steps in what the learner typed: one per non-empty line, without the numbers or
/// bullets they may have typed themselves.
pub fn lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .lines()
        .map(strip_number)
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();
    if out.len() > MAX_STEPS {
        let rest = out.split_off(MAX_STEPS - 1).join(" ");
        out.push(rest);
    }
    out
}

/// "3. ", "3) ", "- ", "• " or "Step 3: " at the start of a line.
fn strip_number(line: &str) -> &str {
    let t = line.trim();
    if let Some(rest) = t.strip_prefix(['-', '•', '*']) {
        return rest.trim_start();
    }
    let t = match t.get(..5) {
        Some(head) if head.eq_ignore_ascii_case("step ") => &t[5..],
        _ => t,
    };
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        let after = &t[digits..];
        if let Some(rest) = after.strip_prefix(['.', ')', ':']) {
            return rest.trim_start();
        }
    }
    line.trim()
}

/// The learner's message giving `text` as their steps on `concept`.
pub fn message(concept: &str, text: &str) -> String {
    let steps: Vec<String> = lines(text)
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {s}", i + 1))
        .collect();
    format!("{HEADING}{}\n\n{}", concept.trim(), steps.join("\n"))
}

/// The concept and the steps, if `message` gives steps.
pub fn read(message: &str) -> Option<(&str, Vec<String>)> {
    let rest = message.strip_prefix(HEADING)?;
    let (concept, body) = rest.split_once('\n').unwrap_or((rest, ""));
    Some((concept.trim(), lines(body)))
}

/// The composer's text for fixing step `wrong` (from 0): the steps before it, kept, and a
/// new line to write it again.
pub fn fix_text(steps: &[String], wrong: usize) -> String {
    let kept: Vec<&str> = steps.iter().take(wrong).map(String::as_str).collect();
    if kept.is_empty() {
        String::new()
    } else {
        format!("{}\n", kept.join("\n"))
    }
}

/// Claude's marking of the learner's steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marking {
    /// The idea the problem practises; empty when Claude left it out.
    pub concept: String,
    /// The first step that goes wrong, from 0.
    pub wrong: Option<usize>,
    /// Why that step is wrong (what it mixes up), about the step and not the learner.
    pub why: String,
    /// A question or cue for what to do next: fixing the wrong step, or the next step.
    pub next: String,
    /// The steps reach the right answer.
    pub solved: bool,
}

/// How a set of steps went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Every step holds and they reach the answer.
    Solved,
    /// A step goes wrong (from 0).
    WrongAt(usize),
    /// Every step holds so far, but the answer isn't reached yet.
    Unfinished,
}

impl Marking {
    pub fn outcome(&self) -> Outcome {
        match self.wrong {
            Some(i) => Outcome::WrongAt(i),
            None if self.solved => Outcome::Solved,
            None => Outcome::Unfinished,
        }
    }
}

fn clean(s: &str, max: usize) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

/// Reads a ```` ```stepcheck ```` block. A wrong step needs a `why`; a wrong step is never
/// solved, whatever the block says.
pub fn parse_marking(json: &str) -> Option<Marking> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        concept: String,
        #[serde(default)]
        first_wrong: Option<usize>,
        #[serde(default)]
        why: String,
        #[serde(default)]
        next: String,
        #[serde(default)]
        solved: bool,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let wrong = raw.first_wrong.filter(|&n| n > 0).map(|n| n - 1);
    let why = clean(&raw.why, 400);
    if wrong.is_some() && why.is_empty() {
        return None;
    }
    Some(Marking {
        concept: clean(&raw.concept, 80),
        wrong,
        why,
        next: clean(&raw.next, 300),
        solved: raw.solved && wrong.is_none(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_problem() {
        let p = parse_problem(r#"{"task": " Two turns per cycle: how many cycles in 600? "}"#);
        assert_eq!(
            p.unwrap().task,
            "Two turns per cycle: how many cycles in 600?"
        );
        assert!(parse_problem(r#"{"task": "  "}"#).is_none());
        assert!(parse_problem("not json").is_none());
    }

    #[test]
    fn the_message_numbers_the_steps_and_reads_back() {
        let m = message(
            " Half speed ",
            "1. A cycle is 2 turns\n\n  - so 600 turns   are 300 cycles\nStep 3: one opening each",
        );
        assert_eq!(
            m,
            "My steps · Half speed\n\n1. A cycle is 2 turns\n2. so 600 turns are 300 cycles\n\
3. one opening each"
        );
        let (concept, steps) = read(&m).unwrap();
        assert_eq!(concept, "Half speed");
        assert_eq!(
            steps,
            [
                "A cycle is 2 turns",
                "so 600 turns are 300 cycles",
                "one opening each"
            ]
        );
        assert!(read("Why is the sky blue?").is_none());
    }

    #[test]
    fn numbers_inside_a_step_stay() {
        assert_eq!(lines("600 / 2 = 300"), ["600 / 2 = 300"]);
        assert_eq!(lines("2) 1.5 litres"), ["1.5 litres"]);
    }

    #[test]
    fn too_many_steps_join_the_last() {
        let text: String = (1..=14).map(|i| format!("s{i}\n")).collect();
        let steps = lines(&text);
        assert_eq!(steps.len(), MAX_STEPS);
        assert_eq!(steps[MAX_STEPS - 1], "s12 s13 s14");
    }

    #[test]
    fn fixing_keeps_the_steps_before_the_wrong_one() {
        let steps: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(fix_text(&steps, 1), "a\n");
        assert_eq!(fix_text(&steps, 0), "");
        assert_eq!(fix_text(&steps, 3), "a\nb\nc\n");
    }

    #[test]
    fn reads_a_marking() {
        let m = parse_marking(
            r#"{"concept": "Half speed", "first_wrong": 2, "why": "Two turns per cycle,   not half a turn.",
            "next": "Try step 2 again.", "solved": true}"#,
        )
        .unwrap();
        assert_eq!(m.wrong, Some(1));
        assert_eq!(m.outcome(), Outcome::WrongAt(1));
        assert!(!m.solved, "a wrong step is never solved");
        assert_eq!(m.why, "Two turns per cycle, not half a turn.");

        let done = parse_marking(r#"{"first_wrong": null, "solved": true}"#).unwrap();
        assert_eq!(done.outcome(), Outcome::Solved);
        let zero = parse_marking(r#"{"first_wrong": 0, "next": "And then?"}"#).unwrap();
        assert_eq!(zero.outcome(), Outcome::Unfinished);
        assert!(
            parse_marking(r#"{"first_wrong": 1}"#).is_none(),
            "a wrong step needs a why"
        );
    }
}
