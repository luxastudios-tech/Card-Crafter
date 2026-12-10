//! The computer opponent. It plays any game made in CardForge, because it
//! knows no game rules of its own: it reads the game's rules (win
//! conditions, state checks, resources, costs and card stats) to decide what
//! a good position is, then tries its legal moves on a copy of the match and
//! keeps the best one. Every move it sends is an ordinary command, checked
//! by the engine like a person's.
//!
//! Fair play: before thinking, the AI makes a "belief" copy of the match in
//! which every card it may not see (the opponent's hand, both decks) is
//! shuffled among the unseen cards of the same player, and the random
//! generator is scrambled. It plans on that copy, so it never learns the
//! opponent's hand, the order of a deck or the result of a coin flip.
//!
//! Levels: Easy looks one move ahead and plays loosely; Medium plans several
//! moves of its turn and expects the opponent's best choices (blocks,
//! targets); Hard searches deeper, races the win conditions and checks
//! the opponent's likely reply to its plan. See docs/ai.md.

use super::def::GameDef;
use super::types::*;
use super::{playable_sources, rng, values, view, Game, Runner, Viewer, MULLIGAN_KEY};
use crate::setup::ability::Trigger;
use crate::setup::model::{
    Comparison, Condition, FieldKind, Owner, PlayFace, WinCondition, ZoneRole,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

/// How well the computer plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Hash)]
#[serde(rename_all = "camelCase")]
pub enum AiLevel {
    Easy,
    #[default]
    Medium,
    Hard,
}

impl AiLevel {
    pub fn name(self) -> &'static str {
        match self {
            AiLevel::Easy => "Easy",
            AiLevel::Medium => "Medium",
            AiLevel::Hard => "Hard",
        }
    }
}

/// How much thinking each level does.
#[derive(Debug, Clone)]
struct Settings {
    /// Moves of its own turn it plans ahead.
    depth: u32,
    /// Moves it looks further into at each step.
    beam: usize,
    /// Most simulated commands for one decision.
    sims: usize,
    /// Most thinking time for one decision.
    time: Duration,
    /// Random spread added to every score (Easy).
    noise: f64,
    /// Chance of playing a random legal move instead of the best (Easy).
    blunder: f64,
    /// Expect opponents to answer their choices (blocks, targets) as well as
    /// they can. Off: assume they pick the first option.
    smart_opponent: bool,
    /// Play out the opponent's likely next turn for the best plans.
    reply: bool,
    /// Guesses of the hidden cards each reply is averaged over.
    reply_samples: u32,
    /// How many distinct plans the reply look-ahead checks.
    reply_plans: usize,
    /// How many moves ahead the opponent plans in the reply look-ahead.
    reply_depth: u32,
    /// Expect opponents to use their answers (Response-speed cards and
    /// abilities) against its plays, when the game has responding.
    opponent_responds: bool,
    /// How much it values pushing the opponent toward losing, against
    /// keeping itself safe (1 = equal).
    aggression: f64,
    /// Most mulligans it takes.
    mulligans: u32,
    /// How much it counts cards that can hit a player directly as damage
    /// already on the way (0 = ignore them).
    pressure: f64,
    /// How much better than doing nothing a move must look.
    margin: f64,
    /// Position weights.
    w: Weights,
    /// Medium's human touch: among moves about as good as the best (within
    /// a few times this), pick one at random, favoring the better ones, so
    /// it does not play the same line like a machine.
    temperature: f64,
    /// How much it holds back small cards when the opponent's deck has a
    /// card that hits all of them at once (0 = ignore it).
    caution: f64,
}

impl Settings {
    fn for_level(level: AiLevel) -> Settings {
        let mut x = Self::base(level);
        // Developer tuning only: `CF_AI_HARD="depth=5,beam=6,reply=1,aggr=1.2,pressure=0.6"`
        // overrides Hard's settings for comparison runs (`profile_levels`).
        if level == AiLevel::Hard {
            if let Ok(v) = std::env::var("CF_AI_HARD") {
                for kv in v.split(',') {
                    let mut it = kv.split('=');
                    let (k, val) = (it.next().unwrap_or(""), it.next().unwrap_or("0"));
                    match k {
                        "reply" => x.reply = val == "1",
                        "depth" => x.depth = val.parse().unwrap(),
                        "beam" => x.beam = val.parse().unwrap(),
                        "aggr" => x.aggression = val.parse().unwrap(),
                        "pressure" => x.pressure = val.parse().unwrap(),
                        "samples" => x.reply_samples = val.parse().unwrap(),
                        "plans" => x.reply_plans = val.parse().unwrap(),
                        "rdepth" => x.reply_depth = val.parse().unwrap(),
                        "temp" => x.temperature = val.parse().unwrap(),
                        "caution" => x.caution = val.parse().unwrap(),
                        "respond" => x.opponent_responds = val == "1",
                        "sims" => x.sims = val.parse().unwrap(),
                        "margin" => x.margin = val.parse().unwrap(),
                        "mulligans" => x.mulligans = val.parse().unwrap(),
                        "w.goal" => x.w.goal = val.parse().unwrap(),
                        "w.hand" => x.w.hand = val.parse().unwrap(),
                        "w.life" => x.w.life = val.parse().unwrap(),
                        "w.power" => x.w.power = val.parse().unwrap(),
                        "w.tapped" => x.w.tapped = val.parse().unwrap(),
                        _ => {}
                    }
                }
            }
        }
        x
    }

    fn base(level: AiLevel) -> Settings {
        match level {
            AiLevel::Easy => Settings {
                depth: 1,
                beam: 0,
                sims: 400,
                time: Duration::from_secs(3),
                noise: 0.6,
                blunder: 0.12,
                smart_opponent: false,
                reply: false,
                reply_samples: 0,
                reply_plans: 0,
                reply_depth: 1,
                opponent_responds: false,
                aggression: 0.9,
                mulligans: 0,
                margin: 0.05,
                pressure: 0.0,
                w: Weights::default(),
                temperature: 0.0,
                caution: 0.0,
            },
            AiLevel::Medium => Settings {
                depth: 3,
                beam: 4,
                sims: 3_000,
                time: Duration::from_secs(10),
                noise: 0.0,
                blunder: 0.0,
                smart_opponent: true,
                reply: false,
                reply_samples: 0,
                reply_plans: 0,
                reply_depth: 1,
                opponent_responds: false,
                aggression: 1.0,
                mulligans: 1,
                margin: 0.02,
                pressure: 0.3,
                w: Weights::default(),
                temperature: 0.12,
                caution: 0.25,
            },
            AiLevel::Hard => Settings {
                depth: 4,
                beam: 5,
                sims: 12_000,
                time: Duration::from_secs(25),
                noise: 0.0,
                blunder: 0.0,
                smart_opponent: true,
                reply: true,
                reply_samples: 2,
                reply_plans: 3,
                reply_depth: 1,
                opponent_responds: true,
                aggression: 1.35,
                mulligans: 2,
                margin: 0.01,
                pressure: 0.6,
                w: Weights::default(),
                temperature: 0.0,
                caution: 0.5,
            },
        }
    }
}

/// How the AI weighs a position (in "cards"). The same for every level;
/// exposed for tuning by self-play.
#[derive(Debug, Clone)]
struct Weights {
    /// A whole goal, from safe to lost.
    goal: f64,
    /// A card in hand.
    hand: f64,
    /// A point of a stat that keeps a card alive.
    life: f64,
    /// A point of a strength stat.
    power: f64,
    /// Share of a fighter's worth lost while it is tapped.
    tapped: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Weights {
            goal: GOAL_WEIGHT,
            hand: HAND_CARD,
            life: 0.25,
            power: 0.3,
            tapped: 0.15,
        }
    }
}

/// A goal read from a win condition.
#[derive(Debug, Clone)]
enum Goal {
    /// Lose when the resource is at or below `value`; `span` is how far it
    /// starts from there.
    KeepAbove { resource: String, value: i64, span: f64 },
    /// Win when the resource reaches `value`, starting from `start`.
    Reach { resource: String, value: i64, start: i64 },
    /// Lose when drawing from an empty zone.
    KeepCards { zone: String },
    /// Most of the resource when the turn limit is reached wins.
    Lead { resource: String, turns: u32 },
    /// A condition win (or loss) rule.
    Condition { condition: Condition, win: bool },
}

/// What the AI learned about the game before the match ("studying"): its
/// goals, what each card stat means, and what each card is worth.
#[derive(Debug, Clone)]
pub struct AiProfile {
    goals: Vec<Goal>,
    /// Number fields that keep a card alive (state checks, damage targets).
    life_fields: HashSet<String>,
    /// Number fields used as amounts (attack-like stats).
    power_fields: HashSet<String>,
    /// Value of each card from its costs and abilities, before stats.
    card_base: HashMap<String, f64>,
    /// Average worth of a card in the decks (for cards it cannot see).
    average_card: f64,
    /// Card stats that damage a goal resource directly (an attack on the
    /// player), by resource: the AI counts them as pressure on that goal.
    face_fields: HashMap<String, HashSet<String>>,
    /// Activated abilities that only make resources or elements (a land's
    /// "tap: add one mana"). The AI uses them to pay for something, never
    /// on their own.
    mana_abilities: HashSet<String>,
    /// Cards that can be played in response (when the game has responding).
    response_cards: HashSet<String>,
    /// Weight of one unit of each spendable resource.
    resource_weight: HashMap<String, f64>,
    /// Share of cards that cost nothing (lands, sources), per deck.
    free_share: Vec<f64>,
    /// The game has luck in its abilities (coin flips, random picks, or
    /// custom effects, which may use randomness): plans are judged on the
    /// average of several outcomes.
    luck: bool,
    /// Per player: cards in their deck that need an element none of the
    /// deck's mana sources makes (such a card can never be paid for).
    no_source: Vec<HashSet<String>>,
    /// Cards that hit every enemy card at once ("1 damage to each enemy
    /// Unit"): the stat they lower and by how much (`i64::MAX` destroys).
    sweepers: HashMap<String, (String, i64)>,
    /// Plain summary of what it learned, for the test bench.
    pub summary: Vec<String>,
}

/// Most outcomes averaged for a move whose result depends on luck.
const LUCK_SAMPLES: u64 = 16;

/// Score of a won match; earlier wins score a little higher.
const WIN: f64 = 10_000.0;
/// How much a whole goal (from safe to lost) is worth, in cards.
const GOAL_WEIGHT: f64 = 12.0;
/// A card in hand, in cards.
const HAND_CARD: f64 = 0.9;

impl AiProfile {
    /// Read the rules and the decks in the match.
    pub fn study(def: &GameDef, decks: &[Vec<String>]) -> AiProfile {
        let mut summary = vec![];
        let mut goals = vec![];
        let mut goal_resources = HashSet::new();
        for w in &def.rules.win_conditions {
            match w {
                WinCondition::ResourceAtOrBelow { resource_id, value } => {
                    let start = def
                        .resource(resource_id)
                        .map(|r| r.data.starting_value)
                        .unwrap_or(0);
                    let span = ((start - value) as f64).max(1.0);
                    goals.push(Goal::KeepAbove {
                        resource: resource_id.clone(),
                        value: *value,
                        span,
                    });
                    goal_resources.insert(resource_id.clone());
                    summary.push(format!(
                        "Bring the opponent's {} to {} or less, and keep its own above it.",
                        def.resource_name(resource_id),
                        value
                    ));
                }
                WinCondition::ResourceAtOrAbove { resource_id, value } => {
                    let start = def
                        .resource(resource_id)
                        .map(|r| r.data.starting_value)
                        .unwrap_or(0);
                    goals.push(Goal::Reach {
                        resource: resource_id.clone(),
                        value: *value,
                        start,
                    });
                    goal_resources.insert(resource_id.clone());
                    summary.push(format!(
                        "Reach {} {} first.",
                        value,
                        def.resource_name(resource_id)
                    ));
                }
                WinCondition::EmptyZoneDraw { zone } => {
                    goals.push(Goal::KeepCards { zone: zone.clone() });
                    summary.push(format!(
                        "Do not run out of cards in the {}.",
                        def.zone_name(zone)
                    ));
                }
                WinCondition::TurnLimit { turns, resource_id } => {
                    if let Some(r) = resource_id {
                        goals.push(Goal::Lead {
                            resource: r.clone(),
                            turns: *turns,
                        });
                        goal_resources.insert(r.clone());
                        summary.push(format!(
                            "Have the most {} after {} turns.",
                            def.resource_name(r),
                            turns
                        ));
                    }
                }
                WinCondition::Condition {
                    condition, result, ..
                } => {
                    let win = *result == crate::setup::model::WinResult::Win;
                    goals.push(Goal::Condition {
                        condition: condition.clone(),
                        win,
                    });
                    summary.push(if win {
                        "Work toward the game's win condition.".into()
                    } else {
                        "Stay clear of the game's losing condition.".into()
                    });
                }
                WinCondition::Custom { .. } => {
                    summary.push(
                        "A win condition written in words cannot be read; it plays for board strength there."
                            .into(),
                    );
                }
            }
        }
        if goals.is_empty() {
            summary.push("The game has no win condition it can read; it plays for board strength.".into());
        }

        // What the stats mean: fields that state checks remove cards by, or
        // that damage lowers, keep cards alive; fields used as amounts are
        // their strength.
        let mut life_fields: HashSet<String> =
            def.rules.state_checks.iter().map(|c| c.field.clone()).collect();
        let mut power_fields = HashSet::new();
        let mut face_fields: HashMap<String, HashSet<String>> = HashMap::new();
        let mut scan = |v: &serde_json::Value| {
            collect_fields(v, &mut life_fields, &mut power_fields);
            collect_face(v, &mut face_fields);
        };
        for (_, t) in def.card_types.values() {
            for a in &t.abilities {
                if let Ok(v) = serde_json::to_value(a) {
                    scan(&v);
                }
            }
        }
        for list in def.card_abilities.values() {
            for a in list {
                if let Ok(v) = serde_json::to_value(a) {
                    scan(&v);
                }
            }
        }
        for (_, _, k) in &def.keywords {
            if let Ok(v) = serde_json::to_value(k) {
                scan(&v);
            }
        }
        power_fields.retain(|f| !life_fields.contains(f));
        let mut mana_abilities = HashSet::new();
        {
            let mut check = |a: &crate::setup::ability::Ability| {
                if matches!(a.trigger, Trigger::Activated { .. }) {
                    if let Ok(v) = serde_json::to_value(&a.steps) {
                        let mut effects = vec![];
                        list_effects(&v, &mut effects);
                        if !effects.is_empty()
                            && effects
                                .iter()
                                .all(|e| e == "cardforge.modify-pool" || e == "cardforge.modify-resource")
                        {
                            mana_abilities.insert(a.id.clone());
                        }
                    }
                }
            };
            for (_, t) in def.card_types.values() {
                t.abilities.iter().for_each(&mut check);
            }
            for list in def.card_abilities.values() {
                list.iter().for_each(&mut check);
            }
            for (_, _, k) in &def.keywords {
                if let Some(b) = &k.behavior {
                    b.iter().for_each(&mut check);
                }
            }
        }
        if !life_fields.is_empty() {
            summary.push(format!(
                "Cards stay alive by: {}.",
                life_fields.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        for (r, fields) in &face_fields {
            summary.push(format!(
                "Cards can hit {} directly with: {}.",
                def.resource_name(r),
                fields.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        if !power_fields.is_empty() {
            summary.push(format!(
                "Cards hit with: {}.",
                power_fields.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }

        // What each card is worth before its stats: its total cost (the
        // creator's own sense of how strong it is) and its abilities.
        let mut card_base = HashMap::new();
        let mut costs_by_resource: HashMap<String, Vec<i64>> = HashMap::new();
        let mut drawbacks = vec![];
        for (id, card) in &def.cards {
            let mut cost = 0i64;
            for r in &def.resources {
                let c = def.cost_of(card, &r.id);
                if c > 0 {
                    costs_by_resource.entry(r.id.clone()).or_default().push(c);
                }
                cost += c;
            }
            cost += def.element_cost(card).iter().map(|(_, n)| n).sum::<i64>();
            let abilities = abilities_worth(def, id);
            if abilities < -0.2 {
                drawbacks.push(card.name.clone());
            }
            let base = (1.0 + 0.45 * cost as f64 + abilities).max(0.25);
            card_base.insert(id.clone(), base);
        }
        if !drawbacks.is_empty() {
            drawbacks.sort();
            drawbacks.truncate(4);
            summary.push(format!("Plays around the drawbacks of: {}.", drawbacks.join(", ")));
        }
        // Cards that hit every enemy card at once, so it can avoid putting
        // too many small cards on the table into one.
        let mut sweepers = HashMap::new();
        for (id, list) in &def.card_abilities {
            for a in list {
                if let Some(hit) = sweep_of(a) {
                    sweepers.insert(id.clone(), hit);
                }
            }
        }
        let mut in_decks: Vec<String> = sweepers
            .keys()
            .filter(|id| decks.iter().any(|d| d.contains(id)))
            .filter_map(|id| def.cards.get(id).map(|c| c.name.clone()))
            .collect();
        if !in_decks.is_empty() {
            in_decks.sort();
            in_decks.dedup();
            in_decks.truncate(4);
            summary.push(format!(
                "Avoids over-committing into cards that hit all its cards at once: {}.",
                in_decks.join(", ")
            ));
        }
        let response_cards: HashSet<String> = if def.rules.turn.responses.enabled {
            def.cards
                .iter()
                .filter(|(_, c)| {
                    def.card_types
                        .get(&c.card_type_id)
                        .is_some_and(|(_, t)| t.speed == crate::setup::model::Speed::Response)
                })
                .map(|(id, _)| id.clone())
                .collect()
        } else {
            HashSet::new()
        };
        if !response_cards.is_empty() {
            summary.push("Holds cards that can answer the opponent until there is something to answer.".into());
        }
        let mut resource_weight = HashMap::new();
        for r in &def.resources {
            if goal_resources.contains(&r.id) {
                continue;
            }
            // A unit of a currency is worth about what it buys.
            let w = costs_by_resource
                .get(&r.id)
                .filter(|c| !c.is_empty())
                .map(|_| 0.15)
                .unwrap_or(0.05);
            resource_weight.insert(r.id.clone(), w);
        }
        // Luck: coin flips, random targets or choices, and custom effects.
        let luck = {
            let mut found = false;
            let mut look = |a: &crate::setup::ability::Ability| {
                if let Ok(v) = serde_json::to_string(a) {
                    found |= v.contains("\"coinFlip\"") || v.contains("\"random\"");
                }
                if let Ok(v) = serde_json::to_value(&a.steps) {
                    let mut effects = vec![];
                    list_effects(&v, &mut effects);
                    found |= effects.iter().any(|e| !e.starts_with("cardforge."));
                }
            };
            for list in def.card_abilities.values() {
                list.iter().for_each(&mut look);
            }
            for (_, t) in def.card_types.values() {
                t.abilities.iter().for_each(&mut look);
            }
            for (_, _, k) in &def.keywords {
                if let Some(b) = &k.behavior {
                    b.iter().for_each(&mut look);
                }
            }
            found
        };
        if luck {
            summary.push("Some abilities depend on luck: it judges them on the average of several outcomes.".into());
        }
        // Cards a deck can never pay for: they need an element (paid from
        // the pool) that none of the deck's mana sources makes.
        let is_source = |id: &String| -> bool {
            let Some(card) = def.cards.get(id) else { return false };
            let own = def.card_abilities.get(id).is_some_and(|l| l.iter().any(|a| mana_abilities.contains(&a.id)));
            let typed = def
                .card_types
                .get(&card.card_type_id)
                .is_some_and(|(_, t)| t.abilities.iter().any(|a| mana_abilities.contains(&a.id)));
            own || typed
        };
        let mut no_source = vec![];
        for (seat, deck) in decks.iter().enumerate() {
            let sources: HashSet<String> = deck
                .iter()
                .filter(|id| is_source(id))
                .filter_map(|id| def.cards.get(id))
                .flat_map(|c| def.elements_of(c))
                .collect();
            let mut stuck = HashSet::new();
            if !sources.is_empty() {
                for id in deck {
                    let Some(card) = def.cards.get(id) else { continue };
                    if !matches!(def.element_payment(card), crate::setup::ability::ElementPayment::Pool { .. }) {
                        continue;
                    }
                    let needs = def.element_cost(card);
                    if needs.iter().any(|(e, _)| e != crate::engine::payment::ANY && !sources.contains(e)) {
                        stuck.insert(id.clone());
                    }
                }
            }
            if !stuck.is_empty() {
                let mut names: Vec<String> = stuck.iter().filter_map(|id| def.cards.get(id).map(|c| c.name.clone())).collect();
                names.sort();
                names.truncate(4);
                summary.push(format!(
                    "Player {}'s deck has no mana source for: {} (kept low in hand, discarded first).",
                    seat + 1,
                    names.join(", ")
                ));
            }
            no_source.push(stuck);
        }
        let mut total = 0.0;
        let mut n = 0.0;
        let mut free_share = vec![];
        for deck in decks {
            let mut free = 0.0;
            for c in deck {
                total += card_base.get(c).copied().unwrap_or(1.0);
                n += 1.0;
                if def
                    .cards
                    .get(c)
                    .is_some_and(|card| total_cost(def, card) == 0)
                {
                    free += 1.0;
                }
            }
            free_share.push(if deck.is_empty() { 0.0 } else { free / deck.len() as f64 });
        }
        let average_card = if n > 0.0 { total / n } else { 1.5 };
        summary.push(format!(
            "Studied {} cards in the decks (average worth {:.1}).",
            n as usize, average_card
        ));
        AiProfile {
            goals,
            life_fields,
            power_fields,
            card_base,
            face_fields,
            mana_abilities,
            response_cards,
            average_card,
            resource_weight,
            free_share,
            luck,
            no_source,
            sweepers,
            summary,
        }
    }
}

/// If an ability hits every enemy card at once (a target that picks all of
/// the opponent's cards, then damage or destroy on it): the stat it lowers
/// and by how much (`i64::MAX` for destroy).
fn sweep_of(a: &crate::setup::ability::Ability) -> Option<(String, i64)> {
    use crate::setup::ability::{Chooser, FilterOwner, Step, TargetKind};
    let all: Vec<&str> = a
        .targets
        .iter()
        .filter(|t| t.kind == TargetKind::Card && t.chooser == Chooser::All && t.filter.owner == FilterOwner::Opponent)
        .map(|t| t.key.as_str())
        .collect();
    if all.is_empty() {
        return None;
    }
    for step in &a.steps {
        let Step::Effect { effect, params, target } = step else { continue };
        if !target.as_deref().is_some_and(|t| all.contains(&t)) {
            continue;
        }
        match effect.trim_start_matches("cardforge.") {
            "damage" => {
                let amount = params.get("amount").and_then(|x| x.as_i64())?;
                let field = params.get("field").and_then(|x| x.as_str()).unwrap_or("health");
                return Some((field.to_string(), amount));
            }
            "destroy" => return Some((String::new(), i64::MAX)),
            _ => {}
        }
    }
    None
}

/// What a card's own abilities and keywords are worth while it is in play,
/// read from what they do (damage, draw, removal, buffs...) and how often
/// they can happen. "When played" abilities count for little here: the AI
/// sees their result directly when it tries playing the card. The card
/// type's innate abilities (such as attacking) are shared by every card of
/// the type and valued through its stats instead.
fn abilities_worth(def: &GameDef, card_id: &str) -> f64 {
    let probe = CardInstance {
        id: 0,
        card_id: card_id.to_string(),
        owner: 0,
        controller: 0,
        zone: 0,
        overrides: BTreeMap::new(),
        modifiers: vec![],
        counters: BTreeMap::new(),
        attached_to: None,
        used_this_turn: vec![],
        token: false,
        tapped: false,
        face_down: false,
    };
    let mut total = 0.0;
    for h in values::abilities(def, &probe) {
        if matches!(h.origin, AbilityOrigin::CardType { .. }) {
            continue;
        }
        let how_often = match &h.ability.trigger {
            Trigger::Played { source } | Trigger::EntersZone { source, .. } => {
                if source.who == crate::setup::ability::SourceWho::This {
                    0.1
                } else {
                    0.6
                }
            }
            Trigger::Ongoing { .. } => 1.0,
            Trigger::Activated { once_per_turn, .. } => {
                if *once_per_turn {
                    0.6
                } else {
                    0.75
                }
            }
            Trigger::TurnStarts { .. } | Trigger::TurnEnds { .. } | Trigger::PhaseStarts { .. } => 0.8,
            _ => 0.4,
        };
        let Ok(v) = serde_json::to_value(&h.ability.steps) else { continue };
        let params = serde_json::Value::Object(h.params.clone());
        let sides = target_sides(&h.ability.targets);
        total += how_often * effects_worth(&v, &params, &sides);
    }
    // A card whose drawbacks outweigh what it does is worth a bit less than
    // a blank card, never a lot less: the AI still sees the real result of
    // playing it.
    total.clamp(-1.5, 5.0)
}

/// Every effect id used in some ability steps.
fn list_effects(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(m) => {
            if let Some(e) = m.get("effect").and_then(|e| e.as_str()) {
                out.push(e.to_string());
            }
            m.values().for_each(|x| list_effects(x, out));
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| list_effects(x, out)),
        _ => {}
    }
}

/// Whose side an ability's own target keys are on: 1 for the opponent's,
/// -1 for the controller's own, 0 when it could be either (the controller
/// picks, so it will usually pick well).
fn target_sides(targets: &[crate::setup::ability::TargetSpec]) -> HashMap<String, i8> {
    use crate::setup::ability::{FilterOwner, TargetKind};
    targets
        .iter()
        .map(|t| {
            let owner = match t.kind {
                TargetKind::Card => t.filter.owner,
                TargetKind::Player => t.player,
            };
            let side = match owner {
                FilterOwner::Opponent => 1,
                FilterOwner::Mine => -1,
                FilterOwner::Any => 0,
            };
            (t.key.clone(), side)
        })
        .collect()
}

/// Whose side an effect step lands on (see `target_sides`), plus whether it
/// is the ability's own card.
fn step_side(m: &serde_json::Map<String, serde_json::Value>, sides: &HashMap<String, i8>) -> (i8, bool) {
    match m.get("target").and_then(|t| t.as_str()) {
        Some(crate::setup::ability::REF_OPPONENT) => (1, false),
        Some(crate::setup::ability::REF_CONTROLLER) => (-1, false),
        Some(crate::setup::ability::REF_THIS) => (-1, true),
        Some(key) => (sides.get(key).copied().unwrap_or(0), false),
        None => (0, false),
    }
}

/// Rough worth (in cards) of the effects in some ability steps, from the
/// controller's point of view: hurting the opponent or helping yourself
/// counts for, and a drawback such as damage to your own side or a gift to
/// the opponent counts against.
fn effects_worth(v: &serde_json::Value, params: &serde_json::Value, sides: &HashMap<String, i8>) -> f64 {
    let signed = |m: &serde_json::Map<String, serde_json::Value>, keys: &[&str]| -> f64 {
        let p = m.get("params");
        for k in keys {
            match p.and_then(|p| p.get(*k)) {
                Some(serde_json::Value::Number(n)) => return n.as_f64().unwrap_or(1.0).signum(),
                Some(serde_json::Value::Object(o)) => {
                    if let Some(name) = o.get("$param").and_then(|x| x.as_str()) {
                        return params.get(name).and_then(|x| x.as_f64()).unwrap_or(1.0).signum();
                    }
                    return 1.0;
                }
                _ => {}
            }
        }
        1.0
    };
    let amount = |m: &serde_json::Map<String, serde_json::Value>, keys: &[&str], default: f64| -> f64 {
        let p = m.get("params");
        for k in keys {
            match p.and_then(|p| p.get(*k)) {
                Some(serde_json::Value::Number(n)) => return n.as_f64().unwrap_or(default).abs(),
                Some(serde_json::Value::Object(o)) => {
                    if let Some(name) = o.get("$param").and_then(|x| x.as_str()) {
                        return params.get(name).and_then(|x| x.as_f64()).unwrap_or(default).abs();
                    }
                    // A card's stat: about an average stat.
                    return 2.0;
                }
                _ => {}
            }
        }
        default
    };
    match v {
        serde_json::Value::Object(m) => {
            let mut w = 0.0;
            if let Some(e) = m.get("effect").and_then(|e| e.as_str()) {
                let name = e.trim_start_matches("cardforge.");
                let (side, on_this) = step_side(m, sides);
                // 1: good for whoever it lands on; -1: bad for them.
                let helps = match name {
                    "damage" | "discard" | "destroy" | "sacrifice" | "remove-keyword" | "negate" => -1.0,
                    "heal" | "draw" | "summon" | "create-token" | "add-keyword" => 1.0,
                    "modify-value" | "modify-resource" | "modify-pool" | "modify-cost" => {
                        let mut s = signed(m, &["amount"]);
                        let mode = m.get("params").and_then(|p| p.get("mode")).and_then(|x| x.as_str());
                        if mode == Some("subtract") {
                            s = -s;
                        }
                        if name == "modify-cost" {
                            -s
                        } else {
                            s
                        }
                    }
                    _ => 0.0,
                };
                // Removing or moving the ability's own card is how many
                // abilities are paid for; the card's worth already covers it.
                let sign = if on_this && helps < 0.0 && matches!(name, "destroy" | "sacrifice" | "move") {
                    0.0
                } else if side == 0 || helps == 0.0 || (side > 0) == (helps < 0.0) {
                    1.0
                } else {
                    -1.0
                };
                w += sign * match name {
                    "damage" => 0.35 * amount(m, &["amount"], 1.0),
                    "heal" => 0.2 * amount(m, &["amount"], 1.0),
                    "draw" => HAND_CARD * amount(m, &["count", "amount"], 1.0),
                    "discard" => 0.6 * amount(m, &["count", "amount"], 1.0),
                    "destroy" | "sacrifice" | "move" => 1.5,
                    "modify-value" | "set-value" => 0.3 * amount(m, &["amount", "value"], 1.0),
                    "modify-cost" => 0.3 * amount(m, &["amount"], 1.0),
                    "summon" | "create-token" => 1.5,
                    "add-keyword" | "remove-keyword" => 0.5,
                    "modify-resource" | "modify-pool" => 0.2 * amount(m, &["amount"], 1.0),
                    "negate" => 1.5,
                    "attach" | "detach" | "tap" | "turn-face" | "counter" | "go-to-phase" => 0.3,
                    "shuffle" => 0.0,
                    // Custom (Lua) effects: something useful, worth unknown.
                    _ => 0.5,
                };
            }
            for (k, x) in m {
                if k != "params" {
                    w += effects_worth(x, params, sides);
                }
            }
            w
        }
        serde_json::Value::Array(a) => a.iter().map(|x| effects_worth(x, params, sides)).sum(),
        _ => 0.0,
    }
}

fn total_cost(def: &GameDef, card: &crate::setup::model::Card) -> i64 {
    def.resources.iter().map(|r| def.cost_of(card, &r.id)).sum::<i64>()
        + def.element_cost(card).iter().map(|(_, n)| n).sum::<i64>()
}

/// Find damage to a player's resource whose amount is a card stat
/// ("deal damage equal to this card's Attack to the opponent").
fn collect_face(v: &serde_json::Value, out: &mut HashMap<String, HashSet<String>>) {
    match v {
        serde_json::Value::Object(m) => {
            if m.get("effect").and_then(|e| e.as_str()) == Some("cardforge.damage") {
                let p = m.get("params");
                let r = p.and_then(|p| p.get("resource")).and_then(|r| r.as_str());
                let f = p
                    .and_then(|p| p.get("amount"))
                    .and_then(|a| a.get("$field"))
                    .and_then(|f| f.as_str());
                if let (Some(r), Some(f)) = (r, f) {
                    out.entry(r.to_string()).or_default().insert(f.to_string());
                }
            }
            for x in m.values() {
                collect_face(x, out);
            }
        }
        serde_json::Value::Array(a) => {
            for x in a {
                collect_face(x, out);
            }
        }
        _ => {}
    }
}

/// Find stats used by abilities: `{"$field": x}` amounts are strength, and
/// the `field` a damage effect lowers keeps cards alive.
fn collect_fields(v: &serde_json::Value, life: &mut HashSet<String>, power: &mut HashSet<String>) {
    match v {
        serde_json::Value::Object(m) => {
            if let Some(f) = m.get("$field").and_then(|f| f.as_str()) {
                power.insert(f.to_string());
            }
            if m.get("effect").and_then(|e| e.as_str()) == Some("cardforge.damage") {
                if let Some(f) = m
                    .get("params")
                    .and_then(|p| p.get("field"))
                    .and_then(|f| f.as_str())
                {
                    life.insert(f.to_string());
                }
            }
            for x in m.values() {
                collect_fields(x, life, power);
            }
        }
        serde_json::Value::Array(a) => {
            for x in a {
                collect_fields(x, life, power);
            }
        }
        _ => {}
    }
}

/// A computer player in one seat.
#[derive(Debug, Clone)]
pub struct AiPlayer {
    pub player: usize,
    pub level: AiLevel,
    pub profile: std::sync::Arc<AiProfile>,
    /// Stop thinking after the level's time limit (on by default). Off, only
    /// the number of simulated steps limits it, so the same match always
    /// gives the same move even on a slow machine (tests).
    pub time_limit: bool,
}

/// What the AI decided, with a short reason (shown on the test bench).
#[derive(Debug, Clone, PartialEq)]
pub struct AiMove {
    pub command: Command,
    pub reason: String,
    /// Other moves it weighed, best first, with how much worse each looked
    /// than the move it made (in cards; 0 = as good). Empty for choices.
    pub weighed: Vec<(Command, f64)>,
}

impl AiPlayer {
    pub fn new(def: &GameDef, player: usize, level: AiLevel, decks: &[Vec<String>]) -> AiPlayer {
        AiPlayer {
            player,
            level,
            profile: std::sync::Arc::new(AiProfile::study(def, decks)),
            time_limit: true,
        }
    }

    /// Whether an ability only makes resources or elements (a land's tap).
    pub fn is_mana_ability(&self, ability: &str) -> bool {
        self.profile.mana_abilities.contains(ability)
    }

    /// Whether this player has to act now (choose, respond or take a turn).
    pub fn to_act(&self, s: &MatchState) -> bool {
        if s.status != Status::Playing {
            return false;
        }
        if let Some(c) = &s.choice {
            return c.player == self.player;
        }
        if let Some(p) = &s.priority {
            return p.player == self.player;
        }
        s.active_player == self.player
    }

    /// The next command for this player, or `None` when it is not their
    /// move. Deterministic: the same match always gives the same move.
    pub fn choose(&self, game: &Game) -> Option<AiMove> {
        self.choose_in(game.def(), game.state())
    }

    /// Like [`AiPlayer::choose`], on a match state.
    pub fn choose_in(&self, def: &GameDef, s: &MatchState) -> Option<AiMove> {
        if !self.to_act(s) {
            return None;
        }
        let mut t = Thinker::new(def, self, s);
        Some(t.decide(s))
    }
}

/// One decision's worth of thinking.
struct Thinker<'a> {
    def: &'a GameDef,
    me: usize,
    prof: &'a AiProfile,
    set: Settings,
    sims: usize,
    started: Instant,
    rng: u64,
    /// Share of the thinking budget the current stage may use (Hard keeps
    /// part of it for looking at the opponent's reply).
    share: f64,
    /// Seed of the hidden-card guesses used for replies in this decision.
    reply_seed: u64,
    /// Set while simulating an opponent's response (no nested ones).
    modeling_response: bool,
}

impl<'a> Thinker<'a> {
    fn new(def: &'a GameDef, ai: &'a AiPlayer, s: &MatchState) -> Thinker<'a> {
        let salt = 0xA1_C0FF_EE00_u64 ^ (ai.player as u64) << 56 ^ s.log.len() as u64;
        Thinker {
            def,
            me: ai.player,
            prof: &ai.profile,
            set: {
                let mut set = Settings::for_level(ai.level);
                if !ai.time_limit {
                    set.time = Duration::MAX;
                }
                set
            },
            sims: 0,
            share: 1.0,
            reply_seed: rng::seed(s.rng ^ salt ^ 0x5EED),
            modeling_response: false,
            started: Instant::now(),
            rng: rng::seed(s.rng ^ salt),
        }
    }

    fn out_of_budget(&self) -> bool {
        self.sims as f64 >= self.set.sims as f64 * self.share
            || self.started.elapsed().as_secs_f64() >= self.set.time.as_secs_f64() * self.share
    }

    /// Past the hard stop (half again the level's limits): even the reply
    /// look-ahead stops.
    fn past_hard_stop(&self) -> bool {
        self.sims as f64 >= self.set.sims as f64 * 1.5
            || self.started.elapsed().as_secs_f64() >= self.set.time.as_secs_f64() * 1.5
    }

    fn random(&mut self) -> f64 {
        (rng::next(&mut self.rng) >> 11) as f64 / (1u64 << 53) as f64
    }

    // ------------------------------------------------------------ simulation

    /// Run a command on a copy of the state, as `Game::apply` would.
    fn step(&mut self, s: &MatchState, player: usize, cmd: &Command) -> Option<MatchState> {
        if s.status != Status::Playing {
            return None;
        }
        self.sims += 1;
        let mut r = Runner::new(self.def, s.clone());
        r.command(player, cmd).ok()?;
        r.after_action();
        Some(r.s)
    }

    /// Carry a simulated state forward until the AI has a free decision or
    /// nothing is waiting: everyone passes response windows, the AI picks its
    /// best choice and opponents the choice worst for the AI.
    fn settle(&mut self, mut s: MatchState, depth: u32) -> MatchState {
        for _ in 0..40 {
            if s.status != Status::Playing {
                break;
            }
            if let Some(c) = s.choice.clone() {
                let opts = option_sets(&c);
                if opts.is_empty() {
                    break;
                }
                let pick = if c.player == self.me {
                    if depth == 0 || self.out_of_budget() {
                        opts[0].clone()
                    } else {
                        self.best_choice(&s, &c, &opts, depth - 1).0
                    }
                } else if self.set.smart_opponent && !self.out_of_budget() {
                    self.worst_choice(&s, &c, &opts)
                } else {
                    opts[0].clone()
                };
                match self.step(&s, c.player, &Command::Choose { options: pick }) {
                    Some(n) => s = n,
                    None => break,
                }
                continue;
            }
            if let Some(p) = s.priority.clone() {
                // Hard plays around tricks: an opponent with a chance to
                // respond is expected to use their most damaging answer
                // (from the guessed hand), if any beats passing.
                if p.player != self.me && self.set.opponent_responds && !self.modeling_response && !self.out_of_budget() {
                    if let Some(n) = self.opponent_response(&s, p.player) {
                        s = n;
                        continue;
                    }
                }
                match self.step(&s, p.player, &Command::Pass) {
                    Some(n) => {
                        s = n;
                        continue;
                    }
                    None => break,
                }
            }
            break;
        }
        s
    }

    /// The opponent's response that is worst for the AI, if it is worse for
    /// the AI than the opponent passing.
    fn opponent_response(&mut self, s: &MatchState, who: usize) -> Option<MatchState> {
        self.modeling_response = true;
        let me = self.me;
        self.me = who;
        let options = self.candidates(s);
        self.me = me;
        let pass = self.step(s, who, &Command::Pass).map(|n| self.settle(n, 0));
        let pass_value = pass.as_ref().map(|n| self.eval(n)).unwrap_or(f64::INFINITY);
        let mut worst: Option<(MatchState, f64)> = None;
        for cmd in options {
            if self.out_of_budget() {
                break;
            }
            let Some(n) = self.step(s, who, &cmd) else { continue };
            let n = self.settle(n, 0);
            let v = self.eval(&n);
            if v < pass_value - 0.1 && worst.as_ref().is_none_or(|w| v < w.1) {
                worst = Some((n, v));
            }
        }
        self.modeling_response = false;
        worst.map(|w| w.0)
    }

    /// The AI's best answer to a choice it makes.
    fn best_choice(
        &mut self,
        s: &MatchState,
        c: &PendingChoice,
        opts: &[Vec<usize>],
        depth: u32,
    ) -> (Vec<usize>, f64) {
        let mut best = (opts[0].clone(), f64::NEG_INFINITY);
        for o in opts {
            if self.out_of_budget() && best.1 > f64::NEG_INFINITY {
                break;
            }
            let Some(n) = self.step(s, c.player, &Command::Choose { options: o.clone() }) else {
                continue;
            };
            let n = self.settle(n, depth);
            let v = self.eval(&n);
            if v > best.1 {
                best = (o.clone(), v);
            }
        }
        best
    }

    /// The opponent's answer that is worst for the AI.
    fn worst_choice(&mut self, s: &MatchState, c: &PendingChoice, opts: &[Vec<usize>]) -> Vec<usize> {
        let mut worst = (opts[0].clone(), f64::INFINITY);
        for o in opts {
            if self.out_of_budget() {
                break;
            }
            let Some(n) = self.step(s, c.player, &Command::Choose { options: o.clone() }) else {
                continue;
            };
            let n = self.settle(n, 0);
            let v = self.eval(&n);
            if v < worst.1 {
                worst = (o.clone(), v);
            }
        }
        worst.0
    }

    /// A copy of the match with everything the AI may not see shuffled among
    /// the unseen cards of the same player, and a scrambled random
    /// generator, so planning on it reveals nothing hidden.
    fn belief(&mut self, s: &MatchState) -> MatchState {
        let mut b = s.clone();
        b.rng = rng::seed(rng::next(&mut self.rng));
        // The log is only read for triggers not yet looked at; dropping the
        // rest makes every simulated step much cheaper.
        b.log = b.log.split_off(b.scanned.min(b.log.len()));
        b.scanned = 0;
        let keep: HashSet<InstanceId> = s
            .choice
            .iter()
            .flat_map(|c| c.options.iter())
            .filter_map(|o| match o {
                TargetValue::Card { instance } => Some(*instance),
                _ => None,
            })
            .collect();
        let mut groups: BTreeMap<usize, Vec<InstanceId>> = BTreeMap::new();
        for (id, inst) in &s.instances {
            let zone = &s.zones[inst.zone];
            let role = self.def.zone(&zone.zone_id).map(|z| z.role);
            if role == Some(ZoneRole::Play)
                || keep.contains(id)
                || inst.token
                || !inst.overrides.is_empty()
                || !inst.modifiers.is_empty()
                || inst.attached_to.is_some()
                || view::visible(self.def, s, *id, Viewer::Player(self.me))
            {
                continue;
            }
            groups.entry(inst.owner).or_default().push(*id);
        }
        for ids in groups.values() {
            let mut cards: Vec<String> = ids.iter().map(|i| s.instances[i].card_id.clone()).collect();
            // Sorted first, so the result does not depend on the real order.
            cards.sort();
            rng::shuffle(&mut self.rng, &mut cards);
            for (id, card) in ids.iter().zip(cards) {
                if let Some(i) = b.instances.get_mut(id) {
                    i.card_id = card;
                }
            }
        }
        b
    }

    // ------------------------------------------------------------ candidates

    /// Commands worth trying in a free decision. Many are refused by the
    /// engine; those are dropped when simulated.
    fn candidates(&self, s: &MatchState) -> Vec<Command> {
        let p = self.me;
        let mut out = vec![];
        // Two plain copies of the same card in the same place do the same
        // thing: try only one of them (much less thinking with lands).
        let mut seen: HashSet<String> = HashSet::new();
        let mut first = |inst: &CardInstance, what: &str| -> bool {
            if !plain(inst) {
                return true;
            }
            seen.insert(format!("{}|{}|{}|{}|{}", inst.card_id, inst.zone, inst.tapped, inst.face_down, what))
        };
        for id in playable_sources(self.def, s, p) {
            let Some(inst) = s.instances.get(&id) else { continue };
            let Some(card) = self.def.cards.get(&inst.card_id) else { continue };
            if !first(inst, "play") {
                continue;
            }
            let faces: &[bool] = match values::play_face(self.def, inst) {
                PlayFace::Up => &[false],
                PlayFace::Down => &[true],
                PlayFace::Choice => &[false, true],
            };
            let paying = self.payment_options(s, card);
            let ontos = self.onto_options(s, card);
            for z in self.def.play_zones(card) {
                for &face_down in faces {
                    for onto in &ontos {
                        for payment in &paying {
                            out.push(Command::PlayCard {
                                instance: id,
                                zone: Some(z.clone()),
                                onto: *onto,
                                payment: payment.clone(),
                                pool_payment: BTreeMap::new(),
                                face_down,
                            });
                        }
                    }
                }
            }
        }
        for inst in s.instances.values().filter(|i| i.controller == p) {
            for h in values::usable_abilities(self.def, inst) {
                if matches!(h.ability.trigger, Trigger::Activated { .. }) && first(inst, &h.ability.id) {
                    out.push(Command::Activate {
                        instance: inst.id,
                        ability: h.ability.id.clone(),
                        payment: vec![],
                        pool_payment: BTreeMap::new(),
                    });
                }
            }
            if inst.face_down && self.def.rules.face_down.reveal {
                out.push(Command::Reveal { instance: inst.id });
            }
        }
        if s.priority.is_some() {
            return out;
        }
        if super::manual_draws_left(self.def, s) > 0 {
            out.push(Command::DrawCard);
        }
        if let Some(max) = self.def.rules.turn.max_hand_size {
            let hand: Vec<InstanceId> = s
                .zones
                .iter()
                .find(|z| z.zone_id == self.def.hand_zone && z.owner == Some(p))
                .map(|z| z.cards.clone())
                .unwrap_or_default();
            if hand.len() > max as usize {
                out.extend(hand.into_iter().map(|instance| Command::Discard { instance }));
            }
        }
        out.push(Command::NextPhase);
        out
    }

    /// Ways to pay a card's element cost with picked cards (sacrifice):
    /// none first, then its least valuable cards that could pay.
    fn payment_options(&self, s: &MatchState, card: &crate::setup::model::Card) -> Vec<Vec<InstanceId>> {
        let mut out = vec![vec![]];
        let cost = self.def.element_cost(card);
        let total: i64 = cost.iter().map(|(_, n)| n).sum();
        if total <= 0 {
            return out;
        }
        let crate::setup::ability::ElementPayment::Sacrifice { from_zone, .. } = self.def.element_payment(card) else {
            return out;
        };
        let wanted: HashSet<&str> = cost.iter().map(|(e, _)| e.as_str()).collect();
        let any = wanted.contains(super::payment::ANY);
        let mut pool: Vec<(&CardInstance, f64)> = s
            .instances
            .values()
            .filter(|i| i.controller == self.me && s.zones[i.zone].zone_id == from_zone)
            .filter(|i| any || values::elements(self.def, i).iter().any(|e| wanted.contains(e.as_str())))
            .map(|i| (i, self.card_value(i)))
            .collect();
        pool.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.id.cmp(&b.0.id)));
        let n = pool.len().min(total as usize);
        for k in 1..=n.min(4) {
            out.push(pool.iter().take(k).map(|(i, _)| i.id).collect());
        }
        if n > 4 {
            out.push(pool.iter().take(n).map(|(i, _)| i.id).collect());
        }
        out
    }

    /// Cards this card could be placed on (evolution), when it has such a
    /// requirement; otherwise just "not on a card".
    fn onto_options(&self, s: &MatchState, card: &crate::setup::model::Card) -> Vec<Option<InstanceId>> {
        let mut out = vec![None];
        let places_on = self.def.requirement_ids(card).iter().any(|id| {
            self.def
                .requirements
                .get(id)
                .and_then(|(_, r)| serde_json::to_string(r).ok())
                .is_some_and(|t| t.contains("\"placeOn\""))
        });
        if !places_on {
            return out;
        }
        for i in s.instances.values() {
            let role = self.def.zone(&s.zones[i.zone].zone_id).map(|z| z.role);
            if i.controller == self.me && role == Some(ZoneRole::Play) && !i.face_down {
                out.push(Some(i.id));
            }
        }
        out.truncate(9);
        out
    }

    /// Simulate every candidate; keep those the engine accepts.
    fn expand(&mut self, s: &MatchState, depth: u32) -> Vec<(Command, MatchState, f64)> {
        let mut out = vec![];
        for cmd in self.candidates(s) {
            if self.out_of_budget() && !out.is_empty() {
                break;
            }
            // Making mana on its own does nothing a person would do; it is
            // tried as part of paying for a card below.
            if self.is_mana(s, &cmd) {
                continue;
            }
            let Some(n) = self.step(s, self.me, &cmd) else { continue };
            let n = self.settle(n, depth.min(1));
            let v = self.average_luck(s, &cmd, &n, depth.min(1));
            out.push((cmd, n, v));
        }
        if self.free_turn(s) {
            for (first, n, before, play) in self.pay_and_play(s) {
                let n = self.settle(n, depth.min(1));
                let v = self.average_luck(&before, &play, &n, depth.min(1));
                out.push((first, n, v));
            }
        }
        out.sort_by(|a, b| b.2.total_cmp(&a.2));
        out
    }

    /// The score of `cmd` from `before` (whose result, settled, is `after`).
    /// In games with luck it is the average over a few outcomes of the
    /// random draws (other coin flips, other random picks), so a gamble
    /// is judged on what it gives on average, not on one guessed outcome.
    fn average_luck(&mut self, before: &MatchState, cmd: &Command, after: &MatchState, depth: u32) -> f64 {
        let first = self.eval(after);
        // Only a move that drew on the random generator (a coin flip, a
        // random pick, a shuffle, a custom effect's dice) needs more looks.
        if !self.prof.luck || after.rng == before.rng || self.out_of_budget() {
            return first;
        }
        let mut total = first;
        let mut n = 1.0;
        for k in 1..LUCK_SAMPLES {
            if k >= 4 && self.out_of_budget() {
                break;
            }
            let mut other = before.clone();
            other.rng = rng::seed(before.rng ^ (0x9E37_79B9_7F4A_7C15u64.wrapping_mul(k)));
            let Some(m) = self.step(&other, self.me, cmd) else { continue };
            let m = self.settle(m, depth);
            total += self.eval(&m);
            n += 1.0;
        }
        total / n
    }

    fn is_mana(&self, s: &MatchState, cmd: &Command) -> bool {
        match cmd {
            Command::Activate { instance, ability, .. } => {
                self.prof.mana_abilities.contains(ability) && s.instances.contains_key(instance)
            }
            _ => false,
        }
    }

    /// For each card in hand it cannot pay for yet: use its mana sources
    /// (lands and the like) one by one until the card can be played, then
    /// play it. Returns the first mana command and the state after the play.
    /// The rest of the plan is found again on the next decision.
    fn pay_and_play(&mut self, s: &MatchState) -> Vec<(Command, MatchState, MatchState, Command)> {
        let mut out = vec![];
        if self.prof.mana_abilities.is_empty() {
            return out;
        }
        let p = self.me;
        let mut sources: Vec<(InstanceId, String, Vec<String>)> = vec![];
        for i in s.instances.values().filter(|i| i.controller == p && !i.tapped) {
            for h in values::usable_abilities(self.def, i) {
                if self.prof.mana_abilities.contains(&h.ability.id) {
                    sources.push((i.id, h.ability.id.clone(), values::elements(self.def, i)));
                }
            }
        }
        if sources.is_empty() {
            return out;
        }
        let mut tried: HashSet<String> = HashSet::new();
        for id in playable_sources(self.def, s, p) {
            if self.out_of_budget() {
                break;
            }
            let Some(inst) = s.instances.get(&id) else { continue };
            let Some(card) = self.def.cards.get(&inst.card_id) else { continue };
            if !tried.insert(inst.card_id.clone()) {
                continue;
            }
            let zones = self.def.play_zones(card);
            let wanted: HashSet<String> = self.def.element_cost(card).into_iter().map(|(e, _)| e).collect();
            // Sources of the elements it needs first.
            let mut order: Vec<&(InstanceId, String, Vec<String>)> = sources.iter().filter(|x| x.0 != id).collect();
            order.sort_by_key(|x| (!x.2.iter().any(|e| wanted.contains(e)), x.0));
            let try_play = |t: &mut Self, st: &MatchState| -> Option<(MatchState, Command)> {
                zones.iter().find_map(|z| {
                    let play = Command::play(id, Some(z.clone()));
                    t.step(st, p, &play).map(|n| (n, play))
                })
            };
            if try_play(self, s).is_some() {
                continue; // playable already: an ordinary candidate
            }
            let mut st = s.clone();
            let mut first: Option<Command> = None;
            for (src, ability, _) in order.into_iter().take(12) {
                let cmd = Command::Activate {
                    instance: *src,
                    ability: ability.clone(),
                    payment: vec![],
                    pool_payment: BTreeMap::new(),
                };
                let Some(mut n) = self.step(&st, p, &cmd) else { continue };
                // A source of several elements asks which one: the one the
                // card needs.
                if let Some(c) = n.choice.clone().filter(|c| c.player == p && !c.labels.is_empty()) {
                    let names: Vec<String> = wanted.iter().map(|e| self.def.element_name(e)).collect();
                    if let Some(i) = c.labels.iter().position(|l| names.contains(l)) {
                        if let Some(m) = self.step(&n, p, &Command::Choose { options: vec![i] }) {
                            n = m;
                        }
                    }
                }
                st = self.settle(n, 0);
                first.get_or_insert(cmd);
                if let Some((done, play)) = try_play(self, &st) {
                    out.push((first.clone().unwrap(), done, st.clone(), play));
                    break;
                }
            }
        }
        out
    }

    /// Whether it is the AI's own turn with nothing waiting.
    fn free_turn(&self, s: &MatchState) -> bool {
        s.status == Status::Playing
            && s.choice.is_none()
            && s.priority.is_none()
            && s.mulligan.is_none()
            && s.active_player == self.me
            && s.next_turn.is_none()
    }

    /// The best value reachable by continuing the turn from `s` (stopping
    /// is always allowed), with the state at the end of that plan.
    fn search(&mut self, s: MatchState, depth: u32) -> (f64, MatchState) {
        let here = self.eval(&s);
        if depth == 0 || self.out_of_budget() || !self.free_turn(&s) {
            return (here, s);
        }
        let turn = s.turn;
        let kids = self.expand(&s, depth);
        let mut best = (here, s);
        for (_, n, v) in kids.into_iter().take(self.set.beam.max(1)) {
            if self.out_of_budget() {
                if v > best.0 {
                    best = (v, n);
                }
                break;
            }
            let r = if n.turn == turn {
                // Keep the luck correction of this move (its averaged
                // score against the one outcome followed further).
                let luck = v - self.eval(&n);
                let r = self.search(n, depth - 1);
                (r.0 + luck, r.1)
            } else {
                (v, n)
            };
            if r.0 > best.0 {
                best = r;
            }
        }
        best
    }

    /// The opponent's likely reply, averaged over several guesses of the
    /// cards the AI cannot see (each a fresh shuffle of them).
    fn reply_avg(&mut self, s: &MatchState) -> f64 {
        let n = self.set.reply_samples.max(1);
        let mut total = 0.0;
        for k in 0..n {
            // The same guesses for every plan, so plans are compared on
            // equal terms rather than on luckier shuffles.
            let guess = if k == 0 {
                s.clone()
            } else {
                let keep = self.rng;
                self.rng = self.reply_seed.wrapping_add(k as u64);
                let g = self.belief(s);
                self.rng = keep;
                g
            };
            total += self.reply(&guess);
        }
        total / n as f64
    }

    /// Play out the end of the AI's turn and the opponent's likely turn
    /// (playing as well as the AI would at Easy level, on the belief copy).
    fn reply(&mut self, s: &MatchState) -> f64 {
        let mut s = s.clone();
        if self.free_turn(&s) {
            match self.step(&s, self.me, &Command::EndTurn) {
                Some(n) => s = self.settle(n, 0),
                None => return self.eval(&s),
            }
        }
        let me = self.me;
        for _ in 0..25 {
            if s.status != Status::Playing || self.past_hard_stop() {
                break;
            }
            let actor = s.active_player;
            if actor == me || s.choice.is_some() || s.priority.is_some() {
                // Choices and response windows (or the AI's turn again).
                if actor == me && s.choice.is_none() && s.priority.is_none() {
                    break;
                }
                let n = self.settle(s.clone(), 0);
                if n == s {
                    break;
                }
                s = n;
                continue;
            }
            // The opponent's best single move, scored from their side.
            self.me = actor;
            let here = self.eval(&s);
            let mut best = self.expand(&s, 0).into_iter().next();
            // Look a few moves into the opponent's turn (play a card, then
            // attack with it) when the level asks for it.
            if self.set.reply_depth > 1 {
                if let Some((c, n, _)) = best.take() {
                    let (v, end) = if n.turn == s.turn && n.active_player == actor {
                        self.search(n, self.set.reply_depth - 1)
                    } else {
                        let v = self.eval(&n);
                        (v, n)
                    };
                    best = Some((c, end, v));
                }
            }
            self.me = me;
            match best {
                Some((_, n, v)) if v > here + 0.05 => s = n,
                _ => {
                    let stop = if s.priority.is_some() { Command::Pass } else { Command::EndTurn };
                    match self.step(&s, actor, &stop) {
                        Some(n) => s = self.settle(n, 0),
                        None => break,
                    }
                    if stop == Command::EndTurn {
                        break;
                    }
                }
            }
        }
        self.eval(&s)
    }

    // ------------------------------------------------------------ decisions

    fn decide(&mut self, real: &MatchState) -> AiMove {
        if let Some(c) = real.choice.clone() {
            return self.decide_choice(real, &c);
        }
        let s = self.belief(real);
        let responding = s.priority.is_some();
        let here = self.eval(&s);
        let depth = if responding { 1 } else { self.set.depth };
        let mut scored: Vec<(Command, f64, MatchState)> = vec![];
        if self.set.reply && !responding {
            // Keep about 45% of the budget for the reply look-ahead.
            self.share = 0.55;
        }
        let kids = self.expand(&s, depth);
        let n_kids = kids.len();
        for (i, (cmd, n, v)) in kids.into_iter().enumerate() {
            let deep = !responding && i < self.set.beam.max(1) && !self.out_of_budget();
            let (v, end) = if deep && n.turn == s.turn {
                let luck = v - self.eval(&n);
                let r = self.search(n, depth.saturating_sub(1));
                (r.0 + luck, r.1)
            } else {
                (v, n)
            };
            scored.push((cmd, v, end));
        }
        let _ = n_kids;
        // Hard: check the opponent's answer to the best plans.
        if self.set.reply && !responding {
            scored.sort_by(|a, b| b.1.total_cmp(&a.1));
            // Different first steps often lead to the same end of turn (two
            // lands tapped in either order): check each distinct plan once,
            // so the reply look-ahead compares real alternatives.
            let mut distinct: Vec<(Command, f64, MatchState)> = vec![];
            for x in scored {
                if distinct.len() >= self.set.reply_plans {
                    break;
                }
                // Same score: the same board reached another way (the
                // states themselves differ in their logs).
                if !distinct.iter().any(|d| (d.1 - x.1).abs() < 1e-9) {
                    distinct.push(x);
                }
            }
            let scored = distinct;
            self.share = 1.0;
            let stop = self.reply_avg(&s);
            let mut mixed = scored.clone();
            let mut complete = true;
            for x in mixed.iter_mut() {
                if self.past_hard_stop() {
                    complete = false;
                    break;
                }
                let r = self.reply_avg(&x.2.clone());
                // Keep the plan's own score in the mix so a quiet reply
                // never outweighs a clear gain.
                x.1 = 0.5 * r + 0.5 * x.1;
            }
            // Compare like with like: only when every plan got its reply.
            if complete && !self.past_hard_stop() {
                let stop_mixed = 0.5 * stop + 0.5 * here;
                return self.pick(&s, mixed, stop_mixed, responding);
            }
            return self.pick(&s, scored, here, responding);
        }
        // Passing a response window lets what is waiting resolve: compare
        // answers with that outcome, not with the board before it.
        let stop = if responding {
            match self.step(&s, self.me, &Command::Pass) {
                Some(n) => {
                    let n = self.settle(n, 1);
                    self.eval(&n)
                }
                None => here,
            }
        } else {
            here
        };
        self.pick(&s, scored, stop, responding)
    }

    /// Pick the best scored move, or stop (end the turn, or pass) when no
    /// move beats doing nothing.
    fn pick(&mut self, before: &MatchState, scored: Vec<(Command, f64, MatchState)>, stop: f64, responding: bool) -> AiMove {
        // What it weighed, for the test bench: the best few moves and
        // stopping (end turn or pass), scored before any human touch.
        let mut seen: Vec<(Command, f64)> = scored.iter().map(|x| (x.0.clone(), x.1)).collect();
        seen.push((if responding { Command::Pass } else { Command::EndTurn }, stop));
        seen.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut mv = self.pick_inner(before, scored, stop, responding);
        let chosen = seen.iter().find(|x| x.0 == mv.command).map(|x| x.1).unwrap_or(stop);
        mv.weighed = seen
            .into_iter()
            .filter(|x| x.0 != mv.command)
            .take(3)
            .map(|(c, v)| (c, ((v - chosen) * 100.0).round() / 100.0))
            .collect();
        mv
    }

    fn pick_inner(&mut self, before: &MatchState, mut scored: Vec<(Command, f64, MatchState)>, stop: f64, responding: bool) -> AiMove {
        if self.set.noise > 0.0 {
            for x in scored.iter_mut() {
                x.1 += (self.random() - 0.5) * 2.0 * self.set.noise;
            }
        }
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        // Play in a person's order: when making mana now and doing something
        // else first lead to the same end of turn, do the other thing first
        // and make the mana right before the card it pays for (rather than
        // tapping lands, then attacking, then playing the card).
        let non_mana: Vec<f64> = scored.iter().filter(|x| !self.is_mana(before, &x.0)).map(|x| x.1).collect();
        scored.retain(|x| !self.is_mana(before, &x.0) || !non_mana.iter().any(|v| (v - x.1).abs() < 1e-9));
        let stop_cmd = if responding { Command::Pass } else { Command::EndTurn };
        if !scored.is_empty() && self.set.blunder > 0.0 && self.random() < self.set.blunder {
            // A beginner's slip: a reasonable-looking move that isn't the
            // best, never one of the worst.
            let reasonable = scored.len().div_ceil(2);
            let i = (self.random() * reasonable as f64) as usize;
            let (cmd, _, _) = scored.swap_remove(i.min(scored.len() - 1));
            return AiMove {
                command: cmd,
                reason: "on a hunch".into(),
                weighed: vec![],
            };
        }
        if self.set.temperature > 0.0 {
            if let Some(i) = self.soft_pick(scored.iter().map(|x| x.1).collect(), stop + self.set.margin) {
                let (cmd, _, end) = scored.swap_remove(i);
                return AiMove {
                    reason: self.explain_move(before, &end, &cmd),
                    command: cmd,
                    weighed: vec![],
                };
            }
        }
        match scored.into_iter().next() {
            Some((cmd, v, end)) if v > stop + self.set.margin => AiMove {
                reason: self.explain_move(before, &end, &cmd),
                command: cmd,
                weighed: vec![],
            },
            _ => AiMove {
                command: stop_cmd,
                reason: if responding {
                    "nothing worth answering with".into()
                } else if count_zone(before, &self.def.hand_zone, self.me) > 0 {
                    "keeping its other cards for later".into()
                } else {
                    "nothing more to do this turn".into()
                },
                weighed: vec![],
            },
        }
    }

    /// Why a plan is good, in a few words a person would use ("to push
    /// your Health down", "to remove one of your cards").
    /// Like [`Thinker::explain`]; making mana says it is paying for a card.
    fn explain_move(&self, before: &MatchState, after: &MatchState, cmd: &Command) -> String {
        if self.is_mana(before, cmd) {
            let hand = before
                .zones
                .iter()
                .position(|z| z.zone_id == self.def.hand_zone && z.owner == Some(self.me));
            let paid_for = before
                .instances
                .values()
                .filter(|i| Some(i.zone) == hand)
                .find(|i| after.instances.get(&i.id).is_some_and(|a| Some(a.zone) != hand));
            // Not named: the card is still in its hand, hidden from you.
            if paid_for.is_some() {
                return "making mana to play a card".into();
            }
        }
        self.explain(before, after)
    }

    fn explain(&self, before: &MatchState, after: &MatchState) -> String {
        if let Status::Finished { winners, .. } = &after.status {
            if winners.contains(&self.me) {
                return "going for the win".into();
            }
        }
        let me = self.me;
        let in_play = |s: &MatchState, mine: bool| {
            s.instances
                .values()
                .filter(|i| (i.controller == me) == mine)
                .filter(|i| self.def.zone(&s.zones[i.zone].zone_id).map(|z| z.role) == Some(ZoneRole::Play))
                .count()
        };
        for g in &self.prof.goals {
            match g {
                Goal::KeepAbove { resource, .. } => {
                    let lower = after.players.iter().zip(&before.players).any(|(a, b)| {
                        a.index != me && a.resources.get(resource) < b.resources.get(resource)
                    });
                    if lower {
                        return format!("to push your {} down", self.def.resource_name(resource));
                    }
                }
                Goal::Reach { resource, .. } | Goal::Lead { resource, .. } => {
                    if after.players[me].resources.get(resource) > before.players[me].resources.get(resource) {
                        return format!("to gain {}", self.def.resource_name(resource));
                    }
                }
                Goal::Condition { condition, win: true }
                    if self.progress(after, condition, me) > self.progress(before, condition, me) =>
                {
                    return "to get closer to the win condition".into();
                }
                _ => {}
            }
        }
        if in_play(after, false) < in_play(before, false) {
            return "to remove one of your cards".into();
        }
        if in_play(after, true) > in_play(before, true) {
            return "to build up its side of the table".into();
        }
        if count_zone(after, &self.def.hand_zone, me) > count_zone(before, &self.def.hand_zone, me) {
            return "to draw more cards".into();
        }
        "to set up its next move".into()
    }

    /// Pick among scores (sorted best first) that beat `floor` and are
    /// close to the best, weighted toward the best. `None` when none beat
    /// the floor.
    fn soft_pick(&mut self, scores: Vec<f64>, floor: f64) -> Option<usize> {
        let best = *scores.first()?;
        if best <= floor {
            return None;
        }
        let t = self.set.temperature;
        let near: Vec<f64> = scores
            .iter()
            .take_while(|&&v| v > floor && v >= best - 3.0 * t)
            .map(|&v| ((v - best) / t).exp())
            .collect();
        let total: f64 = near.iter().sum();
        let mut r = self.random() * total;
        for (i, w) in near.iter().enumerate() {
            if r < *w {
                return Some(i);
            }
            r -= w;
        }
        Some(0)
    }

    fn decide_choice(&mut self, real: &MatchState, c: &PendingChoice) -> AiMove {
        if c.key == MULLIGAN_KEY {
            return self.decide_mulligan(real, c);
        }
        let opts = option_sets(c);
        if opts.is_empty() {
            return AiMove {
                command: Command::Choose { options: vec![] },
                reason: "nothing to choose".into(),
                weighed: vec![],
            };
        }
        let s = self.belief(real);
        let depth = if self.set.depth > 1 { 2 } else { 0 };
        let mut scored: Vec<(Vec<usize>, f64)> = vec![];
        for o in &opts {
            if self.out_of_budget() && !scored.is_empty() {
                break;
            }
            let Some(n) = self.step(&s, self.me, &Command::Choose { options: o.clone() }) else {
                continue;
            };
            let n = self.settle(n, depth);
            let mut v = self.eval(&n);
            if self.set.noise > 0.0 {
                v += (self.random() - 0.5) * 2.0 * self.set.noise;
            }
            scored.push((o.clone(), v));
        }
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        if self.set.temperature > 0.0 && !scored.is_empty() {
            let i = self.soft_pick(scored.iter().map(|x| x.1).collect(), f64::NEG_INFINITY).unwrap_or(0);
            let pick = scored.swap_remove(i).0;
            return AiMove {
                command: Command::Choose { options: pick },
                reason: "best answer".into(),
                weighed: vec![],
            };
        }
        let pick = scored.into_iter().next().map(|x| x.0).unwrap_or_else(|| opts[0].clone());
        AiMove {
            command: Command::Choose { options: pick },
            reason: "best answer".into(),
            weighed: vec![],
        }
    }

    /// Keep or mulligan: keep a hand it can start playing soon.
    fn decide_mulligan(&mut self, real: &MatchState, c: &PendingChoice) -> AiMove {
        let keep = AiMove {
            command: Command::Choose { options: vec![0] },
            reason: "keeps the hand".into(),
            weighed: vec![],
        };
        let taken = real
            .mulligan
            .as_ref()
            .and_then(|m| m.taken.get(self.me).copied())
            .unwrap_or(0);
        if taken >= self.set.mulligans || c.labels.len() < 2 {
            return keep;
        }
        let hand: Vec<&CardInstance> = real
            .zones
            .iter()
            .find(|z| z.zone_id == self.def.hand_zone && z.owner == Some(self.me))
            .map(|z| z.cards.iter().filter_map(|i| real.instances.get(i)).collect())
            .unwrap_or_default();
        if hand.is_empty() {
            return keep;
        }
        let costs: Vec<i64> = hand
            .iter()
            .filter_map(|i| self.def.cards.get(&i.card_id))
            .map(|card| total_cost(self.def, card))
            .collect();
        let early = costs.iter().filter(|&&c| c <= 3).count();
        let free = costs.iter().filter(|&&c| c == 0).count();
        let free_share = self.prof.free_share.get(self.me).copied().unwrap_or(0.0);
        let mut bad = early < 2;
        // Decks built on free source cards (lands): want a few, not all.
        if free_share >= 0.25 {
            let n = hand.len();
            bad |= free == 0 || free == n || (n >= 5 && free + 1 >= n);
        }
        if bad {
            AiMove {
                command: Command::Choose { options: vec![1] },
                reason: "this hand starts too slowly".into(),
                weighed: vec![],
            }
        } else {
            keep
        }
    }

    // ------------------------------------------------------------ evaluation

    /// How good the state is for the AI, in roughly "cards" of advantage.
    fn eval(&self, s: &MatchState) -> f64 {
        if let Status::Finished { winners, .. } = &s.status {
            return if winners.contains(&self.me) {
                WIN - s.turn as f64
            } else if winners.is_empty() {
                -WIN / 2.0
            } else {
                -WIN + s.turn as f64
            };
        }
        match s.players.get(self.me).and_then(|p| p.outcome.as_ref()) {
            Some(Outcome::Won { .. }) => return WIN - s.turn as f64,
            Some(Outcome::Lost { .. }) => return -WIN + s.turn as f64,
            None => {}
        }
        let opponents: Vec<usize> = s
            .players
            .iter()
            .filter(|p| p.index != self.me && p.outcome.is_none())
            .map(|p| p.index)
            .collect();
        let mut v = self.side(s, self.me, false);
        if !opponents.is_empty() {
            // With several opponents, the one closest to winning matters
            // most: half the average, half the leader, so it keeps the
            // leader in check rather than spreading its attacks evenly.
            let sides: Vec<f64> = opponents.iter().map(|&q| self.side(s, q, true)).collect();
            let mean = sides.iter().sum::<f64>() / sides.len() as f64;
            let lead = sides.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            v -= 0.5 * mean + 0.5 * lead;
        }
        v
    }

    /// One player's standing: progress on the goals plus what they have.
    fn side(&self, s: &MatchState, q: usize, opponent: bool) -> f64 {
        let def = self.def;
        let p = &s.players[q];
        let mut goals = 0.0;
        for g in &self.prof.goals {
            goals += match g {
                Goal::KeepAbove { resource, value, span } => {
                    let mut m = (p.resources.get(resource).copied().unwrap_or(0) - value) as f64;
                    // Cards that can hit this resource directly threaten it.
                    if self.set.pressure > 0.0 {
                        m -= self.set.pressure * self.pressure(s, q, resource);
                    }
                    let x = (m / span).clamp(0.0, 1.5);
                    // Concave: each point matters more when close to losing.
                    self.set.w.goal * x * (1.6 - 0.6 * x.min(1.0))
                }
                Goal::Reach { resource, value, start } => {
                    let have = p.resources.get(resource).copied().unwrap_or(0);
                    let x = ((have - start) as f64 / ((value - start) as f64).max(1.0)).clamp(0.0, 1.0);
                    // Convex: the last steps to the goal matter most.
                    self.set.w.goal * x * (0.6 + 0.4 * x)
                }
                Goal::KeepCards { zone } => {
                    let n = count_zone(s, zone, q);
                    if n < 6 {
                        -0.8 * (6 - n) as f64
                    } else {
                        0.0
                    }
                }
                Goal::Lead { resource, turns } => {
                    let have = p.resources.get(resource).copied().unwrap_or(0) as f64;
                    let urgency = 0.2 + 2.0 * (s.turn as f64 / (*turns).max(1) as f64).min(1.0);
                    have * urgency
                }
                Goal::Condition { condition, win } => {
                    let x = self.progress(s, condition, q).clamp(0.0, 1.0);
                    let w = self.set.w.goal * 0.6 * x * (0.6 + 0.4 * x);
                    if *win {
                        w
                    } else {
                        -w
                    }
                }
            };
        }
        if opponent {
            goals *= self.set.aggression;
        }

        let mut stuff = 0.0;
        // Its own small cards that one card from the opponent could sweep
        // away together: (stat, most it removes, chance the opponent has it).
        let sweep = if q == self.me && self.set.caution > 0.0 { self.sweep_risk(s) } else { None };
        let mut exposed: Vec<f64> = vec![];
        let max_hand = def.rules.turn.max_hand_size.map(|m| m as usize).unwrap_or(usize::MAX);
        for (zi, z) in s.zones.iter().enumerate() {
            let role = def.zone(&z.zone_id).map(|d| d.role).unwrap_or_default();
            match role {
                ZoneRole::Play => {
                    for id in &z.cards {
                        let Some(i) = s.instances.get(id) else { continue };
                        if i.controller != q || i.zone != zi {
                            continue;
                        }
                        let v = if i.face_down && i.controller != self.me {
                            self.prof.average_card
                        } else {
                            self.card_value(i)
                        };
                        stuff += v;
                        if let Some((field, amount, _)) = &sweep {
                            let hit = if field.is_empty() {
                                self.prof.life_fields.iter().any(|f| values::number_value(def, i, f).is_some())
                            } else {
                                values::number_value(def, i, field).is_some_and(|h| h <= *amount)
                            };
                            if hit {
                                exposed.push(v);
                            }
                        }
                    }
                }
                ZoneRole::Hand if z.owner == Some(q) => {
                    if q == self.me {
                        // Its own hand it knows: better cards are worth
                        // keeping (and the worst one is the one to discard).
                        stuff += z
                            .cards
                            .iter()
                            .take(max_hand)
                            .filter_map(|id| s.instances.get(id))
                            .map(|i| {
                                if self.prof.no_source.get(q).is_some_and(|n| n.contains(&i.card_id)) {
                                    // It can never pay for this card.
                                    return 0.15;
                                }
                                let base = self.prof.card_base.get(&i.card_id).copied().unwrap_or(1.0);
                                // A card that can answer the opponent is worth
                                // holding until there is something to answer.
                                let answer = if self.prof.response_cards.contains(&i.card_id) { 0.35 } else { 0.0 };
                                self.set.w.hand - 0.2 + 0.08 * base.min(5.0) + answer
                            })
                            .sum::<f64>();
                    } else {
                        stuff += self.set.w.hand * z.cards.len().min(max_hand) as f64;
                    }
                }
                ZoneRole::Deck if z.owner == Some(q) => {
                    stuff += 0.02 * z.cards.len() as f64;
                }
                _ => {}
            }
        }
        for (r, n) in &p.resources {
            if let Some(w) = self.prof.resource_weight.get(r) {
                stuff += w * *n as f64;
            }
        }
        // Over-committing: the more small cards share the table, the more a
        // single sweep would cost. The first one is free; each extra one
        // carries a share of the risk.
        if let Some((_, _, chance)) = sweep {
            let n = exposed.len();
            if n >= 2 {
                let total: f64 = exposed.iter().sum();
                stuff -= self.set.caution * chance * total * (n - 1) as f64 / n as f64;
            }
        }
        // Unspent elements are worth a hair: enough to break ties, too
        // little to make mana for nothing.
        stuff += 0.005 * p.pools.values().sum::<i64>() as f64;
        goals + stuff
    }

    /// The chance that an opponent holds or draws a sweeper before the AI's
    /// next turn, from the cards it cannot see (their deck list minus what
    /// has been shown), with the sweeper's stat and amount.
    fn sweep_risk(&self, s: &MatchState) -> Option<(String, i64, f64)> {
        if self.prof.sweepers.is_empty() {
            return None;
        }
        let mut best: Option<(String, i64)> = None;
        let (mut unseen, mut found, mut hand) = (0usize, 0usize, 0usize);
        for z in &s.zones {
            let Some(owner) = z.owner else { continue };
            if owner == self.me {
                continue;
            }
            let role = self.def.zone(&z.zone_id).map(|d| d.role).unwrap_or_default();
            if !matches!(role, ZoneRole::Deck | ZoneRole::Hand) {
                continue;
            }
            if role == ZoneRole::Hand {
                hand += z.cards.len();
            }
            for id in &z.cards {
                unseen += 1;
                let Some(i) = s.instances.get(id) else { continue };
                if let Some(hit) = self.prof.sweepers.get(&i.card_id) {
                    found += 1;
                    if best.as_ref().is_none_or(|b| hit.1 > b.1) {
                        best = Some(hit.clone());
                    }
                }
            }
        }
        let (field, amount) = best?;
        let miss = 1.0 - found as f64 / unseen.max(1) as f64;
        let chance = 1.0 - miss.powi(hand as i32 + 1);
        Some((field, amount, chance))
    }

    /// How much the other players' cards in play could take from `q`'s
    /// resource with direct hits.
    fn pressure(&self, s: &MatchState, q: usize, resource: &str) -> f64 {
        let Some(fields) = self.prof.face_fields.get(resource) else {
            return 0.0;
        };
        let mut total = 0i64;
        for i in s.instances.values() {
            if i.controller == q {
                continue;
            }
            let role = self.def.zone(&s.zones[i.zone].zone_id).map(|z| z.role);
            if role != Some(ZoneRole::Play) || i.face_down {
                continue;
            }
            for f in fields {
                total += values::number_value(self.def, i, f).unwrap_or(0).max(0);
            }
        }
        total as f64
    }

    /// Worth of a card in play: its base worth and its stats now.
    fn card_value(&self, i: &CardInstance) -> f64 {
        let def = self.def;
        let mut v = self.prof.card_base.get(&i.card_id).copied().unwrap_or(1.0);
        let mut fighter = false;
        if let Some(card) = def.cards.get(&i.card_id) {
            if let Some((_, t)) = def.card_types.get(&card.card_type_id) {
                for f in &t.fields {
                    if f.kind != FieldKind::Number {
                        continue;
                    }
                    let Some(n) = values::number_value(def, i, &f.id) else { continue };
                    let w = if self.prof.life_fields.contains(&f.id) {
                        self.set.w.life
                    } else if self.prof.power_fields.contains(&f.id) {
                        fighter = true;
                        self.set.w.power
                    } else {
                        0.05
                    };
                    v += w * n as f64;
                }
            }
        }
        // A tapped fighter cannot block or attack until it untaps.
        if fighter && i.tapped {
            v -= self.set.w.tapped * v.min(4.0);
        }
        v.max(0.2)
    }

    /// How close a player is to meeting a condition (0 to 1), for the
    /// kinds of condition that can be measured.
    fn progress(&self, s: &MatchState, c: &Condition, q: usize) -> f64 {
        match c {
            Condition::All { conditions } if !conditions.is_empty() => {
                conditions.iter().map(|c| self.progress(s, c, q)).sum::<f64>() / conditions.len() as f64
            }
            Condition::Any { conditions } => conditions
                .iter()
                .map(|c| self.progress(s, c, q))
                .fold(0.0, f64::max),
            Condition::ResourceAtLeast { resource_id, amount } => {
                let have = s.players[q].resources.get(resource_id).copied().unwrap_or(0);
                have as f64 / (*amount).max(1) as f64
            }
            Condition::CardCount {
                zone,
                owner,
                card_type_id,
                element_id,
                comparison: Comparison::AtLeast,
                count,
            } => {
                let n = s
                    .instances
                    .values()
                    .filter(|i| s.zones[i.zone].zone_id == *zone)
                    .filter(|i| match owner {
                        Owner::Mine => i.controller == q,
                        Owner::Opponent => i.controller != q,
                        Owner::Any => true,
                    })
                    .filter(|i| {
                        card_type_id.as_ref().is_none_or(|t| {
                            self.def.cards.get(&i.card_id).is_some_and(|c| &c.card_type_id == t)
                        })
                    })
                    .filter(|i| {
                        element_id
                            .as_ref()
                            .is_none_or(|e| values::elements(self.def, i).contains(e))
                    })
                    .count();
                n as f64 / (*count).max(1) as f64
            }
            _ => 0.0,
        }
    }
}

/// A card with nothing changed on it, so any copy of it is the same.
fn plain(i: &CardInstance) -> bool {
    i.overrides.is_empty()
        && i.modifiers.is_empty()
        && i.counters.is_empty()
        && i.attached_to.is_none()
        && i.used_this_turn.is_empty()
        && !i.token
}

/// Cards a player has in a zone.
fn count_zone(s: &MatchState, zone: &str, q: usize) -> usize {
    s.zones
        .iter()
        .filter(|z| z.zone_id == zone && z.owner == Some(q))
        .map(|z| z.cards.len())
        .sum()
}

/// Answers worth trying for a choice: nothing (when allowed), each single
/// option, and the first options up to the most allowed.
fn option_sets(c: &PendingChoice) -> Vec<Vec<usize>> {
    let n = if c.labels.is_empty() { c.options.len() } else { c.labels.len() };
    let min = c.min as usize;
    let max = (c.max as usize).min(n);
    let mut out: Vec<Vec<usize>> = vec![];
    if min > n {
        return out;
    }
    if min == 0 {
        out.push(vec![]);
    }
    if min <= 1 && max >= 1 {
        out.extend((0..n).take(24).map(|i| vec![i]));
    }
    if max >= 2 {
        // Pairs of the first options, then the first `k` for larger counts.
        if min <= 2 {
            for a in 0..n.min(6) {
                for b in a + 1..n.min(6) {
                    out.push(vec![a, b]);
                }
            }
        }
        for k in min.max(3)..=max {
            out.push((0..k).collect());
        }
    }
    out.retain(|o| o.len() >= min && o.len() <= max);
    out.dedup();
    out
}
