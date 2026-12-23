//! The recap of a finished match: what happened turn by turn, how each
//! resource went, when the match turned, and which cards did the most.
//!
//! Like the loss report, it is worked out after the match by playing the
//! record again and reading its log; nothing is kept while playing. A match
//! that is still on has no recap, so it never shows hidden cards.

use super::ai::{AiLevel, AiPlayer};
use super::bench::Bench;
use super::types::{Event, InstanceId, LogEntry, MatchState, MoveCause};
use super::{Game, GameDef, MatchRecord, Status};
use crate::error::{CoreError, CoreResult};
use crate::setup::model::{WinCondition, ZoneRole};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Most cards listed under "did the most".
const TOP_CARDS: usize = 6;
/// The smallest swing (in cards of advantage) called a turning point.
const SWING: f64 = 1.0;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recap {
    pub players: Vec<String>,
    pub winners: Vec<usize>,
    pub reason: String,
    pub turns: u32,
    /// How each resource went, those that decide the match first.
    pub charts: Vec<ResourceChart>,
    pub turning: Option<TurningPoint>,
    pub timeline: Vec<RecapTurn>,
    /// Cards that did the most, best first.
    pub cards: Vec<RecapCard>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceChart {
    pub id: String,
    pub name: String,
    /// Winning or losing depends on it.
    pub decides: bool,
    /// Per player: the amount at the start, then at the end of each turn.
    pub players: Vec<Vec<i64>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurningPoint {
    /// The first and last turn of it.
    pub from_turn: u32,
    pub to_turn: u32,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapTurn {
    pub turn: u32,
    pub player: usize,
    /// Commands played when the turn was over, to look back at it.
    pub step: usize,
    /// What happened, in words.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapCard {
    pub card_id: String,
    pub name: String,
    pub player: usize,
    /// What it did, such as "6 damage to players, 2 cards defeated".
    pub text: String,
}

/// Everything needed to work out a recap away from the running match.
pub struct RecapJob {
    def: Arc<GameDef>,
    record: MatchRecord,
}

impl Bench {
    /// Prepare the recap of a finished match.
    pub fn recap_job(&self) -> CoreResult<RecapJob> {
        if self.game().state().status == Status::Playing {
            return Err(CoreError::Validation(
                "a match has a recap once it is over".into(),
            ));
        }
        Ok(RecapJob {
            def: self.game().shared_def(),
            record: self.game().record().clone(),
        })
    }
}

impl RecapJob {
    pub fn run(self) -> CoreResult<Recap> {
        recap(self.def, &self.record)
            .ok_or_else(|| CoreError::Validation("this match cannot be played again".into()))
    }
}

/// The resources winning or losing depends on.
fn deciding(def: &GameDef) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for w in &def.rules.win_conditions {
        let id = match w {
            WinCondition::ResourceAtOrBelow { resource_id, .. }
            | WinCondition::ResourceAtOrAbove { resource_id, .. } => resource_id,
            WinCondition::TurnLimit {
                resource_id: Some(id),
                ..
            } => id,
            _ => continue,
        };
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

fn recap(def: Arc<GameDef>, record: &MatchRecord) -> Option<Recap> {
    let setup = &record.setup;
    let mut g = Game::new(def.clone(), setup.clone()).ok()?;
    let count = g.state().players.len();
    let decks = setup.cards_by_player();
    let judges: Vec<AiPlayer> = (0..count)
        .map(|p| AiPlayer::new(&def, p, AiLevel::Normal, &decks))
        .collect();
    // The round of every turn, and each player's standing at its end.
    let mut standing: BTreeMap<u32, (u32, Vec<f64>)> = BTreeMap::new();
    // Commands played when each turn was over.
    let mut steps: BTreeMap<u32, usize> = BTreeMap::new();
    let mut note = |s: &MatchState, step: usize| {
        steps.insert(s.turn, step);
        if s.status == Status::Playing {
            let of = judges.iter().map(|j| j.assess(&def, s)).collect();
            standing.insert(s.turn, (super::teams::round(s), of));
        }
    };
    for (i, c) in record.commands.iter().enumerate() {
        let turn = g.state().turn;
        // Judging is the slow part: only a turn's last board counts.
        let before = g.state().clone();
        g.apply(c.player, c.command.clone()).ok()?;
        if g.state().turn != turn {
            note(&before, i);
        }
    }
    note(g.state(), record.commands.len());

    let s = g.state();
    let Status::Finished { winners, reason } = &s.status else {
        return None;
    };
    let players: Vec<String> = (0..count)
        .map(|p| {
            setup
                .seats
                .get(p)
                .map(|x| x.name.trim().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("Player {}", p + 1))
        })
        .collect();
    let main = deciding(&def);
    let finals: Vec<BTreeMap<String, i64>> =
        s.players.iter().map(|p| p.resources.clone()).collect();
    let timeline = timeline(&def, &s.log, &players, &main, &steps, s.first_player);
    Some(Recap {
        winners: winners.clone(),
        reason: reason.clone(),
        turns: s.turn,
        charts: charts(&def, &s.log, &finals, &main, s.turn),
        turning: turning_point(&def, winners, &players, &standing, s),
        cards: top_cards(&def, &g, &main),
        timeline,
        players,
    })
}

/// How every resource that changed went, turn by turn.
fn charts(
    def: &GameDef,
    log: &[LogEntry],
    finals: &[BTreeMap<String, i64>],
    main: &[String],
    turns: u32,
) -> Vec<ResourceChart> {
    let mut out: Vec<ResourceChart> = vec![];
    for (id, r) in def.resources.iter().map(|r| (&r.id, r)) {
        if finals.iter().all(|p| !p.contains_key(id)) {
            continue;
        }
        let mut changed = false;
        let players = (0..finals.len())
            .map(|p| {
                let mine: Vec<(u32, i64, i64)> = log
                    .iter()
                    .filter_map(|e| match &e.event {
                        Event::ResourceChanged {
                            player,
                            resource,
                            from,
                            to,
                        } if resource == id
                            // What a team shares changes for all of it at once.
                            && (*player == p || def.is_shared(id) && def.allied(*player, p)) =>
                        {
                            Some((e.turn, *from, *to))
                        }
                        _ => None,
                    })
                    .collect();
                let mut now = mine
                    .first()
                    .map_or_else(|| finals[p].get(id).copied().unwrap_or(0), |c| c.1);
                let mut it = mine.iter().peekable();
                (0..=turns)
                    .map(|t| {
                        while let Some(c) = it.next_if(|c| c.0 <= t) {
                            changed |= c.2 != now;
                            now = c.2;
                        }
                        now
                    })
                    .collect()
            })
            .collect();
        if changed {
            out.push(ResourceChart {
                id: id.clone(),
                name: r.name.clone(),
                decides: main.contains(id),
                players,
            });
        }
    }
    out.sort_by_key(|c| main.iter().position(|m| *m == c.id).unwrap_or(usize::MAX));
    out
}

/// The round (every player's or team's turn once) that decided the match:
/// where the winner took the lead for good, else their biggest step forward.
fn turning_point(
    def: &GameDef,
    winners: &[usize],
    players: &[String],
    standing: &BTreeMap<u32, (u32, Vec<f64>)>,
    s: &MatchState,
) -> Option<TurningPoint> {
    // One player, or one team.
    let &winner = winners.first()?;
    if !winners.iter().all(|p| def.allied(winner, *p)) {
        return None;
    }
    let names: Vec<String> = winners.iter().map(|p| players[*p].clone()).collect();
    let name = listed(&names);
    let was = if names.len() > 1 { "were" } else { "was" };
    // Whole rounds do not swing between a player's own turn and the next.
    let mut rounds: BTreeMap<u32, f64> = BTreeMap::new();
    let mut turns: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    for (turn, (round, v)) in standing.range(1..) {
        rounds.insert(*round, v[winner]);
        turns.entry(*round).or_insert((*turn, *turn)).1 = *turn;
    }
    let end = super::teams::round(s).max(1);
    turns.entry(end).or_insert((s.turn, s.turn)).1 = s.turn;
    let at = |round: u32, text: String| {
        let (from_turn, to_turn) = turns.get(&round).copied().unwrap_or((s.turn, s.turn));
        TurningPoint {
            from_turn,
            to_turn,
            text,
        }
    };
    let list: Vec<(u32, f64)> = rounds.into_iter().collect();
    match list.iter().rev().find(|x| x.0 < end) {
        Some(x) if x.1 <= -SWING => {
            return Some(at(
                end,
                format!("{name} {was} behind until the last round, and won it there."),
            ))
        }
        Some(_) => {}
        None => return None,
    }
    let steps: Vec<(u32, f64, f64)> = list.windows(2).map(|w| (w[1].0, w[0].1, w[1].1)).collect();
    if let Some(x) = steps
        .iter()
        .rev()
        .find(|x| x.1 <= 0.0 && x.2 > 0.0)
        .filter(|x| x.2 - x.1 >= SWING)
    {
        return Some(at(
            x.0,
            format!("{name} took the lead in round {} and kept it.", x.0),
        ));
    }
    steps
        .iter()
        .max_by(|a, b| (a.2 - a.1).total_cmp(&(b.2 - b.1)))
        .filter(|x| x.2 - x.1 >= SWING)
        .map(|x| {
            at(
                x.0,
                format!("{name} pulled furthest ahead in round {}.", x.0),
            )
        })
}

/// "A, B and C"; copies of the same name are counted.
fn listed(names: &[String]) -> String {
    let mut seen: Vec<(&String, usize)> = vec![];
    for n in names {
        match seen.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            None => seen.push((n, 1)),
        }
    }
    let words: Vec<String> = seen
        .iter()
        .map(|(n, c)| {
            if *c > 1 {
                format!("{n} ({c} times)")
            } else {
                n.to_string()
            }
        })
        .collect();
    match words.len() {
        0 => String::new(),
        1 => words[0].clone(),
        n => format!("{} and {}", words[..n - 1].join(", "), words[n - 1]),
    }
}

fn in_play(def: &GameDef, zone: &str) -> bool {
    def.zone(zone).is_some_and(|z| z.role == ZoneRole::Play)
}

fn timeline(
    def: &GameDef,
    log: &[LogEntry],
    players: &[String],
    main: &[String],
    steps: &BTreeMap<u32, usize>,
    first: usize,
) -> Vec<RecapTurn> {
    let mut turns: BTreeMap<u32, Vec<&LogEntry>> = BTreeMap::new();
    for e in log.iter().filter(|e| e.turn > 0) {
        turns.entry(e.turn).or_default().push(e);
    }
    let mut active = first;
    let mut out = vec![];
    for (turn, events) in turns {
        let mut played = vec![vec![]; players.len()];
        let mut attacked = vec![vec![]; players.len()];
        let mut lost = vec![vec![]; players.len()];
        let mut amounts: BTreeMap<(usize, usize), (i64, i64)> = BTreeMap::new();
        let mut ends = vec![];
        for e in events {
            match &e.event {
                Event::TurnStarted { player, .. } => active = *player,
                Event::CardPlayed {
                    player,
                    card_id,
                    face_down,
                    ..
                } => played[*player].push(match card_id {
                    Some(id) if !face_down => def.card_name(id),
                    _ => "a face-down card".into(),
                }),
                Event::Attacked {
                    card_id: Some(id),
                    controller,
                    ..
                } => attacked[*controller].push(def.card_name(id)),
                Event::CardMoved {
                    card_id: Some(id),
                    from,
                    to,
                    cause,
                    ..
                } if in_play(def, &from.zone)
                    && !in_play(def, &to.zone)
                    && !matches!(
                        cause,
                        MoveCause::Attached | MoveCause::Payment | MoveCause::Developer
                    )
                    // Cards that leave play once they resolve (spells).
                    && def.cards.get(id).is_none_or(|c| def.after_play(c).is_none()) =>
                {
                    if let Some(o) = from.owner {
                        lost[o].push(def.card_name(id));
                    }
                }
                Event::ResourceChanged {
                    player,
                    resource,
                    from,
                    to,
                } => {
                    if let Some(r) = main.iter().position(|m| m == resource) {
                        // A team's amount is told once, for all of it.
                        let whose = (0..*player)
                            .find(|p| def.is_shared(resource) && def.allied(*p, *player))
                            .unwrap_or(*player);
                        amounts.entry((whose, r)).or_insert((*from, *to)).1 = *to;
                    }
                }
                Event::PlayerLost { player, reason } => {
                    ends.push(format!("{} lost: {reason}.", players[*player]))
                }
                Event::PlayerWon { player, reason } => {
                    ends.push(format!("{} won: {reason}.", players[*player]))
                }
                _ => {}
            }
        }
        let mut lines = vec![];
        for (list, verb) in [
            (&played, "played"),
            (&attacked, "attacked with"),
            (&lost, "lost"),
        ] {
            // The player whose turn it is comes first.
            for i in 0..players.len() {
                let p = (active + i) % players.len();
                if !list[p].is_empty() {
                    lines.push(format!("{} {verb} {}.", players[p], listed(&list[p])));
                }
            }
        }
        for ((p, r), (from, to)) in amounts.into_iter().filter(|(_, (a, b))| a != b) {
            let whose: Vec<String> = (0..players.len())
                .filter(|q| *q == p || def.is_shared(&main[r]) && def.allied(*q, p))
                .map(|q| players[q].clone())
                .collect();
            lines.push(format!(
                "{}'s {} went from {from} to {to}.",
                listed(&whose),
                def.resource_name(&main[r])
            ));
        }
        lines.extend(ends);
        out.push(RecapTurn {
            turn,
            player: active,
            step: steps.get(&turn).copied().unwrap_or(0),
            lines,
        });
    }
    out
}

/// What one player's copies of a card did in the match.
#[derive(Default)]
struct Deeds {
    /// Damage to other players.
    hurt: i64,
    /// Deciding resources taken from others and given to its player.
    took: BTreeMap<String, i64>,
    gave: BTreeMap<String, i64>,
    defeated: i64,
    drew: i64,
    made: i64,
}

type Key = (usize, String);

fn top_cards(def: &GameDef, g: &Game, main: &[String]) -> Vec<RecapCard> {
    let s = g.state();
    let front = |id: &str| crate::setup::back::front_of(id).unwrap_or(id).to_string();
    let mut deeds: BTreeMap<Key, Deeds> = BTreeMap::new();
    // The card whose ability is acting, and who controls it.
    let mut acting: Option<Key> = None;
    let mut controller: HashMap<InstanceId, usize> = HashMap::new();
    // Who last damaged each card this turn.
    let mut hit: HashMap<InstanceId, Key> = HashMap::new();
    // The last loss credited to `acting`: a `Damaged` that follows names
    // the same loss better.
    let mut last_loss: Option<(usize, String, i64, Key)> = None;
    for e in &s.log {
        match &e.event {
            Event::TurnStarted { .. } => {
                acting = None;
                hit.clear();
            }
            Event::PhaseStarted { .. }
            | Event::AbilityResolved { .. }
            | Event::CardPlayed { .. }
            | Event::Passed { .. } => acting = None,
            Event::EffectApplied {
                source,
                card_id: Some(id),
                controller: by,
                ..
            } => {
                if let Some(i) = source {
                    controller.insert(*i, *by);
                }
                acting = Some((*by, front(id)));
                last_loss = None;
            }
            Event::ResourceChanged {
                player,
                resource,
                from,
                to,
            } if main.contains(resource) => {
                let Some(k) = &acting else { continue };
                let d = deeds.entry(k.clone()).or_default();
                if *player == k.0 && to > from {
                    *d.gave.entry(resource.clone()).or_default() += to - from;
                } else if !def.allied(*player, k.0) && to < from {
                    *d.took.entry(resource.clone()).or_default() += from - to;
                    last_loss = Some((*player, resource.clone(), from - to, k.clone()));
                }
            }
            Event::Damaged {
                source: Some(src),
                source_card_id: Some(id),
                instance,
                player,
                amount,
                ..
            } => {
                let by = controller
                    .get(src)
                    .copied()
                    .or_else(|| s.instances.get(src).map(|i| i.controller));
                let Some(by) = by else { continue };
                let k = (by, front(id));
                if let Some(i) = instance {
                    hit.insert(*i, k.clone());
                }
                if let Some(p) = player.filter(|p| !def.allied(*p, by)) {
                    if let Some((_, r, n, by)) = last_loss.take().filter(|l| l.0 == p) {
                        if let Some(t) = deeds.get_mut(&by).and_then(|d| d.took.get_mut(&r)) {
                            *t -= n;
                        }
                    }
                    deeds.entry(k).or_default().hurt += amount;
                }
            }
            Event::CardMoved {
                instance,
                from,
                to,
                cause,
                ..
            } => match cause {
                MoveCause::Draw => {
                    if let Some(k) = acting.as_ref().filter(|k| to.owner == Some(k.0)) {
                        deeds.entry(k.clone()).or_default().drew += 1;
                    }
                }
                MoveCause::Effect | MoveCause::StateCheck
                    if in_play(def, &from.zone) && !in_play(def, &to.zone) =>
                {
                    let k = if *cause == MoveCause::Effect {
                        acting.clone()
                    } else {
                        instance.and_then(|i| hit.remove(&i))
                    };
                    if let Some(k) = k.filter(|k| from.owner.is_some_and(|o| !def.allied(o, k.0))) {
                        deeds.entry(k).or_default().defeated += 1;
                    }
                }
                _ => {}
            },
            Event::TokenCreated { player, .. } => {
                if let Some(k) = acting.as_ref().filter(|k| k.0 == *player) {
                    deeds.entry(k.clone()).or_default().made += 1;
                }
            }
            _ => {}
        }
    }

    // Amounts count as a share of what players start with or play to, so
    // games with 20 and with 8000 Health weigh them alike.
    let span = |id: &str| {
        let start = def.resource(id).map_or(0, |r| r.data.starting_value);
        let goal = def
            .rules
            .win_conditions
            .iter()
            .filter_map(|w| match w {
                WinCondition::ResourceAtOrBelow { resource_id, value }
                | WinCondition::ResourceAtOrAbove { resource_id, value }
                    if resource_id == id =>
                {
                    Some((value - start).abs())
                }
                _ => None,
            })
            .max();
        goal.filter(|g| *g > 0).unwrap_or(start.max(20)) as f64
    };
    let hurt_span = main.first().map_or(20.0, |r| span(r));
    let share =
        |m: &BTreeMap<String, i64>| -> f64 { m.iter().map(|(r, n)| *n as f64 / span(r)).sum() };
    let mut out: Vec<(f64, RecapCard)> = deeds
        .into_iter()
        .map(|((player, card_id), d)| {
            let score = d.hurt as f64 / hurt_span * 20.0
                + share(&d.took) * 20.0
                + share(&d.gave) * 14.0
                + d.defeated as f64 * 4.0
                + d.drew as f64 * 2.0
                + d.made as f64 * 2.0;
            let count =
                |n: i64, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
            let mut text = vec![];
            if d.hurt > 0 {
                text.push(format!("{} damage to players", d.hurt));
            }
            for (r, n) in d.took.iter().filter(|x| *x.1 > 0) {
                text.push(format!("took {n} {}", def.resource_name(r)));
            }
            if d.defeated > 0 {
                text.push(count(d.defeated, "card defeated", "cards defeated"));
            }
            for (r, n) in &d.gave {
                text.push(format!("gave {n} {}", def.resource_name(r)));
            }
            if d.drew > 0 {
                text.push(count(d.drew, "card drawn", "cards drawn"));
            }
            if d.made > 0 {
                text.push(count(d.made, "token made", "tokens made"));
            }
            let card = RecapCard {
                name: def.card_name(&card_id),
                card_id,
                player,
                text: text.join(", "),
            };
            (score, card)
        })
        .filter(|(score, c)| *score > 0.0 && !c.text.is_empty())
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().take(TOP_CARDS).map(|x| x.1).collect()
}
