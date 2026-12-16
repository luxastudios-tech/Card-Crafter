//! What a player may do right now. The table (and later an online client)
//! enables its buttons from this list instead of asking the engine about
//! hidden state. Each action is checked by running the real command on a
//! copy of the match, so the list never disagrees with the engine.

use super::def::GameDef;
use super::types::*;
use super::{values, Runner};
use serde::Serialize;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Actions {
    /// Cards in hand that can be played now, with the zones they can go to.
    /// Plays that need chosen payment cards are listed only if they also
    /// work without them.
    pub play: Vec<PlayableCard>,
    /// Activated abilities that can be used now.
    pub activate: Vec<UsableAbility>,
    pub pass: bool,
    pub next_phase: bool,
    pub end_turn: bool,
    /// The player has a choice to answer.
    pub choose: bool,
    pub concede: bool,
    /// Manual draw: the player may draw a card from their deck now.
    pub draw: bool,
    /// Face-down cards the player may turn face up now.
    pub reveal: Vec<InstanceId>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayableCard {
    pub instance: InstanceId,
    pub zones: Vec<String>,
    /// Face up, face down, or the player's choice.
    pub face: crate::setup::model::PlayFace,
    /// The player picks X: the values that can be paid now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<XRange>,
}

/// The smallest and largest X a player can pick (and pay for) now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct XRange {
    pub min: i64,
    pub max: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsableAbility {
    pub instance: InstanceId,
    pub ability: String,
    /// The ability has an X cost: the values that can be paid now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<XRange>,
}

/// The largest X from `lo` to `hi` for which `try_x` works (costs grow with
/// X, so a binary search finds it). `try_x(lo)` must already work.
pub(crate) fn largest_x(lo: i64, hi: i64, try_x: impl Fn(i64) -> bool) -> i64 {
    let (mut ok, mut bad) = (lo, hi + 1);
    while bad - ok > 1 {
        let mid = ok + (bad - ok) / 2;
        if try_x(mid) {
            ok = mid;
        } else {
            bad = mid;
        }
    }
    ok
}

pub(crate) fn works(def: &GameDef, s: &MatchState, player: usize, command: &Command) -> bool {
    let mut r = Runner::new(def, s.trial_copy());
    r.command(player, command).is_ok()
}

pub(crate) fn available(def: &GameDef, s: &MatchState, player: usize) -> Actions {
    if s.status != Status::Playing || player >= s.players.len() {
        return Actions::default();
    }
    let mut out = Actions {
        concede: true,
        choose: s.choice.as_ref().is_some_and(|c| c.player == player),
        ..Default::default()
    };
    if s.choice.is_some() {
        return out;
    }
    out.pass = works(def, s, player, &Command::Pass);
    out.next_phase = works(def, s, player, &Command::NextPhase);
    out.end_turn = works(def, s, player, &Command::EndTurn);
    out.draw = works(def, s, player, &Command::DrawCard);
    if def.rules.face_down.reveal {
        out.reveal = s
            .instances
            .values()
            .filter(|i| i.controller == player && i.face_down)
            .filter(|i| works(def, s, player, &Command::Reveal { instance: i.id }))
            .map(|i| i.id)
            .collect();
    }
    {
        for id in super::playable_sources(def, s, player) {
            let Some(card) = s.instances.get(&id).and_then(|i| def.cards.get(&i.card_id)) else {
                continue;
            };
            let zones: Vec<String> = def
                .play_zones(card)
                .into_iter()
                .filter(|z| works(def, s, player, &Command::play(id, Some(z.clone()))))
                .collect();
            if !zones.is_empty() {
                let x = def
                    .uses_x(card)
                    .then(|| def.x_rule(card).unwrap_or_default())
                    .filter(|r| r.source == crate::setup::model::XSource::Choose)
                    .map(|r| {
                        let lo = r.min.unwrap_or(0).clamp(0, crate::setup::model::MAX_X);
                        let hi = r
                            .max
                            .unwrap_or(crate::setup::model::MAX_X)
                            .clamp(lo, crate::setup::model::MAX_X);
                        let zone = zones[0].clone();
                        let max = largest_x(lo, hi, |v| {
                            let mut c = Command::play(id, Some(zone.clone()));
                            if let Command::PlayCard { x, .. } = &mut c {
                                *x = Some(v);
                            }
                            works(def, s, player, &c)
                        });
                        XRange { min: lo, max }
                    });
                out.play.push(PlayableCard {
                    instance: id,
                    zones,
                    face: values::play_face(def, &s.instances[&id]),
                    x,
                });
            }
        }
    }
    for inst in s.instances.values() {
        if inst.controller != player {
            continue;
        }
        for h in values::usable_abilities(def, inst) {
            if !matches!(
                h.ability.trigger,
                crate::setup::ability::Trigger::Activated { .. }
            ) {
                continue;
            }
            let cmd = Command::Activate {
                instance: inst.id,
                ability: h.ability.id.clone(),
                payment: vec![],
                pool_payment: Default::default(),
                x: None,
            };
            if works(def, s, player, &cmd) {
                let x = h.ability.cost.x.as_ref().map(|xc| {
                    let lo = xc.min.unwrap_or(0).clamp(0, crate::setup::model::MAX_X);
                    let hi = xc
                        .max
                        .unwrap_or(crate::setup::model::MAX_X)
                        .clamp(lo, crate::setup::model::MAX_X);
                    let max = largest_x(lo, hi, |v| {
                        let c = Command::Activate {
                            instance: inst.id,
                            ability: h.ability.id.clone(),
                            payment: vec![],
                            pool_payment: Default::default(),
                            x: Some(v),
                        };
                        works(def, s, player, &c)
                    });
                    XRange { min: lo, max }
                });
                out.activate.push(UsableAbility {
                    instance: inst.id,
                    ability: h.ability.id.clone(),
                    x,
                });
            }
        }
    }
    out.activate
        .sort_by(|a, b| (a.instance, &a.ability).cmp(&(b.instance, &b.ability)));
    out
}

/// For a play or an ability use with an X the player picks: the command
/// with the largest X that works now (the computer opponent pays as much
/// as it can). Other commands come back unchanged.
pub(crate) fn with_most_x(
    def: &GameDef,
    s: &MatchState,
    player: usize,
    mut cmd: Command,
) -> Command {
    use crate::setup::model::{XSource, MAX_X};
    let range = match &cmd {
        Command::PlayCard { instance, .. } => s
            .instances
            .get(instance)
            .and_then(|i| def.cards.get(&i.card_id))
            .filter(|c| def.uses_x(c))
            .map(|c| def.x_rule(c).unwrap_or_default())
            .filter(|r| r.source == XSource::Choose)
            .map(|r| (r.min, r.max)),
        Command::Activate {
            instance, ability, ..
        } => s.instances.get(instance).and_then(|i| {
            values::usable_abilities(def, i)
                .into_iter()
                .find(|h| h.ability.id == *ability)
                .and_then(|h| h.ability.cost.x.map(|x| (x.min, x.max)))
        }),
        _ => None,
    };
    let Some((min, max)) = range else {
        return cmd;
    };
    let lo = min.unwrap_or(0).clamp(0, MAX_X);
    let hi = max.unwrap_or(MAX_X).clamp(lo, MAX_X);
    let set = |c: &mut Command, v: i64| match c {
        Command::PlayCard { x, .. } | Command::Activate { x, .. } => *x = Some(v),
        _ => {}
    };
    let mut probe = cmd.clone();
    set(&mut probe, lo);
    if !works(def, s, player, &probe) {
        return cmd;
    }
    let best = largest_x(lo, hi, |v| {
        let mut c = cmd.clone();
        set(&mut c, v);
        works(def, s, player, &c)
    });
    set(&mut cmd, best);
    cmd
}
