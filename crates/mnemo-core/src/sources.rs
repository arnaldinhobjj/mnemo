//! Teach from my sources: the files in a project's `sources/` folder (PDFs, notes, saved
//! web pages) are read and handed to the tutor, which teaches from them and cites where
//! each claim comes from: a PDF's page, or a numbered section of any other file.
//!
//! Only text is read: a scanned PDF with no text layer gives nothing, and slides need
//! exporting as PDF first. What is sent is capped ([`MAX_CHARS`]); files past the cap are
//! named, so the tutor can say they were left out.

use std::io;
use std::path::{Path, PathBuf};

/// The project folder sources live in.
pub const FOLDER: &str = "sources";

/// File kinds read, by extension (lower case).
pub const KINDS: [&str; 7] = ["pdf", "md", "markdown", "txt", "html", "htm", "csv"];

/// Most characters of sources sent with one question (about 35,000 tokens).
pub const MAX_CHARS: usize = 140_000;

/// About how long a section of a file without pages is.
pub const SECTION_CHARS: usize = 2_500;

/// One source, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Its path under `sources/`, with "/" between folders.
    pub name: String,
    /// Its pages (a PDF) or sections (anything else), in order.
    pub parts: Vec<String>,
    /// Whether `parts` are real pages.
    pub paged: bool,
}

impl Source {
    /// How part `i` (from 0) is cited: "p. 3" or "§ 3".
    pub fn label(&self, i: usize) -> String {
        if self.paged {
            format!("p. {}", i + 1)
        } else {
            format!("§ {}", i + 1)
        }
    }

    fn chars(&self) -> usize {
        self.parts.iter().map(|p| p.chars().count()).sum()
    }
}

/// Whether `path` is a kind of file read as a source.
pub fn readable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| KINDS.contains(&e.to_lowercase().as_str()))
}

/// The readable files in the project's `sources/` (and one level of folders in it),
/// sorted by name.
pub fn files(root: &Path) -> Vec<PathBuf> {
    let dir = root.join(FOLDER);
    let mut out = Vec::new();
    let walk = |d: &Path, out: &mut Vec<PathBuf>, deeper: &mut Vec<PathBuf>| {
        if let Ok(entries) = std::fs::read_dir(d) {
            for e in entries.flatten() {
                let p = e.path();
                let hidden = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.'));
                if hidden {
                    continue;
                }
                if p.is_dir() {
                    deeper.push(p);
                } else if readable(&p) {
                    out.push(p);
                }
            }
        }
    };
    let mut folders = Vec::new();
    walk(&dir, &mut out, &mut folders);
    for f in folders {
        walk(&f, &mut out, &mut Vec::new());
    }
    out.sort();
    out
}

/// Reads one file as a source; `None` when it has no text.
pub fn read(root: &Path, path: &Path) -> Option<Source> {
    let name = path
        .strip_prefix(root.join(FOLDER))
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    let (parts, paged) = if ext == "pdf" {
        let bytes = std::fs::read(path).ok()?;
        // The PDF reader can panic on damaged files: a bad source is skipped.
        let pages = std::panic::catch_unwind(|| pdf_pages(&bytes)).ok()??;
        (pages.iter().map(|p| tidy(p)).collect::<Vec<_>>(), true)
    } else {
        let raw = std::fs::read(path).ok()?;
        let text = String::from_utf8_lossy(&raw);
        let text = if ext == "html" || ext == "htm" {
            strip_html(&text)
        } else {
            text.into_owned()
        };
        (sections(&tidy(&text)), false)
    };
    parts
        .iter()
        .any(|p| !p.trim().is_empty())
        .then_some(Source { name, parts, paged })
}

/// Every source in the project.
pub fn load(root: &Path) -> Vec<Source> {
    files(root).iter().filter_map(|p| read(root, p)).collect()
}

/// Copies `from` into the project's `sources/`, keeping its name (with " 2", " 3"… added
/// when one is already there). Returns where it went.
pub fn add(root: &Path, from: &Path) -> io::Result<PathBuf> {
    if !readable(from) {
        return Err(io::Error::other(format!(
            "Mnemo reads {} files as sources",
            KINDS.join(", ")
        )));
    }
    let dir = root.join(FOLDER);
    std::fs::create_dir_all(&dir)?;
    let stem = from
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("source");
    let ext = from.extension().and_then(|e| e.to_str()).unwrap_or("txt");
    let mut to = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{stem} {n}.{ext}"));
        n += 1;
    }
    std::fs::copy(from, &to)?;
    Ok(to)
}

/// Collapses runs of blank lines and trailing spaces.
fn tidy(text: &str) -> String {
    let mut out = String::new();
    let mut blank = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(line);
    }
    out
}

/// Splits text into sections of about [`SECTION_CHARS`], at paragraph breaks where it can.
pub fn sections(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for para in text.split("\n\n") {
        if !cur.is_empty() && cur.chars().count() + para.chars().count() > SECTION_CHARS {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push_str("\n\n");
        }
        cur.push_str(para);
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// The text of an HTML page: tags, scripts and styles taken out, common entities read.
pub fn strip_html(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tag = &rest[start..];
        let lower: String = tag.chars().take(8).collect::<String>().to_lowercase();
        let skip_to = if lower.starts_with("<script") {
            Some("</script>")
        } else if lower.starts_with("<style") {
            Some("</style>")
        } else {
            None
        };
        if let Some(end_tag) = skip_to {
            let lower_tag = tag.to_lowercase();
            match lower_tag.find(end_tag) {
                Some(e) => rest = &tag[e + end_tag.len()..],
                None => return entities(&out),
            }
            continue;
        }
        let Some(end) = tag.find('>') else {
            return entities(&out);
        };
        let name: String = tag[1..end]
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        if matches!(
            name.as_str(),
            "p" | "br" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        ) {
            out.push_str("\n\n");
        }
        rest = &tag[end + 1..];
    }
    out.push_str(rest);
    entities(&out)
}

fn entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// The rule for teaching from sources.
pub const RULE: &str = "The learner added their own sources to this project; they are below. \
Teach from them first: take explanations, examples, terms and checks from what they say. \
After each claim taken from a source, cite where it is, in square brackets, as [file name, \
p. N] for a PDF page or [file name, § N] for a section of another file, using the numbers \
given below. Never cite a page or section that does not say it. When the sources don't \
cover what the learner asks, say so in a few words, then teach it from general knowledge \
without a citation.";

/// The sources as the tutor reads them, at most [`MAX_CHARS`]; empty with no sources.
pub fn context(sources: &[Source]) -> String {
    if sources.is_empty() {
        return String::new();
    }
    let mut out = format!("{RULE}\n");
    let mut used = 0;
    let mut left_out: Vec<&str> = Vec::new();
    for s in sources {
        if used + s.chars() > MAX_CHARS {
            left_out.push(&s.name);
            continue;
        }
        used += s.chars();
        out.push_str(&format!("\n<source name=\"{}\">\n", s.name));
        for (i, part) in s.parts.iter().enumerate() {
            if part.trim().is_empty() {
                continue;
            }
            out.push_str(&format!("[{}]\n{}\n\n", s.label(i), part.trim()));
        }
        out.push_str("</source>\n");
    }
    if !left_out.is_empty() {
        out.push_str(&format!(
            "\nLeft out for length (say so if the learner asks about them): {}.\n",
            left_out.join(", ")
        ));
    }
    out
}

/// A PDF's text, page by page.
#[cfg(not(target_arch = "wasm32"))]
fn pdf_pages(bytes: &[u8]) -> Option<Vec<String>> {
    pdf_extract::extract_text_from_mem_by_pages(bytes).ok()
}

/// The PDF reader isn't built for the browser.
#[cfg(target_arch = "wasm32")]
fn pdf_pages(_: &[u8]) -> Option<Vec<String>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mnemo-sources-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn html_becomes_text() {
        let html = "<html><head><style>p{}</style><script>x<1</script></head><body>\
<h1>Cams</h1><p>A cam&nbsp;lobe &amp; its follower.</p></body></html>";
        let t = tidy(&strip_html(html));
        assert_eq!(t, "Cams\n\nA cam lobe & its follower.");
    }

    #[test]
    fn long_text_splits_at_paragraphs() {
        let para = "word ".repeat(200);
        let text = [para.trim(); 7].join("\n\n");
        let s = sections(&text);
        assert!(s.len() >= 3, "{}", s.len());
        assert!(s.iter().all(|p| p.chars().count() <= SECTION_CHARS + 1000));
        assert_eq!(s.join("\n\n"), text);
    }

    #[test]
    fn reads_adds_and_cites_project_sources() {
        let root = temp("read");
        let dir = root.join(FOLDER);
        std::fs::create_dir_all(dir.join("week 1")).unwrap();
        std::fs::write(
            dir.join("cams.md"),
            "# Cams\n\n\n\nThe camshaft turns at half speed.  \n",
        )
        .unwrap();
        std::fs::write(
            dir.join("week 1").join("valves.txt"),
            "Each valve opens once.",
        )
        .unwrap();
        std::fs::write(dir.join("photo.jpg"), "not text").unwrap();
        std::fs::write(dir.join(".hidden.md"), "secret").unwrap();
        let all = load(&root);
        let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["cams.md", "week 1/valves.txt"]);
        assert_eq!(
            all[0].parts,
            ["# Cams\n\nThe camshaft turns at half speed."]
        );
        assert_eq!(all[0].label(0), "§ 1");
        let ctx = context(&all);
        assert!(ctx.starts_with(RULE));
        assert!(ctx.contains("<source name=\"cams.md\">\n[§ 1]\n# Cams"));
        assert!(!ctx.contains("Left out"));
        // Adding keeps the name, numbering a second copy.
        let outside = root.join("cams.md");
        std::fs::write(&outside, "Other notes").unwrap();
        let to = add(&root, &outside).unwrap();
        assert_eq!(to, dir.join("cams 2.md"));
        assert!(add(&root, &dir.join("photo.jpg")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sources_past_the_cap_are_named_not_sent() {
        let big = Source {
            name: "big.txt".into(),
            parts: vec!["x".repeat(MAX_CHARS)],
            paged: false,
        };
        let small = Source {
            name: "small.pdf".into(),
            parts: vec!["Page one".into(), "Page two".into()],
            paged: true,
        };
        let ctx = context(&[small.clone(), big]);
        assert!(ctx.contains("[p. 2]\nPage two"));
        assert!(ctx
            .ends_with("Left out for length (say so if the learner asks about them): big.txt.\n"));
        assert_eq!(context(&[]), "");
    }
}
