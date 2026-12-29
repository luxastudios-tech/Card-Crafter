//! Homebrew's purchases addon: the program inside the plugin.
//!
//! Homebrew talks to it over standard input and output, one JSON object per
//! line (`docs/plugins.md`). It asks receipt services (`service/worker.js`)
//! for receipts, and helps a creator run one of their own. It keeps nothing:
//! keys, receipts and goods are Homebrew's business. It ends when its input
//! closes.

mod cloudflare;
mod service;
mod web;

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

#[derive(Deserialize)]
struct Message {
    id: Option<u64>,
    #[serde(default)]
    method: String,
    #[serde(default)]
    params: Value,
}

fn say(v: &Value) {
    let mut out = std::io::stdout().lock();
    // Nobody left to tell: the input closes too, and the program ends.
    let _ = writeln!(out, "{v}").and_then(|()| out.flush());
}

fn main() {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        // Its text may hold a key, so a bad line is not repeated.
        let Ok(m) = serde_json::from_str::<Message>(&line) else {
            eprintln!("not a message");
            continue;
        };
        // A cancelled question is simply answered to nobody.
        let Some(id) = m.id else { continue };
        let hello = m.method == "hello";
        let work = move || {
            let mut tell = |stage: &str| say(&json!({"id": id, "progress": {"stage": stage}}));
            match answer(&m.method, m.params, &mut tell) {
                Ok(v) => say(&json!({"id": id, "result": v})),
                Err(e) => say(&json!({"id": id, "error": e})),
            }
        };
        if hello {
            work();
        } else {
            // Each on its own, so a slow service holds nothing else up.
            std::thread::spawn(work);
        }
    }
}

fn read<T: DeserializeOwned>(params: Value) -> Result<T, String> {
    serde_json::from_value(params)
        .map_err(|_| "the purchases addon did not understand Homebrew; update both".into())
}

fn answer(method: &str, params: Value, tell: &mut dyn FnMut(&str)) -> Result<Value, String> {
    match method {
        "hello" => Ok(json!({"name": "purchases", "version": env!("CARGO_PKG_VERSION")})),
        "store.redeem" => service::redeem(&read(params)?),
        "store.status" => service::status(&read(params)?),
        "store.keys" => service::new_keys(),
        "store.check" => service::check(&read(params)?),
        "store.manage" => service::manage(&read(params)?),
        "store.setup" => cloudflare::setup(&read(params)?, tell),
        other => Err(format!("the purchases addon can't do \"{other}\"")),
    }
}
