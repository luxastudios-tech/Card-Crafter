//! The texts people agree to: Homebrew's terms of use (`TERMS.txt`, which the
//! installer shows too), the terms of Homebrew Player (`PLAYER-TERMS.txt`) and
//! the terms a creator wrote for a game. Who agreed to what is kept by
//! [`crate::agreements`].

use crate::publish::game::GameManifest;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// The version of `TERMS.txt`. Raise it, and the version line in the text,
/// whenever the text changes: everyone is then asked again.
pub const VERSION: u32 = 2;
/// The same for `PLAYER-TERMS.txt`.
pub const PLAYER_VERSION: u32 = 1;
/// The same for `SELLING-TERMS.txt`.
pub const SELLING_VERSION: u32 = 1;

const TEXT: &str = include_str!("../../../TERMS.txt");
const PLAYER_TEXT: &str = include_str!("../../../PLAYER-TERMS.txt");
const SELLING_TEXT: &str = include_str!("../../../SELLING-TERMS.txt");

/// A text to agree to, and what the person confirms by ticking boxes.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Terms {
    /// `homebrew`, `player`, `selling`, or `game:<game id>`.
    pub document: String,
    pub title: String,
    pub version: String,
    pub text: String,
    pub statements: Vec<String>,
    /// A creator's terms: the publisher key the game was signed with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher_key: Option<String>,
}

/// Whoever ticks this says that they are an adult. An "or" here would leave
/// open which half was meant, and a minor who gave a false age can be held to
/// an agreement in Kansas only when they claimed to be of age (K.S.A. 38-103).
const OF_AGE: &str =
    "I am at least 18 years old. If someone under 18 will use this program, I am their parent or guardian, I agree for them too, and I am responsible for what they do with it.";

/// The same line ends on every computer, so that the hash is the same too.
pub(crate) fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
}

impl Terms {
    /// The terms of Homebrew itself.
    pub fn homebrew() -> Self {
        Self {
            document: "homebrew".into(),
            title: "Homebrew Terms of Use".into(),
            version: VERSION.to_string(),
            text: plain(TEXT),
            statements: vec![
                "I have read the Homebrew Terms of Use and agree to be bound by them.".into(),
                OF_AGE.into(),
                "I understand that sections 12 to 15 limit what I can claim from LUXA Studios, and that I am responsible for the games I make, share and sell.".into(),
            ],
            publisher_key: None,
        }
    }

    /// The terms of Homebrew Player.
    pub fn player() -> Self {
        Self {
            document: "player".into(),
            title: "Homebrew Player Terms of Use".into(),
            version: PLAYER_VERSION.to_string(),
            text: plain(PLAYER_TEXT),
            statements: vec![
                "I have read the Homebrew Player Terms of Use and agree to be bound by them."
                    .into(),
                OF_AGE.into(),
                "I understand that games come from their creators, not from LUXA Studios, and that sections 6 to 9 limit what I can claim from LUXA Studios.".into(),
            ],
            publisher_key: None,
        }
    }

    /// What a creator confirms before selling for real money.
    pub fn selling() -> Self {
        Self {
            document: "selling".into(),
            title: "Selling with Homebrew".into(),
            version: SELLING_VERSION.to_string(),
            text: plain(SELLING_TEXT),
            statements: vec![
                "I am at least 18 years old, and I sell in my own name or for a business I may act for.".into(),
                "I am the seller. The laws, taxes, refunds and support for what my game sells are my responsibility, not LUXA Studios'.".into(),
            ],
            publisher_key: None,
        }
    }

    /// The terms the creator of a game wrote, if the game has any.
    pub fn of_game(m: &GameManifest) -> Option<Self> {
        let text = plain(m.terms.as_deref()?);
        if text.trim().is_empty() {
            return None;
        }
        Some(Self {
            document: format!("game:{}", m.id),
            title: format!("Terms of {}", m.name),
            version: m.version.clone(),
            text,
            statements: vec![format!(
                "I have read the terms of {} and agree to them. I understand that this agreement is with {}, not with LUXA Studios.",
                m.name, m.publisher.name
            )],
            publisher_key: Some(m.publisher.public_key.clone()),
        })
    }

    /// SHA-256 of the text, which shows what was agreed to.
    pub fn text_sha256(&self) -> String {
        hex::encode(Sha256::digest(self.text.as_bytes()))
    }
}
