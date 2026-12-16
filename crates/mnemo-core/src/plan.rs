//! A study plan with a goal date: the learner names a goal ("pass the anatomy exam") and a
//! day; Mnemo writes the lessons it takes (a `plan` block in its reply) and they are laid
//! out over the days left, keeping the last part of the time for reviews only. Reviews of
//! what was learnt are pulled in to come back just before the date ([`Deck::peak_by`]
//! in `checks.rs`), so they peak when they are needed.
//!
//! One plan at a time, for the learner, in `plan.json` in the learner folder.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::palace::DAY;

const FILE: &str = "plan.json";

/// The share of the days kept for reviews only, at the end of the plan.
pub const REVIEW_SHARE: f64 = 0.2;

/// Most lessons in one plan.
pub const MAX_STEPS: usize = 30;

/// The furthest a goal date may be.
pub const MAX_DAYS: u64 = 365;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// The lesson, as Mnemo named it.
    pub title: String,
    /// The day it is planned for (the start of that day, UTC).
    pub day: u64,
    /// When the learner marked it done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<u64>,
    /// It was marked done by passing a ready check ([`ReadyCheck`]), not by hand.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ready: bool,
    /// It was skipped by the course placement ([`Placement`]): known already.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub placed: bool,
}

/// Quick checks in a ready-to-move-on check.
pub const READY_QUESTIONS: u32 = 3;

/// A ready-to-move-on check (to-do item 6): before a plan lesson counts as done, a few
/// quick checks mixing its ideas, answered without the tutor's help. Proof of learning is
/// a test taken without help, so only an unaided right answer (no hint, not a guess)
/// counts; every one must be right for the lesson to pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyCheck {
    /// The plan lesson it is for.
    pub step: usize,
    pub title: String,
    pub asked: u32,
    pub right: u32,
}

impl ReadyCheck {
    pub fn new(step: usize, title: &str) -> ReadyCheck {
        ReadyCheck {
            step,
            title: title.to_string(),
            asked: 0,
            right: 0,
        }
    }

    /// Counts an answered check; `Some(passed)` once the last one is in.
    pub fn record(&mut self, right_unaided: bool) -> Option<bool> {
        if self.over() {
            return None;
        }
        self.asked += 1;
        if right_unaided {
            self.right += 1;
        }
        self.over().then(|| self.passed())
    }

    pub fn over(&self) -> bool {
        self.asked >= READY_QUESTIONS
    }

    pub fn passed(&self) -> bool {
        self.over() && self.right == READY_QUESTIONS
    }

    /// The tutor's instructions while the check runs.
    pub fn context(&self) -> String {
        if self.over() {
            return format!(
                "The ready check for the study-plan lesson \"{}\" is over: {} of {} right \
without help. {} Say so in one or two sentences; teach nothing new and ask no more checks.",
                self.title,
                self.right,
                READY_QUESTIONS,
                if self.passed() {
                    "The lesson counts as done: the learner can move on."
                } else {
                    "Not yet: name the idea that needs another look and suggest going over it \
again before trying the check later."
                }
            );
        }
        format!(
            "This chat is a ready-to-move-on check for the study-plan lesson \"{}\": quick \
check {} of {}. Ask exactly one quick check (a quiz block) on the lesson's ideas, mixing \
them and different from any asked before in this chat. No teaching, worked example or hint \
before it: it shows what the learner can do unaided. After an answer, give one or two \
sentences of feedback on it, then the next check.",
            self.title,
            self.asked + 1,
            READY_QUESTIONS
        )
    }
}

/// Most quick checks in a course placement.
pub const PLACEMENT_MAX: usize = 8;

/// Misses in a row that end a course placement.
pub const PLACEMENT_MISSES: u32 = 2;

/// A course placement (to-do item 5): before a new plan starts, one quick check per lesson,
/// in order and without help, to find where the learner should start. Prior knowledge
/// decides which teaching works, so lessons the learner already knows are skipped rather
/// than taught again. A right answer without help skips its lesson; two misses in a row
/// end it, since later lessons build on the missed ones. The answers are not evidence for
/// what the learner knows and are not kept for reviews: nothing was taught yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    /// The plan lessons to ask about, in order: (index in the plan, title).
    pub lessons: Vec<(usize, String)>,
    /// How many have been asked.
    pub asked: usize,
    pub misses: u32,
    /// The plan lessons answered right without help.
    pub known: Vec<usize>,
}

impl Placement {
    /// A placement over the lessons of `plan` not done yet (at most [`PLACEMENT_MAX`]).
    pub fn new(plan: &Plan) -> Option<Placement> {
        let lessons: Vec<(usize, String)> = plan
            .steps
            .iter()
            .enumerate()
            .filter(|(_, s)| s.done.is_none())
            .take(PLACEMENT_MAX)
            .map(|(i, s)| (i, s.title.clone()))
            .collect();
        (!lessons.is_empty()).then_some(Placement {
            lessons,
            asked: 0,
            misses: 0,
            known: Vec::new(),
        })
    }

    pub fn over(&self) -> bool {
        self.asked >= self.lessons.len() || self.misses >= PLACEMENT_MISSES
    }

    /// The lesson being asked about now.
    pub fn current(&self) -> Option<&(usize, String)> {
        (!self.over())
            .then(|| self.lessons.get(self.asked))
            .flatten()
    }

    /// Counts the answer to the current lesson's check; `true` once the placement is over.
    pub fn record(&mut self, right_unaided: bool) -> Option<bool> {
        let (step, _) = self.current()?.clone();
        self.asked += 1;
        if right_unaided {
            self.known.push(step);
            self.misses = 0;
        } else {
            self.misses += 1;
        }
        Some(self.over())
    }

    /// The first lesson to teach once it is over: the first asked about and not known,
    /// or the first after those asked.
    pub fn start(&self, plan: &Plan) -> Option<usize> {
        plan.steps
            .iter()
            .enumerate()
            .position(|(i, s)| s.done.is_none() && !self.known.contains(&i))
    }

    /// The tutor's instructions while it runs.
    pub fn context(&self, goal: &str) -> String {
        match self.current() {
            Some((_, title)) => format!(
                "This chat is a placement for the study plan \"{goal}\": it finds which \
lessons the learner already knows, so the plan can skip them. Question {} of at most {}, on \
the lesson \"{title}\". Ask exactly one quick check (a quiz block) that someone who had \
finished that lesson could answer, on that lesson only. Teach nothing and give no hint or \
worked example before it. After an answer, say in one sentence whether it was right and \
what the right answer is, without explaining further: the lesson itself will teach it. \
Then the next question.",
                self.asked + 1,
                self.lessons.len()
            ),
            None => format!(
                "The placement for the study plan \"{goal}\" is over: {} of {} lessons known \
already ({}). Say so warmly in one or two sentences, name the lesson the plan now starts \
with, and offer to start it; teach nothing yet and ask no more checks.",
                self.known.len(),
                self.asked,
                if self.known.is_empty() {
                    "the plan starts at the beginning".to_string()
                } else {
                    format!(
                        "skipped: {}",
                        self.lessons
                            .iter()
                            .filter(|(i, _)| self.known.contains(i))
                            .map(|(_, t)| t.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// What the learner wants to reach, in their words.
    pub goal: String,
    /// The goal day as the learner gave it (`YYYY-MM-DD`).
    pub date: String,
    /// The start of the goal day (UTC).
    pub deadline: u64,
    pub created: u64,
    #[serde(default)]
    pub steps: Vec<Step>,
}

/// The start of the UTC day holding `t`.
pub fn day_of(t: u64) -> u64 {
    t - t % DAY
}

/// Reads `YYYY-MM-DD` as the start of that day (UTC).
pub fn parse_date(s: &str) -> Option<u64> {
    let mut it = s.trim().splitn(3, '-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_civil(y, m, d);
    // Reject days a month doesn't have (31 April becomes 1 May otherwise).
    (civil_from_days(days) == (y, m, d)).then_some(days as u64 * DAY)
}

/// The `YYYY-MM-DD` of the day holding `t` (UTC).
pub fn date_words(t: u64) -> String {
    let (y, m, d) = civil_from_days((t / DAY) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

// Howard Hinnant's day-count algorithms.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

/// Why a goal can't be planned yet, in the learner's words; `Ok` with the deadline when it
/// can.
pub fn check_goal(goal: &str, date: &str, now: u64) -> Result<u64, &'static str> {
    if goal.trim().is_empty() {
        return Err("Say what you want to reach.");
    }
    let Some(deadline) = parse_date(date) else {
        return Err("Write the date as year-month-day, like 2027-03-20.");
    };
    let days = deadline.saturating_sub(day_of(now)) / DAY;
    if deadline <= day_of(now) {
        return Err("Pick a day after today.");
    }
    if days > MAX_DAYS {
        return Err("Pick a day within a year.");
    }
    Ok(deadline)
}

/// What the learner sends to ask for a plan.
pub fn request(goal: &str, date: &str, days: u64) -> String {
    format!(
        "Plan my study: “{}”, by {date} ({days} day{} from now).",
        goal.trim(),
        if days == 1 { "" } else { "s" }
    )
}

/// The goal and date of a [`request`], if `text` is one.
pub fn read_request(text: &str) -> Option<(String, String)> {
    let rest = text.trim().strip_prefix("Plan my study: “")?;
    let (goal, rest) = rest.split_once("”, by ")?;
    let date = rest.split_whitespace().next()?;
    Some((goal.to_string(), date.to_string()))
}

/// The lessons in a `plan` block: one per line, as a list (`- `, `* ` or `1. `).
pub fn parse_block(body: &str) -> Option<Vec<String>> {
    let steps: Vec<String> = body
        .lines()
        .map(str::trim)
        .filter_map(|l| {
            let l = l
                .strip_prefix("- ")
                .or_else(|| l.strip_prefix("* "))
                .or_else(|| {
                    let (n, rest) = l.split_once(". ")?;
                    n.chars().all(|c| c.is_ascii_digit()).then_some(rest)
                })?;
            let l = l.trim();
            (!l.is_empty()).then(|| l.to_string())
        })
        .take(MAX_STEPS)
        .collect();
    (!steps.is_empty()).then_some(steps)
}

/// Lays `titles` out from today to the day before `deadline`: lessons spread evenly over
/// the first part of the days, the last [`REVIEW_SHARE`] kept for reviews only (at least
/// one day when there are three or more).
pub fn lay_out(titles: &[String], now: u64, deadline: u64) -> Vec<Step> {
    let today = day_of(now);
    let days = (deadline.saturating_sub(today) / DAY).max(1);
    let review = if days >= 3 {
        ((days as f64 * REVIEW_SHARE).round() as u64).max(1)
    } else {
        0
    };
    let learn = (days - review).max(1);
    let n = titles.len().max(1) as u64;
    titles
        .iter()
        .enumerate()
        .map(|(i, t)| Step {
            title: t.clone(),
            day: today + (i as u64 * learn / n) * DAY,
            done: None,
            ready: false,
            placed: false,
        })
        .collect()
}

impl Plan {
    pub fn new(goal: &str, date: &str, deadline: u64, titles: &[String], now: u64) -> Plan {
        Plan {
            goal: goal.trim().to_string(),
            date: date.to_string(),
            deadline,
            created: now,
            steps: lay_out(titles, now, deadline),
        }
    }

    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    pub fn load(dir: &Path) -> Option<Plan> {
        std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        std::fs::write(Self::path(dir), json)
    }

    pub fn remove(dir: &Path) -> io::Result<()> {
        match std::fs::remove_file(Self::path(dir)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    pub fn done(&self) -> usize {
        self.steps.iter().filter(|s| s.done.is_some()).count()
    }

    /// Days left until the goal day (0 on the day itself).
    pub fn days_left(&self, now: u64) -> u64 {
        self.deadline.saturating_sub(day_of(now)) / DAY
    }

    /// The first lesson not done yet.
    pub fn next(&self) -> Option<usize> {
        self.steps.iter().position(|s| s.done.is_none())
    }

    /// Lessons planned for before today that aren't done.
    pub fn behind(&self, now: u64) -> usize {
        self.steps
            .iter()
            .filter(|s| s.done.is_none() && s.day < day_of(now))
            .count()
    }

    /// Marks lesson `i` done (or not done again).
    pub fn toggle(&mut self, i: usize, now: u64) {
        if let Some(s) = self.steps.get_mut(i) {
            s.done = match s.done {
                Some(_) => None,
                None => Some(now),
            };
            s.ready = false;
        }
    }

    /// Lesson `i` passed its ready check: done.
    pub fn pass(&mut self, i: usize, now: u64) {
        if let Some(s) = self.steps.get_mut(i) {
            s.done = Some(now);
            s.ready = true;
        }
    }

    /// Whether a course placement may still run: nothing done yet.
    pub fn can_place(&self) -> bool {
        self.done() == 0 && !self.steps.is_empty()
    }

    /// Skips the lessons a placement found known (marked done and placed), then spreads the
    /// lessons left from today over the days before the reviews.
    pub fn place(&mut self, known: &[usize], now: u64) {
        for &i in known {
            if let Some(s) = self.steps.get_mut(i) {
                s.done = Some(now);
                s.placed = true;
            }
        }
        let left: Vec<String> = self
            .steps
            .iter()
            .filter(|s| s.done.is_none())
            .map(|s| s.title.clone())
            .collect();
        let mut days = lay_out(&left, now, self.deadline)
            .into_iter()
            .map(|s| s.day);
        for s in self.steps.iter_mut().filter(|s| s.done.is_none()) {
            if let Some(d) = days.next() {
                s.day = d;
            }
        }
    }

    /// What to send to start a placement.
    pub fn placement_request(&self) -> String {
        format!(
            "Placement for my study plan (“{}”): I may know some of it already. Ask me one \
quick check per lesson, in order, without teaching, so the plan can skip what I know.",
            self.goal
        )
    }

    /// What to send to start lesson `i`'s ready check.
    pub fn ready_request(&self, i: usize) -> Option<String> {
        let s = self.steps.get(i)?;
        Some(format!(
            "Ready check for my study plan (“{}”): {}. Ask me {READY_QUESTIONS} quick checks \
that mix its ideas, one at a time, without teaching first.",
            self.goal, s.title
        ))
    }

    /// One line on where the plan stands.
    pub fn standing(&self, now: u64) -> String {
        let left = self.days_left(now);
        let total = self.steps.len();
        let done = self.done();
        let days = match left {
            0 => "The goal day is today.".to_string(),
            1 => "1 day to go.".to_string(),
            n => format!("{n} days to go."),
        };
        let pace = if done == total {
            "Every lesson is done: reviews now keep it fresh for the day.".to_string()
        } else {
            match self.behind(now) {
                0 => format!("{done} of {total} lessons done, on track."),
                n => format!(
                    "{done} of {total} lessons done, {n} behind: one extra lesson a day \
catches up."
                ),
            }
        };
        format!("{days} {pace}")
    }

    /// What to send to start lesson `i`.
    pub fn lesson_request(&self, i: usize) -> Option<String> {
        let s = self.steps.get(i)?;
        Some(format!(
            "Teach me the next lesson of my study plan (“{}”): {}.",
            self.goal, s.title
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ready_check_needs_every_answer_right_unaided() {
        let mut c = ReadyCheck::new(1, "Valve timing");
        assert!(c.context().contains("quick check 1 of 3"));
        assert_eq!(c.record(true), None);
        assert_eq!(c.record(true), None);
        assert!(c.context().contains("quick check 3 of 3"));
        assert_eq!(c.record(true), Some(true));
        assert!(c.context().contains("counts as done"));
        assert_eq!(c.record(true), None, "nothing after the last");
        let mut c = ReadyCheck::new(1, "Valve timing");
        c.record(true);
        c.record(false);
        assert_eq!(c.record(true), Some(false));
        assert!(c.context().contains("2 of 3 right") && c.context().contains("Not yet"));
        let mut plan = Plan::new(
            "Engines",
            "2027-01-10",
            parse_date("2027-01-10").unwrap(),
            &["Strokes".to_string(), "Valve timing".to_string()],
            parse_date("2027-01-01").unwrap(),
        );
        plan.pass(1, 5);
        assert!(plan.steps[1].ready && plan.steps[1].done == Some(5));
        assert!(plan
            .ready_request(0)
            .unwrap()
            .contains("Ready check for my study plan"));
        plan.toggle(1, 6);
        assert!(!plan.steps[1].ready && plan.steps[1].done.is_none());
    }

    #[test]
    fn a_placement_skips_known_lessons_and_stops_after_two_misses() {
        let titles: Vec<String> = ["Strokes", "Valves", "Timing", "Firing order", "Balance"]
            .iter()
            .map(|t| t.to_string())
            .collect();
        let now = parse_date("2027-01-01").unwrap();
        let mut plan = Plan::new(
            "Engines",
            "2027-01-11",
            parse_date("2027-01-11").unwrap(),
            &titles,
            now,
        );
        assert!(plan.can_place());
        let mut p = Placement::new(&plan).unwrap();
        assert!(p.context("Engines").contains("\"Strokes\""));
        assert_eq!(p.record(true), Some(false));
        assert_eq!(p.record(false), Some(false));
        assert!(p.context("Engines").contains("\"Timing\""));
        assert_eq!(
            p.record(true),
            Some(false),
            "a right answer resets the misses"
        );
        assert_eq!(p.record(false), Some(false));
        assert_eq!(p.record(false), Some(true), "two misses in a row end it");
        assert_eq!(p.record(true), None);
        assert_eq!(p.known, vec![0, 2]);
        assert!(p.context("Engines").contains("skipped: Strokes, Timing"));
        assert_eq!(p.start(&plan), Some(1));
        plan.place(&p.known, now + DAY);
        assert!(plan.steps[0].placed && plan.steps[2].done.is_some());
        assert!(!plan.can_place());
        assert_eq!(plan.next(), Some(1));
        assert_eq!(plan.steps[1].day, now + DAY, "the rest starts today");
        assert!(plan.steps[4].day > plan.steps[3].day);
    }

    #[test]
    fn dates_read_and_write_both_ways() {
        let t = parse_date("2027-03-20").unwrap();
        assert_eq!(date_words(t), "2027-03-20");
        assert_eq!(date_words(t + DAY - 1), "2027-03-20");
        assert_eq!(parse_date("2026-12-16"), Some(1_797_379_200));
        assert_eq!(parse_date("2027-02-29"), None, "not a leap year");
        assert!(parse_date("2028-02-29").is_some());
        assert_eq!(parse_date("20 March"), None);
    }

    #[test]
    fn goals_need_words_and_a_day_ahead() {
        let now = parse_date("2026-12-16").unwrap() + 3600;
        assert!(check_goal("", "2027-01-01", now).is_err());
        assert_eq!(
            check_goal("Exam", "2026-12-16", now),
            Err("Pick a day after today.")
        );
        assert_eq!(
            check_goal("Exam", "2028-01-01", now),
            Err("Pick a day within a year.")
        );
        assert_eq!(
            check_goal("Exam", "2026-12-26", now),
            parse_date("2026-12-26").ok_or("")
        );
    }

    #[test]
    fn requests_and_blocks_round_trip() {
        let r = request("Pass the anatomy exam", "2027-03-20", 94);
        assert_eq!(
            read_request(&r),
            Some(("Pass the anatomy exam".into(), "2027-03-20".into()))
        );
        assert_eq!(read_request("Plan my day"), None);
        let steps = parse_block("\n- Bones\n2. Muscles\n* Nerves\nNot a step\n-  \n").unwrap();
        assert_eq!(steps, ["Bones", "Muscles", "Nerves"]);
        assert_eq!(parse_block("\nnothing\n"), None);
    }

    #[test]
    fn lessons_spread_out_and_leave_days_for_reviews() {
        let now = parse_date("2026-12-16").unwrap() + 3600;
        let deadline = parse_date("2026-12-26").unwrap();
        let titles: Vec<String> = (1..=4).map(|i| format!("Lesson {i}")).collect();
        let mut plan = Plan::new("Exam", "2026-12-26", deadline, &titles, now);
        let days: Vec<u64> = plan
            .steps
            .iter()
            .map(|s| (s.day - day_of(now)) / DAY)
            .collect();
        // Ten days: two kept for reviews, the four lessons over the first eight.
        assert_eq!(days, [0, 2, 4, 6]);
        assert_eq!(plan.next(), Some(0));
        assert_eq!(
            plan.standing(now),
            "10 days to go. 0 of 4 lessons done, on track."
        );
        let later = now + 3 * DAY;
        assert_eq!(plan.behind(later), 2);
        plan.toggle(0, later);
        plan.toggle(1, later);
        assert_eq!(
            (plan.done(), plan.behind(later), plan.next()),
            (2, 0, Some(2))
        );
        plan.toggle(1, later);
        assert_eq!(plan.next(), Some(1));
        assert!(plan
            .lesson_request(1)
            .unwrap()
            .ends_with("(“Exam”): Lesson 2."));
    }
}
