//! Linked notes: a page per idea, `notes/ideas/<idea>.md`, listing everything Mnemo holds on
//! it: how it stands, what it builds on and what builds on it (each linked to its own
//! page), the chats that taught it, its memory cards and quick checks, and the lines of the
//! learner's notes that mention it. Pages are made fresh when opened, so they never go stale.
//!
//! Links inside Mnemo's notes: `mnemo://idea/<name>` opens an idea's page,
//! `mnemo://chat/<id>` a chat ([`crate::daily::chat_link`]) and `mnemo://file/<path>` a file
//! of the project.

use std::path::Path;

use crate::checks::Deck;
use crate::mastery::{Concept, Concepts};

/// Where idea pages go, under the project.
pub const FOLDER: &str = "notes/ideas";
/// Most lines of notes listed on a page.
const MAX_MENTIONS: usize = 20;
/// Most chats and cards listed on a page.
const MAX_LIST: usize = 8;

/// `text` with everything but letters, digits and `-_.~` written as %XX (UTF-8).
fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The link that opens idea `name`'s page.
pub fn idea_link(name: &str) -> String {
    format!("mnemo://idea/{}", encode(name))
}

/// The idea named in an [`idea_link`].
pub fn read_idea_link(uri: &str) -> Option<String> {
    uri.strip_prefix("mnemo://idea/")
        .and_then(decode)
        .filter(|n| !n.trim().is_empty())
}

/// The link that opens a file of the project, by its path from the project's folder.
pub fn file_link(rel: &str) -> String {
    format!(
        "mnemo://file/{}",
        rel.split('/').map(encode).collect::<Vec<_>>().join("/")
    )
}

/// The path in a [`file_link`]; `None` for one that would leave the project.
pub fn read_file_link(uri: &str) -> Option<String> {
    let rel = uri.strip_prefix("mnemo://file/")?;
    let parts: Vec<String> = rel.split('/').map(decode).collect::<Option<_>>()?;
    if parts.iter().any(|p| p.is_empty() || p == "..") {
        return None;
    }
    Some(parts.join("/"))
}

/// The page's file name: the idea's name with what a file name can't hold left out.
pub fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let clean = clean.trim().trim_start_matches('.');
    format!("{}.md", if clean.is_empty() { "Idea" } else { clean })
}

/// A line of the learner's notes that mentions an idea.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    /// The note's path from the project's folder.
    pub file: String,
    pub line: String,
}

/// The lines of Markdown and text notes under the project's `notes/` that name the idea
/// (in any case), leaving out idea pages and daily notes, which Mnemo writes itself.
pub fn mentions(root: &Path, name: &str) -> Vec<Mention> {
    let needle = name.trim().to_lowercase();
    if needle.chars().count() < 3 {
        return Vec::new();
    }
    let mut files = Vec::new();
    collect(&root.join("notes"), &mut files);
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if rel.starts_with(FOLDER) || rel.starts_with(crate::daily::FOLDER) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            if line.to_lowercase().contains(&needle) {
                // Emphasis marks cut from a line would no longer pair up.
                let line = line.replace(['*', '`'], "");
                let line = line.trim().trim_start_matches(['#', '-', '>', ' ']);
                let short: String = line.chars().take(140).collect();
                out.push(Mention {
                    file: rel.clone(),
                    line: if short.len() < line.len() {
                        format!("{short}…")
                    } else {
                        short
                    },
                });
                if out.len() >= MAX_MENTIONS {
                    return out;
                }
            }
        }
    }
    out
}

fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("md") || x.eq_ignore_ascii_case("txt"))
        {
            out.push(p);
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// Idea `c`'s page. `chats` are the chats that taught it, as (id, title), newest first.
pub fn page(
    c: &Concept,
    all: &Concepts,
    deck: &Deck,
    chats: &[(String, String)],
    notes: &[Mention],
    now: u64,
) -> String {
    let mut out = format!("# {}\n\n", c.name);
    let summary = c.summary();
    out.push_str(&format!(
        "**{}**{}{}\n\n",
        c.status_words(now),
        if summary.is_empty() {
            String::new()
        } else {
            format!(" · {summary}")
        },
        c.subject
            .as_deref()
            .map(|s| format!(" · {s}"))
            .unwrap_or_default()
    ));
    if let Some(next) = c.next_step(now) {
        out.push_str(&format!("{next}\n\n"));
    }
    out.push_str("Made by Mnemo from what it knows about this idea; it is rewritten each time you open it, so keep your own notes in another file.\n");

    let linked = |name: &str| match all.get(name) {
        Some(k) => format!(
            "- [{}]({}) · {}",
            k.name,
            idea_link(&k.name),
            k.status().label().to_lowercase()
        ),
        None => format!("- {name} · not taught yet"),
    };
    if !c.builds_on.is_empty() {
        out.push_str("\n## Builds on\n\n");
        let lines: Vec<String> = c.builds_on.iter().map(|n| linked(n)).collect();
        out.push_str(&lines.join("\n"));
        out.push('\n');
    }
    let leads: Vec<String> = all
        .concepts
        .values()
        .filter(|k| k.builds_on.iter().any(|b| same(b, &c.name)))
        .map(|k| linked(&k.name))
        .collect();
    if !leads.is_empty() {
        out.push_str("\n## Leads to\n\n");
        out.push_str(&leads.join("\n"));
        out.push('\n');
    }
    if !chats.is_empty() {
        out.push_str("\n## Taught in\n\n");
        for (id, title) in chats.iter().take(MAX_LIST) {
            out.push_str(&format!("- [{title}]({})\n", crate::daily::chat_link(id)));
        }
        if chats.len() > MAX_LIST {
            out.push_str(&format!("- and {} earlier chats\n", chats.len() - MAX_LIST));
        }
    }
    let cards: Vec<&crate::checks::Card> = deck
        .cards
        .iter()
        .filter(|k| same(&k.concept, &c.name))
        .collect();
    if !cards.is_empty() {
        out.push_str(&format!("\n## Cards and checks ({})\n\n", cards.len()));
        let more = cards.len().saturating_sub(MAX_LIST);
        for k in cards.into_iter().take(MAX_LIST) {
            let how = if k.is_hard() {
                "hard: out of reviews until taught another way".to_string()
            } else if k.recall.tries == 0 {
                "not asked yet".to_string()
            } else if k.recall.due <= now {
                "due now".to_string()
            } else {
                match (k.recall.due - now) / crate::palace::DAY {
                    0 => "next later today".to_string(),
                    1 => "next tomorrow".to_string(),
                    d => format!("next in {d} days"),
                }
            };
            out.push_str(&format!(
                "- {}{} · {how}\n",
                k.check.question(),
                if k.check.is_flash() { " (card)" } else { "" }
            ));
        }
        if more > 0 {
            out.push_str(&format!("- and {more} more\n"));
        }
    }
    if !notes.is_empty() {
        out.push_str("\n## In your notes\n\n");
        for m in notes {
            out.push_str(&format!(
                "- [{}]({}): {}\n",
                m.file,
                file_link(&m.file),
                m.line
            ));
        }
    }
    let held = c.held_mixups();
    if !held.is_empty() {
        out.push_str("\n## Easy to mix up\n\n");
        for m in held {
            out.push_str(&format!("- {} ({})\n", m.words(), m.state(now)));
        }
    }
    let history = c.history();
    if !history.is_empty() {
        out.push_str("\n## History\n\n");
        for e in history.iter().take(15) {
            out.push_str(&format!(
                "- {} · {}\n",
                e.what,
                crate::mastery::ago(e.at, now)
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_survive_spaces_and_accents_and_files_stay_in_the_project() {
        let l = idea_link("Why the cam turns at ½ speed");
        assert!(!l.contains(' '), "{l}");
        assert_eq!(
            read_idea_link(&l).as_deref(),
            Some("Why the cam turns at ½ speed")
        );
        assert_eq!(read_idea_link("mnemo://idea/"), None);
        let f = file_link("notes/my notes.md");
        assert_eq!(f, "mnemo://file/notes/my%20notes.md");
        assert_eq!(read_file_link(&f).as_deref(), Some("notes/my notes.md"));
        assert_eq!(read_file_link("mnemo://file/notes/../../etc/passwd"), None);
        assert_eq!(file_name("A/B: c?"), "AB c.md");
    }

    #[test]
    fn a_page_links_both_ways() {
        let concept = |json: &str| -> Concept { serde_json::from_str(json).unwrap() };
        let mut all = Concepts::default();
        for c in [
            concept(r#"{"name": "Cams", "first": 0, "last": 0, "builds_on": ["Shafts"]}"#),
            concept(r#"{"name": "Shafts", "first": 0, "last": 0}"#),
            concept(r#"{"name": "Valve timing", "first": 0, "last": 0, "builds_on": ["cams"]}"#),
        ] {
            all.concepts.insert(c.name.to_lowercase(), c);
        }
        let cams = all.get("Cams").unwrap().clone();
        let p = page(
            &cams,
            &all,
            &Deck::default(),
            &[("c1".into(), "How cams work".into())],
            &[],
            0,
        );
        assert!(p.starts_with("# Cams\n"));
        assert!(
            p.contains("## Builds on\n\n- [Shafts](mnemo://idea/Shafts)"),
            "{p}"
        );
        assert!(
            p.contains("## Leads to\n\n- [Valve timing](mnemo://idea/Valve%20timing)"),
            "{p}"
        );
        assert!(p.contains("- [How cams work](mnemo://chat/c1)"));
        assert!(!p.contains("## Cards"), "no empty sections");
    }

    #[test]
    fn notes_that_name_the_idea_are_found_but_not_mnemos_own_pages() {
        let root = std::env::temp_dir().join(format!("mnemo-ideas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("notes/ideas")).unwrap();
        std::fs::create_dir_all(root.join("notes/daily")).unwrap();
        std::fs::write(
            root.join("notes/highlights.md"),
            "# Highlights\n- The CAMSHAFT turns at half speed.\nNothing here.\n",
        )
        .unwrap();
        std::fs::write(root.join("notes/ideas/Camshaft.md"), "camshaft").unwrap();
        std::fs::write(root.join("notes/daily/2026-12-16.md"), "camshaft").unwrap();
        let found = mentions(&root, "Camshaft");
        assert_eq!(
            found,
            [Mention {
                file: "notes/highlights.md".into(),
                line: "The CAMSHAFT turns at half speed.".into()
            }]
        );
        assert!(mentions(&root, "ab").is_empty(), "too short to search for");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
