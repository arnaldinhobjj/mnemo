//! Focus sessions: [`WORK`] minutes of study, then a [`BREAK`], logged in Activity. While
//! one runs, review reminders wait, so nothing pulls the learner away.

/// The study part of a session.
pub const WORK: u64 = 25 * 60;

/// The break after it.
pub const BREAK: u64 = 5 * 60;

/// Where a session started at `started` is at `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Studying, with this many seconds left.
    Work(u64),
    /// On the break, with this many seconds left.
    Break(u64),
    /// Over.
    Done,
}

pub fn phase(started: u64, now: u64) -> Phase {
    let gone = now.saturating_sub(started);
    if gone < WORK {
        Phase::Work(WORK - gone)
    } else if gone < WORK + BREAK {
        Phase::Break(WORK + BREAK - gone)
    } else {
        Phase::Done
    }
}

/// Seconds as a clock: "24:05".
pub fn clock(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The footer's words for a session, or for starting one.
pub fn label(started: Option<u64>, now: u64) -> String {
    match started.map(|s| phase(s, now)) {
        None | Some(Phase::Done) => format!("Focus {} min", WORK / 60),
        Some(Phase::Work(left)) => format!("Focus {} left · Stop", clock(left)),
        Some(Phase::Break(left)) => format!("Break {} left · Stop", clock(left)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_work_then_a_break() {
        let s = 1_000;
        assert_eq!(phase(s, s), Phase::Work(WORK));
        assert_eq!(phase(s, s + WORK - 1), Phase::Work(1));
        assert_eq!(phase(s, s + WORK), Phase::Break(BREAK));
        assert_eq!(phase(s, s + WORK + BREAK), Phase::Done);
        assert_eq!(clock(24 * 60 + 5), "24:05");
        assert_eq!(label(None, s), "Focus 25 min");
        assert_eq!(label(Some(s), s + 55), "Focus 24:05 left · Stop");
        assert_eq!(label(Some(s), s + WORK + 60), "Break 4:00 left · Stop");
    }
}
