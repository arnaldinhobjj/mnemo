//! Saved conversations: every main chat is kept as one JSON file, so past chats can be listed,
//! reopened and deleted. Files live in a single folder (`~/Mnemo/Chats` in the app), named
//! `<id>.chat.json`, and are written atomically (to a temporary file, then renamed) so a
//! crash never leaves half a chat on disk.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::chat::Conversation;

const SUFFIX: &str = ".chat.json";

/// One saved conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedChat {
    /// File-name-safe id, unique per chat (see [`new_id`]).
    pub id: String,
    /// Seconds since the Unix epoch.
    pub created: u64,
    pub updated: u64,
    /// Project the chat was held in, if any (for display only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    pub conversation: Conversation,
}

impl SavedChat {
    pub fn new(id: String, conversation: Conversation, project: Option<String>) -> Self {
        let now = now_secs();
        Self {
            id,
            created: now,
            updated: now,
            project,
            conversation,
        }
    }
}

/// What the list of past chats shows, without loading every message.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatSummary {
    pub id: String,
    pub title: String,
    pub updated: u64,
    pub messages: usize,
    pub project: Option<String>,
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A new chat id from the current time, e.g. `1764770000123`: milliseconds since the epoch,
/// bumped past any id already used in `dir`, so ids sort by creation time.
pub fn new_id(dir: &Path) -> String {
    let mut ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    while path_for(dir, &ms.to_string()).exists() {
        ms += 1;
    }
    ms.to_string()
}

fn path_for(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}{SUFFIX}"))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn bad_id(id: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("bad chat id {id:?}"))
}

/// Saves a chat, stamping `updated`. A reply still streaming is saved as stopped, so a chat
/// reopened after a crash never shows a reply that will never finish.
pub fn save(dir: &Path, chat: &mut SavedChat) -> io::Result<PathBuf> {
    if !valid_id(&chat.id) {
        return Err(bad_id(&chat.id));
    }
    std::fs::create_dir_all(dir)?;
    chat.updated = now_secs();
    let mut stored = chat.clone();
    stored.conversation.end_reply(true);
    let json = serde_json::to_string_pretty(&stored).map_err(io::Error::other)?;
    let path = path_for(dir, &chat.id);
    let tmp = dir.join(format!(".{}{SUFFIX}.tmp", chat.id));
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

pub fn load(dir: &Path, id: &str) -> io::Result<SavedChat> {
    if !valid_id(id) {
        return Err(bad_id(id));
    }
    let text = std::fs::read_to_string(path_for(dir, id))?;
    serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn delete(dir: &Path, id: &str) -> io::Result<()> {
    if !valid_id(id) {
        return Err(bad_id(id));
    }
    std::fs::remove_file(path_for(dir, id))
}

/// Every saved chat in `dir`, most recently updated first. Unreadable files are skipped.
pub fn list(dir: &Path) -> Vec<ChatSummary> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<ChatSummary> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(SUFFIX)?;
            let chat = load(dir, id).ok()?;
            Some(ChatSummary {
                id: chat.id.clone(),
                title: chat.conversation.title(),
                updated: chat.updated,
                messages: chat.conversation.messages.len(),
                project: chat.project,
            })
        })
        .collect();
    out.sort_by(|a, b| b.updated.cmp(&a.updated).then(b.id.cmp(&a.id)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mnemo-chat-store-{name}-{}-{}",
            std::process::id(),
            now_secs()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn chat(question: &str, reply: &str) -> Conversation {
        let mut c = Conversation::default();
        c.push_user(question);
        c.start_reply();
        c.append(reply);
        c.end_reply(false);
        c
    }

    #[test]
    fn saves_lists_loads_and_deletes() {
        let dir = temp_dir("round-trip");
        assert!(list(&dir).is_empty(), "a missing folder lists nothing");

        let id = new_id(&dir);
        let mut first = SavedChat::new(id.clone(), chat("What is a cam?", "A shaped lobe."), None);
        save(&dir, &mut first).unwrap();
        let back = load(&dir, &id).unwrap();
        assert_eq!(back, first);

        let id2 = new_id(&dir);
        assert_ne!(id, id2);
        let mut second = SavedChat::new(
            id2.clone(),
            chat("How do gears work?", "Teeth mesh."),
            Some("Engines".into()),
        );
        save(&dir, &mut second).unwrap();

        let all = list(&dir);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, id2, "newest first");
        assert_eq!(all[0].title, "How do gears work?");
        assert_eq!(all[0].messages, 2);
        assert_eq!(all[0].project.as_deref(), Some("Engines"));

        delete(&dir, &id).unwrap();
        assert_eq!(list(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_streaming_reply_is_saved_as_stopped() {
        let dir = temp_dir("streaming");
        let mut c = Conversation::default();
        c.push_user("Explain");
        c.start_reply();
        c.append("Half a");
        let id = new_id(&dir);
        let mut saved = SavedChat::new(id.clone(), c, None);
        save(&dir, &mut saved).unwrap();
        // The chat in memory keeps streaming; the copy on disk is stopped.
        assert!(saved.conversation.is_streaming());
        let back = load(&dir, &id).unwrap();
        assert!(!back.conversation.is_streaming());
        assert!(back.conversation.messages[1].stopped);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_ids_that_could_escape_the_folder() {
        let dir = temp_dir("ids");
        for id in ["", "../x", "a/b", "a.b"] {
            assert!(load(&dir, id).is_err());
            assert!(delete(&dir, id).is_err());
        }
        let mut bad = SavedChat::new("../evil".into(), Conversation::default(), None);
        assert!(save(&dir, &mut bad).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_files_that_are_not_chats() {
        let dir = temp_dir("junk");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), "hi").unwrap();
        std::fs::write(dir.join("broken.chat.json"), "{ not json").unwrap();
        assert!(list(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
