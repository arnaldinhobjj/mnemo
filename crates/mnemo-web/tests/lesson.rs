//! A lesson from question to review, as the page drives it.

use std::collections::BTreeMap;

use mnemo_web::api::call;
use mnemo_web::engine::Engine;
use serde_json::{json, Value};

const LESSON: &str = r#"A valve is a one-way door.

```scene
title: One way
pump: heart at 160 100 red
```

```quiz
{"question": "Which side has the thicker wall?", "options": [{"text": "Right", "why": "It only pumps to the lungs"}, {"text": "Left", "why": "It pumps to the whole body"}], "answer": 1}
```

```cards
{"concept": "Heart valves", "cards": [{"front": "What does a valve do?", "back": "Lets blood through one way only."}]}
```

```palace
{"topic": "Biology", "items": [{"title": "Valve", "image": "A door in a stove", "base": "stove", "content": "One way."}]}
```

```teaching
{"concept": "Heart valves", "approach": "analogy", "learner": "new", "subject": "Biology"}
```"#;

fn stream(text: &str) -> String {
    let e = |v: Value| format!("data: {v}\n\n");
    let mut out = e(json!({"type": "message_start", "message": {
        "model": "claude-opus-5-6", "usage": {"input_tokens": 1000, "output_tokens": 1}}}));
    for piece in text.as_bytes().chunks(50) {
        let text = String::from_utf8_lossy(piece);
        out += &e(json!({"type": "content_block_delta",
            "delta": {"type": "text_delta", "text": text}}));
    }
    out += &e(
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"},
        "usage": {"output_tokens": 1000}}),
    );
    out + &e(json!({"type": "message_stop"}))
}

fn go(e: &mut Engine, name: &str, a: Value) -> Value {
    call(e, name, a).unwrap_or_else(|m| panic!("{name}: {m}"))
}

fn reply(e: &mut Engine, text: &str) -> Value {
    e.feed(stream(text).as_bytes());
    go(e, "end", Value::Null)
}

fn saved(e: &mut Engine, store: &mut BTreeMap<String, String>) {
    for (name, text) in go(e, "changes", Value::Null).as_object().unwrap() {
        match text.as_str() {
            Some(t) => store.insert(name.clone(), t.to_string()),
            None => store.remove(name),
        };
    }
}

#[test]
fn a_lesson_is_asked_answered_kept_and_reopened() {
    let (mut e, mut store) = (Engine::default(), BTreeMap::new());
    let sent = go(&mut e, "ask", json!({"text": "How does a valve work?"}));
    assert_eq!(sent["path"], "/v1/messages");
    assert!(
        sent["headers"]["x-api-key"].is_null(),
        "the page adds the key"
    );
    let body: Value = serde_json::from_str(sent["body"].as_str().unwrap()).unwrap();
    assert_eq!(body["messages"][0]["content"], "How does a valve work?");
    assert!(body["system"][1]["text"]
        .as_str()
        .unwrap()
        .contains("web browser"));

    let end = reply(&mut e, LESSON);
    assert_eq!(end["done"], true);
    let news = go(&mut e, "news", Value::Null).to_string();
    assert!(
        news.contains("Made 1 memory card") && news.contains("Biology house"),
        "{news}"
    );
    let m = go(&mut e, "message", json!({"i": 1}));
    let types: Vec<&str> = m["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["type"].as_str().unwrap())
        .collect();
    for t in ["text", "quiz", "cards", "palace"] {
        assert!(types.contains(&t), "{t} in {types:?}");
    }
    assert!(go(&mut e, "you", Value::Null)["spent"].as_f64().unwrap() > 0.0);

    // A wrong answer goes to Claude with the misconception, and into the review deck.
    let b = types.iter().position(|t| *t == "quiz").unwrap();
    let said = go(
        &mut e,
        "answer",
        json!({"kind": "quiz", "m": 1, "b": b, "pick": 0, "sure": true}),
    );
    let sent = go(&mut e, "ask", json!({"text": said}));
    assert!(sent["body"].as_str().unwrap().contains("not right"));
    assert_eq!(
        go(&mut e, "message", json!({"i": 1}))["blocks"][b]["picked"],
        0
    );
    reply(&mut e, "Not quite: the left side pumps further.");
    assert_eq!(e.checks.cards.len(), 2);

    // Everything comes back from what the page saved.
    saved(&mut e, &mut store);
    let (mut again, bad) = Engine::open(&store);
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(again.checks, e.checks);
    assert_eq!(again.palace, e.palace);
    let id = go(&mut again, "chats", json!({}))[0]["id"].clone();
    assert_eq!(go(&mut again, "openChat", json!({"id": id})), true);
    assert_eq!(go(&mut again, "chat", Value::Null)["count"], 4);
    go(&mut again, "deleteChat", json!({"id": id}));
    saved(&mut again, &mut store);
    assert!(!store.keys().any(|k| k.starts_with("chat/")));
}

#[test]
fn a_busy_claude_is_asked_again_and_a_bad_key_is_not() {
    let mut e = Engine::default();
    go(&mut e, "ask", json!({"text": "Why?"}));
    for wait in [2000, 4000, 8000] {
        let r = go(&mut e, "refused", json!({"status": 529, "body": ""}));
        assert_eq!(r["retry"], wait);
    }
    let r = go(&mut e, "refused", json!({"status": 529, "body": ""}));
    assert!(r["failed"].as_str().unwrap().contains("overloaded"));
    go(&mut e, "askAgain", json!({"i": 0, "text": "Why?"}));
    let r = go(&mut e, "refused", json!({"status": 401, "body": ""}));
    assert!(r["retry"].is_null());
    assert_eq!(go(&mut e, "message", json!({"i": 1}))["failed"], true);
}

#[test]
fn a_memory_card_says_when_it_comes_back_and_moves_on() {
    let mut e = Engine::default();
    go(
        &mut e,
        "cardSave",
        json!({"front": "Capital of France?", "back": "Paris", "pack": "Places"}),
    );
    assert!(call(
        &mut e,
        "cardSave",
        json!({"front": "Capital of France?", "back": "x"})
    )
    .is_err());
    assert!(call(&mut e, "cardSave", json!({"front": "", "back": "x"})).is_err());
    assert_eq!(go(&mut e, "home", Value::Null)["due"], 1);
    assert_eq!(go(&mut e, "reviewStart", json!({})), true);
    let v = go(&mut e, "reviewTurn", Value::Null);
    assert_eq!(v["kind"], "flash");
    assert_eq!(v["waits"][0], "Again today");
    assert_ne!(v["waits"][2], v["waits"][0]);
    go(&mut e, "reviewGrade", json!({"grade": "remembered"}));
    let v = go(&mut e, "reviewNext", Value::Null);
    assert_eq!(
        (v["finished"].clone(), v["right"].clone()),
        (json!(true), json!(1))
    );
    assert_eq!(go(&mut e, "home", Value::Null)["due"], 0);
}

#[test]
fn the_monthly_limit_stops_the_next_question() {
    let mut e = Engine::default();
    go(&mut e, "ask", json!({"text": "Why?"}));
    reply(&mut e, "Because.");
    go(&mut e, "setCap", json!({"dollars": 0.001}));
    let why = call(&mut e, "ask", json!({"text": "And?"})).unwrap_err();
    assert!(why.contains("limit"), "{why}");
}
