//! The combat system: attackers, blockers, first strike damage, damage.
//!
//! The attacking player adds cards one by one (`Command::Attack`), then goes
//! on (`Command::FightOn`). Each attacked player does the same with blockers,
//! and an attacker with several blockers may have its damage split by hand.
//! Between those steps `settle` runs whatever triggers, offers response
//! windows, and calls [`Runner::go_on_fighting`] until a player has to act or
//! the damage is dealt. Damage goes through the "Deal damage" effect, so
//! protection, elements, triggers and state checks work as everywhere else.

use super::board::{distance, from_edge};
use super::def::GameDef;
use super::effects::Exec;
use super::types::*;
use super::values;
use super::Runner;
use crate::setup::combat::{CombatSystem, CombatTrait, Reach};
use crate::setup::model::{CardStateKind, Speed, ZoneRole};
use serde_json::{json, Map, Value};

/// Marks a card that has attacked this turn (in `used_this_turn`).
const ATTACKED: &str = "combat:attacked";
/// Counts a player's attacks this turn (in `uses`).
const ATTACKS_KEY: &str = "turn:combat";

fn no<T>(why: impl Into<String>) -> Result<T, EngineError> {
    Err(EngineError::Invalid(why.into()))
}

pub(crate) fn system(def: &GameDef) -> Option<&CombatSystem> {
    def.rules.combat.system.as_ref()
}

/// The player the attack waits for: picking attackers, blockers or splits.
pub(crate) fn waits_for(s: &MatchState) -> Option<usize> {
    let f = s.fight.as_ref()?;
    if s.choice.is_some() || s.priority.is_some() {
        return None;
    }
    match f.step {
        FightStep::Attackers | FightStep::Split => Some(f.player),
        FightStep::Blockers => f.defenders.first().copied(),
        _ => None,
    }
}

/// Who an attack on this target is against.
pub(crate) fn defender(s: &MatchState, target: &TargetValue) -> Option<usize> {
    defender_in(&s.instances, target)
}

pub(crate) fn defender_in(
    instances: &std::collections::BTreeMap<InstanceId, CardInstance>,
    target: &TargetValue,
) -> Option<usize> {
    match target {
        TargetValue::Player { player } => Some(*player),
        TargetValue::Card { instance } => instances.get(instance).map(|i| i.controller),
    }
}

fn in_play(def: &GameDef, s: &MatchState, i: &CardInstance) -> bool {
    i.attached_to.is_none()
        && !i.left_play
        && def
            .zone(&s.zones[i.zone].zone_id)
            .is_some_and(|z| z.role == ZoneRole::Play)
}

/// Whether a card takes part in combat, and has this number.
fn fights(def: &GameDef, s: &MatchState, c: &CombatSystem, i: &CardInstance, field: &str) -> bool {
    in_play(def, s, i)
        && !i.face_down
        && (c.card_types.is_empty()
            || def
                .cards
                .get(&i.card_id)
                .is_some_and(|x| c.card_types.contains(&x.card_type_id)))
        && values::number_value(def, i, field).is_some()
}

pub(crate) fn has_trait(i: &CardInstance, t: CombatTrait) -> bool {
    i.modifiers
        .iter()
        .any(|m| matches!(&m.kind, ModKind::Combat { what } if *what == t))
}

/// Damage a card deals: attacking, or blocking and fighting back.
pub(crate) fn power(def: &GameDef, i: &CardInstance, attacking: bool) -> i64 {
    let Some(c) = system(def) else {
        return 0;
    };
    let field = if attacking || c.defense.is_empty() {
        &c.attack
    } else {
        &c.defense
    };
    values::number_value(def, i, field).unwrap_or(0).max(0)
}

/// Why a card can't attack now, if it can't.
fn attacker_refused(def: &GameDef, s: &MatchState, i: &CardInstance) -> Option<String> {
    let c = system(def)?;
    if !fights(def, s, c, i, &c.attack) {
        return Some("this card doesn't fight".into());
    }
    if values::restricted(i, Restriction::Attack) {
        return Some("it can't attack".into());
    }
    if i.tapped {
        return Some(format!("it is {}", def.rules.terms.tapped().to_lowercase()));
    }
    if i.used_this_turn.iter().any(|u| u == ATTACKED) {
        return Some("it already attacked this turn".into());
    }
    if !c.at_once
        && !has_trait(i, CombatTrait::AttacksAtOnce)
        && i.arrived.is_some_and(|a| a.turn == s.turn)
    {
        return Some("it arrived this turn".into());
    }
    None
}

/// Whether the attacker can get at a target on the board.
fn reaches(
    def: &GameDef,
    s: &MatchState,
    c: &CombatSystem,
    i: &CardInstance,
    t: &TargetValue,
) -> bool {
    let (Some(b), false) = (&def.rules.board, c.reach.is_anywhere()) else {
        return true;
    };
    let Some(from) = i.place else {
        return false;
    };
    match (&c.reach, t) {
        (Reach::Anywhere, _) => true,
        (Reach::Lane, TargetValue::Card { instance }) => s
            .instances
            .get(instance)
            .and_then(|x| x.place)
            .is_some_and(|p| p.column == from.column),
        (Reach::Lane, TargetValue::Player { player }) => {
            def.rules.combat.blocking
                || !s.instances.values().any(|x| {
                    x.controller == *player && x.place.is_some_and(|p| p.column == from.column)
                })
        }
        (Reach::Within { spaces }, TargetValue::Card { instance }) => s
            .instances
            .get(instance)
            .and_then(|x| x.place)
            .is_some_and(|p| distance(b, from, p) <= *spaces),
        (Reach::Within { spaces }, TargetValue::Player { player }) => {
            let away = if b.is_lanes() {
                from.row
            } else {
                from_edge(b, *player, from)
            };
            away < *spaces
        }
    }
}

/// What a card of the active player can attack now.
pub(crate) fn attack_targets(def: &GameDef, s: &MatchState, id: InstanceId) -> Vec<TargetValue> {
    let (Some(c), Some(i)) = (system(def), s.instances.get(&id)) else {
        return vec![];
    };
    if attacker_refused(def, s, i).is_some() {
        return vec![];
    }
    let rules = &def.rules.combat;
    let mut out = vec![];
    if rules.attack_players {
        out.extend(
            s.players
                .iter()
                .filter(|p| !def.allied(p.index, i.controller) && p.outcome.is_none())
                .map(|p| TargetValue::Player { player: p.index }),
        );
    }
    if rules.attack_cards {
        out.extend(
            s.instances
                .values()
                .filter(|x| !def.allied(x.controller, i.controller) && !x.common)
                .filter(|x| in_play(def, s, x) && (x.face_down || fights(def, s, c, x, &c.health)))
                .filter(|x| {
                    !rules.untargetable_stops_attacks
                        || !values::protected(def, x, Protection::Untargetable, Some(i.controller))
                })
                .map(|x| TargetValue::Card { instance: x.id }),
        );
    }
    out.retain(|t| reaches(def, s, c, i, t));
    out
}

/// Whether the players may attack now at all.
fn attack_refused(def: &GameDef, s: &MatchState, player: usize) -> Option<String> {
    let Some(c) = system(def) else {
        return Some("this game has no combat system".into());
    };
    if let Some(f) = &s.fight {
        return (f.step != FightStep::Attackers || f.player != player)
            .then(|| "the attackers are already chosen".into());
    }
    if !c.phase.is_empty() && def.phase_ids().get(s.phase) != Some(&c.phase) {
        return Some(format!(
            "you can only attack in the {} phase",
            def.phase_name(&c.phase)
        ));
    }
    if c.once && s.players[player].uses.contains_key(ATTACKS_KEY) {
        return Some("you already attacked this turn".into());
    }
    None
}

/// Whether an attacker gets past a blocker because it "can't be blocked"
/// (except by cards with a keyword). With several, a blocker has to be fit
/// for each of them.
pub(crate) fn evades(def: &GameDef, attacker: &CardInstance, blocker: &CardInstance) -> bool {
    attacker.modifiers.iter().any(|m| match &m.kind {
        ModKind::Evasion { unless_keyword } => !unless_keyword
            .as_ref()
            .is_some_and(|k| values::has_keyword(def, blocker, k)),
        _ => false,
    })
}

/// Why `blocker` can't block this attack, if it can't. How many cards
/// already block it is not looked at.
fn block_refused(def: &GameDef, s: &MatchState, b: &CardInstance, a: &Strike) -> Option<String> {
    let c = system(def)?;
    if !def.rules.combat.blocking {
        return Some("there is no blocking in this game".into());
    }
    if !fights(def, s, c, b, &c.health) {
        return Some("this card doesn't fight".into());
    }
    if defender(s, &a.target) != Some(b.controller) {
        return Some("that attack is not against you".into());
    }
    if a.target == (TargetValue::Card { instance: b.id }) {
        return Some("it is the card under attack".into());
    }
    if b.tapped {
        return Some(format!("it is {}", def.rules.terms.tapped().to_lowercase()));
    }
    if values::restricted(b, Restriction::Block) {
        return Some("it can't block".into());
    }
    let attacker = s.instances.get(&a.attacker)?;
    if evades(def, attacker, b) {
        return Some("it can't block that attacker".into());
    }
    if let Some(board) = &def.rules.board {
        let near = match (&c.reach, attacker.place, b.place) {
            (Reach::Anywhere, ..) => true,
            (Reach::Lane, Some(x), Some(y)) => x.column == y.column,
            (Reach::Within { spaces }, Some(x), Some(y)) => distance(board, x, y) <= *spaces,
            _ => false,
        };
        if !near {
            return Some("it is too far away to block that attacker".into());
        }
    }
    None
}

/// The attackers each card of `player` can block now.
pub(crate) fn blocks(
    def: &GameDef,
    s: &MatchState,
    player: usize,
) -> Vec<(InstanceId, Vec<InstanceId>)> {
    let Some(f) = s.fight.as_ref() else {
        return vec![];
    };
    let max = system(def).map(|c| c.max_blockers).unwrap_or(0) as usize;
    s.instances
        .values()
        .filter(|i| i.controller == player)
        .filter_map(|i| {
            let list: Vec<InstanceId> = f
                .attacks
                .iter()
                .filter(|a| {
                    block_refused(def, s, i, a).is_none()
                        && (max == 0 || a.blockers.contains(&i.id) || a.blockers.len() < max)
                })
                .map(|a| a.attacker)
                .collect();
            (!list.is_empty()).then_some((i.id, list))
        })
        .collect()
}

/// The attacks `player` can make now: each card with what it can attack.
pub(crate) fn attacks(
    def: &GameDef,
    s: &MatchState,
    player: usize,
) -> Vec<(InstanceId, Vec<TargetValue>)> {
    if system(def).is_none()
        || player != s.active_player
        || s.choice.is_some()
        || s.priority.is_some()
        || attack_refused(def, s, player).is_some()
    {
        return vec![];
    }
    s.instances
        .values()
        .filter(|i| i.controller == player)
        .map(|i| (i.id, attack_targets(def, s, i.id)))
        .filter(|(_, t)| !t.is_empty())
        .collect()
}

/// The attack as everyone sees it.
pub(crate) fn view(def: &GameDef, s: &MatchState) -> Option<super::view::FightView> {
    let f = s.fight.as_ref()?;
    Some(super::view::FightView {
        player: f.player,
        step: f.step,
        waits_for: waits_for(s),
        attacks: f
            .attacks
            .iter()
            .map(|a| {
                let power = s
                    .instances
                    .get(&a.attacker)
                    .map(|i| power(def, i, true))
                    .unwrap_or(0);
                super::view::StrikeView {
                    attacker: a.attacker,
                    target: a.target,
                    blockers: a.blockers.clone(),
                    blocked: a.blocked,
                    power,
                    split: split_of(def, s, a, power),
                }
            })
            .collect(),
    })
}

/// How an attacker's damage goes to its blockers: the player's split, or
/// enough to destroy each in turn with the rest on the last.
pub(crate) fn split_of(def: &GameDef, s: &MatchState, a: &Strike, total: i64) -> Vec<i64> {
    if a.split.len() == a.blockers.len() && a.split.iter().sum::<i64>() == total {
        return a.split.clone();
    }
    let Some(c) = system(def) else {
        return vec![];
    };
    let lethal = super::effects::lethal_at(def, &c.health);
    let mut left = total;
    let last = a.blockers.len().saturating_sub(1);
    a.blockers
        .iter()
        .enumerate()
        .map(|(k, b)| {
            let needed = s
                .instances
                .get(b)
                .and_then(|i| values::number_value(def, i, &c.health))
                .map(|h| (h - lethal).max(0))
                .unwrap_or(0);
            let n = if k == last { left } else { needed.min(left) };
            left -= n;
            n
        })
        .collect()
}

impl Runner<'_> {
    /// Remember when cards came into play under their controller, for "can't
    /// attack on the turn it arrives".
    pub(crate) fn note_arrivals(&mut self) {
        if system(self.def).is_none() {
            return;
        }
        let turn = self.s.turn;
        let fresh: Vec<InstanceId> = self
            .s
            .instances
            .values()
            .filter(|i| {
                i.arrived.is_none_or(|a| a.player != i.controller) && self.is_play_zone(i.zone)
            })
            .map(|i| i.id)
            .collect();
        for id in fresh {
            if let Some(i) = self.s.instances.get_mut(&id) {
                i.arrived = Some(Arrival {
                    turn,
                    player: i.controller,
                });
            }
        }
    }

    pub(crate) fn attack(
        &mut self,
        player: usize,
        id: InstanceId,
        target: Option<TargetValue>,
    ) -> Result<(), EngineError> {
        self.check_timing(player, Speed::Normal)?;
        if player != self.s.active_player {
            return Err(EngineError::NotYourTurn);
        }
        if let Some(why) = attack_refused(self.def, &self.s, player) {
            return no(why);
        }
        let i = self.instance(id)?;
        if i.controller != player {
            return no("you do not control this card");
        }
        let Some(target) = target else {
            let Some(f) = &mut self.s.fight else {
                return no("this card is not attacking");
            };
            let had = f.attacks.len();
            f.attacks.retain(|a| a.attacker != id);
            if f.attacks.len() == had {
                return no("this card is not attacking");
            }
            if f.attacks.is_empty() {
                self.s.fight = None;
            }
            return Ok(());
        };
        if let Some(why) = attacker_refused(self.def, &self.s, i) {
            return no(format!("{} can't attack: {why}", self.public_name(id)));
        }
        if !attack_targets(self.def, &self.s, id).contains(&target) {
            return no(format!("{} can't attack that", self.public_name(id)));
        }
        let f = self.s.fight.get_or_insert_with(|| Fight {
            player,
            step: FightStep::Attackers,
            attacks: vec![],
            defenders: vec![],
            struck: vec![],
        });
        match f.attacks.iter_mut().find(|a| a.attacker == id) {
            Some(a) => a.target = target,
            None => f.attacks.push(Strike {
                attacker: id,
                target,
                blockers: vec![],
                blocked: false,
                split: vec![],
            }),
        }
        Ok(())
    }

    pub(crate) fn block(
        &mut self,
        player: usize,
        id: InstanceId,
        attacker: Option<InstanceId>,
    ) -> Result<(), EngineError> {
        if self.instance(id)?.controller != player {
            return no("you do not control this card");
        }
        let Some(f) = self
            .s
            .fight
            .as_ref()
            .filter(|f| f.step == FightStep::Blockers && f.defenders.first() == Some(&player))
        else {
            return no("you can't choose blockers now");
        };
        if let Some(attacker) = attacker {
            let Some(a) = f.attacks.iter().find(|a| a.attacker == attacker) else {
                return no("that card is not attacking");
            };
            if let Some(why) = block_refused(self.def, &self.s, &self.s.instances[&id], a) {
                return no(format!("{} can't block: {why}", self.public_name(id)));
            }
            let max = system(self.def).map(|c| c.max_blockers).unwrap_or(0) as usize;
            if max > 0 && !a.blockers.contains(&id) && a.blockers.len() >= max {
                return no(format!(
                    "at most {max} card{} can block one attacker",
                    if max == 1 { "" } else { "s" }
                ));
            }
        } else if !f.attacks.iter().any(|a| a.blockers.contains(&id)) {
            return no("this card is not blocking");
        }
        for a in &mut self.s.fight.as_mut().expect("checked above").attacks {
            if Some(a.attacker) == attacker {
                if !a.blockers.contains(&id) {
                    a.blockers.push(id);
                }
            } else {
                a.blockers.retain(|b| *b != id);
            }
        }
        Ok(())
    }

    pub(crate) fn split_damage(
        &mut self,
        player: usize,
        attacker: InstanceId,
        amounts: &[i64],
    ) -> Result<(), EngineError> {
        let total = self
            .s
            .instances
            .get(&attacker)
            .map(|i| power(self.def, i, true))
            .unwrap_or(0);
        let Some(a) = self
            .s
            .fight
            .as_mut()
            .filter(|f| f.step == FightStep::Split && f.player == player)
            .and_then(|f| f.attacks.iter_mut().find(|a| a.attacker == attacker))
        else {
            return no("there is no damage to split now");
        };
        if amounts.len() != a.blockers.len()
            || amounts.iter().any(|n| *n < 0)
            || amounts.iter().try_fold(0i64, |t, n| t.checked_add(*n)) != Some(total)
        {
            return no(format!(
                "the damage must add up to {total} over {} blockers",
                a.blockers.len()
            ));
        }
        a.split = amounts.to_vec();
        Ok(())
    }

    /// Done with the current step of the attack.
    pub(crate) fn fight_on(&mut self, player: usize) -> Result<(), EngineError> {
        match waits_for(&self.s) {
            None => return no("there is no attack to go on with"),
            Some(p) if p != player => {
                return no(format!("waiting for Player {} to go on", p + 1));
            }
            _ => {}
        }
        let f = self.s.fight.as_ref().expect("an attack is going on");
        match f.step {
            FightStep::Attackers => self.send_attackers(),
            FightStep::Blockers => {
                let mut events = vec![];
                let card = |id: InstanceId| self.s.instances.get(&id).map(|i| i.card_id.clone());
                for a in &f.attacks {
                    if defender(&self.s, &a.target) == Some(player) {
                        events.extend(a.blockers.iter().map(|b| Event::Blocked {
                            attacker: a.attacker,
                            attacker_card_id: card(a.attacker),
                            blocker: *b,
                            blocker_card_id: card(*b),
                        }));
                    }
                }
                let f = self.s.fight.as_mut().expect("an attack is going on");
                for a in &mut f.attacks {
                    a.blocked = !a.blockers.is_empty();
                }
                f.defenders.remove(0);
                if f.defenders.is_empty() {
                    f.step = FightStep::Defended;
                }
                for e in events {
                    self.emit(e);
                }
            }
            _ => self.s.fight.as_mut().expect("an attack is going on").step = FightStep::First,
        }
        Ok(())
    }

    fn send_attackers(&mut self) {
        self.tidy_fight();
        let Some(f) = self.s.fight.as_mut() else {
            return;
        };
        f.step = FightStep::Attacked;
        let (player, attacks) = (f.player, f.attacks.clone());
        let n = self.s.players.len();
        let against: Vec<usize> = attacks
            .iter()
            .filter_map(|a| defender(&self.s, &a.target))
            .collect();
        if let Some(f) = self.s.fight.as_mut() {
            f.defenders = (1..n)
                .map(|k| (player + k) % n)
                .filter(|p| against.contains(p))
                .collect();
        }
        *self.s.players[player]
            .uses
            .entry(ATTACKS_KEY.into())
            .or_insert(0) += 1;
        let taps = system(self.def).is_some_and(|c| c.taps);
        for a in &attacks {
            let Some(i) = self.s.instances.get_mut(&a.attacker) else {
                continue;
            };
            i.used_this_turn.push(ATTACKED.into());
            let stays = has_trait(i, CombatTrait::StaysUntapped);
            if taps && !stays {
                self.set_card_state(a.attacker, CardStateKind::Tapped, true);
            }
        }
        for a in &attacks {
            let card = |id: InstanceId| self.s.instances.get(&id).map(|i| i.card_id.clone());
            let (target, target_player) = match a.target {
                TargetValue::Card { instance } => (Some(instance), None),
                TargetValue::Player { player } => (None, Some(player)),
            };
            let e = Event::Attacked {
                attacker: a.attacker,
                card_id: card(a.attacker),
                controller: player,
                target,
                target_card_id: target.and_then(card),
                target_player,
            };
            self.emit(e);
        }
    }

    /// Take cards out of the attack that are not in it any more: they left
    /// play or changed sides.
    fn tidy_fight(&mut self) {
        let Some(mut f) = self.s.fight.take() else {
            return;
        };
        if self.s.players[f.player].outcome.is_some() || self.s.active_player != f.player {
            return;
        }
        let picking = f.step == FightStep::Attackers;
        f.attacks.retain(|a| {
            let Some(i) = self.s.instances.get(&a.attacker) else {
                return false;
            };
            i.controller == f.player
                && in_play(self.def, &self.s, i)
                && (!picking || attack_targets(self.def, &self.s, a.attacker).contains(&a.target))
        });
        for a in &mut f.attacks {
            let had = a.blockers.len();
            a.blockers.retain(|b| {
                self.s
                    .instances
                    .get(b)
                    .is_some_and(|i| !self.def.allied(i.controller, f.player) && in_play(self.def, &self.s, i))
            });
            if a.blockers.len() != had {
                a.split.clear();
            }
        }
        if !f.attacks.is_empty() {
            self.s.fight = Some(f);
        }
    }

    /// Go on with the attack as far as it goes by itself. False when it
    /// waits for a player.
    pub(crate) fn go_on_fighting(&mut self) -> bool {
        self.tidy_fight();
        let Some(f) = self.s.fight.as_ref() else {
            return true;
        };
        let window = |r: &mut Self| {
            if r.responses_on() {
                let first = r.next_player(r.s.active_player);
                r.open_window(first);
            }
        };
        let step = match f.step {
            FightStep::Attackers | FightStep::Split => return false,
            FightStep::Attacked => {
                self.set_step(FightStep::Blockers);
                window(self);
                return true;
            }
            FightStep::Blockers => {
                let ready = f.defenders.first().is_some_and(|p| {
                    self.s.players[*p].outcome.is_none()
                        && !blocks(self.def, &self.s, *p).is_empty()
                });
                if ready {
                    return false;
                }
                let f = self.s.fight.as_mut().expect("an attack is going on");
                if !f.defenders.is_empty() {
                    f.defenders.remove(0);
                }
                if !f.defenders.is_empty() {
                    return true;
                }
                FightStep::Defended
            }
            FightStep::Defended => {
                let split = f.attacks.iter().any(|a| {
                    a.blockers.len() > 1
                        && self
                            .s
                            .instances
                            .get(&a.attacker)
                            .is_some_and(|i| power(self.def, i, true) > 0)
                });
                self.set_step(if split {
                    FightStep::Split
                } else {
                    FightStep::First
                });
                window(self);
                return true;
            }
            FightStep::First => {
                self.deal_damage(true);
                FightStep::Damage
            }
            FightStep::Damage => {
                self.deal_damage(false);
                self.s.fight = None;
                return true;
            }
        };
        self.set_step(step);
        true
    }

    fn set_step(&mut self, step: FightStep) {
        if let Some(f) = self.s.fight.as_mut() {
            f.step = step;
        }
    }

    /// All damage of one round, dealt at the same time.
    fn deal_damage(&mut self, first: bool) {
        let (Some(c), Some(f)) = (system(self.def).cloned(), self.s.fight.clone()) else {
            return;
        };
        let strikes = |id: InstanceId| {
            self.s.instances.get(&id).is_some_and(|i| {
                in_play(self.def, &self.s, i) && {
                    let twice = has_trait(i, CombatTrait::DoubleStrike);
                    if first {
                        twice || has_trait(i, CombatTrait::FirstStrike)
                    } else {
                        twice || !f.struck.contains(&id)
                    }
                }
            })
        };
        let amount = |id: InstanceId, attacking: bool| {
            self.s
                .instances
                .get(&id)
                .map(|i| power(self.def, i, attacking))
                .unwrap_or(0)
        };
        // Who hits what, for how much, and whether damage past lethal goes on.
        let mut hits: Vec<(InstanceId, TargetValue, i64, bool)> = vec![];
        let mut struck = vec![];
        for a in &f.attacks {
            let there = match &a.target {
                TargetValue::Player { player } => self.s.players[*player].outcome.is_none(),
                TargetValue::Card { instance } => self
                    .s
                    .instances
                    .get(instance)
                    .is_some_and(|i| !self.def.allied(i.controller, f.player) && in_play(self.def, &self.s, i)),
            };
            if strikes(a.attacker) {
                struck.push(a.attacker);
                let total = amount(a.attacker, true);
                let through = c.excess
                    || self.s.instances[&a.attacker]
                        .modifiers
                        .iter()
                        .any(|m| matches!(m.kind, ModKind::Trample { .. }));
                if !a.blockers.is_empty() {
                    for (b, n) in a.blockers.iter().zip(split_of(self.def, &self.s, a, total)) {
                        hits.push((a.attacker, TargetValue::Card { instance: *b }, n, true));
                    }
                } else if there && (!a.blocked || through) {
                    hits.push((a.attacker, a.target, total, true));
                }
            }
            let mut back = a.blockers.clone();
            if let (TargetValue::Card { instance }, false, true, true) =
                (&a.target, a.blocked, c.fight_back, there)
            {
                // A card turned face down doesn't fight.
                if !self.s.instances[instance].face_down {
                    back.push(*instance);
                }
            }
            for b in back {
                if strikes(b) {
                    if !struck.contains(&b) {
                        struck.push(b);
                    }
                    let at = TargetValue::Card {
                        instance: a.attacker,
                    };
                    hits.push((b, at, amount(b, false), false));
                }
            }
        }
        if first {
            if let Some(f) = self.s.fight.as_mut() {
                f.struck = struck;
            }
        }
        for (source, target, n, attacking) in hits {
            if n <= 0 {
                continue;
            }
            let Some(controller) = self.s.instances.get(&source).map(|i| i.controller) else {
                continue;
            };
            let mut p: Map<String, Value> = Map::new();
            p.insert("amount".into(), json!(n));
            p.insert("field".into(), json!(c.health));
            p.insert("resource".into(), json!(c.resource));
            p.insert("excessToController".into(), json!(attacking && c.excess));
            p.insert("noExcess".into(), json!(!attacking));
            let ex = Exec {
                controller,
                source: Some(source),
                ..Exec::default()
            };
            self.run_effect("cardforge.damage", &p, &[target], &ex);
        }
    }
}
