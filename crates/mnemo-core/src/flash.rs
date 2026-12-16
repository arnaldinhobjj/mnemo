//! Memory cards: a question on the front, the answer on the back, like a paper flashcard.
//! The learner writes their own, and Claude makes them while teaching (a ```` ```cards ````
//! block at the end of a lesson). They live in the review deck with the quick checks
//! ([`crate::checks::Check::Flash`]), so they come back on the same ladder, in the same
//! review, counted by the same badge and reminder.
//!
//! A card can point at an object in the memory palace. Its **Hint** then shows where that
//! object stands and what it looks like (the picture, never the idea's name), so the
//! learner walks to it in their head and reads the answer off it. A card without one can
//! carry a hint in words instead.
//!
//! The learner marks their own answer (remembered, half, missed), as on a palace walk.
//! That moves the card along the ladder but is never proof of learning for an idea: a
//! self-mark is the learner's own judgement, which is weak evidence beside an answer the
//! app or Claude marks.
//!
//! A picture card (Anki's image occlusion, to-do item 22) shows a diagram or photo with
//! boxes over its labels: every box is covered and one is marked, and the back is what that
//! box hides. One card per box, made together from one picture ([`occlusion`]).

use serde::{Deserialize, Serialize};

use crate::palace::Palace;

/// Most cards one reply may add, so a runaway reply cannot flood the deck.
pub const MAX_PER_REPLY: usize = 8;

/// The palace object a card's hint comes from: its house's topic and its title, as the
/// lesson stored them ([`Palace::locate`] still finds it after a rename or a move).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    #[serde(default)]
    pub topic: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Flash {
    pub front: String,
    pub back: String,
    /// A hint in words, used when the card has no palace object (or it is gone).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// The pack the learner keeps it in ("Biology", "Exam week"); empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pack: String,
    /// The learner wrote it, or kept a generated one as their own. Cards Claude made
    /// have it unset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mine: bool,
    /// A picture card: the picture, its covered boxes and the one asked about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
}

/// One box over a picture, in thousandths of its width and height from the top left, so
/// it stays put however large the picture is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cover {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

/// Thousandths: a cover's whole span.
pub const SPAN: u16 = 1000;

/// The smallest box side kept, in thousandths (a slip of the mouse makes none).
pub const MIN_SIDE: u16 = 12;

/// Most boxes on one picture.
pub const MAX_COVERS: usize = 24;

impl Cover {
    /// The box between two corners given as fractions of the picture (any order), clamped
    /// to the picture; `None` when it is too thin to be meant.
    pub fn between(a: (f32, f32), b: (f32, f32)) -> Option<Cover> {
        let t = |v: f32| (v.clamp(0.0, 1.0) * SPAN as f32).round() as u16;
        let (x0, x1) = (t(a.0.min(b.0)), t(a.0.max(b.0)));
        let (y0, y1) = (t(a.1.min(b.1)), t(a.1.max(b.1)));
        (x1 - x0 >= MIN_SIDE && y1 - y0 >= MIN_SIDE).then_some(Cover {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    }

    /// Whether the point (fractions of the picture) is inside it.
    pub fn holds(&self, p: (f32, f32)) -> bool {
        let (x, y) = (p.0 * SPAN as f32, p.1 * SPAN as f32);
        x >= self.x as f32
            && x <= (self.x + self.w) as f32
            && y >= self.y as f32
            && y <= (self.y + self.h) as f32
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    /// The picture file (kept in the project's `photos/`).
    pub image: String,
    pub covers: Vec<Cover>,
    /// The box this card asks about.
    pub ask: usize,
}

/// The cards for a picture with boxes over its labels: one per box that has an answer,
/// each showing every box covered and asking about its own. `title` names the picture
/// on the fronts ("Heart diagram: what is under box 2?"), which keeps them apart in the
/// deck. Boxes left without an answer stay covered on every card but get none of their own.
pub fn occlusion(image: &str, title: &str, boxes: &[(Cover, String)]) -> Vec<Flash> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if title.is_empty() {
        "Picture".to_string()
    } else {
        title
    };
    let covers: Vec<Cover> = boxes.iter().take(MAX_COVERS).map(|(c, _)| *c).collect();
    boxes
        .iter()
        .take(MAX_COVERS)
        .enumerate()
        .filter_map(|(i, (_, label))| {
            let mut card = Flash::new(
                &format!("{title}: what is under box {}?", i + 1),
                label,
                "",
                None,
            )?;
            card.picture = Some(Picture {
                image: image.to_string(),
                covers: covers.clone(),
                ask: i,
            });
            Some(card)
        })
        .collect()
}

/// How a request for more cards like one of the learner's own begins (the mock and the
/// prompt match it).
pub const MORE_LIKE: &str = "Make me 3 more memory cards like this one";

/// The learner's message asking Claude for more cards like `card`, for the same pack.
pub fn more_like(card: &Flash) -> String {
    let pack = if card.pack.is_empty() {
        String::new()
    } else {
        format!(" for my “{}” pack", card.pack)
    };
    format!(
        "{MORE_LIKE}{pack}: “{}” (answer: “{}”).",
        card.front, card.back
    )
}

/// What stands in for the hidden phrase on a cloze card's front.
pub const GAP: &str = "[…]";

/// Cloze cards from one sentence: each phrase in square brackets becomes a card whose
/// front is the sentence with that phrase hidden (the others shown, brackets taken off)
/// and whose back is the phrase. Empty when the sentence has no bracketed phrase. At most
/// [`MAX_PER_REPLY`] cards.
pub fn cloze(sentence: &str) -> Vec<(String, String)> {
    // Split into plain text and bracketed phrases, in order.
    let mut parts: Vec<(bool, String)> = Vec::new();
    let mut rest = sentence.trim();
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find(']').map(|c| open + c) else {
            break;
        };
        let phrase = rest[open + 1..close].trim();
        parts.push((false, rest[..open].to_string()));
        if phrase.is_empty() || phrase == "…" {
            parts.push((false, rest[open..=close].to_string()));
        } else {
            parts.push((true, phrase.to_string()));
        }
        rest = &rest[close + 1..];
    }
    parts.push((false, rest.to_string()));
    let hidden: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].0).collect();
    hidden
        .iter()
        .take(MAX_PER_REPLY)
        .map(|&h| {
            let front: String = parts
                .iter()
                .enumerate()
                .map(|(i, (_, t))| if i == h { GAP } else { t.as_str() })
                .collect();
            let front = front.split_whitespace().collect::<Vec<_>>().join(" ");
            (front, parts[h].1.clone())
        })
        .collect()
}

/// A pack's name as kept: on one line with single spaces.
pub fn pack_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether two pack names are the same pack (case and spacing don't matter).
pub fn same_pack(a: &str, b: &str) -> bool {
    pack_name(a).to_lowercase() == pack_name(b).to_lowercase()
}

/// What the Hint button shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hint {
    /// Where the card's object stands in the palace and what it looks like.
    Palace { house: String, image: String },
    /// The card's own hint.
    Words(String),
}

impl Flash {
    /// A card from what was typed, tidied; `None` unless it has both sides.
    pub fn new(front: &str, back: &str, hint: &str, place: Option<Place>) -> Option<Flash> {
        let (front, back) = (front.trim(), back.trim());
        (!front.is_empty() && !back.is_empty()).then(|| Flash {
            front: front.to_string(),
            back: back.to_string(),
            hint: hint.trim().to_string(),
            place,
            pack: String::new(),
            mine: false,
            picture: None,
        })
    }

    /// The same card, marked as the learner's own.
    pub fn by_me(mut self) -> Flash {
        self.mine = true;
        self
    }

    /// The same card, kept in `pack`.
    pub fn in_pack(mut self, pack: &str) -> Flash {
        self.pack = pack_name(pack);
        self
    }

    /// The card's hint: its palace object when it has one that is still in the palace
    /// (found as the lesson in `chat` stored it), else its own words, else none.
    pub fn hint(&self, palace: &Palace, chat: Option<&str>) -> Option<Hint> {
        let placed = self.place.as_ref().and_then(|p| {
            let (h, i) = palace.locate(chat, &p.topic, &p.title)?;
            let house = palace.houses.get(h)?;
            let item = house.items.get(i)?;
            let image = if item.image.trim().is_empty() {
                item.object.describe()
            } else {
                item.image.trim().to_string()
            };
            Some(Hint::Palace {
                house: house.topic.clone(),
                image,
            })
        });
        placed.or_else(|| (!self.hint.is_empty()).then(|| Hint::Words(self.hint.clone())))
    }
}

/// The cards a reply asks to keep, and the idea they are on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub concept: String,
    pub cards: Vec<Flash>,
}

#[derive(Deserialize)]
struct RawSet {
    #[serde(default)]
    concept: String,
    #[serde(default)]
    topic: String,
    #[serde(default)]
    pack: String,
    #[serde(default)]
    cards: Vec<RawCard>,
}

#[derive(Deserialize)]
struct RawCard {
    #[serde(default)]
    front: String,
    #[serde(default)]
    back: String,
    #[serde(default)]
    hint: String,
    #[serde(default)]
    palace: Option<String>,
}

/// Reads the JSON inside a ```` ```cards ```` block:
/// `{"concept": "...", "topic": "...", "pack": "...", "cards": [{"front", "back", "palace",
/// "hint"}]}`. `palace` is the title of the palace object for that card (in the `topic`
/// house). The cards go in `pack`, or in a pack named after `topic` when there is none.
/// Cards missing a side, and repeats of a front, are dropped; `None` when none is left.
pub fn parse_block(json: &str) -> Option<Set> {
    let raw: RawSet = serde_json::from_str(json.trim()).ok()?;
    let topic = raw.topic.trim().to_string();
    let pack = if raw.pack.trim().is_empty() {
        pack_name(&topic)
    } else {
        pack_name(&raw.pack)
    };
    let mut cards: Vec<Flash> = Vec::new();
    for c in raw.cards {
        let place = c
            .palace
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case("none"))
            .map(|title| Place {
                topic: topic.clone(),
                title,
            });
        let Some(card) = Flash::new(&c.front, &c.back, &c.hint, place) else {
            continue;
        };
        if cards
            .iter()
            .any(|k| k.front.eq_ignore_ascii_case(&card.front))
        {
            continue;
        }
        cards.push(card.in_pack(&pack));
        if cards.len() == MAX_PER_REPLY {
            break;
        }
    }
    (!cards.is_empty()).then(|| Set {
        concept: raw.concept.split_whitespace().collect::<Vec<_>>().join(" "),
        cards,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_picture_makes_one_card_per_labelled_box() {
        use super::*;
        let a = Cover::between((0.5, 0.5), (0.1, 0.2)).unwrap();
        assert_eq!(
            a,
            Cover {
                x: 100,
                y: 200,
                w: 400,
                h: 300
            }
        );
        assert!(a.holds((0.3, 0.3)) && !a.holds((0.6, 0.3)));
        assert_eq!(Cover::between((0.5, 0.5), (0.505, 0.9)), None, "too thin");
        let b = Cover::between((0.6, 0.6), (2.0, 0.7)).unwrap();
        assert_eq!(b.x + b.w, SPAN, "clamped to the picture");
        let c = Cover::between((0.0, 0.0), (0.1, 0.1)).unwrap();
        let cards = occlusion(
            "/p/heart.png",
            "  Heart   diagram ",
            &[
                (a, "Left atrium".to_string()),
                (b, " ".to_string()),
                (c, "Aorta".to_string()),
            ],
        );
        assert_eq!(cards.len(), 2, "the unlabelled box makes no card");
        assert_eq!(cards[0].front, "Heart diagram: what is under box 1?");
        assert_eq!(cards[1].front, "Heart diagram: what is under box 3?");
        assert_eq!(cards[1].back, "Aorta");
        let p = cards[1].picture.as_ref().unwrap();
        assert_eq!((p.covers.len(), p.ask), (3, 2), "every box stays covered");
        let json = serde_json::to_string(&cards[1]).unwrap();
        assert_eq!(serde_json::from_str::<Flash>(&json).unwrap(), cards[1]);
    }

    use super::*;
    use crate::palace::{Item, Object, Recall};

    fn palace() -> Palace {
        let mut p = Palace::default();
        p.add(
            "Cars",
            Item {
                title: "Half speed".into(),
                image: "A bed covered in moss with a clock on top".into(),
                object: Object {
                    base: "bed".into(),
                    ..Default::default()
                },
                content: "c".into(),
                created: 0,
                chat: Some("chat1".into()),
                first_title: String::new(),
                recall: Recall::default(),
            },
        );
        p
    }

    #[test]
    fn reads_a_cards_block() {
        let set = parse_block(
            r#"{"concept": "Why the  camshaft turns at half speed", "topic": "Cars", "cards": [
            {"front": " How fast does the cam turn? ", "back": "Half crank speed", "palace": "Half speed"},
            {"front": "how fast does the cam turn?", "back": "Again"},
            {"front": "No back", "back": " "},
            {"front": "Strokes in a cycle?", "back": "Four", "palace": "none", "hint": "Count them"}]}"#,
        )
        .unwrap();
        assert_eq!(set.concept, "Why the camshaft turns at half speed");
        assert_eq!(
            set.cards.len(),
            2,
            "a repeat and a one-sided card are dropped"
        );
        assert_eq!(set.cards[0].front, "How fast does the cam turn?");
        assert_eq!(
            set.cards[0].place,
            Some(Place {
                topic: "Cars".into(),
                title: "Half speed".into()
            })
        );
        assert_eq!(set.cards[1].place, None);
        assert_eq!(set.cards[1].hint, "Count them");
        // With no pack named, the cards go in one named after the topic.
        assert_eq!(set.cards[0].pack, "Cars");
        let named = parse_block(
            r#"{"topic": "Cars", "pack": " Engine  basics ", "cards": [{"front": "Q", "back": "A"}]}"#,
        )
        .unwrap();
        assert_eq!(named.cards[0].pack, "Engine basics");
        assert!(same_pack("engine basics", " Engine  Basics") && !same_pack("Cars", "Car"));
        // Generated cards are not the learner's; asking for more names the card and pack.
        assert!(!named.cards[0].mine);
        let mine = Flash::new("Where?", "Leaves", "", None)
            .unwrap()
            .in_pack("Biology")
            .by_me();
        assert_eq!(
            more_like(&mine),
            "Make me 3 more memory cards like this one for my “Biology” pack: “Where?” \
(answer: “Leaves”)."
        );
        assert!(serde_json::to_string(&mine)
            .unwrap()
            .contains("\"mine\":true"));
        assert!(parse_block("not json").is_none());
        assert!(parse_block(r#"{"cards": []}"#).is_none());
        let many: Vec<String> = (0..20)
            .map(|i| format!(r#"{{"front": "Q{i}", "back": "A"}}"#))
            .collect();
        let set = parse_block(&format!(r#"{{"cards": [{}]}}"#, many.join(","))).unwrap();
        assert_eq!(set.cards.len(), MAX_PER_REPLY);
    }

    #[test]
    fn the_hint_is_the_palace_object_then_the_words() {
        let p = palace();
        let place = Some(Place {
            topic: "Cars".into(),
            title: "Half speed".into(),
        });
        let card = Flash::new("Q", "A", "in words", place).unwrap();
        // The picture and the house, never the object's title (it names the idea).
        assert_eq!(
            card.hint(&p, None),
            Some(Hint::Palace {
                house: "Cars".into(),
                image: "A bed covered in moss with a clock on top".into()
            })
        );
        // The object gone from the palace: the card's own words.
        assert_eq!(
            card.hint(&Palace::default(), None),
            Some(Hint::Words("in words".into()))
        );
        // Renamed since: still found through the chat that stored it.
        let mut renamed = p.clone();
        renamed.houses[0].items[0].first_title = "Half speed".into();
        renamed.houses[0].items[0].title = "The 2:1 rule".into();
        assert!(matches!(
            card.hint(&renamed, Some("chat1")),
            Some(Hint::Palace { .. })
        ));
        assert_eq!(Flash::new("Q", "A", "", None).unwrap().hint(&p, None), None);
        assert!(Flash::new(" ", "A", "", None).is_none());
        // Saved without empty fields, and old cards without them load.
        let plain = Flash::new("Q", "A", "", None).unwrap();
        assert_eq!(
            serde_json::to_string(&plain).unwrap(),
            r#"{"front":"Q","back":"A"}"#
        );
        assert_eq!(
            serde_json::from_str::<Flash>(r#"{"front":"Q","back":"A"}"#).unwrap(),
            plain
        );
    }

    #[test]
    fn a_sentence_with_brackets_makes_one_cloze_card_per_phrase() {
        let cards = cloze("The camshaft turns at [half] speed, because each [valve] opens once.");
        assert_eq!(
            cards,
            vec![
                (
                    "The camshaft turns at […] speed, because each valve opens once.".to_string(),
                    "half".to_string()
                ),
                (
                    "The camshaft turns at half speed, because each […] opens once.".to_string(),
                    "valve".to_string()
                ),
            ]
        );
        assert!(cloze("No brackets here.").is_empty());
        assert!(cloze("An empty [] gap and an [unclosed one").is_empty());
    }
}
