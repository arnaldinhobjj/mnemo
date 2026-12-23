//! What the page shows, as JSON. Words the Mac app also says come from the shared crates.

use mnemo_core::blank::Grade as Typed;
use mnemo_core::chat::Speaker;
use mnemo_core::chat_store::now_secs;
use mnemo_core::checks::{Check, Outcome, TYPED_GAP};
use mnemo_core::mastery::{self, Status};
use mnemo_core::order::Order;
use mnemo_core::palace::DAY;
use mnemo_core::quiz;
use mnemo_core::{flash, idea_map, plot, practice, rhythm, stats, transfer};
use mnemo_lesson::reply::{self, Block};
use mnemo_lesson::review::{done_words, grown_words, review_finish_note};
use serde_json::{json, Value};

use crate::engine::Engine;

/// Questions to start from, with their subject.
const STARTERS: [(&str, &str); 3] = [
    ("How does the heart pump blood?", "Biology"),
    ("Why do we have seasons?", "Earth science"),
    ("How does a four-cylinder engine work?", "Engineering"),
];

/// How a wait reads on a button: "Again today", "In 2 days".
fn wait_words(due: u64, now: u64) -> String {
    match due.saturating_sub(now) {
        w if w < DAY / 2 => "Again today".into(),
        w => match (w + DAY / 2) / DAY {
            0 | 1 => "Tomorrow".into(),
            n if n < 60 => format!("In {n} days"),
            n => format!("In {} months", (n + 15) / 30),
        },
    }
}

/// The open chat, without its blocks ([`message`] gives those).
pub fn chat(e: &Engine) -> Value {
    let c = &e.conversation;
    let title = match (&e.chat_title, c.is_empty()) {
        (Some(t), _) => t.clone(),
        (None, true) => String::new(),
        (None, false) => c.title(),
    };
    let notes = reply::teaching_notes(&c.messages);
    let step = reply::hint_step(&c.messages);
    let situation = reply::open_situation(&c.messages).is_some();
    let past = notes
        .last()
        .map(|n| e.concepts.past(&n.concept))
        .unwrap_or_default();
    let ways: Vec<Value> = std::iter::once((reply::AnotherWay::Any, "Your choice".to_string()))
        .chain(
            mnemo_core::teaching::untried_with(&notes, &e.learner, &past)
                .into_iter()
                .map(|a| {
                    let w = if past.landed == Some(a) {
                        reply::AnotherWay::Worked(a)
                    } else {
                        reply::AnotherWay::Way(a)
                    };
                    (w, w.to_string())
                }),
        )
        .map(|(w, label)| json!({ "label": label, "message": w.request() }))
        .collect();
    let mut ideas: Vec<String> = Vec::new();
    for n in &notes {
        if !ideas.iter().any(|i| i.eq_ignore_ascii_case(&n.concept)) {
            ideas.push(n.concept.clone());
        }
    }
    json!({
        "id": e.chat_id,
        "title": title,
        "count": c.messages.len(),
        "streaming": c.is_streaming(),
        "thinking": e.thinking(),
        "concept": notes.last().map(|n| &n.concept),
        "teachBack": e.teach_back_offer(),
        "ways": if situation { vec![] } else { ways },
        "gotIt": (!situation).then_some(reply::GOT_IT),
        "hint": (!e.check_open() && !reply::graded_last(&c.messages))
            .then(|| reply::HINTS.get(step))
            .flatten(),
        "wrapUp": (!ideas.is_empty()).then(|| mnemo_core::recall::message(&ideas)),
    })
}

/// Message `i` with its blocks. A check knows how it was answered from the message after it.
pub fn message(e: &Engine, i: usize) -> Value {
    let messages = &e.conversation.messages;
    let Some(m) = messages.get(i) else {
        return Value::Null;
    };
    if m.speaker == Speaker::User {
        return json!({ "who": "learner", "text": m.text });
    }
    let answer = messages
        .get(i + 1)
        .filter(|a| a.speaker == Speaker::User)
        .map(|a| a.text.as_str());
    let blocks: Vec<Value> = reply::blocks(&m.text)
        .iter()
        .map(|b| block(b, answer))
        .collect();
    json!({
        "who": "mnemo",
        "streaming": m.streaming,
        "stopped": m.stopped,
        "failed": m.text.starts_with(reply::FAILED) || reply::failure_at(&m.text).is_some(),
        "blocks": blocks,
    })
}

fn choices(q: &quiz::Quiz) -> Vec<Value> {
    q.options
        .iter()
        .map(|o| json!({ "text": o.text, "why": o.why }))
        .collect()
}

/// A gap to type in: what comes before and after it.
fn gap(b: &mnemo_core::blank::Blank) -> Value {
    let (before, after) = b.parts();
    json!([before, after])
}

fn typed_words(g: Typed) -> &'static str {
    match g {
        Typed::Right => "right",
        Typed::Close => "close",
        Typed::Wrong => "wrong",
        Typed::DontKnow => "dontknow",
    }
}

fn block(b: &Block, answer: Option<&str>) -> Value {
    match b {
        Block::Markdown(text) => json!({ "type": "text", "text": text }),
        Block::Animation(a) | Block::Predict(a) => json!({
            "type": "picture",
            "title": a.title(),
            "beats": [],
            "predict": matches!(b, Block::Predict(_)),
        }),
        Block::Scene(s) => json!({
            "type": "picture",
            "title": s.heading(),
            "beats": (0..s.beats()).map(|k| s.caption_at_beat(k)).collect::<Vec<_>>(),
            "predict": false,
        }),
        Block::Model(m) => json!({ "type": "model", "title": m.title, "note": m.note }),
        Block::Palace(l) => json!({
            "type": "palace",
            "topic": l.topic,
            "items": l.items.iter().map(|i| json!({
                "title": i.title, "image": i.image,
            })).collect::<Vec<_>>(),
        }),
        Block::Quiz(q) => json!({
            "type": "quiz",
            "question": q.question,
            "options": choices(q),
            "right": q.answer,
            "picked": answer.and_then(|a| q.chosen(a)),
            "dontKnow": answer.is_some_and(quiz::dont_know),
            "past": answer.is_some(),
        }),
        Block::Blank(b) => {
            use mnemo_core::blank::Blank;
            let typed = answer.and_then(Blank::typed);
            json!({
                "type": "blank",
                "task": b.task,
                "before": b.before,
                "gap": gap(b),
                "after": b.after,
                "hint": b.hint(),
                "answer": b.answers[0],
                "why": b.why,
                "typed": typed.flatten(),
                "grade": typed.map(|t| typed_words(t.map_or(Typed::DontKnow, |t| b.grade(t)))),
                "past": answer.is_some(),
            })
        }
        Block::Order(o) => json!({
            "type": "order",
            "prompt": o.prompt,
            "steps": o.steps,
            "shown": o.shuffled(o.seed()),
            "why": o.why,
            "given": answer.and_then(|a| o.read(a)),
            "past": answer.is_some(),
        }),
        Block::Diagnose(d) => json!({
            "type": "diagnose",
            "questions": d.questions.iter().map(|q| json!({
                "question": q.question, "options": choices(q),
            })).collect::<Vec<_>>(),
            "past": answer.is_some(),
        }),
        Block::Feedback(f) => json!({
            "type": "feedback",
            "concept": f.concept,
            "level": f.level.label(),
            "right": f.right,
            "missing": f.missing,
            "mixedUp": f.mixed_up,
        }),
        Block::Recall(r) => json!({
            "type": "recall",
            "items": r.items.iter().map(|i| json!({
                "concept": i.concept, "level": i.level.label(), "note": i.note,
            })).collect::<Vec<_>>(),
        }),
        Block::Transfer(g) => json!({
            "type": "transfer",
            "concept": g.concept,
            "situation": g.situation,
            "shared": g.shared,
        }),
        Block::Cards(s) => json!({
            "type": "cards",
            "cards": s.cards.iter().map(|c| json!({
                "front": c.front, "back": c.back,
            })).collect::<Vec<_>>(),
        }),
        Block::Problem(p) => json!({
            "type": "problem", "task": p.task, "past": answer.is_some(),
        }),
        Block::Marking(m) => json!({
            "type": "marking",
            "solved": m.solved,
            "wrong": m.wrong,
            "why": m.why,
            "next": m.next,
        }),
        Block::Plan(steps) => json!({ "type": "plan", "steps": steps }),
        Block::Plot(p) => json!({
            "type": "plot",
            "title": p.title,
            "sliders": p.sliders,
            "source": p.to_json(),
        }),
        Block::Say(s) => json!({
            "type": "say", "phrase": s.phrase, "meaning": s.meaning, "sounds": s.sounds,
        }),
        Block::Playground(code) => json!({ "type": "code", "code": code }),
        Block::Recap(r) => json!({
            "type": "recap",
            "title": r.title,
            "lines": r.lines.iter().map(|l| json!({
                "guest": l.voice == mnemo_core::recap::Voice::Guest, "text": l.text,
            })).collect::<Vec<_>>(),
        }),
        // The teaching note is Mnemo's own; videos are made in the Mac app.
        Block::Teaching(_) | Block::Video(_) => json!({ "type": "none" }),
    }
}

/// A graph's curves as points, for sliders at `values`.
pub fn plot(source: &str, values: &[f64]) -> Value {
    const POINTS: usize = 240;
    let Some(p) = plot::parse_block(source) else {
        return Value::Null;
    };
    let vars = p.vars(values);
    let y = p.y_range(values);
    let curves: Vec<Value> = p
        .curves
        .iter()
        .map(|c| {
            let points: Vec<Value> = (0..=POINTS)
                .map(|k| {
                    let x = p.x.0 + (p.x.1 - p.x.0) * k as f64 / POINTS as f64;
                    let y = c.expr.eval(x, &vars);
                    json!([x, y.is_finite().then_some(y)])
                })
                .collect();
            json!({ "label": c.label, "text": c.text, "points": points })
        })
        .collect();
    let marks: Vec<Value> = p
        .points
        .iter()
        .map(|m| (m.x.at(&vars), m.y.at(&vars), &m.label))
        .filter(|(x, y, _)| x.is_finite() && y.is_finite())
        .map(|(x, y, label)| json!({ "x": x, "y": y, "label": label }))
        .collect();
    json!({ "x": [p.x.0, p.x.1], "y": [y.0, y.1], "curves": curves, "marks": marks })
}

pub fn home(e: &Engine) -> Value {
    let now = now_secs();
    let (checks, cards) = e.checks.due_kinds(now);
    let due = e.checks.due_count(now);
    let latest = e.chats.values().max_by_key(|c| c.updated);
    let revisit: Vec<Value> = e
        .concepts
        .to_revisit_but(now, 3, |c| e.checks.covers(&c.name))
        .into_iter()
        .map(|(c, why)| {
            let state = match why {
                mastery::Revisit::Fading => "Fading",
                _ => c.status().label(),
            };
            json!({
                "name": c.name,
                "state": format!("{state} · {}", c.summary()),
                "action": why.action(),
                "message": mastery::refresher_message_for(&e.concepts, c, why),
            })
        })
        .collect();
    let mixed = practice::pick(&e.concepts, now);
    let names: Vec<&str> = mixed.iter().map(|c| c.name.as_str()).collect();
    let ready = transfer::ready(&e.concepts, now).len();
    json!({
        "due": due,
        "dueWords": mnemo_core::checks::due_words(checks, cards),
        "palaceDue": e.palace.due(now, None, usize::MAX).len(),
        "latest": latest.map(|c| json!({
            "id": c.id, "title": c.title(), "when": mastery::ago(c.updated, now),
        })),
        "starters": STARTERS.iter().map(|(q, s)| json!({ "question": q, "subject": s }))
            .collect::<Vec<_>>(),
        "revisit": revisit,
        "practice": (!names.is_empty()).then(|| json!({
            "count": names.len(),
            "message": practice::message(&names, practice::close(&e.concepts, &mixed)),
        })),
        "situation": (ready > 0).then(|| json!({
            "count": ready, "message": transfer::message(),
        })),
    })
}

pub fn chats(e: &Engine, query: &str) -> Value {
    let now = now_secs();
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut list: Vec<_> = e
        .chats
        .values()
        .filter(|c| {
            let title = c.title().to_lowercase();
            words.iter().all(|w| {
                title.contains(w)
                    || c.conversation
                        .messages
                        .iter()
                        .any(|m| m.text.to_lowercase().contains(w))
            })
        })
        .collect();
    list.sort_by_key(|c| std::cmp::Reverse(c.updated));
    list.iter()
        .map(|c| {
            json!({
                "id": c.id,
                "title": c.title(),
                "when": mastery::ago(c.updated, now),
                "messages": c.conversation.messages.len(),
            })
        })
        .collect()
}

pub fn review(e: &Engine) -> Value {
    let Some(r) = &e.review else {
        return Value::Null;
    };
    let now = now_secs();
    if r.finished() {
        let left = e.checks.due_count(now);
        return json!({
            "finished": true,
            "right": r.right,
            "of": r.first,
            "note": review_finish_note(r.first, r.right, r.helped, r.relearnt),
            "grown": grown_words(&r.grown),
            "next": done_words(
                left,
                e.palace.due(now, None, usize::MAX).len(),
                e.checks.next_due(now),
                now,
            ),
            "hard": r.hard.iter().filter_map(|&i| e.checks.cards.get(i).map(|c| json!({
                "i": i, "concept": c.concept,
            }))).collect::<Vec<_>>(),
        });
    }
    let Some(i) = r.card() else {
        return Value::Null;
    };
    let card = &e.checks.cards[i];
    let mut v = json!({
        "finished": false,
        "card": i,
        "n": r.at.min(r.first.saturating_sub(1)) + 1,
        "of": r.first,
        "done": r.done(),
        "retry": r.retry(),
        "fresh": r.fresh,
        "concept": card.concept,
        "question": r.check.question(),
        "answered": r.answered(),
        "right": r.was_right(),
        "hinted": r.hinted,
        "hunch": r.hunch,
        "comesBack": r.answered() && r.comes_back(),
        "ask": if r.answered() { r.ask_about() } else { None },
        "lesson": card.chat.as_ref().filter(|c| e.chats.contains_key(*c)),
    });
    let more = match &r.check {
        Check::Choice(q) => json!({
            "kind": "choice",
            "options": choices(q),
            "answer": q.answer,
            "picked": r.picked,
            "dontKnow": r.dont_know,
        }),
        Check::Blank(b) => json!({
            "kind": "blank",
            // A quiz asked as a gap says only "Answer: ___" under its question.
            "gap": if b.prompt.contains(TYPED_GAP) { json!(["", ""]) } else { gap(b) },
            "question": b.prompt.replace(TYPED_GAP, "").trim(),
            "task": b.task,
            "before": b.before,
            "after": b.after,
            "hint": b.hint(),
            "answer": b.answers[0],
            "why": b.why,
            "typed": r.typed.clone().flatten(),
        }),
        Check::Order(o) => json!({
            "kind": "order",
            "steps": o.steps,
            "shown": o.shuffled(o.seed()),
            "why": o.why,
            "given": r.ordered,
        }),
        Check::Flash(f) => {
            // What each mark would do, tried on a copy.
            let waits: Vec<String> = [Outcome::Missed, Outcome::Helped, Outcome::Right]
                .into_iter()
                .map(|o| {
                    let mut deck = e.checks.clone();
                    deck.record(i, o, now);
                    wait_words(deck.cards[i].recall.due, now)
                })
                .collect();
            json!({
                "kind": "flash",
                "answer": f.back,
                "turned": r.turned,
                "waits": waits,
                "hint": f.hint(&e.palace, card.chat.as_deref()).map(|h| match h {
                    flash::Hint::Palace { house, image } => format!("In the {house} house: {image}"),
                    flash::Hint::Words(w) => w,
                }),
            })
        }
    };
    if let (Some(v), Value::Object(more)) = (v.as_object_mut(), more) {
        v.extend(more);
    }
    v
}

pub fn cards(e: &Engine) -> Value {
    let now = now_secs();
    let list: Vec<Value> = e
        .checks
        .flash_cards()
        .into_iter()
        .filter_map(|i| {
            let c = &e.checks.cards[i];
            let Check::Flash(f) = &c.check else {
                return None;
            };
            Some(json!({
                "i": i,
                "front": f.front,
                "back": f.back,
                "hint": f.hint,
                "pack": f.pack,
                "concept": c.concept,
                "mine": e.checks.is_mine(i),
                "hard": c.is_hard(),
                "due": stats::due_words(c.recall.due, now),
                "isDue": c.recall.is_due(now),
            }))
        })
        .collect();
    let packs: Vec<Value> = e
        .checks
        .packs()
        .into_iter()
        .map(|p| {
            json!({
                "name": p,
                "count": e.checks.in_pack(&p).len(),
                "due": e.checks.due_in_pack(&p, now, usize::MAX).len(),
            })
        })
        .collect();
    json!({ "cards": list, "packs": packs })
}

pub fn palace(e: &Engine) -> Value {
    let now = now_secs();
    let houses: Vec<Value> = e
        .palace
        .houses
        .iter()
        .map(|h| {
            json!({
                "topic": h.topic,
                "items": h.items.iter().map(|i| json!({
                    "title": i.title,
                    "image": i.image,
                    "object": i.object.describe(),
                    "content": i.content,
                    "due": i.recall.is_due(now),
                    "chat": i.chat.as_ref().filter(|c| e.chats.contains_key(*c)),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "houses": houses, "due": e.palace.due(now, None, usize::MAX) })
}

pub fn you(e: &Engine) -> Value {
    let now = now_secs();
    let mut times = rhythm::review_times(&e.concepts, &e.palace);
    times.extend(rhythm::card_times(&e.checks));
    let week = rhythm::week(&times, now);
    let deck = stats::deck(&e.checks, now);
    let counts = e.concepts.counts();
    let subjects: Vec<Value> = e
        .concepts
        .by_subject()
        .iter()
        .map(|g| {
            json!({
                "subject": g.subject,
                "known": g.known(),
                "concepts": g.concepts.iter().map(|c| json!({
                    "name": c.name,
                    "status": c.status().label(),
                    "words": c.status_words(now),
                    "summary": c.summary(),
                    "next": c.next_step(now),
                    "chat": c.chat.as_ref().filter(|c| e.chats.contains_key(*c)),
                    "history": c.history().iter().rev().take(8).map(|h| json!({
                        "when": mastery::ago(h.at, now), "what": h.what, "sign": h.sign,
                    })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let mut ways: Vec<_> = e
        .learner
        .approaches
        .iter()
        .filter(|(_, t)| t.tried > 0)
        .collect();
    ways.sort_by(|a, b| e.learner.score(*b.0).total_cmp(&e.learner.score(*a.0)));
    json!({
        "counts": Status::ALL.iter().map(|s| json!({
            "status": s.label(),
            "meaning": s.meaning(),
            "count": counts.get(s).copied().unwrap_or(0),
        })).collect::<Vec<_>>(),
        "subjects": subjects,
        "week": week,
        "weekWords": rhythm::summary(&week),
        "remembered": deck.remembered_percent(),
        "forecast": deck.forecast,
        "deckNote": deck.note(),
        "calibration": e.concepts.calibration().note(),
        "ways": ways.iter().take(5).map(|(a, t)| json!({
            "label": a.label(), "tried": t.tried, "landed": t.landed,
        })).collect::<Vec<_>>(),
        "spent": e.spent_this_month(),
        "cap": e.spending.monthly_cap,
        "pricesChecked": mnemo_llm::anthropic::PRICES_CHECKED,
    })
}

pub fn map(e: &Engine, subject: Option<&str>) -> Value {
    let m = idea_map::build(&e.concepts, subject);
    json!({
        "nodes": m.nodes.iter().map(|n| json!({
            "name": n.name,
            "status": n.status.map(|s| s.label()),
            "layer": n.layer,
            "row": n.row,
            "message": match e.concepts.get(&n.name) {
                Some(c) => mastery::refresher_message_for(&e.concepts, c, match c.status() {
                    Status::Shaky => mastery::Revisit::Shaky,
                    Status::Learning => mastery::Revisit::Unfinished,
                    Status::Landed => mastery::Revisit::Unproven,
                    _ => mastery::Revisit::Fading,
                }),
                None => format!("Teach me “{}”.", n.name),
            },
        })).collect::<Vec<_>>(),
        "edges": m.edges,
        "layers": m.layers(),
        "tallest": m.tallest(),
        "subjects": e.concepts.subjects(),
    })
}

/// How an order reads once given: how many steps are in their place.
pub fn in_place(order: &[usize]) -> usize {
    Order::in_place(order)
}
