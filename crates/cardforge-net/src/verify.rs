//! The check after a match: a player's app plays the whole match again with
//! its own copy of the game and compares it with what the host showed.
//!
//! It catches a host that rigged a shuffle, changed a rule or a card, made
//! a move for somebody, showed something that was not so, or brought a deck
//! the game does not allow. It cannot tell whether the host looked at the
//! others' cards: the match runs on the host's computer.

use crate::client::{Memory, Why};
use crate::clock::STRIKES;
use crate::fair;
use crate::fresh::Fresh;
use crate::game::OnlineGame;
use crate::protocol::{Disclosure, Opening, TimeLimit};
use cardforge_core::engine::{Command, Game, MatchRecord, Status, Viewer, ENGINE_RULES_VERSION};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Everything was as the host showed it. The record can be kept and
    /// watched again.
    Fair(Box<MatchRecord>),
    /// The match did not go the way the host showed it; why, in words.
    Unfair(String),
}

/// What the app keeps of a view instead of the whole view.
pub fn digest(view: &Value) -> String {
    hex::encode(Sha256::digest(view.to_string()))
}

/// Check a finished match against what the player's app remembers. `own` is
/// the deck and secret the player committed to.
pub fn check(
    game: &OnlineGame,
    memory: &Memory,
    own: &Opening,
    disclosure: &Disclosure,
) -> Verdict {
    match play_again(game, memory, own, disclosure) {
        Ok(record) => Verdict::Fair(Box::new(record)),
        Err(why) => Verdict::Unfair(why),
    }
}

/// A host may only claim an absence this much shorter than agreed: the two
/// computers do not notice a lost connection at the same moment.
const NOTICED_LATE: u64 = 45;

/// Whether the host was right to do `command`, the match's number `n`, for
/// the player.
fn may_move_for(memory: &Memory, n: usize, command: &Command, in_a_row: u32) -> bool {
    let excused = |e: &&crate::client::Excuse| (e.from..e.to).contains(&n);
    memory.excused.iter().filter(excused).any(|e| {
        let gone_too_long = match e.why {
            Why::Time => false,
            Why::Away { seconds } => {
                seconds.is_none_or(|s| s + NOTICED_LATE >= memory.terms.wait.into())
            }
        };
        let time_ran_out = match (memory.terms.time_limit, command) {
            (None, _) => false,
            (Some(TimeLimit::Match { .. }), _) => *command == Command::Concede,
            (Some(TimeLimit::Turn { .. }), Command::Concede) => in_a_row + 1 >= STRIKES,
            (Some(TimeLimit::Turn { .. }), _) => matches!(
                command,
                Command::TimeOut
                    | Command::Pass
                    | Command::EndTurn
                    | Command::NextPhase
                    | Command::Discard { .. }
            ),
        };
        time_ran_out || (gone_too_long && *command == Command::Concede)
    })
}

fn play_again(
    game: &OnlineGame,
    memory: &Memory,
    own: &Opening,
    d: &Disclosure,
) -> Result<MatchRecord, String> {
    if fair::host_promise(&d.host_secret) != memory.host_promise {
        return Err("the host changed its part of the shuffle".into());
    }
    let format = game
        .format(memory.terms.format.as_deref())
        .ok_or("the format is not part of the game")?;
    if d.openings.len() != memory.seats.len() || d.openings.get(memory.seat) != Some(own) {
        return Err("the host did not use your deck as you gave it".into());
    }
    for (seat, opening) in memory.seats.iter().zip(&d.openings) {
        if fair::promise(opening) != seat.promise || !fair::is_secret(&opening.secret) {
            return Err(format!("{} changed their deck or secret", seat.name));
        }
        (format.check_deck(&opening.deck))
            .map_err(|why| format!("{}'s deck is not allowed: {why}", seat.name))?;
    }

    let setup = fair::match_setup(
        &format.def.rules,
        &memory.terms,
        &d.host_secret,
        &memory.seats,
        &d.openings,
    );
    let differs = |version: usize| format!("move {version} was not what the host showed");
    let mut g = Game::new(format.def.clone(), setup).map_err(|e| e.to_string())?;
    g.set_package_hash(&game.tag.package_hash);
    let same = |g: &Game, version: usize| -> Result<(), String> {
        let Some(shown) = memory.shown.get(&version) else {
            // Not seen, because the connection was gone.
            return Ok(());
        };
        let view = g
            .view(Viewer::Player(memory.seat))
            .map_err(|e| e.to_string())?;
        // The same trip through text the shown view made.
        let text = serde_json::to_vec(&view).map_err(|e| e.to_string())?;
        let view: Value = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
        if digest(&view) == *shown {
            Ok(())
        } else {
            Err(differs(version))
        }
    };
    same(&g, 0)?;
    let mut sent = memory.sent.iter();
    // How many moves the host made for the player since their own last one.
    let mut in_a_row = 0;
    let mut fresh = Fresh::new(memory.seats.len());
    for (n, c) in d.commands.iter().enumerate() {
        // Every move of the player's own is one they really made, in order,
        // and used on the board it was made for.
        let own =
            |(on, x): &(usize, _)| *x == c.command && *on <= n && fresh.allows(memory.seat, *on, x);
        if c.player == memory.seat {
            let mut rest = sent.clone();
            if rest.any(own) {
                sent = rest;
                in_a_row = 0;
            } else if may_move_for(memory, n, &c.command, in_a_row) {
                in_a_row += 1;
            } else {
                return Err(format!("move {} was made for you by the host", n + 1));
            }
        }
        fresh.before(&g);
        g.apply(c.player, c.command.clone())
            .map_err(|e| format!("move {} is against the rules: {e}", n + 1))?;
        fresh.after(&g, c.player);
        same(&g, n + 1)?;
    }
    if memory.shown.keys().any(|v| *v > d.commands.len()) {
        return Err("the host left out the end of the match".into());
    }
    if g.state().status == Status::Playing {
        return Err("the host ended the match before it was over".into());
    }
    debug_assert_eq!(g.record().rules_version, ENGINE_RULES_VERSION);
    Ok(g.record().clone())
}
