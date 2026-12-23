//! What a short thing the learner says out loud means for the conversation itself: carry
//! on, wait, say that again, slower. Anything longer, or not in the tables, is for the
//! tutor ([`Intent::Say`]).
//!
//! To teach it a phrase (or a language), add a row to [`PHRASES`]; to teach it a small
//! sound of listening, add it to [`SMALL_SOUNDS`]. Phrases are written in lower case
//! without punctuation, and are matched whole.

/// What the learner meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// A small sound of listening ("mm", "yeah"), a cough, or nothing at all: carry on.
    Listening,
    /// "Wait", "hold on": stop talking and leave the learner time.
    Pause,
    /// "Go on", "next": pick up again.
    Resume,
    /// "Say that again": repeat the last line.
    Repeat,
    Slower,
    Faster,
    /// Something for the tutor: a question, an answer, a remark.
    Say,
}

/// When a phrase counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// Whether or not Mnemo is talking.
    Always,
    /// Only while Mnemo is talking or paused. When it is quiet the same words may be an
    /// answer ("Does it turn slower or faster?" "Faster.").
    Talking,
}

use When::{Always, Talking};

/// Phrases that steer the conversation.
const PHRASES: &[(&str, Intent, When)] = &[
    ("wait", Intent::Pause, Always),
    ("wait there", Intent::Pause, Always),
    ("wait a bit", Intent::Pause, Always),
    ("wait a minute", Intent::Pause, Always),
    ("wait a moment", Intent::Pause, Always),
    ("wait a second", Intent::Pause, Always),
    ("wait a sec", Intent::Pause, Always),
    ("hold on", Intent::Pause, Always),
    ("hang on", Intent::Pause, Always),
    ("hold on a minute", Intent::Pause, Always),
    ("hold on a moment", Intent::Pause, Always),
    ("hold on a second", Intent::Pause, Always),
    ("hold on a sec", Intent::Pause, Always),
    ("hang on a minute", Intent::Pause, Always),
    ("hang on a second", Intent::Pause, Always),
    ("hang on a sec", Intent::Pause, Always),
    ("one moment", Intent::Pause, Always),
    ("one second", Intent::Pause, Talking),
    ("one sec", Intent::Pause, Always),
    ("one minute", Intent::Pause, Talking),
    ("just a moment", Intent::Pause, Always),
    ("just a second", Intent::Pause, Always),
    ("just a minute", Intent::Pause, Always),
    ("give me a moment", Intent::Pause, Always),
    ("give me a minute", Intent::Pause, Always),
    ("give me a second", Intent::Pause, Always),
    ("let me think", Intent::Pause, Always),
    ("let me think about that", Intent::Pause, Always),
    ("pause", Intent::Pause, Talking),
    ("stop", Intent::Pause, Talking),
    ("stop there", Intent::Pause, Talking),
    ("stop talking", Intent::Pause, Always),
    ("be quiet", Intent::Pause, Talking),
    ("go on", Intent::Resume, Talking),
    ("go on then", Intent::Resume, Talking),
    ("go ahead", Intent::Resume, Talking),
    ("continue", Intent::Resume, Talking),
    ("carry on", Intent::Resume, Talking),
    ("keep going", Intent::Resume, Talking),
    ("resume", Intent::Resume, Talking),
    ("next", Intent::Resume, Talking),
    ("next one", Intent::Resume, Talking),
    ("move on", Intent::Resume, Talking),
    ("never mind", Intent::Resume, Talking),
    ("nevermind", Intent::Resume, Talking),
    ("im ready", Intent::Resume, Talking),
    ("say that again", Intent::Repeat, Always),
    ("say it again", Intent::Repeat, Always),
    ("say again", Intent::Repeat, Always),
    ("repeat", Intent::Repeat, Talking),
    ("repeat that", Intent::Repeat, Always),
    ("repeat it", Intent::Repeat, Always),
    ("repeat the last bit", Intent::Repeat, Always),
    ("repeat the last part", Intent::Repeat, Always),
    ("again", Intent::Repeat, Talking),
    ("one more time", Intent::Repeat, Always),
    ("once more", Intent::Repeat, Always),
    ("come again", Intent::Repeat, Always),
    ("pardon", Intent::Repeat, Always),
    ("pardon me", Intent::Repeat, Talking),
    ("sorry", Intent::Repeat, Talking),
    ("huh", Intent::Repeat, Talking),
    ("i missed that", Intent::Repeat, Always),
    ("i didnt hear that", Intent::Repeat, Always),
    ("i didnt catch that", Intent::Repeat, Always),
    ("what did you say", Intent::Repeat, Always),
    ("what was that", Intent::Repeat, Always),
    ("slower", Intent::Slower, Talking),
    ("a bit slower", Intent::Slower, Talking),
    ("a little slower", Intent::Slower, Talking),
    ("go slower", Intent::Slower, Talking),
    ("slow down", Intent::Slower, Talking),
    ("slow down a bit", Intent::Slower, Talking),
    ("slow down a little", Intent::Slower, Talking),
    ("too fast", Intent::Slower, Talking),
    ("thats too fast", Intent::Slower, Talking),
    ("youre going too fast", Intent::Slower, Always),
    ("youre talking too fast", Intent::Slower, Always),
    ("speak slower", Intent::Slower, Always),
    ("talk slower", Intent::Slower, Always),
    ("speak more slowly", Intent::Slower, Always),
    ("talk more slowly", Intent::Slower, Always),
    ("speak a bit slower", Intent::Slower, Always),
    ("faster", Intent::Faster, Talking),
    ("a bit faster", Intent::Faster, Talking),
    ("a little faster", Intent::Faster, Talking),
    ("go faster", Intent::Faster, Talking),
    ("speed up", Intent::Faster, Talking),
    ("speed up a bit", Intent::Faster, Talking),
    ("too slow", Intent::Faster, Talking),
    ("thats too slow", Intent::Faster, Talking),
    ("youre going too slow", Intent::Faster, Always),
    ("youre talking too slow", Intent::Faster, Always),
    ("speak faster", Intent::Faster, Always),
    ("talk faster", Intent::Faster, Always),
    ("speak a bit faster", Intent::Faster, Always),
];

/// What people say while they listen. Over Mnemo's voice they mean "I'm with you"; when it
/// is quiet they may be an answer, and are for the tutor.
const SMALL_SOUNDS: &[&str] = &[
    "mm",
    "mhm",
    "mmhm",
    "mm hm",
    "mm hmm",
    "uh huh",
    "ah",
    "aha",
    "oh",
    "ooh",
    "wow",
    "ha",
    "haha",
    "yeah",
    "yep",
    "yup",
    "yes",
    "ya",
    "ok",
    "okay",
    "k",
    "right",
    "sure",
    "cool",
    "nice",
    "great",
    "good",
    "alright",
    "all right",
    "i see",
    "got it",
    "makes sense",
    "that makes sense",
    "of course",
    "true",
    "interesting",
    "so",
    "well",
    "thanks",
    "thank you",
];

/// Sounds of thinking: never worth sending on their own, whoever is talking.
const HESITATIONS: &[&str] = &["um", "umm", "uh", "uhh", "er", "erm", "hm", "hmm", "hmmm"];

/// Words of a small sound that also mean "I'm ready" to someone who had asked Mnemo to wait.
const READY: &[&str] = &[
    "ok",
    "okay",
    "alright",
    "all right",
    "right",
    "got it",
    "i see",
    "ready",
    "done",
    "yes",
    "yeah",
];

/// Words around a phrase that don't change it ("okay, go on please").
const BEFORE: &[&str] = &[
    "mnemo",
    "ok",
    "okay",
    "yeah",
    "yes",
    "no",
    "oh",
    "um",
    "uh",
    "er",
    "well",
    "please",
    "hey",
    "and",
    "so",
    "sorry",
    "just",
    "but",
    "right",
    "actually",
    "can you",
    "could you",
    "would you",
];
const AFTER: &[&str] = &["please", "mnemo", "for me", "now", "thanks", "thank you"];

/// The most words a phrase that steers the conversation can have; more is for the tutor.
const LONGEST: usize = 8;

/// Lower case, no punctuation, single spaces: "Uh-huh!" is "uh huh", "didn't" is "didnt".
/// What Whisper writes in brackets for a sound ("[coughs]", "(laughs)", "*sigh*", "♪") is
/// left out.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut closing = None;
    for c in text.chars() {
        if let Some(end) = closing {
            if c == end {
                closing = None;
            }
            continue;
        }
        match c {
            '[' => closing = Some(']'),
            '(' => closing = Some(')'),
            '*' => closing = Some('*'),
            '\'' | '’' => {}
            c if c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => out.push(' '),
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    words.join(" ")
}

/// "wait wait wait" as "wait", when the whole is one phrase said several times.
fn once(words: &[&str]) -> usize {
    (1..words.len())
        .find(|&k| {
            words.len().is_multiple_of(k) && words.chunks(k).all(|chunk| chunk == &words[..k])
        })
        .unwrap_or(words.len())
}

/// `words` without one of `list`'s phrases at the start (or the end).
fn without<'a, 'b>(words: &'a [&'b str], list: &[&str], end: bool) -> Option<&'a [&'b str]> {
    list.iter().find_map(|p| {
        let n = p.split(' ').count();
        if words.len() <= n {
            return None;
        }
        let (part, rest) = if end {
            let (rest, part) = words.split_at(words.len() - n);
            (part, rest)
        } else {
            words.split_at(n)
        };
        part.iter().copied().eq(p.split(' ')).then_some(rest)
    })
}

fn phrase(words: &[&str], talking: bool) -> Option<Intent> {
    let said = words[..once(words)].join(" ");
    PHRASES
        .iter()
        .find(|(p, _, when)| *p == said && (talking || *when == Always))
        .map(|(_, intent, _)| *intent)
}

/// Whether every word belongs to a small sound of `list` ("yeah, yeah, okay").
fn only(words: &[&str], list: &[&str]) -> bool {
    let mut rest = words;
    while !rest.is_empty() {
        let Some(n) = list.iter().find_map(|p| {
            let p: Vec<&str> = p.split(' ').collect();
            rest.starts_with(&p).then_some(p.len())
        }) else {
            return false;
        };
        rest = &rest[n..];
    }
    true
}

/// What `text` means. `speaking`: Mnemo is talking, or paused in the middle of a reply.
pub fn intent(text: &str, speaking: bool) -> Intent {
    let said = plain(text);
    if said.is_empty() {
        // Nothing, a cough, music.
        return Intent::Listening;
    }
    let all: Vec<&str> = said.split(' ').collect();
    if only(&all, HESITATIONS) {
        return Intent::Listening;
    }
    if all.len() > LONGEST {
        return Intent::Say;
    }
    let sounds = |w: &&str| SMALL_SOUNDS.contains(w) || HESITATIONS.contains(w);
    if speaking
        && !text.trim_end().ends_with('?')
        && (all.iter().all(sounds) || only(&all, SMALL_SOUNDS))
    {
        return Intent::Listening;
    }
    // Repeating is often asked as a question; "Faster?" or "Stop?" is asking about the
    // subject, unless it is put as a request ("can you slow down?").
    let asks = text.trim_end().ends_with('?');
    let request = ["can you ", "could you ", "would you "]
        .iter()
        .any(|p| said.contains(p));
    let allowed = |i: Intent| !asks || request || i == Intent::Repeat;

    // The phrase itself, then with the words around it peeled off one at a time.
    let mut words: &[&str] = &all;
    loop {
        if let Some(i) = phrase(words, speaking) {
            return if allowed(i) { i } else { Intent::Say };
        }
        if let Some(rest) = without(words, AFTER, true) {
            words = rest;
        } else if let Some(rest) = without(words, BEFORE, false) {
            words = rest;
        } else {
            break;
        }
    }
    Intent::Say
}

/// What the learner asked about the lesson's video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoAsk {
    /// Start it, or go on with it.
    Play,
    Pause,
    /// A few seconds back.
    Back,
    Close,
}

/// Said about the video by name, so they count at any time.
const VIDEO: &[(&[&str], VideoAsk)] = &[
    (
        &[
            "play",
            "start",
            "show",
            "show me",
            "watch",
            "open",
            "resume",
            "continue",
            "go on with",
            "carry on with",
            "lets watch",
            "lets see",
            "i want to watch",
            "i want to see",
            "i wanna watch",
            "id like to watch",
            "id like to see",
        ],
        VideoAsk::Play,
    ),
    (&["pause", "stop", "hold"], VideoAsk::Pause),
    (&["rewind", "go back in"], VideoAsk::Back),
    (&["close", "hide", "exit", "end"], VideoAsk::Close),
];

/// Whether `text` asks for something to be done with a video that is there ("play the
/// video", "can you pause the video?"). A request to make one is for the tutor.
pub fn video_ask(text: &str) -> Option<VideoAsk> {
    let said = plain(text);
    let mut words: Vec<&str> = said.split(' ').collect();
    if said.is_empty() || words.len() > LONGEST {
        return None;
    }
    loop {
        if let Some(rest) = without(&words, AFTER, true).or_else(|| without(&words, BEFORE, false))
        {
            words = rest.to_vec();
            continue;
        }
        break;
    }
    if words == ["play", "it"] {
        return Some(VideoAsk::Play);
    }
    let (last, rest) = words.split_last()?;
    if !matches!(*last, "video" | "film" | "movie") {
        return None;
    }
    let (the, rest) = rest.split_last()?;
    if !matches!(*the, "the" | "that" | "this" | "my") {
        return None;
    }
    let verb = rest.join(" ");
    VIDEO
        .iter()
        .find(|(verbs, _)| verbs.contains(&verb.as_str()))
        .map(|(_, ask)| *ask)
}

/// Whether `line`, said by Mnemo, asks if the learner wants to watch the video, so that a
/// plain "yes" starts it. Offering to *make* one doesn't count.
pub fn offers_video(line: &str) -> bool {
    let said = plain(line);
    line.trim_end().ends_with('?')
        && [
            "watch it",
            "play it",
            "watch the video",
            "play the video",
            "with the video",
            "to the video",
            "watching the video",
        ]
        .iter()
        .any(|p| said.contains(p))
}

/// A plain yes to a question.
pub fn agrees(text: &str) -> bool {
    const YES: &[&str] = &[
        "yes",
        "yeah",
        "yep",
        "yup",
        "sure",
        "ok",
        "okay",
        "alright",
        "all right",
        "please",
        "go on",
        "go ahead",
        "carry on",
        "of course",
        "why not",
        "lets go",
        "lets do it",
        "lets do that",
        "lets watch it",
        "i do",
        "id like that",
        "id love to",
        "sounds good",
    ];
    let said = plain(text);
    let words: Vec<&str> = said.split(' ').collect();
    !said.is_empty() && only(&words, YES)
}

/// After the learner asked Mnemo to wait: "okay", "got it" mean carry on.
pub fn is_ready(text: &str) -> bool {
    let said = plain(text);
    let words: Vec<&str> = said.split(' ').collect();
    !said.is_empty() && !text.trim_end().ends_with('?') && only(&words, READY)
}

/// Endings that mean more is coming.
const UNFINISHED: &[&str] = &[
    "because",
    "cause",
    "cos",
    "so",
    "and",
    "but",
    "or",
    "if",
    "when",
    "while",
    "since",
    "although",
    "unless",
    "until",
    "whereas",
    "than",
    "the",
    "a",
    "an",
    "of",
    "to",
    "with",
    "from",
    "into",
    "which",
    "who",
    "whose",
    "where",
    "my",
    "its",
    "their",
    "is",
    "are",
    "was",
    "and then",
    "so then",
    "i think",
    "i guess",
    "i mean",
    "you know",
    "like",
    "maybe",
    "um",
    "umm",
    "uh",
    "uhh",
    "er",
    "erm",
    "hmm",
    "hm",
    "lets see",
    "let me see",
    "it depends on",
];

/// Endings that look unfinished and aren't.
const FINISHED: &[&str] = &[
    "think so",
    "guess so",
    "hope so",
    "suppose so",
    "believe so",
    "or so",
    "even so",
    "said so",
    "why so",
    "told you so",
    "what it is",
    "where it is",
    "where they are",
    "what they are",
    "i think it is",
    "yes it is",
    "yes they are",
    "no idea what to",
    "dont want to",
    "i want to",
    "used to",
    "going to",
    "i like",
    "look like",
    "looks like",
    "its like",
];

/// Whether what was said so far stops in the middle of a thought ("it turns because…"), so
/// the learner should be given longer before their turn ends.
pub fn ends_mid_thought(text: &str) -> bool {
    let t = text.trim_end();
    if t.ends_with('?') || t.ends_with('!') {
        return false;
    }
    let said = plain(t);
    if said.is_empty() {
        return false;
    }
    if t.ends_with("...") || t.ends_with(['…', ',', '-', '–', '—', ':']) {
        return true;
    }
    let ends = |list: &[&str]| {
        list.iter().any(|p| {
            said.strip_suffix(p)
                .is_some_and(|before| before.is_empty() || before.ends_with(' '))
        })
    };
    ends(UNFINISHED) && !ends(FINISHED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_is_steered_by_name() {
        for (said, want) in [
            ("Play the video.", Some(VideoAsk::Play)),
            ("Okay, can you play the video please?", Some(VideoAsk::Play)),
            ("Yeah, play it.", Some(VideoAsk::Play)),
            ("Let's watch the video now", Some(VideoAsk::Play)),
            ("Pause the video", Some(VideoAsk::Pause)),
            ("Stop that video.", Some(VideoAsk::Pause)),
            ("Close the video", Some(VideoAsk::Close)),
            ("Rewind the video", Some(VideoAsk::Back)),
            // For the tutor.
            ("Can you make a video?", None),
            ("Show me a video about volcanoes", None),
            ("What was the video about?", None),
            ("The video", None),
            ("Stop", None),
            ("", None),
        ] {
            assert_eq!(video_ask(said), want, "{said}");
        }
    }

    #[test]
    fn yes_to_the_video() {
        for line in [
            "Do you want to watch it now?",
            "Shall we go on with the video?",
            "Back to the video?",
        ] {
            assert!(offers_video(line), "{line}");
        }
        for line in [
            "Shall I make you a video about it?",
            "Did you like the video?",
            "Let's go on with the video.",
        ] {
            assert!(!offers_video(line), "{line}");
        }
        for text in [
            "Yes.",
            "Yeah, sure!",
            "Yes please",
            "OK, let's go.",
            "Go on",
        ] {
            assert!(agrees(text), "{text}");
        }
        for text in ["", "No.", "Yes, but why is it late?", "Not yet"] {
            assert!(!agrees(text), "{text}");
        }
    }

    fn all(speaking: bool, want: Intent, said: &[&str]) {
        for s in said {
            assert_eq!(intent(s, speaking), want, "{s:?}, speaking: {speaking}");
        }
    }

    #[test]
    fn small_sounds_do_not_break_in() {
        all(
            true,
            Intent::Listening,
            &[
                "Mm.",
                "Mm-hmm.",
                "Mhm.",
                "Uh-huh.",
                "Yeah.",
                "Yeah, yeah.",
                "OK",
                "Okay.",
                "Right.",
                "I see.",
                "Oh, okay.",
                "Got it.",
                "Oh wow.",
                "Hmm.",
                "Um...",
                "",
                "  ",
                "[BLANK_AUDIO]",
                "(coughs)",
                "*cough*",
                "[ Silence ]",
                "♪",
                "Yes, I see.",
                "Makes sense.",
                "...",
            ],
        );
    }

    #[test]
    fn the_same_sounds_are_answers_when_mnemo_is_quiet() {
        all(
            false,
            Intent::Say,
            &[
                "Yeah.", "Yes.", "OK", "Mm-hmm.", "Right.", "True.", "I see.",
            ],
        );
        all(
            false,
            Intent::Listening,
            &["Um.", "Hmm...", "(coughs)", "", "Uh, um"],
        );
    }

    #[test]
    fn waiting() {
        all(
            true,
            Intent::Pause,
            &[
                "Wait.",
                "wait wait",
                "Wait, wait, wait!",
                "Stop.",
                "Stop!",
                "Hold on.",
                "Hang on a second.",
                "OK, stop.",
                "Um, wait.",
                "Mnemo, stop please.",
                "Just a moment.",
                "Let me think.",
                "No, wait.",
                "Oh hold on.",
                "Pause",
                "Can you stop?",
            ],
        );
        all(
            false,
            Intent::Pause,
            &["Wait.", "Hold on.", "Let me think."],
        );
    }

    #[test]
    fn carrying_on() {
        all(
            true,
            Intent::Resume,
            &[
                "Go on.",
                "Continue",
                "Carry on.",
                "Next.",
                "Okay, go on.",
                "Yeah, carry on please.",
                "Keep going!",
                "Never mind.",
                "OK continue",
            ],
        );
        // With nothing to pick up, the tutor decides what comes next.
        all(false, Intent::Say, &["Go on.", "Next.", "Continue."]);
    }

    #[test]
    fn repeating_and_pace() {
        all(
            true,
            Intent::Repeat,
            &[
                "Say that again.",
                "Say that again?",
                "Can you repeat that?",
                "Repeat that please",
                "Could you say that again, please?",
                "Sorry?",
                "Pardon?",
                "One more time.",
                "I didn't catch that.",
                "I didn’t hear that",
                "What did you say?",
                "Huh?",
            ],
        );
        all(
            false,
            Intent::Repeat,
            &["Say that again.", "Can you repeat that?"],
        );
        all(
            true,
            Intent::Slower,
            &[
                "Slower.",
                "Slow down.",
                "A bit slower, please.",
                "Can you slow down?",
                "You're going too fast.",
                "Could you speak more slowly?",
            ],
        );
        all(
            true,
            Intent::Faster,
            &[
                "Faster.",
                "Speed up!",
                "Go faster",
                "Can you talk faster please?",
            ],
        );
        all(
            false,
            Intent::Slower,
            &["Speak slower.", "Can you talk slower?"],
        );
    }

    #[test]
    fn false_friends_go_to_the_tutor() {
        all(
            true,
            Intent::Say,
            &[
                "Wait, why does it turn?",
                "wait, what lights it?",
                "Stop the engine.",
                "What makes it stop?",
                "Stop?",
                "Does it go faster?",
                "Faster?",
                "Slower than what?",
                "Next to what?",
                "What comes next?",
                "OK but why?",
                "Yeah, but how does it know?",
                "Right side or left side?",
                "Right?",
                "Really?",
                "Why?",
                "What?",
                "No.",
                "No, that's wrong.",
                "I don't get it.",
                "Go on, why does it do that?",
                "Can you repeat the experiment on the Moon?",
                "Hold on to what?",
                "The continue statement",
                "So it's the Sun?",
                "Okay so the Sun lights it",
                "Wait for the piston to go up",
                "I see the Moon",
                "Good question, what is a phase?",
                "Say that again but with an apple this time please",
            ],
        );
    }

    #[test]
    fn an_answer_is_not_a_command_when_mnemo_is_quiet() {
        all(
            false,
            Intent::Say,
            &[
                "Faster.",
                "Slower.",
                "Slow down.",
                "It slows down.",
                "Stop.",
                "Next.",
                "One second.",
                "Again.",
                "Too fast.",
            ],
        );
    }

    #[test]
    fn okay_after_a_wait_means_ready() {
        for s in ["Okay.", "Got it.", "OK, ready.", "Right, okay"] {
            assert!(is_ready(s), "{s}");
        }
        for s in ["", "Mm.", "Okay?", "Okay but why", "hm"] {
            assert!(!is_ready(s), "{s}");
        }
    }

    #[test]
    fn unfinished_thoughts() {
        for s in [
            "It turns because…",
            "It turns because.",
            "So...",
            "The Sun lights it and",
            "It goes up, and then",
            "I think",
            "Because the,",
            "Well, um",
            "It's the shadow of the",
            "If",
        ] {
            assert!(ends_mid_thought(s), "{s}");
        }
        for s in [
            "",
            "Because the Sun lights it.",
            "I think so.",
            "What is it made of?",
            "Where does it come from?",
            "Ten minutes or so.",
            "The sand.",
            "The spa",
            "I don't know what it is.",
            "And!",
        ] {
            assert!(!ends_mid_thought(s), "{s}");
        }
    }
}
