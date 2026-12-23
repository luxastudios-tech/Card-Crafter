//! Talk lines: a creator-made opponent's lines at the table. Each rule
//! listens for something in the match log ("a Fire card of mine is
//! destroyed") and may say one of its lines. It hears only what its seat
//! may see (the log as that player's view shows it), never changes the
//! match, and picks lines from the match seed, so the same match always
//! says the same things.

use super::def::GameDef;
use super::types::*;
use super::view::redact;
use crate::setup::model::ZoneRole;
use crate::setup::opponents::{OpponentSnapshot, TalkRule, TalkTrigger, TalkWho};
use serde::Serialize;
use std::collections::HashSet;

/// One thing a computer opponent said.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TalkLine {
    pub player: usize,
    /// The opponent's name.
    pub name: String,
    pub text: String,
    pub turn: u32,
    /// The log line it answers (lines show after it in the log).
    pub seq: u32,
}

/// Listens to a match for one computer seat.
#[derive(Debug, Clone)]
pub struct Talker {
    player: usize,
    name: String,
    rules: Vec<TalkRule>,
    /// For each rule with a card filter: the cards it means.
    cards: Vec<Option<HashSet<String>>>,
    /// What a boss says when each of its phases begins (may be empty).
    phases: Vec<String>,
    seed: u64,
    /// The last log line heard.
    seen: u32,
    /// The turn each rule last spoke.
    last: Vec<Option<u32>>,
    /// The match's end was heard (it speaks about it once).
    ended: bool,
}

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Talker {
    /// `None` for an opponent without talk lines.
    pub fn new(def: &GameDef, player: usize, o: &OpponentSnapshot, seed: u64) -> Option<Talker> {
        let rules: Vec<TalkRule> = o
            .data
            .talk
            .iter()
            .filter(|r| r.lines.iter().any(|l| !l.trim().is_empty()))
            .cloned()
            .collect();
        let phases: Vec<String> = o
            .data
            .boss
            .iter()
            .flat_map(|b| b.phases.iter().map(|p| p.line.trim().to_string()))
            .collect();
        if rules.is_empty() && phases.iter().all(String::is_empty) {
            return None;
        }
        let cards = rules
            .iter()
            .map(|r| match &r.when {
                TalkTrigger::CardPlayed { cards, .. }
                | TalkTrigger::CardDestroyed { cards, .. }
                | TalkTrigger::CardMoved { cards, .. }
                    if !cards.is_empty() =>
                {
                    Some(super::ai::matching_cards(def, cards))
                }
                _ => None,
            })
            .collect();
        Some(Talker {
            player,
            name: o.name.clone(),
            last: vec![None; rules.len()],
            rules,
            cards,
            phases,
            seed: mix(seed ^ ((player as u64 + 1) << 48)),
            seen: 0,
            ended: false,
        })
    }

    pub fn player(&self) -> usize {
        self.player
    }

    /// Hear the log lines added since the last call, up to line `upto`
    /// (one command's lines), and say at most one line for them.
    pub fn hear(&mut self, def: &GameDef, s: &MatchState, upto: u32) -> Option<TalkLine> {
        let me = self.player;
        let mut said = None;
        let from = self.seen;
        for e in s.log.iter().filter(|e| e.seq > from && e.seq <= upto) {
            self.seen = e.seq;
            // A new phase matters more than what else happened.
            if let Event::BossPhase { player, phase } = &e.event {
                let line = self.phases.get(*phase).filter(|l| !l.is_empty());
                if let Some(text) = line.filter(|_| *player == me) {
                    said = Some(TalkLine {
                        player: me,
                        name: self.name.clone(),
                        text: text.clone(),
                        turn: e.turn,
                        seq: e.seq,
                    });
                    continue;
                }
            }
            if said.is_some() {
                continue;
            }
            let ev = redact(def, s, &e.event, super::Viewer::Player(me));
            let end = match &ev {
                Event::PlayerWon { player, .. } if *player == me => Some(true),
                Event::PlayerLost { player, .. } if *player == me => Some(false),
                Event::MatchEnded { winners, .. } if !winners.is_empty() => {
                    Some(winners.contains(&me))
                }
                _ => None,
            };
            if end.is_some() {
                if self.ended {
                    continue;
                }
                self.ended = true;
            }
            for i in 0..self.rules.len() {
                if !self.fires(def, s, i, &ev, end) {
                    continue;
                }
                let rule = &self.rules[i];
                if let Some(t) = self.last[i] {
                    if rule.cooldown_turns > 0 && e.turn < t + rule.cooldown_turns {
                        continue;
                    }
                }
                let roll = mix(self.seed ^ ((i as u64) << 32) ^ u64::from(e.seq));
                if (roll >> 11) as f64 / (1u64 << 53) as f64 >= rule.chance {
                    continue;
                }
                let lines: Vec<&String> =
                    rule.lines.iter().filter(|l| !l.trim().is_empty()).collect();
                let pick = (mix(roll) % lines.len() as u64) as usize;
                self.last[i] = Some(e.turn);
                said = Some(TalkLine {
                    player: me,
                    name: self.name.clone(),
                    text: lines[pick].trim().to_string(),
                    turn: e.turn,
                    seq: e.seq,
                });
                break;
            }
        }
        said
    }

    fn fires(
        &self,
        def: &GameDef,
        s: &MatchState,
        i: usize,
        ev: &Event,
        end: Option<bool>,
    ) -> bool {
        let me = self.player;
        let who = |w: TalkWho, q: Option<usize>| match w {
            TalkWho::Anyone => true,
            TalkWho::Me => q == Some(me),
            TalkWho::Opponent => q.is_some_and(|q| !def.allied(q, me)),
        };
        let card_ok = |card: &Option<String>| match &self.cards[i] {
            None => true,
            Some(set) => card.as_ref().is_some_and(|c| set.contains(c)),
        };
        let controller = |inst: &Option<InstanceId>, fallback: Option<usize>| {
            inst.and_then(|i| s.instances.get(&i))
                .map(|c| c.controller)
                .or(fallback)
        };
        let role = |z: &ZoneRef| def.zone(&z.zone).map(|z| z.role);
        match (&self.rules[i].when, ev) {
            (TalkTrigger::MatchStarts, Event::MatchStarted { .. }) => true,
            (TalkTrigger::TurnStarts, Event::TurnStarted { player, .. }) => *player == me,
            (TalkTrigger::Wins, _) => end == Some(true),
            (TalkTrigger::Loses, _) => end == Some(false),
            (
                TalkTrigger::CardPlayed { whose, .. },
                Event::CardPlayed {
                    card_id, player, ..
                },
            ) => card_id.is_some() && card_ok(card_id) && who(*whose, Some(*player)),
            (
                TalkTrigger::CardDestroyed { whose, .. },
                Event::CardMoved {
                    instance,
                    card_id,
                    from,
                    to,
                    ..
                },
            ) => {
                card_id.is_some()
                    && role(from) == Some(ZoneRole::Play)
                    && role(to) == Some(ZoneRole::Discard)
                    && card_ok(card_id)
                    && who(*whose, controller(instance, from.owner))
            }
            (
                TalkTrigger::CardMoved { zone_id, whose, .. },
                Event::CardMoved {
                    instance,
                    card_id,
                    to,
                    ..
                },
            ) => {
                card_id.is_some()
                    && to.zone == *zone_id
                    && card_ok(card_id)
                    && who(*whose, controller(instance, to.owner))
            }
            (
                TalkTrigger::StatCrosses {
                    resource_id,
                    whose,
                    value,
                    below,
                },
                Event::ResourceChanged {
                    player,
                    resource,
                    from,
                    to,
                },
            ) => {
                resource == resource_id
                    && def
                        .owners_of(resource, *player, s.players.len())
                        .into_iter()
                        .any(|p| who(*whose, Some(p)))
                    && if *below {
                        *from > *value && *to <= *value
                    } else {
                        *from < *value && *to >= *value
                    }
            }
            _ => false,
        }
    }
}
