//! Sharing a card pack: one `.mnemopack` file (JSON) holding a pack's memory cards, front,
//! back and hint, to send to a friend; opening one adds its cards as the learner's own, in
//! a pack of that name. Review history and palace places stay behind: they are personal.

use serde::{Deserialize, Serialize};

use crate::flash::{pack_name, Flash};

/// The file extension of a shared pack.
pub const EXTENSION: &str = "mnemopack";

const FORMAT: &str = "mnemo-pack";

/// Most cards read from one file.
pub const MAX_CARDS: usize = 2_000;

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    pack: String,
    cards: Vec<SharedCard>,
}

#[derive(Serialize, Deserialize)]
struct SharedCard {
    front: String,
    back: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    hint: String,
}

/// A pack's cards as a shared file's text.
pub fn export(pack: &str, cards: &[&Flash]) -> String {
    let file = File {
        format: FORMAT.to_string(),
        version: 1,
        pack: pack_name(pack),
        cards: cards
            .iter()
            .map(|c| SharedCard {
                front: c.front.clone(),
                back: c.back.clone(),
                hint: c.hint.clone(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// The pack name and cards in a shared file's text (cards come back as the learner's own,
/// in that pack), or why it can't be read.
pub fn import(text: &str) -> Result<(String, Vec<Flash>), &'static str> {
    let file: File = serde_json::from_str(text).map_err(|_| "This isn't a Mnemo card pack.")?;
    if file.format != FORMAT {
        return Err("This isn't a Mnemo card pack.");
    }
    if file.version > 1 {
        return Err("This pack was made by a newer Mnemo.");
    }
    let pack = match pack_name(&file.pack) {
        p if p.is_empty() => "Shared".to_string(),
        p => p,
    };
    let cards: Vec<Flash> = file
        .cards
        .into_iter()
        .take(MAX_CARDS)
        .filter_map(|c| Flash::new(&c.front, &c.back, &c.hint, None))
        .map(|f| f.by_me().in_pack(&pack))
        .collect();
    if cards.is_empty() {
        return Err("The pack has no cards.");
    }
    Ok((pack, cards))
}

/// A file name for a pack: its name with characters a file name can't hold left out.
pub fn file_name(pack: &str) -> String {
    let name: String = pack_name(pack)
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let name = name.trim().trim_start_matches('.');
    format!(
        "{}.{EXTENSION}",
        if name.is_empty() { "Cards" } else { name }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_goes_out_and_comes_back() {
        let a = Flash::new("Camshaft speed?", "Half the crank's", "Valves", None)
            .unwrap()
            .in_pack("Engines");
        let b = Flash::new("Strokes?", "Four", "", None).unwrap();
        let text = export("Engines", &[&a, &b]);
        assert!(!text.contains("streak") && !text.contains("place"));
        let (pack, cards) = import(&text).unwrap();
        assert_eq!(pack, "Engines");
        assert_eq!(cards.len(), 2);
        assert!(cards.iter().all(|c| c.mine && c.pack == "Engines"));
        assert_eq!(cards[0].hint, "Valves");
        assert_eq!(import("{}"), Err("This isn't a Mnemo card pack."));
        assert_eq!(
            import(r#"{"format":"mnemo-pack","version":1,"pack":"","cards":[]}"#),
            Err("The pack has no cards.")
        );
        assert_eq!(file_name("Biology: cells"), "Biology cells.mnemopack");
        assert_eq!(file_name(" "), "Cards.mnemopack");
    }
}
