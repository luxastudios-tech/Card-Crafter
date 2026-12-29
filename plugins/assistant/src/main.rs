//! Homebrew's offline creator assistant: the program inside the plugin.
//!
//! Homebrew talks to it over standard input and output, one JSON object per
//! line (`docs/plugins.md`). It opens no port, reads no project files and
//! uses no internet. It ends when its input closes.

mod build;
mod cut;
mod game;
mod model;
mod reading;

use game::Game;
use model::Model;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The model leaves memory after this long without work.
const IDLE: Duration = Duration::from_secs(5 * 60);

#[derive(Deserialize)]
struct Message {
    id: Option<u64>,
    #[serde(default)]
    method: String,
    #[serde(default)]
    params: Value,
    cancel: Option<u64>,
}

type Cancelled = Arc<Mutex<HashSet<u64>>>;

fn say(v: &Value) {
    let mut out = std::io::stdout().lock();
    // Nobody left to tell: the input closes too, and the program ends.
    let _ = writeln!(out, "{v}").and_then(|()| out.flush());
}

fn main() {
    let cancelled: Cancelled = Arc::default();
    let (tx, rx) = channel::<Message>();
    let work = {
        let cancelled = cancelled.clone();
        std::thread::spawn(move || worker(&rx, &cancelled))
    };
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        match serde_json::from_str::<Message>(&line) {
            Ok(Message {
                cancel: Some(id), ..
            }) => {
                cancelled.lock().unwrap().insert(id);
            }
            Ok(m) if m.id.is_some() => {
                if tx.send(m).is_err() {
                    break;
                }
            }
            _ => eprintln!("not a message: {line:.200}"),
        }
    }
    // Homebrew closed. Short answers still go out; a reading has no one to go
    // to any more.
    drop(tx);
    for _ in 0..20 {
        if work.is_finished() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    std::process::exit(0);
}

/// The model's calculations are built for these instructions; without them
/// the program would just disappear.
fn fits_this_computer() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

fn worker(rx: &Receiver<Message>, cancelled: &Cancelled) {
    let mut path: Option<PathBuf> = None;
    let mut waiting: Option<Message> = None;
    loop {
        let Some(m) = waiting.take().or_else(|| rx.recv().ok()) else {
            return;
        };
        let id = m.id.unwrap_or_default();
        match m.method.as_str() {
            "hello" => {
                path = m.params["downloads"]["model"].as_str().map(PathBuf::from);
                say(
                    &json!({"id": id, "result": {"name": "assistant", "version": env!("CARGO_PKG_VERSION")}}),
                );
            }
            "text.toAbilities" => {
                let Some(p) = &path else {
                    say(
                        &json!({"id": id, "error": "The assistant's language model is not downloaded yet. Get it in Settings, under Plugins."}),
                    );
                    continue;
                };
                if !fits_this_computer() {
                    say(
                        &json!({"id": id, "error": "The assistant needs a newer processor than this computer has (one with AVX2, made since about 2013)."}),
                    );
                    continue;
                }
                say(&json!({"id": id, "progress": {"stage": "loading"}}));
                match Model::load(p) {
                    // Works through requests until there are none for a while.
                    Ok(model) => waiting = serve(&model, m, rx, cancelled),
                    Err(e) => say(&json!({"id": id, "error": e})),
                }
            }
            other => {
                say(&json!({"id": id, "error": format!("the assistant can't do \"{other}\"")}))
            }
        }
    }
}

/// Answer requests with a loaded model. Returns a message it could not
/// handle, or `None` after a quiet time.
fn serve(
    model: &Model,
    first: Message,
    rx: &Receiver<Message>,
    cancelled: &Cancelled,
) -> Option<Message> {
    let mut session = match model.session() {
        Ok(s) => s,
        Err(e) => {
            say(&json!({"id": first.id, "error": e}));
            return None;
        }
    };
    let mut next = first;
    loop {
        if next.method != "text.toAbilities" {
            return Some(next);
        }
        let id = next.id.unwrap_or_default();
        let gone = || cancelled.lock().unwrap().remove(&id);
        let mut told = Instant::now();
        let mut go = || {
            if told.elapsed() > Duration::from_millis(500) {
                told = Instant::now();
                say(&json!({"id": id, "progress": {"stage": "reading"}}));
            }
            !gone()
        };
        match text_to_abilities(&mut session, next.params, &mut go) {
            Ok(v) => say(&json!({"id": id, "result": v})),
            Err(e) => say(&json!({"id": id, "error": e})),
        }
        next = match rx.recv_timeout(IDLE) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
        };
    }
}

const MAX_SENTENCES: usize = 12;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ask {
    text: String,
    #[serde(default)]
    card_name: String,
    /// The name of the card's type.
    #[serde(default)]
    card_type: String,
    game: Game,
}

fn text_to_abilities(
    session: &mut model::Session<'_>,
    params: Value,
    go: &mut dyn FnMut() -> bool,
) -> Result<Value, String> {
    let ask: Ask = serde_json::from_value(params)
        .map_err(|e| format!("the assistant did not understand Homebrew: {e}"))?;
    let sentences = reading::sentences(&reading::plain(&ask.text));
    if sentences.is_empty() {
        return Ok(json!({"parts": []}));
    }
    if sentences.len() > MAX_SENTENCES {
        return Err(format!(
            "this text has more than {MAX_SENTENCES} sentences; try it in pieces"
        ));
    }
    // The model reads "this card"; the creator sees their own words.
    let asked: Vec<String> = sentences
        .iter()
        .map(|s| reading::named_this(s, &ask.card_name))
        .collect();
    let (clauses, lines) = cut::cut(&asked, &ask.game);
    if lines.is_empty() {
        // Nothing is left that has to be read.
        return Ok(json!({"parts": build::outcomes(&[], &clauses, &lines, &sentences, &ask.game)}));
    }
    let schema = reading::schema(&ask.game, &ask.card_type, &lines).to_string();
    let grammar = llama_cpp_2::json_schema_to_grammar(&schema).map_err(|e| e.to_string())?;
    let answer = session.answer(
        &reading::instructions(&ask.game),
        &reading::question(&ask.card_type, &lines),
        &grammar,
        go,
    )?;
    if std::env::var_os("ASSISTANT_SHOW").is_some() {
        eprintln!("{answer}");
    }
    let r: reading::Reading = serde_json::from_str(&answer)
        .map_err(|e| format!("the assistant's answer made no sense: {e}"))?;
    Ok(json!({"parts": build::outcomes(&r.parts, &clauses, &lines, &sentences, &ask.game)}))
}
