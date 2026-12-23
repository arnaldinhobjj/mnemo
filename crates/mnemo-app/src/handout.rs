//! Lesson handouts and progress reports, as Markdown files in the project's `notes/`:
//! a chat's lesson with its checks (answers at the end) and memory cards, and a report of
//! what the learner has studied and knows, to keep or share. Markdown opens in any editor
//! and prints to PDF from the Mac's print dialog.

use mnemo_core::chat::{ChatMessage, Speaker};
use mnemo_core::mastery::{Concepts, Status};

use crate::chat;

/// Turns a chat into a handout: each reply's text, its checks as questions (answers
/// collected at the end) and its memory cards; the teaching notes and other machinery
/// left out.
pub fn lesson(title: &str, messages: &[ChatMessage]) -> String {
    let mut out = format!("# {title}\n\nA lesson handout from Mnemo.\n");
    let mut answers: Vec<String> = Vec::new();
    for m in messages {
        match m.speaker {
            Speaker::User => {
                let t = m.text.trim();
                if !t.is_empty() && t.len() < 400 {
                    out.push_str(&format!("\n> **You asked:** {}\n", t.replace('\n', " ")));
                }
            }
            Speaker::Mnemo => {
                out.push('\n');
                out.push_str(&reply(chat::model_text(&m.text), &mut answers));
                out.push('\n');
            }
        }
    }
    if !answers.is_empty() {
        out.push_str("\n## Answers\n\n");
        for (i, a) in answers.iter().enumerate() {
            out.push_str(&format!("{}. {a}\n", i + 1));
        }
    }
    out
}

/// One reply's text with its fenced blocks turned into handout text.
fn reply(text: &str, answers: &mut Vec<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 3..];
        let lang_end = after.find('\n').unwrap_or(after.len());
        let lang = after[..lang_end].trim().to_string();
        let body_start = (lang_end + 1).min(after.len());
        let Some(close) = after[body_start..].find("```") else {
            rest = "";
            break;
        };
        let body = &after[body_start..body_start + close];
        rest = &after[body_start + close + 3..];
        out.push_str(&block(&lang, body, answers));
    }
    out.push_str(rest);
    // Collapse the blank lines left where blocks were taken out.
    let mut tidy = String::new();
    let mut blank = 0;
    for line in out.lines() {
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        tidy.push_str(line.trim_end());
        tidy.push('\n');
    }
    tidy.trim().to_string()
}

fn block(lang: &str, body: &str, answers: &mut Vec<String>) -> String {
    let n = answers.len() + 1;
    match lang {
        "quiz" => match mnemo_core::quiz::parse_block(body) {
            Some(q) => {
                let opts: Vec<String> = q
                    .options
                    .iter()
                    .enumerate()
                    .map(|(i, o)| format!("- {}. {}", (b'A' + i as u8) as char, o.text))
                    .collect();
                let right = q.options.get(q.answer);
                answers.push(format!(
                    "{}{}",
                    right.map_or(String::new(), |o| o.text.clone()),
                    right
                        .filter(|o| !o.why.is_empty())
                        .map_or(String::new(), |o| format!(": {}", o.why))
                ));
                format!("\n**Check {n}.** {}\n\n{}\n", q.question, opts.join("\n"))
            }
            None => String::new(),
        },
        "blank" | "complete" => {
            let parsed = if lang == "blank" {
                mnemo_core::blank::parse_block(body)
            } else {
                mnemo_core::blank::parse_complete(body)
            };
            match parsed {
                Some(b) => {
                    answers.push(format!(
                        "{}{}",
                        b.answers.first().cloned().unwrap_or_default(),
                        if b.why.is_empty() {
                            String::new()
                        } else {
                            format!(": {}", b.why)
                        }
                    ));
                    let task = if b.task.is_empty() {
                        String::new()
                    } else {
                        format!("{}\n\n", b.task)
                    };
                    format!("\n**Check {n}.** Fill in the gap. {task}{}\n", b.prompt)
                }
                None => String::new(),
            }
        }
        "order" => match mnemo_core::order::parse_block(body) {
            Some(o) => {
                let mut shuffled = o.steps.clone();
                shuffled.reverse();
                answers.push(o.steps.join(" → "));
                format!(
                    "\n**Check {n}.** {} Put these in order:\n\n{}\n",
                    o.prompt,
                    shuffled
                        .iter()
                        .map(|s| format!("- {s}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            }
            None => String::new(),
        },
        "problem" => match mnemo_core::steps::parse_problem(body) {
            Some(p) => format!("\n**Problem.** {}\n", p.task),
            None => String::new(),
        },
        "cards" => match mnemo_core::flash::parse_block(body) {
            Some(set) => {
                let lines: Vec<String> = set
                    .cards
                    .iter()
                    .map(|c| format!("- **{}** {}", c.front, c.back))
                    .collect();
                format!("\n**Memory cards**\n\n{}\n", lines.join("\n"))
            }
            None => String::new(),
        },
        // Teaching notes, animations, the palace, videos, plans, feedback and the like
        // are the app's machinery, not the lesson's text.
        "teaching" | "palace" | "video" | "plan" | "feedback" | "recall" | "diagnose"
        | "stepcheck" | "animation" | "scene" | "model" => String::new(),
        _ => format!("\n```{lang}\n{body}```\n"),
    }
}

/// A report of what the learner has studied and knows, by subject, for a teacher, a
/// parent or their own records.
pub fn progress(concepts: &Concepts, deck: &mnemo_core::checks::Deck, now: u64) -> String {
    let date = mnemo_core::plan::date_words(now);
    let counts = concepts.counts();
    let total: usize = counts.values().sum();
    let mut out =
        format!("# Learning report, {date}\n\nMade by Mnemo from what was studied in it.\n");
    let known = counts.get(&Status::Solid).copied().unwrap_or(0)
        + counts.get(&Status::Mastered).copied().unwrap_or(0);
    out.push_str(&format!(
        "\n{total} ideas studied; {known} shown to be learnt (right on a later day without \
help).\n"
    ));
    let s = mnemo_core::stats::deck(deck, now);
    if let Some(p) = s.remembered_percent() {
        out.push_str(&format!(
            "\nReviews: {} quick checks and memory cards in reviews, {p}% of answers \
remembered.\n",
            s.cards
        ));
    }
    out.push_str(
        "\nStatuses: Learning (taught), Landed (right in its lesson), Solid (right on \
a later day without help), Mastered (three such days and explained back), Shaky (slipped).\n",
    );
    for group in concepts.by_subject() {
        out.push_str(&format!(
            "\n## {}\n\n",
            group.subject.unwrap_or("Other ideas")
        ));
        for c in &group.concepts {
            out.push_str(&format!(
                "- **{}**: {}, first studied {}\n",
                c.name,
                c.status().label(),
                mnemo_core::plan::date_words(c.first)
            ));
        }
    }
    out
}

/// A file name from a title.
pub fn file_name(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(60).collect();
    match out.trim_matches('-') {
        "" => "lesson.md".to_string(),
        s => format!("{s}.md"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(speaker: Speaker, text: &str) -> ChatMessage {
        ChatMessage {
            speaker,
            text: text.into(),
            streaming: false,
            stopped: false,
            team: None,
            rating: None,
            images: Vec::new(),
        }
    }

    #[test]
    fn a_lesson_becomes_text_with_answers_at_the_end() {
        let reply = "The camshaft turns at **half** speed.\n\n```quiz\n{\"question\": \"How fast?\", \
\"options\": [{\"text\": \"Half\", \"why\": \"One valve opening per cycle.\"}, {\"text\": \"Twice\", \
\"why\": \"No.\"}], \"answer\": 0}\n```\n\n```teaching\n{\"concept\": \"Cams\", \"approach\": \
\"steps\"}\n```\n\n```python\nprint(1)\n```\n";
        let h = lesson(
            "Cams",
            &[
                msg(Speaker::User, "How do cams work?"),
                msg(Speaker::Mnemo, reply),
            ],
        );
        assert!(h.starts_with("# Cams\n"));
        assert!(h.contains("> **You asked:** How do cams work?"));
        assert!(h.contains("**Check 1.** How fast?\n\n- A. Half\n- B. Twice"));
        assert!(!h.contains("teaching") && !h.contains("approach"));
        assert!(h.contains("```python\nprint(1)\n```"));
        assert!(h.ends_with("## Answers\n\n1. Half: One valve opening per cycle.\n"));
        assert_eq!(file_name("How do cams work?"), "how-do-cams-work.md");
    }
}
