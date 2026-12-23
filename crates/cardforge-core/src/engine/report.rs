//! The losing computer's report after a developer test match: how it lost,
//! whether it meant to, where it fell behind, and whether its draws or the
//! matchup were to blame.
//!
//! The report is worked out after the match from the record: the match is
//! played again command by command and a neutral judge (the Normal
//! computer's own evaluation, from the loser's side) scores the position at
//! the end of every turn. Everything it says comes from the log, the decks
//! and the opponent's settings; nothing is guessed from card text.

use super::ai::{total_cost, AiLevel, AiPlayer};
use super::types::{Event, LogEntry, MoveCause};
use super::{Game, GameDef, MatchRecord, Status};
use crate::setup::model::ZoneRole;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

/// Why a computer player lost, in words for the developer.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LossReport {
    pub player: usize,
    /// The seat's name, such as "Fire Devotee" or "Player 2".
    pub name: String,
    /// The main reason, in one sentence.
    pub verdict: String,
    /// How the match ended for it.
    pub how: String,
    /// It lost on purpose (set to avoid winning or not to defend).
    pub on_purpose: bool,
    /// What else the report found, most telling first.
    pub points: Vec<String>,
    /// Its standing at the end of each round (round 1 first), in roughly
    /// cards of advantage: above zero it was ahead.
    pub standing: Vec<f64>,
}

/// One move the computer made, kept by the bench for the report.
#[derive(Debug, Clone)]
pub struct AiMoveNote {
    /// Index of the command in the match record.
    pub index: usize,
    pub player: usize,
    /// Why it made the move ("on a hunch" for a deliberate mistake).
    pub reason: String,
}

/// A deliberate mistake's reason, as the computer gives it.
pub const SLIP_REASON: &str = "on a hunch";

/// How far behind (cards of advantage) counts as clearly behind.
const BEHIND: f64 = -1.0;

/// The report for `loser` on a finished match. `None` while the match is
/// still on, when the player did not lose, or the match cannot be replayed.
pub fn loss_report(
    def: Arc<GameDef>,
    record: &MatchRecord,
    loser: usize,
    ai: &AiPlayer,
    moves: &[AiMoveNote],
) -> Option<LossReport> {
    let setup = &record.setup;
    // Play it again, scoring each turn's end from the loser's side.
    let judge = AiPlayer::new(&def, loser, AiLevel::Normal, &setup.cards_by_player());
    let mut g = Game::new(def.clone(), setup.clone()).ok()?;
    let mut by_turn: Vec<(u32, f64)> = vec![];
    let mut turn_of: Vec<u32> = Vec::with_capacity(record.commands.len());
    // Its standing after each command (index 0: the start).
    let mut after: Vec<Option<f64>> = Vec::with_capacity(record.commands.len() + 1);
    let note = |g: &Game, by_turn: &mut Vec<(u32, f64)>| -> Option<f64> {
        let s = g.state();
        if s.status != Status::Playing || s.players.get(loser).is_some_and(|p| p.outcome.is_some())
        {
            return None;
        }
        let v = judge.assess(&def, s);
        match by_turn.last_mut() {
            Some(last) if last.0 == s.turn => last.1 = v,
            _ => by_turn.push((s.turn, v)),
        }
        Some(v)
    };
    after.push(note(&g, &mut by_turn));
    for c in &record.commands {
        turn_of.push(g.state().turn);
        g.apply(c.player, c.command.clone()).ok()?;
        after.push(note(&g, &mut by_turn));
    }
    let s = g.state();
    let Status::Finished { winners, reason } = &s.status else {
        return None;
    };
    if winners.contains(&loser) {
        return None;
    }
    let log = &s.log;
    let seat_name = |p: usize| {
        setup
            .seats
            .get(p)
            .map(|x| x.name.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Player {}", p + 1))
    };
    let name = seat_name(loser);
    let winner = winners.first().copied();
    // Turns in a round: teams may take theirs together.
    let players = match s.teams.rounds {
        0 => s.players.len().max(1) as u32,
        n => (s.turn / n).max(1),
    };

    // How it lost.
    let lost_at = log.iter().find_map(|e| match &e.event {
        Event::PlayerLost { player, reason } if *player == loser => Some((e.turn, reason.clone())),
        _ => None,
    });
    let (end_turn, why) = lost_at.unwrap_or((s.turn, reason.clone()));
    let round = end_turn.div_ceil(players).max(1);
    let conceded = why == "conceded";
    let how = if winners.is_empty() {
        format!("The match ended in a draw on turn {end_turn} (round {round}): {why}.")
    } else {
        format!(
            "It lost on turn {end_turn} (round {round}): {}.",
            capitalize(&why)
        )
    };

    let mut points: Vec<String> = vec![];

    // On purpose?
    let intent = ai.intent_notes();
    let on_purpose = ai.loses_on_purpose();
    points.extend(intent.iter().cloned());

    // Standing per round, at its end (a round is every player's turn once,
    // so it does not swing between its own turns and its opponent's).
    let round_of = |turn: u32| turn.div_ceil(players).max(1) as usize;
    let last_round = by_turn.last().map_or(0, |x| round_of(x.0));
    let mut standing: Vec<f64> = vec![];
    let mut cur = 0.0;
    let mut it = by_turn.iter().peekable();
    for r in 1..=last_round {
        while let Some(x) = it.peek() {
            if round_of(x.0) <= r {
                cur = x.1;
                it.next();
            } else {
                break;
            }
        }
        standing.push((cur * 10.0).round() / 10.0);
    }

    // Where it fell behind for good, and its worst round.
    let behind_from = standing
        .iter()
        .rposition(|&v| v > BEHIND)
        .map(|i| i + 2) // the round after the last one it was level or ahead
        .filter(|&r| r <= standing.len());
    let never_level = standing.len() >= 2 && standing.iter().skip(1).all(|&v| v <= BEHIND);
    let worst = (1..standing.len())
        .map(|i| (i + 1, standing[i - 1] - standing[i]))
        .filter(|x| x.1 > 1.0)
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let peak = standing.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    if peak > 1.0 {
        let at = standing.iter().position(|&v| v == peak).unwrap_or(0) + 1;
        points.push(format!(
            "At its best it was ahead by about {peak:.1} cards (round {at})."
        ));
    } else if never_level {
        points.push(format!(
            "It was behind from the first rounds (about {:.1} cards after round 2) and never caught up.",
            -standing[1]
        ));
    }
    let round_story = |r: usize| -> String {
        let turns: Vec<u32> = ((r as u32 - 1) * players + 1..=r as u32 * players).collect();
        story(&def, log, &turns, loser, &seat_name)
    };
    let mut turning: Vec<(usize, String)> = vec![];
    if let Some((r, drop)) = worst {
        let what = round_story(r);
        turning.push((
            r,
            format!(
                "Its worst round was round {r}, losing about {drop:.1} cards of advantage{what}."
            ),
        ));
    }
    if let Some(r) = behind_from {
        if !never_level && worst.is_none_or(|w| w.0 != r) {
            let what = round_story(r);
            turning.push((r, format!("It fell behind for good in round {r}{what}.")));
        }
    }
    turning.sort_by_key(|t| t.0);
    points.extend(turning.into_iter().map(|t| t.1));

    // Deliberate mistakes (its level or settings make some on purpose).
    let slip_rounds = |p: usize| -> Vec<usize> {
        moves
            .iter()
            .filter(|m| m.player == p && m.reason == SLIP_REASON)
            .filter_map(|m| turn_of.get(m.index).map(|&t| round_of(t)))
            .collect()
    };
    let slips = slip_rounds(loser);
    // What each of its mistakes cost right away: its standing before the
    // move against after it (rounds, cost), costly ones only.
    let mut costly: Vec<(usize, f64)> = moves
        .iter()
        .filter(|m| m.player == loser && m.reason == SLIP_REASON)
        .filter_map(|m| {
            let (b, a) = (
                after.get(m.index).copied().flatten()?,
                after.get(m.index + 1).copied().flatten()?,
            );
            let r = round_of(*turn_of.get(m.index)?);
            (b - a >= 1.0).then_some((r, b - a))
        })
        .collect();
    costly.sort_by(|a, b| b.1.total_cmp(&a.1));
    // The winner's, when the computer played it too (for a fair comparison).
    let winner_slips = winner
        .filter(|w| moves.iter().any(|m| m.player == *w))
        .map(slip_rounds);
    let key_round = behind_from.or(worst.map(|w| w.0));
    let key_drop = key_round
        .and_then(|r| (r >= 2).then(|| standing[r - 2] - standing[r - 1]))
        .unwrap_or(0.0);
    let slip_at_key = key_drop >= 2.0 && key_round.is_some_and(|r| costly.iter().any(|c| c.0 == r));
    let many_slips = slips.len() * 3 >= standing.len().max(3)
        && winner_slips
            .as_ref()
            .is_none_or(|w| slips.len() as f64 > w.len() as f64 * 1.3);
    if !slips.is_empty() {
        let rounds: Vec<String> = dedup(slips.iter().map(|r| r.to_string()).collect());
        let vs = match (&winner_slips, winner) {
            (Some(w), Some(wp)) => format!(" ({} made {})", seat_name(wp), w.len()),
            _ => String::new(),
        };
        points.push(format!(
            "It made {} deliberate mistake{}, which its level or settings allow{vs}, in round{} {}.",
            slips.len(),
            if slips.len() == 1 { "" } else { "s" },
            if rounds.len() == 1 { "" } else { "s" },
            rounds.join(", ")
        ));
        if let Some((r, cost)) = costly.first() {
            points.push(if costly.len() == 1 {
                format!("One of them cost it: in round {r} it gave up about {cost:.1} cards of advantage.")
            } else {
                format!(
                    "{} of them cost it; the worst, in round {r}, gave up about {cost:.1} cards of advantage.",
                    costly.len()
                )
            });
        }
    }

    // Draws.
    // Up to where it fell behind: draws after that matter less.
    let upto = key_round.map_or(u32::MAX, |r| r as u32 * players);
    let draws = draw_check(&def, log, &setup.cards_by_player(), loser, upto);
    points.extend(draws.points.iter().cloned());

    // Cards played by each side.
    let played = |p: usize| {
        log.iter()
            .filter(|e| matches!(&e.event, Event::CardPlayed { player, .. } if *player == p))
            .count()
    };
    if let Some(w) = winner {
        let (mine, theirs) = (played(loser), played(w));
        if mine + 2 < theirs {
            points.push(format!(
                "It played {mine} cards to {}'s {theirs}.",
                seat_name(w)
            ));
        }
    }

    // Matchup.
    let matchup = winner.and_then(|w| matchup(&def, &setup.cards_by_player(), loser, w));
    if let Some(m) = &matchup {
        points.push(m.text.clone());
    }

    let verdict = if on_purpose {
        if intent.iter().any(|t| t.contains("avoid winning")) {
            "It lost on purpose: it was set to avoid winning.".to_string()
        } else {
            "It lost on purpose: it was set not to defend against losing.".to_string()
        }
    } else if conceded {
        "It conceded.".to_string()
    } else if let Some(d) = draws.verdict {
        d
    } else if slip_at_key {
        format!(
            "A deliberate mistake in round {} cost it the lead.",
            key_round.unwrap_or(round as usize)
        )
    } else if many_slips {
        match (&winner_slips, winner) {
            (Some(w), Some(wp)) => format!(
                "Its own mistakes: it made {} deliberate ones (its level or settings allow them) to {}'s {}.",
                slips.len(),
                seat_name(wp),
                w.len()
            ),
            _ => format!("Its own mistakes: it made {} deliberate ones (its level or settings allow them).", slips.len()),
        }
    } else if let Some(m) = matchup.as_ref().filter(|m| m.bad) {
        format!("A bad matchup: {}", m.short)
    } else if never_level {
        "It was behind from the start and never caught up.".to_string()
    } else if let Some(r) = key_round {
        format!("It was outplayed from round {r} on.")
    } else {
        "It was outplayed at the end.".to_string()
    };

    Some(LossReport {
        player: loser,
        name,
        verdict,
        how,
        on_purpose,
        points,
        standing,
    })
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn dedup(mut v: Vec<String>) -> Vec<String> {
    v.dedup();
    v
}

/// What happened in some turns, as ": X played A and B; it lost C." (empty when
/// nothing stands out).
fn story(
    def: &GameDef,
    log: &[LogEntry],
    turns: &[u32],
    loser: usize,
    seat_name: &dyn Fn(usize) -> String,
) -> String {
    let in_turn = || log.iter().filter(move |e| turns.contains(&e.turn));
    let mut theirs: Vec<String> = vec![];
    let mut lost: Vec<String> = vec![];
    let mut by: Option<usize> = None;
    for e in in_turn() {
        match &e.event {
            Event::CardPlayed {
                player,
                card_id: Some(id),
                face_down: false,
                ..
            } if *player != loser => {
                by = Some(*player);
                theirs.push(def.card_name(id));
            }
            Event::CardMoved {
                card_id: Some(id),
                from,
                to,
                cause,
                ..
            } if from.owner == Some(loser)
                    && is_role(def, &from.zone, ZoneRole::Play)
                    && !is_role(def, &to.zone, ZoneRole::Play)
                    && !matches!(cause, MoveCause::Attached | MoveCause::Payment)
                    // Cards that leave play after they resolve (spells) were not lost.
                    && def.cards.get(id).is_none_or(|c| def.after_play(c).is_none()) =>
            {
                lost.push(def.card_name(id));
            }
            _ => {}
        }
    }
    let list = |v: &[String]| -> String {
        let v: Vec<String> = dedup(v.to_vec());
        match v.len() {
            0 => String::new(),
            1 => v[0].clone(),
            n if n <= 4 => format!("{} and {}", v[..n - 1].join(", "), v[n - 1]),
            n => format!("{} and {} more", v[..3].join(", "), n - 3),
        }
    };
    let mut parts = vec![];
    if let Some(p) = by {
        parts.push(format!("{} played {}", seat_name(p), list(&theirs)));
    }
    if !lost.is_empty() {
        parts.push(format!("it lost {}", list(&lost)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(": {}", parts.join("; "))
    }
}

fn is_role(def: &GameDef, zone: &str, role: ZoneRole) -> bool {
    def.zone(zone).is_some_and(|z| z.role == role)
}

struct DrawCheck {
    points: Vec<String>,
    verdict: Option<String>,
}

/// Its draws against its deck: free (cost 0) cards, such as resource cards,
/// drawn far more or less often than the deck holds them, and expensive
/// draws.
fn draw_check(
    def: &GameDef,
    log: &[LogEntry],
    decks: &[Vec<String>],
    loser: usize,
    upto: u32,
) -> DrawCheck {
    let mut out = DrawCheck {
        points: vec![],
        verdict: None,
    };
    let Some(deck) = decks.get(loser).filter(|d| !d.is_empty()) else {
        return out;
    };
    let cost = |id: &str| def.cards.get(id).map(|c| total_cost(def, c));
    let drawn: Vec<&str> = log
        .iter()
        .filter(|e| e.turn <= upto)
        .filter_map(|e| match &e.event {
            Event::CardMoved {
                card_id: Some(id),
                to,
                cause: MoveCause::Draw | MoveCause::Setup,
                ..
            } if to.owner == Some(loser) && to.zone == def.hand_zone => Some(id.as_str()),
            _ => None,
        })
        .collect();
    if drawn.len() < 7 {
        return out;
    }
    let costs: Vec<i64> = deck.iter().filter_map(|id| cost(id)).collect();
    let free_share = costs.iter().filter(|&&c| c == 0).count() as f64 / costs.len().max(1) as f64;
    let drawn_costs: Vec<i64> = drawn.iter().filter_map(|id| cost(id)).collect();
    let n = drawn_costs.len().max(1) as f64;
    let free_drawn = drawn_costs.iter().filter(|&&c| c == 0).count();
    let drawn_share = free_drawn as f64 / n;
    let expected = free_share * n;
    // Free cards are only telling when the deck has a fair number of them.
    if (0.15..=0.85).contains(&free_share) {
        let gap = drawn_share - free_share;
        let msg = format!(
            "{} it drew {free_drawn} free (cost 0) cards out of {} where its deck would give about {:.0}.",
            if upto == u32::MAX { "In the match".to_string() } else { format!("Until it fell behind (turn {upto})") },
            drawn_costs.len(),
            expected
        );
        if gap >= 0.2 {
            out.points.push(format!(
                "{msg} Too many: it ran short of cards that do something."
            ));
            out.verdict = Some("Mostly bad luck with its draws: it drew too many free cards and too few that do something.".into());
        } else if gap <= -0.2 {
            out.points
                .push(format!("{msg} Too few: it could not pay for its cards."));
            out.verdict = Some(
                "Mostly bad luck with its draws: it drew too few free cards to pay for its others."
                    .into(),
            );
        } else {
            out.points
                .push(format!("{msg} Its draws were about normal."));
        }
    }
    // Expensive draws.
    let paid = |v: &[i64]| {
        let p: Vec<i64> = v.iter().copied().filter(|&c| c > 0).collect();
        (!p.is_empty()).then(|| p.iter().sum::<i64>() as f64 / p.len() as f64)
    };
    if let (Some(deck_avg), Some(drawn_avg)) = (paid(&costs), paid(&drawn_costs)) {
        if drawn_avg >= deck_avg * 1.3 && drawn_avg - deck_avg >= 1.0 {
            out.points.push(format!(
                "Its draws were expensive: they cost {drawn_avg:.1} on average where its deck averages {deck_avg:.1}."
            ));
            if out.verdict.is_none() {
                out.verdict = Some(
                    "Mostly bad luck with its draws: it drew its most expensive cards.".into(),
                );
            }
        }
    }
    out
}

struct Matchup {
    bad: bool,
    text: String,
    short: String,
}

/// The decks' main elements and how they stand against each other.
fn matchup(def: &GameDef, decks: &[Vec<String>], loser: usize, winner: usize) -> Option<Matchup> {
    let main = |p: usize| -> Option<String> {
        let deck = decks.get(p)?;
        let mut counts: HashMap<String, usize> = HashMap::new();
        for id in deck {
            if let Some(c) = def.cards.get(id) {
                for e in def.elements_of(c) {
                    *counts.entry(e).or_default() += 1;
                }
            }
        }
        let (e, n) = counts
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))?;
        (n * 2 >= deck.len()).then_some(e)
    };
    let (mine, theirs) = (main(loser)?, main(winner)?);
    if mine == theirs {
        return None;
    }
    let says = |a: &str, b: &str| -> Option<String> {
        def.element_data
            .get(a)
            .and_then(|d| d.relations.get(b))
            .map(|s| s.to_lowercase())
    };
    let (m, t) = (def.element_name(&mine), def.element_name(&theirs));
    let bad = says(&theirs, &mine).as_deref() == Some("strong")
        || says(&mine, &theirs).as_deref() == Some("weak");
    let good = says(&mine, &theirs).as_deref() == Some("strong")
        || says(&theirs, &mine).as_deref() == Some("weak");
    if bad {
        let short = format!("its {m} deck is weak against {t}.");
        Some(Matchup {
            bad: true,
            text: format!("Its deck is mostly {m} and the winner's mostly {t}: {short}"),
            short,
        })
    } else if good {
        Some(Matchup {
            bad: false,
            text: format!("Its deck is mostly {m}, which is strong against the winner's {t}, so the matchup favoured it."),
            short: String::new(),
        })
    } else {
        None
    }
}
