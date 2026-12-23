//! Steps all players take part in while an ability resolves: bidding and
//! voting. Each player answers in turn through the same "stop, ask, resolve
//! again" as other decisions. Secret answers are marked in the waiting
//! ability until they are shown, so views, the log and the computer opponent
//! never get to know them early.

use super::effects::{Exec, Paused};
use super::types::*;
use super::{rng, Runner};
use crate::setup::model::*;

/// Most different bids a player picks from at once.
const MAX_BIDS: i64 = 50;

/// The answer that picks no card.
const NO_CARD: &str = "No card";

/// How the decision keys of bids start.
pub(crate) const BID_KEY: &str = "bid:";

impl Runner<'_> {
    /// Players still in the match who take part, starting with the
    /// ability's controller and going on in turn order.
    pub(crate) fn taking_part(&self, who: Owner, controller: usize) -> Vec<usize> {
        let n = self.s.players.len();
        (0..n)
            .map(|k| (controller + k) % n)
            .filter(|p| self.s.players[*p].outcome.is_none())
            .filter(|p| self.def.is_who(who, controller, *p))
            .collect()
    }

    /// One player's answer, or `None` when the ability stopped to ask.
    fn ask_player(
        &mut self,
        key: String,
        player: usize,
        prompt: String,
        labels: Vec<String>,
        secret: bool,
        ex: &Exec,
    ) -> Option<usize> {
        let key = ex.decision_key(&key);
        if let Some(i) = ex.decisions.get(&key) {
            return Some((*i).min(labels.len().saturating_sub(1)));
        }
        self.pause = Some(Paused {
            spaces: vec![],
            key,
            player,
            prompt: self.each_prompt(prompt, ex),
            labels,
            secret,
        });
        None
    }

    /// Everybody may know this player's answer from now on.
    fn show_answer(&mut self, key: &str, ex: &Exec) {
        self.revealed.insert(ex.decision_key(key));
    }

    /// Several players tied: who wins, in the order they were asked.
    fn break_tie(&mut self, tied: &[usize], tie: TieBreak) -> Option<usize> {
        match (tied, tie) {
            ([], _) => None,
            ([one], _) => Some(*one),
            (_, TieBreak::Nobody) => None,
            (_, TieBreak::Controller) => Some(tied[0]),
            (_, TieBreak::Random) => {
                Some(tied[rng::below(&mut self.s.rng, tied.len() as u64) as usize])
            }
        }
    }

    pub(crate) fn bid(&mut self, step: &Step, ex: &Exec) {
        let Step::Bid {
            key,
            prompt,
            resource,
            who,
            secret,
            min,
            all_pay,
            tie,
            then,
            otherwise,
        } = step
        else {
            return;
        };
        if !self.resolving || ex.ongoing.is_some() {
            return;
        }
        let name = self.def.resource_name(resource);
        let least = self.number_of(min, ex).max(1);
        let ask = if prompt.is_empty() {
            format!("How much {name} do you bid?")
        } else {
            prompt.clone()
        };
        let bidders = self.taking_part(*who, ex.controller);
        let has = |r: &Self, p: usize| {
            r.s.players[p]
                .resources
                .get(resource)
                .copied()
                .unwrap_or(0)
                .max(0)
        };
        // What each bidder has bid so far (0: nothing).
        let mut bids: Vec<i64> = vec![0; bidders.len()];
        if *secret {
            let mut asked = vec![];
            for (i, p) in bidders.iter().enumerate() {
                let most = has(self, *p).min(least + MAX_BIDS - 1);
                if most < least {
                    continue;
                }
                let mut labels = vec!["No bid".to_string()];
                labels.extend((least..=most).map(|n| n.to_string()));
                let k = format!("{BID_KEY}{key}:p{p}");
                let Some(pick) = self.ask_player(k.clone(), *p, ask.clone(), labels, true, ex)
                else {
                    return;
                };
                asked.push(k);
                bids[i] = if pick == 0 {
                    0
                } else {
                    least + pick as i64 - 1
                };
            }
            for k in asked {
                self.show_answer(&k, ex);
            }
        } else {
            let mut left: Vec<usize> = (0..bidders.len()).collect();
            let mut high = 0;
            let mut round = 0;
            while !left.is_empty() && !(high > 0 && left.len() == 1) {
                round += 1;
                for i in left.clone() {
                    // Everyone else has passed: the bid stands.
                    if high > 0 && left.len() == 1 {
                        break;
                    }
                    let p = bidders[i];
                    let from = (high + 1).max(least);
                    let most = has(self, p).min(from + MAX_BIDS - 1);
                    if most < from {
                        left.retain(|x| *x != i);
                        continue;
                    }
                    let mut labels = vec!["Pass".to_string()];
                    labels.extend((from..=most).map(|n| n.to_string()));
                    let prompt = if high > 0 {
                        format!("{ask} The highest bid is {high}.")
                    } else {
                        ask.clone()
                    };
                    let k = format!("{BID_KEY}{key}:{round}:p{p}");
                    let Some(pick) = self.ask_player(k, p, prompt, labels, false, ex) else {
                        return;
                    };
                    if pick == 0 {
                        left.retain(|x| *x != i);
                        self.note(format!("Player {} passes.", p + 1));
                    } else {
                        high = from + pick as i64 - 1;
                        bids[i] = high;
                        self.note(format!("Player {} bids {high} {name}.", p + 1));
                    }
                }
            }
        }

        let high = bids.iter().copied().max().unwrap_or(0);
        if *secret {
            let all: Vec<String> = bidders
                .iter()
                .zip(&bids)
                .map(|(p, n)| match n {
                    0 => format!("Player {} no bid", p + 1),
                    n => format!("Player {} {n}", p + 1),
                })
                .collect();
            self.note(format!("{name} bids: {}.", all.join(", ")));
        }
        let tied: Vec<usize> = bidders
            .iter()
            .zip(&bids)
            .filter(|(_, n)| high > 0 && **n == high)
            .map(|(p, _)| *p)
            .collect();
        let winner = self.break_tie(&tied, *tie);
        for (p, n) in bidders.iter().zip(&bids) {
            if *n > 0 && (*all_pay || winner == Some(*p)) {
                let have = self.s.players[*p]
                    .resources
                    .get(resource)
                    .copied()
                    .unwrap_or(0);
                self.set_resource(*p, resource, have - n);
            }
        }
        self.results
            .insert(key.clone(), if winner.is_some() { high } else { 0 });
        let mut inner = ex.clone();
        let players = |list: Vec<usize>| -> Vec<TargetValue> {
            list.into_iter()
                .map(|player| TargetValue::Player { player })
                .collect()
        };
        let others = bidders
            .iter()
            .copied()
            .filter(|p| Some(*p) != winner)
            .collect();
        inner
            .targets
            .insert(key.clone(), players(winner.into_iter().collect()));
        inner
            .targets
            .insert(format!("{key}{OTHERS_SUFFIX}"), players(others));
        match winner {
            Some(p) => {
                self.note(format!("Player {} wins with {high} {name}.", p + 1));
                self.luck
                    .push(format!("Player {} won with {high} {name}", p + 1));
                self.exec_steps(then, &inner);
            }
            None => {
                self.note("Nobody wins the bidding.");
                self.luck.push("nobody won the bidding".into());
                self.exec_steps(otherwise, &inner);
            }
        }
    }

    pub(crate) fn vote(&mut self, step: &Step, ex: &Exec) {
        let Step::Vote {
            key,
            prompt,
            who,
            secret,
            tie,
            options,
        } = step
        else {
            return;
        };
        if !self.resolving || ex.ongoing.is_some() || options.is_empty() {
            return;
        }
        let ask = if prompt.is_empty() {
            "Vote for one".to_string()
        } else {
            prompt.clone()
        };
        let labels: Vec<String> = options.iter().map(|o| o.label.clone()).collect();
        let mut votes: Vec<(usize, usize)> = vec![];
        let mut asked = vec![];
        for p in self.taking_part(*who, ex.controller) {
            let prompt = if *secret || votes.is_empty() {
                ask.clone()
            } else {
                let so_far: Vec<String> = votes
                    .iter()
                    .map(|(q, o)| format!("Player {}: {}", q + 1, labels[*o]))
                    .collect();
                format!("{ask} (votes so far: {})", so_far.join(", "))
            };
            let k = format!("vote:{key}:p{p}");
            let Some(pick) = self.ask_player(k.clone(), p, prompt, labels.clone(), *secret, ex)
            else {
                return;
            };
            asked.push(k);
            votes.push((p, pick));
        }
        for k in asked {
            self.show_answer(&k, ex);
        }
        for (p, o) in &votes {
            self.note(format!("Player {} votes for \"{}\".", p + 1, labels[*o]));
        }
        let count = |o: usize| votes.iter().filter(|v| v.1 == o).count();
        let most = (0..options.len()).map(count).max().unwrap_or(0);
        let tied: Vec<usize> = (0..options.len())
            .filter(|o| most > 0 && count(*o) == most)
            .collect();
        let winner = if tied.len() > 1 && *tie == TieBreak::Controller {
            let tied_labels = tied.iter().map(|o| labels[*o].clone()).collect();
            let k = format!("vote:{key}:tie");
            let prompt = "The vote is tied. Choose one".to_string();
            match self.ask_player(k, ex.controller, prompt, tied_labels, false, ex) {
                Some(i) => Some(tied[i]),
                None => return,
            }
        } else {
            self.break_tie(&tied, *tie)
        };
        self.results
            .insert(key.clone(), if winner.is_some() { most as i64 } else { 0 });
        let Some(w) = winner else {
            self.note("The vote is tied, so nothing is chosen.");
            self.luck.push("the vote was tied".into());
            return;
        };
        self.note(format!("\"{}\" wins the vote.", labels[w]));
        self.luck.push(format!("\"{}\" won the vote", labels[w]));
        let mut inner = ex.clone();
        inner.targets.insert(
            key.clone(),
            votes
                .iter()
                .filter(|v| v.1 == w)
                .map(|(player, _)| TargetValue::Player { player: *player })
                .collect(),
        );
        self.exec_steps(&options[w].steps, &inner);
    }

    /// Everyone picks in secret, then all picks are shown and used.
    pub(crate) fn secret_pick(&mut self, step: &Step, ex: &Exec) {
        let Step::SecretPick {
            key,
            prompt,
            who,
            pick,
            each,
            then,
        } = step
        else {
            return;
        };
        if !self.resolving || ex.ongoing.is_some() {
            return;
        }
        let ask = match pick {
            _ if !prompt.is_empty() => prompt.clone(),
            SecretKind::Option { .. } => "Pick one in secret".to_string(),
            SecretKind::Number { .. } => "Pick a number in secret".to_string(),
            SecretKind::Card { .. } => "Pick a card in secret".to_string(),
        };
        // Who picked, and which: an option, a number, or a card.
        let mut picks: Vec<(usize, i64)> = vec![];
        let mut asked = vec![];
        for p in self.taking_part(*who, ex.controller) {
            let mut cards = vec![];
            let labels: Vec<String> = match pick {
                SecretKind::Option { options } => options.iter().map(|o| o.label.clone()).collect(),
                SecretKind::Number { min, max, .. } => {
                    (*min..=*max).map(|n| n.to_string()).collect()
                }
                SecretKind::Card { filter, optional } => {
                    cards = self.own_cards(p, filter, ex);
                    if cards.is_empty() {
                        continue;
                    }
                    let mut names: Vec<String> = cards
                        .iter()
                        .map(|c| self.def.card_name(&self.s.instances[c].card_id))
                        .collect();
                    if *optional {
                        names.push(NO_CARD.into());
                    }
                    names
                }
            };
            let k = format!("secret:{key}:p{p}");
            let Some(i) = self.ask_player(k.clone(), p, ask.clone(), labels, true, ex) else {
                return;
            };
            asked.push(k);
            match pick {
                SecretKind::Option { .. } => picks.push((p, i as i64)),
                SecretKind::Number { min, .. } => picks.push((p, min + i as i64)),
                SecretKind::Card { .. } => {
                    if let Some(c) = cards.get(i) {
                        picks.push((p, i64::from(*c)));
                    }
                }
            }
        }
        for k in asked {
            self.show_answer(&k, ex);
        }
        for (p, n) in &picks {
            let what = match pick {
                SecretKind::Option { options } => format!("\"{}\"", options[*n as usize].label),
                SecretKind::Number { .. } => n.to_string(),
                SecretKind::Card { .. } => self
                    .s
                    .instances
                    .get(&(*n as InstanceId))
                    .map(|i| self.def.card_name(&i.card_id))
                    .unwrap_or_default(),
            };
            self.note(format!("Player {} picked {what}.", p + 1));
            self.luck.push(format!("Player {} picked {what}", p + 1));
        }
        let players = |list: Vec<usize>| -> Vec<TargetValue> {
            list.into_iter()
                .map(|player| TargetValue::Player { player })
                .collect()
        };
        let mut inner = ex.clone();
        let result = match pick {
            SecretKind::Option { .. } => {
                let mut kinds: Vec<i64> = picks.iter().map(|x| x.1).collect();
                kinds.sort_unstable();
                kinds.dedup();
                kinds.len() as i64
            }
            SecretKind::Number { lowest, .. } => {
                let all = picks.iter().map(|x| x.1);
                let best = if *lowest { all.min() } else { all.max() };
                let (won, others): (Vec<_>, Vec<_>) =
                    picks.iter().partition(|x| Some(x.1) == best);
                inner.targets.insert(
                    key.clone(),
                    players(won.into_iter().map(|x: (usize, i64)| x.0).collect()),
                );
                inner.targets.insert(
                    format!("{key}{OTHERS_SUFFIX}"),
                    players(others.into_iter().map(|x: (usize, i64)| x.0).collect()),
                );
                picks.iter().map(|x| x.1).sum()
            }
            SecretKind::Card { .. } => {
                let cards = picks.iter().map(|x| TargetValue::Card {
                    instance: x.1 as InstanceId,
                });
                inner.targets.insert(key.clone(), cards.collect());
                picks.len() as i64
            }
        };
        self.results.insert(key.clone(), result);
        for (p, n) in &picks {
            if self.pause.is_some() {
                return;
            }
            let (one, steps) = match pick {
                SecretKind::Option { options } => (None, &options[*n as usize].steps),
                SecretKind::Number { .. } => {
                    self.results.insert(key.clone(), *n);
                    (None, each)
                }
                SecretKind::Card { .. } => (Some(*n as InstanceId), each),
            };
            let run = Exec {
                each: Some(match one {
                    Some(instance) => TargetValue::Card { instance },
                    None => TargetValue::Player { player: *p },
                }),
                ..inner.clone()
            };
            self.exec_steps(steps, &run);
        }
        if self.pause.is_some() {
            return;
        }
        self.results.insert(key.clone(), result);
        self.exec_steps(then, &inner);
    }

    /// A player's own cards that match, in the filter's zone (their hand
    /// when it names none).
    fn own_cards(&self, player: usize, filter: &CardFilter, ex: &Exec) -> Vec<InstanceId> {
        let f = CardFilter {
            zone: Some(
                filter
                    .zone
                    .clone()
                    .unwrap_or_else(|| self.def.hand_zone.clone()),
            ),
            owner: FilterOwner::Any,
            ..filter.clone()
        };
        let eval = self.eval_for(ex);
        self.s
            .zones
            .iter()
            .filter(|z| Some(&z.zone_id) == f.zone.as_ref())
            .flat_map(|z| &z.cards)
            .filter_map(|c| self.s.instances.get(c))
            .filter(|i| i.controller == player && eval.matches(i, &f))
            .map(|i| i.id)
            .collect()
    }
}
