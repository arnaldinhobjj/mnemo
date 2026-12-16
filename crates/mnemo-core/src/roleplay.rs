//! Roleplay practice (to-do item 12): Mnemo plays a character the learner names (a waiter
//! in a Madrid café, a job interviewer, Ada Lovelace) and the learner talks with them,
//! typed or through Talk with Mnemo. Mistakes are not corrected during the scene; when the
//! learner ends it, Mnemo steps out and gives notes on what to fix, each with a better way
//! to say it. Practising in a realistic situation with feedback afterwards is how the
//! skill transfers; correcting every line mid-scene would break it.
//!
//! The start and the end are plain learner messages ([`request`], [`END`]), so the chat
//! shows what was asked; the app keeps only who is being played, for the context.

/// How a learner message starting a roleplay begins (the mock matches it).
pub const START: &str = "Let's do a roleplay. You play";

/// The learner message that ends it and asks for notes.
pub const END: &str = "End the roleplay and give me notes on what to fix.";

/// Longest character description kept.
pub const MAX_WHO: usize = 200;

/// Examples offered when setting one up: a short label and who Mnemo plays.
pub const EXAMPLES: [(&str, &str); 4] = [
    (
        "Café in Madrid",
        "a waiter in a café in Madrid; speak only Spanish, simply and slowly",
    ),
    (
        "Job interview",
        "an interviewer for a junior software developer job",
    ),
    (
        "Ada Lovelace",
        "Ada Lovelace in 1843, talking about her notes on the Analytical Engine",
    ),
    (
        "Unhappy customer",
        "a customer whose order arrived a week late and wants it sorted",
    ),
];

/// A roleplay under way in a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roleplay {
    /// Who Mnemo plays, as the learner described them.
    pub who: String,
    /// The learner has ended it: the next reply gives the notes.
    pub ending: bool,
}

/// The learner's description, tidied: one line, at most [`MAX_WHO`] characters; `None`
/// when empty.
pub fn tidy(who: &str) -> Option<String> {
    let who: String = who
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_WHO)
        .collect();
    let who = who.trim_end_matches(['.', ' ']).to_string();
    (!who.is_empty()).then_some(who)
}

/// The learner's message that starts a roleplay with `who`.
pub fn request(who: &str) -> String {
    format!(
        "{START} {who}. Stay in character and start the scene; I'll answer as myself. \
Keep notes on what I should fix for when I end it."
    )
}

/// Who a starting message asks Mnemo to play.
pub fn read_request(text: &str) -> Option<String> {
    let rest = text.trim().strip_prefix(START)?;
    let who = rest.split(". Stay in character").next()?;
    tidy(who)
}

/// Whether `text` is the learner ending the roleplay.
pub fn is_end(text: &str) -> bool {
    text.trim().eq_ignore_ascii_case(END)
}

impl Roleplay {
    pub fn new(who: &str) -> Option<Roleplay> {
        Some(Roleplay {
            who: tidy(who)?,
            ending: false,
        })
    }

    /// The tutor's instructions while it runs, and for the notes at the end.
    pub fn context(&self) -> String {
        if self.ending {
            return format!(
                "The learner has ended the roleplay (you played {}). Step out of character \
and give notes, as Mnemo: one line on what went well; then at most three things to fix, \
each quoting what the learner said and giving a better way to say it, with why in a few \
words; then one line on what to practise next. Be warm and specific. No quick check, \
cards or teaching block.",
                self.who
            );
        }
        format!(
            "This chat is a roleplay. Stay in character as {}. Speak only as that person, \
in short turns (one to three sentences) that leave the learner something to answer, and \
keep the scene moving. In a language practice, speak that language at the learner's level. \
Don't correct mistakes now and don't teach: no quick checks, cards, teaching block or \
lessons while in character; remember the mistakes for the notes at the end. If the learner \
is stuck or writes in brackets, step out in one short line in brackets, then go back into \
the scene. A real person from history is played true to the record: never invent quotes \
or views they didn't hold, and say in brackets when asked about something they couldn't \
have known. Keep it respectful: no character mocks the learner.",
            self.who
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_roleplay_starts_and_ends_with_plain_messages() {
        let ask = request("a waiter in a café in Madrid");
        assert_eq!(
            read_request(&ask).as_deref(),
            Some("a waiter in a café in Madrid")
        );
        assert_eq!(read_request("Teach me Spanish"), None);
        assert_eq!(
            tidy("  an   interviewer. "),
            Some("an interviewer".to_string())
        );
        assert_eq!(tidy("   "), None);
        assert_eq!(tidy(&"x".repeat(500)).unwrap().len(), MAX_WHO);
        let mut r = Roleplay::new("Ada Lovelace in 1843").unwrap();
        assert!(r
            .context()
            .contains("Stay in character as Ada Lovelace in 1843"));
        assert!(is_end(END) && is_end(&END.to_lowercase()) && !is_end("End it"));
        r.ending = true;
        assert!(r.context().contains("at most three things to fix"));
    }
}
