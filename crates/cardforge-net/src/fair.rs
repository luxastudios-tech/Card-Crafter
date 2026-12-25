//! Shuffles nobody can rig, the host included.
//!
//! 1. The host promises a random secret by sending only its hash.
//! 2. Every player promises a random secret and their deck the same way.
//! 3. When all promises are in, the host sends everybody the whole list.
//!    From here on nothing can be swapped.
//! 4. The players show the host their secrets and decks.
//! 5. The seed is the hash of all secrets together.
//!
//! No player can work the seed out, because the host's secret stays secret
//! until the match is over. The host cannot pick a seed it likes, because
//! its secret and its own deck were fixed before it saw the others. After
//! the match everything is shown and checked (see [`crate::verify`]).

use crate::protocol::{Opening, SeatPromise, Terms};
use cardforge_core::engine::{MatchSetup, Seat};
use cardforge_core::setup::model::{FirstPlayer, GameRules};
use sha2::{Digest, Sha256};

/// 32 random bytes from the operating system, in hex.
pub fn new_secret() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system's random numbers work");
    hex::encode(bytes)
}

/// Whether `s` is what [`new_secret`] makes.
pub fn is_secret(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hash(what: &str, parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(format!("homebrew online 1: {what}\n"));
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
    h.finalize().into()
}

pub fn host_promise(secret: &str) -> String {
    hex::encode(hash("host", &[secret.as_bytes()]))
}

/// The hash that fixes a player's secret and deck.
pub fn promise(opening: &Opening) -> String {
    let bytes = serde_json::to_vec(opening).expect("an opening is plain data");
    hex::encode(hash("player", &[&bytes]))
}

/// The match everybody agreed on. The host starts it, and every player
/// works it out again afterwards.
pub fn match_setup(
    rules: &GameRules,
    terms: &Terms,
    host_secret: &str,
    seats: &[SeatPromise],
    openings: &[Opening],
) -> MatchSetup {
    let mut parts: Vec<&[u8]> = vec![host_secret.as_bytes()];
    parts.extend(openings.iter().map(|o| o.secret.as_bytes()));
    let mixed = hash("seed", &parts);
    let number = |at: usize| u64::from_le_bytes(mixed[at..at + 8].try_into().expect("8 bytes"));
    let some = |any: bool, list: Vec<Option<String>>| if any { list } else { vec![] };
    MatchSetup {
        seed: number(0),
        decks: openings.iter().map(|o| o.deck.cards.clone()).collect(),
        // Where the players would talk about who starts, chance decides.
        first_player: (rules.setup.first_player == FirstPlayer::Choose && !openings.is_empty())
            .then(|| (number(8) % openings.len() as u64) as usize),
        developer_mode: false,
        seats: seats
            .iter()
            .zip(openings)
            .map(|(s, o)| Seat {
                name: s.name.clone(),
                key: Some(s.key.clone()),
                style: Some(o.deck.style.clone()).filter(|s| !s.is_empty()),
                prints: o.deck.prints.clone(),
                secondary_prints: o.deck.secondary_prints.clone(),
                ..Default::default()
            })
            .collect(),
        // Passing for a player who cannot respond would tell the others so.
        always_ask: true,
        leaders: some(
            openings.iter().any(|o| o.deck.leader.is_some()),
            openings.iter().map(|o| o.deck.leader.clone()).collect(),
        ),
        secondary: if openings.iter().any(|o| !o.deck.secondary.is_empty()) {
            openings.iter().map(|o| o.deck.secondary.clone()).collect()
        } else {
            vec![]
        },
        board: None,
        format: terms.format.clone(),
        background: Default::default(),
    }
}
