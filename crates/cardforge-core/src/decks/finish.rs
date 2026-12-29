//! "Finish my deck": cards that fill a deck's gaps in cost, card type and
//! element, up to a legal size. Every suggestion is checked against the
//! game's own deck rules, and what a deck should look like is learned from
//! the game's other valid decks, so nothing here knows any one game.

use super::{check_kind, facts, leader_stats_for, matches, CardFacts};
use super::{Deck, DeckEntry, DeckKind, DeckReport, ProblemKind};
use crate::engine::ai::AiProfile;
use crate::engine::GameDef;
use crate::error::CoreResult;
use crate::project::Project;
use crate::setup::cards::kept_out;
use crate::setup::model::*;
use crate::setup::refs::State;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The size to fill a deck to when the rules set neither a minimum nor a
/// maximum.
const FALLBACK_SIZE: u32 = 40;
/// Costs from here on are one group.
const COST_CAP: usize = 10;
/// Other decks to learn from, at most.
const MAX_EXAMPLES: usize = 20;
/// Most cards one run adds.
const MAX_ADDED: u32 = 500;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FinishRequest {
    pub cards: Vec<DeckEntry>,
    pub leader_id: Option<String>,
    pub kind: DeckKind,
    pub format_id: Option<String>,
    /// Cards the finished deck should have; none: the smallest legal size.
    pub target: Option<u32>,
    /// Cards not to suggest.
    pub exclude: Vec<String>,
    /// The saved deck being finished, so it is not learned from.
    pub deck_id: Option<String>,
}

impl FinishRequest {
    /// The decks to learn from: the others of the same format and kind.
    pub fn examples<'a>(
        &self,
        decks: impl IntoIterator<Item = &'a Deck>,
    ) -> Vec<(Vec<DeckEntry>, Option<String>)> {
        decks
            .into_iter()
            .filter(|d| {
                d.format_id == self.format_id
                    && d.kind == self.kind
                    && Some(&d.id) != self.deck_id.as_ref()
            })
            .map(|d| (d.cards.clone(), d.leader_id.clone()))
            .collect()
    }
}

/// Suggest cards for a deck of the open project.
pub fn for_project(project: &Project, req: &FinishRequest) -> CoreResult<FinishPlan> {
    let decks = super::list(project.db())?;
    let state = State::load(&project.db().conn())?;
    finish(state, req, &req.examples(&decks), None)
}

/// Copies of a card to add, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub card_id: String,
    pub count: u32,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishPlan {
    pub adds: Vec<Suggestion>,
    pub size_before: u32,
    /// The size aimed for.
    pub target: u32,
    /// The deck with every suggestion added.
    pub after: DeckReport,
    /// Whether the shape was learned from other decks (else from the
    /// project's cards).
    pub learned_from_decks: usize,
}

/// Share of the deck by card type, and of its costed cards by cost.
#[derive(Default)]
struct Shape {
    types: HashMap<String, f64>,
    costs: Vec<f64>,
}

struct Candidate<'a> {
    facts: CardFacts<'a>,
    elements: Vec<String>,
    cost: Option<usize>,
    worth: f64,
}

/// A card's whole cost (cost and element cost fields together), or none
/// when its type has no cost field.
fn total_cost(f: &CardFacts<'_>) -> Option<usize> {
    let mut has = false;
    let mut sum = 0.0;
    for field in &f.ty?.fields {
        if !matches!(field.kind, FieldKind::Cost | FieldKind::ElementCost) {
            continue;
        }
        has = true;
        if let Some(o) = f.card.values.get(&field.id).and_then(|v| v.as_object()) {
            sum += o
                .values()
                .filter(|v| !is_x(v))
                .filter_map(|v| v.as_f64())
                .filter(|n| *n > 0.0)
                .sum::<f64>();
        }
    }
    has.then_some((sum as usize).min(COST_CAP))
}

/// Suggest cards for a deck. `examples` are the game's other decks of the
/// same format and kind; only valid ones count. `limits` are the copies the
/// player may use of a card (cards not named: as many as the rules allow).
pub fn finish(
    mut state: State,
    req: &FinishRequest,
    examples: &[(Vec<DeckEntry>, Option<String>)],
    limits: Option<&HashMap<String, u32>>,
) -> CoreResult<FinishPlan> {
    state.rules.use_format(req.format_id.as_deref())?;
    let state = &state;
    let leader = req
        .leader_id
        .as_deref()
        .filter(|_| state.rules.deck.leader.is_some());
    let check = |cards: &[DeckEntry]| check_kind(state, cards, leader, req.kind);
    let mut cards: Vec<DeckEntry> = vec![];
    for e in req.cards.iter().filter(|e| e.count > 0) {
        match cards.iter_mut().find(|x| x.card_id == e.card_id) {
            Some(x) => x.count += e.count,
            None => cards.push(e.clone()),
        }
    }
    let before = check(&cards);
    let target = wanted_size(&before, req.target);

    let worth = GameDef::from_state(state)
        .ok()
        .map(|d| AiProfile::study(&d, &[]));
    let mut all: HashMap<&str, Candidate<'_>> = HashMap::new();
    for c in state.cards.iter().filter(|c| c.deleted_at.is_none()) {
        let facts = facts(state, c);
        all.insert(
            c.id.as_str(),
            Candidate {
                elements: facts.identity().into_iter().collect(),
                cost: total_cost(&facts),
                worth: worth.as_ref().map_or(1.0, |w| w.card_worth(&c.id)),
                facts,
            },
        );
    }
    let best_worth = all.values().map(|c| c.worth).fold(0.0, f64::max).max(0.01);

    let own = deck_elements(state, &all, &cards, leader, &before);
    let mut open: Vec<&str> = all
        .keys()
        .copied()
        .filter(|id| !kept_out(state, all[id].facts.card))
        .filter(|id| Some(*id) != leader && !req.exclude.iter().any(|x| x == id))
        .collect();
    // In a fixed order, so equal cards are always taken the same way.
    open.sort_by(|a, b| {
        let name = |id: &str| all[id].facts.card.name.as_str();
        name(a).cmp(name(b)).then(a.cmp(b))
    });

    let good: Vec<&Vec<DeckEntry>> = examples
        .iter()
        .take(MAX_EXAMPLES)
        .filter(|(cards, l)| {
            !cards.is_empty() && check_kind(state, cards, l.as_deref(), req.kind).valid
        })
        .map(|(cards, _)| cards)
        .collect();
    let shape = if good.is_empty() {
        let fitting: Vec<DeckEntry> = open
            .iter()
            .filter(|id| own.is_empty() || all[**id].elements.iter().all(|e| own.contains(e)))
            .map(|id| DeckEntry {
                card_id: id.to_string(),
                count: 1,
            })
            .collect();
        shape_of(&all, &[&fitting])
    } else {
        shape_of(&all, &good)
    };
    let mix = element_mix(&all, &cards, &own);
    let needs = rules_with_minimum(state, leader, req.kind);

    let start = Counts::of(&all, &cards);
    let mut now = Counts::of(&all, &cards);
    let mut size = before.size;
    let mut adds: Vec<Suggestion> = vec![];
    let mut closed: HashSet<&str> = HashSet::new();
    while size < target && size - before.size < MAX_ADDED {
        let short: Vec<&DeckRule> = needs
            .iter()
            .filter(|r| count_matching(&all, &cards, r) < r.min.unwrap_or(0))
            .collect();
        let mut pick: Option<(&str, f64, Vec<String>)> = None;
        for id in open.iter().copied().filter(|id| !closed.contains(id)) {
            let c = &all[id];
            let have = cards
                .iter()
                .find(|e| e.card_id == id)
                .map_or(0, |e| e.count);
            let mut score = 0.7 * c.worth / best_worth;
            let mut why = vec![];
            for r in &short {
                if r.filters().any(|f| matches(&c.facts, f)) {
                    score += 4.0;
                    why.push(format!("{} needs at least {}", r.name, r.min.unwrap_or(0)));
                }
            }
            let ty = c.facts.card.card_type_id.as_str();
            let want = shape.types.get(ty).copied().unwrap_or(0.0) * target as f64;
            let gap = gap(want, now.types.get(ty).copied().unwrap_or(0));
            score += 3.0 * gap;
            let had = start.types.get(ty).copied().unwrap_or(0);
            if gap > 0.25 && want.round() as u32 > had {
                let name = state.name_of(SetupKind::CardType, ty).unwrap_or("cards");
                why.push(format!("{name}: {had} of about {}", want.round()));
            }
            if let Some(cost) = c.cost {
                // Aim at as many costed cards as the deck will have.
                let costed = now.costed as f64 + (target - size) as f64;
                let want = shape.costs.get(cost).copied().unwrap_or(0.0) * costed;
                let g = self::gap(want, now.costs[cost]);
                score += 2.0 * g;
                if g > 0.25 && now.costed > 0 {
                    let plus = if cost == COST_CAP { " or more" } else { "" };
                    why.push(format!("few cards cost {cost}{plus}"));
                }
            }
            let strange = if own.is_empty() {
                0
            } else {
                c.elements.iter().filter(|e| !own.contains(*e)).count()
            };
            score -= 5.0 * strange as f64;
            if strange == 0 && !c.elements.is_empty() && own.len() > 1 {
                let g = c
                    .elements
                    .iter()
                    .map(|e| mix.get(e).copied().unwrap_or(0.0) - now.share(ty, e))
                    .sum::<f64>()
                    / c.elements.len() as f64;
                score += g;
                if g > 0.2 {
                    let names = super::names(state, &c.elements);
                    why.push(format!("more {}", names.join(" and ")));
                }
            }
            // Several copies of a card make a deck steadier, up to a point.
            score += match have {
                0 => 0.0,
                1..=3 => 0.5,
                n => -0.15 * (n as f64 - 3.0),
            };
            if why.is_empty() {
                why.push(if have > 0 {
                    "more copies of a card you use".into()
                } else {
                    "fits the deck".into()
                });
            }
            if pick.as_ref().is_none_or(|(_, s, _)| score > *s + 1e-9) {
                pick = Some((id, score, why));
            }
        }
        let Some((id, _, why)) = pick else { break };
        let mut next = cards.clone();
        match next.iter_mut().find(|e| e.card_id == id) {
            Some(e) => e.count += 1,
            None => next.push(DeckEntry {
                card_id: id.to_string(),
                count: 1,
            }),
        }
        let copies = next.iter().find(|e| e.card_id == id).map_or(0, |e| e.count);
        let too_many = limits
            .and_then(|l| l.get(id))
            .is_some_and(|max| copies > *max);
        // More cards never fix what keeps a card out, so it stays out.
        if too_many || !allowed(id, &check(&next), &before) {
            closed.insert(id);
            continue;
        }
        cards = next;
        size += 1;
        now = Counts::of(&all, &cards);
        match adds.iter_mut().find(|a| a.card_id == id) {
            Some(a) => a.count += 1,
            None => adds.push(Suggestion {
                card_id: id.to_string(),
                count: 1,
                reasons: why,
            }),
        }
    }
    Ok(FinishPlan {
        adds,
        size_before: before.size,
        target,
        after: check(&cards),
        learned_from_decks: good.len(),
    })
}

/// How far a count is from what is wanted: 1 when nothing is there yet, 0
/// when it is reached, down to -1 when there is twice as much.
fn gap(want: f64, have: u32) -> f64 {
    if want < 0.5 {
        return if have == 0 { -0.5 } else { -1.0 };
    }
    ((want - have as f64) / want).clamp(-1.0, 1.0)
}

fn wanted_size(r: &DeckReport, asked: Option<u32>) -> u32 {
    let least = match (r.min_size, r.max_size) {
        (0, None) => FALLBACK_SIZE,
        (0, Some(max)) => max.min(FALLBACK_SIZE),
        (n, _) => n,
    };
    let n = asked.unwrap_or(least.max(r.size));
    r.max_size.map_or(n, |max| n.min(max))
}

/// Whether adding a card kept the deck's problems to those it had.
fn allowed(id: &str, after: &DeckReport, before: &DeckReport) -> bool {
    after.problems.iter().all(|p| match p.kind {
        ProblemKind::TooFew | ProblemKind::Leader => true,
        ProblemKind::TooMany | ProblemKind::ElementCount => {
            before.problems.iter().any(|b| b.kind == p.kind)
        }
        _ => !p.card_ids.iter().any(|c| c == id),
    })
}

/// The elements to build with: the leader's when cards must match it, else
/// the deck's own, else the leader's, else the two with the best cards.
fn deck_elements(
    state: &State,
    all: &HashMap<&str, Candidate<'_>>,
    cards: &[DeckEntry],
    leader: Option<&str>,
    report: &DeckReport,
) -> HashSet<String> {
    if let Some(l) = &report.leader {
        if !l.allowed_elements.is_empty() {
            return l.allowed_elements.iter().cloned().collect();
        }
    }
    let used: HashSet<String> = cards
        .iter()
        .filter_map(|e| all.get(e.card_id.as_str()))
        .flat_map(|c| c.elements.iter().cloned())
        .collect();
    if !used.is_empty() {
        return used;
    }
    if let Some(c) = leader.and_then(|l| all.get(l)) {
        if !c.elements.is_empty() {
            return c.elements.iter().cloned().collect();
        }
    }
    let rules = &state.rules.deck;
    let mut score: BTreeMap<&str, f64> = BTreeMap::new();
    for c in all.values() {
        for e in &c.elements {
            if rules.allowed_elements.is_empty() || rules.allowed_elements.contains(e) {
                *score.entry(e).or_default() += c.worth;
            }
        }
    }
    let mut best: Vec<(&str, f64)> = score.into_iter().collect();
    best.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
    best.into_iter()
        .take(rules.max_elements.map_or(2, |n| n.clamp(1, 2)) as usize)
        .map(|(e, _)| e.to_string())
        .collect()
}

/// Rules that ask for at least some cards of a kind.
fn rules_with_minimum(state: &State, leader: Option<&str>, kind: DeckKind) -> Vec<DeckRule> {
    let stats = leader_stats_for(state, leader);
    let deck = &state.rules.deck;
    let mut out = match (kind, &deck.secondary) {
        (DeckKind::Secondary, Some(s)) => {
            let mut r = s.custom.clone();
            r.extend(stats.map(|s| s.secondary_deck_rules).unwrap_or_default());
            r
        }
        _ => {
            let mut r = deck.custom.clone();
            r.extend(stats.map(|s| s.deck_rules).unwrap_or_default());
            r
        }
    };
    out.retain(|r| r.min.unwrap_or(0) > 0);
    out
}

fn shape_of(all: &HashMap<&str, Candidate<'_>>, decks: &[&Vec<DeckEntry>]) -> Shape {
    let mut out = Shape {
        costs: vec![0.0; COST_CAP + 1],
        ..Default::default()
    };
    for d in decks {
        let c = Counts::of(all, d);
        let total: u32 = c.types.values().sum();
        for (t, n) in &c.types {
            *out.types.entry(t.to_string()).or_default() +=
                *n as f64 / total.max(1) as f64 / decks.len() as f64;
        }
        for (i, n) in c.costs.iter().enumerate() {
            out.costs[i] += *n as f64 / c.costed.max(1) as f64 / decks.len() as f64;
        }
    }
    out
}

/// Each element's share of the deck's cards with an element (even shares
/// for a deck without any), to keep new cards in the same balance.
fn element_mix(
    all: &HashMap<&str, Candidate<'_>>,
    cards: &[DeckEntry],
    own: &HashSet<String>,
) -> HashMap<String, f64> {
    let mut n: HashMap<String, f64> = own.iter().map(|e| (e.clone(), 0.0)).collect();
    for e in cards {
        for x in all.get(e.card_id.as_str()).iter().flat_map(|c| &c.elements) {
            *n.entry(x.clone()).or_default() += e.count as f64;
        }
    }
    let sum: f64 = n.values().sum();
    let even = 1.0 / n.len().max(1) as f64;
    n.values_mut()
        .for_each(|v| *v = if sum > 0.0 { *v / sum } else { even });
    n
}

#[derive(Default)]
struct Counts<'a> {
    types: HashMap<&'a str, u32>,
    costs: Vec<u32>,
    costed: u32,
    /// Card type and element -> cards; and per type the sum over elements.
    elements: HashMap<(&'a str, &'a str), u32>,
    with_element: HashMap<&'a str, u32>,
}

impl<'a> Counts<'a> {
    fn of(all: &'a HashMap<&str, Candidate<'a>>, cards: &[DeckEntry]) -> Counts<'a> {
        let mut out = Counts {
            costs: vec![0; COST_CAP + 1],
            ..Default::default()
        };
        for e in cards {
            let Some(c) = all.get(e.card_id.as_str()) else {
                continue;
            };
            let t = c.facts.card.card_type_id.as_str();
            *out.types.entry(t).or_default() += e.count;
            if let Some(cost) = c.cost {
                out.costs[cost] += e.count;
                out.costed += e.count;
            }
            for x in &c.elements {
                *out.elements.entry((t, x.as_str())).or_default() += e.count;
                *out.with_element.entry(t).or_default() += e.count;
            }
        }
        out
    }

    fn share(&self, ty: &str, element: &str) -> f64 {
        let n = self.elements.get(&(ty, element)).copied().unwrap_or(0);
        n as f64 / self.with_element.get(ty).copied().unwrap_or(0).max(1) as f64
    }
}

/// Copies in the deck a deck rule counts.
fn count_matching(all: &HashMap<&str, Candidate<'_>>, cards: &[DeckEntry], rule: &DeckRule) -> u32 {
    cards
        .iter()
        .filter(|e| {
            all.get(e.card_id.as_str())
                .is_some_and(|c| rule.filters().any(|f| matches(&c.facts, f)))
        })
        .map(|e| e.count)
        .sum()
}
