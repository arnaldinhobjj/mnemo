//! Search everything (⌘K): one query across chats, the project's notes, the review deck's
//! quick checks and memory cards, research papers and the memory palace's objects. Every
//! word of the query must appear (in any order, ignoring case).

use std::path::{Path, PathBuf};

use crate::chat_store::{ChatSummary, Match};

/// Most hits shown per kind.
pub const PER_KIND: usize = 6;

/// One thing found.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Chat {
        id: String,
        title: String,
        /// Where in it, when not the title.
        snippet: Option<String>,
    },
    Note {
        path: PathBuf,
        /// Its path under the project.
        name: String,
        /// The first line that matched.
        line: String,
    },
    Card {
        index: usize,
        question: String,
        answer: String,
    },
    Paper {
        chat: Option<String>,
        title: String,
    },
    Palace {
        title: String,
        topic: String,
    },
}

impl Hit {
    /// The group it is listed under.
    pub fn kind(&self) -> &'static str {
        match self {
            Hit::Chat { .. } => "Chats",
            Hit::Note { .. } => "Notes",
            Hit::Card { .. } => "Checks and cards",
            Hit::Paper { .. } => "Papers",
            Hit::Palace { .. } => "Memory palace",
        }
    }
}

/// Whether every word of `query` is in `text`, ignoring case. An empty query matches
/// nothing (the search shows nothing until something is typed).
pub fn matches(text: &str, query: &str) -> bool {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let text = text.to_lowercase();
    !words.is_empty() && words.iter().all(|w| text.contains(w.as_str()))
}

/// Notes in the project's `notes/` (Markdown and text, one level of folders) whose text
/// holds every word, with the first line holding one of them.
pub fn notes(root: &Path, query: &str) -> Vec<Hit> {
    let dir = root.join("notes");
    let mut files = Vec::new();
    let mut folders = vec![dir.clone()];
    let mut depth = 0;
    while let Some(d) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() && depth < 2 {
                folders.push(p);
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| matches!(x.to_lowercase().as_str(), "md" | "txt"))
            {
                files.push(p);
            }
        }
        depth += 1;
    }
    files.sort();
    files.reverse(); // newest daily notes first
    let first = query
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase();
    files
        .into_iter()
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            if !matches(&text, query) {
                return None;
            }
            let line = text
                .lines()
                .find(|l| l.to_lowercase().contains(&first))
                .unwrap_or_default()
                .trim()
                .trim_start_matches(['#', '-', '*', ' '])
                .replace("**", "")
                .replace('`', "")
                .chars()
                .take(120)
                .collect();
            let name = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .into_owned();
            Some(Hit::Note {
                path: p,
                name,
                line,
            })
        })
        .take(PER_KIND)
        .collect()
}

/// Every kind searched, chats first. `notes_root` is the open project, if any.
pub fn all(
    query: &str,
    chats: &[ChatSummary],
    notes_root: Option<&Path>,
    deck: &crate::checks::Deck,
    papers: &crate::paper::Papers,
    palace: &crate::palace::Palace,
) -> Vec<Hit> {
    if query.split_whitespace().next().is_none() {
        return Vec::new();
    }
    let mut out: Vec<Hit> = chats
        .iter()
        .filter_map(|c| {
            let m = c.search(query)?;
            Some(Hit::Chat {
                id: c.id.clone(),
                title: c.title.clone(),
                snippet: match m {
                    Match::Title => None,
                    Match::Message(s) => Some(s),
                },
            })
        })
        .take(PER_KIND)
        .collect();
    if let Some(root) = notes_root {
        out.extend(notes(root, query));
    }
    out.extend(
        deck.cards
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                matches(
                    &format!("{} {} {}", c.check.question(), c.check.answer(), c.concept),
                    query,
                )
            })
            .map(|(i, c)| Hit::Card {
                index: i,
                question: c.check.question().to_string(),
                answer: c.check.answer(),
            })
            .take(PER_KIND),
    );
    out.extend(
        papers
            .papers
            .iter()
            .rev()
            .filter(|p| matches(&format!("{} {}", p.paper.title, p.question), query))
            .map(|p| Hit::Paper {
                chat: p.chat.clone(),
                title: p.paper.title.clone(),
            })
            .take(PER_KIND),
    );
    out.extend(
        palace
            .houses
            .iter()
            .flat_map(|h| h.items.iter().map(move |i| (h, i)))
            .filter(|(_, i)| matches(&format!("{} {} {}", i.title, i.image, i.content), query))
            .map(|(h, i)| Hit::Palace {
                title: i.title.clone(),
                topic: h.topic.clone(),
            })
            .take(PER_KIND),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_must_appear() {
        assert!(matches("The Camshaft turns at half speed", "half cam"));
        assert!(!matches("The camshaft", "cam valve"));
        assert!(!matches("anything", "  "));
    }

    #[test]
    fn notes_are_found_with_their_line() {
        let root = std::env::temp_dir().join(format!("mnemo-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("notes/daily")).unwrap();
        std::fs::write(
            root.join("notes/a.md"),
            "# Cams\n\n- The camshaft turns at half speed",
        )
        .unwrap();
        std::fs::write(root.join("notes/daily/2026-12-16.md"), "Valves today").unwrap();
        std::fs::write(root.join("notes/b.png"), "camshaft").unwrap();
        let hits = notes(&root, "camshaft half");
        assert_eq!(hits.len(), 1);
        let Hit::Note { name, line, .. } = &hits[0] else {
            panic!()
        };
        assert_eq!(
            (name.as_str(), line.as_str()),
            ("notes/a.md", "The camshaft turns at half speed")
        );
        assert_eq!(notes(&root, "valves").len(), 1, "daily notes too");
        let none = all(
            "",
            &[],
            Some(&root),
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );
        assert!(none.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
