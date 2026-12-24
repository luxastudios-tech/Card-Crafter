//! Computer opponents a game creator designs (the AI Opponents section).
//!
//! An opponent is a setup item: a base skill (Easy or Normal) plus what it
//! is trying to do and how it plays. Nothing here is specific to one game:
//! goals name the game's own resources, zones, card types and elements.
//! The engine's AI (`engine::ai`) reads this document; handicaps are the only
//! part the engine itself applies, through the match's seats.
//!
//! Every setting is optional. A setting left out comes from the base skill,
//! so a creator who only wants "Super Healer" sets a staged goal and the
//! winning intent and leaves the rest alone.

use super::model::{Condition, SetupKind};
use crate::error::{CoreError, CoreResult};
use crate::project::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The two built-in skill levels every opponent starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Hash)]
#[serde(rename_all = "camelCase")]
pub enum BaseSkill {
    /// Looks one move ahead and slips often.
    Easy,
    /// Plans its turn like a careful person.
    #[default]
    Normal,
}

/// What the opponent does about the game's win conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum WinIntent {
    /// The win and loss conditions are its main goals.
    #[default]
    PlayToWin,
    /// Its own goals come first, but it never passes up a move that wins.
    GoalsFirst,
    /// It plays only for its own goals (it still avoids losing unless
    /// `avoid_losing` is off).
    IgnoreWin,
    /// It never makes a move that wins and steers away from winning.
    AvoidWin,
}

/// Who a goal is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum GoalTarget {
    /// The opponent itself.
    #[default]
    Me,
    /// Every other player (averaged).
    Opponents,
    /// The other player closest to winning.
    Leader,
}

/// Which cards a goal or preference means. Empty lists mean "any"; a card
/// must match every list that is not empty.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CardFilter {
    /// Specific cards, by id. When not empty, a card matches if it is one of
    /// these OR it matches the other lists (when any of them is set).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_type_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub element_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keyword_ids: Vec<String>,
}

impl CardFilter {
    pub fn is_empty(&self) -> bool {
        self.card_ids.is_empty()
            && self.card_type_ids.is_empty()
            && self.element_ids.is_empty()
            && self.keyword_ids.is_empty()
    }

    /// Whether the traits part of the filter (types, elements, keywords) is set.
    pub fn has_traits(&self) -> bool {
        !(self.card_type_ids.is_empty()
            && self.element_ids.is_empty()
            && self.keyword_ids.is_empty())
    }
}

/// What a creator goal asks for.
// The condition goal holds a whole condition; opponents have few goals.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "type"
)]
pub enum GoalKind {
    /// Bring a resource up to `value` (or down to it, if it starts above).
    Reach { resource_id: String, value: i64 },
    /// Keep a resource at or above `value`.
    KeepAbove { resource_id: String, value: i64 },
    /// Keep a resource at or below `value`.
    KeepBelow { resource_id: String, value: i64 },
    /// Have more of a resource than the other players, by `margin`.
    Lead {
        resource_id: String,
        #[serde(default)]
        margin: i64,
    },
    /// Have at least `count` matching cards in a zone.
    Control {
        zone_id: String,
        count: u32,
        #[serde(default, skip_serializing_if = "CardFilter::is_empty")]
        cards: CardFilter,
    },
    /// Have at most `count` cards in a zone ("keep the opponent's hand
    /// under 3": target Opponents, at most 2).
    ZoneAtMost { zone_id: String, count: u32 },
    /// A condition from the same builder rules and effects use, measured
    /// for the goal's target player.
    Condition { condition: Condition },
}

/// One goal the creator added. (Flattened, so unknown fields cannot be
/// refused here; the goal's own fields are checked by type.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomGoal {
    #[serde(flatten)]
    pub kind: GoalKind,
    #[serde(default)]
    pub target: GoalTarget,
    /// How much it matters: 1 is a normal goal, 2 a high one, 0.5 a low one.
    #[serde(default = "one")]
    pub weight: f64,
    /// First round the goal applies in (1 = from the start).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_round: Option<u32>,
    /// Last round the goal applies in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_round: Option<u32>,
}

fn one() -> f64 {
    1.0
}

fn yes() -> bool {
    true
}

/// A change to one of the goals the AI reads from the game's rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuleGoalTweak {
    /// The goal's key, as the AI names it (such as `keepAbove:health` or
    /// `reach:points`; see `engine::ai::AiProfile::goal_keys`).
    pub key: String,
    #[serde(default = "one")]
    pub weight: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

/// A checkpoint of a staged goal: be at `value` by `round`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Checkpoint {
    pub round: u32,
    pub value: i64,
    #[serde(default = "one")]
    pub weight: f64,
}

/// What happens when a checkpoint's round passes without its target met.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum IfMissed {
    /// Aim at the next checkpoint.
    #[default]
    MoveOn,
    /// Carry the missed target forward until it is met.
    KeepTrying,
    /// Stop caring about this staged goal.
    GiveUp,
    /// Drop its own goals and play to win.
    SwitchToWinning,
}

/// What happens after the last checkpoint (its round passed or its target met).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AfterLast {
    /// Keep the final target.
    #[default]
    Hold,
    /// Stop caring about this staged goal.
    Stop,
    /// Drop its own goals and play to win.
    SwitchToWinning,
}

/// How checkpoints count time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum RoundCount {
    /// Rounds of the game (every player has had a turn).
    #[default]
    Rounds,
    /// The opponent's own turns.
    OwnTurns,
}

/// A goal whose target changes over the match: "30 Health by round 5, 100
/// Health by round 20".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StagedGoal {
    pub resource_id: String,
    #[serde(default)]
    pub target: GoalTarget,
    pub checkpoints: Vec<Checkpoint>,
    #[serde(default)]
    pub if_missed: IfMissed,
    #[serde(default)]
    pub after_last: AfterLast,
    #[serde(default)]
    pub count: RoundCount,
}

/// Slips a person makes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Mistakes {
    /// Off: it always plays the move it rates best.
    pub on: bool,
    /// How often it slips, 0 (rarely) to 1 (often).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    /// How big a slip can be, 0 (a slightly worse order) to 1 (a real blunder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Slip half as often while it is behind.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fewer_when_losing: bool,
    /// Never slip past a winning move or into a loss.
    #[serde(default = "yes")]
    pub never_blunder_the_game: bool,
}

/// Play style sliders. Each one left out keeps the base skill's value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PlayStyle {
    /// 0 (hold back and build) to 2 (attack and race); 1 is even.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aggression: Option<f64>,
    /// 0 to 1: how much it plays around sweepers it cannot see.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caution: Option<f64>,
    /// 0 to 2: how much it values keeping cards in hand (1 = base).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_hoarding: Option<f64>,
    /// 0 to 2: how much its standing on the game's goals matters (1 = base).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub life_value: Option<f64>,
    /// 0 to 2: how much it values strength on the board (1 = base).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board_value: Option<f64>,
    /// 0 to 1: how much it counts attackers already pointed at a player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure: Option<f64>,
    /// -1 (avoids gambles) to 1 (loves gambles); 0 judges luck on the average.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk: Option<f64>,
    /// With three or more players: 0 spreads its attention evenly, 1 always
    /// goes after the leader.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus: Option<f64>,
}

/// How much it thinks about the opponent's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReplyThinking {
    Off,
    Simple,
    Full,
}

/// Thinking limits. Each one left out keeps the base skill's value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Thinking {
    /// Moves of its own turn it plans in a row (1 to 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look_ahead: Option<u32>,
    /// Options it keeps at each step (1 to 8).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moves_compared: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<ReplyThinking>,
    /// Most seconds per move (1 to 30).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_limit_secs: Option<u32>,
}

/// When it takes a mulligan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MulliganStyle {
    Never,
    WhenBad,
    Picky,
}

/// Extra resources and cards for the computer. They change the game rather
/// than how it plays, so they are shown to the player and applied by the
/// engine (logged, and kept in match records).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Handicap {
    /// Added to each resource when the match begins (resource id -> amount;
    /// negative amounts are allowed).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub start: BTreeMap<String, i64>,
    /// Added at the start of each of its turns (resource id -> amount).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub per_turn: BTreeMap<String, i64>,
    /// Added to each element pool when the match begins (element id -> amount).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub start_pools: BTreeMap<String, i64>,
    /// Added to each element pool at the start of each of its turns.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub per_turn_pools: BTreeMap<String, i64>,
    /// Extra cards drawn when the match begins.
    #[serde(skip_serializing_if = "is_zero")]
    pub start_cards: u32,
    /// Extra cards drawn at the start of each of its turns.
    #[serde(skip_serializing_if = "is_zero")]
    pub cards_per_turn: u32,
    /// The per-turn extras begin in this round (1 or none = from the start).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_round: Option<u32>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Handicap {
    pub fn is_empty(&self) -> bool {
        self == &Handicap::default()
    }
}

/// Which deck the opponent plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "type",
    deny_unknown_fields
)]
pub enum DeckChoice {
    /// The player picks the deck when setting up the match
    /// (`AiOpponentData::suggested_deck_id` is picked first).
    #[default]
    PlayerChooses,
    /// Always this saved deck; players cannot change it.
    Always { deck_id: String },
}

/// Cards it likes and dislikes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CardPreferences {
    /// Played more eagerly and kept on the board.
    #[serde(skip_serializing_if = "CardFilter::is_empty")]
    pub favorite: CardFilter,
    /// Played only when nothing else is reasonable.
    #[serde(skip_serializing_if = "CardFilter::is_empty")]
    pub avoid: CardFilter,
    /// Never play avoided cards at all.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub never_play_avoided: bool,
}

/// What it keeps in its opening hand (with mulligans on).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct OpeningHand {
    /// Always keep a hand holding any of these cards.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keep_cards: Vec<String>,
    /// How many cards that cost nothing to play (such as lands) a good
    /// hand holds, at least and at most.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_min: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_max: Option<u32>,
}

impl OpeningHand {
    pub fn is_empty(&self) -> bool {
        self == &OpeningHand::default()
    }
}

/// When it plays cards that answer the opponent (games with responses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResponseUse {
    Never,
    /// Only when the answer is clearly better than letting it happen.
    WhenGood,
    /// Whenever answering is better at all.
    Worthwhile,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Responses {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uses: Option<ResponseUse>,
    /// 0 to 1: how much it saves response cards for the opponent's turn
    /// instead of playing them on its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_back: Option<f64>,
}

impl Responses {
    pub fn is_empty(&self) -> bool {
        self == &Responses::default()
    }
}

/// How long it pauses between moves (looks only; never how it plays).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Pace {
    Fast,
    Normal,
    Slow,
    /// `Pacing::pause_ms` between moves.
    Custom,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Pacing {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pace: Option<Pace>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause_ms: Option<u32>,
}

impl Pacing {
    pub fn is_empty(&self) -> bool {
        self == &Pacing::default()
    }
}

/// Whose card or stat a talk rule listens to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TalkWho {
    /// Its own.
    Me,
    /// An opponent's.
    Opponent,
    #[default]
    Anyone,
}

/// When a talk rule speaks. Only what its seat can see counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "type",
    deny_unknown_fields
)]
pub enum TalkTrigger {
    MatchStarts,
    /// Its own turn starts.
    TurnStarts,
    Wins,
    Loses,
    CardPlayed {
        #[serde(default)]
        whose: TalkWho,
        #[serde(default, skip_serializing_if = "CardFilter::is_empty")]
        cards: CardFilter,
    },
    /// A card goes from a Play zone to a Discard zone.
    CardDestroyed {
        #[serde(default)]
        whose: TalkWho,
        #[serde(default, skip_serializing_if = "CardFilter::is_empty")]
        cards: CardFilter,
    },
    CardMoved {
        zone_id: String,
        #[serde(default)]
        whose: TalkWho,
        #[serde(default, skip_serializing_if = "CardFilter::is_empty")]
        cards: CardFilter,
    },
    /// A player's resource goes to `value` or past it (down with `below`).
    StatCrosses {
        resource_id: String,
        #[serde(default)]
        whose: TalkWho,
        value: i64,
        #[serde(default)]
        below: bool,
    },
}

/// One talk rule: when it happens, maybe say one of the lines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TalkRule {
    pub when: TalkTrigger,
    pub lines: Vec<String>,
    /// 0 to 1: the chance it speaks when the rule fires.
    #[serde(default = "one")]
    pub chance: f64,
    /// Turns before this rule can speak again (0 = any time).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cooldown_turns: u32,
}

pub const MAX_TALK_RULES: usize = 30;
pub const MAX_TALK_LINES: usize = 10;
pub const MAX_LINE_CHARS: usize = 200;

/// The stored document of an opponent (`SetupKind::AiOpponent`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct AiOpponentData {
    pub description: String,
    /// Portrait from the project's assets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_asset_id: Option<String>,
    /// Only for testing: not offered to players.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Offered under "Against the computer" on the ready-drawn Play screen.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub freeplay: bool,
    pub base: BaseSkill,
    pub win: WinIntent,
    /// Off: it does not defend (for scripted tutorials).
    pub avoid_losing: bool,
    /// How much the game's win conditions count against its own goals
    /// (0 to 2; 1 = as set by `win`).
    pub win_weight: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rule_goals: Vec<RuleGoalTweak>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<CustomGoal>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub staged: Vec<StagedGoal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mistakes: Option<Mistakes>,
    pub style: PlayStyle,
    pub thinking: Thinking,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mulligan: Option<MulliganStyle>,
    #[serde(skip_serializing_if = "Handicap::is_empty")]
    pub handicap: Handicap,
    pub deck: DeckChoice,
    /// The deck picked first when the player chooses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_deck_id: Option<String>,
    pub cards: CardPreferences,
    #[serde(skip_serializing_if = "OpeningHand::is_empty")]
    pub opening: OpeningHand,
    #[serde(skip_serializing_if = "Responses::is_empty")]
    pub responses: Responses,
    #[serde(skip_serializing_if = "Pacing::is_empty")]
    pub pacing: Pacing,
    /// Lines it says at the table (off when empty).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub talk: Vec<TalkRule>,
    /// It is a boss the players fight together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boss: Option<super::boss::BossData>,
}

impl Default for AiOpponentData {
    fn default() -> Self {
        AiOpponentData {
            description: String::new(),
            icon_asset_id: None,
            hidden: false,
            freeplay: false,
            base: BaseSkill::Normal,
            win: WinIntent::PlayToWin,
            avoid_losing: true,
            win_weight: 1.0,
            rule_goals: vec![],
            goals: vec![],
            staged: vec![],
            mistakes: None,
            style: PlayStyle::default(),
            thinking: Thinking::default(),
            mulligan: None,
            handicap: Handicap::default(),
            deck: DeckChoice::PlayerChooses,
            suggested_deck_id: None,
            cards: CardPreferences::default(),
            opening: OpeningHand::default(),
            responses: Responses::default(),
            pacing: Pacing::default(),
            talk: vec![],
            boss: None,
        }
    }
}

/// An opponent as a match uses it: copied into the match's seat when the
/// match starts, so a record replays the same even after the opponent is
/// edited.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpponentSnapshot {
    pub id: String,
    pub name: String,
    pub data: AiOpponentData,
}

/// Most goals of each list, and checkpoints of a staged goal.
pub const MAX_GOALS: usize = 20;
pub const MAX_CHECKPOINTS: usize = 20;

/// Check an opponent's document (shape and ranges; references to the
/// game's resources, zones and cards are checked with the other setup
/// references).
pub fn validate(d: &AiOpponentData) -> Result<(), String> {
    fn range(v: Option<f64>, lo: f64, hi: f64, what: &str) -> Result<(), String> {
        match v {
            Some(x) if !(x.is_finite() && x >= lo && x <= hi) => {
                Err(format!("{what} must be between {lo} and {hi}"))
            }
            _ => Ok(()),
        }
    }
    if d.description.chars().count() > 2000 {
        return Err("the description is too long".into());
    }
    range(Some(d.win_weight), 0.0, 2.0, "the win condition weight")?;
    if d.goals.len() > MAX_GOALS || d.staged.len() > MAX_GOALS || d.rule_goals.len() > MAX_GOALS {
        return Err(format!(
            "an opponent can have at most {MAX_GOALS} goals of each kind"
        ));
    }
    for g in &d.goals {
        range(Some(g.weight), 0.0, 5.0, "a goal's weight")?;
        if let (Some(a), Some(b)) = (g.from_round, g.to_round) {
            if b < a {
                return Err("a goal ends before it starts".into());
            }
        }
    }
    for t in &d.rule_goals {
        range(Some(t.weight), 0.0, 5.0, "a goal's weight")?;
    }
    for s in &d.staged {
        if s.checkpoints.is_empty() {
            return Err("a staged goal needs at least one checkpoint".into());
        }
        if s.checkpoints.len() > MAX_CHECKPOINTS {
            return Err(format!(
                "a staged goal can have at most {MAX_CHECKPOINTS} checkpoints"
            ));
        }
        let mut last = 0;
        for c in &s.checkpoints {
            if c.round == 0 || c.round <= last {
                return Err("a staged goal's checkpoints must be in order of round, starting at round 1 or later".into());
            }
            last = c.round;
            range(Some(c.weight), 0.0, 5.0, "a checkpoint's weight")?;
        }
    }
    if let Some(m) = &d.mistakes {
        range(m.rate, 0.0, 1.0, "the mistake rate")?;
        range(m.size, 0.0, 1.0, "the mistake size")?;
    }
    let phases = d.boss.iter().flat_map(|b| &b.phases).map(|p| &p.style);
    for st in std::iter::once(&d.style).chain(phases) {
        range(st.aggression, 0.0, 2.0, "aggression")?;
        range(st.caution, 0.0, 1.0, "caution")?;
        range(st.card_hoarding, 0.0, 2.0, "card hoarding")?;
        range(st.life_value, 0.0, 2.0, "life value")?;
        range(st.board_value, 0.0, 2.0, "board value")?;
        range(st.pressure, 0.0, 1.0, "pressure")?;
        range(st.risk, -1.0, 1.0, "risk appetite")?;
        range(st.focus, 0.0, 1.0, "focus")?;
    }
    if let Some(b) = &d.boss {
        super::boss::validate(b)?;
    }
    let th = &d.thinking;
    range(th.look_ahead.map(f64::from), 1.0, 5.0, "look-ahead")?;
    range(th.moves_compared.map(f64::from), 1.0, 8.0, "moves compared")?;
    range(
        th.time_limit_secs.map(f64::from),
        1.0,
        30.0,
        "the thinking time limit",
    )?;
    let h = &d.handicap;
    if h.start_cards > 20 || h.cards_per_turn > 5 {
        return Err(
            "a handicap can give at most 20 extra starting cards and 5 extra cards a turn".into(),
        );
    }
    for v in h
        .start
        .values()
        .chain(h.per_turn.values())
        .chain(h.start_pools.values())
        .chain(h.per_turn_pools.values())
    {
        if v.abs() > 1_000_000 {
            return Err("a handicap amount is too large".into());
        }
    }
    if let (Some(a), Some(b)) = (d.opening.free_min, d.opening.free_max) {
        if b < a {
            return Err("the opening hand's most free cards is below its least".into());
        }
    }
    range(
        d.responses.hold_back,
        0.0,
        1.0,
        "holding cards back for responses",
    )?;
    range(
        d.pacing.pause_ms.map(f64::from),
        100.0,
        10_000.0,
        "the pause between moves (ms)",
    )?;
    if d.pacing.pace == Some(Pace::Custom) && d.pacing.pause_ms.is_none() {
        return Err("a custom pace needs a pause between moves".into());
    }
    if d.talk.len() > MAX_TALK_RULES {
        return Err(format!(
            "an opponent can have at most {MAX_TALK_RULES} talk rules"
        ));
    }
    for t in &d.talk {
        if t.lines.is_empty() || t.lines.iter().all(|l| l.trim().is_empty()) {
            return Err("each talk rule needs at least one line".into());
        }
        if t.lines.len() > MAX_TALK_LINES {
            return Err(format!(
                "a talk rule can have at most {MAX_TALK_LINES} lines"
            ));
        }
        if t.lines.iter().any(|l| l.chars().count() > MAX_LINE_CHARS) {
            return Err(format!(
                "a talk line can be at most {MAX_LINE_CHARS} characters"
            ));
        }
        range(Some(t.chance), 0.0, 1.0, "a talk rule's chance")?;
        if t.cooldown_turns > 100 {
            return Err("a talk rule's cooldown can be at most 100 turns".into());
        }
    }
    Ok(())
}

impl AiOpponentData {
    /// The deck this opponent always plays, if it brings one.
    pub fn own_deck(&self) -> Option<&str> {
        match &self.deck {
            DeckChoice::Always { deck_id } if !deck_id.is_empty() => Some(deck_id),
            _ => None,
        }
    }
}

/// For each seat of a match, whether its opponent brings a deck of its own.
pub fn with_own_decks(project: &Project, seats: &[Option<String>]) -> CoreResult<Vec<bool>> {
    let conn = project.db().conn();
    let brings = |id: &String| -> CoreResult<bool> {
        let Some(item) = super::get_item(&conn, SetupKind::AiOpponent, id)? else {
            return Ok(false);
        };
        let data: AiOpponentData = serde_json::from_value(item.data)
            .map_err(|e| CoreError::Validation(format!("{}: {e}", item.name)))?;
        Ok(data.own_deck().is_some())
    };
    (seats.iter())
        .map(|s| s.as_ref().map_or(Ok(false), brings))
        .collect()
}
