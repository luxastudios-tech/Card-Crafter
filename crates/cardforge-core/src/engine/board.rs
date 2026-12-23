//! Starting a match from a scenario's board, and saving a board as one.

use super::*;
use crate::setup::scenario::{ScenarioCard, ScenarioData, ScenarioPlayer, ScenarioSnapshot};
use std::collections::HashMap;

/// Whether the scenario puts `player`'s leader on the board itself.
pub(super) fn places_leader(setup: &MatchSetup, player: usize) -> bool {
    setup
        .board
        .as_ref()
        .is_some_and(|b| b.data.cards.iter().any(|c| c.leader && c.owner() == player))
}

/// Whether the board fits the game as it is now. Items the game no longer
/// has are named, so the creator knows what to change.
pub(super) fn check(def: &GameDef, d: &ScenarioData) -> Result<(), String> {
    crate::setup::scenario::validate(d).map_err(|e| format!("the scenario cannot be used: {e}"))?;
    let players = def.rules.players as usize;
    let used = d
        .cards
        .iter()
        .flat_map(|c| [c.player, c.owner(), c.controller()])
        .chain([d.active_player])
        .max()
        .unwrap_or(0);
    if used >= players {
        return Err(format!(
            "the scenario uses player {}, but this game is for {players} player{}",
            used + 1,
            if players == 1 { "" } else { "s" }
        ));
    }
    if let Some(p) = &d.phase {
        if !def.phase_ids().contains(p) {
            return Err(format!(
                "the scenario starts in a phase this game does not have ({p})"
            ));
        }
    }
    let mut missing = 0;
    for c in &d.cards {
        if def.zone(&c.zone).is_none() {
            return Err(format!(
                "the scenario uses a zone this game does not have ({})",
                c.zone
            ));
        }
        match def.cards.get(&c.card_id) {
            None => missing += 1,
            Some(card) if !def.card_types.contains_key(&card.card_type_id) => {
                return Err(format!(
                    "card \"{}\" has a card type that no longer exists",
                    card.name
                ))
            }
            Some(_) => {}
        }
    }
    if missing > 0 {
        return Err(format!(
            "{missing} card{} in the scenario no longer exist{} in the game; open the scenario and remove or replace {}",
            if missing == 1 { "" } else { "s" },
            if missing == 1 { "s" } else { "" },
            if missing == 1 { "it" } else { "them" }
        ));
    }
    Ok(())
}

/// Rewrite the cards a change names with `ids`. `None` when it hangs on a
/// card that is not there.
fn remap(
    until: &Until,
    origin: &ModOrigin,
    card: &dyn Fn(InstanceId) -> Option<(InstanceId, usize)>,
) -> Option<(Until, ModOrigin)> {
    let until = match until {
        Until::WhileSourceIn { source, .. } => {
            let (source, zone) = card(*source)?;
            Until::WhileSourceIn { source, zone }
        }
        u => u.clone(),
    };
    let origin = match origin {
        ModOrigin::Effect { source } => ModOrigin::Effect {
            source: source.and_then(card).map(|(id, _)| id),
        },
        // Recomputed from the cards on the board.
        ModOrigin::Ongoing { .. } => return None,
    };
    Some((until, origin))
}

/// What a card remembers, with the cards it names found on this board.
/// Cards that are not there are forgotten.
fn recall(m: &Remembered, card: &dyn Fn(InstanceId) -> Option<(InstanceId, usize)>) -> Remembered {
    let Remembered::Targets { list, cards } = m else {
        return m.clone();
    };
    let list = list.iter().filter_map(|t| match t {
        TargetValue::Card { instance } => Some(TargetValue::Card {
            instance: card(*instance)?.0,
        }),
        t => Some(*t),
    });
    Remembered::Targets {
        list: list.collect(),
        cards: cards.clone(),
    }
}

impl Runner<'_> {
    /// Put the board in place and start in its turn and phase. The decks
    /// are already in their zones, shuffled.
    pub(super) fn start_from_board(
        &mut self,
        board: &ScenarioSnapshot,
        setup: &MatchSetup,
    ) -> Result<(), EngineError> {
        let d = &board.data;
        let players = self.s.players.len();
        self.s.active_player = d.active_player;
        // The seat order fits the turn number: turn 1 was the first player's.
        let back = (d.turn as usize - 1) % players;
        self.s.first_player = (d.active_player + players - back) % players;
        self.s.turn = d.turn;
        self.emit(Event::MatchStarted {
            first_player: self.s.first_player,
        });

        let mut ids: HashMap<u32, InstanceId> = HashMap::new();
        // The next free place in each zone, so the first card ends on top
        // and the deck stays below.
        let mut next: HashMap<usize, usize> = HashMap::new();
        let mut placed: Vec<(usize, InstanceId)> = vec![];
        let mut taken = std::collections::HashSet::new();
        for (n, c) in d.cards.iter().enumerate() {
            let zone = self.player_zone(&c.zone, c.player)?;
            let zone_owner = self.s.zones[zone].owner;
            let in_play = self.is_play_zone(zone);
            for _ in 0..c.copies {
                let id = match (d.numbers, c.key) {
                    (Some(_), Some(k)) => k,
                    _ => self.s.next_instance,
                };
                self.s.next_instance = self.s.next_instance.max(id.saturating_add(1));
                let mut card = placed_card(c, id, zone);
                if let Some(to) = c
                    .place
                    .filter(|to| spaces::is_space(self.def, zone_owner, *to) && taken.insert(*to))
                {
                    card.place = Some(to);
                }
                card.arrived = fight::system(self.def)
                    .filter(|_| in_play)
                    .map(|_| Arrival {
                        turn: if c.just_arrived { d.turn } else { 0 },
                        player: card.controller,
                    });
                if card.common || markets::is_market_zone(self.def, &c.zone) {
                    card.common = true;
                    (card.owner, card.controller) = (0, 0);
                }
                self.s.instances.insert(id, card);
                let at = next.entry(zone).or_default();
                self.s.zones[zone].cards.insert(*at, id);
                *at += 1;
                if c.leader {
                    self.s.leaders[c.owner()] = Some(id);
                }
                if let Some(k) = c.key {
                    ids.insert(k, id);
                }
                placed.push((n, id));
            }
        }
        self.place_boons(setup);
        if let Some(n) = d.numbers {
            self.s.next_instance = self.s.next_instance.max(n.instance);
            self.s.next_id = self.s.next_id.max(n.id);
        }
        // A market nothing was placed in opens as usual. A board kept to
        // go on from has its markets as they were, sold out or not.
        if d.numbers.is_none() {
            let used = |zone: &str| d.cards.iter().any(|c| c.zone == zone);
            self.open_markets(|m| !used(&m.row) && !used(&m.deck));
        }
        for (state, value) in &d.states {
            if let Some(def) = states::find(self.def, state) {
                self.s.states.insert(state.clone(), def.fit(*value));
            }
        }
        if d.numbers.is_some() {
            self.s.scheduled = d.scheduled.clone();
        }
        // Attached cards sit in their host's zone, whatever theirs says.
        for (n, id) in &placed {
            let mut host = d.cards[*n].attached_to;
            let Some(first) = host.and_then(|k| ids.get(&k).copied()) else {
                continue;
            };
            let mut root = first;
            while let Some(k) = host {
                let Some(h) = ids.get(&k).copied() else { break };
                root = h;
                host = d
                    .cards
                    .iter()
                    .find(|c| c.key == Some(k))
                    .and_then(|c| c.attached_to);
            }
            let to = self.s.instances[&root].zone;
            let from = self.s.instances[id].zone;
            if from != to {
                self.s.zones[from].cards.retain(|x| x != id);
                self.s.zones[to].cards.push(*id);
            }
            let i = self.s.instances.get_mut(id).expect("placed above");
            i.zone = to;
            i.attached_to = Some(first);
        }
        let at = |k: InstanceId| {
            let id = *ids.get(&k)?;
            Some((id, self.s.instances[&id].zone))
        };
        let changes: Vec<(InstanceId, Vec<Modifier>)> = placed
            .iter()
            .map(|(n, id)| {
                let list = d.cards[*n].changes.iter().filter_map(|m| {
                    let (until, origin) = remap(&m.until, &m.origin, &at)?;
                    Some(Modifier {
                        id: m.id,
                        kind: m.kind.clone(),
                        until,
                        origin,
                    })
                });
                (*id, list.collect())
            })
            .collect();
        let memories: Vec<(InstanceId, BTreeMap<String, Remembered>)> = placed
            .iter()
            .map(|(n, id)| {
                let of = d.cards[*n].memory.iter();
                (*id, of.map(|(k, m)| (k.clone(), recall(m, &at))).collect())
            })
            .collect();
        let of_players: Vec<_> = d
            .players
            .iter()
            .map(|p| {
                let costs: Vec<PlayerCostChange> = p
                    .cost_changes
                    .iter()
                    .filter_map(|c| {
                        let (until, origin) = remap(&c.until, &c.origin, &at)?;
                        Some(PlayerCostChange {
                            until,
                            origin,
                            ..c.clone()
                        })
                    })
                    .collect();
                let instead: Vec<PlayerReplacement> = p
                    .replacements
                    .iter()
                    .filter_map(|c| {
                        let (until, origin) = remap(&c.until, &c.origin, &at)?;
                        Some(PlayerReplacement {
                            until,
                            origin,
                            ..c.clone()
                        })
                    })
                    .collect();
                (costs, instead)
            })
            .collect();
        // New changes get ids above the ones brought along.
        let highest = changes
            .iter()
            .flat_map(|(_, l)| l.iter().map(|m| m.id))
            .chain(of_players.iter().flat_map(|(a, b)| {
                a.iter()
                    .map(|m| m.id)
                    .chain(b.iter().map(|m| m.id))
                    .collect::<Vec<_>>()
            }))
            .max();
        if let Some(h) = highest {
            self.s.next_id = self.s.next_id.max(h.saturating_add(1));
        }
        for (id, memory) in memories {
            if let Some(i) = self.s.instances.get_mut(&id) {
                i.memory = memory;
            }
        }
        for (id, list) in changes {
            if let Some(i) = self.s.instances.get_mut(&id) {
                i.modifiers = list;
            }
        }

        self.apply_leader_resources();
        self.bosses_on_board(d);
        for ((p, sp), (costs, instead)) in
            d.players.iter().take(players).enumerate().zip(of_players)
        {
            for (r, n) in &sp.resources {
                if let Some(res) = self.def.resource(r) {
                    let v = clamp(
                        &player_resource(self.def, &self.s, p, &res.data, &res.id),
                        *n,
                    );
                    self.s.players[p].resources.insert(r.clone(), v);
                }
            }
            for (e, n) in &sp.pools {
                if self.s.players[p].pools.contains_key(e) {
                    let max = self.def.pool_settings(e).and_then(|x| x.max);
                    let v = max.map_or((*n).max(0), |m| (*n).clamp(0, m.max(0)));
                    self.s.players[p].pools.insert(e.clone(), v);
                }
            }
            let pl = &mut self.s.players[p];
            pl.plays_this_turn = sp.plays_this_turn.clone();
            pl.uses = sp.uses.clone();
            pl.cost_changes = costs;
            pl.replacements = instead;
        }
        // What a team shares follows the first member the board says it for.
        for (p, sp) in d.players.iter().take(players).enumerate().rev() {
            for r in sp.resources.keys() {
                self.share(p, r);
            }
        }
        self.s.turn_draws = d.players.get(d.active_player).map_or(0, |p| p.turn_draws);
        self.s.scratch = d.scratch.clone();
        self.note(match board.name.trim() {
            "" => "The match starts from a board set up by hand.".to_string(),
            n => format!("The match starts from the scenario \"{n}\"."),
        });
        for (p, sp) in d.players.iter().take(players).enumerate() {
            let deck = self.player_zone(&self.def.deck_zone.clone(), p)?;
            let n = (sp.draw as usize).min(self.s.zones[deck].cards.len());
            self.draw(p, n as u32, MoveCause::Setup);
        }
        self.start_teams(d);
        // What a player brings from earlier fights counts on top of the board;
        // one kept from the middle of a match has it already.
        if d.numbers.is_none() {
            for (p, seat) in setup.seats.iter().enumerate().take(players) {
                for (r, n) in &seat.start {
                    self.set_resource(p, r, *n);
                }
                if seat.has_upgrades() {
                    self.start_extras(p);
                }
            }
        }
        match &d.phase {
            None => {
                // Nothing so far sets anything off; the turn's start does.
                self.s.scanned = self.s.log.len();
                self.s.turn = d.turn - 1;
                self.start_turn(d.active_player);
            }
            Some(phase) => {
                self.emit(Event::TurnStarted {
                    player: d.active_player,
                    turn: d.turn,
                });
                self.s.phase = self
                    .def
                    .phase_ids()
                    .iter()
                    .position(|p| p == phase)
                    .unwrap_or(0);
                self.emit(Event::PhaseStarted {
                    player: d.active_player,
                    phase: phase.clone(),
                });
                if !d.secret_done {
                    self.start_secret();
                }
                self.s.scanned = self.s.log.len();
            }
        }
        Ok(())
    }
}

fn placed_card(c: &ScenarioCard, id: InstanceId, zone: usize) -> CardInstance {
    CardInstance {
        id,
        card_id: c.card_id.clone(),
        owner: c.owner(),
        controller: c.controller(),
        zone,
        overrides: c
            .values
            .iter()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        modifiers: vec![],
        counters: c.counters.clone(),
        attached_to: None,
        used_this_turn: c.used.clone(),
        token: c.token,
        tapped: c.tapped,
        face_down: c.face_down,
        copied_from: c.copied_from.clone(),
        x: c.x,
        control_base: c.control_base,
        replace_pick: None,
        left_play: false,
        from_secondary: c.from_secondary,
        common: c.common,
        memory: Default::default(),
        place: None,
        arrived: None,
    }
}

/// The board as a scenario that starts exactly here. Refused while
/// something is waiting (a choice, a response, an ability), because a
/// scenario starts at a quiet moment.
pub fn capture(def: &GameDef, s: &MatchState) -> Result<ScenarioData, String> {
    if !s.scheduled.is_empty() {
        return Err(
            "an ability still has something to do later; save the board once that has happened"
                .into(),
        );
    }
    let mut d = capture_numbered(def, s)?;
    d.numbers = None;
    d.bosses.clear();
    tidy_keys(&mut d.cards, s);
    crate::setup::scenario::validate(&d)?;
    Ok(d)
}

/// Like [`capture`], with every card keeping its number, so commands of the
/// match can go on from it.
pub(super) fn capture_numbered(def: &GameDef, s: &MatchState) -> Result<ScenarioData, String> {
    if s.mulligan.is_some() {
        return Err("finish the opening hands first, then save the board".into());
    }
    if s.secret.is_some() {
        return Err("finish placing cards first, then save the board".into());
    }
    if s.choice.is_some()
        || s.priority.is_some()
        || s.building.is_some()
        || s.fight.is_some()
        || !s.stack.is_empty()
        || !s.pending_triggers.is_empty()
    {
        return Err(
            "finish what is waiting (a choice, a response, an attack or an ability) first, then save the board"
                .into(),
        );
    }
    let effect_only = |o: &ModOrigin| !matches!(o, ModOrigin::Ongoing { .. });
    let mut cards = vec![];
    for z in &s.zones {
        for id in &z.cards {
            let Some(i) = s.instances.get(id) else {
                continue;
            };
            // Upgrades come with the seats, not with the board.
            if i.left_play || is_boon(s, i) {
                continue;
            }
            let player = z.owner.unwrap_or(i.owner);
            let mut c = ScenarioCard::new(i.card_id.clone(), player, z.zone_id.clone());
            c.key = Some(i.id);
            c.attached_to = i.attached_to.filter(|h| s.instances.contains_key(h));
            c.owner = (i.owner != player).then_some(i.owner);
            c.controller = (i.controller != player).then_some(i.controller);
            c.leader = s.leaders.get(i.owner).copied().flatten() == Some(i.id);
            c.tapped = i.tapped;
            c.face_down = i.face_down;
            c.counters = i
                .counters
                .iter()
                .filter(|(_, n)| **n != 0)
                .map(|(k, n)| (k.clone(), *n))
                .collect();
            c.values = i.overrides.clone();
            c.x = i.x;
            c.token = i.token;
            c.changes = i
                .modifiers
                .iter()
                .filter(|m| effect_only(&m.origin))
                .cloned()
                .collect();
            c.used = i.used_this_turn.clone();
            c.copied_from = i.copied_from.clone();
            c.control_base = i.control_base;
            c.from_secondary = i.from_secondary;
            c.common = i.common;
            c.memory = i.memory.clone();
            c.place = i.place;
            c.just_arrived = i.arrived.is_some_and(|a| a.turn == s.turn.max(1));
            cards.push(c);
        }
    }
    let d = ScenarioData {
        description: String::new(),
        turn: s.turn.max(1),
        active_player: s.active_player,
        phase: def.phase_ids().get(s.phase).cloned(),
        players: s
            .players
            .iter()
            .map(|p| ScenarioPlayer {
                resources: p.resources.clone(),
                pools: p.pools.clone(),
                deck_id: None,
                draw: 0,
                plays_this_turn: p.plays_this_turn.clone(),
                uses: p.uses.clone(),
                cost_changes: p
                    .cost_changes
                    .iter()
                    .filter(|m| effect_only(&m.origin))
                    .cloned()
                    .collect(),
                replacements: p
                    .replacements
                    .iter()
                    .filter(|m| effect_only(&m.origin))
                    .cloned()
                    .collect(),
                turn_draws: if p.index == s.active_player {
                    s.turn_draws
                } else {
                    0
                },
            })
            .collect(),
        cards,
        scratch: s.scratch.clone(),
        states: s.states.clone(),
        scheduled: s.scheduled.clone(),
        bosses: s.bosses.clone(),
        teams: s.teams.clone(),
        secret_done: secret::phase(def, s).is_some(),
        numbers: Some(crate::setup::scenario::Numbers {
            instance: s.next_instance,
            id: s.next_id,
        }),
        puzzle: None,
        tutorial: None,
    };
    crate::setup::scenario::validate(&d)?;
    Ok(d)
}

/// Keep only the keys something refers to, and join identical neighbours
/// (a deck of 40 is easier to read and edit that way).
fn tidy_keys(cards: &mut Vec<ScenarioCard>, s: &MatchState) {
    let mut named: std::collections::HashSet<u32> =
        cards.iter().filter_map(|c| c.attached_to).collect();
    let mut note = |until: &Until, origin: &ModOrigin| {
        if let Until::WhileSourceIn { source, .. } = until {
            named.insert(*source);
        }
        if let ModOrigin::Effect { source: Some(x) } = origin {
            named.insert(*x);
        }
    };
    for m in cards.iter().flat_map(|c| &c.changes) {
        note(&m.until, &m.origin);
    }
    for p in &s.players {
        p.cost_changes
            .iter()
            .for_each(|m| note(&m.until, &m.origin));
        p.replacements
            .iter()
            .for_each(|m| note(&m.until, &m.origin));
    }
    for m in cards.iter().flat_map(|c| c.memory.values()) {
        if let Remembered::Targets { list, .. } = m {
            named.extend(list.iter().filter_map(|t| match t {
                TargetValue::Card { instance } => Some(*instance),
                TargetValue::Player { .. } => None,
            }));
        }
    }
    let mut out: Vec<ScenarioCard> = vec![];
    for mut c in cards.drain(..) {
        if c.key.is_some_and(|k| !named.contains(&k)) {
            c.key = None;
        }
        if let Some(last) = out.last_mut() {
            if c.key.is_none() && !c.leader && c.attached_to.is_none() && {
                c.copies = last.copies;
                *last == c
            } {
                last.copies += 1;
                continue;
            }
            c.copies = 1;
        }
        out.push(c);
    }
    *cards = out;
}
