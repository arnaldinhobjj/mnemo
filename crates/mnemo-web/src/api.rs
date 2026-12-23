//! What the page can ask of the [`Engine`]: a name and its arguments as JSON, answered as
//! JSON. The names are listed once more in `web/src/engine.ts`.

use mnemo_core::blank::Blank;
use mnemo_core::diagnosis::{self, Pick};
use mnemo_core::intent::{self, Intent};
use mnemo_core::palace::Grade;
use mnemo_core::quiz::Sure;
use mnemo_core::sentences::Sentences;
use mnemo_core::{feedback, pronounce, steps};
use mnemo_lesson::reply::{self, Block};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::engine::{Answer, CardDraft, Engine, Manner, Settings};
use crate::view;

fn args<T: DeserializeOwned>(a: Value) -> Result<T, String> {
    serde_json::from_value(a).map_err(|e| format!("Wrong arguments: {e}"))
}

fn sure(s: Option<bool>) -> Option<Sure> {
    s.map(|s| if s { Sure::Sure } else { Sure::Guessing })
}

fn grade(g: &str) -> Result<Grade, String> {
    Ok(match g {
        "missed" => Grade::Missed,
        "half" => Grade::Half,
        "remembered" => Grade::Remembered,
        _ => return Err(format!("No grade is called {g}")),
    })
}

/// The block `b` of message `m` in the open chat.
pub fn block(e: &Engine, m: usize, b: usize) -> Option<Block> {
    let text = &e.conversation.messages.get(m)?.text;
    reply::blocks(text).into_iter().nth(b)
}

/// The sentences a text is said as.
fn sentences(text: &str) -> Vec<String> {
    let mut s = Sentences::new();
    let mut lines = s.push(text);
    lines.extend(s.finish());
    lines
}

/// How a check in the chat is answered: the message to send for it.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Reply {
    Quiz {
        m: usize,
        b: usize,
        /// `None`: "I don't know yet".
        pick: Option<usize>,
        sure: Option<bool>,
        #[serde(default)]
        ruled: usize,
    },
    Blank {
        typed: Option<String>,
        #[serde(default)]
        hinted: bool,
    },
    Order {
        m: usize,
        b: usize,
        order: Vec<usize>,
        #[serde(default)]
        hinted: bool,
    },
    /// One pick for each question (`null`: "I don't know yet"), or none to skip them.
    Diagnose {
        m: usize,
        b: usize,
        picks: Vec<Option<usize>>,
    },
    TeachBack {
        concept: String,
        text: String,
    },
    Steps {
        concept: String,
        text: String,
    },
    Attempt {
        text: String,
    },
}

fn message_for(e: &Engine, r: Reply) -> Result<String, String> {
    let gone = || "That check isn't there any more.".to_string();
    Ok(match r {
        Reply::Quiz {
            m,
            b,
            pick,
            sure: s,
            ruled,
        } => match (block(e, m, b), pick) {
            (Some(Block::Quiz(q)), Some(k)) if k < q.options.len() => {
                q.answer_message_full(k, sure(s), ruled)
            }
            (Some(Block::Quiz(_)), None) => mnemo_core::quiz::DONT_KNOW.to_string(),
            _ => return Err(gone()),
        },
        Reply::Blank { typed, hinted } => match typed {
            Some(t) => Blank::answer_message(&t, hinted),
            None => mnemo_core::blank::DONT_KNOW.to_string(),
        },
        Reply::Order {
            m,
            b,
            order,
            hinted,
        } => match block(e, m, b) {
            Some(Block::Order(o))
                if order.len() == o.steps.len() && order.iter().all(|k| *k < o.steps.len()) =>
            {
                o.answer_message(&order, hinted)
            }
            _ => return Err(gone()),
        },
        Reply::Diagnose { m, b, picks } => match block(e, m, b) {
            Some(Block::Diagnose(_)) if picks.is_empty() => diagnosis::SKIP.to_string(),
            Some(Block::Diagnose(d))
                if picks.len() == d.questions.len()
                    && picks
                        .iter()
                        .zip(&d.questions)
                        .all(|(p, q)| p.is_none_or(|p| p < q.options.len())) =>
            {
                let picks: Vec<Pick> = picks
                    .into_iter()
                    .map(|p| p.map_or(Pick::DontKnow, Pick::Option))
                    .collect();
                d.answer_message(&picks)
            }
            _ => return Err(gone()),
        },
        Reply::TeachBack { concept, text } => feedback::message(&concept, &text),
        Reply::Steps { concept, text } => steps::message(&concept, &text),
        Reply::Attempt { text } => reply::attempt_message(&text),
    })
}

/// Runs one call. An error is a sentence fit to show.
pub fn call(e: &mut Engine, name: &str, a: Value) -> Result<Value, String> {
    let index = |key: &str| {
        a[key]
            .as_u64()
            .map(|n| n as usize)
            .ok_or_else(|| format!("{name} needs {key}"))
    };
    let text = |key: &str| a[key].as_str().unwrap_or_default().to_string();
    Ok(match name {
        // What is kept
        "changes" => e.take_changes(),
        "news" => json!(e.take_news()),
        "settings" => json!(e.settings),
        "setSettings" => {
            e.set(args::<Settings>(a)?);
            Value::Null
        }
        "setCap" => {
            e.set_cap(a["dollars"].as_f64());
            Value::Null
        }
        // Lessons
        "chat" => view::chat(e),
        "message" => view::message(e, index("i")?),
        "chats" => view::chats(e, &text("query")),
        "newChat" => {
            e.new_chat();
            Value::Null
        }
        "openChat" => json!(e.open_chat(&text("id"))),
        "renameChat" => {
            e.rename_chat(&text("id"), &text("title"));
            Value::Null
        }
        "deleteChat" => {
            e.delete_chat(&text("id"));
            Value::Null
        }
        "ask" => e.ask(
            &text("text"),
            args::<Manner>(a["manner"].clone()).unwrap_or_default(),
        )?,
        "askAgain" => e.ask_again(
            index("i")?,
            &text("text"),
            args::<Manner>(a["manner"].clone()).unwrap_or_default(),
        )?,
        "answer" => json!(message_for(e, args(a)?)?),
        "ruleOut" => match block(e, index("m")?, index("b")?) {
            Some(Block::Quiz(q)) => {
                let ruled: Vec<usize> = args(a["ruled"].clone())?;
                json!(q.rule_out(&ruled, mnemo_core::chat_store::now_secs()))
            }
            _ => Value::Null,
        },
        "end" => e.end(),
        "refused" => e.refused(
            a["status"].as_u64().unwrap_or(500) as u16,
            &text("body"),
            a["retryAfter"].as_u64(),
        ),
        "unreachable" => e.unreachable(),
        "stop" => {
            e.stop();
            Value::Null
        }
        "plot" => {
            let values: Vec<f64> = args(a["values"].clone())?;
            view::plot(&text("source"), &values)
        }
        "saySaid" => {
            let phrase = text("phrase");
            let t = pronounce::compare(&phrase, &text("heard"));
            json!({
                "summary": t.summary(),
                "perfect": t.perfect(),
                "words": t.words.iter().map(|w| json!({
                    "word": w.word,
                    "mark": format!("{:?}", w.mark).to_lowercase(),
                    "heard": w.heard,
                })).collect::<Vec<_>>(),
                "help": t.help_request(&phrase),
            })
        }
        // Talking
        // A reply's sentences, and how many of them come before its picture `b`.
        "lines" => {
            let text = e
                .conversation
                .messages
                .get(index("i")?)
                .map_or("", |m| &m.text);
            let known = a["b"].as_u64().map_or(0, |b| {
                let before: Vec<String> = reply::blocks(text)
                    .into_iter()
                    .take(b as usize)
                    .filter_map(|b| match b {
                        Block::Markdown(t) => Some(t),
                        _ => None,
                    })
                    .collect();
                sentences(&before.join("\n\n")).len()
            });
            json!({ "lines": sentences(text), "known": known })
        }
        "intent" => {
            let said = text("said");
            json!({
                "intent": match intent::intent(&said, a["speaking"].as_bool().unwrap_or(false)) {
                    Intent::Listening => "listening",
                    Intent::Pause => "pause",
                    Intent::Resume => "resume",
                    Intent::Repeat => "repeat",
                    Intent::Slower => "slower",
                    Intent::Faster => "faster",
                    Intent::Say => "say",
                },
                "midThought": intent::ends_mid_thought(&said),
            })
        }
        // Reviews
        "review" => view::review(e),
        "reviewStart" => json!(e.review_start(a["pack"].as_str())),
        "reviewPick" => {
            e.review_answer(Answer::Pick {
                k: index("k")?,
                sure: a["sure"].as_bool(),
            });
            view::review(e)
        }
        "reviewType" => {
            e.review_answer(Answer::Typed(text("typed")));
            view::review(e)
        }
        "reviewOrder" => {
            e.review_answer(Answer::Ordered(args(a["order"].clone())?));
            view::review(e)
        }
        "reviewGrade" => {
            e.review_answer(Answer::Grade(grade(&text("grade"))?));
            view::review(e)
        }
        "reviewDontKnow" => {
            e.review_answer(Answer::DontKnow);
            view::review(e)
        }
        "reviewHint" => {
            e.review_hint();
            view::review(e)
        }
        "reviewTurn" => {
            e.review_turn();
            view::review(e)
        }
        "reviewNext" => {
            e.review_next();
            view::review(e)
        }
        "reviewEnd" => {
            e.review = None;
            Value::Null
        }
        "report" => {
            e.report(index("i")?);
            view::review(e)
        }
        "rescue" => json!(e.rescue(index("i")?)),
        // Cards
        "cards" => view::cards(e),
        "cardSave" => {
            let i = a["i"].as_u64().map(|i| i as usize);
            e.card_save(i, &args::<CardDraft>(a)?)?;
            Value::Null
        }
        "cardDelete" => {
            e.card_delete(index("i")?);
            Value::Null
        }
        // The rest
        "home" => view::home(e),
        "you" => view::you(e),
        "map" => view::map(e, a["subject"].as_str()),
        "palace" => view::palace(e),
        "palaceGrade" => {
            e.palace_grade(index("house")?, index("item")?, grade(&text("grade"))?);
            Value::Null
        }
        "palaceRemove" => {
            e.palace_remove(index("house")?, index("item")?);
            Value::Null
        }
        _ => return Err(format!("Nothing is called {name}")),
    })
}
