//! Pronunciation practice: a reply's `say` block gives a phrase to say aloud, Whisper
//! writes down what it heard on this computer, and [`compare`] lines the two up word by
//! word to show which words came out right, close or wrong, and which were left out.
//!
//! Whisper hears words, not sounds, so this catches a word said badly enough to be heard
//! as another word (or not at all); it can't grade an accent. The card says so.

use serde::Deserialize;

/// A phrase to say, as the tutor wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Say {
    pub phrase: String,
    /// What it means, in the learner's language.
    pub meaning: String,
    /// A hint on how it sounds ("DON-day ess-TAH").
    pub sounds: String,
}

/// Reads a `say` block's JSON: `{"phrase", "meaning", "sounds"}`; `None` without a phrase.
pub fn parse_block(json: &str) -> Option<Say> {
    #[derive(Deserialize)]
    struct Raw {
        phrase: String,
        #[serde(default)]
        meaning: String,
        #[serde(default)]
        sounds: String,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let phrase = raw.phrase.trim().to_string();
    if phrase.is_empty() || phrase.chars().count() > 200 {
        return None;
    }
    Some(Say {
        phrase,
        meaning: raw.meaning.trim().to_string(),
        sounds: raw.sounds.trim().to_string(),
    })
}

/// How one word of the phrase came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Right,
    /// Heard as a word one or two letters off.
    Close,
    /// Heard as a different word.
    Wrong,
    /// Not heard at all.
    Missed,
}

/// One word of the phrase (as written), how it came out, and what was heard in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub word: String,
    pub mark: Mark,
    pub heard: Option<String>,
}

/// How a try went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub heard: String,
    pub words: Vec<Word>,
    /// Words heard that are not in the phrase.
    pub extra: Vec<String>,
}

impl Attempt {
    pub fn right(&self) -> usize {
        self.words.iter().filter(|w| w.mark == Mark::Right).count()
    }

    /// Every word right, nothing added.
    pub fn perfect(&self) -> bool {
        self.right() == self.words.len() && self.extra.is_empty()
    }

    /// What the learner sends to ask for help with the words that came out wrong.
    pub fn help_request(&self, phrase: &str) -> String {
        let fix: Vec<String> = self
            .words
            .iter()
            .filter(|w| w.mark != Mark::Right)
            .map(|w| match &w.heard {
                Some(h) => format!("“{}” (heard as “{h}”)", w.word),
                None => format!("“{}” (not heard)", w.word),
            })
            .collect();
        format!(
            "I said “{phrase}” and Mnemo heard “{}”. Help me say {} better.",
            self.heard,
            if fix.is_empty() {
                "it".to_string()
            } else {
                fix.join(", ")
            }
        )
    }

    /// One line on how it went.
    pub fn summary(&self) -> String {
        let n = self.words.len();
        let r = self.right();
        if self.perfect() {
            return format!("All {n} words came out clearly.");
        }
        let fix: Vec<&str> = self
            .words
            .iter()
            .filter(|w| w.mark != Mark::Right)
            .map(|w| w.word.as_str())
            .collect();
        if fix.is_empty() {
            format!("All {n} words heard, with something extra: try it again without it.")
        } else {
            format!(
                "{r} of {n} words came out clearly. Work on: {}.",
                fix.join(", ")
            )
        }
    }
}

/// A word for comparing: lower case, no punctuation, accents dropped (Whisper is not
/// reliable about them, and an accent is not what is being checked).
fn plain(word: &str) -> String {
    word.chars()
        .filter_map(|c| {
            let c = c.to_lowercase().next().unwrap_or(c);
            let base = match c {
                'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ñ' => 'n',
                'ç' => 'c',
                'ß' => 's',
                c => c,
            };
            base.is_alphanumeric().then_some(base)
        })
        .collect()
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(str::to_string)
        .filter(|w| !plain(w).is_empty())
        .collect()
}

fn letters_apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let keep = row[j];
            row[j] = (row[j] + 1)
                .min(row[j - 1] + 1)
                .min(prev + usize::from(a[i - 1] != b[j - 1]));
            prev = keep;
        }
    }
    row[b.len()]
}

/// Close enough to count as the same word said a little off.
fn close(a: &str, b: &str) -> bool {
    let n = a.chars().count().max(b.chars().count());
    n >= 3 && letters_apart(a, b) <= (n / 4).max(1)
}

/// Lines up the phrase with what Whisper heard, word by word (the fewest changes, a
/// near-miss counting as a smaller change than a different word).
pub fn compare(phrase: &str, heard: &str) -> Attempt {
    let want = words(phrase);
    let got = words(heard);
    let (wp, gp): (Vec<String>, Vec<String>) = (
        want.iter().map(|w| plain(w)).collect(),
        got.iter().map(|w| plain(w)).collect(),
    );
    let (n, m) = (want.len(), got.len());
    // Costs in halves: a match 0, a near-miss 1, a different word 3, a word left out or
    // added 2.
    let swap = |i: usize, j: usize| {
        if wp[i] == gp[j] {
            0
        } else if close(&wp[i], &gp[j]) {
            1
        } else {
            3
        }
    };
    let mut cost = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in cost.iter_mut().enumerate() {
        row[0] = 2 * i;
    }
    for (j, c) in cost[0].iter_mut().enumerate() {
        *c = 2 * j;
    }
    for i in 1..=n {
        for j in 1..=m {
            cost[i][j] = (cost[i - 1][j - 1] + swap(i - 1, j - 1))
                .min(cost[i - 1][j] + 2)
                .min(cost[i][j - 1] + 2);
        }
    }
    let (mut i, mut j) = (n, m);
    let mut out: Vec<Word> = Vec::new();
    let mut extra: Vec<String> = Vec::new();
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && cost[i][j] == cost[i - 1][j - 1] + swap(i - 1, j - 1) {
            let mark = match swap(i - 1, j - 1) {
                0 => Mark::Right,
                1 => Mark::Close,
                _ => Mark::Wrong,
            };
            out.push(Word {
                word: want[i - 1].clone(),
                mark,
                heard: (mark != Mark::Right).then(|| got[j - 1].clone()),
            });
            i -= 1;
            j -= 1;
        } else if i > 0 && cost[i][j] == cost[i - 1][j] + 2 {
            out.push(Word {
                word: want[i - 1].clone(),
                mark: Mark::Missed,
                heard: None,
            });
            i -= 1;
        } else {
            extra.push(got[j - 1].clone());
            j -= 1;
        }
    }
    out.reverse();
    extra.reverse();
    Attempt {
        heard: heard.trim().to_string(),
        words: out,
        extra,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks(a: &Attempt) -> Vec<Mark> {
        a.words.iter().map(|w| w.mark).collect()
    }

    #[test]
    fn a_clear_try_is_all_right_whatever_the_accents_and_punctuation() {
        let a = compare("¿Dónde está la estación?", "Donde esta la estacion.");
        assert!(a.perfect(), "{a:?}");
        assert_eq!(a.summary(), "All 4 words came out clearly.");
    }

    #[test]
    fn near_misses_wrong_words_and_gaps_are_told_apart() {
        let a = compare("¿Dónde está la estación?", "donde esto estacio");
        assert_eq!(
            marks(&a),
            [Mark::Right, Mark::Close, Mark::Missed, Mark::Close],
            "{a:?}"
        );
        assert_eq!(a.words[1].heard.as_deref(), Some("esto"));
        let b = compare("Je voudrais un café", "je voudrais une fois café");
        assert_eq!(marks(&b)[..2], [Mark::Right, Mark::Right]);
        assert_eq!(b.right(), 3, "{b:?}");
        assert_eq!(b.extra.len(), 1);
        let c = compare("good morning", "good evening");
        assert_eq!(marks(&c), [Mark::Right, Mark::Wrong]);
        assert!(c
            .summary()
            .contains("1 of 2 words came out clearly. Work on: morning."));
        assert_eq!(
            c.help_request("good morning"),
            "I said “good morning” and Mnemo heard “good evening”. Help me say “morning” (heard as “evening”) better."
        );
        let d = compare("hello there", "");
        assert_eq!(marks(&d), [Mark::Missed, Mark::Missed]);
    }

    #[test]
    fn a_block_needs_a_phrase() {
        let s = parse_block(r#"{"phrase": " ¿Dónde está? ", "meaning": "Where is it?"}"#).unwrap();
        assert_eq!(s.phrase, "¿Dónde está?");
        assert!(parse_block(r#"{"phrase": ""}"#).is_none());
        assert!(parse_block("nope").is_none());
    }
}
