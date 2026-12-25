//! A small pretend board to try things on without starting a match.
//!
//! The board is made from the project's own cards and rules: a few cards in
//! play and in hand for each player, on the first player's first turn. No
//! ability runs while it is laid out, nothing is saved, and the open match
//! is never touched.

use super::def::GameDef;
use super::scripts::{self, Call, LuaHost, QueuedAction, Script, ScriptCtx};
use super::types::*;
use super::view::{self, MatchView, Viewer};
use super::{EngineError, Game, MatchSetup, Runner};
use crate::extensions::EffectKind;
use crate::setup::model::Card;
use crate::setup::model::ZoneRole;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// Cards laid out for each player when none are named.
const IN_PLAY: usize = 3;
const IN_HAND: usize = 3;
const IN_DECK: usize = 12;

/// Which cards to lay out. Empty lists are filled from the project.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BoardPicks {
    /// Card ids player 1 (you) has in play.
    pub mine: Vec<String>,
    /// Card ids each other player has in play.
    pub theirs: Vec<String>,
}

/// The project's cards in a steady order: by name, then id.
pub(super) fn sorted(def: &GameDef) -> Vec<&Card> {
    let mut all: Vec<&Card> = def
        .cards
        .values()
        .filter(|c| !c.id.contains('#') && def.card_types.contains_key(&c.card_type_id))
        .collect();
    all.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    all
}

/// The zone in play a card goes to, for cards that stay in play.
pub(super) fn place(def: &GameDef, card: &Card) -> Option<String> {
    if def.after_play(card).is_some() {
        return None;
    }
    def.play_zones(card)
        .into_iter()
        .find(|z| def.zone(z).is_some_and(|z| z.role == ZoneRole::Play))
}

/// Lay out a pretend board.
pub fn board(def: &Arc<GameDef>, picks: &BoardPicks, seed: u64) -> Result<Game, EngineError> {
    let cards = sorted(def);
    if cards.is_empty() {
        return Err(EngineError::Setup(
            "make at least one card first: the pretend board is laid out with the project's cards"
                .into(),
        ));
    }
    // Laid out without abilities, keywords or mulligans, so nothing happens
    // while the cards are put down.
    let mut quiet = GameDef::clone(def);
    quiet.card_abilities = HashMap::new();
    for (_, _, k) in &mut quiet.keywords {
        k.behavior = None;
    }
    quiet.rules.setup.mulligan = None;
    let players = quiet.rules.players as usize;
    let deck: Vec<String> = cards
        .iter()
        .cycle()
        .take(IN_DECK + IN_HAND)
        .map(|c| c.id.clone())
        .collect();
    let mut game = Game::new(
        Arc::new(quiet),
        MatchSetup {
            seed,
            decks: vec![deck; players],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            secondary: vec![],
            board: None,
            format: None,
            background: Default::default(),
        },
    )?;
    let staying: Vec<&Card> = cards
        .iter()
        .copied()
        .filter(|c| place(def, c).is_some())
        .collect();
    let s = &mut game.state;
    s.choice = None;
    s.stack.clear();
    s.pending_triggers.clear();
    for p in 0..players {
        let named = if p == 0 { &picks.mine } else { &picks.theirs };
        let put: Vec<&Card> = if named.is_empty() {
            // Different cards on each side where the project has enough.
            staying
                .iter()
                .cycle()
                .skip(p * IN_PLAY)
                .take(IN_PLAY.min(staying.len()))
                .copied()
                .collect()
        } else {
            named.iter().filter_map(|id| def.cards.get(id)).collect()
        };
        for card in put {
            if let Some(zone) = place(def, card) {
                add(s, card, p, &zone);
            }
        }
        // Top the hand up without drawing.
        let hand = zone_of(s, &def.hand_zone, p);
        let deck = zone_of(s, &def.deck_zone, p);
        if let (Some(hand), Some(deck)) = (hand, deck) {
            while s.zones[hand].cards.len() < IN_HAND {
                let Some(id) = s.zones[deck].cards.pop() else {
                    break;
                };
                s.zones[hand].cards.push(id);
                if let Some(i) = s.instances.get_mut(&id) {
                    i.zone = hand;
                }
            }
        }
    }
    s.log.clear();
    s.scanned = 0;
    game.def = def.clone();
    Ok(game)
}

pub(super) fn zone_of(s: &MatchState, zone: &str, player: usize) -> Option<usize> {
    s.zones
        .iter()
        .position(|z| z.zone_id == zone && (z.owner == Some(player) || z.owner.is_none()))
}

/// Put a new copy of a card in a player's zone.
pub(super) fn add(
    s: &mut MatchState,
    card: &Card,
    player: usize,
    zone: &str,
) -> Option<InstanceId> {
    let z = zone_of(s, zone, player)?;
    let id = s.next_instance;
    s.next_instance += 1;
    s.instances
        .insert(id, CardInstance::new(id, card.id.clone(), player, z));
    s.zones[z].cards.push(id);
    Some(id)
}

/// What a tried effect acts on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TryTarget {
    #[default]
    None,
    You,
    Opponent,
    YourCard,
    TheirCard,
    YourCards,
    TheirCards,
}

/// One request a script made, as the engine understood it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub effect: String,
    pub params: Map<String, Value>,
    /// Names of the cards and players it acts on.
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptTrial {
    pub before: MatchView,
    /// The board after everything the script asked for (the same as
    /// `before` when it failed).
    pub after: MatchView,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ScriptProblem>,
    /// What the script wrote with `cardforge.log`, also when it failed.
    pub logs: Vec<String>,
    pub requests: Vec<Request>,
    /// What happened in the match, in words.
    pub happened: Vec<String>,
    /// For conditions and payments: the answer, and the reason it gave.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Lua instructions used (counted in thousands), and the most allowed.
    pub instructions: u64,
    pub instruction_limit: u64,
}

/// Why a script did not work, and the line when it is known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScriptProblem {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

impl ScriptProblem {
    /// Take the line out of Lua's `name:12: message`.
    pub fn new(message: impl Into<String>, chunk: &str) -> ScriptProblem {
        let message = message.into();
        let mark = format!("{chunk}:");
        if let Some(at) = message.find(&mark) {
            let rest = &message[at + mark.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(line) = digits.parse::<u32>() {
                let tail = rest[digits.len()..].trim_start_matches(':').trim_start();
                return ScriptProblem {
                    message: format!("{}{tail}", &message[..at]),
                    line: Some(line),
                };
            }
        }
        ScriptProblem {
            message,
            line: None,
        }
    }
}

/// How to run a script on the pretend board.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TryScript {
    pub params: Map<String, Value>,
    pub target: TryTarget,
    pub seed: u64,
    /// Run it this many times in a row on the same board (1 to 10).
    pub times: u32,
    pub board: BoardPicks,
}

/// Run a custom effect on a pretend board, whether or not it is saved.
pub fn try_script(
    def: GameDef,
    script: Script,
    ask: &TryScript,
) -> Result<ScriptTrial, EngineError> {
    let mut def = def;
    def.add_script(script.clone(), &[]);
    let def = Arc::new(def);
    let game = board(&def, &ask.board, ask.seed)?;
    let before = view::build(&def, &game.state, Viewer::Developer);
    let mine = in_play(&def, &game.state, 0);
    let theirs = in_play(&def, &game.state, 1);
    let card = |i: &InstanceId| TargetValue::Card { instance: *i };
    let targets: Vec<TargetValue> = match ask.target {
        TryTarget::None => vec![],
        TryTarget::You => vec![TargetValue::Player { player: 0 }],
        TryTarget::Opponent => vec![TargetValue::Player { player: 1 }],
        // The first of your cards is the one the ability is on.
        TryTarget::YourCard => mine.iter().skip(1).chain(&mine).take(1).map(card).collect(),
        TryTarget::TheirCard => theirs.iter().take(1).map(card).collect(),
        TryTarget::YourCards => mine.iter().map(card).collect(),
        TryTarget::TheirCards => theirs.iter().map(card).collect(),
    };
    let wants_card = !matches!(
        ask.target,
        TryTarget::None | TryTarget::You | TryTarget::Opponent
    );
    if wants_card && targets.is_empty() {
        return Err(EngineError::Setup(
            "no card of this project can be in play, so there is nothing to act on".into(),
        ));
    }
    let ctx = ScriptCtx {
        controller: 0,
        source: mine.first().copied(),
        targets,
        cost: match script.kind {
            EffectKind::Payment => def
                .elements
                .first()
                .map(|(id, _)| vec![(id.clone(), 2)])
                .unwrap_or_else(|| vec![("any".into(), 2)]),
            _ => vec![],
        },
        ..Default::default()
    };
    let chunk = format!("{}/{}", script.id, script.entry);
    let mut r = Runner::new(&def, game.state.clone());
    r.lua = LuaHost::traced();
    let mut out = ScriptTrial {
        after: before.clone(),
        before,
        error: None,
        logs: vec![],
        requests: vec![],
        happened: vec![],
        allowed: None,
        reason: None,
        instructions: 0,
        instruction_limit: crate::scripting::Limits::deterministic().instructions,
    };
    let calls: &[Call] = match script.kind {
        EffectKind::Action => &[Call::Execute],
        EffectKind::Condition => &[Call::Check],
        EffectKind::Payment => &[Call::PayCheck, Call::Pay],
    };
    'runs: for _ in 0..ask.times.clamp(1, 10) {
        for call in calls {
            let seed = super::rng::next(&mut r.s.rng);
            let done = scripts::run(&r.lua, &def, &r.s, &script, *call, &ask.params, &ctx, seed);
            let trace = r.lua.trace();
            out.logs.extend(trace.logs);
            out.instructions = out.instructions.max(trace.instructions);
            out.requests
                .extend(trace.actions.iter().map(|a| request(&def, &r.s, a)));
            match done {
                Err(e) => {
                    out.error = Some(ScriptProblem::new(e, &chunk));
                    break 'runs;
                }
                Ok(o) => {
                    if let Some((ok, why)) = o.verdict.clone() {
                        out.allowed = Some(ok);
                        out.reason = why;
                        if !ok {
                            break 'runs;
                        }
                    }
                    r.apply_outcome(&script, o, &ctx);
                    r.after_action();
                }
            }
            if r.s.status != Status::Playing || r.s.choice.is_some() {
                break 'runs;
            }
        }
    }
    if out.error.is_none() {
        out.after = view::build(&def, &r.s, Viewer::Developer);
        let own = format!("{}: ", script.name);
        out.happened = out
            .after
            .log
            .iter()
            .map(|l| l.text.clone())
            // The script's own lines are listed apart.
            .filter(|t| !out.logs.iter().any(|l| *t == format!("{own}{l}")))
            .collect();
    }
    Ok(out)
}

/// The cards a player has in play, in table order.
pub(super) fn in_play(def: &GameDef, s: &MatchState, player: usize) -> Vec<InstanceId> {
    s.zones
        .iter()
        .filter(|z| {
            def.zone(&z.zone_id)
                .is_some_and(|z| z.role == ZoneRole::Play)
        })
        .flat_map(|z| &z.cards)
        .filter(|i| {
            s.instances
                .get(i)
                .is_some_and(|c| c.controller == player && !c.common)
        })
        .copied()
        .collect()
}

fn request(def: &GameDef, s: &MatchState, a: &QueuedAction) -> Request {
    Request {
        effect: a.effect.into(),
        params: a.params.clone(),
        targets: a
            .targets
            .iter()
            .map(|t| match t {
                TargetValue::Player { player } => format!("Player {}", player + 1),
                TargetValue::Card { instance } => s
                    .instances
                    .get(instance)
                    .map(|i| def.card_name(&i.card_id))
                    .unwrap_or_else(|| format!("card {instance} (not in the match)")),
            })
            .collect(),
    }
}
