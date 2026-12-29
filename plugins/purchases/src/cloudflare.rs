//! Putting a creator's receipt service on their own Cloudflare account.
//!
//! Every step can be done again: what is already there is used or replaced,
//! and the sales in the database stay.

use crate::service::{self, Own};
use crate::web::{self, Ask, Trouble};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::Duration;

const API: &str = "https://api.cloudflare.com/client/v4";
const SCRIPT: &str = include_str!("../service/worker.js");
/// The runtime the service is tested with (`service/worker.test.js`).
const COMPATIBILITY: &str = "2026-08-01";
/// "This account has no workers.dev name yet".
const NO_SUBDOMAIN: u64 = 10007;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    /// A Cloudflare API token. Used now, and kept nowhere.
    token: String,
    /// Which account, when the token can use several.
    #[serde(default)]
    account: String,
    key: String,
    secret: String,
    admin: String,
}

struct Api<'a> {
    base: String,
    token: &'a str,
}

struct No {
    code: u64,
    why: String,
}

impl From<No> for String {
    fn from(n: No) -> Self {
        n.why
    }
}

impl Api<'_> {
    fn ask(&self, method: &str, path: &str, body: Option<(&str, &[u8])>) -> Result<Value, No> {
        let url = format!("{}{path}", self.base);
        let no = |code, why: String| No { code, why };
        let (status, v) = web::ask(&Ask {
            method,
            url: &url,
            bearer: Some(self.token),
            body,
        })
        .map_err(|t| match t {
            Trouble::Away(e) => no(
                0,
                format!("Cloudflare can't be reached. Are you online? ({e})"),
            ),
            Trouble::Strange(c) => no(
                0,
                format!("Cloudflare has a problem (code {c}). Try again later."),
            ),
        })?;
        if v["success"] == true {
            return Ok(v["result"].clone());
        }
        let code = v["errors"][0]["code"].as_u64().unwrap_or_default();
        let said = v["errors"][0]["message"].as_str().unwrap_or("no reason");
        Err(no(
            code,
            match status {
                400 | 401 if path.starts_with("/accounts?") => {
                    "Cloudflare does not accept this token. Copy it again, or make a new one."
                        .into()
                }
                401 | 403 => format!("the token is not allowed to do this. Make a new one with the link above, without changing its permissions. (Cloudflare: {said})"),
                _ => format!("Cloudflare said: {said} (code {code})"),
            },
        ))
    }

    fn get(&self, path: &str) -> Result<Value, No> {
        self.ask("GET", path, None)
    }

    fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, No> {
        let body = body.to_string();
        self.ask(method, path, Some(("application/json", body.as_bytes())))
    }
}

/// `{address}`, or `{accounts: [{id, name}]}` when one has to be chosen.
pub fn setup(s: &Setup, tell: &mut dyn FnMut(&str)) -> Result<Value, String> {
    let base = std::env::var("CARDFORGE_CLOUDFLARE_API")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .unwrap_or_else(|| API.into());
    let token = s.token.trim();
    if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("this is not a Cloudflare token. Copy it again.".into());
    }
    let api = Api { base, token };
    tell("account");
    let account = match choose(&api, &s.account)? {
        Ok(a) => a,
        Err(all) => return Ok(json!({ "accounts": all })),
    };
    // One service for each store key, so games do not replace each other's.
    let name = format!(
        "homebrew-store-{}",
        &hex::encode(Sha256::digest(&s.key))[..8]
    );
    tell("database");
    let database = database(&api, &account, &name)?;
    tell("service");
    upload(&api, &account, &name, &database, s)?;
    tell("address");
    let sub = subdomain(&api, &account)?;
    api.send(
        "POST",
        &format!("/accounts/{account}/workers/scripts/{name}/subdomain"),
        &json!({"enabled": true, "previews_enabled": false}),
    )?;
    let address = std::env::var("CARDFORGE_CLOUDFLARE_STORE")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .unwrap_or_else(|| format!("https://{name}.{sub}.workers.dev/"));
    tell("check");
    let own = Own {
        address: address.clone(),
        admin: s.admin.clone(),
        key: s.key.clone(),
    };
    // A new address takes a moment to be known everywhere.
    let mut tries = 0;
    let answers = loop {
        match service::check(&own) {
            Ok(_) => break true,
            Err(_) if tries < 12 => {
                tries += 1;
                std::thread::sleep(Duration::from_secs(5));
            }
            Err(e) => {
                eprintln!("the new service does not answer yet: {e}");
                break false;
            }
        }
    };
    Ok(json!({"address": address, "answers": answers}))
}

/// The account to use, or those to choose from.
fn choose(api: &Api, wanted: &str) -> Result<Result<String, Vec<Value>>, String> {
    let list = api.get("/accounts?per_page=50")?;
    let all: Vec<Value> = (list.as_array().into_iter().flatten())
        .map(|a| json!({"id": a["id"], "name": a["name"]}))
        .collect();
    let id = |a: &Value| a["id"].as_str().unwrap_or_default().to_string();
    // It becomes part of addresses.
    let plain = |i: &String| !i.is_empty() && i.chars().all(|c| c.is_ascii_alphanumeric());
    if let Some(a) = all.iter().map(id).find(|i| i == wanted).filter(plain) {
        return Ok(Ok(a));
    }
    match &all[..] {
        [] => Err("the token can't see any Cloudflare account. Make a new one with the link above, without changing its permissions.".into()),
        [one] => Some(id(one)).filter(plain).map(Ok).ok_or("Cloudflare's answer can't be read".into()),
        _ => Ok(Err(all)),
    }
}

fn database(api: &Api, account: &str, name: &str) -> Result<String, String> {
    let at = format!("/accounts/{account}/d1/database");
    let found = api.get(&format!("{at}?name={name}"))?;
    let known = (found.as_array().into_iter().flatten())
        .find(|d| d["name"] == name)
        .cloned();
    let d = match known {
        Some(d) => d,
        None => api.send("POST", &at, &json!({ "name": name }))?,
    };
    (d["uuid"].as_str().map(str::to_string)).ok_or("Cloudflare made no database".into())
}

fn upload(api: &Api, account: &str, name: &str, database: &str, s: &Setup) -> Result<(), String> {
    let about = json!({
        "main_module": "worker.js",
        "compatibility_date": COMPATIBILITY,
        "bindings": [
            {"type": "d1", "name": "DB", "database_id": database},
            {"type": "secret_text", "name": "STORE_KEY", "text": s.secret},
            {"type": "secret_text", "name": "ADMIN_SECRET", "text": s.admin},
        ],
    });
    let edge = "----homebrew-store-4f1c5cd29a51";
    let body = format!(
        "--{edge}\r\nContent-Disposition: form-data; name=\"metadata\"; filename=\"metadata.json\"\r\nContent-Type: application/json\r\n\r\n{about}\r\n\
         --{edge}\r\nContent-Disposition: form-data; name=\"worker.js\"; filename=\"worker.js\"\r\nContent-Type: application/javascript+module\r\n\r\n{SCRIPT}\r\n--{edge}--\r\n"
    );
    api.ask(
        "PUT",
        &format!("/accounts/{account}/workers/scripts/{name}"),
        Some((
            &format!("multipart/form-data; boundary={edge}"),
            body.as_bytes(),
        )),
    )?;
    Ok(())
}

/// The account's own name under workers.dev, made if there is none.
fn subdomain(api: &Api, account: &str) -> Result<String, String> {
    let at = format!("/accounts/{account}/workers/subdomain");
    let have = match api.get(&at) {
        Ok(v) => v["subdomain"].as_str().unwrap_or_default().to_string(),
        Err(n) if n.code == NO_SUBDOMAIN => String::new(),
        Err(n) => return Err(n.why),
    };
    let sub = if have.is_empty() {
        // The same name each time, should this be tried again.
        let new = format!("games-{}", &hex::encode(Sha256::digest(account))[..10]);
        api.send("PUT", &at, &json!({ "subdomain": new }))?;
        new
    } else {
        have
    };
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if !sub.chars().all(plain) {
        return Err("Cloudflare's answer can't be read".into());
    }
    Ok(sub)
}
