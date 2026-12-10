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
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsableAbility {
    pub instance: InstanceId,
    pub ability: String,
}

fn works(def: &GameDef, s: &MatchState, player: usize, command: &Command) -> bool {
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
                out.play.push(PlayableCard {
                    instance: id,
                    zones,
                    face: values::play_face(def, &s.instances[&id]),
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
            };
            if works(def, s, player, &cmd) {
                out.activate.push(UsableAbility {
                    instance: inst.id,
                    ability: h.ability.id.clone(),
                });
            }
        }
    }
    out.activate
        .sort_by(|a, b| (a.instance, &a.ability).cmp(&(b.instance, &b.ability)));
    out
}
