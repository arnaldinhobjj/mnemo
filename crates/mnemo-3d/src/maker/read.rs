//! Reading a `model` block: lines into segments, words into numbers. Forgiving on purpose,
//! because a language model writes the text: units may be stuck on or stand apart, commas and
//! brackets are optional, and sums may have spaces in them.

use std::collections::HashMap;

use serde_json::Value;

/// Values of the learner's sliders, by slug.
pub type Values = HashMap<String, f32>;

/// One `keyword words…` piece between two `|`s.
#[derive(Debug, Clone, PartialEq)]
pub struct Seg {
    /// First word, lower case, without a trailing colon.
    pub key: String,
    /// Everything after it, as written.
    pub rest: String,
}

/// One part as written, before repeats are worked out.
#[derive(Debug, Clone, PartialEq)]
pub struct PartLine {
    pub line: usize,
    pub name: String,
    pub segs: Vec<Seg>,
    /// Lines starting with `+`: more shapes for the same part.
    pub more: Vec<Vec<Seg>>,
}

/// A slider the learner can move.
#[derive(Debug, Clone, PartialEq)]
pub struct Slider {
    /// The word the model's lines use for its value.
    pub name: String,
    pub label: String,
    pub unit: String,
    pub min: f32,
    pub max: f32,
    pub value: f32,
}

/// A whole block as written.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Doc {
    pub title: String,
    pub note: String,
    pub units: String,
    pub gravity: Option<String>,
    pub ground: Option<String>,
    pub view: Option<String>,
    pub sliders: Vec<Slider>,
    pub parts: Vec<PartLine>,
    pub problems: Vec<String>,
}

pub const MAX_SLIDERS: usize = 4;
const MAX_TEXT: usize = 64_000;
const MAX_LINES: usize = 400;
const MAX_PROBLEMS: usize = 40;
/// Longest single sum: keeps the reader's recursion shallow.
const MAX_SUM: usize = 160;

impl Doc {
    pub fn problem(&mut self, line: usize, what: impl AsRef<str>) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems
                .push(format!("line {line}: {}", what.as_ref()));
        }
    }

    /// Reads a block in either form: JSON when it starts with `{`, lines otherwise.
    pub fn read(text: &str) -> Doc {
        let mut end = text.len().min(MAX_TEXT);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let text = unfenced(&text[..end]);
        if text.starts_with('{') {
            if let Ok(v) = serde_json::from_str::<Value>(text) {
                return Doc::read_lines(&json_to_lines(&v));
            }
        }
        Doc::read_lines(text)
    }

    fn read_lines(text: &str) -> Doc {
        let mut doc = Doc::default();
        for (i, raw) in text.lines().take(MAX_LINES).enumerate() {
            let n = i + 1;
            let line = raw.trim();
            let line = line.strip_prefix("- ").unwrap_or(line).trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            if let Some(more) = line.strip_prefix('+') {
                match doc.parts.last_mut() {
                    Some(p) => p.more.push(segments(more)),
                    None => doc.problem(n, "a + line needs a part above it"),
                }
                continue;
            }
            let (head, rest) = split_word(line);
            let key = head.trim_end_matches(':').to_lowercase();
            let rest = rest.trim_start_matches(':').trim().to_string();
            match key.as_str() {
                "title" | "name" | "model" => doc.title = rest,
                "note" | "about" => doc.note = rest,
                "units" | "unit" => doc.units = rest.to_lowercase(),
                "gravity" => doc.gravity = Some(rest),
                "ground" | "floor" => doc.ground = Some(rest),
                "view" | "camera" => doc.view = Some(rest),
                "slider" | "control" => match read_slider(&rest) {
                    Some(s) if doc.sliders.iter().any(|o| o.name == s.name) => {
                        doc.problem(n, "there is already a slider with that name")
                    }
                    Some(_) if doc.sliders.len() >= MAX_SLIDERS => {
                        doc.problem(n, "at most four sliders")
                    }
                    Some(s) => doc.sliders.push(s),
                    None => doc.problem(n, "a slider needs a name, a lowest and a highest value"),
                },
                "part" => {
                    let (name, tail) = rest.split_once('|').unwrap_or((&rest, ""));
                    let name = name.trim().trim_matches('"').trim();
                    if name.is_empty() {
                        doc.problem(n, "a part needs a name");
                        continue;
                    }
                    doc.parts.push(PartLine {
                        line: n,
                        name: name.chars().take(60).collect(),
                        segs: segments(tail),
                        more: Vec::new(),
                    });
                }
                _ => doc.problem(n, format!("skipped, it starts with \"{key}\"")),
            }
        }
        doc
    }

    /// Every slider's starting value.
    pub fn starting_values(&self) -> Values {
        self.sliders
            .iter()
            .map(|s| (s.name.clone(), s.value))
            .collect()
    }
}

/// The text inside a ``` fence, when the fence itself was passed along.
fn unfenced(text: &str) -> &str {
    let t = text.trim();
    let Some(open) = t.strip_prefix("```") else {
        return t;
    };
    let body = open.split_once('\n').map_or("", |(_, b)| b);
    body.trim_end().trim_end_matches("```").trim()
}

fn split_word(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], s[i..].trim()),
        None => (s, ""),
    }
}

fn segments(s: &str) -> Vec<Seg> {
    s.split('|')
        .filter_map(|p| {
            let (k, rest) = split_word(p);
            // `note:text` and `colour=red` without a space.
            let (k, rest) = match k.find([':', '=']) {
                Some(i) if i + 1 < k.len() => (&k[..i], format!("{} {rest}", &k[i + 1..])),
                _ => (k, rest.trim_start_matches([':', '=']).trim().to_string()),
            };
            let key = k.trim_end_matches([':', '=']).to_lowercase();
            (!key.is_empty()).then_some(Seg { key, rest })
        })
        .take(40)
        .collect()
}

/// Lower case letters, digits and underscores only: how names are compared.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

/// `length 0.5 2 1 m | Length of the string`: name, lowest, highest, start, unit, label.
fn read_slider(rest: &str) -> Option<Slider> {
    let (head, label) = rest.split_once('|').unwrap_or((rest, ""));
    let head = head.replace("..", " ").replace(['=', ',', ':'], " ");
    let none = Values::new();
    let (mut name, mut unit, mut numbers) = (Vec::new(), String::new(), Vec::new());
    for w in head.split_whitespace() {
        let starts_number = w
            .trim_start_matches(['-', '+', '.'])
            .starts_with(|c: char| c.is_ascii_digit());
        if starts_number {
            let (v, u) = sum(w, &none)?;
            numbers.push(v);
            if let Some(u) = u {
                unit = u;
            }
        } else if numbers.is_empty() {
            name.push(w);
        } else if !matches!(w, "to" | "start" | "from" | "at" | "-") {
            unit = w.to_string();
        }
    }
    let name = slug(&name.join(" "));
    let (&min, &max) = (numbers.first()?, numbers.get(1)?);
    let (min, max) = (min.min(max), min.max(max));
    if name.is_empty() || max - min <= 0.0 {
        return None;
    }
    let value = numbers.get(2).copied().unwrap_or((min + max) * 0.5);
    let label = label.trim();
    let mut shown = name.replace('_', " ");
    if let Some(first) = shown.get(..1) {
        shown = first.to_uppercase() + &shown[1..];
    }
    Some(Slider {
        label: if label.is_empty() {
            shown
        } else {
            label.chars().take(60).collect()
        },
        name,
        unit: unit.chars().take(12).collect(),
        min,
        max,
        value: value.clamp(min, max),
    })
}

// ---------------------------------------------------------------------------------------------
// Numbers
// ---------------------------------------------------------------------------------------------

const UNITS: [&str; 24] = [
    "deg", "degrees", "°", "rad", "hz", "rpm", "kg", "g", "n", "kn", "nm", "mm", "cm", "m", "km",
    "s", "ms", "%", "deg/s", "rad/s", "m/s", "kg/m3", "n/m", "um",
];

/// Splits words, putting sums written with spaces back together and units back on their
/// numbers: `3 - length` is one word, `2 kg` is one word, `0 -1 0` is three.
pub fn words(raw: &str) -> Vec<String> {
    let raw = drop_list_brackets(raw).replace(',', " ");
    let mut out: Vec<String> = Vec::new();
    let mut open = 0i32;
    let mut join_next = false;
    for w in raw.split_whitespace().take(400) {
        let lone = matches!(w, "+" | "-" | "*" | "/");
        let is_unit = UNITS.contains(&w.to_lowercase().as_str())
            && out.last().is_some_and(|p| {
                p.ends_with(|c: char| c.is_ascii_digit())
                    && p.starts_with(|c: char| c.is_ascii_digit() || "-+.".contains(c))
            });
        let starts_op = w.starts_with(['*', '/']);
        if (lone || is_unit || starts_op || join_next || open > 0) && !out.is_empty() {
            if let Some(last) = out.last_mut() {
                last.push_str(w);
            }
        } else {
            out.push(w.to_string());
        }
        open += w.matches('(').count() as i32 - w.matches(')').count() as i32;
        open = open.max(0);
        join_next = lone || w.ends_with(['*', '/', '+']) || (w.len() > 1 && w.ends_with('-'));
    }
    out
}

/// `[1, 2, 3]` and `(1, 2, 3)` are lists, `(a + 1)` is a sum.
fn drop_list_brackets(raw: &str) -> String {
    let mut s = raw.replace(['[', ']', '{', '}', '$'], " ");
    if s.contains('(') && s.contains(',') {
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(i) = rest.find('(') {
            out.push_str(&rest[..i]);
            let tail = &rest[i + 1..];
            match tail.find(')') {
                Some(j) if tail[..j].contains(',') && !tail[..j].contains('(') => {
                    out.push(' ');
                    out.push_str(&tail[..j]);
                    out.push(' ');
                    rest = &tail[j + 1..];
                }
                _ => {
                    out.push('(');
                    rest = tail;
                }
            }
        }
        out.push_str(rest);
        s = out;
    }
    s
}

/// Works out one word: a number, a slider's name or a sum of them, and the last unit seen.
pub fn sum(word: &str, values: &Values) -> Option<(f32, Option<String>)> {
    if word.is_empty() || word.len() > MAX_SUM {
        return None;
    }
    let chars: Vec<char> = word.to_lowercase().chars().collect();
    let mut r = Reader {
        c: &chars,
        i: 0,
        values,
        unit: None,
    };
    let v = r.add()?;
    (r.i == r.c.len() && v.is_finite() && v.abs() < 1.0e9).then_some((v, r.unit))
}

struct Reader<'a> {
    c: &'a [char],
    i: usize,
    values: &'a Values,
    unit: Option<String>,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        let hit = self.peek() == Some(c);
        self.i += hit as usize;
        hit
    }
    fn add(&mut self) -> Option<f32> {
        let mut v = self.mul()?;
        loop {
            if self.eat('+') {
                v += self.mul()?;
            } else if self.eat('-') {
                v -= self.mul()?;
            } else {
                return Some(v);
            }
        }
    }
    fn mul(&mut self) -> Option<f32> {
        let mut v = self.atom()?;
        loop {
            if self.eat('*') {
                v *= self.atom()?;
            } else if self.eat('/') {
                let d = self.atom()?;
                if d == 0.0 {
                    return None;
                }
                v /= d;
            } else {
                return Some(v);
            }
        }
    }
    fn atom(&mut self) -> Option<f32> {
        if self.eat('-') {
            return Some(-self.atom()?);
        }
        if self.eat('+') {
            return self.atom();
        }
        if self.eat('(') {
            let v = self.add()?;
            return self.eat(')').then_some(v);
        }
        let first = self.peek()?;
        if first.is_ascii_digit() || first == '.' {
            let start = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                self.i += 1;
            }
            // 1e3 and 1.5e-2, but not 2em…
            if self.peek() == Some('e') {
                let sign = matches!(self.c.get(self.i + 1), Some('-' | '+')) as usize;
                if self
                    .c
                    .get(self.i + 1 + sign)
                    .is_some_and(|c| c.is_ascii_digit())
                {
                    self.i += 1 + sign;
                    while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                        self.i += 1;
                    }
                }
            }
            let v: f32 = self.c[start..self.i]
                .iter()
                .collect::<String>()
                .parse()
                .ok()?;
            self.unit_after();
            return Some(v);
        }
        let name = self.word();
        if name.is_empty() {
            return None;
        }
        if self.eat('(') {
            let a = self.add()?;
            if !self.eat(')') {
                return None;
            }
            return match name.as_str() {
                "sqrt" => Some(a.max(0.0).sqrt()),
                "sin" => Some(a.to_radians().sin()),
                "cos" => Some(a.to_radians().cos()),
                "abs" => Some(a.abs()),
                _ => None,
            };
        }
        match name.as_str() {
            "pi" => Some(std::f32::consts::PI),
            n => self.values.get(n).copied(),
        }
    }
    fn word(&mut self) -> String {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            self.i += 1;
        }
        self.c[start..self.i].iter().collect()
    }
    fn unit_after(&mut self) {
        let start = self.i;
        while self
            .peek()
            .is_some_and(|c| c.is_alphabetic() || c == '°' || c == '%')
        {
            self.i += 1;
        }
        if start == self.i {
            return;
        }
        let mut unit: String = self.c[start..self.i].iter().collect();
        for tail in ["/s", "/m3", "/m"] {
            let t: Vec<char> = tail.chars().collect();
            let end = self.i + t.len();
            let whole = !self.c.get(end).is_some_and(|c| c.is_alphanumeric());
            if self.c.get(self.i..end) == Some(&t[..]) && whole {
                unit.push_str(tail);
                self.i = end;
                break;
            }
        }
        if UNITS.contains(&unit.as_str()) {
            self.unit = Some(unit);
        } else {
            self.i = start; // not a unit: the caller sees leftover letters and gives up
        }
    }
}

// ---------------------------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------------------------

/// The same model as JSON, rewritten as lines, so there is only one reader to get right.
fn json_to_lines(v: &Value) -> String {
    let mut out = String::new();
    let Some(o) = v.as_object() else {
        return out;
    };
    for (k, v) in o {
        match k.to_lowercase().as_str() {
            "parts" | "sliders" => {}
            key => out.push_str(&format!("{key}: {}\n", flat(v, " "))),
        }
    }
    for s in o
        .get("sliders")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let g = |k: &str| s.get(k).map(|v| flat(v, " ")).unwrap_or_default();
        let start = [g("value"), g("start")].concat();
        out.push_str(&format!(
            "slider {} {} {} {} {} | {}\n",
            slug(&g("name")),
            g("min"),
            g("max"),
            start,
            g("unit"),
            g("label")
        ));
    }
    for p in o
        .get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        out.push_str(&format!(
            "part {}",
            p.get("name").map(|n| flat(n, " ")).unwrap_or_default()
        ));
        json_segments(p, &mut out);
        for more in p
            .get("more")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            out.push_str("\n+ ");
            json_segments(more, &mut out);
        }
        out.push('\n');
    }
    out
}

fn json_segments(p: &Value, out: &mut String) {
    for (k, v) in p.as_object().into_iter().flatten() {
        match (k.as_str(), v) {
            ("name" | "more", _) | (_, Value::Null | Value::Bool(false)) => {}
            (_, Value::Bool(true)) => out.push_str(&format!(" | {k}")),
            ("shape", v) => out.push_str(&format!(" | {}", flat(v, " "))),
            (_, v) => out.push_str(&format!(" | {k} {}", flat(v, " "))),
        }
    }
}

/// A JSON value as plain words on one line (a list of lists becomes `a b c, d e f`).
fn flat(v: &Value, sep: &str) -> String {
    match v {
        Value::String(s) => s.replace(['|', '\n', '\r'], " "),
        Value::Array(a) => {
            let nested = a.iter().any(Value::is_array);
            let parts: Vec<String> = a.iter().map(|v| flat(v, " ")).collect();
            parts.join(if nested { ", " } else { sep })
        }
        Value::Object(o) => {
            // {"type": "box", "size": [1, 2, 3]} reads as `box size 1 2 3`.
            let kind = o.get("type").map(|t| flat(t, " ")).unwrap_or_default();
            let rest: Vec<String> = o
                .iter()
                .filter(|(k, _)| k.as_str() != "type")
                .map(|(k, v)| format!("{k} {}", flat(v, " ")))
                .collect();
            format!("{kind} {}", rest.join(" "))
        }
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
