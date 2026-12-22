//! The card generator: makes a batch of ordinary, playable cards from a
//! **recipe** (which card types, elements, hybrids, keywords, stat ranges,
//! cost curve, rarity spread, simple abilities and how strong the cards
//! should be). See `docs/card-generator.md`.
//!
//! Design:
//! * Nothing about a game is built in. Everything a recipe names (types,
//!   fields, elements, keywords, rarities, resources, zones) comes from the
//!   project's own setup, and cards are checked by the same validation a
//!   normal save uses.
//! * Generation is two passes: the batch is planned as a whole so shares come
//!   out as exact counts (largest remainder rounding), then each card is
//!   filled in on its own from a **power budget** of points worked out from
//!   its cost, rarity and the power slider.
//! * One seeded generator drives everything, so a recipe and a seed always
//!   give the same cards. Previewing writes nothing; creating saves the
//!   batch in one transaction and notes it on each card (`cards.generated`),
//!   so a batch can be found, and undone, later.

use super::ability::{keyword_entries, Ability};
use super::cards::{self, CardInput};
use super::model::*;
use super::refs::State;
use crate::db::Database;
use crate::engine::rng;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Most cards one batch can make.
pub const MAX_COUNT: u32 = 500;
/// File format name of an exported recipe.
pub const RECIPE_FORMAT: &str = "cardforge.recipe";
const RECIPE_FORMAT_VERSION: u32 = 1;
/// Most recipes a project keeps.
const MAX_RECIPES: usize = 200;

// ------------------------------------------------------------------ recipes

/// A share or weight given to one setup item (element, rarity, card type).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Weighted {
    pub id: String,
    /// Relative weight or share; only the proportions matter.
    pub weight: f64,
    /// Rarities: extra power, as a fraction (0.1 = 10% more points).
    #[serde(skip_serializing_if = "is_zero")]
    pub bonus: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// A whole-number range, both ends included.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Range {
    pub min: i64,
    pub max: i64,
}

impl Range {
    fn new(min: i64, max: i64) -> Range {
        Range { min, max }
    }
    fn ordered(self) -> (i64, i64) {
        (self.min.min(self.max), self.min.max(self.max))
    }
}

/// How cards may carry one keyword.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct KeywordRule {
    pub keyword_id: String,
    pub weight: f64,
    /// Points the keyword costs (without a value).
    pub points: f64,
    /// Points per point of the keyword's value (keywords that take one).
    pub points_per_value: f64,
    /// Value range for keywords that take a number (Rally 1 to 3).
    pub value: Range,
    /// Only on these card types / elements; empty = any.
    pub card_type_ids: Vec<String>,
    pub element_ids: Vec<String>,
}

/// The cost curve and how cost is paid.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CostRule {
    pub min: i64,
    pub max: i64,
    /// `flat`, `low`, `middle`, `high` or `custom` (uses `weights`).
    pub shape: String,
    /// Custom curve: cost -> relative number of cards.
    pub weights: BTreeMap<String, f64>,
    /// Element costs: share of the cost paid in the card's own elements
    /// (the rest is "any"), 0 to 1.
    pub own_element_share: f64,
    /// Resource costs: the resource cards cost (default: the first one).
    pub resource_id: Option<String>,
}

impl Default for CostRule {
    fn default() -> Self {
        CostRule {
            min: 1,
            max: 6,
            shape: "middle".into(),
            weights: BTreeMap::new(),
            own_element_share: 0.5,
            resource_id: None,
        }
    }
}

/// What a number field means for a card's strength.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StatRole {
    /// Higher is better (Attack, Health).
    #[default]
    Strength,
    /// Higher is worse; each point gives points back.
    Drawback,
    /// Always the same value; costs nothing.
    Fixed,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct StatRule {
    /// The number field's key (shared by every type that has it).
    pub field: String,
    pub min: i64,
    pub max: i64,
    pub role: StatRole,
    /// Points per point of the stat.
    pub points: f64,
    /// The value of a fixed stat.
    pub fixed: i64,
}

/// An element favoring a stat: more of the stat points go there.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct StatLean {
    pub element_id: String,
    pub field: String,
    /// Extra weight, 0 to 3 (1 = twice as likely as an even stat).
    pub weight: f64,
}

/// The power slider and the budget numbers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PowerRule {
    /// -3 (much weaker) to 3 (much stronger); each step is 10%.
    pub slider: i64,
    /// `stats` (default), `cost` or `both`: how a stronger or weaker
    /// batch shows up.
    pub apply_to: String,
    /// Budget for a card that costs nothing.
    pub base: f64,
    /// Extra budget per point of cost.
    pub per_cost: f64,
    /// Work `base` and `per_cost` out from the project's own cards.
    pub calibrate: bool,
    /// `low`, `medium` or `high`: how far one card may land from its budget
    /// (5, 10 or 20%).
    pub variety: String,
    /// Extra points per element beyond the first (harder to pay for).
    pub hybrid_bonus: f64,
}

impl Default for PowerRule {
    fn default() -> Self {
        PowerRule {
            slider: 0,
            apply_to: "stats".into(),
            base: 1.0,
            per_cost: 2.0,
            calibrate: true,
            variety: "medium".into(),
            hybrid_bonus: 0.5,
        }
    }
}

/// One simple ability that may be generated.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AbilityRule {
    /// `damage`, `heal`, `draw`, `discard`, `buff`, `gain`, `destroy`,
    /// `sacrificeDraw`, `sacrificeCost`, `deathDamage` or `custom`.
    pub pattern: String,
    pub weight: f64,
    /// The amount's range (damage dealt, cards drawn, ...).
    pub amount: Range,
    /// Damage: `card` (an enemy card) or `player` (the enemy player).
    pub target: String,
    /// Only on these card types; empty = any.
    pub card_type_ids: Vec<String>,
    /// Price override: points per point of amount (0 = the pattern's own),
    /// or the fixed points of a custom ability.
    pub points: f64,
    /// Custom abilities: the ability itself, its card text and a label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ability: Option<Value>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
}

/// What the simple abilities aim at, picked from the project's setup.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AbilityTargets {
    /// The zone cards are in play in.
    pub play_zone_id: Option<String>,
    /// The card type abilities aim at ("an enemy Unit"), and sacrifice.
    pub card_type_id: Option<String>,
    /// The stat damage lowers and destroy compares.
    pub damage_field: Option<String>,
    /// The stat buffs raise.
    pub buff_field: Option<String>,
    /// The players' life resource (damage to players, healing).
    pub player_resource_id: Option<String>,
    /// The resource "gain a resource" adds.
    pub gain_resource_id: Option<String>,
}

/// Values spread over a tags or choice field (subtypes), optionally tied
/// to elements.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TagRule {
    /// The field key (a tags or choice field).
    pub field: String,
    pub values: Vec<TagValue>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TagValue {
    pub value: String,
    /// Only for cards with one of these elements; empty = any card.
    pub element_ids: Vec<String>,
}

/// A word list for names. `key` is an element id (first words) or a card
/// type id (last words); empty = any.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct WordList {
    pub key: String,
    pub words: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct NameRule {
    /// `words` or `numbered`.
    pub mode: String,
    /// First words by element ("Ember", "Tide").
    pub first: Vec<WordList>,
    /// Last words by card type ("Hound", "Bolt").
    pub last: Vec<WordList>,
    /// Endings by element ("of Cinders", "the Unbroken"); empty = none.
    pub epithets: Vec<WordList>,
    /// Mix name shapes: "Ember Hound", "Hound of Cinders", "Ember Hound,
    /// the Unbroken" and "The Ember Hound" for the rarest cards. Off: always
    /// first word + last word.
    pub patterns: bool,
}

impl Default for NameRule {
    fn default() -> Self {
        NameRule {
            mode: "words".into(),
            first: vec![],
            last: vec![],
            epithets: vec![],
            patterns: true,
        }
    }
}

/// What keeps a batch from feeling like one card twenty times.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct VarietyRule {
    /// Give each card with stats a role (aggressive, defender, utility,
    /// value, finisher or balanced) that shapes its stats, keywords and
    /// abilities.
    pub roles: bool,
    /// Abilities on cards that stay in play may also happen when the card
    /// attacks, at the start of your turn, once per turn on demand, when
    /// one of your cards enters play, or when it is destroyed.
    pub triggers: bool,
    /// Damage and buffs may aim at all enemies, any card, one of your cards
    /// or the card itself, not only one enemy card or all your others.
    pub targets: bool,
    /// Make repeats less likely: an ability, trigger or keyword the batch
    /// already used is picked less often.
    pub spread: bool,
}

impl Default for VarietyRule {
    fn default() -> Self {
        VarietyRule {
            roles: true,
            triggers: true,
            targets: true,
            spread: true,
        }
    }
}

/// A card's role in the batch.
pub const ROLES: &[&str] = &[
    "balanced",
    "aggressive",
    "defender",
    "utility",
    "value",
    "finisher",
];

/// Shares of each role in a batch, in `ROLES` order.
const ROLE_WEIGHTS: &[f64] = &[2.0, 2.0, 2.0, 1.5, 1.5, 1.0];

/// Everything the generator is asked to make.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Recipe {
    pub name: String,
    pub count: u32,
    /// Card types and their shares.
    pub card_types: Vec<Weighted>,
    pub elements: Vec<Weighted>,
    /// Percent of cards with no element.
    pub colorless_share: f64,
    /// Percent of cards with two or more elements.
    pub hybrid_share: f64,
    /// Most elements on one card (2 or 3).
    pub max_elements: u32,
    /// Allowed combinations (element ids); empty = any combination.
    pub hybrid_sets: Vec<Vec<String>>,
    pub keywords: Vec<KeywordRule>,
    pub keywords_per_card: Range,
    pub cost: CostRule,
    pub stats: Vec<StatRule>,
    pub stat_leans: Vec<StatLean>,
    pub power: PowerRule,
    /// Rarities: `weight` is the share, `bonus` the extra power.
    pub rarities: Vec<Weighted>,
    pub abilities: Vec<AbilityRule>,
    pub abilities_per_card: Range,
    pub ability_targets: AbilityTargets,
    /// Percent of cards tagged for a hand-made ability.
    pub custom_ability_share: f64,
    /// Points kept aside on those cards.
    pub custom_ability_points: f64,
    pub tags: TagRule,
    pub set_id: Option<String>,
    pub names: NameRule,
    pub variety: VarietyRule,
}

impl Default for Recipe {
    fn default() -> Self {
        Recipe {
            name: String::new(),
            count: 20,
            card_types: vec![],
            elements: vec![],
            colorless_share: 0.0,
            hybrid_share: 0.0,
            max_elements: 2,
            hybrid_sets: vec![],
            keywords: vec![],
            keywords_per_card: Range::new(0, 1),
            cost: CostRule::default(),
            stats: vec![],
            stat_leans: vec![],
            power: PowerRule::default(),
            rarities: vec![],
            abilities: vec![],
            abilities_per_card: Range::new(0, 1),
            ability_targets: AbilityTargets::default(),
            custom_ability_share: 0.0,
            custom_ability_points: 2.0,
            tags: TagRule::default(),
            set_id: None,
            names: NameRule::default(),
            variety: VarietyRule::default(),
        }
    }
}

// ------------------------------------------------------------- the results

/// The fixed parts of one card, decided when the batch is planned.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Slot {
    pub card_type_id: String,
    pub rarity_id: Option<String>,
    /// The planned cost (before the power slider changes it).
    pub cost: i64,
    pub element_ids: Vec<String>,
    pub needs_ability: bool,
    /// The card's role (see `ROLES`); empty = none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub role: String,
}

/// One line of a card's points: what it got and what it cost.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PointLine {
    pub label: String,
    pub points: f64,
}

/// A card the generator made (not saved yet).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneratedCard {
    pub slot: Slot,
    pub card_type_id: String,
    pub name: String,
    pub values: Map<String, Value>,
    /// Points the card had to spend, and what it spent.
    pub budget: f64,
    pub spent: f64,
    pub points: Vec<PointLine>,
    /// Points kept aside for a hand-made ability.
    pub reserved: f64,
    /// `over` (stronger than its budget) or `under` (weaker), when the
    /// card is more than 15% off.
    pub flag: Option<String>,
    /// Why the card cannot be saved (it is left out on create).
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Calibration {
    pub card_type_id: String,
    /// The project's own cards that were measured.
    pub cards: usize,
    pub base: f64,
    pub per_cost: f64,
    /// False when there were too few cards and the recipe's numbers were used.
    pub used: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Cost -> cards.
    pub by_cost: BTreeMap<i64, usize>,
    /// Element id ("" = no element) -> cards (hybrids count once per element).
    pub by_element: BTreeMap<String, usize>,
    pub by_rarity: BTreeMap<String, usize>,
    pub by_type: BTreeMap<String, usize>,
    pub hybrids: usize,
    pub average_budget: f64,
    pub flagged: usize,
    pub with_problems: usize,
    pub needs_ability: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub seed: u64,
    pub cards: Vec<GeneratedCard>,
    pub summary: Summary,
    pub calibration: Vec<Calibration>,
    /// Rules that could not be met, in words.
    pub warnings: Vec<String>,
}

// ------------------------------------------------------------- generation

/// Make a batch from a recipe. Writes nothing.
pub fn preview(db: &Database, recipe: &Recipe, seed: Option<u64>) -> CoreResult<Preview> {
    let conn = db.conn();
    let state = State::load(&conn)?;
    let generated = all_notes(&conn)?.into_keys().collect();
    drop(conn);
    let gen = Generator::new(&state, recipe, generated)?;
    let seed = seed.unwrap_or_else(random_seed);
    Ok(gen.run(seed))
}

/// Make one card again for a planned slot (same type, rarity, cost and
/// elements), with a new seed. `taken` are names already used in the batch.
pub fn reroll(
    db: &Database,
    recipe: &Recipe,
    slot: &Slot,
    seed: u64,
    taken: &[String],
) -> CoreResult<GeneratedCard> {
    let conn = db.conn();
    let state = State::load(&conn)?;
    let generated = all_notes(&conn)?.into_keys().collect();
    drop(conn);
    let gen = Generator::new(&state, recipe, generated)?;
    let mut r = rng::seed(seed);
    let mut names: HashSet<String> = gen.existing_names.clone();
    names.extend(taken.iter().map(|n| n.to_lowercase()));
    let mut warn = Warnings::default();
    Ok(gen.fill(
        slot,
        &mut r,
        &mut names,
        0,
        &mut warn,
        &mut Spread::default(),
    ))
}

fn random_seed() -> u64 {
    let mut b = [0u8; 8];
    if getrandom::fill(&mut b).is_err() {
        return chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64;
    }
    u64::from_le_bytes(b) % 1_000_000_000
}

#[derive(Default)]
struct Warnings {
    list: Vec<String>,
    seen: HashSet<String>,
}

impl Warnings {
    fn add(&mut self, s: String) {
        if self.seen.insert(s.clone()) {
            self.list.push(s);
        }
    }
}

/// What the batch has used so far, so repeats can be made less likely.
#[derive(Default)]
struct Spread {
    used: HashMap<String, usize>,
}

impl Spread {
    fn add(&mut self, key: String) {
        *self.used.entry(key).or_insert(0) += 1;
    }
    /// A weight factor: 1 for something new, less for each earlier use.
    fn factor(&self, on: bool, key: &str, strength: f64) -> f64 {
        if !on {
            return 1.0;
        }
        let n = self.used.get(key).copied().unwrap_or(0) as f64;
        1.0 / (1.0 + strength * n)
    }
}

/// When a generated ability happens and what it aims at.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Form {
    /// `played`, `attacks`, `turnStart`, `activated`, `allyEnters` or
    /// `destroyed`.
    trigger: &'static str,
    /// Damage to cards: `one`, `all` or `any`. Buffs: `allies`, `ally` or
    /// `self`. Others: `default`.
    target: &'static str,
}

impl Form {
    /// Price factor: abilities that can happen again cost more.
    fn factor(&self) -> f64 {
        let t = match self.trigger {
            "attacks" => 1.25,
            "turnStart" => 1.6,
            "activated" => 1.35,
            "allyEnters" => 1.25,
            "destroyed" => 0.8,
            _ => 1.0,
        };
        let g = match self.target {
            "all" => 2.0,
            "any" => 0.9,
            "self" => 0.8,
            _ => 1.0,
        };
        t * g
    }
}

/// Patterns that may happen on more than "when played".
const REPEATABLE: &[&str] = &["damage", "heal", "draw", "discard", "gain", "buff"];

/// Name hints that a keyword suits an aggressive card or a defensive one.
const AGGRESSIVE_WORDS: &[&str] = &[
    "swift",
    "haste",
    "charge",
    "rush",
    "trample",
    "strike",
    "deathtouch",
    "fury",
    "frenzy",
    "berserk",
    "pierc",
    "rally",
    "lifelink",
    "flying",
    "quick",
    "menace",
    "rage",
];
const DEFENSIVE_WORDS: &[&str] = &[
    "defender",
    "taunt",
    "guard",
    "shield",
    "armor",
    "armour",
    "ward",
    "hexproof",
    "indestructible",
    "reach",
    "barrier",
    "sturdy",
    "regenerat",
    "vigilan",
    "protect",
    "wall",
];

fn role_pattern_weight(role: &str, pattern: &str) -> f64 {
    match (role, pattern) {
        ("aggressive", "damage") => 2.5,
        ("aggressive", "buff") => 2.0,
        ("defender", "heal") => 2.5,
        ("defender", "gain" | "destroy") => 1.5,
        ("utility", "draw" | "discard" | "destroy") => 2.0,
        ("value", "draw" | "gain" | "sacrificeDraw") => 2.0,
        ("value", "deathDamage") => 2.5,
        ("finisher", "damage" | "destroy") => 2.0,
        ("finisher", "buff") => 1.5,
        _ => 1.0,
    }
}

fn role_keyword_weight(role: &str, keyword_name: &str) -> f64 {
    let n = keyword_name.to_lowercase();
    let agg = AGGRESSIVE_WORDS.iter().any(|w| n.contains(w));
    let def = DEFENSIVE_WORDS.iter().any(|w| n.contains(w));
    match role {
        "aggressive" if agg => 2.5,
        "aggressive" if def => 0.5,
        "defender" if def => 2.5,
        "defender" if agg => 0.5,
        "finisher" if agg => 1.8,
        _ => 1.0,
    }
}

/// Budget numbers for one card type.
#[derive(Clone, Copy)]
struct Rate {
    base: f64,
    per_cost: f64,
}

struct Generator<'a> {
    state: &'a State,
    recipe: Recipe,
    rates: HashMap<String, Rate>,
    calibration: Vec<Calibration>,
    existing_names: HashSet<String>,
    play_zone: Option<String>,
    /// Cards the generator made earlier (left out of calibration).
    generated: HashSet<String>,
}

/// Largest remainder rounding: split `total` by `weights` into whole counts
/// that add up to `total`.
pub fn split(total: usize, weights: &[f64]) -> Vec<usize> {
    let sum: f64 = weights.iter().map(|w| w.max(0.0)).sum();
    if weights.is_empty() {
        return vec![];
    }
    if sum <= 0.0 {
        let mut out = vec![0; weights.len()];
        out[0] = total;
        return out;
    }
    let exact: Vec<f64> = weights
        .iter()
        .map(|w| w.max(0.0) / sum * total as f64)
        .collect();
    let mut out: Vec<usize> = exact.iter().map(|x| x.floor() as usize).collect();
    let mut left = total - out.iter().sum::<usize>();
    let mut order: Vec<usize> = (0..weights.len()).collect();
    order.sort_by(|&a, &b| {
        let ra = exact[a] - exact[a].floor();
        let rb = exact[b] - exact[b].floor();
        rb.partial_cmp(&ra)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    for i in order {
        if left == 0 {
            break;
        }
        if weights[i] > 0.0 {
            out[i] += 1;
            left -= 1;
        }
    }
    out
}

fn field_of(ty: &CardTypeData, kind: FieldKind) -> Option<&FieldDef> {
    ty.fields.iter().find(|f| f.kind == kind)
}

fn text_field(ty: &CardTypeData) -> Option<&FieldDef> {
    ty.fields
        .iter()
        .find(|f| f.kind == FieldKind::LongText && f.id == "text")
        .or_else(|| field_of(ty, FieldKind::LongText))
}

fn pick_weighted(r: &mut u64, weights: &[f64]) -> Option<usize> {
    let sum: f64 = weights.iter().map(|w| w.max(0.0)).sum();
    if sum <= 0.0 {
        return None;
    }
    let mut x = rng::below(r, 1_000_000) as f64 / 1_000_000.0 * sum;
    for (i, w) in weights.iter().enumerate() {
        let w = w.max(0.0);
        if x < w {
            return Some(i);
        }
        x -= w;
    }
    weights.iter().rposition(|w| *w > 0.0)
}

fn between(r: &mut u64, range: Range) -> i64 {
    let (lo, hi) = range.ordered();
    lo + rng::below(r, (hi - lo + 1).max(1) as u64) as i64
}

fn unit(r: &mut u64) -> f64 {
    rng::below(r, 1_000_000) as f64 / 1_000_000.0
}

/// A version 4 UUID from the generator, so previews repeat exactly.
fn uuid_from(r: &mut u64) -> String {
    let a = rng::next(r);
    let b = rng::next(r);
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    uuid::Builder::from_random_bytes(bytes)
        .into_uuid()
        .to_string()
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn plural(n: i64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Default price per point of amount for each simple ability pattern.
fn pattern_price(pattern: &str) -> f64 {
    match pattern {
        "damage" => 1.75,
        "heal" => 1.0,
        "draw" => 2.5,
        "discard" => 3.0,
        "buff" => 1.0,
        "gain" => 0.75,
        "destroy" => 1.0,
        "sacrificeDraw" => 2.5,
        "sacrificeCost" => 1.75,
        "deathDamage" => 1.4,
        _ => 1.0,
    }
}

/// Patterns the generator knows, in the order the editor lists them.
pub const PATTERNS: &[&str] = &[
    "damage",
    "heal",
    "draw",
    "discard",
    "buff",
    "gain",
    "destroy",
    "sacrificeDraw",
    "sacrificeCost",
    "deathDamage",
    "custom",
];

impl<'a> Generator<'a> {
    fn new(
        state: &'a State,
        recipe: &Recipe,
        generated: HashSet<String>,
    ) -> CoreResult<Generator<'a>> {
        let mut recipe = recipe.clone();
        if recipe.count == 0 || recipe.count > MAX_COUNT {
            return Err(CoreError::Validation(format!(
                "choose how many cards to make, from 1 to {MAX_COUNT}"
            )));
        }
        recipe
            .card_types
            .retain(|w| w.weight > 0.0 && state.card_type(&w.id).is_some());
        if recipe.card_types.is_empty() {
            return Err(CoreError::Validation(
                "choose at least one card type to make".into(),
            ));
        }
        recipe
            .elements
            .retain(|w| w.weight > 0.0 && state.exists(SetupKind::Element, &w.id));
        recipe
            .rarities
            .retain(|w| w.weight > 0.0 && state.exists(SetupKind::Rarity, &w.id));
        recipe
            .keywords
            .retain(|k| k.weight > 0.0 && state.exists(SetupKind::Keyword, &k.keyword_id));
        recipe.abilities.retain(|a| a.weight > 0.0);
        recipe.max_elements = recipe.max_elements.clamp(2, 3);
        recipe.colorless_share = recipe.colorless_share.clamp(0.0, 100.0);
        recipe.hybrid_share = recipe
            .hybrid_share
            .clamp(0.0, 100.0 - recipe.colorless_share);
        recipe.custom_ability_share = recipe.custom_ability_share.clamp(0.0, 100.0);
        recipe.custom_ability_points = recipe.custom_ability_points.max(0.0);
        recipe.power.slider = recipe.power.slider.clamp(-3, 3);
        recipe.power.base = recipe.power.base.max(0.0);
        recipe.power.per_cost = recipe.power.per_cost.max(0.0);
        recipe.cost.own_element_share = recipe.cost.own_element_share.clamp(0.0, 1.0);
        recipe.cost.min = recipe.cost.min.clamp(0, 99);
        recipe.cost.max = recipe.cost.max.clamp(recipe.cost.min, 99);
        if let Some(s) = &recipe.set_id {
            if !state.exists(SetupKind::CardSet, s) {
                recipe.set_id = None;
            }
        }

        let play_zone = recipe
            .ability_targets
            .play_zone_id
            .clone()
            .filter(|z| state.rules.zones.iter().any(|x| &x.id == z))
            .or_else(|| {
                state
                    .rules
                    .zones
                    .iter()
                    .find(|z| z.role == ZoneRole::Play)
                    .map(|z| z.id.clone())
            });

        let existing_names = state.cards.iter().map(|c| c.name.to_lowercase()).collect();
        let mut g = Generator {
            state,
            recipe,
            rates: HashMap::new(),
            calibration: vec![],
            existing_names,
            play_zone,
            generated,
        };
        g.calibrate();
        Ok(g)
    }

    fn ty(&self, id: &str) -> &CardTypeData {
        self.state.card_type(id).expect("checked card type")
    }

    fn name(&self, kind: SetupKind, id: &str) -> String {
        self.state.name_of(kind, id).unwrap_or("?").to_string()
    }

    /// The stat rules that apply to a card type, with the field's own limits.
    fn stats_for(&self, ty: &CardTypeData) -> Vec<(StatRule, String)> {
        self.recipe
            .stats
            .iter()
            .filter_map(|s| {
                let f = ty
                    .fields
                    .iter()
                    .find(|f| f.id == s.field && f.kind == FieldKind::Number)?;
                let lo = f.min.map(|m| m.ceil() as i64).unwrap_or(i64::MIN);
                let hi = f.max.map(|m| m.floor() as i64).unwrap_or(i64::MAX);
                let (a, b) = Range::new(s.min, s.max).ordered();
                let mut s = s.clone();
                s.min = a.clamp(lo, hi);
                s.max = b.clamp(lo, hi).max(s.min);
                s.fixed = s.fixed.clamp(lo, hi);
                if s.points <= 0.0 && s.role != StatRole::Fixed {
                    s.points = 1.0;
                }
                Some((s, f.label.clone()))
            })
            .collect()
    }

    fn keyword_price(&self, rule: &KeywordRule, value: Option<i64>) -> f64 {
        rule.points
            + value
                .map(|v| v as f64 * rule.points_per_value)
                .unwrap_or(0.0)
    }

    /// The first number parameter of a keyword, if it takes one.
    fn keyword_param(&self, id: &str) -> Option<String> {
        self.state
            .keywords
            .iter()
            .find(|(i, _)| i.id == id)
            .and_then(|(_, k)| k.parameters.first())
            .map(|p| p.key.clone())
    }

    /// Points of an existing card, priced with this recipe.
    fn measure(&self, card: &Card, ty: &CardTypeData) -> Option<(f64, f64)> {
        let mut cost = 0.0;
        let mut has_cost = false;
        for f in &ty.fields {
            if matches!(f.kind, FieldKind::Cost | FieldKind::ElementCost) {
                if let Some(o) = card.values.get(&f.id).and_then(|v| v.as_object()) {
                    has_cost = true;
                    cost += o.values().filter_map(|n| n.as_f64()).sum::<f64>();
                }
            }
        }
        if !has_cost {
            return None;
        }
        let mut pts = 0.0;
        for (s, _) in self.stats_for(ty) {
            let v = card
                .values
                .get(&s.field)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            pts += match s.role {
                StatRole::Strength => v * s.points,
                StatRole::Drawback => -v * s.points,
                StatRole::Fixed => 0.0,
            };
        }
        if let Some(f) = field_of(ty, FieldKind::Keywords) {
            if let Some(v) = card.values.get(&f.id) {
                for (id, vals) in keyword_entries(v) {
                    let rule = self.recipe.keywords.iter().find(|k| k.keyword_id == id);
                    let value = vals.values().find_map(|x| x.as_i64());
                    pts += match rule {
                        Some(r) => self.keyword_price(r, value),
                        None => 1.5,
                    };
                }
            }
        }
        Some((cost, pts))
    }

    /// Fit points = base + per_cost x cost over the project's own cards of
    /// each type (not generated, not in the trash), when asked to.
    fn calibrate(&mut self) {
        let default = Rate {
            base: self.recipe.power.base,
            per_cost: self.recipe.power.per_cost,
        };
        let ids: Vec<String> = self
            .recipe
            .card_types
            .iter()
            .map(|w| w.id.clone())
            .collect();
        for id in ids {
            let ty = self.ty(&id).clone();
            let mut rate = default;
            if self.recipe.power.calibrate && !self.stats_for(&ty).is_empty() {
                let pts: Vec<(f64, f64)> = self
                    .state
                    .cards
                    .iter()
                    .filter(|c| c.card_type_id == id && c.deleted_at.is_none())
                    .filter(|c| !self.generated.contains(&c.id))
                    .filter_map(|c| self.measure(c, &ty))
                    .collect();
                let n = pts.len();
                let mut cal = Calibration {
                    card_type_id: id.clone(),
                    cards: n,
                    base: default.base,
                    per_cost: default.per_cost,
                    used: false,
                };
                if n >= 8 {
                    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n as f64;
                    let my = pts.iter().map(|p| p.1).sum::<f64>() / n as f64;
                    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
                    let sxy: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
                    if sxx > 0.0 {
                        let b = sxy / sxx;
                        let a = my - b * mx;
                        if b > 0.05 {
                            rate = Rate {
                                base: round1(a.max(0.0)),
                                per_cost: round1(b),
                            };
                            cal.base = rate.base;
                            cal.per_cost = rate.per_cost;
                            cal.used = true;
                        }
                    }
                }
                self.calibration.push(cal);
            }
            self.rates.insert(id, rate);
        }
    }

    /// Plan the batch and fill every card.
    fn run(&self, seed: u64) -> Preview {
        let mut r = rng::seed(seed);
        let mut warn = Warnings::default();
        let slots = self.plan(&mut r, &mut warn);
        let mut names = self.existing_names.clone();
        let mut cards = Vec::with_capacity(slots.len());
        let mut spread = Spread::default();
        for (i, s) in slots.iter().enumerate() {
            cards.push(self.fill(s, &mut r, &mut names, i, &mut warn, &mut spread));
        }
        self.check_unmet(&cards, &mut warn);
        let summary = summarize(&cards);
        Preview {
            seed,
            cards,
            summary,
            calibration: self.calibration.clone(),
            warnings: warn.list,
        }
    }

    fn cost_weights(&self) -> Vec<(i64, f64)> {
        let c = &self.recipe.cost;
        let (lo, hi) = (c.min, c.max);
        let mid = (lo + hi) as f64 / 2.0;
        (lo..=hi)
            .map(|x| {
                let w = match c.shape.as_str() {
                    "flat" => 1.0,
                    "low" => (hi - x + 1) as f64,
                    "high" => (x - lo + 1) as f64,
                    "custom" => c.weights.get(&x.to_string()).copied().unwrap_or(0.0),
                    _ => 1.0 + (hi - lo) as f64 / 2.0 - (x as f64 - mid).abs(),
                };
                (x, w.max(0.0))
            })
            .collect()
    }

    /// Exact counts per type, rarity, cost, element setup and custom-ability
    /// tag, shuffled together.
    fn plan(&self, r: &mut u64, warn: &mut Warnings) -> Vec<Slot> {
        let total = self.recipe.count as usize;
        let types = &self.recipe.card_types;
        let per_type = split(total, &types.iter().map(|w| w.weight).collect::<Vec<_>>());

        // Rarity over the whole batch.
        let mut rarities: Vec<Option<String>> = vec![];
        if self.recipe.rarities.is_empty() {
            rarities = vec![None; total];
        } else {
            let n = split(
                total,
                &self
                    .recipe
                    .rarities
                    .iter()
                    .map(|w| w.weight)
                    .collect::<Vec<_>>(),
            );
            for (w, k) in self.recipe.rarities.iter().zip(n) {
                rarities.extend(std::iter::repeat_n(Some(w.id.clone()), k));
            }
            rng::shuffle(r, &mut rarities);
        }
        // Custom-ability tags over the whole batch, favoring rarer cards
        // (later rarities in the list) a little.
        let tagged = ((self.recipe.custom_ability_share / 100.0) * total as f64).round() as usize;

        let mut slots = vec![];
        let curve = self.cost_weights();
        for (w, n) in types.iter().zip(per_type) {
            if n == 0 {
                continue;
            }
            let ty = self.ty(&w.id);
            let has_cost = field_of(ty, FieldKind::Cost).is_some()
                || field_of(ty, FieldKind::ElementCost).is_some();
            let mut costs: Vec<i64> = if has_cost {
                let counts = split(n, &curve.iter().map(|c| c.1).collect::<Vec<_>>());
                curve
                    .iter()
                    .zip(counts)
                    .flat_map(|(c, k)| std::iter::repeat_n(c.0, k))
                    .collect()
            } else {
                vec![0; n]
            };
            rng::shuffle(r, &mut costs);
            let elements = self.plan_elements(&w.id, n, r, warn);
            let roles = self.plan_roles(&w.id, &costs, r);
            for i in 0..n {
                slots.push(Slot {
                    card_type_id: w.id.clone(),
                    rarity_id: None,
                    cost: costs[i],
                    element_ids: elements[i].clone(),
                    needs_ability: false,
                    role: roles[i].clone(),
                });
            }
        }
        // Spread rarities: the slot order is by type, the rarity list is shuffled.
        for (s, rar) in slots.iter_mut().zip(rarities) {
            if self
                .ty(&s.card_type_id)
                .fields
                .iter()
                .any(|f| f.kind == FieldKind::Rarity)
            {
                s.rarity_id = rar;
            }
        }
        // Tag cards for a custom ability: rarer first, then at random.
        if tagged > 0 {
            let rank = |s: &Slot| -> usize {
                s.rarity_id
                    .as_ref()
                    .and_then(|id| self.recipe.rarities.iter().position(|w| &w.id == id))
                    .unwrap_or(0)
            };
            let mut order: Vec<(usize, u64)> = slots
                .iter()
                .enumerate()
                .map(|(i, s)| (i, rng::below(r, 1000) + rank(s) as u64 * 400))
                .collect();
            order.sort_by_key(|o| std::cmp::Reverse(o.1));
            for (i, _) in order.into_iter().take(tagged) {
                slots[i].needs_ability = true;
            }
        }
        rng::shuffle(r, &mut slots);
        // Keep cards grouped by type in the preview, in the recipe's order.
        let pos: HashMap<&str, usize> = types
            .iter()
            .enumerate()
            .map(|(i, w)| (w.id.as_str(), i))
            .collect();
        slots.sort_by_key(|s| pos.get(s.card_type_id.as_str()).copied().unwrap_or(0));
        slots
    }

    /// Roles for the cards of one type, by `ROLE_WEIGHTS` as exact counts.
    /// Finishers go to the most expensive cards. Types with no stats to
    /// shape get no role.
    fn plan_roles(&self, type_id: &str, costs: &[i64], r: &mut u64) -> Vec<String> {
        let n = costs.len();
        let ty = self.ty(type_id);
        let has_stats = self
            .stats_for(ty)
            .iter()
            .any(|(s, _)| s.role == StatRole::Strength);
        if !self.recipe.variety.roles || !has_stats {
            return vec![String::new(); n];
        }
        let counts = split(n, ROLE_WEIGHTS);
        let finishers = counts[ROLES.len() - 1];
        let mut rest: Vec<String> = vec![];
        for (k, c) in counts.iter().enumerate().take(ROLES.len() - 1) {
            rest.extend(std::iter::repeat_n(ROLES[k].to_string(), *c));
        }
        rng::shuffle(r, &mut rest);
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(costs[i]));
        let mut out = vec![String::new(); n];
        let mut rest = rest.into_iter();
        for (k, i) in order.into_iter().enumerate() {
            out[i] = if k < finishers {
                "finisher".to_string()
            } else {
                rest.next().unwrap_or_default()
            };
        }
        out
    }

    fn plan_elements(
        &self,
        type_id: &str,
        n: usize,
        r: &mut u64,
        warn: &mut Warnings,
    ) -> Vec<Vec<String>> {
        let ty = self.ty(type_id);
        let Some(field) = field_of(ty, FieldKind::Element) else {
            return vec![vec![]; n];
        };
        let els = &self.recipe.elements;
        if els.is_empty() {
            return vec![vec![]; n];
        }
        let colorless = if field.required {
            0
        } else {
            ((self.recipe.colorless_share / 100.0) * n as f64).round() as usize
        };
        let mut hybrid = if field.multiple && els.len() > 1 {
            ((self.recipe.hybrid_share / 100.0) * n as f64).round() as usize
        } else {
            if self.recipe.hybrid_share > 0.0 {
                warn.add(format!(
                    "{}: its element field holds one element, so it gets no hybrids",
                    self.name(SetupKind::CardType, type_id)
                ));
            }
            0
        };
        hybrid = hybrid.min(n - colorless.min(n));
        let single = n - colorless.min(n) - hybrid;
        let mut out: Vec<Vec<String>> = vec![];
        out.extend(std::iter::repeat_n(vec![], colorless.min(n)));
        let counts = split(single, &els.iter().map(|w| w.weight).collect::<Vec<_>>());
        for (w, k) in els.iter().zip(counts) {
            out.extend(std::iter::repeat_n(vec![w.id.clone()], k));
        }
        for _ in 0..hybrid {
            out.push(self.pick_hybrid(r));
        }
        rng::shuffle(r, &mut out);
        out
    }

    fn pick_hybrid(&self, r: &mut u64) -> Vec<String> {
        let sets: Vec<&Vec<String>> = self
            .recipe
            .hybrid_sets
            .iter()
            .filter(|s| {
                s.len() >= 2
                    && s.len() <= self.recipe.max_elements as usize
                    && s.iter()
                        .all(|e| self.recipe.elements.iter().any(|w| &w.id == e))
            })
            .collect();
        if !sets.is_empty() {
            return sets[rng::below(r, sets.len() as u64) as usize].clone();
        }
        let size = if self.recipe.max_elements >= 3
            && self.recipe.elements.len() >= 3
            && rng::below(r, 4) == 0
        {
            3
        } else {
            2
        };
        let mut pool: Vec<&Weighted> = self.recipe.elements.iter().collect();
        let mut out = vec![];
        while out.len() < size && !pool.is_empty() {
            let i =
                pick_weighted(r, &pool.iter().map(|w| w.weight).collect::<Vec<_>>()).unwrap_or(0);
            out.push(pool.remove(i).id.clone());
        }
        out
    }

    fn budget_scale(&self) -> (f64, f64) {
        // (stats scale, cost scale)
        let s = self.recipe.power.slider as f64 * 0.1;
        match self.recipe.power.apply_to.as_str() {
            "cost" => (1.0, 1.0 - s),
            "both" => (1.0 + s / 2.0, 1.0 - s / 2.0),
            _ => (1.0 + s, 1.0),
        }
    }

    fn variety(&self) -> f64 {
        match self.recipe.power.variety.as_str() {
            "low" => 0.05,
            "high" => 0.2,
            _ => 0.1,
        }
    }

    /// Fill one planned card.
    fn fill(
        &self,
        slot: &Slot,
        r: &mut u64,
        names: &mut HashSet<String>,
        index: usize,
        warn: &mut Warnings,
        spread: &mut Spread,
    ) -> GeneratedCard {
        let ty = self.ty(&slot.card_type_id);
        let role = if self.recipe.variety.roles {
            slot.role.as_str()
        } else {
            ""
        };
        let spread_on = self.recipe.variety.spread;
        let rate = self.rates.get(&slot.card_type_id).copied().unwrap_or(Rate {
            base: 1.0,
            per_cost: 2.0,
        });
        let bonus = slot
            .rarity_id
            .as_ref()
            .and_then(|id| self.recipe.rarities.iter().find(|w| &w.id == id))
            .map(|w| w.bonus)
            .unwrap_or(0.0);
        let (stat_scale, cost_scale) = self.budget_scale();
        let jitter = 1.0 + (unit(r) * 2.0 - 1.0) * self.variety();
        let mut budget =
            (rate.base + rate.per_cost * slot.cost as f64) * (1.0 + bonus) * stat_scale * jitter;
        let mut lines: Vec<PointLine> = vec![];
        let extra = slot.element_ids.len().saturating_sub(1) as f64;
        if extra > 0.0 && self.recipe.power.hybrid_bonus != 0.0 {
            let b = extra * self.recipe.power.hybrid_bonus;
            budget += b;
            lines.push(PointLine {
                label: format!("{} elements (harder to pay for)", slot.element_ids.len()),
                points: -b,
            });
        }
        let budget = round1(budget.max(0.0));
        let mut left = budget;
        let mut reserved = 0.0;
        if slot.needs_ability {
            reserved = self.recipe.custom_ability_points;
            left -= reserved;
            lines.push(PointLine {
                label: "Kept for a custom ability".into(),
                points: reserved,
            });
        }

        let mut values = Map::new();
        let stats = self.stats_for(ty);
        let strength: Vec<&(StatRule, String)> = stats
            .iter()
            .filter(|(s, _)| s.role == StatRole::Strength)
            .collect();
        // Minimum stats are paid first, so abilities and keywords do not
        // eat the points a card needs to stand on the table.
        let floor: f64 = strength.iter().map(|(s, _)| s.min as f64 * s.points).sum();

        // Abilities.
        let mut texts: Vec<String> = vec![];
        let mut abilities: Vec<Value> = vec![];
        let ab_field = field_of(ty, FieldKind::Abilities);
        if ab_field.is_some() && !self.recipe.abilities.is_empty() {
            let (mut lo, hi) = self.recipe.abilities_per_card.ordered();
            if strength.is_empty() {
                lo = lo.max(1); // nothing else to spend points on
            }
            let want = match role {
                // Cards built around what they do take at least one.
                "utility" | "value" => between(r, Range::new(lo.max(hi.min(1)), hi.max(lo))),
                // Cards built around their stats take as few as allowed.
                "aggressive" | "defender" => lo,
                _ => between(r, Range::new(lo, hi.max(lo))),
            }
            .max(0) as usize;
            let statless = strength.is_empty();
            let mut used: HashSet<usize> = HashSet::new();
            let mut tries = 0;
            loop {
                // Cards with no stats (spells) spend their points on
                // abilities: they take another while much is left.
                let more = statless && abilities.len() < 3 && left > budget * 0.15 + 0.3;
                if (abilities.len() >= want && !more) || tries >= 8 {
                    break;
                }
                tries += 1;
                let pool: Vec<(usize, &AbilityRule)> = self
                    .recipe
                    .abilities
                    .iter()
                    .enumerate()
                    .filter(|(i, a)| {
                        !used.contains(i)
                            && (a.card_type_ids.is_empty()
                                || a.card_type_ids.contains(&slot.card_type_id))
                            && self.pattern_ready(a).is_ok()
                    })
                    .collect();
                let weights: Vec<f64> = pool
                    .iter()
                    .map(|(_, a)| {
                        a.weight
                            * role_pattern_weight(role, &a.pattern)
                            * spread.factor(spread_on, &format!("p:{}", a.pattern), 0.5)
                    })
                    .collect();
                let Some(k) = pick_weighted(r, &weights) else {
                    break;
                };
                let (i, rule) = pool[k];
                used.insert(i);
                let form = self.pick_form(rule, slot, role, statless, r, spread);
                // The biggest amount the points allow, within the range.
                let room = (left - floor).max(0.0);
                let (amin, amax) = rule.amount.ordered();
                let price = |a: i64| self.ability_price(rule, a) * form.factor();
                let mut amount = if statless {
                    amax.max(1)
                } else {
                    between(r, rule.amount).max(1)
                };
                while amount > amin.max(1) && price(amount) > room {
                    amount -= 1;
                }
                let p = price(amount);
                if p > room && !(strength.is_empty() && abilities.is_empty()) {
                    continue;
                }
                match self.build_ability(rule, amount, slot, r, form) {
                    Ok((ab, text)) => {
                        spread.add(format!("p:{}", rule.pattern));
                        spread.add(format!("t:{}", form.trigger));
                        spread.add(format!("pt:{}:{}", rule.pattern, form.trigger));
                        left -= p;
                        lines.push(PointLine {
                            label: text.clone(),
                            points: round1(p),
                        });
                        texts.push(text);
                        abilities.push(ab);
                    }
                    Err(e) => warn.add(e),
                }
            }
        }
        if let (Some(f), false) = (ab_field, abilities.is_empty()) {
            values.insert(f.id.clone(), Value::Array(abilities));
        }

        // Keywords.
        let kw_field = field_of(ty, FieldKind::Keywords);
        let mut kw_entries: Vec<Value> = vec![];
        let mut kw_text: Vec<String> = vec![];
        if !self.recipe.keywords.is_empty() {
            let want = between(r, self.recipe.keywords_per_card).max(0) as usize;
            let mut used: HashSet<usize> = HashSet::new();
            for _ in 0..want {
                let pool: Vec<(usize, &KeywordRule)> = self
                    .recipe
                    .keywords
                    .iter()
                    .enumerate()
                    .filter(|(i, k)| {
                        !used.contains(i)
                            && (k.card_type_ids.is_empty()
                                || k.card_type_ids.contains(&slot.card_type_id))
                            && (k.element_ids.is_empty()
                                || slot.element_ids.iter().any(|e| k.element_ids.contains(e)))
                            // Types without a keywords field only get a
                            // keyword the rule names them for.
                            && (kw_field.is_some() || k.card_type_ids.contains(&slot.card_type_id))
                    })
                    .collect();
                let weights: Vec<f64> = pool
                    .iter()
                    .map(|(_, k)| {
                        k.weight
                            * role_keyword_weight(
                                role,
                                &self.name(SetupKind::Keyword, &k.keyword_id),
                            )
                            * spread.factor(spread_on, &format!("k:{}", k.keyword_id), 0.35)
                    })
                    .collect();
                let Some(k) = pick_weighted(r, &weights) else {
                    break;
                };
                let (i, rule) = pool[k];
                used.insert(i);
                let param = self.keyword_param(&rule.keyword_id);
                let room = (left - floor).max(0.0);
                let mut value = param.as_ref().map(|_| between(r, rule.value).max(1));
                if let Some(v) = value.as_mut() {
                    let (vmin, _) = rule.value.ordered();
                    while *v > vmin.max(1) && self.keyword_price(rule, Some(*v)) > room {
                        *v -= 1;
                    }
                }
                let p = self.keyword_price(rule, value);
                if p > room {
                    continue;
                }
                left -= p;
                spread.add(format!("k:{}", rule.keyword_id));
                let kname = self.name(SetupKind::Keyword, &rule.keyword_id);
                let shown = match value {
                    Some(v) => format!("{kname} {v}"),
                    None => kname,
                };
                lines.push(PointLine {
                    label: shown.clone(),
                    points: round1(p),
                });
                kw_text.push(format!("{{{shown}}}"));
                kw_entries.push(match (param, value) {
                    (Some(key), Some(v)) => json!({"id": rule.keyword_id, "values": {key: v}}),
                    _ => Value::String(rule.keyword_id.clone()),
                });
            }
        }
        if let (Some(f), false) = (kw_field, kw_entries.is_empty()) {
            values.insert(f.id.clone(), Value::Array(kw_entries));
        }

        // Stats: minimums, then the points left by weight (element leans).
        let mut stat_values: Vec<(String, String, i64, f64)> = vec![]; // key, label, value, price
        for (s, label) in &stats {
            match s.role {
                StatRole::Fixed => {
                    values.insert(s.field.clone(), json!(s.fixed));
                }
                StatRole::Drawback => {
                    let v = between(r, Range::new(s.min, s.max));
                    left += v as f64 * s.points;
                    if v != 0 {
                        lines.push(PointLine {
                            label: format!("{label} {v}"),
                            points: -(v as f64 * s.points),
                        });
                    }
                    values.insert(s.field.clone(), json!(v));
                }
                StatRole::Strength => {
                    left -= s.min as f64 * s.points;
                    stat_values.push((s.field.clone(), label.clone(), s.min, s.points));
                }
            }
        }
        let t = &self.recipe.ability_targets;
        let first_strength = strength.first().map(|(s, _)| s.field.clone());
        let last_strength = strength.last().map(|(s, _)| s.field.clone());
        let offense = t
            .buff_field
            .clone()
            .filter(|f| strength.iter().any(|(s, _)| &s.field == f))
            .or(first_strength);
        let defense = t
            .damage_field
            .clone()
            .filter(|f| strength.iter().any(|(s, _)| &s.field == f) && Some(f) != offense.as_ref())
            .or(last_strength.filter(|f| Some(f) != offense.as_ref()));
        let role_lean = |field: &str| -> f64 {
            let off = offense.as_deref() == Some(field);
            let def = defense.as_deref() == Some(field);
            match role {
                "aggressive" if off => 4.0,
                "aggressive" if def => 0.5,
                "defender" if def => 4.0,
                "defender" if off => 0.4,
                "finisher" if off => 2.0,
                _ => 1.0,
            }
        };
        let lean = |field: &str| -> f64 {
            role_lean(field)
                * (1.0
                    + self
                        .recipe
                        .stat_leans
                        .iter()
                        .filter(|l| l.field == field && slot.element_ids.contains(&l.element_id))
                        .map(|l| l.weight.clamp(0.0, 3.0))
                        .sum::<f64>())
        };
        loop {
            let open: Vec<usize> = stat_values
                .iter()
                .enumerate()
                .filter(|(_, (k, _, v, p))| {
                    let max = strength
                        .iter()
                        .find(|(s, _)| &s.field == k)
                        .map(|(s, _)| s.max)
                        .unwrap_or(*v);
                    *v < max && *p <= left + 0.25
                })
                .map(|(i, _)| i)
                .collect();
            if open.is_empty() {
                break;
            }
            let w: Vec<f64> = open
                .iter()
                .map(|&i| {
                    let base = lean(&stat_values[i].0);
                    if role == "balanced" {
                        // Even stats: the lowest one is the likeliest.
                        base / (1.0 + stat_values[i].2.max(0) as f64)
                    } else {
                        base
                    }
                })
                .collect();
            let i = open[pick_weighted(r, &w).unwrap_or(0)];
            stat_values[i].2 += 1;
            left -= stat_values[i].3;
        }
        for (k, label, v, p) in &stat_values {
            values.insert(k.clone(), json!(v));
            if *v != 0 {
                lines.push(PointLine {
                    label: format!("{label} {v}"),
                    points: round1(*v as f64 * p),
                });
            }
        }

        // Cost, after the power slider's cost share.
        let printed = if slot.cost > 0 {
            ((slot.cost as f64 * cost_scale).round() as i64).max(0)
        } else {
            0
        };
        if let Some(f) = field_of(ty, FieldKind::ElementCost) {
            values.insert(
                f.id.clone(),
                Value::Object(self.element_cost(printed, &slot.element_ids)),
            );
        } else if let Some(f) = field_of(ty, FieldKind::Cost) {
            let res = self
                .recipe
                .cost
                .resource_id
                .clone()
                .filter(|id| self.state.exists(SetupKind::Resource, id))
                .or_else(|| self.state.resources.first().map(|(i, _)| i.id.clone()));
            if let Some(res) = res {
                let mut m = Map::new();
                m.insert(res, json!(printed));
                values.insert(f.id.clone(), Value::Object(m));
            }
        }

        if let Some(f) = field_of(ty, FieldKind::Element) {
            if !slot.element_ids.is_empty() {
                let v = if f.multiple {
                    json!(slot.element_ids)
                } else {
                    json!(slot.element_ids[0])
                };
                values.insert(f.id.clone(), v);
            }
        }
        if let (Some(f), Some(id)) = (field_of(ty, FieldKind::Rarity), &slot.rarity_id) {
            values.insert(f.id.clone(), json!(id));
        }
        if let (Some(f), Some(id)) = (field_of(ty, FieldKind::CardSet), &self.recipe.set_id) {
            values.insert(f.id.clone(), json!(id));
        }
        self.apply_tag(ty, slot, r, &mut values);

        // Text: keywords (when the type has no keyword field, braces make
        // them count) and the abilities' sentences.
        if let Some(f) = text_field(ty) {
            let mut parts: Vec<String> = vec![];
            if kw_field.is_none() && !kw_text.is_empty() {
                parts.push(format!("{}.", kw_text.join(". ")));
            }
            parts.extend(texts.iter().cloned());
            if !parts.is_empty() {
                values.insert(f.id.clone(), json!(parts.join(" ")));
            }
        }

        let name = self.make_name(slot, r, names, index);
        let spent = round1(budget - left - reserved);
        let off = if budget > 0.0 {
            (spent + reserved - budget) / budget
        } else {
            0.0
        };
        let flag = if budget >= 2.0 && off > 0.15 {
            Some("over".to_string())
        } else if budget >= 2.0 && off < -0.15 {
            Some("under".to_string())
        } else {
            None
        };
        let problems = match cards::check_values(self.state, ty, &values, true) {
            Ok(clean) => {
                values = clean;
                vec![]
            }
            Err(p) => p,
        };
        GeneratedCard {
            slot: slot.clone(),
            card_type_id: slot.card_type_id.clone(),
            name,
            values,
            budget,
            spent,
            points: lines,
            reserved,
            flag,
            problems,
        }
    }

    fn element_cost(&self, total: i64, els: &[String]) -> Map<String, Value> {
        let mut m = Map::new();
        if total <= 0 {
            m.insert(ANY_ELEMENT.into(), json!(0));
            return m;
        }
        if els.is_empty() {
            m.insert(ANY_ELEMENT.into(), json!(total));
            return m;
        }
        let share = self.recipe.cost.own_element_share;
        let mut own = (total as f64 * share).round() as i64;
        if share > 0.0 {
            own = own.max(1);
        }
        // Every element of a hybrid shows in its cost when the cost allows.
        if share > 0.0 {
            own = own.max((els.len() as i64).min(total));
        }
        own = own.min(total);
        for i in 0..own {
            let e = &els[(i as usize) % els.len()];
            let n = m.get(e).and_then(|v| v.as_i64()).unwrap_or(0);
            m.insert(e.clone(), json!(n + 1));
        }
        if total - own > 0 {
            m.insert(ANY_ELEMENT.into(), json!(total - own));
        }
        m
    }

    fn apply_tag(
        &self,
        ty: &CardTypeData,
        slot: &Slot,
        r: &mut u64,
        values: &mut Map<String, Value>,
    ) {
        let rule = &self.recipe.tags;
        if rule.field.is_empty() || rule.values.is_empty() {
            return;
        }
        let Some(f) = ty.fields.iter().find(|f| {
            f.id == rule.field
                && matches!(
                    f.kind,
                    FieldKind::Tags | FieldKind::Choice | FieldKind::Text
                )
        }) else {
            return;
        };
        let fits: Vec<&TagValue> = rule
            .values
            .iter()
            .filter(|v| {
                !v.value.trim().is_empty()
                    && (v.element_ids.is_empty()
                        || slot.element_ids.iter().any(|e| v.element_ids.contains(e)))
            })
            .collect();
        // Values tied to the card's elements come first.
        let tied: Vec<&&TagValue> = fits.iter().filter(|v| !v.element_ids.is_empty()).collect();
        let pick = if !tied.is_empty() {
            tied[rng::below(r, tied.len() as u64) as usize]
                .value
                .clone()
        } else if !fits.is_empty() {
            fits[rng::below(r, fits.len() as u64) as usize]
                .value
                .clone()
        } else {
            return;
        };
        let pick = pick.trim().to_string();
        let v = match f.kind {
            FieldKind::Tags => json!([pick]),
            FieldKind::Choice if f.multiple => json!([pick]),
            _ => json!(pick),
        };
        values.insert(f.id.clone(), v);
    }

    fn make_name(
        &self,
        slot: &Slot,
        r: &mut u64,
        names: &mut HashSet<String>,
        index: usize,
    ) -> String {
        let type_name = self.name(SetupKind::CardType, &slot.card_type_id);
        let first_el = slot.element_ids.first().cloned().unwrap_or_default();
        let base = if self.recipe.names.mode == "numbered" {
            let el = if first_el.is_empty() {
                String::new()
            } else {
                format!("{} ", self.name(SetupKind::Element, &first_el))
            };
            format!("{el}{type_name} {:03}", index + 1)
        } else {
            let list = |lists: &Vec<WordList>, key: &str| -> Vec<String> {
                let own: Vec<String> = lists
                    .iter()
                    .filter(|l| l.key == key && !key.is_empty())
                    .flat_map(|l| l.words.iter().cloned())
                    .filter(|w| !w.trim().is_empty())
                    .collect();
                if !own.is_empty() {
                    return own;
                }
                lists
                    .iter()
                    .filter(|l| l.key.is_empty())
                    .flat_map(|l| l.words.iter().cloned())
                    .filter(|w| !w.trim().is_empty())
                    .collect()
            };
            let mut first = list(&self.recipe.names.first, &first_el);
            if slot.element_ids.len() > 1 {
                // A hybrid may borrow a word from any of its elements.
                for e in &slot.element_ids[1..] {
                    first.extend(list(&self.recipe.names.first, e));
                }
            }
            let last = list(&self.recipe.names.last, &slot.card_type_id);
            let a = if first.is_empty() {
                if first_el.is_empty() {
                    String::new()
                } else {
                    self.name(SetupKind::Element, &first_el)
                }
            } else {
                first[rng::below(r, first.len() as u64) as usize]
                    .trim()
                    .to_string()
            };
            let b = if last.is_empty() {
                type_name.clone()
            } else {
                last[rng::below(r, last.len() as u64) as usize]
                    .trim()
                    .to_string()
            };
            let plain = format!("{a} {b}").trim().to_string();
            if self.recipe.names.patterns {
                let mut ends = list(&self.recipe.names.epithets, &first_el);
                for e in slot.element_ids.iter().skip(1) {
                    ends.extend(list(&self.recipe.names.epithets, e));
                }
                let rarest = self.recipe.rarities.len() >= 3
                    && slot.rarity_id.is_some()
                    && slot.rarity_id.as_ref() == self.recipe.rarities.last().map(|w| &w.id);
                let end = if ends.is_empty() {
                    String::new()
                } else {
                    ends[rng::below(r, ends.len() as u64) as usize]
                        .trim()
                        .to_string()
                };
                let of = end.to_lowercase().starts_with("of ");
                let shapes = [
                    5.0,
                    if of { 2.0 } else { 0.0 },
                    if !end.is_empty() && !of { 1.5 } else { 0.0 },
                    if rarest && !a.is_empty() { 2.0 } else { 0.0 },
                ];
                match pick_weighted(r, &shapes) {
                    Some(1) => format!("{b} {end}"),
                    Some(2) => format!("{plain}, {end}"),
                    Some(3) => format!("The {plain}"),
                    _ => plain,
                }
            } else {
                plain
            }
        };
        let base: String = base.chars().take(52).collect();
        let base = base.trim().to_string();
        let mut name = base.clone();
        let mut n = 2;
        while names.contains(&name.to_lowercase()) {
            name = format!("{base} {}", roman(n));
            n += 1;
        }
        names.insert(name.to_lowercase());
        name
    }

    /// Whether an ability pattern can be built in this game, or why not.
    fn pattern_ready(&self, a: &AbilityRule) -> Result<(), String> {
        let t = &self.recipe.ability_targets;
        let need_zone = || {
            self.play_zone
                .clone()
                .ok_or_else(|| "the game has no play zone".to_string())
        };
        let need_type = || {
            t.card_type_id
                .clone()
                .filter(|id| self.state.card_type(id).is_some())
                .ok_or_else(|| "choose which card type abilities aim at".to_string())
        };
        let need_field = |f: &Option<String>, what: &str| {
            f.clone()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("choose the stat {what}"))
        };
        let need_res = |id: &Option<String>, what: &str| {
            id.clone()
                .filter(|x| self.state.exists(SetupKind::Resource, x))
                .ok_or_else(|| format!("choose the resource {what}"))
        };
        match a.pattern.as_str() {
            "damage" if a.target == "player" => {
                need_res(&t.player_resource_id, "players lose").map(|_| ())
            }
            "damage" => {
                need_zone()?;
                need_type()?;
                need_field(&t.damage_field, "damage lowers").map(|_| ())
            }
            "heal" => need_res(&t.player_resource_id, "players heal").map(|_| ()),
            "draw" | "discard" => Ok(()),
            "buff" => {
                need_zone()?;
                need_field(&t.buff_field, "buffs raise").map(|_| ())
            }
            "gain" => need_res(&t.gain_resource_id, "players gain").map(|_| ()),
            "destroy" => {
                need_zone()?;
                need_type()?;
                need_field(&t.damage_field, "destroy compares").map(|_| ())
            }
            "sacrificeDraw" => {
                need_zone()?;
                need_type().map(|_| ())
            }
            "sacrificeCost" | "deathDamage" => {
                if a.pattern == "sacrificeCost" {
                    need_zone()?;
                    need_type()?;
                }
                need_res(&t.player_resource_id, "players lose").map(|_| ())
            }
            "custom" => {
                let Some(v) = &a.ability else {
                    return Err("a custom ability to generate has no ability".into());
                };
                let ab: Ability = serde_json::from_value(v.clone())
                    .map_err(|e| format!("a custom ability to generate is not valid: {e}"))?;
                crate::effects::validate_abilities(&[ab], crate::effects::AbilityHome::Card)
            }
            other => Err(format!("unknown ability pattern \"{other}\"")),
        }
    }

    fn ability_price(&self, a: &AbilityRule, amount: i64) -> f64 {
        if a.pattern == "custom" {
            return a.points.max(0.0);
        }
        let per = if a.points > 0.0 {
            a.points
        } else {
            pattern_price(&a.pattern)
        };
        let n = amount as f64;
        match a.pattern.as_str() {
            "destroy" => 1.5 + per * n,
            "sacrificeDraw" => (per * n - 1.5).max(0.5),
            "sacrificeCost" => (per * n - 2.0).max(0.5),
            _ => per * n,
        }
    }

    /// When an ability happens and what it aims at: "when played" and the
    /// rule's own target unless the recipe's variety allows more.
    fn pick_form(
        &self,
        a: &AbilityRule,
        slot: &Slot,
        role: &str,
        statless: bool,
        r: &mut u64,
        spread: &Spread,
    ) -> Form {
        let v = &self.recipe.variety;
        let on = v.spread;
        let t = &self.recipe.ability_targets;
        let has_type = t
            .card_type_id
            .as_ref()
            .is_some_and(|id| self.state.card_type(id).is_some());
        let mut trigger = "played";
        if v.triggers && !statless && REPEATABLE.contains(&a.pattern.as_str()) {
            let ty = self.ty(&slot.card_type_id);
            let can_attack = ty.abilities.iter().any(|x| x.combat.is_some());
            let bias = |name: &str| -> f64 {
                match (role, name) {
                    ("aggressive", "attacks") => 3.0,
                    ("defender", "turnStart" | "destroyed") => 2.0,
                    ("utility", "activated") => 3.0,
                    ("value", "allyEnters") => 2.5,
                    ("value", "played") => 1.5,
                    ("finisher", "played") => 2.0,
                    ("finisher", "attacks") => 1.5,
                    _ => 1.0,
                }
            };
            let options: Vec<(&'static str, f64)> = [
                ("played", 4.0),
                ("attacks", if can_attack { 2.0 } else { 0.0 }),
                ("turnStart", 1.5),
                ("activated", 1.5),
                (
                    "allyEnters",
                    if has_type && self.play_zone.is_some() {
                        1.0
                    } else {
                        0.0
                    },
                ),
                ("destroyed", 1.0),
            ]
            .into_iter()
            .map(|(name, w)| {
                let w = w
                    * bias(name)
                    * spread.factor(on, &format!("t:{name}"), 0.3)
                    * spread.factor(on, &format!("pt:{}:{name}", a.pattern), 0.7);
                (name, w)
            })
            .collect();
            if let Some(k) = pick_weighted(r, &options.iter().map(|o| o.1).collect::<Vec<_>>()) {
                trigger = options[k].0;
            }
        }
        let mut target = "default";
        if v.targets {
            let options: Vec<(&'static str, f64)> = match a.pattern.as_str() {
                "damage" if a.target != "player" => vec![
                    ("one", 4.0),
                    ("all", if role == "finisher" { 2.4 } else { 1.2 }),
                    ("any", 1.0),
                ],
                "buff" => vec![
                    ("allies", 3.0),
                    ("ally", if has_type { 2.0 } else { 0.0 }),
                    (
                        "self",
                        if statless || trigger == "destroyed" {
                            0.0
                        } else {
                            1.5
                        },
                    ),
                ],
                _ => vec![],
            };
            if let Some(k) = pick_weighted(r, &options.iter().map(|o| o.1).collect::<Vec<_>>()) {
                target = options[k].0;
            }
        } else if a.pattern == "damage" && a.target != "player" {
            target = "one";
        } else if a.pattern == "buff" {
            target = "allies";
        }
        if target == "default" && a.pattern == "damage" && a.target != "player" {
            target = "one";
        }
        if target == "default" && a.pattern == "buff" {
            target = "allies";
        }
        Form { trigger, target }
    }

    /// Build an ability and its card text.
    fn build_ability(
        &self,
        a: &AbilityRule,
        n: i64,
        slot: &Slot,
        r: &mut u64,
        form: Form,
    ) -> Result<(Value, String), String> {
        self.pattern_ready(a)?;
        let t = &self.recipe.ability_targets;
        let id = uuid_from(r);
        let zone = self.play_zone.clone().unwrap_or_default();
        let ty_id = t.card_type_id.clone().unwrap_or_default();
        let ty_name = if ty_id.is_empty() {
            "card".to_string()
        } else {
            self.name(SetupKind::CardType, &ty_id)
        };
        let player_res = t.player_resource_id.clone().unwrap_or_default();
        let res_name = |id: &str| self.name(SetupKind::Resource, id);
        let played = match form.trigger {
            "attacks" => json!({"event": "attacks", "source": {"who": "this"}}),
            "turnStart" => json!({"event": "turnStarts", "whose": "self"}),
            "activated" => json!({"event": "activated", "oncePerTurn": true}),
            "allyEnters" => {
                let mut src = json!({"who": "mine"});
                if !ty_id.is_empty() {
                    src["cardTypeId"] = json!(ty_id);
                }
                json!({"event": "entersZone", "zone": zone, "source": src})
            }
            "destroyed" => json!({"event": "destroyed", "source": {"who": "this"}}),
            _ => json!({"event": "played", "source": {"who": "this"}}),
        };
        let enemy = |key: &str, prompt: &str| {
            json!({"key": key, "kind": "card",
                   "filter": {"zone": zone, "owner": "opponent", "cardTypeId": ty_id},
                   "count": {"min": 1, "max": 1}, "chooser": "controller", "prompt": prompt})
        };
        let mine = |key: &str, prompt: &str, exclude_self: bool| {
            let mut f = json!({"zone": zone, "owner": "self", "cardTypeId": ty_id});
            if exclude_self {
                f["excludeSelf"] = json!(true);
            }
            json!({"key": key, "kind": "card", "filter": f,
                   "count": {"min": 1, "max": 1}, "chooser": "controller", "prompt": prompt})
        };
        let hit_player = |amount: i64| {
            json!({"do": "effect", "effect": "cardforge.damage", "target": "opponent",
                   "params": {"amount": amount, "resource": player_res}})
        };
        let is_spell = self.stats_for(self.ty(&slot.card_type_id)).is_empty();
        let when = |s: &str| match form.trigger {
            "attacks" => format!("Whenever this attacks, {s}"),
            "turnStart" => format!("At the start of your turn, {s}"),
            "activated" => format!("Once per turn: {s}"),
            "allyEnters" => format!("Whenever a {ty_name} enters play under your control, {s}"),
            "destroyed" => format!("When this is destroyed, {s}"),
            _ if is_spell => {
                // One-time cards: their text is what they do.
                let mut c = s.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            }
            _ => format!("When played, {s}"),
        };
        let (mut ab, text) = match a.pattern.as_str() {
            "damage" if a.target == "player" => (
                json!({"trigger": played, "steps": [hit_player(n)]}),
                when(&format!("deal {n} damage to the enemy player.")),
            ),
            "damage" => {
                let field = t.damage_field.clone().unwrap_or_default();
                let (target, words) = match form.target {
                    "all" => {
                        let mut f = json!({"zone": zone, "owner": "opponent"});
                        if !ty_id.is_empty() {
                            f["cardTypeId"] = json!(ty_id);
                        }
                        (
                            json!({"key": "victim", "kind": "card", "filter": f,
                                   "count": {"min": 0, "max": 20}, "chooser": "all"}),
                            format!("deal {n} damage to each enemy {ty_name}."),
                        )
                    }
                    "any" => {
                        let mut tg = enemy("victim", &format!("Choose a {ty_name}"));
                        if let Some(f) = tg["filter"].as_object_mut() {
                            f.remove("owner");
                        }
                        (tg, format!("deal {n} damage to any {ty_name}."))
                    }
                    _ => (
                        enemy("victim", &format!("Choose an enemy {ty_name}")),
                        format!("deal {n} damage to an enemy {ty_name}."),
                    ),
                };
                (
                    json!({"trigger": played,
                           "targets": [target],
                           "steps": [{"do": "effect", "effect": "cardforge.damage", "target": "victim",
                                      "params": {"amount": n, "field": field}}]}),
                    when(&words),
                )
            }
            "heal" => (
                json!({"trigger": played,
                       "steps": [{"do": "effect", "effect": "cardforge.heal", "target": "controller",
                                  "params": {"amount": n, "resource": player_res}}]}),
                when(&format!("gain {n} {}.", res_name(&player_res))),
            ),
            "draw" => (
                json!({"trigger": played,
                       "steps": [{"do": "effect", "effect": "cardforge.draw", "target": "controller",
                                  "params": {"count": n}}]}),
                when(&format!("draw {}.", plural(n, "card", "cards"))),
            ),
            "discard" => (
                json!({"trigger": played,
                       "steps": [{"do": "effect", "effect": "cardforge.discard", "target": "opponent",
                                  "params": {"count": n}}]}),
                when(&format!(
                    "your opponent discards {} at random.",
                    plural(n, "card", "cards")
                )),
            ),
            "buff" => {
                let field = t.buff_field.clone().unwrap_or_default();
                let label = self.field_label(&field);
                let mut filter = json!({"zone": zone, "owner": "self", "excludeSelf": true});
                if !ty_id.is_empty() {
                    filter["cardTypeId"] = json!(ty_id);
                }
                match form.target {
                    "self" => (
                        json!({"trigger": played,
                               "steps": [{"do": "effect", "effect": "cardforge.modify-value", "target": "this",
                                          "params": {"field": field, "amount": n, "duration": {"type": "permanent"}}}]}),
                        when(&format!("this gets +{n} {label}.")),
                    ),
                    "ally" => (
                        json!({"trigger": played,
                               "targets": [mine("ally", &format!("Choose a {ty_name} of yours"), !is_spell)],
                               "steps": [{"do": "effect", "effect": "cardforge.modify-value", "target": "ally",
                                          "params": {"field": field, "amount": n, "duration": {"type": "permanent"}}}]}),
                        when(&format!(
                            "{} of yours gets +{n} {label}.",
                            if is_spell { format!("a {ty_name}") } else { format!("another {ty_name}") }
                        )),
                    ),
                    _ => (
                        json!({"trigger": played,
                               "targets": [{"key": "allies", "kind": "card", "filter": filter,
                                            "count": {"min": 0, "max": 20}, "chooser": "all"}],
                               "steps": [{"do": "effect", "effect": "cardforge.modify-value", "target": "allies",
                                          "params": {"field": field, "amount": n, "duration": {"type": "endOfTurn"}}}]}),
                        when(&format!("your other {ty_name}s get +{n} {label} this turn.")),
                    ),
                }
            }
            "gain" => {
                let res = t.gain_resource_id.clone().unwrap_or_default();
                (
                    json!({"trigger": played,
                           "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "target": "controller",
                                      "params": {"resource": res, "amount": n, "mode": "add"}}]}),
                    when(&format!("gain {n} {}.", res_name(&res))),
                )
            }
            "destroy" => {
                let field = t.damage_field.clone().unwrap_or_default();
                let label = self.field_label(&field);
                let mut target = enemy("victim", &format!("Choose an enemy {ty_name} to destroy"));
                target["filter"]["field"] = json!({"field": field, "comparison": "atMost", "value": n});
                (
                    json!({"trigger": played, "targets": [target],
                           "steps": [{"do": "effect", "effect": "cardforge.destroy", "target": "victim", "params": {}}]}),
                    when(&format!("destroy an enemy {ty_name} with {n} or less {label}.")),
                )
            }
            "sacrificeDraw" => (
                json!({"trigger": played,
                       "targets": [mine("victim", &format!("Choose a {ty_name} to sacrifice"), !is_spell)],
                       "steps": [{"do": "effect", "effect": "cardforge.sacrifice", "target": "victim", "params": {}},
                                 {"do": "effect", "effect": "cardforge.draw", "target": "controller", "params": {"count": n}}]}),
                when(&format!(
                    "sacrifice {} you control, then draw {}.",
                    if is_spell { format!("a {ty_name}") } else { format!("another {ty_name}") },
                    plural(n, "card", "cards")
                )),
            ),
            "sacrificeCost" => (
                json!({"trigger": {"event": "activated", "oncePerTurn": true},
                       "targets": [mine("meal", &format!("Choose a {ty_name} to sacrifice"), true)],
                       "steps": [{"do": "effect", "effect": "cardforge.sacrifice", "target": "meal", "params": {}},
                                 hit_player(n)]}),
                format!(
                    "Once per turn: sacrifice another {ty_name} you control to deal {n} damage to the enemy player."
                ),
            ),
            "deathDamage" => (
                json!({"trigger": {"event": "destroyed", "source": {"who": "this"}}, "steps": [hit_player(n)]}),
                format!("When this is destroyed, deal {n} damage to the enemy player."),
            ),
            "custom" => {
                let ab = a.ability.clone().unwrap_or_default();
                let text = if !a.text.trim().is_empty() {
                    a.text.trim().to_string()
                } else {
                    ab.get("text")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.trim().to_string())
                        .or_else(|| (!a.label.is_empty()).then(|| a.label.clone()))
                        .unwrap_or_else(|| {
                            ab.get("name").and_then(|v| v.as_str()).unwrap_or("Ability").to_string()
                        })
                };
                (ab, text)
            }
            other => return Err(format!("unknown ability pattern \"{other}\"")),
        };
        let o = ab.as_object_mut().ok_or("an ability must be an object")?;
        o.insert("abilityVersion".into(), json!(1));
        o.insert("id".into(), json!(id));
        if a.pattern != "custom" || !o.contains_key("name") {
            let label = if a.label.is_empty() {
                pattern_label(&a.pattern).to_string()
            } else {
                a.label.clone()
            };
            o.insert("name".into(), json!(label));
        }
        o.insert("text".into(), json!(text));
        Ok((ab, text))
    }

    fn field_label(&self, key: &str) -> String {
        self.state
            .card_types
            .iter()
            .flat_map(|(_, t)| t.fields.iter())
            .find(|f| f.id == key)
            .map(|f| f.label.clone())
            .unwrap_or_else(|| key.to_string())
    }

    fn check_unmet(&self, cards: &[GeneratedCard], warn: &mut Warnings) {
        for k in &self.recipe.keywords {
            let has = cards.iter().any(|c| {
                c.values.values().any(|v| match v {
                    Value::Array(a) => a.iter().any(|x| {
                        x.as_str() == Some(k.keyword_id.as_str())
                            || x.get("id").and_then(|i| i.as_str()) == Some(k.keyword_id.as_str())
                    }),
                    _ => false,
                }) || c.points.iter().any(|p| {
                    p.label == self.name(SetupKind::Keyword, &k.keyword_id)
                        || p.label.starts_with(&format!(
                            "{} ",
                            self.name(SetupKind::Keyword, &k.keyword_id)
                        ))
                })
            });
            if !has && self.recipe.keywords_per_card.max > 0 {
                warn.add(format!(
                    "{}: no card took it (its card type or element limits, or its points, left no room)",
                    self.name(SetupKind::Keyword, &k.keyword_id)
                ));
            }
        }
        for a in &self.recipe.abilities {
            if let Err(e) = self.pattern_ready(a) {
                let label = if a.label.is_empty() {
                    pattern_label(&a.pattern).to_string()
                } else {
                    a.label.clone()
                };
                warn.add(format!("{label}: not generated, because {e}"));
            }
        }
        for w in &self.recipe.card_types {
            let ty = self.ty(&w.id);
            if self.recipe.abilities_per_card.max > 0
                && !self.recipe.abilities.is_empty()
                && field_of(ty, FieldKind::Abilities).is_none()
            {
                warn.add(format!(
                    "{}: it has no abilities field, so it gets no simple abilities",
                    self.name(SetupKind::CardType, &w.id)
                ));
            }
        }
    }
}

fn roman(n: usize) -> String {
    const R: [&str; 10] = ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX"];
    if n < 10 {
        R[n].to_string()
    } else {
        n.to_string()
    }
}

/// The editor's name for an ability pattern.
pub fn pattern_label(p: &str) -> &'static str {
    match p {
        "damage" => "Deal damage",
        "heal" => "Heal",
        "draw" => "Draw cards",
        "discard" => "Opponent discards",
        "buff" => "Buff your side",
        "gain" => "Gain a resource",
        "destroy" => "Destroy",
        "sacrificeDraw" => "Sacrifice for cards",
        "sacrificeCost" => "Sacrifice as a cost",
        "deathDamage" => "Death trigger",
        "custom" => "Custom ability",
        _ => "Ability",
    }
}

fn summarize(cards: &[GeneratedCard]) -> Summary {
    let mut s = Summary::default();
    for c in cards {
        *s.by_type.entry(c.card_type_id.clone()).or_default() += 1;
        if c.slot.cost > 0 || !c.slot.element_ids.is_empty() || c.values.keys().any(|_| true) {
            *s.by_cost.entry(card_cost(c)).or_default() += 1;
        }
        if c.slot.element_ids.is_empty() {
            *s.by_element.entry(String::new()).or_default() += 1;
        }
        for e in &c.slot.element_ids {
            *s.by_element.entry(e.clone()).or_default() += 1;
        }
        if c.slot.element_ids.len() > 1 {
            s.hybrids += 1;
        }
        if let Some(r) = &c.slot.rarity_id {
            *s.by_rarity.entry(r.clone()).or_default() += 1;
        }
        s.average_budget += c.budget;
        if c.flag.is_some() {
            s.flagged += 1;
        }
        if !c.problems.is_empty() {
            s.with_problems += 1;
        }
        if c.slot.needs_ability {
            s.needs_ability += 1;
        }
    }
    if !cards.is_empty() {
        s.average_budget = round1(s.average_budget / cards.len() as f64);
    }
    s
}

/// The printed cost of a generated card (the sum of its cost amounts).
fn card_cost(c: &GeneratedCard) -> i64 {
    let mut total = 0;
    let mut any = false;
    for v in c.values.values() {
        if let Some(o) = v.as_object() {
            if o.values().all(|n| n.is_i64())
                && !o.is_empty()
                && !o.contains_key("source")
                && o.keys()
                    .any(|k| k == ANY_ELEMENT || uuid::Uuid::parse_str(k).is_ok())
            {
                total += o.values().filter_map(|n| n.as_i64()).sum::<i64>();
                any = true;
            }
        }
    }
    if any {
        total
    } else {
        c.slot.cost
    }
}

// --------------------------------------------------------- creating cards

/// What the generator keeps on each card it made (`cards.generated`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneratedNotes {
    pub batch_id: String,
    pub recipe: String,
    pub seed: u64,
    pub created_at: String,
    pub budget: f64,
    pub spent: f64,
    pub points: Vec<PointLine>,
    /// Tagged for a hand-made ability; cleared by the creator.
    pub needs_ability: bool,
    /// Points kept aside for that ability.
    pub reserved: f64,
    /// Simple abilities the generator gave the card (they don't count as
    /// the hand-made one).
    pub abilities: u32,
    /// Fingerprint of the card as it was made, to tell edited cards apart.
    pub fingerprint: String,
}

fn fingerprint(name: &str, data: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(name.as_bytes());
    h.update([0u8]);
    h.update(data.as_bytes());
    hex::encode(&h.finalize()[..12])
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateReport {
    pub batch_id: String,
    pub created: usize,
    /// Cards left out, with the reason.
    pub skipped: Vec<String>,
    pub card_ids: Vec<String>,
}

/// Save a previewed batch in one transaction. Cards with problems are left
/// out and listed.
pub fn create(
    project: &Project,
    recipe_name: &str,
    seed: u64,
    list: &[GeneratedCard],
) -> CoreResult<CreateReport> {
    if list.is_empty() {
        return Err(CoreError::Validation("there are no cards to create".into()));
    }
    if list.len() > MAX_COUNT as usize {
        return Err(CoreError::Validation(format!(
            "a batch can have at most {MAX_COUNT} cards"
        )));
    }
    let batch_id = uuid::Uuid::new_v4().to_string();
    project.db().with_transaction(|tx| {
        let state = State::load_setup(tx)?;
        let now = now_iso();
        let mut report = CreateReport {
            batch_id: batch_id.clone(),
            ..Default::default()
        };
        let mut taken: HashSet<String> = {
            let mut stmt = tx.prepare("SELECT name FROM cards")?;
            let names = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            names.into_iter().map(|n| n.to_lowercase()).collect()
        };
        for g in list {
            let mut name = g.name.trim().to_string();
            let base = name.clone();
            let mut n = 2;
            while taken.contains(&name.to_lowercase()) {
                name = format!("{base} {}", roman(n));
                n += 1;
            }
            let input = CardInput::values_only(
                None,
                g.card_type_id.clone(),
                name.clone(),
                g.values.clone(),
            );
            match cards::save_with_state(tx, &state, input, false) {
                Ok(card) => {
                    taken.insert(name.to_lowercase());
                    let notes = GeneratedNotes {
                        batch_id: batch_id.clone(),
                        recipe: recipe_name.trim().to_string(),
                        seed,
                        created_at: now.clone(),
                        budget: g.budget,
                        spent: g.spent,
                        points: g.points.clone(),
                        needs_ability: g.slot.needs_ability,
                        reserved: g.reserved,
                        abilities: ability_count(&card, state.card_type(&card.card_type_id)) as u32,
                        fingerprint: {
                            let data: String = tx.query_row(
                                "SELECT data FROM cards WHERE id = ?1",
                                [&card.id],
                                |r| r.get(0),
                            )?;
                            fingerprint(&card.name, &data)
                        },
                    };
                    tx.execute(
                        "UPDATE cards SET generated = ?2 WHERE id = ?1",
                        params![card.id, serde_json::to_string(&notes).unwrap_or_default()],
                    )?;
                    report.card_ids.push(card.id);
                    report.created += 1;
                }
                Err(e) => report.skipped.push(format!("{name}: {e}")),
            }
        }
        if report.created == 0 {
            return Err(CoreError::Validation(format!(
                "no card could be created: {}",
                report.skipped.first().cloned().unwrap_or_default()
            )));
        }
        Database::audit(
            tx,
            "generator.create",
            &format!("batch:{batch_id}"),
            &json!({"recipe": recipe_name, "seed": seed, "cards": report.created}),
        )?;
        Ok(report)
    })
}

/// The generator's notes on a card, if it made it.
pub fn notes(db: &Database, card_id: &str) -> CoreResult<Option<GeneratedNotes>> {
    let raw: Option<Option<String>> = db
        .conn()
        .query_row(
            "SELECT generated FROM cards WHERE id = ?1",
            [card_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(raw.flatten().and_then(|s| serde_json::from_str(&s).ok()))
}

/// Every generated card's notes, by card id.
pub(crate) fn all_notes(conn: &Connection) -> CoreResult<HashMap<String, GeneratedNotes>> {
    let mut stmt = conn.prepare("SELECT id, generated FROM cards WHERE generated IS NOT NULL")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, s)| serde_json::from_str(&s).ok().map(|n| (id, n)))
        .collect())
}

/// Whether a card still waits for its hand-made ability: tagged, and none
/// of its ability fields has an ability yet.
pub(crate) fn still_needs_ability(
    card: &Card,
    ty: Option<&CardTypeData>,
    notes: &GeneratedNotes,
) -> bool {
    if !notes.needs_ability {
        return false;
    }
    // Generated simple abilities don't count: they were there before the tag.
    ability_count(card, ty) <= notes.abilities as usize
}

fn ability_count(card: &Card, ty: Option<&CardTypeData>) -> usize {
    let Some(ty) = ty else { return 0 };
    ty.fields
        .iter()
        .filter(|f| f.kind == FieldKind::Abilities)
        .filter_map(|f| card.values.get(&f.id).and_then(|v| v.as_array()))
        .map(|a| a.len())
        .sum()
}

/// Clear the "needs a custom ability" tag on cards.
pub fn clear_needs_ability(project: &Project, ids: &[String]) -> CoreResult<usize> {
    project.db().with_transaction(|tx| {
        let mut n = 0;
        for id in ids {
            let raw: Option<Option<String>> = tx
                .query_row("SELECT generated FROM cards WHERE id = ?1", [id], |r| {
                    r.get(0)
                })
                .optional()?;
            if let Some(mut notes) = raw
                .flatten()
                .and_then(|s| serde_json::from_str::<GeneratedNotes>(&s).ok())
            {
                if notes.needs_ability {
                    notes.needs_ability = false;
                    tx.execute(
                        "UPDATE cards SET generated = ?2 WHERE id = ?1",
                        params![id, serde_json::to_string(&notes).unwrap_or_default()],
                    )?;
                    n += 1;
                }
            }
        }
        Ok(n)
    })
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchInfo {
    pub batch_id: String,
    pub recipe: String,
    pub created_at: String,
    pub seed: u64,
    /// Cards of the batch not in the trash.
    pub cards: usize,
    /// Of those, cards edited since they were made.
    pub edited: usize,
}

/// Generated batches that still have cards outside the trash, newest first.
pub fn batches(db: &Database) -> CoreResult<Vec<BatchInfo>> {
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "SELECT generated, name, data FROM cards WHERE generated IS NOT NULL AND deleted_at IS NULL",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut map: BTreeMap<String, BatchInfo> = BTreeMap::new();
    for (g, name, data) in rows {
        let Ok(n) = serde_json::from_str::<GeneratedNotes>(&g) else {
            continue;
        };
        let b = map.entry(n.batch_id.clone()).or_insert_with(|| BatchInfo {
            batch_id: n.batch_id.clone(),
            recipe: n.recipe.clone(),
            created_at: n.created_at.clone(),
            seed: n.seed,
            cards: 0,
            edited: 0,
        });
        b.cards += 1;
        if n.fingerprint != fingerprint(&name, &data) {
            b.edited += 1;
        }
    }
    let mut out: Vec<BatchInfo> = map.into_values().collect();
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(out)
}

/// Undo a batch: move its cards to the trash (they can be restored).
/// Cards edited since they were made are kept unless `include_edited`.
pub fn undo_batch(project: &Project, batch_id: &str, include_edited: bool) -> CoreResult<usize> {
    let ids: Vec<String> = {
        let conn = project.db().conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, data, generated FROM cards WHERE generated IS NOT NULL AND deleted_at IS NULL",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .filter(|(_, name, data, g)| {
                serde_json::from_str::<GeneratedNotes>(g).is_ok_and(|n| {
                    n.batch_id == batch_id
                        && (include_edited || n.fingerprint == fingerprint(name, data))
                })
            })
            .map(|(id, ..)| id)
            .collect()
    };
    if ids.is_empty() {
        return Ok(0);
    }
    cards::trash(project, &ids)
}

// ------------------------------------------------------- default recipe

/// Starter name words per demo element (matched by element name) and per
/// card type name. Creators edit them in the recipe.
fn starter_first(element: &str) -> &'static [&'static str] {
    match element.to_lowercase().as_str() {
        "fire" => &[
            "Ember", "Cinder", "Blaze", "Ash", "Flame", "Scorch", "Pyre", "Kindled", "Molten",
            "Smolder", "Searing", "Forge",
        ],
        "water" => &[
            "Tide", "Brine", "Coral", "Mist", "Ripple", "Deep", "Frost", "Rain", "Pearl", "Surf",
            "Kelp", "Glacial",
        ],
        "earth" => &[
            "Stone", "Moss", "Granite", "Root", "Iron", "Clay", "Boulder", "Thorn", "Quartz",
            "Bramble", "Loam", "Basalt",
        ],
        "air" => &[
            "Gale", "Sky", "Zephyr", "Storm", "Cloud", "Feather", "Gust", "Wind", "Thunder",
            "Squall", "Soaring", "Breeze",
        ],
        "shadow" => &[
            "Grave", "Dusk", "Hollow", "Gloom", "Bone", "Veil", "Night", "Wraith", "Crypt",
            "Raven", "Ashen", "Umbral",
        ],
        "light" => &[
            "Dawn", "Radiant", "Sun", "Gilded", "Halo", "Bright", "Holy", "Glimmer", "Solar",
            "Lumen", "Blessed", "Shining",
        ],
        "arcane" => &[
            "Rune", "Astral", "Mystic", "Ley", "Prism", "Hex", "Sigil", "Aether", "Arcane",
            "Glyph", "Void", "Riddle",
        ],
        _ => &[],
    }
}

fn starter_epithets(element: &str) -> &'static [&'static str] {
    match element.to_lowercase().as_str() {
        "fire" => &[
            "of Cinders",
            "of the Pyre",
            "the Unquenched",
            "of the Burning Road",
            "the Kindler",
        ],
        "water" => &[
            "of the Deep",
            "of Tides",
            "the Drowned",
            "of the Still Lake",
            "the Tidecaller",
        ],
        "earth" => &[
            "of the Mountain",
            "of Roots",
            "the Unmoved",
            "of the Old Stone",
            "the Rooted",
        ],
        "air" => &[
            "of the High Winds",
            "of Storms",
            "the Untethered",
            "of the Open Sky",
            "the Swift",
        ],
        "shadow" => &[
            "of the Grave",
            "of Dusk",
            "the Forgotten",
            "of the Hollow Hour",
            "the Hungering",
        ],
        "light" => &[
            "of Dawn",
            "of the Bright Hall",
            "the Radiant",
            "of the First Sun",
            "the Faithful",
        ],
        "arcane" => &[
            "of Runes",
            "of the Ley",
            "the Unbound",
            "of the Sealed Book",
            "the Learned",
        ],
        _ => &[],
    }
}

fn starter_last(card_type: &str) -> &'static [&'static str] {
    match card_type.to_lowercase().as_str() {
        "unit" | "creature" | "monster" => &[
            "Hound", "Warden", "Imp", "Knight", "Drake", "Golem", "Stalker", "Sentinel", "Scout",
            "Brute", "Seer", "Wisp", "Hermit", "Raider", "Shaman", "Colossus", "Familiar",
            "Duelist", "Behemoth", "Acolyte", "Wyrm", "Ranger", "Tinkerer", "Champion",
        ],
        "spell" | "instant" | "sorcery" => &[
            "Bolt",
            "Surge",
            "Ward",
            "Blessing",
            "Rite",
            "Storm",
            "Pact",
            "Burst",
            "Call",
            "Touch",
            "Ritual",
            "Whisper",
            "Edict",
            "Gambit",
            "Revelation",
            "Ruin",
            "Lesson",
            "Omen",
        ],
        "artifact" | "equipment" | "item" => &[
            "Blade", "Amulet", "Lantern", "Idol", "Shield", "Crown", "Totem", "Relic", "Compass",
            "Gauntlet", "Chalice", "Banner",
        ],
        "land" => &[
            "Crag", "Grotto", "Hollow", "Peak", "Meadow", "Ruins", "Vale", "Shore",
        ],
        _ => &[],
    }
}

/// A recipe with every card type and element of the project, its number
/// fields as stats, its keywords and rarities, sensible ability targets and
/// starter name lists. The screen starts from it.
pub fn default_recipe(db: &Database) -> CoreResult<Recipe> {
    let state = State::load_setup(&db.conn())?;
    let mut r = Recipe {
        name: "New recipe".into(),
        ..Default::default()
    };
    r.card_types = state
        .card_types
        .iter()
        .map(|(i, _)| Weighted {
            id: i.id.clone(),
            weight: 1.0,
            bonus: 0.0,
        })
        .collect();
    r.elements = state
        .elements
        .iter()
        .map(|(i, _)| Weighted {
            id: i.id.clone(),
            weight: 1.0,
            bonus: 0.0,
        })
        .collect();
    let n = state.rarities.len();
    r.rarities = state
        .rarities
        .iter()
        .enumerate()
        .map(|(k, (i, _))| {
            // 60 / 30 / 10 for three rarities; halving shares otherwise.
            let weight = match (n, k) {
                (3, 0) => 60.0,
                (3, 1) => 30.0,
                (3, 2) => 10.0,
                _ => (100.0 / 2f64.powi(k as i32 + 1)).max(1.0),
            };
            Weighted {
                id: i.id.clone(),
                weight,
                bonus: 0.1 * k as f64,
            }
        })
        .collect();
    let mut seen = HashSet::new();
    for (_, t) in &state.card_types {
        for f in &t.fields {
            if f.kind == FieldKind::Number && seen.insert(f.id.clone()) {
                let min = f.min.map(|m| m.ceil() as i64).unwrap_or(0).max(0);
                let max = f
                    .max
                    .map(|m| m.floor() as i64)
                    .unwrap_or(10)
                    .min(10)
                    .max(min);
                r.stats.push(StatRule {
                    field: f.id.clone(),
                    min: if f.required {
                        min.max(if f.id.contains("health") { 1 } else { 0 })
                    } else {
                        min
                    },
                    max,
                    role: StatRole::Strength,
                    points: 1.0,
                    fixed: 0,
                });
            }
        }
    }
    r.keywords = state
        .keywords
        .iter()
        .map(|(i, k)| KeywordRule {
            keyword_id: i.id.clone(),
            weight: 1.0,
            points: 1.5,
            points_per_value: if k.parameters.is_empty() { 0.0 } else { 0.75 },
            value: Range::new(1, 2),
            card_type_ids: vec![],
            element_ids: vec![],
        })
        .collect();
    // Ability targets: the first play zone, the first type with a stat, and
    // stats and resources by their usual names.
    let lower = |s: &str| s.to_lowercase();
    let stat_named = |words: &[&str]| {
        r.stats
            .iter()
            .find(|s| words.iter().any(|w| lower(&s.field).contains(w)))
            .map(|s| s.field.clone())
    };
    let damage_field = stat_named(&["health", "defense", "hp", "life", "toughness"])
        .or_else(|| r.stats.last().map(|s| s.field.clone()));
    let buff_field = stat_named(&["attack", "power", "strength", "damage"])
        .or_else(|| r.stats.first().map(|s| s.field.clone()));
    let unit_type = state
        .card_types
        .iter()
        .find(|(_, t)| {
            damage_field
                .as_ref()
                .is_some_and(|d| t.fields.iter().any(|f| &f.id == d))
        })
        .map(|(i, _)| i.id.clone());
    let life = state
        .resources
        .iter()
        .find(|(i, _)| {
            ["health", "life", "hp"]
                .iter()
                .any(|w| lower(&i.name).contains(w))
        })
        .or_else(|| state.resources.first())
        .map(|(i, _)| i.id.clone());
    let gain = state
        .resources
        .iter()
        .find(|(i, _)| Some(&i.id) != life.as_ref())
        .map(|(i, _)| i.id.clone())
        .or_else(|| life.clone());
    r.ability_targets = AbilityTargets {
        play_zone_id: state
            .rules
            .zones
            .iter()
            .find(|z| z.role == ZoneRole::Play)
            .map(|z| z.id.clone()),
        card_type_id: unit_type,
        damage_field,
        buff_field,
        player_resource_id: life,
        gain_resource_id: gain,
    };
    let rule = |p: &str, lo: i64, hi: i64, target: &str| AbilityRule {
        pattern: p.into(),
        weight: 1.0,
        amount: Range::new(lo, hi),
        target: target.into(),
        ..Default::default()
    };
    r.abilities = vec![
        rule("damage", 1, 3, "card"),
        rule("damage", 1, 3, "player"),
        rule("heal", 2, 4, ""),
        rule("draw", 1, 2, ""),
        rule("buff", 1, 2, ""),
    ];
    r.abilities_per_card = Range::new(0, 1);
    r.keywords_per_card = Range::new(0, 1);
    for (i, _) in &state.elements {
        let words = starter_first(&i.name);
        if !words.is_empty() {
            r.names.first.push(WordList {
                key: i.id.clone(),
                words: words.iter().map(|w| w.to_string()).collect(),
            });
        }
    }
    r.names.first.push(WordList {
        key: String::new(),
        words: [
            "Wild",
            "Ancient",
            "Lost",
            "Silent",
            "Brave",
            "Grim",
            "Hidden",
            "Elder",
            "Restless",
            "Wandering",
            "Iron",
            "Hollow",
        ]
        .iter()
        .map(|w| w.to_string())
        .collect(),
    });
    for (i, _) in &state.elements {
        let words = starter_epithets(&i.name);
        if !words.is_empty() {
            r.names.epithets.push(WordList {
                key: i.id.clone(),
                words: words.iter().map(|w| w.to_string()).collect(),
            });
        }
    }
    r.names.epithets.push(WordList {
        key: String::new(),
        words: [
            "the Unbroken",
            "the Wanderer",
            "of the Old Ways",
            "of Many Roads",
            "the Patient",
            "of the Last Watch",
        ]
        .iter()
        .map(|w| w.to_string())
        .collect(),
    });
    for (i, _) in &state.card_types {
        let words = starter_last(&i.name);
        if !words.is_empty() {
            r.names.last.push(WordList {
                key: i.id.clone(),
                words: words.iter().map(|w| w.to_string()).collect(),
            });
        }
    }
    // Subtypes: the first tags field, empty until the creator adds values.
    if let Some(f) = state
        .card_types
        .iter()
        .flat_map(|(_, t)| t.fields.iter())
        .find(|f| f.kind == FieldKind::Tags)
    {
        r.tags.field = f.id.clone();
    }
    Ok(r)
}

// ------------------------------------------------------------- recipe store

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeItem {
    pub id: String,
    pub name: String,
    pub recipe: Recipe,
    pub created_at: String,
    pub updated_at: String,
}

pub fn list_recipes(db: &Database) -> CoreResult<Vec<RecipeItem>> {
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "SELECT id, name, data, created_at, updated_at FROM generator_recipes ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .map(|(id, name, data, c, u)| RecipeItem {
            id,
            name,
            recipe: serde_json::from_str(&data).unwrap_or_default(),
            created_at: c,
            updated_at: u,
        })
        .collect())
}

/// Save a recipe (new when `id` is None or unknown). Names are unique.
pub fn save_recipe(
    project: &Project,
    id: Option<String>,
    recipe: &Recipe,
) -> CoreResult<RecipeItem> {
    let name = super::validate::item_name(&recipe.name, "recipe")?;
    if recipe.count == 0 || recipe.count > MAX_COUNT {
        return Err(CoreError::Validation(format!(
            "a recipe makes from 1 to {MAX_COUNT} cards"
        )));
    }
    let mut recipe = recipe.clone();
    recipe.name = name.clone();
    let data = serde_json::to_string(&recipe).unwrap_or_default();
    if data.len() > 2_000_000 {
        return Err(CoreError::Validation(
            "this recipe is too large to save".into(),
        ));
    }
    project.db().with_transaction(|tx| {
        let now = now_iso();
        let existing = match &id {
            Some(id) => tx
                .query_row("SELECT created_at FROM generator_recipes WHERE id = ?1", [id], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?,
            None => None,
        };
        let clash: Option<String> = tx
            .query_row(
                "SELECT id FROM generator_recipes WHERE name = ?1 COLLATE NOCASE",
                [&name],
                |r| r.get(0),
            )
            .optional()?;
        if clash.is_some() && clash != id {
            return Err(CoreError::Validation(format!(
                "a recipe named \"{name}\" already exists"
            )));
        }
        let (rid, created) = match (id.clone(), existing) {
            (Some(rid), Some(created)) => {
                tx.execute(
                    "UPDATE generator_recipes SET name = ?2, data = ?3, updated_at = ?4 WHERE id = ?1",
                    params![rid, name, data, now],
                )?;
                (rid, created)
            }
            _ => {
                let count: i64 =
                    tx.query_row("SELECT count(*) FROM generator_recipes", [], |r| r.get(0))?;
                if count as usize >= MAX_RECIPES {
                    return Err(CoreError::Validation(format!(
                        "a project keeps at most {MAX_RECIPES} recipes"
                    )));
                }
                let rid = uuid::Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO generator_recipes(id, name, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
                    params![rid, name, data, now],
                )?;
                (rid, now.clone())
            }
        };
        Ok(RecipeItem {
            id: rid,
            name: name.clone(),
            recipe: recipe.clone(),
            created_at: created,
            updated_at: now,
        })
    })
}

pub fn delete_recipe(project: &Project, id: &str) -> CoreResult<()> {
    project.db().with_transaction(|tx| {
        tx.execute("DELETE FROM generator_recipes WHERE id = ?1", [id])?;
        Ok(())
    })
}

/// Every setup id a recipe names, with its kind.
fn recipe_refs(r: &Recipe) -> Vec<(SetupKind, String)> {
    let mut out = vec![];
    let mut add = |k: SetupKind, id: &str| {
        if !id.is_empty() {
            out.push((k, id.to_string()));
        }
    };
    for w in &r.card_types {
        add(SetupKind::CardType, &w.id);
    }
    for w in &r.elements {
        add(SetupKind::Element, &w.id);
    }
    for s in &r.hybrid_sets {
        for e in s {
            add(SetupKind::Element, e);
        }
    }
    for w in &r.rarities {
        add(SetupKind::Rarity, &w.id);
    }
    for k in &r.keywords {
        add(SetupKind::Keyword, &k.keyword_id);
        for t in &k.card_type_ids {
            add(SetupKind::CardType, t);
        }
        for e in &k.element_ids {
            add(SetupKind::Element, e);
        }
    }
    for l in &r.stat_leans {
        add(SetupKind::Element, &l.element_id);
    }
    for a in &r.abilities {
        for t in &a.card_type_ids {
            add(SetupKind::CardType, t);
        }
    }
    let t = &r.ability_targets;
    if let Some(x) = &t.card_type_id {
        add(SetupKind::CardType, x);
    }
    for x in [
        &t.player_resource_id,
        &t.gain_resource_id,
        &r.cost.resource_id,
    ]
    .into_iter()
    .flatten()
    {
        add(SetupKind::Resource, x);
    }
    for v in &r.tags.values {
        for e in &v.element_ids {
            add(SetupKind::Element, e);
        }
    }
    if let Some(s) = &r.set_id {
        add(SetupKind::CardSet, s);
    }
    for l in &r.names.first {
        add(SetupKind::Element, &l.key);
    }
    for l in &r.names.last {
        add(SetupKind::CardType, &l.key);
    }
    out
}

/// A recipe as a file of its own (`cardforge.recipe`), with a name table so
/// another project can match its items by name.
pub fn export_recipe(db: &Database, recipe: &Recipe) -> CoreResult<String> {
    let state = State::load_setup(&db.conn())?;
    let mut names = BTreeMap::new();
    for (k, id) in recipe_refs(recipe) {
        if let Some(n) = state.name_of(k, &id) {
            names.insert(id, json!({"kind": super::refs::kind_code(k), "name": n}));
        }
    }
    Ok(serde_json::to_string_pretty(&json!({
        "format": RECIPE_FORMAT,
        "formatVersion": RECIPE_FORMAT_VERSION,
        "exportedWith": env!("CARGO_PKG_VERSION"),
        "names": names,
        "recipe": recipe,
    }))
    .unwrap_or_default())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeImport {
    pub recipe: Recipe,
    /// Items the file names that this project does not have (left out).
    pub missing: Vec<String>,
}

/// Read a recipe file. Ids are kept when this project has them, else
/// matched by kind and name; items with no match are left out and listed.
/// Nothing is saved: the screen opens the recipe for the creator to save.
pub fn import_recipe(db: &Database, text: &str) -> CoreResult<RecipeImport> {
    if text.len() > 5_000_000 {
        return Err(CoreError::Validation(
            "this recipe file is too large".into(),
        ));
    }
    let v: Value = serde_json::from_str(text)
        .map_err(|e| CoreError::Validation(format!("this is not a recipe file: {e}")))?;
    if v.get("format").and_then(|f| f.as_str()) != Some(RECIPE_FORMAT) {
        return Err(CoreError::Validation(
            "this is not a CardForge recipe file".into(),
        ));
    }
    let version = v.get("formatVersion").and_then(|f| f.as_u64()).unwrap_or(0);
    if version > RECIPE_FORMAT_VERSION as u64 {
        return Err(CoreError::Validation(
            "this recipe was made by a newer version of CardForge".into(),
        ));
    }
    let mut recipe: Recipe =
        serde_json::from_value(v.get("recipe").cloned().unwrap_or_default())
            .map_err(|e| CoreError::Validation(format!("the recipe could not be read: {e}")))?;
    let state = State::load_setup(&db.conn())?;
    let names = v
        .get("names")
        .and_then(|n| n.as_object())
        .cloned()
        .unwrap_or_default();
    let mut map: HashMap<String, Option<String>> = HashMap::new();
    let mut missing = vec![];
    for (kind, id) in recipe_refs(&recipe) {
        if map.contains_key(&id) {
            continue;
        }
        if state.exists(kind, &id) {
            map.insert(id.clone(), Some(id));
            continue;
        }
        let name = names
            .get(&id)
            .and_then(|n| n.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("");
        let found = items_of(&state, kind)
            .into_iter()
            .find(|(_, n)| !name.is_empty() && n.eq_ignore_ascii_case(name))
            .map(|(i, _)| i);
        if found.is_none() {
            missing.push(format!(
                "{} \"{}\"",
                kind.label(),
                if name.is_empty() { id.as_str() } else { name }
            ));
        }
        map.insert(id, found);
    }
    remap(&mut recipe, &map);
    missing.sort();
    missing.dedup();
    Ok(RecipeImport { recipe, missing })
}

fn items_of(s: &State, kind: SetupKind) -> Vec<(String, String)> {
    fn pairs<T>(v: &[(SetupItem, T)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(i, _)| (i.id.clone(), i.name.clone()))
            .collect()
    }
    match kind {
        SetupKind::CardType => pairs(&s.card_types),
        SetupKind::Element => pairs(&s.elements),
        SetupKind::Resource => pairs(&s.resources),
        SetupKind::Keyword => pairs(&s.keywords),
        SetupKind::Rarity => pairs(&s.rarities),
        SetupKind::CardSet => pairs(&s.card_sets),
        _ => vec![],
    }
}

fn remap(r: &mut Recipe, map: &HashMap<String, Option<String>>) {
    let m = |id: &str| -> Option<String> {
        if id.is_empty() {
            return Some(String::new());
        }
        map.get(id).cloned().unwrap_or(Some(id.to_string()))
    };
    let list = |v: &mut Vec<String>| {
        *v = v.iter().filter_map(|x| m(x)).collect();
    };
    r.card_types
        .retain_mut(|w| m(&w.id).map(|n| w.id = n).is_some());
    r.elements
        .retain_mut(|w| m(&w.id).map(|n| w.id = n).is_some());
    r.rarities
        .retain_mut(|w| m(&w.id).map(|n| w.id = n).is_some());
    for s in r.hybrid_sets.iter_mut() {
        list(s);
    }
    r.hybrid_sets.retain(|s| s.len() >= 2);
    r.keywords
        .retain_mut(|k| m(&k.keyword_id).map(|n| k.keyword_id = n).is_some());
    for k in r.keywords.iter_mut() {
        list(&mut k.card_type_ids);
        list(&mut k.element_ids);
    }
    r.stat_leans
        .retain_mut(|l| m(&l.element_id).map(|n| l.element_id = n).is_some());
    for a in r.abilities.iter_mut() {
        list(&mut a.card_type_ids);
    }
    let opt = |o: &mut Option<String>| {
        *o = o.as_ref().and_then(|x| m(x));
    };
    opt(&mut r.ability_targets.card_type_id);
    opt(&mut r.ability_targets.player_resource_id);
    opt(&mut r.ability_targets.gain_resource_id);
    opt(&mut r.cost.resource_id);
    opt(&mut r.set_id);
    for v in r.tags.values.iter_mut() {
        list(&mut v.element_ids);
    }
    r.names
        .first
        .retain_mut(|l| m(&l.key).map(|n| l.key = n).is_some());
    r.names
        .last
        .retain_mut(|l| m(&l.key).map(|n| l.key = n).is_some());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_is_exact() {
        assert_eq!(split(40, &[60.0, 30.0, 10.0]), vec![24, 12, 4]);
        assert_eq!(split(10, &[1.0, 1.0, 1.0]).iter().sum::<usize>(), 10);
        assert_eq!(split(7, &[0.0, 1.0]), vec![0, 7]);
        assert_eq!(split(3, &[0.0, 0.0]), vec![3, 0]);
        let s = split(5, &[1.0, 1.0, 1.0]);
        assert_eq!(s.iter().sum::<usize>(), 5);
        assert!(s.iter().all(|&n| n == 1 || n == 2));
    }

    #[test]
    fn roman_suffixes() {
        assert_eq!(roman(2), "II");
        assert_eq!(roman(12), "12");
    }
}
