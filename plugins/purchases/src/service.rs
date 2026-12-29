//! Talking to a receipt service (`service/worker.js`).

use crate::web::{self, Ask, Trouble};
use base64::Engine;
use ed25519_dalek::{Signature, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// What the addon and the service agree on.
pub const VERSION: u64 = 1;
/// An Ed25519 private key in PKCS #8 is this, then the 32 bytes.
const PKCS8: [u8; 16] = [
    0x30, 0x2e, 2, 1, 0, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 4, 0x22, 4, 0x20,
];

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

fn random() -> Result<[u8; 32], String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| format!("this computer has no random numbers: {e}"))?;
    Ok(b)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Redeem {
    address: String,
    game: String,
    device: String,
    code: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    address: String,
    game: String,
    device: String,
    orders: Vec<String>,
}

/// The creator's own service.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Own {
    pub address: String,
    pub admin: String,
    pub key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manage {
    address: String,
    admin: String,
    /// `codes`, `list`, `cancel` or `free`.
    r#do: String,
    #[serde(default)]
    with: Value,
}

/// `address` ends with a slash.
fn post(address: &str, path: &str, admin: Option<&str>, body: &Value) -> Result<Value, Refused> {
    let slash = if address.ends_with('/') { "" } else { "/" };
    let url = format!("{address}{slash}v1/{path}");
    let body = body.to_string();
    let (code, v) = web::ask(&Ask {
        method: "POST",
        url: &url,
        bearer: admin,
        body: Some(("application/json", body.as_bytes())),
    })
    .map_err(Refused::Trouble)?;
    if code == 200 {
        return Ok(v);
    }
    Err(match v["error"].as_str() {
        Some(e) => Refused::Because(e.to_string()),
        None => Refused::Trouble(Trouble::Strange(code)),
    })
}

enum Refused {
    /// The service's own word for it.
    Because(String),
    Trouble(Trouble),
}

fn for_player(r: Refused) -> String {
    match r {
        Refused::Because(e) => match e.as_str() {
            "unknown" => "the store does not know this code. Check it for typing mistakes.".into(),
            "otherGame" => "this code is for another game.".into(),
            "cancelled" => "this code was cancelled by its seller.".into(),
            "used" => "this code has been used on as many computers as it is for. Ask the seller if you have a new computer.".into(),
            _ => "the store could not use this code. Try again later.".into(),
        },
        Refused::Trouble(Trouble::Away(e)) => {
            eprintln!("no answer: {e}");
            "the store can't be reached. Are you online? Your code is not used up.".into()
        }
        Refused::Trouble(Trouble::Strange(c)) => {
            format!("the store has a problem (code {c}). Your code is not used up; try again later.")
        }
    }
}

fn for_creator(r: Refused) -> String {
    match r {
        Refused::Because(e) => match e.as_str() {
            "not allowed" => "your store does not accept this computer's key. Restore the store's backup, or set the store up again.".into(),
            "unknown" => "your store does not know this sale.".into(),
            "failed" => "your store had a problem. Try again; if it stays, set the store up again.".into(),
            e => format!("your store said no: {e}"),
        },
        Refused::Trouble(Trouble::Away(e)) => {
            format!("your store can't be reached. Are you online? ({e})")
        }
        Refused::Trouble(Trouble::Strange(c)) => {
            format!("there is no store at this address (it answered with code {c})")
        }
    }
}

pub fn redeem(r: &Redeem) -> Result<Value, String> {
    let ask = json!({"game": r.game, "device": r.device, "code": r.code});
    let v = post(&r.address, "redeem", None, &ask).map_err(for_player)?;
    Ok(v["receipt"].clone())
}

pub fn status(s: &Status) -> Result<Value, String> {
    let ask = json!({"game": s.game, "device": s.device, "orders": s.orders});
    let v = post(&s.address, "status", None, &ask).map_err(for_player)?;
    Ok(v["status"].clone())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Keys {
    /// Public, for the game: base64.
    key: String,
    /// Private, for the service: PKCS #8 in base64.
    secret: String,
    /// What Homebrew proves itself to the service with.
    admin: String,
}

pub fn new_keys() -> Result<Value, String> {
    let seed = random()?;
    let key = SigningKey::from_bytes(&seed);
    Ok(json!(Keys {
        key: b64().encode(key.verifying_key().as_bytes()),
        secret: b64().encode([&PKCS8[..], &seed].concat()),
        admin: hex::encode(random()?),
    }))
}

fn signed_by(key: &str, content: &str, signature: &str) -> bool {
    let get = |t: &str| b64().decode(t).ok();
    let Some(k) = (get(key).and_then(|b| <[u8; 32]>::try_from(b).ok()))
        .and_then(|b| VerifyingKey::from_bytes(&b).ok())
    else {
        return false;
    };
    (get(signature).and_then(|b| Signature::from_slice(&b).ok()))
        .is_some_and(|s| k.verify(content.as_bytes(), &s).is_ok())
}

/// Whether the service answers, knows this Homebrew, and signs with the key
/// the game trusts.
pub fn check(o: &Own) -> Result<Value, String> {
    let question = hex::encode(random()?);
    let ask = json!({"question": question});
    let v = post(&o.address, "admin/check", Some(&o.admin), &ask).map_err(for_creator)?;
    let content = v["proof"]["content"].as_str().unwrap_or_default();
    let signature = v["proof"]["signature"].as_str().unwrap_or_default();
    let said: Value = serde_json::from_str(content).unwrap_or_default();
    if said["question"].as_str() != Some(&question) || !signed_by(&o.key, content, signature) {
        return Err("your store signs with another key than your game trusts, so players could not use their codes. Set the store up again.".into());
    }
    Ok(json!({"version": v["version"], "current": v["version"].as_u64() >= Some(VERSION)}))
}

pub fn manage(m: &Manage) -> Result<Value, String> {
    if !["codes", "list", "cancel", "free"].contains(&m.r#do.as_str()) {
        return Err("the purchases addon did not understand Homebrew; update both".into());
    }
    post(
        &m.address,
        &format!("admin/{}", m.r#do),
        Some(&m.admin),
        &m.with,
    )
    .map_err(for_creator)
}
