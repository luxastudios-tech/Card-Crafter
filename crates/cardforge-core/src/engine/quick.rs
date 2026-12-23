//! Quick check: a few fast matches of a creator-made opponent against a
//! built-in level or another opponent, played in the background with a
//! small thinking budget, and a report of how it went: wins, match length,
//! and how often each of its goals was met.

use super::ai::AiLevel;
use super::bench::{Bench, BenchSetup};
use super::types::*;
use super::{GameDef, Seat, Viewer};
use crate::error::{CoreError, CoreResult};
use crate::extensions::Registry;
use crate::project::Project;
use crate::setup::model::SetupKind;
use crate::setup::opponents::{AiOpponentData, CustomGoal, GoalKind, GoalTarget, StagedGoal};
use serde::{Deserialize, Serialize};

/// Most matches one check plays.
pub const MAX_GAMES: u32 = 20;
/// A match still going after this many commands or turns counts as unfinished.
const MAX_COMMANDS: usize = 3_000;
const MAX_TURNS: u32 = 80;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickCheckSetup {
    /// The opponent to check (as saved).
    pub opponent_id: String,
    /// Its deck, unless it always plays one.
    #[serde(default)]
    pub opponent_deck_id: Option<String>,
    /// Who it plays: "easy", "normal" or "opp:<id>".
    pub against: String,
    pub against_deck_id: String,
    #[serde(default = "ten")]
    pub games: u32,
    /// First match's seed (the rest follow); none: from the clock.
    #[serde(default)]
    pub seed: Option<u64>,
}

fn ten() -> u32 {
    10
}

/// How often one goal was met, out of the matches played.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GoalStat {
    pub label: String,
    pub met: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuickCheckReport {
    pub name: String,
    pub against: String,
    pub games: u32,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    /// Still going at the limit.
    pub unfinished: u32,
    /// Average rounds of the matches played.
    pub average_rounds: f64,
    /// Its own goals: "met" means reached at some point, or for keep goals
    /// kept for the whole time the goal applied.
    pub goals: Vec<GoalStat>,
    /// Each staged goal's checkpoints: met by their round.
    pub checkpoints: Vec<GoalStat>,
    /// Problems that stopped a match early.
    pub problems: Vec<String>,
}

fn round_of(s: &MatchState) -> u32 {
    let n = s.players.len().max(1) as u32;
    s.turn.saturating_sub(1) / n + 1
}

fn resource(s: &MatchState, q: usize, r: &str) -> i64 {
    s.players
        .get(q)
        .and_then(|p| p.resources.get(r))
        .copied()
        .unwrap_or(0)
}

fn goal_label(def: &GameDef, g: &CustomGoal) -> Option<String> {
    let res = |r: &str| def.resource_name(r);
    let zone = |z: &str| {
        def.zone(z)
            .map(|z| z.name.clone())
            .unwrap_or_else(|| z.to_string())
    };
    let what = match &g.kind {
        GoalKind::Reach { resource_id, value } => format!("Reach {value} {}", res(resource_id)),
        GoalKind::KeepAbove { resource_id, value } => {
            format!("Keep {} at or above {value}", res(resource_id))
        }
        GoalKind::KeepBelow { resource_id, value } => {
            format!("Keep {} at or below {value}", res(resource_id))
        }
        GoalKind::Lead {
            resource_id,
            margin,
        } => format!("Lead in {} by {margin}", res(resource_id)),
        GoalKind::Control { zone_id, count, .. } => {
            format!("Have {count} cards in {}", zone(zone_id))
        }
        GoalKind::ZoneAtMost { zone_id, count } => {
            format!("Keep {} at {count} cards or fewer", zone(zone_id))
        }
        GoalKind::Condition { .. } => return None,
    };
    let rounds = match (g.from_round, g.to_round) {
        (Some(a), Some(b)) => format!(" (rounds {a} to {b})"),
        (Some(a), None) => format!(" (from round {a})"),
        (None, Some(b)) => format!(" (until round {b})"),
        (None, None) => String::new(),
    };
    Some(match g.target {
        GoalTarget::Me => format!("{what}{rounds}"),
        _ => format!("Its opponent: {}{rounds}", what.to_lowercase()),
    })
}

/// A "keep" goal is met when it held the whole time; the others when
/// reached at some point.
fn is_keep(g: &GoalKind) -> bool {
    matches!(
        g,
        GoalKind::KeepAbove { .. } | GoalKind::KeepBelow { .. } | GoalKind::ZoneAtMost { .. }
    )
}

fn holds(
    def: &GameDef,
    s: &MatchState,
    g: &CustomGoal,
    q: usize,
    other: usize,
    cards: &std::collections::HashSet<String>,
) -> bool {
    match &g.kind {
        GoalKind::Reach { resource_id, value } => {
            let start = def
                .resource(resource_id)
                .map(|r| r.data.starting_value)
                .unwrap_or(0);
            if *value >= start {
                resource(s, q, resource_id) >= *value
            } else {
                resource(s, q, resource_id) <= *value
            }
        }
        GoalKind::KeepAbove { resource_id, value } => resource(s, q, resource_id) >= *value,
        GoalKind::KeepBelow { resource_id, value } => resource(s, q, resource_id) <= *value,
        GoalKind::Lead {
            resource_id,
            margin,
        } => resource(s, q, resource_id) - resource(s, other, resource_id) >= *margin,
        GoalKind::Control {
            zone_id,
            count,
            cards: f,
        } => {
            let n = s
                .instances
                .values()
                .filter(|i| i.controller == q && s.zones[i.zone].zone_id == *zone_id)
                .filter(|i| f.is_empty() || cards.contains(&i.card_id))
                .count();
            n as u32 >= *count
        }
        GoalKind::ZoneAtMost { zone_id, count } => {
            s.zones
                .iter()
                .filter(|z| z.zone_id == *zone_id && z.owner == Some(q))
                .map(|z| z.cards.len())
                .sum::<usize>() as u32
                <= *count
        }
        GoalKind::Condition { .. } => false,
    }
}

fn checkpoint_met(def: &GameDef, s: &MatchState, g: &StagedGoal, q: usize, value: i64) -> bool {
    let start = def
        .resource(&g.resource_id)
        .map(|r| r.data.starting_value)
        .unwrap_or(0);
    let last = g.checkpoints.last().map(|c| c.value).unwrap_or(value);
    let have = resource(s, q, &g.resource_id);
    if last >= start {
        have >= value
    } else {
        have <= value
    }
}

/// A prepared check: everything read from the project, so the matches
/// can be played without holding it.
pub struct QuickCheckJob {
    def: std::sync::Arc<GameDef>,
    data: AiOpponentData,
    matches: Vec<Result<super::MatchSetup, String>>,
    report: QuickCheckReport,
}

/// Prepare and play the matches (tests and simple callers).
pub fn quick_check(
    project: &Project,
    registry: &Registry,
    setup: &QuickCheckSetup,
) -> CoreResult<QuickCheckReport> {
    prepare(project, registry, setup)?.run()
}

/// Read what the check needs from the project.
pub fn prepare(
    project: &Project,
    registry: &Registry,
    setup: &QuickCheckSetup,
) -> CoreResult<QuickCheckJob> {
    let item = crate::setup::get_item(
        &project.db().conn(),
        SetupKind::AiOpponent,
        &setup.opponent_id,
    )?
    .ok_or_else(|| CoreError::NotFound("that computer opponent no longer exists".into()))?;
    let data: AiOpponentData = serde_json::from_value(item.data.clone()).map_err(|e| {
        CoreError::Validation(format!(
            "computer opponent \"{}\" could not be read: {e}",
            item.name
        ))
    })?;
    let games = setup.games.clamp(1, MAX_GAMES);
    let against_deck = crate::decks::get(project.db(), &setup.against_deck_id)
        .map_err(|_| CoreError::Validation("pick a deck for the other side".into()))?;
    let own_deck = match &setup.opponent_deck_id {
        Some(id) => crate::decks::get(project.db(), id)
            .map_err(|_| CoreError::Validation("pick a deck for the opponent".into()))?,
        None => against_deck.clone(),
    };
    let (against_seat, against_opp, against_name) = match setup.against.as_str() {
        "easy" => (
            Seat {
                ai: Some(AiLevel::Easy),
                ..Seat::default()
            },
            None,
            "Easy".to_string(),
        ),
        "normal" => (
            Seat {
                ai: Some(AiLevel::Normal),
                ..Seat::default()
            },
            None,
            "Normal".to_string(),
        ),
        other => {
            let id = other
                .strip_prefix("opp:")
                .ok_or_else(|| CoreError::Validation("pick who it plays against".into()))?;
            let o = crate::setup::get_item(&project.db().conn(), SetupKind::AiOpponent, id)?
                .ok_or_else(|| {
                    CoreError::NotFound(
                        "the opponent it should play against no longer exists".into(),
                    )
                })?;
            (Seat::default(), Some(id.to_string()), o.name)
        }
    };
    let base_seed = setup.seed.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(1)
    });
    let report = QuickCheckReport {
        name: item.name.clone(),
        against: against_name,
        games,
        wins: 0,
        losses: 0,
        draws: 0,
        unfinished: 0,
        average_rounds: 0.0,
        goals: vec![],
        checkpoints: vec![],
        problems: vec![],
    };
    let def = super::bench::game_def(project, registry, against_deck.format_id.as_deref())?;
    let matches = (0..games)
        .map(|n| {
            super::bench::match_setup(
                project,
                BenchSetup {
                    scenario: None,
                    keep_decks: false,
                    decks: vec![against_deck.card_ids(), own_deck.card_ids()],
                    seed: Some(base_seed.wrapping_add(u64::from(n))),
                    first_player: Some((n % 2) as usize),
                    developer: true,
                    seats: vec![against_seat.clone(), Seat::default()],
                    always_ask: false,
                    leaders: if against_deck.leader_id.is_some() || own_deck.leader_id.is_some() {
                        vec![against_deck.leader_id.clone(), own_deck.leader_id.clone()]
                    } else {
                        vec![]
                    },
                    secondary: vec![],
                    opponents: vec![against_opp.clone(), Some(setup.opponent_id.clone())],
                    // The format the other side's deck is built for.
                    format: against_deck.format_id.clone(),
                },
            )
            .map_err(|e| format!("Match {} could not start: {e}", n + 1))
        })
        .collect();
    Ok(QuickCheckJob {
        def,
        data,
        matches,
        report,
    })
}

impl QuickCheckJob {
    /// Play the matches (a few seconds each) and report.
    pub fn run(self) -> CoreResult<QuickCheckReport> {
        let QuickCheckJob {
            def,
            data,
            matches,
            mut report,
        } = self;
        let games = report.games;
        let measured: Vec<(usize, &CustomGoal, String)> = data
            .goals
            .iter()
            .enumerate()
            .filter_map(|(i, g)| goal_label(&def, g).map(|l| (i, g, l)))
            .collect();
        report.goals = measured
            .iter()
            .map(|(_, _, l)| GoalStat {
                label: l.clone(),
                met: 0,
            })
            .collect();
        let mut cps: Vec<(usize, usize)> = vec![];
        for (gi, g) in data.staged.iter().enumerate() {
            let whose = if g.target == GoalTarget::Me {
                ""
            } else {
                " (its opponent's)"
            };
            for (ci, c) in g.checkpoints.iter().enumerate() {
                cps.push((gi, ci));
                report.checkpoints.push(GoalStat {
                    label: format!(
                        "{}{whose}: {} by round {}",
                        def.resource_name(&g.resource_id),
                        c.value,
                        c.round
                    ),
                    met: 0,
                });
            }
        }
        let goal_cards: Vec<std::collections::HashSet<String>> = data
            .goals
            .iter()
            .map(|g| match &g.kind {
                GoalKind::Control { cards, .. } => super::ai::matching_cards(&def, cards),
                _ => Default::default(),
            })
            .collect();
        let mut rounds_total = 0u64;
        let (me, other) = (1usize, 0usize);
        for (n, m) in matches.into_iter().enumerate() {
            let game = match m.and_then(|m| {
                super::Game::new(def.clone(), m)
                    .map_err(|e| format!("Match {} could not start: {e}", n + 1))
            }) {
                Ok(g) => g,
                Err(e) => {
                    report.problems.push(e);
                    continue;
                }
            };
            let mut bench = Bench::detached(game);
            bench.hurry();
            // Per match: reach goals start unmet, keep goals start kept.
            let mut met: Vec<bool> = measured.iter().map(|(_, g, _)| is_keep(&g.kind)).collect();
            let mut cp_met = vec![false; cps.len()];
            let target = |t: GoalTarget| if t == GoalTarget::Me { me } else { other };
            let mut observe = |s: &MatchState| {
                let round = round_of(s);
                for (k, (gi, g, _)) in measured.iter().enumerate() {
                    if g.from_round.is_some_and(|r| round < r)
                        || g.to_round.is_some_and(|r| round > r)
                    {
                        continue;
                    }
                    let q = target(g.target);
                    let ok = holds(
                        &def,
                        s,
                        g,
                        q,
                        if q == me { other } else { me },
                        &goal_cards[*gi],
                    );
                    if is_keep(&g.kind) {
                        met[k] &= ok;
                    } else {
                        met[k] |= ok;
                    }
                }
                for (k, (gi, ci)) in cps.iter().enumerate() {
                    let g = &data.staged[*gi];
                    let c = &g.checkpoints[*ci];
                    if round <= c.round && checkpoint_met(&def, s, g, target(g.target), c.value) {
                        cp_met[k] = true;
                    }
                }
            };
            observe(bench.game().state());
            let mut stuck = false;
            loop {
                let s = bench.game().state();
                if matches!(s.status, Status::Finished { .. }) {
                    break;
                }
                if bench.game().record().commands.len() >= MAX_COMMANDS || s.turn > MAX_TURNS {
                    stuck = true;
                    break;
                }
                if bench.ai_job().is_none() {
                    report
                        .problems
                        .push(format!("Match {} stopped: nobody could move.", n + 1));
                    stuck = true;
                    break;
                }
                bench.ai_step(Viewer::Developer)?;
                observe(bench.game().state());
            }
            let s = bench.game().state();
            rounds_total += u64::from(round_of(s));
            match &s.status {
                Status::Finished { winners, .. } if winners.contains(&me) && winners.len() == 1 => {
                    report.wins += 1
                }
                Status::Finished { winners, .. } if winners.is_empty() || winners.contains(&me) => {
                    report.draws += 1
                }
                Status::Finished { .. } => report.losses += 1,
                _ if stuck => report.unfinished += 1,
                _ => report.unfinished += 1,
            }
            for (k, m) in met.iter().enumerate() {
                report.goals[k].met += u32::from(*m);
            }
            for (k, m) in cp_met.iter().enumerate() {
                report.checkpoints[k].met += u32::from(*m);
            }
        }
        report.average_rounds = rounds_total as f64 / f64::from(games);
        Ok(report)
    }
}
