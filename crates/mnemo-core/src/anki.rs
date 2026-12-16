//! Anki's plain-text notes (to-do item 23): a pack's memory cards written as a file Anki
//! imports (File → Import), and a file Anki exported ("Notes in Plain Text") read back as
//! cards. The text format, not `.apkg`: it carries front, back and deck, and needs no
//! database. Headers follow Anki's (`#separator:tab`, `#html:false`, `#deck:`,
//! `#columns:`, `#deck column:`, `#guid column:`, `#notetype column:`, `#tags column:`).

use crate::flash::{pack_name, Flash};
use crate::share::MAX_CARDS;

/// The extension of an exported file. Anki reads `.txt`, and a dropped one is told apart
/// from a source by its `#separator` header.
pub const EXTENSION: &str = "txt";

/// A pack's cards as Anki's text notes: Front, Back, and the hint as a third column.
pub fn export(pack: &str, cards: &[&Flash]) -> String {
    let mut out = format!(
        "#separator:tab\n#html:false\n#notetype:Basic\n#deck:{}\n#columns:Front\tBack\tHint\n",
        one_line(&pack_name(pack))
    );
    for c in cards {
        out.push_str(&format!(
            "{}\t{}\t{}\n",
            field(&c.front),
            field(&c.back),
            field(&c.hint)
        ));
    }
    out
}

/// Whether a file's text is Anki's text notes (it begins with Anki's headers).
pub fn looks_like(text: &str) -> bool {
    text.trim_start_matches('\u{feff}')
        .starts_with("#separator:")
}

/// The deck name and the cards in an Anki text export, as the learner's own cards in a
/// pack named after the deck (`fallback` when the file names none).
pub fn import(text: &str, fallback: &str) -> Result<(String, Vec<Flash>), &'static str> {
    let text = text.trim_start_matches('\u{feff}');
    let mut sep = None;
    let mut html = false;
    let mut deck = String::new();
    let mut skip: Vec<usize> = Vec::new();
    let mut deck_col = None;
    let mut body = String::new();
    for line in text.split_inclusive('\n') {
        if body.is_empty() && line.starts_with('#') {
            let line = line.trim_end();
            let (key, value) = line[1..].split_once(':').unwrap_or((&line[1..], ""));
            match key.trim() {
                "separator" => sep = separator(value.trim()),
                "html" => html = value.trim() == "true",
                "deck" => deck = value.trim().to_string(),
                "deck column" => {
                    deck_col = column(value);
                    skip.extend(deck_col);
                }
                "guid column" | "notetype column" | "tags column" => skip.extend(column(value)),
                _ => {}
            }
            continue;
        }
        body.push_str(line);
    }
    let sep = sep.unwrap_or_else(|| guess(&body));
    let mut pack = pack_name(&deck.replace("::", " "));
    let mut cards = Vec::new();
    for row in rows(&body, sep) {
        if deck_col.is_some() && pack.is_empty() {
            if let Some(d) = deck_col.and_then(|i| row.get(i)) {
                pack = pack_name(&d.replace("::", " "));
            }
        }
        let fields: Vec<String> = row
            .iter()
            .enumerate()
            .filter(|(i, _)| !skip.contains(i))
            .map(|(_, f)| {
                if html {
                    from_html(f)
                } else {
                    f.trim().to_string()
                }
            })
            .collect();
        let (front, back) = match fields.as_slice() {
            [f, b, ..] if f.contains("{{c") => (cloze_front(f), cloze_back(f, b)),
            [f, b, ..] => (f.clone(), b.clone()),
            [f] if f.contains("{{c") => (cloze_front(f), cloze_back(f, "")),
            _ => continue,
        };
        let hint = fields.get(2).cloned().unwrap_or_default();
        if let Some(card) = Flash::new(&front, &back, &hint, None) {
            cards.push(card);
        }
        if cards.len() >= MAX_CARDS {
            break;
        }
    }
    if pack.is_empty() {
        pack = match pack_name(fallback) {
            p if p.is_empty() => "From Anki".to_string(),
            p => p,
        };
    }
    if cards.is_empty() {
        return Err("No cards could be read from this Anki file.");
    }
    let cards = cards
        .into_iter()
        .map(|c| c.by_me().in_pack(&pack))
        .collect();
    Ok((pack, cards))
}

/// A file name for a pack's Anki export.
pub fn file_name(pack: &str) -> String {
    let shared = crate::share::file_name(pack);
    let stem = shared.trim_end_matches(crate::share::EXTENSION);
    format!("{stem}anki.{EXTENSION}")
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A field, quoted the way Anki reads it when it holds a tab, a line break or a quote.
fn field(s: &str) -> String {
    if s.contains(['\t', '\n', '"']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn separator(name: &str) -> Option<char> {
    match name.to_ascii_lowercase().as_str() {
        "tab" | "\\t" => Some('\t'),
        "comma" | "," => Some(','),
        "semicolon" | ";" => Some(';'),
        "pipe" | "|" => Some('|'),
        "colon" | ":" => Some(':'),
        "space" | " " => Some(' '),
        _ => name.chars().next(),
    }
}

/// A 1-based column number in a header, as a 0-based index.
fn column(value: &str) -> Option<usize> {
    value
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|n| *n > 0)
        .map(|n| n - 1)
}

/// Tab, then semicolon, then comma: whichever the first line has.
fn guess(body: &str) -> char {
    let first = body.lines().next().unwrap_or_default();
    ['\t', ';', ',']
        .into_iter()
        .find(|c| first.contains(*c))
        .unwrap_or('\t')
}

/// The rows of `body`, with quoted fields (`"…"`, `""` for a quote) that may hold the
/// separator or line breaks.
fn rows(body: &str, sep: char) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut row = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut at_start = true;
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cur.push('"');
                }
                '"' => quoted = false,
                _ => cur.push(c),
            }
            continue;
        }
        match c {
            '"' if at_start => {
                quoted = true;
                at_start = false;
            }
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cur));
                if row.iter().any(|f| !f.trim().is_empty()) {
                    out.push(std::mem::take(&mut row));
                }
                row.clear();
                at_start = true;
            }
            c if c == sep => {
                row.push(std::mem::take(&mut cur));
                at_start = true;
            }
            c => {
                cur.push(c);
                at_start = false;
            }
        }
    }
    row.push(cur);
    if row.iter().any(|f| !f.trim().is_empty()) {
        out.push(row);
    }
    out
}

/// Anki's HTML fields as plain text: line breaks kept, tags and entities gone.
fn from_html(s: &str) -> String {
    let s = s
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</div>", "\n");
    crate::sources::strip_html(&s)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The pieces of a cloze field: `{{c1::answer::hint}}` as `(answer, hint)`, in order.
fn clozes(f: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = f;
    while let Some(i) = rest.find("{{c") {
        let Some(j) = rest[i..].find("}}") else { break };
        let inner = &rest[i + 2..i + j];
        let mut parts = inner.splitn(3, "::");
        let _number = parts.next();
        let answer = parts.next().unwrap_or_default().to_string();
        let hint = parts.next().unwrap_or_default().to_string();
        out.push((answer, hint));
        rest = &rest[i + j + 2..];
    }
    out
}

/// A cloze's front: each gap as `[…]`, or `[hint]` when the gap has one.
fn cloze_front(f: &str) -> String {
    let mut out = String::new();
    let mut rest = f;
    while let Some(i) = rest.find("{{c") {
        let Some(j) = rest[i..].find("}}") else { break };
        out.push_str(&rest[..i]);
        let inner = &rest[i + 2..i + j];
        let hint = inner.splitn(3, "::").nth(2).unwrap_or_default();
        out.push_str(&if hint.is_empty() {
            "[…]".to_string()
        } else {
            format!("[{hint}]")
        });
        rest = &rest[i + j + 2..];
    }
    out.push_str(rest);
    out
}

/// A cloze's back: the answers, then the note's Back Extra field if it has one.
fn cloze_back(f: &str, extra: &str) -> String {
    let answers = clozes(f)
        .into_iter()
        .map(|(a, _)| a)
        .collect::<Vec<_>>()
        .join(", ");
    if extra.trim().is_empty() {
        answers
    } else {
        format!("{answers}\n\n{}", extra.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_goes_to_anki_and_comes_back() {
        let a = Flash::new("Camshaft speed?", "Half the crank's", "Valves", None).unwrap();
        let b = Flash::new("Two \"lines\"?", "One\nTwo", "", None).unwrap();
        let text = export("Engines", &[&a, &b]);
        assert!(text.starts_with("#separator:tab\n#html:false\n"));
        assert!(text.contains("#deck:Engines\n"));
        assert!(text.contains("\"Two \"\"lines\"\"?\"\t\"One\nTwo\"\t\n"));
        assert!(looks_like(&text));
        let (pack, cards) = import(&text, "x").unwrap();
        assert_eq!(pack, "Engines");
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].hint, "Valves");
        assert_eq!(cards[1].front, "Two \"lines\"?");
        assert_eq!(cards[1].back, "One\nTwo");
        assert!(cards.iter().all(|c| c.mine && c.pack == "Engines"));
        assert_eq!(file_name("Engines"), "Engines.anki.txt");
    }

    #[test]
    fn reads_an_anki_export_with_html_columns_and_clozes() {
        let text = "#separator:tab\n#html:true\n#guid column:1\n#notetype column:2\n\
#deck column:3\n#tags column:6\n\
a1b2\tBasic\tBiology::Cells\tWhat makes ATP?<br>(in cells)\tThe <b>mitochondria</b>\tbio\n\
c3d4\tCloze\tBiology::Cells\tThe {{c1::nucleus::control centre}} holds {{c2::DNA}}\t\tbio\n";
        let (pack, cards) = import(text, "file").unwrap();
        assert_eq!(pack, "Biology Cells");
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].front, "What makes ATP?\n(in cells)");
        assert_eq!(cards[0].back, "The mitochondria");
        assert_eq!(cards[1].front, "The [control centre] holds […]");
        assert_eq!(cards[1].back, "nucleus, DNA");
    }

    #[test]
    fn plain_lists_use_the_file_name_and_guess_the_separator() {
        let (pack, cards) = import("hola;hello\nadiós;goodbye\n", "Spanish words").unwrap();
        assert_eq!(pack, "Spanish words");
        assert_eq!(cards[1].back, "goodbye");
        assert!(!looks_like("hola;hello"));
        assert!(import("#separator:tab\n", "x").is_err());
    }
}
