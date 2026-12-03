//! The learner's memory palace: one house per topic, holding one strange object per idea
//! they learned. Each object keeps the lesson it stands for, so clicking it in the 3D palace
//! brings the lesson back.
//!
//! Stored as one JSON file (`palace.json`), written atomically. Items arrive from chat
//! replies as a fenced ```` ```palace ```` block (see [`parse_block`]).

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::chat_store::now_secs;

const FILE: &str = "palace.json";

/// The object that stands for an idea: a piece of furniture, what covers it and what sits
/// on top, chosen by name from the 3D catalogue (unknown names are drawn as a default).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Object {
    pub base: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covering: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_top: Option<String>,
}

/// One remembered idea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Shown when the pointer is over the object, e.g. "Radio waves".
    pub title: String,
    /// The image in words, e.g. "A bed covered in chocolate with a radio on top of it".
    #[serde(default)]
    pub image: String,
    pub object: Object,
    /// The lesson, in Markdown, shown when the object is clicked.
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub created: u64,
    /// The chat the lesson came from, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// How walks through the palace went for this item.
    #[serde(default, skip_serializing_if = "Recall::is_new")]
    pub recall: Recall,
}

/// Recall results for one item, from walks through the palace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Recall {
    /// Times the learner was asked what the object stands for.
    pub tries: u32,
    /// Times they remembered it.
    pub remembered: u32,
    /// When they were last asked (seconds since the epoch).
    pub last: u64,
    /// Whether they remembered it that last time.
    pub last_ok: bool,
}

impl Recall {
    pub fn is_new(&self) -> bool {
        self.tries == 0
    }

    pub fn record(&mut self, remembered: bool, now: u64) {
        self.tries += 1;
        if remembered {
            self.remembered += 1;
        }
        self.last = now;
        self.last_ok = remembered;
    }
}

/// One topic's house.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct House {
    pub topic: String,
    /// Which house style it is built in (index into the 3D catalogue's styles).
    #[serde(default)]
    pub style: usize,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Palace {
    #[serde(default)]
    pub houses: Vec<House>,
}

/// Where a newly added item ended up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub house: usize,
    pub item: usize,
    /// A new house was built for its topic.
    pub new_house: bool,
    /// An item with the same title was already there and was replaced.
    pub replaced: bool,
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

impl Palace {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Loads the palace in `dir`; a missing file is an empty palace.
    pub fn load(dir: &Path) -> io::Result<Palace> {
        match std::fs::read_to_string(Self::path(dir)) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Palace::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(format!(".{FILE}.tmp"));
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, Self::path(dir))
    }

    pub fn item_count(&self) -> usize {
        self.houses.iter().map(|h| h.items.len()).sum()
    }

    /// Puts `item` in the house for `topic` (matched ignoring case and spacing), building a
    /// new house in the next style when there is none. An item with the same title in that
    /// house is replaced, so asking about something again updates it rather than doubling it.
    pub fn add(&mut self, topic: &str, mut item: Item) -> Placed {
        let topic = topic.split_whitespace().collect::<Vec<_>>().join(" ");
        let topic = if topic.is_empty() {
            "Everything else".to_string()
        } else {
            topic
        };
        if item.created == 0 {
            item.created = now_secs();
        }
        let (house, new_house) = match self.houses.iter().position(|h| same(&h.topic, &topic)) {
            Some(h) => (h, false),
            None => {
                self.houses.push(House {
                    topic,
                    style: self.houses.len(),
                    created: item.created,
                    items: vec![],
                });
                (self.houses.len() - 1, true)
            }
        };
        let items = &mut self.houses[house].items;
        match items.iter().position(|i| same(&i.title, &item.title)) {
            Some(i) => {
                items[i] = item;
                Placed {
                    house,
                    item: i,
                    new_house,
                    replaced: true,
                }
            }
            None => {
                items.push(item);
                Placed {
                    house,
                    item: items.len() - 1,
                    new_house,
                    replaced: false,
                }
            }
        }
    }

    /// Records one recall answer for an item. Returns false if there is no such item.
    pub fn record_recall(&mut self, house: usize, item: usize, remembered: bool) -> bool {
        match self
            .houses
            .get_mut(house)
            .and_then(|h| h.items.get_mut(item))
        {
            Some(i) => {
                i.recall.record(remembered, now_secs());
                true
            }
            None => false,
        }
    }

    /// Removes one item; a house left empty is removed too.
    pub fn remove(&mut self, house: usize, item: usize) -> Option<Item> {
        let h = self.houses.get_mut(house)?;
        if item >= h.items.len() {
            return None;
        }
        let removed = h.items.remove(item);
        if h.items.is_empty() {
            self.houses.remove(house);
        }
        Some(removed)
    }
}

/// What a chat reply asks to store: a topic and its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    pub topic: String,
    pub items: Vec<Item>,
}

#[derive(Deserialize)]
struct RawBlock {
    #[serde(default)]
    topic: String,
    #[serde(default)]
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    #[serde(default)]
    title: String,
    #[serde(default)]
    image: String,
    #[serde(default)]
    base: String,
    #[serde(default)]
    covering: Option<String>,
    #[serde(default)]
    on_top: Option<String>,
    #[serde(default)]
    content: String,
}

/// Most items one reply may add, so a runaway reply cannot flood the palace.
pub const MAX_ITEMS_PER_LESSON: usize = 12;

/// Reads the JSON inside a ```` ```palace ```` block:
/// `{"topic": "...", "items": [{"title", "image", "base", "covering", "on_top", "content"}]}`.
/// Items without a title are dropped; `None` when nothing usable is left.
pub fn parse_block(json: &str) -> Option<Lesson> {
    let raw: RawBlock = serde_json::from_str(json.trim()).ok()?;
    let clean = |s: Option<String>| {
        s.map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
    };
    let items: Vec<Item> = raw
        .items
        .into_iter()
        .filter(|i| !i.title.trim().is_empty())
        .take(MAX_ITEMS_PER_LESSON)
        .map(|i| Item {
            title: i.title.trim().to_string(),
            image: i.image.trim().to_string(),
            object: Object {
                base: i.base.trim().to_string(),
                covering: clean(i.covering),
                on_top: clean(i.on_top),
            },
            content: i.content.trim().to_string(),
            created: 0,
            chat: None,
            recall: Recall::default(),
        })
        .collect();
    (!items.is_empty()).then(|| Lesson {
        topic: raw.topic.trim().to_string(),
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str) -> Item {
        Item {
            title: title.into(),
            image: String::new(),
            object: Object {
                base: "bed".into(),
                ..Default::default()
            },
            content: "c".into(),
            created: 0,
            chat: None,
            recall: Recall::default(),
        }
    }

    #[test]
    fn topics_get_houses_and_titles_are_unique() {
        let mut p = Palace::default();
        let a = p.add("Physics", item("Radio waves"));
        assert!(a.new_house && !a.replaced);
        let b = p.add("  physics ", item("Microwaves"));
        assert_eq!((b.house, b.item, b.new_house), (0, 1, false));
        let c = p.add("PHYSICS", item("radio  WAVES"));
        assert!(c.replaced);
        assert_eq!(c.item, 0);
        let d = p.add("Biology", item("Cells"));
        assert_eq!((d.house, p.houses[1].style), (1, 1));
        assert_eq!(p.item_count(), 3);
        assert!(p.houses[0].items[0].created > 0);
        assert_eq!(
            p.add("", item("x")).house,
            2,
            "no topic goes to its own house"
        );
        p.remove(1, 0);
        assert_eq!(p.houses.len(), 2, "an empty house is removed");
    }

    #[test]
    fn recall_results_are_kept() {
        let mut p = Palace::default();
        p.add("Physics", item("Radio waves"));
        assert!(p.record_recall(0, 0, true));
        assert!(p.record_recall(0, 0, false));
        assert!(!p.record_recall(0, 5, true));
        let r = p.houses[0].items[0].recall;
        assert_eq!((r.tries, r.remembered, r.last_ok), (2, 1, false));
        assert!(r.last > 0);
        // Items saved before recall existed still load.
        let old: Item = serde_json::from_str(r#"{"title":"x","object":{"base":"bed"}}"#).unwrap();
        assert!(old.recall.is_new());
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("mnemo-palace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Palace::load(&dir).unwrap(), Palace::default());
        let mut p = Palace::default();
        p.add("Physics", item("Radio waves"));
        p.save(&dir).unwrap();
        assert_eq!(Palace::load(&dir).unwrap(), p);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parses_the_reply_block() {
        let lesson = parse_block(
            r#"{"topic": "Physics", "items": [
                {"title": "Radio waves", "image": "A bed covered in chocolate with a radio on top of it",
                 "base": "bed", "covering": "chocolate", "on_top": "radio",
                 "content": "Radio waves are one of the ..."},
                {"title": "  ", "base": "sofa"},
                {"title": "Microwaves", "base": "stove", "covering": "none"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(lesson.topic, "Physics");
        assert_eq!(lesson.items.len(), 2);
        assert_eq!(lesson.items[0].object.on_top.as_deref(), Some("radio"));
        assert_eq!(lesson.items[1].object.covering, None);
        assert!(parse_block("not json").is_none());
        assert!(parse_block(r#"{"topic":"x","items":[]}"#).is_none());
    }
}
