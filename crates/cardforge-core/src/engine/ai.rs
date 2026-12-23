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
//! Levels: Easy looks one move ahead and plays loosely; Normal plans several
//! moves of its turn and expects the opponent's best choices (blocks,
//! targets). A creator-made opponent (`setup::opponents`) starts from one of
//! them and changes its goals, winning intent, mistakes, style and thinking
//! (see [`Plan`]). See docs/ai.md.

#[path = "ai_fight.rs"]
mod combat;

use super::def::GameDef;
use super::types::*;
use super::{playable_sources, rng, values, view, Game, Runner, Viewer, MULLIGAN_KEY};
use crate::setup::ability::Trigger;
use crate::setup::boss::{BossData, PhaseAt};
use crate::setup::model::{Comparison, Condition, FieldKind, PlayFace, WinCondition, ZoneRole};
use crate::setup::opponents::{
    AfterLast, AiOpponentData, BaseSkill, CardFilter, CustomGoal, DeckChoice, GoalKind, GoalTarget,
    IfMissed, MulliganStyle, OpeningHand, OpponentSnapshot, Pace, ReplyThinking, ResponseUse,
    RoundCount, StagedGoal, WinIntent,
};
use crate::setup::teams::TeamTurns;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

/// How well the computer plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Hash)]
#[serde(rename_all = "camelCase")]
pub enum AiLevel {
    Easy,
    /// Earlier versions had Medium and Hard; Hard measured the same as
    /// Medium, so both read as Normal.
    #[default]
    #[serde(alias = "medium", alias = "hard")]
    Normal,
}

impl AiLevel {
    pub fn name(self) -> &'static str {
        match self {
            AiLevel::Easy => "Easy",
            AiLevel::Normal => "Normal",
        }
    }
}

impl From<BaseSkill> for AiLevel {
    fn from(b: BaseSkill) -> AiLevel {
        match b {
            BaseSkill::Easy => AiLevel::Easy,
            BaseSkill::Normal => AiLevel::Normal,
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
    /// Developer tuning only: `CF_AI_TUNE="depth=5,beam=6,reply=1,aggr=1.2,pressure=0.6"`
    /// overrides the settings of opponents that think about the reply in
    /// full, for comparison runs (`profile_levels`).
    fn tuned(mut x: Settings) -> Settings {
        {
            if let Ok(v) = std::env::var("CF_AI_TUNE") {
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

    /// Full reply thinking: what used to be Hard. Searches deeper and
    /// checks the opponent's likely answer to its best plans.
    fn full_reply(x: &mut Settings) {
        x.depth = x.depth.max(4);
        x.beam = x.beam.max(5);
        x.sims = x.sims.max(12_000);
        x.time = x.time.max(Duration::from_secs(25));
        x.reply = true;
        x.reply_samples = 2;
        x.reply_plans = 3;
        x.reply_depth = 1;
        x.opponent_responds = true;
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
            AiLevel::Normal => Settings {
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
#[allow(clippy::large_enum_variant)]
enum Goal {
    /// Lose when the resource is at or below `value`; `span` is how far it
    /// starts from there.
    KeepAbove {
        resource: String,
        value: i64,
        span: f64,
    },
    /// Win when the resource reaches `value`, starting from `start`.
    Reach {
        resource: String,
        value: i64,
        start: i64,
    },
    /// Lose when drawing from an empty zone.
    KeepCards { zone: String },
    /// Most of the resource when the turn limit is reached wins.
    Lead { resource: String, turns: u32 },
    /// A condition win (or loss) rule.
    Condition { condition: Condition, win: bool },
}

impl Goal {
    /// A stable name for the goal, so a creator can reweight or turn off a
    /// goal read from the rules (`RuleGoalTweak::key`). Condition goals are
    /// numbered in the order of the rules.
    fn key(&self, condition_index: usize) -> String {
        match self {
            Goal::KeepAbove { resource, .. } => format!("keepAbove:{resource}"),
            Goal::Reach { resource, .. } => format!("reach:{resource}"),
            Goal::KeepCards { zone } => format!("keepCards:{zone}"),
            Goal::Lead { resource, .. } => format!("lead:{resource}"),
            Goal::Condition { .. } => format!("condition:{condition_index}"),
        }
    }

    /// Whether progress on the goal for the AI itself is progress toward
    /// winning (reach, lead, a win condition), rather than staying safe
    /// (keep above, keep cards, a loss condition).
    fn is_win_goal(&self) -> bool {
        match self {
            Goal::Reach { .. } | Goal::Lead { .. } => true,
            Goal::Condition { win, .. } => *win,
            Goal::KeepAbove { .. } | Goal::KeepCards { .. } => false,
        }
    }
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
    /// Cards sold in markets: what having one adds.
    market_worth: HashMap<String, f64>,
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
    /// The goals read from the rules: (key, description), for the AI
    /// Opponents screen's list of goals a creator can reweight.
    pub fn goal_keys(&self) -> Vec<String> {
        let mut n = 0;
        self.goals
            .iter()
            .map(|g| {
                let k = g.key(n);
                if matches!(g, Goal::Condition { .. }) {
                    n += 1;
                }
                k
            })
            .collect()
    }

    /// A card's base worth as the computer sees it (its cost and its
    /// abilities); 1 for a card it knows nothing about.
    pub fn card_worth(&self, card_id: &str) -> f64 {
        self.card_base.get(card_id).copied().unwrap_or(1.0)
    }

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
            summary.push(
                "The game has no win condition it can read; it plays for board strength.".into(),
            );
        }

        // What the stats mean: fields that state checks remove cards by, or
        // that damage lowers, keep cards alive; fields used as amounts are
        // their strength.
        let mut life_fields: HashSet<String> = def
            .rules
            .state_checks
            .iter()
            .map(|c| c.field.clone())
            .collect();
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
        if let Some(c) = super::fight::system(def) {
            life_fields.insert(c.health.clone());
            power_fields.extend(
                [&c.attack, &c.defense]
                    .into_iter()
                    .filter(|f| !f.is_empty())
                    .cloned(),
            );
            if def.rules.combat.attack_players {
                face_fields
                    .entry(c.resource.clone())
                    .or_default()
                    .insert(c.attack.clone());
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
                            && effects.iter().all(|e| {
                                e == "cardforge.modify-pool" || e == "cardforge.modify-resource"
                            })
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
                let c = def.cost_of(card, &r.id, 0);
                if c > 0 {
                    costs_by_resource.entry(r.id.clone()).or_default().push(c);
                }
                cost += c;
            }
            cost += def
                .element_cost(card, 0)
                .iter()
                .map(|(_, n)| n)
                .sum::<i64>();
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
            summary.push(format!(
                "Plays around the drawbacks of: {}.",
                drawbacks.join(", ")
            ));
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
            summary.push(
                "Holds cards that can answer the opponent until there is something to answer."
                    .into(),
            );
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
                    found |= [
                        "\"coinFlip\"",
                        "\"random\"",
                        "\"rollDice\"",
                        "\"randomTable\"",
                    ]
                    .iter()
                    .any(|w| v.contains(w));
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
            summary.push(
                "Some abilities depend on luck: it judges them on the average of several outcomes."
                    .into(),
            );
        }
        // Cards a deck can never pay for: they need an element (paid from
        // the pool) that none of the deck's mana sources makes.
        let is_source = |id: &String| -> bool {
            let Some(card) = def.cards.get(id) else {
                return false;
            };
            let own = def
                .card_abilities
                .get(id)
                .is_some_and(|l| l.iter().any(|a| mana_abilities.contains(&a.id)));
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
                    let Some(card) = def.cards.get(id) else {
                        continue;
                    };
                    if !matches!(
                        def.element_payment(card),
                        crate::setup::ability::ElementPayment::Pool { .. }
                    ) {
                        continue;
                    }
                    let needs = def.element_cost(card, 0);
                    if needs
                        .iter()
                        .any(|(e, _)| e != crate::engine::payment::ANY && !sources.contains(e))
                    {
                        stuck.insert(id.clone());
                    }
                }
            }
            if !stuck.is_empty() {
                let mut names: Vec<String> = stuck
                    .iter()
                    .filter_map(|id| def.cards.get(id).map(|c| c.name.clone()))
                    .collect();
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
            free_share.push(if deck.is_empty() {
                0.0
            } else {
                free / deck.len() as f64
            });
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
            market_worth: super::markets::worth(def, &resource_weight),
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
        .filter(|t| {
            t.kind == TargetKind::Card
                && t.chooser == Chooser::All
                && t.filter.owner == FilterOwner::Opponent
        })
        .map(|t| t.key.as_str())
        .collect();
    if all.is_empty() {
        return None;
    }
    for step in &a.steps {
        let Step::Effect {
            effect,
            params,
            target,
        } = step
        else {
            continue;
        };
        if !target.as_deref().is_some_and(|t| all.contains(&t)) {
            continue;
        }
        match effect.trim_start_matches("cardforge.") {
            "damage" => {
                let amount = params.get("amount").and_then(|x| x.as_i64())?;
                let field = params
                    .get("field")
                    .and_then(|x| x.as_str())
                    .unwrap_or("health");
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
    let probe = CardInstance::new(0, card_id.to_string(), 0, 0);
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
            Trigger::TurnStarts { .. } | Trigger::TurnEnds { .. } | Trigger::PhaseStarts { .. } => {
                0.8
            }
            _ => 0.4,
        };
        let Ok(v) = serde_json::to_value(&h.ability.steps) else {
            continue;
        };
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
                FilterOwner::Mine | FilterOwner::Ally | FilterOwner::Team => -1,
                FilterOwner::Any => 0,
            };
            (t.key.clone(), side)
        })
        .collect()
}

/// Whose side an effect step lands on (see `target_sides`), plus whether it
/// is the ability's own card.
fn step_side(
    m: &serde_json::Map<String, serde_json::Value>,
    sides: &HashMap<String, i8>,
) -> (i8, bool) {
    match m.get("target").and_then(|t| t.as_str()) {
        Some(crate::setup::ability::REF_OPPONENT) => (1, false),
        Some(
            crate::setup::ability::REF_CONTROLLER
            | crate::setup::ability::REF_ALLIES
            | crate::setup::ability::REF_TEAM,
        ) => (-1, false),
        Some(crate::setup::ability::REF_THIS) => (-1, true),
        Some(key) => (sides.get(key).copied().unwrap_or(0), false),
        None => (0, false),
    }
}

/// Rough worth (in cards) of the effects in some ability steps, from the
/// controller's point of view: hurting the opponent or helping yourself
/// counts for, and a drawback such as damage to your own side or a gift to
/// the opponent counts against.
fn effects_worth(
    v: &serde_json::Value,
    params: &serde_json::Value,
    sides: &HashMap<String, i8>,
) -> f64 {
    let signed = |m: &serde_json::Map<String, serde_json::Value>, keys: &[&str]| -> f64 {
        let p = m.get("params");
        for k in keys {
            match p.and_then(|p| p.get(*k)) {
                Some(serde_json::Value::Number(n)) => return n.as_f64().unwrap_or(1.0).signum(),
                Some(serde_json::Value::Object(o)) => {
                    if let Some(name) = o.get("$param").and_then(|x| x.as_str()) {
                        return params
                            .get(name)
                            .and_then(|x| x.as_f64())
                            .unwrap_or(1.0)
                            .signum();
                    }
                    return 1.0;
                }
                _ => {}
            }
        }
        1.0
    };
    let amount = |m: &serde_json::Map<String, serde_json::Value>,
                  keys: &[&str],
                  default: f64|
     -> f64 {
        let p = m.get("params");
        for k in keys {
            match p.and_then(|p| p.get(*k)) {
                Some(serde_json::Value::Number(n)) => return n.as_f64().unwrap_or(default).abs(),
                Some(serde_json::Value::Object(o)) => {
                    if let Some(name) = o.get("$param").and_then(|x| x.as_str()) {
                        return params
                            .get(name)
                            .and_then(|x| x.as_f64())
                            .unwrap_or(default)
                            .abs();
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
                let what = m
                    .get("params")
                    .and_then(|p| p.get("what"))
                    .and_then(|x| x.as_str());
                let to_opponent = m
                    .get("params")
                    .and_then(|p| p.get("to"))
                    .and_then(|x| x.as_str())
                    == Some("opponent");
                let helps = match name {
                    // "Can't be blocked" helps the card that has it.
                    "restrict" if what == Some("beBlocked") => 1.0,
                    "damage" | "discard" | "destroy" | "sacrifice" | "remove-keyword"
                    | "negate" | "restrict" => -1.0,
                    // Taking a card is bad for the card's side; giving one
                    // away is good for it.
                    "gain-control" if to_opponent => 1.0,
                    "gain-control" => -1.0,
                    "heal" | "draw" | "summon" | "create-token" | "add-keyword" | "protect"
                    | "playable" | "extra-turn" | "extra-phase" | "trample" => 1.0,
                    "modify-value" | "modify-resource" | "modify-pool" | "modify-cost" => {
                        let mut s = signed(m, &["amount"]);
                        let mode = m
                            .get("params")
                            .and_then(|p| p.get("mode"))
                            .and_then(|x| x.as_str());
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
                let sign =
                    if on_this && helps < 0.0 && matches!(name, "destroy" | "sacrifice" | "move") {
                        0.0
                    } else if side == 0 || helps == 0.0 || (side > 0) == (helps < 0.0) {
                        1.0
                    } else {
                        -1.0
                    };
                w += sign
                    * match name {
                        "damage" => {
                            let trample = m
                                .get("params")
                                .and_then(|p| p.get("excessToController"))
                                .and_then(|x| x.as_bool())
                                .unwrap_or(false);
                            0.35 * amount(m, &["amount"], 1.0) * if trample { 1.3 } else { 1.0 }
                        }
                        "gain-control" => 2.5,
                        "trample" => 0.8,
                        "replace-player" => 0.5,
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
                        "extra-turn" => 4.0,
                        "extra-phase" => 1.0,
                        "restrict" if what == Some("beBlocked") => 1.0,
                        "restrict" => 0.5,
                        "attach" | "detach" | "tap" | "turn-face" | "counter" | "go-to-phase" => {
                            0.3
                        }
                        "flip" => 0.3,
                        "shuffle" => 0.0,
                        // Custom (Lua) effects: something useful, worth unknown.
                        _ => 0.5,
                    };
            }
            let step = m.get("do").and_then(|d| d.as_str());
            if let (Some("randomTable"), Some(rows)) =
                (step, m.get("rows").and_then(|r| r.as_array()))
            {
                // One row happens: the average, by how likely each is.
                let weight =
                    |r: &serde_json::Value| r.get("weight").and_then(|w| w.as_f64()).unwrap_or(1.0);
                let all: f64 = rows.iter().map(weight).sum();
                return rows
                    .iter()
                    .map(|r| weight(r) * effects_worth(r, params, sides))
                    .sum::<f64>()
                    / all.max(1.0);
            }
            if let (Some("vote"), Some(options)) =
                (step, m.get("options").and_then(|r| r.as_array()))
            {
                return options
                    .iter()
                    .map(|o| effects_worth(o, params, sides))
                    .sum::<f64>()
                    / options.len().max(1) as f64;
            }
            for (k, x) in m {
                if k != "params" {
                    w += effects_worth(x, params, sides);
                }
            }
            match step {
                Some("repeat") => {
                    w * m
                        .get("times")
                        .and_then(|t| t.as_f64())
                        .unwrap_or(2.0)
                        .clamp(1.0, 5.0)
                }
                // A bird in the hand.
                Some("later") => w * 0.7,
                // It may be somebody else who wins, and it costs the bid.
                Some("bid") => w * 0.4,
                _ => w,
            }
        }
        serde_json::Value::Array(a) => a.iter().map(|x| effects_worth(x, params, sides)).sum(),
        _ => 0.0,
    }
}

pub(crate) fn total_cost(def: &GameDef, card: &crate::setup::model::Card) -> i64 {
    def.resources
        .iter()
        .map(|r| def.cost_of(card, &r.id, 0))
        .sum::<i64>()
        + def
            .element_cost(card, 0)
            .iter()
            .map(|(_, n)| n)
            .sum::<i64>()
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
    /// Its goals and play style: the level's, or a creator-made opponent's.
    pub plan: std::sync::Arc<Plan>,
    /// A boss's goals and play style in each of its phases.
    pub phases: Vec<std::sync::Arc<Plan>>,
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
        let profile = AiProfile::study(def, decks);
        let plan = Plan::for_level(level, &profile);
        AiPlayer {
            player,
            level,
            profile: std::sync::Arc::new(profile),
            plan: std::sync::Arc::new(plan),
            phases: vec![],
            time_limit: true,
        }
    }

    /// A coach for a person in this seat: Normal's thinking without its
    /// human touch, so it suggests the move it likes best.
    pub fn coach(def: &GameDef, player: usize, decks: &[Vec<String>]) -> AiPlayer {
        let mut ai = AiPlayer::new(def, player, AiLevel::Normal, decks);
        let mut plan = (*ai.plan).clone();
        plan.set.temperature = 0.0;
        plan.set.noise = 0.0;
        plan.set.blunder = 0.0;
        ai.plan = std::sync::Arc::new(plan);
        ai
    }

    /// A creator-made computer opponent in this seat.
    pub fn with_opponent(
        def: &GameDef,
        player: usize,
        o: &OpponentSnapshot,
        decks: &[Vec<String>],
    ) -> AiPlayer {
        let profile = AiProfile::study(def, decks);
        let plan = Plan::for_opponent(def, o, &profile);
        let phases = o.data.boss.iter().flat_map(|b| {
            (1..=b.phases.len()).map(|n| {
                let mut o = o.clone();
                o.data.style = b.style_after(&o.data.style, n);
                std::sync::Arc::new(Plan::for_opponent(def, &o, &profile))
            })
        });
        let phases = phases.collect();
        AiPlayer {
            player,
            level: o.data.base.into(),
            profile: std::sync::Arc::new(profile),
            plan: std::sync::Arc::new(plan),
            phases,
            time_limit: true,
        }
    }

    /// What it read from the rules and what the creator asked of it, in
    /// plain words (the test bench and the thinking panel show it).
    pub fn summary(&self) -> Vec<String> {
        let mut v = self.plan.summary.clone();
        v.extend(self.profile.summary.iter().cloned());
        v
    }

    /// The pause before its next move on screen: `ms` (what suits the
    /// move) changed by its pacing.
    pub fn pause(&self, ms: u32) -> u32 {
        match self.plan.pace {
            Some(Pace::Fast) => ms / 2,
            Some(Pace::Slow) => ms * 9 / 5,
            Some(Pace::Custom) => self.plan.pause_ms.unwrap_or(ms).clamp(100, 10_000),
            Some(Pace::Normal) | None => ms,
        }
    }

    /// A quicker copy for background checks (Quick check): the same goals
    /// and style with a much smaller thinking budget.
    pub fn hurried(&self) -> AiPlayer {
        let quick = |plan: &std::sync::Arc<Plan>| {
            let mut plan = (**plan).clone();
            plan.set.sims = plan.set.sims.min(800);
            plan.set.time = plan.set.time.min(Duration::from_millis(120));
            plan.set.reply_samples = plan.set.reply_samples.min(1);
            std::sync::Arc::new(plan)
        };
        AiPlayer {
            plan: quick(&self.plan),
            phases: self.phases.iter().map(quick).collect(),
            ..self.clone()
        }
    }

    /// Its goals and play style as the match stands: a boss's change with
    /// its phases.
    fn plan_now(&self, s: &MatchState) -> &std::sync::Arc<Plan> {
        s.bosses
            .get(&self.player)
            .and_then(|b| self.phases.get(b.phase.checked_sub(1)?))
            .unwrap_or(&self.plan)
    }

    /// Its staged goals right now, in words, for the thinking panel
    /// ("Health: aiming for 26 now, 30 by round 5; has 27, on track.").
    pub fn stage_lines(&self, def: &GameDef, s: &MatchState) -> Vec<String> {
        self.plan
            .staged
            .iter()
            .zip(self.plan.stages(def, s, self.player))
            .map(|(g, st)| {
                let rn = def.resource_name(&g.resource_id);
                let whose = if g.target == GoalTarget::Me { String::new() } else { " (its opponent's)".to_string() };
                let q = match g.target {
                    GoalTarget::Me => self.player,
                    _ => (0..s.players.len()).find(|&q| q != self.player).unwrap_or(self.player),
                };
                let have = s.players.get(q).and_then(|p| p.resources.get(&g.resource_id)).copied().unwrap_or(0);
                match st {
                    StageState::Active { target, checkpoint, round, ahead, .. } => {
                        let now = target.round() as i64;
                        let state = if ahead { "on track".to_string() } else { format!("behind by {}", (now - have).abs()) };
                        format!("{rn}{whose}: aiming for {now} now, {checkpoint} by round {round}; has {have}, {state}.")
                    }
                    StageState::Met { value, .. } => format!("{rn}{whose}: met ({value}); holding it. Has {have}."),
                    StageState::Off => format!("{rn}{whose}: no longer aiming for it."),
                    StageState::SwitchToWinning => format!("{rn}{whose}: done with this goal; now playing to win."),
                }
            })
            .collect()
    }

    /// How the position stands for it, in roughly cards of advantage (its
    /// own evaluation, on the whole state: for reports after a match).
    pub fn assess(&self, def: &GameDef, s: &MatchState) -> f64 {
        let mut ai = self.clone();
        ai.time_limit = false;
        let t = Thinker::new(def, &ai, s);
        t.eval(s)
    }

    /// What it was told that can make it lose on purpose or play loosely,
    /// in words (empty for a built-in level playing to win).
    pub fn intent_notes(&self) -> Vec<String> {
        let p = &self.plan;
        let mut v = vec![];
        match p.win {
            WinIntent::AvoidWin => {
                v.push("It was set to avoid winning, so it never went for the win.".to_string())
            }
            WinIntent::IgnoreWin => {
                v.push("It was set to ignore the win and play only for its own goals.".to_string())
            }
            WinIntent::GoalsFirst => {
                v.push("It was set to play for its own goals first.".to_string())
            }
            WinIntent::PlayToWin => {}
        }
        if !p.avoid_losing {
            v.push("It was set not to defend against losing.".to_string());
        }
        v
    }

    /// Whether it loses on purpose (avoids winning, or does not defend).
    pub fn loses_on_purpose(&self) -> bool {
        self.plan.win == WinIntent::AvoidWin || !self.plan.avoid_losing
    }

    /// The opponent's name, when a creator made it.
    pub fn opponent_name(&self) -> Option<&str> {
        self.plan.name.as_deref()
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
        if let Some(p) = super::fight::waits_for(s) {
            return p == self.player;
        }
        if s.secret.as_ref().is_some_and(|x| !x.picking.is_empty()) {
            return super::secret::picks(s, self.player);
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
    plan: &'a Plan,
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
            plan: ai.plan_now(s),
            set: {
                let mut set = ai.plan_now(s).set.clone();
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
                let pick = if c.secret && c.player != self.me {
                    // They answer without knowing what this player did, and
                    // this player cannot know what they answer.
                    let i = rng::below(&mut self.rng, opts.len() as u64) as usize;
                    opts[i].clone()
                } else if c.player == self.me {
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
                if !self.def.allied(p.player, self.me)
                    && self.set.opponent_responds
                    && !self.modeling_response
                    && !self.out_of_budget()
                {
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
            // Nobody knows what the others place: as if they were ready.
            if let Some(p) = super::secret::waits_for(&s) {
                match self.step(&s, p, &Command::Pass) {
                    Some(n) => {
                        s = n;
                        continue;
                    }
                    None => break,
                }
            }
            if s.fight.is_some() {
                if let Some(n) = self.fight_step(&s) {
                    s = n;
                    continue;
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
            let Some(n) = self.step(s, who, &cmd) else {
                continue;
            };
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
    fn worst_choice(
        &mut self,
        s: &MatchState,
        c: &PendingChoice,
        opts: &[Vec<usize>],
    ) -> Vec<usize> {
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
        // How copies look means nothing to the computer.
        b.prints.clear();
        // What another player answered in secret is not known either: any
        // answer is as likely as the next.
        for e in &mut b.stack {
            for (k, (p, options)) in &e.secrets {
                if *p != self.me {
                    let guess = rng::below(&mut self.rng, (*options).max(1) as u64);
                    e.decisions.insert(k.clone(), guess as usize);
                }
            }
        }
        // Nor which cards the others placed face down.
        if let Some(x) = b.secret.as_mut().filter(|x| !x.shown) {
            x.placed.retain(|c| c.player == self.me);
        }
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
            // A market's cards only stand for others of the same deck.
            let whose = if inst.common {
                s.players.len() + inst.zone
            } else {
                inst.owner
            };
            groups.entry(whose).or_default().push(*id);
        }
        for ids in groups.values() {
            let mut cards: Vec<String> =
                ids.iter().map(|i| s.instances[i].card_id.clone()).collect();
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
        if s.fight.is_some() && s.priority.is_none() {
            return vec![Command::FightOn];
        }
        // Two plain copies of the same card in the same place do the same
        // thing: try only one of them (much less thinking with lands).
        let mut seen: HashSet<String> = HashSet::new();
        let mut first = |inst: &CardInstance, what: &str| -> bool {
            if !plain(inst) {
                return true;
            }
            seen.insert(format!(
                "{}|{}|{}|{}|{:?}|{}",
                inst.card_id, inst.zone, inst.tapped, inst.face_down, inst.place, what
            ))
        };
        for id in playable_sources(self.def, s, p) {
            let Some(inst) = s.instances.get(&id) else {
                continue;
            };
            let Some(card) = self.def.cards.get(&inst.card_id) else {
                continue;
            };
            if !first(inst, "play") {
                continue;
            }
            if self.plan.never_play_avoided && self.plan.avoid.contains(&inst.card_id) {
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
                let spaces = self.spaces_to_try(s, &z, &card.id);
                let places: Vec<(Option<InstanceId>, Option<Space>)> = ontos
                    .iter()
                    .flat_map(|onto| match onto {
                        Some(_) => vec![(*onto, None)],
                        None => spaces.iter().map(|x| (None, *x)).collect(),
                    })
                    .collect();
                for &face_down in faces {
                    for (onto, space) in &places {
                        for payment in &paying {
                            let cmd = Command::PlayCard {
                                instance: id,
                                zone: Some(z.clone()),
                                onto: *onto,
                                payment: payment.clone(),
                                pool_payment: BTreeMap::new(),
                                face_down,
                                x: None,
                                materials: vec![],
                                space: *space,
                            };
                            out.push(super::actions::with_most_x(self.def, s, p, cmd));
                        }
                    }
                }
            }
        }
        for inst in s.instances.values().filter(|i| i.controller == p) {
            for h in values::usable_abilities(self.def, inst) {
                if matches!(h.ability.trigger, Trigger::Activated { .. })
                    && first(inst, &h.ability.id)
                {
                    let cmd = Command::Activate {
                        instance: inst.id,
                        ability: h.ability.id.clone(),
                        payment: vec![],
                        pool_payment: BTreeMap::new(),
                        x: None,
                    };
                    out.push(super::actions::with_most_x(self.def, s, p, cmd));
                }
            }
            if inst.face_down && self.def.rules.face_down.reveal {
                out.push(Command::Reveal { instance: inst.id });
            }
        }
        if s.priority.is_some() {
            return out;
        }
        for id in super::markets::for_sale(self.def, s) {
            if s.instances.get(&id).is_some_and(|i| first(i, "buy")) {
                out.push(Command::Buy { instance: id });
            }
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
                out.extend(
                    hand.into_iter()
                        .map(|instance| Command::Discard { instance }),
                );
            }
        }
        out.push(Command::NextPhase);
        out
    }

    /// Ways to pay a card's element cost with picked cards (sacrifice):
    /// none first, then its least valuable cards that could pay.
    fn payment_options(
        &self,
        s: &MatchState,
        card: &crate::setup::model::Card,
    ) -> Vec<Vec<InstanceId>> {
        let (mut pool, total) = super::actions::sacrifice_pool(self.def, s, self.me, card);
        pool.sort_by(|a, b| {
            self.card_value(&s.instances[a])
                .total_cmp(&self.card_value(&s.instances[b]))
                .then(a.cmp(b))
        });
        let mut out = vec![vec![]];
        out.extend(super::actions::payment_sets(&pool, total));
        out
    }

    /// Cards this card could be placed on (evolution), when it has such a
    /// requirement; otherwise just "not on a card".
    fn onto_options(
        &self,
        s: &MatchState,
        card: &crate::setup::model::Card,
    ) -> Vec<Option<InstanceId>> {
        std::iter::once(None)
            .chain(
                super::actions::onto_cards(self.def, s, self.me, card, 8)
                    .into_iter()
                    .map(Some),
            )
            .collect()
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
            let Some(n) = self.step(s, self.me, &cmd) else {
                continue;
            };
            let n = self.settle(n, depth.min(1));
            let v = self.average_luck(s, &cmd, &n, depth.min(1));
            out.push((cmd, n, v));
        }
        if let Some(plan) = self
            .free_turn(s)
            .then(|| self.attack_plan(s, depth))
            .flatten()
        {
            out.push(plan);
        }
        if self.free_turn(s) && s.fight.is_none() {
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
    fn average_luck(
        &mut self,
        before: &MatchState,
        cmd: &Command,
        after: &MatchState,
        depth: u32,
    ) -> f64 {
        let first = self.eval(after);
        // Only a move that drew on the random generator (a coin flip, a
        // random pick, a shuffle, a custom effect's dice) needs more looks.
        if !self.prof.luck || after.rng == before.rng || self.out_of_budget() {
            return first;
        }
        let mut total = first;
        let mut n = 1.0;
        let (mut lo, mut hi) = (first, first);
        for k in 1..LUCK_SAMPLES {
            if k >= 4 && self.out_of_budget() {
                break;
            }
            let mut other = before.clone();
            other.rng = rng::seed(before.rng ^ (0x9E37_79B9_7F4A_7C15u64.wrapping_mul(k)));
            let Some(m) = self.step(&other, self.me, cmd) else {
                continue;
            };
            let m = self.settle(m, depth);
            let v = self.eval(&m);
            lo = lo.min(v);
            hi = hi.max(v);
            total += v;
            n += 1.0;
        }
        let mean = total / n;
        // Risk appetite: a gambler leans toward the best outcome, a careful
        // player toward the worst.
        let r = self.plan.risk;
        if r > 0.0 {
            mean + 0.5 * r * (hi - mean)
        } else {
            mean + 0.5 * r * (mean - lo)
        }
    }

    fn is_mana(&self, s: &MatchState, cmd: &Command) -> bool {
        match cmd {
            Command::Activate {
                instance, ability, ..
            } => self.prof.mana_abilities.contains(ability) && s.instances.contains_key(instance),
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
        for i in s
            .instances
            .values()
            .filter(|i| i.controller == p && !i.tapped)
        {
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
            let Some(inst) = s.instances.get(&id) else {
                continue;
            };
            let Some(card) = self.def.cards.get(&inst.card_id) else {
                continue;
            };
            if !tried.insert(inst.card_id.clone()) {
                continue;
            }
            let zones = self.def.play_zones(card);
            let wanted: HashSet<String> = self
                .def
                .element_cost(card, 0)
                .into_iter()
                .map(|(e, _)| e)
                .collect();
            // Sources of the elements it needs first.
            let mut order: Vec<&(InstanceId, String, Vec<String>)> =
                sources.iter().filter(|x| x.0 != id).collect();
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
                    x: None,
                };
                let Some(mut n) = self.step(&st, p, &cmd) else {
                    continue;
                };
                // A source of several elements asks which one: the one the
                // card needs.
                if let Some(c) = n
                    .choice
                    .clone()
                    .filter(|c| c.player == p && !c.labels.is_empty())
                {
                    let names: Vec<String> =
                        wanted.iter().map(|e| self.def.element_name(e)).collect();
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
            && s.secret.is_none()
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
        let turn = s.turn;
        if self.free_turn(&s) {
            match self.step(&s, self.me, &Command::EndTurn) {
                Some(n) => s = self.settle(n, 0),
                None => return self.eval(&s),
            }
            // A secret phase on the way holds the turn up once.
            let phases = self.def.rules.phases.iter();
            for _ in phases.filter(|p| p.secret.is_some()) {
                if s.turn != turn || !self.free_turn(&s) {
                    break;
                }
                match self.step(&s, self.me, &Command::EndTurn) {
                    Some(n) => s = self.settle(n, 0),
                    None => break,
                }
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
                    let stop = if s.priority.is_some() {
                        Command::Pass
                    } else {
                        Command::EndTurn
                    };
                    match self.step(&s, actor, &stop) {
                        Some(n) => s = self.settle(n, 0),
                        None => break,
                    }
                    // In a shared turn a teammate goes on.
                    let over = !self.def.team_turns() || s.active_player == actor;
                    if stop == Command::EndTurn && over {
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
        if real.fight.is_some() && real.priority.is_none() {
            return self.decide_fight(real);
        }
        if super::secret::picks(real, self.me) {
            return self.decide_secret(real);
        }
        if real.priority.is_some() && self.plan.response_use == ResponseUse::Never {
            return AiMove {
                command: Command::Pass,
                reason: "never answers with response cards".into(),
                weighed: vec![],
            };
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
            // Answering only when clearly good: the answer must beat letting
            // it happen by about a card.
            let bar = if self.plan.response_use == ResponseUse::WhenGood {
                1.0
            } else {
                0.0
            };
            bar + match self.step(&s, self.me, &Command::Pass) {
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

    /// The next card to place face down, or being ready. Each is judged by
    /// how the match stands once this player's cards are played.
    fn decide_secret(&mut self, real: &MatchState) -> AiMove {
        let s = self.belief(real);
        let mut scored = vec![];
        for cmd in self.candidates(&s) {
            if !matches!(cmd, Command::PlayCard { .. }) {
                continue;
            }
            if self.out_of_budget() && !scored.is_empty() {
                break;
            }
            if let Some(n) = self.step(&s, self.me, &cmd) {
                let n = self.settle(n, 1);
                scored.push((cmd, self.eval(&n), n));
            }
        }
        let stop = match self.step(&s, self.me, &Command::Pass) {
            Some(n) => {
                let n = self.settle(n, 1);
                self.eval(&n)
            }
            None => self.eval(&s),
        };
        let mut mv = self.pick(&s, scored, stop, true);
        // Its reasons would give the card away.
        mv.weighed = vec![];
        mv.reason = if mv.command == Command::Pass {
            "is ready".into()
        } else {
            "keeps it a secret until everyone is ready".into()
        };
        mv
    }

    /// Pick the best scored move, or stop (end the turn, or pass) when no
    /// move beats doing nothing.
    fn pick(
        &mut self,
        before: &MatchState,
        scored: Vec<(Command, f64, MatchState)>,
        stop: f64,
        responding: bool,
    ) -> AiMove {
        // What it weighed, for the test bench: the best few moves and
        // stopping (end turn or pass), scored before any human touch.
        let mut seen: Vec<(Command, f64)> = scored.iter().map(|x| (x.0.clone(), x.1)).collect();
        seen.push((
            if responding {
                Command::Pass
            } else {
                Command::EndTurn
            },
            stop,
        ));
        seen.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut mv = self.pick_inner(before, scored, stop, responding);
        let chosen = seen
            .iter()
            .find(|x| x.0 == mv.command)
            .map(|x| x.1)
            .unwrap_or(stop);
        mv.weighed = seen
            .into_iter()
            .filter(|x| x.0 != mv.command)
            .take(3)
            .map(|(c, v)| (c, ((v - chosen) * 100.0).round() / 100.0))
            .collect();
        mv
    }

    fn pick_inner(
        &mut self,
        before: &MatchState,
        mut scored: Vec<(Command, f64, MatchState)>,
        stop: f64,
        responding: bool,
    ) -> AiMove {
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
        let non_mana: Vec<f64> = scored
            .iter()
            .filter(|x| !self.is_mana(before, &x.0))
            .map(|x| x.1)
            .collect();
        scored.retain(|x| {
            !self.is_mana(before, &x.0) || !non_mana.iter().any(|v| (v - x.1).abs() < 1e-9)
        });
        let mut rate = self.set.blunder;
        if rate > 0.0 && self.plan.fewer_slips_when_losing && stop < -2.0 {
            rate /= 2.0;
        }
        // Never slip past a win or into a loss, when asked.
        let guard =
            self.plan.never_blunder_the_game && scored.first().is_some_and(|x| x.1 >= WIN / 2.0);
        if !scored.is_empty() && !guard && rate > 0.0 && self.random() < rate {
            // A slip: a reasonable-looking move that isn't the best. Small
            // slips stay near the top of the list; large ones can be
            // anywhere in it, but never one of the very worst.
            // Guarded slips never end the match (a loss, or a win it was
            // told to avoid).
            let careful = self.plan.never_blunder_the_game || self.plan.win == WinIntent::AvoidWin;
            let pool: Vec<usize> = (0..scored.len())
                .filter(|&i| !careful || scored[i].1.abs() < WIN / 8.0)
                .collect();
            if pool.is_empty() {
                return self.pick_best(before, scored, stop, responding);
            }
            let reach = ((pool.len() as f64) * (0.2 + 0.8 * self.plan.slip_size)).ceil() as usize;
            let reasonable = reach.clamp(1, pool.len());
            let i = pool[((self.random() * reasonable as f64) as usize).min(reasonable - 1)];
            let (cmd, _, _) = scored.swap_remove(i);
            return AiMove {
                command: cmd,
                reason: "on a hunch".into(),
                weighed: vec![],
            };
        }
        self.pick_best(before, scored, stop, responding)
    }

    /// The best move (with Normal's human touch), or stopping.
    fn pick_best(
        &mut self,
        before: &MatchState,
        mut scored: Vec<(Command, f64, MatchState)>,
        stop: f64,
        responding: bool,
    ) -> AiMove {
        let stop_cmd = if responding {
            Command::Pass
        } else {
            Command::EndTurn
        };
        if self.set.temperature > 0.0 {
            if let Some(i) =
                self.soft_pick(scored.iter().map(|x| x.1).collect(), stop + self.set.margin)
            {
                let (cmd, _, end) = scored.swap_remove(i);
                return AiMove {
                    reason: self.explain_move(before, &end, &cmd),
                    command: cmd,
                    weighed: vec![],
                };
            }
        }
        // The turn can't end while the hand is over the limit: discard the
        // card it misses least.
        if !responding && self.over_hand_limit(before) {
            let good = scored.first().is_some_and(|x| x.1 > stop + self.set.margin);
            let least = scored
                .iter()
                .position(|x| matches!(x.0, Command::Discard { .. }));
            // Out of thinking time before it tried any: the plainest card.
            let discard = match least {
                Some(i) => Some(scored[i].0.clone()),
                None => self
                    .hand(before)
                    .into_iter()
                    .min_by(|a, b| {
                        let worth = |i: &CardInstance| {
                            self.prof.card_base.get(&i.card_id).copied().unwrap_or(1.0)
                        };
                        worth(a).total_cmp(&worth(b))
                    })
                    .map(|i| Command::Discard { instance: i.id }),
            };
            if let (false, Some(command)) = (good, discard) {
                return AiMove {
                    command,
                    reason: "has too many cards in hand".into(),
                    weighed: vec![],
                };
            }
        }
        let good = scored.first().is_some_and(|x| x.1 > stop + self.set.margin);
        // Draws still owed and phases still to come can put the hand over
        // the limit on the way, so the turn can't end yet: go on in steps,
        // and discard when it is time to.
        if !good
            && !responding
            && self.def.rules.turn.max_hand_size.is_some()
            && self.step(before, self.me, &stop_cmd).is_none()
        {
            for (command, reason) in [
                (Command::DrawCard, "has a card to draw first"),
                (Command::NextPhase, "goes on to the next phase"),
            ] {
                if self.step(before, self.me, &command).is_some() {
                    return AiMove {
                        command,
                        reason: reason.into(),
                        weighed: vec![],
                    };
                }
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

    fn hand<'s>(&self, s: &'s MatchState) -> Vec<&'s CardInstance> {
        s.zones
            .iter()
            .filter(|z| z.zone_id == self.def.hand_zone && z.owner == Some(self.me))
            .flat_map(|z| z.cards.iter().filter_map(|id| s.instances.get(id)))
            .collect()
    }

    fn over_hand_limit(&self, s: &MatchState) -> bool {
        self.def
            .rules
            .turn
            .max_hand_size
            .is_some_and(|m| count_zone(s, &self.def.hand_zone, self.me) > m as usize)
    }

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
                .find(|i| {
                    after
                        .instances
                        .get(&i.id)
                        .is_some_and(|a| Some(a.zone) != hand)
                });
            // Not named: the card is still in its hand, hidden from you.
            if paid_for.is_some() {
                return "making mana to play a card".into();
            }
        }
        self.explain(before, after)
    }

    /// Why a plan is good, in a few words a person would use ("to push
    /// your Health down", "to remove one of your cards").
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
                .filter(|i| {
                    self.def.zone(&s.zones[i.zone].zone_id).map(|z| z.role) == Some(ZoneRole::Play)
                })
                .count()
        };
        for g in &self.prof.goals {
            match g {
                Goal::KeepAbove { resource, .. } => {
                    let lower = after.players.iter().zip(&before.players).any(|(a, b)| {
                        !self.def.allied(a.index, me)
                            && a.resources.get(resource) < b.resources.get(resource)
                    });
                    if lower {
                        return format!("to push your {} down", self.def.resource_name(resource));
                    }
                }
                Goal::Reach { resource, .. } | Goal::Lead { resource, .. } => {
                    if after.players[me].resources.get(resource)
                        > before.players[me].resources.get(resource)
                    {
                        return format!("to gain {}", self.def.resource_name(resource));
                    }
                }
                Goal::Condition {
                    condition,
                    win: true,
                } if self.progress(after, condition, me) > self.progress(before, condition, me) => {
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
        if count_zone(after, &self.def.hand_zone, me) > count_zone(before, &self.def.hand_zone, me)
        {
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
        let depth = if self.set.depth > 1 { 2 } else { 0 };
        // With secret answers in play, one guess at them says little: the
        // average over several is what counts.
        let guesses = if c.secret || real.stack.iter().any(|e| !e.secrets.is_empty()) {
            SECRET_GUESSES
        } else {
            1
        };
        let worlds: Vec<MatchState> = (0..guesses).map(|_| self.belief(real)).collect();
        let mut scored: Vec<(Vec<usize>, f64)> = vec![];
        for o in &opts {
            if self.out_of_budget() && !scored.is_empty() {
                break;
            }
            let (mut sum, mut seen) = (0.0, 0);
            for s in &worlds {
                if seen > 0 && self.out_of_budget() {
                    break;
                }
                let Some(n) = self.step(s, self.me, &Command::Choose { options: o.clone() }) else {
                    continue;
                };
                let n = self.settle(n, depth);
                sum += self.eval(&n);
                seen += 1;
            }
            if seen == 0 {
                continue;
            }
            let mut v = sum / seen as f64;
            if self.set.noise > 0.0 {
                v += (self.random() - 0.5) * 2.0 * self.set.noise;
            }
            scored.push((o.clone(), v));
        }
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        if self.set.temperature > 0.0 && !scored.is_empty() {
            let i = self
                .soft_pick(scored.iter().map(|x| x.1).collect(), f64::NEG_INFINITY)
                .unwrap_or(0);
            let pick = scored.swap_remove(i).0;
            return AiMove {
                command: Command::Choose { options: pick },
                reason: "best answer".into(),
                weighed: vec![],
            };
        }
        let pick = scored
            .into_iter()
            .next()
            .map(|x| x.0)
            .unwrap_or_else(|| opts[0].clone());
        AiMove {
            command: Command::Choose { options: pick },
            reason: "best answer".into(),
            weighed: vec![],
        }
    }

    /// Bottom-style mulligans: put the least useful card on the bottom.
    /// With more free cards (lands) than the deck's share, a free card;
    /// otherwise the most expensive card, never one it always keeps.
    fn decide_mulligan_bottom(&mut self, real: &MatchState) -> AiMove {
        let hand: Vec<&CardInstance> = real
            .zones
            .iter()
            .find(|z| z.zone_id == self.def.hand_zone && z.owner == Some(self.me))
            .map(|z| {
                z.cards
                    .iter()
                    .filter_map(|i| real.instances.get(i))
                    .collect()
            })
            .unwrap_or_default();
        let costs: Vec<i64> = hand
            .iter()
            .map(|i| {
                self.def
                    .cards
                    .get(&i.card_id)
                    .map(|card| total_cost(self.def, card))
                    .unwrap_or(0)
            })
            .collect();
        let keep = &self.plan.opening.keep_cards;
        let free = costs.iter().filter(|&&c| c == 0).count() as f64;
        let free_share = self.prof.free_share.get(self.me).copied().unwrap_or(0.0);
        let too_many_free = !hand.is_empty() && free / hand.len() as f64 > free_share + 0.15;
        let mut best: Option<(usize, i64)> = None;
        for (i, inst) in hand.iter().enumerate() {
            if keep.contains(&inst.card_id) {
                continue;
            }
            let score = if too_many_free {
                if costs[i] == 0 {
                    100
                } else {
                    costs[i]
                }
            } else {
                costs[i]
            };
            if best.is_none_or(|b| score > b.1) {
                best = Some((i, score));
            }
        }
        let pick = best.map(|b| b.0).unwrap_or(0);
        AiMove {
            command: Command::Choose {
                options: vec![pick],
            },
            reason: if too_many_free {
                "puts a spare free card on the bottom".into()
            } else {
                "puts its most expensive card on the bottom".into()
            },
            weighed: vec![],
        }
    }

    /// Keep or mulligan: keep a hand it can start playing soon.
    fn decide_mulligan(&mut self, real: &MatchState, c: &PendingChoice) -> AiMove {
        if real
            .mulligan
            .as_ref()
            .is_some_and(|m| m.bottom_left > 0 && m.player == self.me)
        {
            return self.decide_mulligan_bottom(real);
        }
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
            .map(|z| {
                z.cards
                    .iter()
                    .filter_map(|i| real.instances.get(i))
                    .collect()
            })
            .unwrap_or_default();
        if hand.is_empty() {
            return keep;
        }
        let o = &self.plan.opening;
        if hand.iter().any(|i| o.keep_cards.contains(&i.card_id)) {
            return AiMove {
                command: Command::Choose { options: vec![0] },
                reason: "keeps a card it always wants to start with".into(),
                weighed: vec![],
            };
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
        if o.free_min.is_some() || o.free_max.is_some() {
            // The creator's range of free cards (lands) replaces the guess.
            bad |= o.free_min.is_some_and(|m| (free as u32) < m)
                || o.free_max.is_some_and(|m| (free as u32) > m);
        } else if free_share >= 0.25 {
            // Decks built on free source cards (lands): want a few, not all.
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
        let mode = self.mode(s);
        let won = match &s.status {
            Status::Finished { winners, .. } => Some(if winners.contains(&self.me) {
                Some(true)
            } else if winners.is_empty() {
                None
            } else {
                Some(false)
            }),
            _ => match s.players.get(self.me).and_then(|p| p.outcome.as_ref()) {
                Some(Outcome::Won { .. }) => Some(Some(true)),
                // Out, but the team can still win.
                Some(Outcome::Lost { .. }) if self.team_plays_on(s) => {
                    return -WIN / 4.0 + self.team_side(s)
                }
                Some(Outcome::Lost { .. }) => Some(Some(false)),
                None => None,
            },
        };
        match won {
            // A win: what it is worth depends on what it was told about
            // winning. Ignoring the win, it is judged like any position.
            Some(Some(true)) => match mode.on_win {
                OnWin::Take => return WIN - s.turn as f64,
                OnWin::Avoid => return -WIN / 4.0,
                OnWin::Neutral => {}
            },
            Some(Some(false)) if self.plan.avoid_losing || mode.switched => {
                return -WIN + s.turn as f64
            }
            Some(None) => return -WIN / 2.0,
            _ => {}
        }
        let opponents: Vec<usize> = s
            .players
            .iter()
            .filter(|p| !self.def.allied(p.index, self.me) && p.outcome.is_none())
            .map(|p| p.index)
            .collect();
        let mut v = self.side(s, self.me, false, &mode) + self.team_side(s);
        let mut leader = None;
        if !opponents.is_empty() {
            // With several opponents, the one closest to winning matters
            // most: by default half the average, half the leader, so it
            // keeps the leader in check rather than spreading its attacks
            // evenly (an opponent's focus setting changes the mix).
            let sides: Vec<f64> = opponents
                .iter()
                .map(|&q| self.side(s, q, true, &mode))
                .collect();
            let mean = sides.iter().sum::<f64>() / sides.len() as f64;
            let (li, lead) =
                sides
                    .iter()
                    .cloned()
                    .enumerate()
                    .fold(
                        (0, f64::NEG_INFINITY),
                        |a, (i, x)| if x > a.1 { (i, x) } else { a },
                    );
            leader = Some(opponents[li]);
            let f = self.plan.focus;
            v -= (1.0 - f) * mean + f * lead;
        }
        if mode.own > 0.0 {
            v += mode.own * self.creator_goals(s, &opponents, leader);
        }
        v + self.preferences(s)
    }

    fn team_plays_on(&self, s: &MatchState) -> bool {
        s.players
            .iter()
            .any(|p| p.outcome.is_none() && self.def.allied(p.index, self.me))
    }

    /// What its teammates' positions are worth to it: less than its own, so
    /// it helps them without neglecting itself.
    fn team_side(&self, s: &MatchState) -> f64 {
        if self.def.rules.teams.is_none() {
            return 0.0;
        }
        let mode = self.mode(s);
        let allies = s.players.iter().filter(|p| {
            p.index != self.me && p.outcome.is_none() && self.def.allied(p.index, self.me)
        });
        let out = s.players.iter().filter(|p| {
            p.index != self.me
                && matches!(p.outcome, Some(Outcome::Lost { .. }))
                && self.def.allied(p.index, self.me)
        });
        // Losing a teammate for good is worse than anything short of losing.
        0.6 * allies
            .map(|p| self.side(s, p.index, false, &mode))
            .sum::<f64>()
            - 50.0 * out.count() as f64
    }

    /// What the AI plays for right now: how much the rules' goals count
    /// (toward winning and against losing) and its creator's goals, after
    /// any staged goal that has switched it to playing to win.
    fn mode(&self, s: &MatchState) -> Mode {
        let p = self.plan;
        let switched = !p.staged.is_empty()
            && p.stages(self.def, s, self.me)
                .contains(&StageState::SwitchToWinning);
        let defend = if p.avoid_losing || switched {
            p.defend_weight
        } else {
            0.0
        };
        if switched {
            return Mode {
                attack: 1.0,
                defend,
                own: 0.0,
                on_win: OnWin::Take,
                switched,
            };
        }
        let ww = p.win_weight;
        let (attack, on_win) = match p.win {
            WinIntent::PlayToWin => (ww, OnWin::Take),
            WinIntent::GoalsFirst => (0.35 * ww, OnWin::Take),
            WinIntent::IgnoreWin => (0.0, OnWin::Neutral),
            WinIntent::AvoidWin => (-0.3, OnWin::Avoid),
        };
        Mode {
            attack,
            defend: defend * ww.max(0.25),
            own: 1.0,
            on_win,
            switched,
        }
    }

    /// Its creator's goals, scored like the rules' goals (a weight of 1 is
    /// worth a whole goal).
    fn creator_goals(&self, s: &MatchState, opponents: &[usize], leader: Option<usize>) -> f64 {
        let p = self.plan;
        let round = super::teams::round(s);
        let unit = self.set.w.goal;
        let mut total = 0.0;
        let targets = |t: GoalTarget| -> Vec<usize> {
            match t {
                GoalTarget::Me => vec![self.me],
                GoalTarget::Opponents => opponents.to_vec(),
                GoalTarget::Leader => leader.into_iter().collect(),
            }
        };
        for (gi, g) in p.goals.iter().enumerate() {
            if g.from_round.is_some_and(|r| round < r) || g.to_round.is_some_and(|r| round > r) {
                continue;
            }
            let qs = targets(g.target);
            if qs.is_empty() {
                continue;
            }
            let cards = &p.goal_cards[gi];
            let x: f64 = qs
                .iter()
                .map(|&q| self.goal_score(s, &g.kind, cards, q, opponents))
                .sum::<f64>()
                / qs.len() as f64;
            total += unit * g.weight * x;
        }
        for g in &p.staged {
            for q in targets(g.target) {
                let start = p.starts.get(&g.resource_id).copied().unwrap_or(0);
                let have = s.players[q]
                    .resources
                    .get(&g.resource_id)
                    .copied()
                    .unwrap_or(0) as f64;
                let x = match p.stage(s, g, q, start) {
                    StageState::Active {
                        target,
                        checkpoint,
                        weight,
                        ..
                    } => {
                        let dir = if checkpoint as f64 >= start as f64 {
                            1.0
                        } else {
                            -1.0
                        };
                        let span = ((checkpoint - start) as f64).abs().max(3.0);
                        // On the line from the last checkpoint to the next:
                        // full marks on track, less the further behind.
                        let gap = dir * (target - have);
                        let on_track = if gap <= 0.0 {
                            1.0 + (-gap / span).min(0.2) * 0.5
                        } else {
                            (1.0 - gap / span).max(-0.5)
                        };
                        // And every step toward the checkpoint itself counts.
                        let toward = (dir * (have - start as f64) / span).clamp(0.0, 1.0);
                        weight * (0.6 * on_track + 0.4 * toward)
                    }
                    StageState::Met { weight, .. } => weight * 1.1,
                    StageState::Off | StageState::SwitchToWinning => 0.0,
                };
                total += unit * x;
            }
        }
        total
    }

    /// How well player `q` does on one creator goal: 1 met, 0 not at all,
    /// below 0 for a "keep" goal that is broken.
    fn goal_score(
        &self,
        s: &MatchState,
        g: &GoalKind,
        wanted: &HashSet<String>,
        q: usize,
        opponents: &[usize],
    ) -> f64 {
        let res = |r: &str, q: usize| {
            s.players
                .get(q)
                .and_then(|p| p.resources.get(r))
                .copied()
                .unwrap_or(0)
        };
        let start = |r: &str| self.plan.starts.get(r).copied().unwrap_or(0);
        match g {
            GoalKind::Reach { resource_id, value } => {
                let (have, from) = (res(resource_id, q), start(resource_id));
                if from == *value {
                    return if have == *value { 1.0 } else { 0.0 };
                }
                let x = (have - from) as f64 / (value - from) as f64;
                // The last steps matter most.
                let x = x.clamp(0.0, 1.0);
                x * (0.6 + 0.4 * x)
            }
            GoalKind::KeepAbove { resource_id, value }
            | GoalKind::KeepBelow { resource_id, value } => {
                let dir = if matches!(g, GoalKind::KeepAbove { .. }) {
                    1.0
                } else {
                    -1.0
                };
                let have = res(resource_id, q) as f64;
                let span = ((start(resource_id) - value) as f64).abs().max(3.0);
                let m = dir * (have - *value as f64) / span;
                if m >= 0.0 {
                    0.1 * m.min(1.0)
                } else {
                    m.max(-1.5)
                }
            }
            GoalKind::Lead {
                resource_id,
                margin,
            } => {
                let mine = res(resource_id, q);
                let best_other = (0..s.players.len())
                    .filter(|&o| o != q && (q != self.me || opponents.contains(&o)))
                    .map(|o| res(resource_id, o))
                    .max()
                    .unwrap_or(0);
                (((mine - best_other - margin) as f64 + 5.0) / 10.0).clamp(0.0, 1.0)
            }
            GoalKind::Control {
                zone_id,
                count,
                cards,
            } => {
                let n = s
                    .instances
                    .values()
                    .filter(|i| i.controller == q && s.zones[i.zone].zone_id == *zone_id)
                    .filter(|i| {
                        cards.is_empty()
                            || (!i.face_down || i.controller == self.me)
                                && wanted.contains(&i.card_id)
                    })
                    .count();
                (n as f64 / (*count).max(1) as f64).min(1.0)
            }
            GoalKind::ZoneAtMost { zone_id, count } => {
                let n = count_zone(s, zone_id, q) as f64;
                let c = *count as f64;
                if n <= c {
                    0.0
                } else {
                    -((n - c) / (c + 3.0)).min(1.5)
                }
            }
            GoalKind::Condition { condition } => self.progress(s, condition, q).clamp(0.0, 1.0),
        }
    }

    /// Favorite cards on its side of the table count extra; avoided ones
    /// count against it, so it plays them only when nothing else is
    /// reasonable.
    fn preferences(&self, s: &MatchState) -> f64 {
        let p = self.plan;
        if p.favorite.is_empty() && p.avoid.is_empty() {
            return 0.0;
        }
        let mut v = 0.0;
        for i in s.instances.values() {
            if i.controller != self.me {
                continue;
            }
            let role = self.def.zone(&s.zones[i.zone].zone_id).map(|z| z.role);
            let fav = p.favorite.contains(&i.card_id);
            let avoid = p.avoid.contains(&i.card_id);
            match role {
                Some(ZoneRole::Play) if fav => v += 1.2,
                Some(ZoneRole::Play) if avoid => v -= 1.5,
                Some(ZoneRole::Hand) if fav => v += 0.25,
                _ => {}
            }
        }
        v
    }

    /// One player's standing: progress on the goals plus what they have.
    fn side(&self, s: &MatchState, q: usize, opponent: bool, mode: &Mode) -> f64 {
        let def = self.def;
        let p = &s.players[q];
        let mut goals = 0.0;
        for (gi, g) in self.prof.goals.iter().enumerate() {
            // Progress on a win goal for itself (or a safety goal for an
            // opponent) is progress toward winning; the rest keeps it safe.
            let toward_win = opponent != g.is_win_goal();
            let factor = self.plan.rule_weights.get(gi).copied().unwrap_or(1.0)
                * if toward_win { mode.attack } else { mode.defend };
            if factor == 0.0 {
                continue;
            }
            goals += factor
                * match g {
                    Goal::KeepAbove {
                        resource,
                        value,
                        span,
                    } => {
                        let mut m =
                            (p.resources.get(resource).copied().unwrap_or(0) - value) as f64;
                        // Cards that can hit this resource directly threaten it.
                        if self.set.pressure > 0.0 {
                            m -= self.set.pressure * self.pressure(s, q, resource);
                        }
                        let x = (m / span).clamp(0.0, 1.5);
                        // Concave: each point matters more when close to losing.
                        self.set.w.goal * x * (1.6 - 0.6 * x.min(1.0))
                    }
                    Goal::Reach {
                        resource,
                        value,
                        start,
                    } => {
                        let have = p.resources.get(resource).copied().unwrap_or(0);
                        let x = ((have - start) as f64 / ((value - start) as f64).max(1.0))
                            .clamp(0.0, 1.0);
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
        let sweep = if q == self.me && self.set.caution > 0.0 {
            self.sweep_risk(s)
        } else {
            None
        };
        let mut exposed: Vec<f64> = vec![];
        let max_hand = def
            .rules
            .turn
            .max_hand_size
            .map(|m| m as usize)
            .unwrap_or(usize::MAX);
        for (zi, z) in s.zones.iter().enumerate() {
            let role = def.zone(&z.zone_id).map(|d| d.role).unwrap_or_default();
            match role {
                ZoneRole::Play => {
                    for id in &z.cards {
                        let Some(i) = s.instances.get(id) else {
                            continue;
                        };
                        if i.controller != q || i.zone != zi {
                            continue;
                        }
                        let v = if i.face_down && i.controller != self.me {
                            self.prof.average_card
                        } else {
                            self.card_value(i)
                        };
                        stuff += v + self.place_worth(s, i);
                        if let Some((field, amount, _)) = &sweep {
                            let hit = if field.is_empty() {
                                self.prof
                                    .life_fields
                                    .iter()
                                    .any(|f| values::number_value(def, i, f).is_some())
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
                                if self
                                    .prof
                                    .no_source
                                    .get(q)
                                    .is_some_and(|n| n.contains(&i.card_id))
                                {
                                    // It can never pay for this card.
                                    return 0.15;
                                }
                                let base =
                                    self.prof.card_base.get(&i.card_id).copied().unwrap_or(1.0);
                                // A card that can answer the opponent is worth
                                // holding until there is something to answer.
                                let answer = if self.prof.response_cards.contains(&i.card_id) {
                                    self.plan.answer_value
                                } else {
                                    0.0
                                };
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
        // Cards bought from a market make the deck better, wherever they
        // are now; the price says how much.
        if !self.prof.market_worth.is_empty() {
            for i in s.instances.values().filter(|i| i.owner == q && !i.common) {
                stuff += self.prof.market_worth.get(&i.card_id).unwrap_or(&0.0);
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
            let role = self
                .def
                .zone(&z.zone_id)
                .map(|d| d.role)
                .unwrap_or_default();
            if !matches!(role, ZoneRole::Deck | ZoneRole::Hand) {
                continue;
            }
            if role == ZoneRole::Hand {
                hand += z.cards.len();
            }
            for id in &z.cards {
                unseen += 1;
                let Some(i) = s.instances.get(id) else {
                    continue;
                };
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
                    let Some(n) = values::number_value(def, i, &f.id) else {
                        continue;
                    };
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
                conditions
                    .iter()
                    .map(|c| self.progress(s, c, q))
                    .sum::<f64>()
                    / conditions.len() as f64
            }
            Condition::Any { conditions } => conditions
                .iter()
                .map(|c| self.progress(s, c, q))
                .fold(0.0, f64::max),
            Condition::ResourceAtLeast {
                resource_id,
                amount,
            } => {
                let have = s.players[q]
                    .resources
                    .get(resource_id)
                    .copied()
                    .unwrap_or(0);
                have as f64 / (*amount).max(1) as f64
            }
            Condition::CardCount {
                zone,
                owner,
                card_type_id,
                element_id,
                keyword_id,
                comparison: Comparison::AtLeast,
                count,
            } => {
                let n = s
                    .instances
                    .values()
                    .filter(|i| s.zones[i.zone].zone_id == *zone)
                    .filter(|i| self.def.is_who(*owner, q, i.controller))
                    .filter(|i| {
                        card_type_id.as_ref().is_none_or(|t| {
                            self.def
                                .cards
                                .get(&i.card_id)
                                .is_some_and(|c| &c.card_type_id == t)
                        })
                    })
                    .filter(|i| {
                        element_id
                            .as_ref()
                            .is_none_or(|e| values::elements(self.def, i).contains(e))
                    })
                    .filter(|i| {
                        keyword_id
                            .as_ref()
                            .is_none_or(|k| values::has_keyword(self.def, i, k))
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

/// How many guesses at secret answers the computer weighs.
const SECRET_GUESSES: usize = 6;

/// Most single options of a choice the computer tries.
const SINGLE_OPTIONS: usize = 24;

/// Answers worth trying for a choice: nothing (when allowed), each single
/// option (spread over them when there are very many, such as the numbers of
/// a bid), and the first options up to the most allowed.
fn option_sets(c: &PendingChoice) -> Vec<Vec<usize>> {
    let n = if c.labels.is_empty() {
        c.options.len()
    } else {
        c.labels.len()
    };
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
        if c.labels.len() > SINGLE_OPTIONS {
            let last = SINGLE_OPTIONS - 1;
            out.extend((0..=last).map(|i| vec![i * (n - 1) / last]));
        } else {
            out.extend((0..n).take(SINGLE_OPTIONS).map(|i| vec![i]));
        }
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

// ------------------------------------------------------------------ plans

/// How the AI plays: the settings of its level, changed by a creator-made
/// opponent (goals, winning intent, mistakes, style, thinking, card
/// preferences). Built once per match.
#[derive(Debug, Clone)]
pub struct Plan {
    /// The opponent's name; `None` for a built-in level.
    pub name: Option<String>,
    set: Settings,
    win: WinIntent,
    avoid_losing: bool,
    win_weight: f64,
    /// How much its own standing on the rules' safety goals counts
    /// (style "life value").
    defend_weight: f64,
    /// Multiplier for each goal read from the rules (0 = off), in the
    /// profile's order.
    rule_weights: Vec<f64>,
    goals: Vec<CustomGoal>,
    /// For each goal, the card ids its card filter means (control goals).
    goal_cards: Vec<HashSet<String>>,
    staged: Vec<StagedGoal>,
    /// Starting value of each resource (for goals measured from the start).
    starts: HashMap<String, i64>,
    /// Card ids it favors and avoids.
    favorite: HashSet<String>,
    avoid: HashSet<String>,
    never_play_avoided: bool,
    /// Size of its slips (0 small to 1 large), slipping less when behind,
    /// and never slipping past a win or into a loss.
    slip_size: f64,
    fewer_slips_when_losing: bool,
    never_blunder_the_game: bool,
    /// -1 avoids gambles, 1 loves them.
    risk: f64,
    /// 0 spreads attention over the opponents, 1 goes after the leader.
    focus: f64,
    /// What it keeps in its opening hand.
    opening: OpeningHand,
    /// When it answers the opponent with response cards.
    response_use: ResponseUse,
    /// What holding a card that can answer is worth (cards).
    answer_value: f64,
    /// Pause between its moves: the pace, and a fixed pause for a custom pace.
    pace: Option<Pace>,
    pause_ms: Option<u32>,
    /// Plain words for the summary.
    pub summary: Vec<String>,
}

/// How a staged goal stands at a moment of the match.
#[derive(Debug, Clone, PartialEq)]
pub enum StageState {
    /// Aim for `target` now, on the way to `checkpoint` (by `round`).
    Active {
        target: f64,
        checkpoint: i64,
        round: u32,
        weight: f64,
        ahead: bool,
    },
    /// The last target is met and held.
    Met { value: i64, weight: f64 },
    /// It no longer cares about this goal.
    Off,
    /// It drops its own goals and plays to win.
    SwitchToWinning,
}

impl Plan {
    fn for_level(level: AiLevel, profile: &AiProfile) -> Plan {
        let set = Settings::base(level);
        Plan {
            name: None,
            focus: 0.5,
            risk: 0.0,
            slip_size: 0.4,
            fewer_slips_when_losing: false,
            never_blunder_the_game: false,
            set,
            win: WinIntent::PlayToWin,
            avoid_losing: true,
            win_weight: 1.0,
            defend_weight: 1.0,
            rule_weights: vec![1.0; profile.goals.len()],
            goals: vec![],
            goal_cards: vec![],
            staged: vec![],
            starts: HashMap::new(),
            favorite: HashSet::new(),
            avoid: HashSet::new(),
            never_play_avoided: false,
            opening: OpeningHand::default(),
            response_use: ResponseUse::Worthwhile,
            answer_value: 0.35,
            pace: None,
            pause_ms: None,
            summary: vec![],
        }
    }

    fn for_opponent(def: &GameDef, o: &OpponentSnapshot, profile: &AiProfile) -> Plan {
        let d: &AiOpponentData = &o.data;
        let level: AiLevel = d.base.into();
        let mut p = Plan::for_level(level, profile);
        p.name = Some(o.name.clone());
        let set = &mut p.set;
        // Thinking.
        match d.thinking.reply {
            Some(ReplyThinking::Full) => Settings::full_reply(set),
            Some(ReplyThinking::Simple) => {
                set.reply = true;
                set.reply_samples = 1;
                set.reply_plans = 2;
                set.reply_depth = 1;
                set.sims = set.sims.max(6_000);
                set.time = set.time.max(Duration::from_secs(15));
            }
            Some(ReplyThinking::Off) => {
                set.reply = false;
                set.opponent_responds = false;
            }
            None => {}
        }
        if let Some(n) = d.thinking.look_ahead {
            set.depth = n.clamp(1, 5);
        }
        if let Some(n) = d.thinking.moves_compared {
            set.beam = n.clamp(1, 8) as usize;
        }
        if let Some(n) = d.thinking.time_limit_secs {
            set.time = Duration::from_secs(n.clamp(1, 30) as u64);
        }
        if set.reply {
            *set = Settings::tuned(set.clone());
        }
        // Style.
        let st = &d.style;
        if let Some(x) = st.aggression {
            set.aggression = x.clamp(0.0, 2.0);
        }
        if let Some(x) = st.caution {
            set.caution = x.clamp(0.0, 1.0);
        }
        if let Some(x) = st.card_hoarding {
            set.w.hand = HAND_CARD * x.clamp(0.0, 2.0);
        }
        if let Some(x) = st.board_value {
            let x = x.clamp(0.0, 2.0);
            set.w.power *= x;
            set.w.life *= x;
        }
        if let Some(x) = st.pressure {
            set.pressure = x.clamp(0.0, 1.0);
        }
        if let Some(x) = st.life_value {
            p.defend_weight = x.clamp(0.0, 2.0);
        }
        if let Some(x) = st.risk {
            p.risk = x.clamp(-1.0, 1.0);
        }
        if let Some(x) = st.focus {
            p.focus = x.clamp(0.0, 1.0);
        }
        // Mulligans.
        if let Some(m) = d.mulligan {
            set.mulligans = match m {
                MulliganStyle::Never => 0,
                MulliganStyle::WhenBad => 1,
                MulliganStyle::Picky => 2,
            };
        }
        // Mistakes.
        if let Some(m) = &d.mistakes {
            if m.on {
                let rate = m.rate.unwrap_or(0.4).clamp(0.0, 1.0);
                set.blunder = 0.3 * rate;
                p.slip_size = m.size.unwrap_or(0.4).clamp(0.0, 1.0);
                p.fewer_slips_when_losing = m.fewer_when_losing;
                p.never_blunder_the_game = m.never_blunder_the_game;
            } else {
                set.blunder = 0.0;
                set.noise = 0.0;
                set.temperature = 0.0;
            }
        }
        // Winning.
        p.win = d.win;
        p.avoid_losing = d.avoid_losing;
        p.win_weight = d.win_weight.clamp(0.0, 2.0);
        let keys = profile.goal_keys();
        for t in &d.rule_goals {
            if let Some(i) = keys.iter().position(|k| *k == t.key) {
                p.rule_weights[i] = if t.off { 0.0 } else { t.weight.clamp(0.0, 5.0) };
            }
        }
        p.goals = d.goals.clone();
        p.goal_cards = d
            .goals
            .iter()
            .map(|g| match &g.kind {
                GoalKind::Control { cards, .. } => matching_cards(def, cards),
                _ => HashSet::new(),
            })
            .collect();
        p.staged = d
            .staged
            .iter()
            .filter(|g| !g.checkpoints.is_empty())
            .cloned()
            .collect();
        p.starts = def
            .resources
            .iter()
            .map(|r| (r.id.clone(), r.data.starting_value))
            .collect();
        // Card preferences.
        p.favorite = matching_cards(def, &d.cards.favorite);
        p.avoid = matching_cards(def, &d.cards.avoid);
        p.avoid.retain(|c| !p.favorite.contains(c));
        p.never_play_avoided = d.cards.never_play_avoided;
        // Opening hand, responses and pacing.
        p.opening = d.opening.clone();
        if let Some(u) = d.responses.uses {
            p.response_use = u;
        }
        if let Some(h) = d.responses.hold_back {
            p.answer_value = 0.7 * h.clamp(0.0, 1.0);
        }
        p.pace = d.pacing.pace;
        p.pause_ms = d.pacing.pause_ms;
        p.summary = plan_summary(def, d, &p);
        p
    }

    /// How a staged goal stands for player `q` (whose own turns count
    /// when the goal counts turns).
    pub fn stage(&self, s: &MatchState, g: &StagedGoal, q: usize, start: i64) -> StageState {
        let n = s.players.len().max(1) as u32;
        let round = match g.count {
            RoundCount::Rounds => super::teams::round(s),
            RoundCount::OwnTurns if s.teams.rounds > 0 => super::teams::round(s),
            RoundCount::OwnTurns => {
                let offset = ((q + n as usize - s.first_player) % n as usize) as u32;
                if s.turn > offset {
                    (s.turn - 1 - offset) / n + 1
                } else {
                    0
                }
            }
        };
        let have = s
            .players
            .get(q)
            .and_then(|p| p.resources.get(&g.resource_id))
            .copied()
            .unwrap_or(0);
        let last = g.checkpoints.last().expect("checked when built");
        // Up or down: toward the last target from the start.
        let dir: i64 = if last.value >= start { 1 } else { -1 };
        let met = |v: i64| dir * (have - v) >= 0;
        if met(last.value) {
            return match g.after_last {
                AfterLast::Hold => StageState::Met {
                    value: last.value,
                    weight: last.weight,
                },
                AfterLast::Stop => StageState::Off,
                AfterLast::SwitchToWinning => StageState::SwitchToWinning,
            };
        }
        let mut prev = (0u32, start);
        let mut carry: Option<i64> = None;
        for c in &g.checkpoints {
            if round > c.round {
                if !met(c.value) {
                    match g.if_missed {
                        IfMissed::MoveOn => {}
                        IfMissed::KeepTrying => {
                            carry = Some(match carry {
                                Some(x) if dir * (x - c.value) >= 0 => x,
                                _ => c.value,
                            })
                        }
                        IfMissed::GiveUp => return StageState::Off,
                        IfMissed::SwitchToWinning => return StageState::SwitchToWinning,
                    }
                }
                prev = (c.round, c.value);
                continue;
            }
            let span = (c.round - prev.0).max(1) as f64;
            let done = (round.saturating_sub(prev.0)) as f64 / span;
            let mut target = prev.1 as f64 + (c.value - prev.1) as f64 * done.clamp(0.0, 1.0);
            if let Some(x) = carry {
                if (dir as f64) * (x as f64 - target) > 0.0 {
                    target = x as f64;
                }
            }
            return StageState::Active {
                target,
                checkpoint: c.value,
                round: c.round,
                weight: c.weight,
                ahead: (dir as f64) * (have as f64 - target) >= 0.0,
            };
        }
        // Every checkpoint's round has passed.
        if let Some(x) = carry {
            if !met(x) {
                return StageState::Active {
                    target: x as f64,
                    checkpoint: x,
                    round: last.round,
                    weight: last.weight,
                    ahead: false,
                };
            }
        }
        match g.after_last {
            AfterLast::Hold => StageState::Active {
                target: last.value as f64,
                checkpoint: last.value,
                round: last.round,
                weight: last.weight,
                ahead: false,
            },
            AfterLast::Stop => StageState::Off,
            AfterLast::SwitchToWinning => StageState::SwitchToWinning,
        }
    }

    /// The staged goals' states for the AI itself, in order (the thinking
    /// panel's "on track / behind / met").
    pub fn stages(&self, def: &GameDef, s: &MatchState, me: usize) -> Vec<StageState> {
        self.staged
            .iter()
            .map(|g| {
                let q = match g.target {
                    GoalTarget::Me => me,
                    _ => (0..s.players.len())
                        .find(|&q| !def.allied(q, me))
                        .unwrap_or(me),
                };
                self.stage(
                    s,
                    g,
                    q,
                    self.starts.get(&g.resource_id).copied().unwrap_or(0),
                )
            })
            .collect()
    }
}

/// The card ids a filter means in this game.
pub(crate) fn matching_cards(def: &GameDef, f: &CardFilter) -> HashSet<String> {
    if f.is_empty() {
        return HashSet::new();
    }
    let mut out: HashSet<String> = f
        .card_ids
        .iter()
        .filter(|c| def.cards.contains_key(*c))
        .cloned()
        .collect();
    if f.has_traits() {
        for (id, card) in &def.cards {
            let type_ok =
                f.card_type_ids.is_empty() || f.card_type_ids.contains(&card.card_type_id);
            let traits = super::values::printed_traits(def, card);
            let element_ok =
                f.element_ids.is_empty() || f.element_ids.iter().any(|e| traits.0.contains(e));
            let keyword_ok =
                f.keyword_ids.is_empty() || f.keyword_ids.iter().any(|k| traits.1.contains(k));
            if type_ok && element_ok && keyword_ok {
                out.insert(id.clone());
            }
        }
    }
    out
}

/// The plan in plain words, for the summary.
fn plan_summary(def: &GameDef, d: &AiOpponentData, p: &Plan) -> Vec<String> {
    let mut out = vec![];
    let res = |r: &str| def.resource_name(r);
    out.push(format!(
        "Starts from {}{}.",
        match d.base {
            BaseSkill::Easy => "Easy",
            BaseSkill::Normal => "Normal",
        },
        if d.thinking.reply == Some(ReplyThinking::Full) {
            ", thinking about your reply in full"
        } else {
            ""
        }
    ));
    out.push(match d.win {
        WinIntent::PlayToWin => "Plays to win.".to_string(),
        WinIntent::GoalsFirst => {
            "Plays for its own goals first, but takes a win when it is there.".into()
        }
        WinIntent::IgnoreWin => {
            "Ignores the game's win conditions and plays only for its own goals.".into()
        }
        WinIntent::AvoidWin => "Avoids winning: it never makes a move that wins the match.".into(),
    });
    if !d.avoid_losing {
        out.push("Does not defend against losing.".into());
    }
    let who = |t: GoalTarget| match t {
        GoalTarget::Me => "its own",
        GoalTarget::Opponents => "the opponent's",
        GoalTarget::Leader => "the leading opponent's",
    };
    for g in &d.goals {
        let what = match &g.kind {
            GoalKind::Reach { resource_id, value } => {
                format!("bring {} {} to {value}", who(g.target), res(resource_id))
            }
            GoalKind::KeepAbove { resource_id, value } => format!(
                "keep {} {} at {value} or more",
                who(g.target),
                res(resource_id)
            ),
            GoalKind::KeepBelow { resource_id, value } => format!(
                "keep {} {} at {value} or less",
                who(g.target),
                res(resource_id)
            ),
            GoalKind::Lead {
                resource_id,
                margin,
            } => format!("lead in {} by {margin}", res(resource_id)),
            GoalKind::Control { zone_id, count, .. } => format!(
                "keep {count} or more matching cards in {} {}",
                who(g.target),
                def.zone_name(zone_id)
            ),
            GoalKind::ZoneAtMost { zone_id, count } => format!(
                "keep {} {} at {count} cards or fewer",
                who(g.target),
                def.zone_name(zone_id)
            ),
            GoalKind::Condition { .. } => "meet a custom condition".to_string(),
        };
        let when = match (g.from_round, g.to_round) {
            (Some(a), Some(b)) => format!(" from round {a} to {b}"),
            (Some(a), None) => format!(" from round {a}"),
            (None, Some(b)) => format!(" until round {b}"),
            _ => String::new(),
        };
        let mut w = what;
        if let Some(c) = w.get(..1) {
            w = c.to_uppercase() + &w[1..];
        }
        out.push(format!("{w}{when}."));
    }
    for g in &d.staged {
        let steps: Vec<String> = g
            .checkpoints
            .iter()
            .map(|c| {
                format!(
                    "{} by {} {}",
                    c.value,
                    if g.count == RoundCount::Rounds {
                        "round"
                    } else {
                        "its turn"
                    },
                    c.round
                )
            })
            .collect();
        let mut line = format!(
            "Aims for {} {}: {}",
            who(g.target),
            res(&g.resource_id),
            steps.join(", then ")
        );
        line.push_str(match g.after_last {
            AfterLast::SwitchToWinning => "; then plays to win.",
            AfterLast::Stop => "; then stops caring about it.",
            AfterLast::Hold => "; then holds it.",
        });
        out.push(line);
    }
    if !p.favorite.is_empty() {
        out.push(format!(
            "Favors {} card{}.",
            p.favorite.len(),
            if p.favorite.len() == 1 { "" } else { "s" }
        ));
    }
    if !p.avoid.is_empty() {
        out.push(format!(
            "{} {} card{}.",
            if p.never_play_avoided {
                "Never plays"
            } else {
                "Avoids"
            },
            p.avoid.len(),
            if p.avoid.len() == 1 { "" } else { "s" }
        ));
    }
    if p.set.blunder == 0.0 && p.set.noise == 0.0 && p.set.temperature == 0.0 {
        out.push("Makes no mistakes.".into());
    }
    match p.response_use {
        ResponseUse::Never => out.push("Never answers with response cards.".into()),
        ResponseUse::WhenGood => {
            out.push("Answers with response cards only when it clearly pays.".into())
        }
        ResponseUse::Worthwhile => {}
    }
    if !d.opening.keep_cards.is_empty() {
        let names: Vec<&str> = d
            .opening
            .keep_cards
            .iter()
            .filter_map(|c| def.cards.get(c))
            .map(|c| c.name.as_str())
            .collect();
        if !names.is_empty() {
            out.push(format!(
                "Always keeps an opening hand with {}.",
                names.join(" or ")
            ));
        }
    }
    match p.pace {
        Some(Pace::Fast) => out.push("Moves quickly.".into()),
        Some(Pace::Slow) => out.push("Takes its time between moves.".into()),
        Some(Pace::Custom) => out.push(format!(
            "Pauses {:.1} s between moves.",
            f64::from(p.pause_ms.unwrap_or(0)) / 1000.0
        )),
        _ => {}
    }
    if !d.talk.is_empty() {
        out.push(format!(
            "Talks at the table ({} rule{}).",
            d.talk.len(),
            if d.talk.len() == 1 { "" } else { "s" }
        ));
    }
    if let Some(h) = handicap_words(def, &d.handicap) {
        out.push(h);
    }
    if let Some(b) = &d.boss {
        boss_words(def, b, &mut out);
    }
    out
}

/// A boss battle in words: how strong it starts, and each phase.
fn boss_words(def: &GameDef, b: &BossData, out: &mut Vec<String>) {
    let rn = def.resource_name(&b.resource);
    let copies = |n: u32, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let mut line = match b.amount {
        Some(n) => format!("Boss: starts with {n} {rn}"),
        None => format!("Boss: starts with as much {rn} as a player"),
    };
    let x = &b.per_player;
    let mut more = vec![];
    if x.amount != 0 {
        more.push(format!("{:+} {rn}", x.amount));
    }
    if x.start_cards > 0 {
        more.push(format!("{} at the start", copies(x.start_cards, "card")));
    }
    if x.cards_per_turn > 0 {
        more.push(format!("{} each turn", copies(x.cards_per_turn, "card")));
    }
    if !more.is_empty() {
        line += &format!("; for each player beyond the first, {}", more.join(", "));
    }
    out.push(line + ".");
    match b.turns {
        Some(TeamTurns::Together) => {
            out.push("Players who fight it together have one turn together.".into())
        }
        Some(TeamTurns::Alternate) => out.push(
            "Players who fight it together have turns of their own, with a turn of the boss after each.".into(),
        ),
        None => {}
    }
    for p in &b.phases {
        let mut does = vec![];
        if p.draw > 0 {
            does.push(format!("draws {}", copies(p.draw, "card")));
        }
        if !p.summon.is_empty() {
            let cards: Vec<String> = p
                .summon
                .iter()
                .map(|c| format!("{} {}", c.count, def.card_name(&c.card_id)))
                .collect();
            does.push(format!("brings in {}", cards.join(", ")));
        }
        if !p.abilities.is_empty() {
            let n = p.abilities.len();
            does.push(format!(
                "gains {n} abilit{}",
                if n == 1 { "y" } else { "ies" }
            ));
        }
        if p.style != Default::default() {
            does.push("changes how it plays".into());
        }
        if !p.line.is_empty() {
            does.push(format!("says \"{}\"", p.line));
        }
        let at = match p.at {
            PhaseAt::Percent { percent } => format!("{percent}% of its {rn}"),
            PhaseAt::Amount { amount } => format!("{amount} {rn}"),
        };
        out.push(format!(
            "Phase \"{}\", at {at}: {}.",
            p.name,
            if does.is_empty() {
                "nothing changes yet".to_string()
            } else {
                does.join(", ")
            }
        ));
    }
}

/// A handicap in words ("Handicap: +5 Health and 2 extra cards at the
/// start; +1 Energy each turn from round 3."), or `None` without one.
pub fn handicap_words(def: &GameDef, h: &crate::setup::opponents::Handicap) -> Option<String> {
    let amounts = |res: &BTreeMap<String, i64>,
                   pools: &BTreeMap<String, i64>,
                   cards: u32,
                   card_word: &str|
     -> Vec<String> {
        let mut v: Vec<String> = res
            .iter()
            .filter(|(_, n)| **n != 0)
            .map(|(r, n)| format!("{n:+} {}", def.resource_name(r)))
            .collect();
        v.extend(
            pools
                .iter()
                .filter(|(_, n)| **n != 0)
                .map(|(e, n)| format!("{n:+} {} in the pool", def.pool_name(e))),
        );
        if cards > 0 {
            v.push(format!(
                "{cards} extra card{}{card_word}",
                if cards == 1 { "" } else { "s" }
            ));
        }
        v
    };
    let start = amounts(&h.start, &h.start_pools, h.start_cards, "");
    let turn = amounts(&h.per_turn, &h.per_turn_pools, h.cards_per_turn, " drawn");
    if start.is_empty() && turn.is_empty() {
        return None;
    }
    let mut parts = vec![];
    if !start.is_empty() {
        parts.push(format!("{} at the start", start.join(", ")));
    }
    if !turn.is_empty() {
        let from = match h.from_round {
            Some(r) if r > 1 => format!(" from round {r}"),
            _ => String::new(),
        };
        parts.push(format!("{} each turn{from}", turn.join(", ")));
    }
    Some(format!("Handicap: {}.", parts.join("; ")))
}

/// What a win is worth to the AI right now.
#[derive(Debug, Clone, Copy, PartialEq)]
enum OnWin {
    Take,
    Neutral,
    Avoid,
}

/// How much each kind of goal counts right now (see `Thinker::mode`).
#[derive(Debug, Clone, Copy)]
struct Mode {
    attack: f64,
    defend: f64,
    own: f64,
    on_win: OnWin,
    /// A staged goal switched it to playing to win.
    switched: bool,
}

// ---------------------------------------------------------------- preview

/// A goal read from the rules, as the AI Opponents screen lists it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleGoalInfo {
    /// The key a `RuleGoalTweak` names.
    pub key: String,
    pub label: String,
}

/// What the AI Opponents screen shows beside the editor: the plan in
/// words, the goals read from the rules, and problems it can see.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpponentPreview {
    pub summary: Vec<String>,
    pub rule_goals: Vec<RuleGoalInfo>,
    pub warnings: Vec<String>,
}

/// Preview an opponent's settings on this game (without decks: what it
/// reads from cards depends on the decks of the match). `deck_exists`
/// says whether a saved deck id exists.
pub fn preview(
    def: &GameDef,
    name: &str,
    data: &AiOpponentData,
    deck_exists: &dyn Fn(&str) -> bool,
) -> OpponentPreview {
    let profile = AiProfile::study(def, &[]);
    let o = OpponentSnapshot {
        id: String::new(),
        name: name.to_string(),
        data: data.clone(),
    };
    let plan = Plan::for_opponent(def, &o, &profile);
    let keys = profile.goal_keys();
    let rule_goals: Vec<RuleGoalInfo> = profile
        .goals
        .iter()
        .zip(&keys)
        .map(|(g, key)| RuleGoalInfo {
            key: key.clone(),
            label: match g {
                Goal::KeepAbove {
                    resource, value, ..
                } => format!(
                    "Keep its {} above {value}, and bring the opponent's down to it",
                    def.resource_name(resource)
                ),
                Goal::Reach {
                    resource, value, ..
                } => format!("Reach {value} {} first", def.resource_name(resource)),
                Goal::KeepCards { zone } => {
                    format!("Keep cards in its {} to draw", def.zone_name(zone))
                }
                Goal::Lead { resource, turns } => {
                    format!(
                        "Have the most {} when turn {turns} is reached",
                        def.resource_name(resource)
                    )
                }
                Goal::Condition { win: true, .. } => "Meet the rules' custom win condition".into(),
                Goal::Condition { win: false, .. } => {
                    "Avoid the rules' custom loss condition".into()
                }
            },
        })
        .collect();
    let mut warnings = vec![];
    for t in &data.rule_goals {
        if !keys.contains(&t.key) {
            warnings.push(format!(
                "It changes a goal from the rules that no longer exists ({}); remove that change.",
                t.key
            ));
        }
    }
    let own = !data.goals.is_empty() || !data.staged.is_empty();
    match data.win {
        WinIntent::GoalsFirst | WinIntent::IgnoreWin if !own => warnings.push(
            "It plays for its own goals but has none yet, so it only builds up its side of the table. Add a goal or a staged goal.".into(),
        ),
        WinIntent::AvoidWin => warnings.push(
            "It avoids winning, so the match ends only when the other player wins or another rule ends it (such as running out of cards).".into(),
        ),
        _ => {}
    }
    if data.win == WinIntent::PlayToWin
        && !keys.is_empty()
        && plan.rule_weights.iter().all(|w| *w == 0.0)
    {
        warnings.push("Every goal from the rules is turned off, so it plays only for its own goals and board strength.".into());
    }
    if keys.is_empty() {
        warnings.push("The game has no win condition the computer can read; it plays for its own goals and board strength.".into());
    }
    for g in &data.staged {
        let Some(r) = def.resource(&g.resource_id) else {
            continue;
        };
        let rn = def.resource_name(&g.resource_id);
        for c in &g.checkpoints {
            if r.data.max_value.is_some_and(|m| c.value > m) {
                warnings.push(format!(
                    "{} {rn} by round {} is above {rn}'s maximum ({}), so it can never be met.",
                    c.value,
                    c.round,
                    r.data.max_value.unwrap_or_default()
                ));
            }
            if c.value < r.data.min_value {
                warnings.push(format!(
                    "{} {rn} by round {} is below {rn}'s minimum ({}), so it can never be met.",
                    c.value, c.round, r.data.min_value
                ));
            }
        }
    }
    for g in &data.goals {
        if let GoalKind::Reach { resource_id, value } | GoalKind::KeepAbove { resource_id, value } =
            &g.kind
        {
            if let Some(r) = def.resource(resource_id) {
                if r.data.max_value.is_some_and(|m| *value > m) {
                    warnings.push(format!(
                        "A goal asks for {value} {}, above its maximum ({}).",
                        def.resource_name(resource_id),
                        r.data.max_value.unwrap_or_default()
                    ));
                }
            }
        }
    }
    if let Some(b) = &data.boss {
        let rn = def.resource_name(&b.resource);
        let falls = profile
            .goals
            .iter()
            .any(|g| matches!(g, Goal::KeepAbove { resource, .. } if *resource == b.resource));
        if !falls && def.resource(&b.resource).is_some() {
            warnings.push(format!(
                "Your rules have no win or loss condition for running out of {rn}, so taking the boss's {rn} does not beat it. Add one in Rules."
            ));
        }
        for p in &b.phases {
            if let (Some(full), PhaseAt::Amount { amount }) = (b.amount, p.at) {
                if amount >= full {
                    warnings.push(format!(
                        "Phase \"{}\" begins at {amount} {rn}, but the boss starts with {full}, so it begins at once.",
                        p.name
                    ));
                }
            }
        }
    }
    if let DeckChoice::Always { deck_id } = &data.deck {
        if !deck_exists(deck_id) {
            warnings.push("The deck it always plays no longer exists; pick another.".into());
        }
    }
    if let Some(d) = &data.suggested_deck_id {
        if data.deck == DeckChoice::PlayerChooses && !deck_exists(d) {
            warnings.push("Its suggested deck no longer exists.".into());
        }
    }
    OpponentPreview {
        summary: plan.summary.clone(),
        rule_goals,
        warnings,
    }
}
