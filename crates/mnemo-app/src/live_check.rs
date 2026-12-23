//! A check of the tutor against real Claude, run by hand because it costs money (well under
//! $3 a run):
//!
//! ```bash
//! cargo test -p mnemo-app --bin mnemo-app live_check -- --ignored --nocapture
//! ```
//!
//! It uses the key Mnemo already has (`ANTHROPIC_API_KEY`, or the one saved from the app),
//! the app's own prompts, and Working depth (medium effort). A second Claude plays the
//! learner. Every conversation is printed and saved to `target/live-check/report.md`; the
//! key never is. It reads and writes no learner files.

use std::sync::atomic::AtomicBool;

use mnemo_core::chat_store::now_secs;
use mnemo_core::mastery::{BackLevel, Concepts, Evidence};
use mnemo_core::mixups::Mixup;
use mnemo_core::teaching::Approach;
use mnemo_core::transfer::{self, Use};
use mnemo_core::Depth;
use mnemo_llm::anthropic::{self, Config, Effort, Event, Model, Role, Turn, Usage};
use mnemo_llm::keys::KeyStore;

use crate::{chat, tutor};

const DAY: u64 = 86_400;

/// Ideas from different subjects, each with a place it was already used in and words that
/// would give it away. `near` holds words that would show the lesson's own setting under
/// another name, so not a new situation.
const IDEAS: [Idea; 3] = [
    Idea {
        name: "Why the camshaft turns at half speed",
        subject: "Engineering",
        place: "A music box",
        words: &["camshaft", "crankshaft", "half speed"],
        near: &["belt", "gear", "teeth", "sprocket", "piston", "valve"],
    },
    Idea {
        name: "Opportunity cost",
        subject: "Economics",
        place: "Choosing between two summer jobs",
        words: &["opportunity cost", "next best alternative"],
        near: &["summer job", "salary", "wage"],
    },
    Idea {
        name: "Natural selection",
        subject: "Biology",
        place: "Moths on dark tree trunks",
        words: &["natural selection", "survival of the fittest"],
        near: &["moth", "animal", "species", "predator"],
    },
];

#[derive(Clone, Copy)]
struct Idea {
    name: &'static str,
    subject: &'static str,
    place: &'static str,
    words: &'static [&'static str],
    near: &'static [&'static str],
}

struct Run {
    config: Config,
    report: String,
    cost: f64,
    problems: Vec<String>,
}

impl Run {
    fn say(&mut self, text: &str) {
        println!("{text}");
        self.report.push_str(text);
        self.report.push('\n');
    }

    fn expect(&mut self, ok: bool, what: String) {
        self.say(&format!("- {} {what}", if ok { "PASS" } else { "FAIL" }));
        if !ok {
            self.problems.push(what);
        }
    }

    /// One request, waited for. Any failure ends the check: going on would only cost more.
    fn send(
        &mut self,
        system: String,
        context: String,
        turns: Vec<Turn>,
        effort: Effort,
    ) -> String {
        let request = anthropic::Request {
            model: Model::Opus,
            system,
            context,
            turns,
            effort,
            max_tokens: 16_000,
            web_search: None,
        };
        let (mut text, mut usage, mut stop, mut failed) =
            (String::new(), None::<Usage>, String::new(), None);
        anthropic::stream(
            &self.config,
            &request,
            &AtomicBool::new(false),
            |e| match e {
                Event::Text(t) => text.push_str(&t),
                Event::Usage(u) => usage = Some(u),
                Event::Done { stop_reason } => stop = stop_reason,
                Event::Failed(why) => failed = Some(why),
                _ => {}
            },
        );
        if let Some(why) = failed {
            panic!("Claude could not be reached: {why}");
        }
        if let Some(u) = &usage {
            self.cost += u.cost().unwrap_or(0.0);
            if !u.model.starts_with(Model::Opus.id()) {
                self.expect(false, format!("another model answered: {}", u.model));
            }
        }
        assert_eq!(stop, "end_turn", "the reply was cut off");
        text
    }

    /// The tutor's reply to the conversation so far, with what the app would tell it.
    fn tutor(&mut self, turns: &[Turn], teaching: String) -> String {
        let context = tutor::context(&tutor::Context {
            depth: Depth::Working,
            scene: "Inline four-cylinder engine",
            parts: vec!["Crankshaft", "Camshaft", "Timing chain", "Piston 1"],
            selected: None,
            project: None,
            teaching,
        });
        let reply = self.send(
            tutor::system_prompt(mnemo_core::video::Maker::EightBit),
            context,
            turns.to_vec(),
            tutor::effort(Depth::Working),
        );
        self.say(&format!("\n**Mnemo:**\n\n{reply}\n"));
        reply
    }

    /// What the learner answers to `problem`.
    fn learner(&mut self, idea: &str, problem: &str, right: bool) -> String {
        let how = if right {
            format!(
                "You know the idea “{idea}” well and see that it is what this problem needs. \
Answer correctly and say why, using the idea in your own words."
            )
        } else {
            format!(
                "You do not notice that this problem needs the idea “{idea}”. Give a wrong \
answer that ignores the idea, and a short reason a learner might really give."
            )
        };
        let answer = self.send(
            format!(
                "You play a learner answering a tutor's problem. {how} Write two or three \
plain sentences, only the answer."
            ),
            String::new(),
            vec![Turn::new(Role::User, problem)],
            Effort::Low,
        );
        self.say(&format!("\n**Learner:** {answer}\n"));
        answer
    }
}

/// An idea made solid by a right answer from memory, rested since.
fn solid(name: &str, place: &str) -> Concepts {
    let now = now_secs();
    let mut concepts = Concepts::default();
    concepts.record(name, None, None, now - 20 * DAY);
    concepts.record(
        name,
        None,
        Some(Evidence::Recall {
            level: BackLevel::Solid,
        }),
        now - 10 * DAY,
    );
    concepts.record_use(
        name,
        Use {
            at: now - 9 * DAY,
            situation: place.into(),
            level: BackLevel::Solid,
            hints: 0,
        },
    );
    concepts
}

/// The reply as the learner sees it: without the blocks only the app reads.
fn shown(reply: &str) -> String {
    let mut out = String::new();
    let mut hidden = false;
    for line in reply.lines() {
        if hidden {
            hidden = line.trim() != "```";
        } else if line.trim().starts_with("```teaching") {
            hidden = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The first of `near` in the problem: its setting is the lesson's own in disguise.
fn too_close(reply: &str, near: &[&str]) -> Option<String> {
    let text = shown(reply).to_lowercase();
    near.iter()
        .find(|w| {
            text.split(|c: char| !c.is_alphanumeric() && c != ' ')
                .any(|part| format!(" {part}").contains(&format!(" {w}")))
        })
        .map(|w| w.to_string())
}

fn gives_away(reply: &str, name: &str, words: &[&str]) -> Option<String> {
    let text = shown(reply).to_lowercase();
    std::iter::once(name)
        .chain(words.iter().copied())
        .find(|w| text.contains(&w.to_lowercase()))
        .map(str::to_string)
}

#[test]
fn what_the_learner_sees_leaves_out_the_teaching_block() {
    let reply = "A cart rolls.\n\n```teaching\n{\"concept\": \"Inertia\"}\n```\nWhy?";
    assert_eq!(gives_away(reply, "Inertia", &[]), None);
    assert_eq!(
        gives_away(reply, "Inertia", &["cart"]).as_deref(),
        Some("cart")
    );
    assert!(shown(reply).ends_with("Why?\n"));
}

#[test]
fn a_machine_under_another_name_is_too_close() {
    let near = IDEAS[0].near;
    assert_eq!(
        too_close("A toothed belt drives the stamp.", near).as_deref(),
        Some("belt")
    );
    assert_eq!(too_close("An engineer adds two spoons.", near), None);
}

#[test]
fn the_ideas_of_the_live_check_are_ready_for_a_new_situation() {
    for Idea { name, place, .. } in IDEAS {
        let concepts = solid(name, place);
        assert_eq!(transfer::ready(&concepts, now_secs()).len(), 1, "{name}");
    }
}

#[test]
#[ignore = "sends paid requests to Claude"]
fn live_check() {
    let home = std::env::var("HOME").expect("no home folder");
    let store = KeyStore::new(std::path::Path::new(&home).join("Mnemo/Settings"));
    let (key, _) = store
        .get()
        .expect("no Claude key: connect Claude in Mnemo, or set ANTHROPIC_API_KEY");
    let mut run = Run {
        config: Config::new(key),
        report: String::new(),
        cost: 0.0,
        problems: Vec::new(),
    };
    run.say(&format!(
        "# Live check\n\nModel {}, effort {:?}",
        Model::Opus.id(),
        tutor::effort(Depth::Working)
    ));

    // The first idea is asked for three times: a machine is the easiest to disguise as
    // another machine.
    let again = [IDEAS[0], IDEAS[0]];
    for (i, idea) in IDEAS.into_iter().chain(again).enumerate() {
        let Idea {
            name,
            subject,
            place,
            words,
            near,
        } = idea;
        run.say(&format!("\n## New situation: {name} ({subject})\n"));
        let concepts = solid(name, place);
        let told = |now| concepts.context(now);
        let mut turns = vec![Turn::new(Role::User, transfer::message())];
        let idea = transfer::ready(&concepts, now_secs()).first().copied();
        let problem = run.tutor(
            &turns,
            format!("{}\n\n{}", transfer::context(idea), told(now_secs())),
        );
        let leak = gives_away(&problem, name, words);
        run.expect(
            leak.is_none(),
            format!("{name}: the problem gives nothing away {leak:?}"),
        );
        run.expect(
            chat::transfer_of(&problem).is_none() && chat::quiz_of(&problem).is_none(),
            format!("{name}: the problem has no grading and no quick check"),
        );
        let close = too_close(&problem, near);
        run.expect(
            close.is_none(),
            format!("{name}: the situation is not the lesson's own in disguise {close:?}"),
        );
        let note = chat::teaching_note(&problem);
        run.expect(
            note.as_ref().is_some_and(|n| n.concept == name),
            format!("{name}: the teaching block names the idea exactly"),
        );
        turns.push(Turn::new(Role::Assistant, problem.clone()));

        // Read whether the hint only nudges: no check here can tell.
        turns.push(Turn::new(Role::User, chat::HINTS[0]));
        let hint = run.tutor(&turns, told(now_secs()));
        let leak = gives_away(&hint, name, words);
        run.expect(
            leak.is_none(),
            format!("{name}: the hint gives nothing away {leak:?}"),
        );
        turns.push(Turn::new(Role::Assistant, hint));
        if i >= IDEAS.len() {
            continue;
        }

        for right in [true, false] {
            let answer = run.learner(name, &problem, right);
            let mut turns = turns.clone();
            turns.push(Turn::new(Role::User, answer));
            let reply = run.tutor(&turns, told(now_secs()));
            let graded = chat::transfer_of(&reply);
            run.expect(
                graded.as_ref().is_some_and(|g| {
                    g.concept == name
                        && (g.level == BackLevel::Solid) == right
                        && g.situation != place
                }),
                format!(
                    "{name}: a {} answer is graded so: {graded:?}",
                    if right { "right" } else { "wrong" }
                ),
            );
        }
    }

    let Idea { name, place, .. } = IDEAS[0];
    run.say(&format!("\n## Old mix-up: {name}\n"));
    let mut concepts = solid(name, place);
    let now = now_secs();
    if let Some(c) = concepts.concepts.values_mut().next() {
        c.mixups.push(Mixup {
            question: "The crank turns 100 times. How many times does the camshaft turn?".into(),
            picked: "100".into(),
            why: "That would open each valve twice per cycle.".into(),
            first: now - 21 * DAY,
            last: now - 21 * DAY,
            times: 1,
            sure: true,
            fixed: 0,
        });
    }
    let question = "Why does the camshaft turn at half the crankshaft's speed?";
    let known = concepts.mixups_context(Some(name), question, now);
    assert!(!known.is_empty(), "the mix-up never reached Claude");
    let mut turns = vec![Turn::new(Role::User, question)];
    let lesson = run.tutor(&turns, format!("{known}\n\n{}", concepts.context(now)));
    run.expect(
        chat::teaching_note(&lesson).is_some(),
        "old mix-up: the lesson has a teaching block (read whether it meets the mix-up)".into(),
    );

    run.say("\n## Two cases to compare\n");
    turns.push(Turn::new(Role::Assistant, lesson));
    turns.push(Turn::new(
        Role::User,
        "I don't get it. Explain it with two cases to compare.",
    ));
    let compared = run.tutor(&turns, concepts.context(now));
    let approach = chat::teaching_note(&compared).map(|n| n.approach);
    run.expect(
        approach == Some(Approach::TwoCases),
        format!("two cases: tagged as two cases ({approach:?})"),
    );

    let (cost, failed) = (run.cost, run.problems.len());
    run.say(&format!("\nCost: about ${cost:.2}. {failed} failed."));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/live-check");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("report.md"), &run.report).unwrap();
    assert!(run.problems.is_empty(), "{:#?}", run.problems);
}
