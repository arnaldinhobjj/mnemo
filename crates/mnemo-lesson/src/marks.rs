//! What the tutor is told about an answer to one of its checks, so the next reply speaks to
//! exactly what the learner did.

use mnemo_core::blank::{Blank, Grade};
use mnemo_core::order::Order;
use mnemo_core::quiz::{Quiz, Sure};

/// A pick on a quick check: option `k`, how sure they were, and how many options a hint
/// ruled out first.
pub fn quiz_note(q: &Quiz, k: usize, sure: Option<Sure>, ruled: usize) -> String {
    let right = q.is_right(k);
    let mut quiz_note = if right {
        format!(
            "The learner just answered the quick check \"{}\" with \"{}\": right.",
            q.question, q.options[k].text
        )
    } else {
        format!(
            "The learner just answered the quick check \"{}\" with \"{}\": not \
right (that option shows: {}). The right answer is \"{}\". Address that exact \
misconception.",
            q.question, q.options[k].text, q.options[k].why, q.options[q.answer].text
        )
    };
    match (right, sure) {
        (false, Some(Sure::Sure)) => quiz_note.push_str(
            " They were sure of it: a confident error. Say warmly that it is a \
common, understandable mistake, show plainly why that option fails, then why the right one \
works; a confident error that is corrected well is remembered best.",
        ),
        (true, Some(Sure::Guessing)) => quiz_note.push_str(
            " But they were guessing, so treat it as not known yet: explain briefly \
why it is right, and check it again soon in a new form.",
        ),
        (true, Some(Sure::Sure)) => quiz_note.push_str(" They were sure, and right: move on."),
        (false, Some(Sure::Guessing)) => quiz_note.push_str(
            " They said they were guessing, so teach it as new rather than as a \
mistake to undo.",
        ),
        (_, None) => {}
    }
    if ruled > 0 {
        quiz_note.push_str(&format!(
            " They used a hint first that ruled out {ruled} wrong option{}, so a \
right answer shows less than an unaided one: check it again later without help.",
            if ruled == 1 { "" } else { "s" }
        ));
    }
    quiz_note
}

/// An order given on an ordering check.
pub fn order_note(o: &Order, given: &[usize], hinted: bool) -> String {
    let mut note = match Order::mix_up(given) {
        None => format!(
            "The learner just put the steps of \"{}\" in the right order. They see how the \
steps connect: move on.",
            o.prompt
        ),
        Some((a, b)) => format!(
            "The learner just put the steps of \"{}\" in this order: {}. {} of {} are in \
the right place; the right order is {}. They put \"{}\" before \"{}\": explain why \"{}\" has \
to come first (what it makes possible, or what would go wrong the other way round), then \
let them try the order again in their head.",
            o.prompt,
            given
                .iter()
                .map(|&k| o.steps[k].as_str())
                .collect::<Vec<_>>()
                .join(" → "),
            Order::in_place(given),
            o.steps.len(),
            o.steps.join(" → "),
            o.steps[b],
            o.steps[a],
            o.steps[a],
        ),
    };
    if hinted {
        note.push_str(&format!(
            " The first step (\"{}\") was given to them as a hint, so a right order is not \
yet secure: check it again later without help.",
            o.steps[0]
        ));
    }
    note
}

/// What was typed on a blank (`None`: "I don't know yet").
pub fn blank_note(b: &Blank, typed: Option<&str>, hinted: bool) -> String {
    let grade = typed.map_or(Grade::DontKnow, |t| b.grade(t));
    let answer = &b.answers[0];
    let mut note = match (grade, typed) {
        (Grade::Right, Some(t)) => format!(
            "The learner just filled in the blank \"{}\" from memory with \"{t}\": right. \
Recalled, not recognised: a strong sign. Move on.",
            b.prompt
        ),
        (Grade::Close, Some(t)) => format!(
            "The learner just filled in the blank \"{}\" with \"{t}\": right, misspelt (it is \
\"{answer}\"). Count it as known; mention the spelling in a few words only.",
            b.prompt
        ),
        (Grade::Wrong, Some(t)) => format!(
            "The learner just filled in the blank \"{}\" with \"{t}\": not right; the answer \
is \"{answer}\". Work out what their word shows they think, address that, and give one \
memorable link to the right word.",
            b.prompt
        ),
        _ => format!(
            "The learner said they don't know the blank in \"{}\" yet (the answer is \
\"{answer}\"). That is honest, not a mistake: teach it briefly as new, with a hook to \
remember it by, and check it again later.",
            b.prompt
        ),
    };
    if hinted {
        note.push_str(&format!(
            " They took a hint first (\"{}\"), so a right answer is not yet secure: \
check it again later without help.",
            b.hint()
        ));
    }
    note
}
