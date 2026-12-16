//! Today's learning note: one Markdown note per day in the project's `notes/daily/`, kept
//! up to date as the learner studies: the ideas taught or answered that day with how each
//! stands, the chats they came from (linked, to reopen in Mnemo), and the day's reviews.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::checks::Deck;
use crate::mastery::Concepts;
use crate::palace::DAY;

/// Where daily notes go, under the project.
pub const FOLDER: &str = "notes/daily";

/// The link a note uses to reopen chat `id` in Mnemo.
pub fn chat_link(id: &str) -> String {
    format!("mnemo://chat/{id}")
}

/// The chat id in a [`chat_link`].
pub fn read_chat_link(uri: &str) -> Option<&str> {
    uri.strip_prefix("mnemo://chat/")
        .filter(|id| !id.is_empty())
}

/// The note's path for the day holding `now` (UTC dates).
pub fn path(root: &Path, now: u64) -> PathBuf {
    root.join(FOLDER)
        .join(format!("{}.md", crate::plan::date_words(now)))
}

/// The note for the day holding `now`, or `None` when nothing was studied that day.
/// `title` names a chat by its id.
pub fn note(
    concepts: &Concepts,
    deck: &Deck,
    now: u64,
    title: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let day = crate::plan::day_of(now);
    let today = |t: u64| t >= day && t < day + DAY;
    // Ideas by chat (in the order first touched), each once.
    let mut by_chat: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut touched: Vec<(u64, &crate::mastery::Concept)> = concepts
        .by_recent()
        .into_iter()
        .filter_map(|c| {
            let first = c
                .seen
                .iter()
                .map(|s| s.at)
                .chain([c.first])
                .filter(|&t| today(t))
                .min()?;
            Some((first, c))
        })
        .collect();
    touched.sort_by_key(|(t, _)| *t);
    for (_, c) in &touched {
        let chat = c.chat.clone().unwrap_or_default();
        if !by_chat.contains_key(&chat) {
            order.push(chat.clone());
        }
        by_chat.entry(chat).or_default().push(format!(
            "- **[{}]({})**: {}",
            c.name,
            crate::ideas::idea_link(&c.name),
            c.status_words(now)
        ));
    }
    let answered: Vec<&crate::checks::Card> =
        deck.cards.iter().filter(|c| today(c.recall.last)).collect();
    if touched.is_empty() && answered.is_empty() {
        return None;
    }
    let mut out = format!(
        "# Learning on {}\n\nKept by Mnemo as you study; it changes through the day.\n",
        crate::plan::date_words(now)
    );
    if !touched.is_empty() {
        out.push_str(&format!("\n## Ideas ({})\n", touched.len()));
        for chat in &order {
            let lines = &by_chat[chat];
            match (chat.is_empty(), title(chat)) {
                (false, Some(t)) => {
                    out.push_str(&format!("\nFrom [{t}]({}):\n\n", chat_link(chat)))
                }
                _ => out.push('\n'),
            }
            out.push_str(&lines.join("\n"));
            out.push('\n');
        }
    }
    if !answered.is_empty() {
        let right = answered.iter().filter(|c| c.recall.last_ok).count();
        out.push_str(&format!(
            "\n## Reviews\n\n{} answered today, {right} of them remembered.\n",
            answered.len()
        ));
        let missed: Vec<String> = answered
            .iter()
            .filter(|c| !c.recall.last_ok)
            .map(|c| format!("- {}", c.check.question()))
            .collect();
        if !missed.is_empty() {
            out.push_str("\nTo look at again:\n\n");
            out.push_str(&missed.join("\n"));
            out.push('\n');
        }
    }
    Some(out)
}

/// Writes the note for today when something was studied; returns its path then.
pub fn write(
    root: &Path,
    concepts: &Concepts,
    deck: &Deck,
    now: u64,
    title: &dyn Fn(&str) -> Option<String>,
) -> std::io::Result<Option<PathBuf>> {
    let Some(text) = note(concepts, deck, now, title) else {
        return Ok(None);
    };
    let p = path(root, now);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&p, text)?;
    Ok(Some(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::{Check, Outcome};
    use crate::mastery::Evidence;
    use crate::quiz::{Choice, Quiz};

    fn quiz(q: &str) -> Check {
        Check::Choice(Quiz {
            question: q.into(),
            options: vec![
                Choice {
                    text: "Yes".into(),
                    why: String::new(),
                },
                Choice {
                    text: "No".into(),
                    why: String::new(),
                },
            ],
            answer: 0,
            variants: Vec::new(),
        })
    }

    #[test]
    fn a_day_lists_its_ideas_by_chat_and_its_reviews() {
        let now = 100 * DAY + 15 * 3600;
        let right = Some(Evidence::Check {
            right: true,
            guessed: false,
            helped: false,
            sure: false,
        });
        let mut cs = Concepts::default();
        cs.record("Cams", Some("c1"), right, now - 3600);
        cs.record("Valves", Some("c1"), None, now - 1800);
        cs.record("Old idea", Some("c0"), right, now - 3 * DAY);
        let mut deck = Deck::default();
        deck.add(quiz("Missed?"), None, "X", Outcome::Missed, now - 600);
        deck.add(quiz("Old?"), None, "Y", Outcome::Right, now - 2 * DAY);
        let title = |id: &str| (id == "c1").then(|| "How cams work".to_string());
        let n = note(&cs, &deck, now, &title).unwrap();
        assert!(n.starts_with("# Learning on 1970-04-11\n"));
        assert!(n.contains("## Ideas (2)\n\nFrom [How cams work](mnemo://chat/c1):\n\n- **[Cams](mnemo://idea/Cams)**: Landed today\n- **[Valves](mnemo://idea/Valves)**: Learning\n"));
        assert!(!n.contains("Old idea"));
        assert!(n.contains("## Reviews\n\n1 answered today, 0 of them remembered."));
        assert!(n.contains("To look at again:\n\n- Missed?\n"));
        assert_eq!(read_chat_link("mnemo://chat/c1"), Some("c1"));
        assert_eq!(read_chat_link("https://x"), None);
        // Nothing studied: no note.
        assert_eq!(note(&cs, &Deck::default(), now + 5 * DAY, &title), None);
    }
}
