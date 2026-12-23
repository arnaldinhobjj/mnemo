//! Where Mnemo was when the learner broke in, for the tutor's next reply.

/// Where Mnemo was when the learner broke in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Interruption {
    /// What was said aloud, up to the word it had reached.
    pub said: String,
    /// What was written and not said.
    pub unsaid: String,
    /// The sentence it was in, from 0.
    pub at_line: usize,
}

/// The most words of what was said, and of what wasn't, told to the tutor.
const QUOTED: usize = 40;

impl Interruption {
    /// `lines` stopped in line `at_line`, of which `heard` (0 to 1) had been said.
    pub fn at(lines: &[String], at_line: usize, heard: f32) -> Interruption {
        let at_line = at_line.min(lines.len());
        let mut said: Vec<&str> = lines[..at_line].iter().map(String::as_str).collect();
        let mut unsaid: Vec<&str> = Vec::new();
        let (first, rest);
        if let Some(line) = lines.get(at_line) {
            let words: Vec<&str> = line.split_whitespace().collect();
            let k = (words.len() as f32 * heard.clamp(0.0, 1.0)).floor() as usize;
            first = words[..k.min(words.len())].join(" ");
            rest = words[k.min(words.len())..].join(" ");
            said.push(&first);
            unsaid.push(&rest);
            unsaid.extend(lines[at_line + 1..].iter().map(String::as_str));
        }
        let join = |parts: Vec<&str>| {
            let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
            parts.join(" ")
        };
        Interruption {
            said: join(said),
            unsaid: join(unsaid),
            at_line,
        }
    }

    /// One or two sentences for the tutor, beside the learner's message.
    pub fn context(&self) -> String {
        let words: Vec<&str> = self.said.split_whitespace().collect();
        let mut out = if words.is_empty() {
            "The learner broke in before you had said any of your last reply aloud.".to_string()
        } else {
            let from = words.len().saturating_sub(QUOTED);
            let dots = if from > 0 { "…" } else { "" };
            format!(
                "The learner broke in while you were speaking; the last they heard was \
                 “{dots}{}”.",
                words[from..].join(" ")
            )
        };
        let left: Vec<&str> = self.unsaid.split_whitespace().collect();
        out.push_str(" Answer what they just said first, briefly, and then offer to ");
        if left.is_empty() {
            out.push_str("go on.");
        } else {
            let dots = if left.len() > QUOTED { "…" } else { "" };
            out.push_str(&format!(
                "pick up at the point you had reached, which they have not heard: “{}{dots}”.",
                left[..left.len().min(QUOTED)].join(" ")
            ));
        }
        out
    }
}
