//! What a player may do right now. The table (and later an online client)
//! enables its buttons from this list instead of asking the engine about
//! hidden state. Each action is checked by running the real command on a
//! copy of the match, so the list never disagrees with the engine.

use super::def::GameDef;
use super::types::*;
use super::{values, Runner};
use crate::setup::model::ZoneRole;
use serde::Serialize;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Actions {
    /// Cards in hand that can be played now, with the zones they can go to.
    /// Plays that work only with picked payment cards (sacrifice) or on top
    /// of another card are listed too, with what the player has to pick.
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
    /// Cards of markets the player can buy now.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub buy: Vec<InstanceId>,
    /// Face-down cards the player may turn face up now.
    pub reveal: Vec<InstanceId>,
}

/// What a player can do in the combat system right now.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CombatMoves {
    pub player: usize,
    /// Their cards that can attack, with what.
    pub attack: Vec<CanAttack>,
    /// Their cards that can block, and which attackers.
    pub block: Vec<CanBlock>,
    /// The attack waits for this player to go on.
    pub fight_on: bool,
}

/// The combat system's moves of a player, or without one of whoever has to
/// act. None in a game without the combat system.
pub(crate) fn combat_moves(
    def: &GameDef,
    s: &MatchState,
    player: Option<usize>,
) -> Option<CombatMoves> {
    super::fight::system(def)?;
    let waits = super::fight::waits_for(s);
    let player = player.or(waits).unwrap_or(s.active_player);
    let mut out = CombatMoves {
        player,
        ..Default::default()
    };
    let placing = super::secret::waits_for(s).is_some();
    if s.status != Status::Playing || s.choice.is_some() || placing {
        return Some(out);
    }
    out.fight_on = waits == Some(player);
    if out.fight_on
        && s.fight
            .as_ref()
            .is_some_and(|f| f.step == FightStep::Blockers)
    {
        out.block = super::fight::blocks(def, s, player)
            .into_iter()
            .map(|(instance, attackers)| CanBlock {
                instance,
                attackers,
            })
            .collect();
    }
    out.attack = super::fight::attacks(def, s, player)
        .into_iter()
        .map(|(instance, targets)| CanAttack { instance, targets })
        .collect();
    Some(out)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanAttack {
    pub instance: InstanceId,
    pub targets: Vec<TargetValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanBlock {
    pub instance: InstanceId,
    pub attackers: Vec<InstanceId>,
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
    /// The card can only be played on top of one of these cards (its
    /// summoning requirement places it on a card). Empty: not needed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub onto: Vec<InstanceId>,
    /// The card can only be paid by picking cards (its element cost is paid
    /// by giving up cards): these are the cards that may be picked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pay_with: Vec<InstanceId>,
    /// The card gives up materials; the player may pick them (without a
    /// pick the match uses the first matching cards).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub materials: bool,
    /// The spaces it can go to when it is played to the board's zone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spaces: Vec<Space>,
}

/// At most this many cards are tried as "on top of" choices for one card.
pub(crate) const MAX_ONTO: usize = 12;

/// Whether one of the card's summoning requirements, anywhere inside it,
/// matches `kind` (the JSON tag, such as `placeOn` or `materials`).
pub(crate) fn has_requirement(def: &GameDef, card: &crate::setup::model::Card, kind: &str) -> bool {
    let needle = format!("\"{kind}\"");
    def.requirement_ids(card).iter().any(|id| {
        def.requirements
            .get(id)
            .and_then(|(_, r)| serde_json::to_string(r).ok())
            .is_some_and(|t| t.contains(&needle))
    })
}

/// Cards the player's card could be placed on (evolution), when it has such
/// a requirement: face-up cards they control in play, at most `cap`.
pub(crate) fn onto_cards(
    def: &GameDef,
    s: &MatchState,
    player: usize,
    card: &crate::setup::model::Card,
    cap: usize,
) -> Vec<InstanceId> {
    if !has_requirement(def, card, "placeOn") {
        return vec![];
    }
    let mut out: Vec<InstanceId> = s
        .instances
        .values()
        .filter(|i| {
            let role = def.zone(&s.zones[i.zone].zone_id).map(|z| z.role);
            i.controller == player && role == Some(ZoneRole::Play) && !i.face_down
        })
        .map(|i| i.id)
        .collect();
    out.sort_unstable();
    out.truncate(cap);
    out
}

/// Cards that could pay the card's element cost when it is paid by giving
/// up cards (sacrifice), and how many the cost asks for. Empty when the
/// cost is not paid that way.
pub(crate) fn sacrifice_pool(
    def: &GameDef,
    s: &MatchState,
    player: usize,
    card: &crate::setup::model::Card,
) -> (Vec<InstanceId>, usize) {
    let cost = def.element_cost(card, 0);
    let total: i64 = cost.iter().map(|(_, n)| n).sum();
    if total <= 0 {
        return (vec![], 0);
    }
    let crate::setup::ability::ElementPayment::Sacrifice { from_zone, .. } =
        def.element_payment(card)
    else {
        return (vec![], 0);
    };
    let wanted: std::collections::HashSet<&str> = cost.iter().map(|(e, _)| e.as_str()).collect();
    let any = wanted.contains(super::payment::ANY);
    let mut pool: Vec<InstanceId> = s
        .instances
        .values()
        .filter(|i| {
            i.controller == player
                && i.attached_to.is_none()
                && s.zones[i.zone].zone_id == from_zone
        })
        .filter(|i| {
            any || values::elements(def, i)
                .iter()
                .any(|e| wanted.contains(e.as_str()))
        })
        .map(|i| i.id)
        .collect();
    pool.sort_unstable();
    (pool, total as usize)
}

/// Ways to pay with picked cards worth trying, least valuable cards first:
/// each of the first cards alone (a card can be worth more than 1, as with
/// paying by level), then the 2 to 4 cheapest together, then as many as the
/// cost asks for. `pool` is sorted by the caller's sense of value.
pub(crate) fn payment_sets(pool: &[InstanceId], total: usize) -> Vec<Vec<InstanceId>> {
    if total == 0 {
        return vec![];
    }
    let mut out: Vec<Vec<InstanceId>> = pool.iter().take(6).map(|i| vec![*i]).collect();
    let n = pool.len().min(total);
    out.extend((2..=n.min(4)).map(|k| pool[..k].to_vec()));
    if n > 4 {
        out.push(pool[..n].to_vec());
    }
    out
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
    if s.fight.is_some() && s.priority.is_none() {
        // Nothing else until the attack is over.
        return out;
    }
    out.pass = works(def, s, player, &Command::Pass);
    out.next_phase = works(def, s, player, &Command::NextPhase);
    out.end_turn = works(def, s, player, &Command::EndTurn);
    out.draw = works(def, s, player, &Command::DrawCard);
    out.buy = super::markets::for_sale(def, s)
        .into_iter()
        .filter(|id| works(def, s, player, &Command::Buy { instance: *id }))
        .collect();
    if def.rules.face_down.reveal {
        out.reveal = s
            .instances
            .values()
            .filter(|i| i.controller == player && i.face_down)
            .filter(|i| works(def, s, player, &Command::Reveal { instance: i.id }))
            .map(|i| i.id)
            .collect();
    }
    for id in super::playable_sources(def, s, player) {
        if let Some(p) = playable(def, s, player, id) {
            out.play.push(p);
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

/// The play command for a card with a picked "on top of" card and payment.
fn play_with(
    id: InstanceId,
    zone: &str,
    onto: Option<InstanceId>,
    payment: &[InstanceId],
) -> Command {
    let mut c = Command::play(id, Some(zone.to_string()));
    if let Command::PlayCard {
        onto: o,
        payment: p,
        ..
    } = &mut c
    {
        *o = onto;
        *p = payment.to_vec();
    }
    c
}

/// Whether and how `player` may play card `id` now. Plays without picks are
/// tried first; cards that need an "on top of" card or picked payment cards
/// are then tried with the likely picks (each a real trial run).
pub(crate) fn playable(
    def: &GameDef,
    s: &MatchState,
    player: usize,
    id: InstanceId,
) -> Option<PlayableCard> {
    let card = s
        .instances
        .get(&id)
        .and_then(|i| def.cards.get(&i.card_id))?;
    let all_zones = def.play_zones(card);
    let mut zones: Vec<String> = all_zones
        .iter()
        .filter(|z| works(def, s, player, &Command::play(id, Some((*z).clone()))))
        .cloned()
        .collect();
    let mut onto_ok: Vec<InstanceId> = vec![];
    let mut pay_with: Vec<InstanceId> = vec![];
    // The picks the X range is measured with.
    let mut picks: (Option<InstanceId>, Vec<InstanceId>) = (None, vec![]);
    if zones.is_empty() {
        let ontos = onto_cards(def, s, player, card, MAX_ONTO);
        let (pool, total) = sacrifice_pool(def, s, player, card);
        let pays = payment_sets(&pool, total);
        if ontos.is_empty() && pays.is_empty() {
            return None;
        }
        let onto_choices: Vec<Option<InstanceId>> = std::iter::once(None)
            .chain(ontos.iter().copied().map(Some))
            .collect();
        let pay_choices: Vec<&[InstanceId]> = std::iter::once(&[][..])
            .chain(pays.iter().map(|p| p.as_slice()))
            .collect();
        for z in &all_zones {
            let mut zone_ok = false;
            for onto in &onto_choices {
                if onto.is_some_and(|o| onto_ok.contains(&o)) && zone_ok {
                    continue;
                }
                for pay in &pay_choices {
                    if onto.is_none() && pay.is_empty() {
                        continue; // tried above
                    }
                    if works(def, s, player, &play_with(id, z, *onto, pay)) {
                        if !zone_ok && zones.is_empty() {
                            picks = (*onto, pay.to_vec());
                        }
                        zone_ok = true;
                        if let Some(o) = onto {
                            if !onto_ok.contains(o) {
                                onto_ok.push(*o);
                            }
                        }
                        if !pay.is_empty() {
                            pay_with = pool.clone();
                        }
                        break;
                    }
                }
            }
            if zone_ok {
                zones.push(z.clone());
            }
        }
        if zones.is_empty() {
            return None;
        }
        onto_ok.sort_unstable();
    }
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
                let mut c = play_with(id, &zone, picks.0, &picks.1);
                if let Command::PlayCard { x, .. } = &mut c {
                    *x = Some(v);
                }
                works(def, s, player, &c)
            });
            XRange { min: lo, max }
        });
    let zones_spaces = zones
        .iter()
        .filter(|z| super::spaces::stands(def, z, &card.id))
        .find_map(|z| {
            let k = s
                .zones
                .iter()
                .position(|x| x.zone_id == **z && x.owner.is_none_or(|o| o == player))?;
            if !super::secret::has_placed(s, player) {
                return Some(super::spaces::open_spaces(def, s, k, player, true));
            }
            // It is played after the player's other placed cards, so what
            // they take, and what they stand next to, counts.
            let mut free = super::spaces::open_spaces(def, s, k, player, false);
            free.retain(|to| {
                let mut c = play_with(id, z, None, &picks.1);
                if let Command::PlayCard { space, x: v, .. } = &mut c {
                    *space = Some(*to);
                    *v = x.as_ref().map(|r| r.min);
                }
                works(def, s, player, &c)
            });
            Some(free)
        })
        .unwrap_or_default();
    Some(PlayableCard {
        instance: id,
        zones,
        face: values::play_face(def, &s.instances[&id]),
        x,
        onto: onto_ok,
        pay_with,
        materials: has_requirement(def, card, "materials"),
        spaces: zones_spaces,
    })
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
