//! Match state, commands, events and errors. Everything here is plain,
//! serializable data so a match can be saved, replayed and later sent over
//! a network.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub type InstanceId = u32;

/// One card in a match. Two copies of a card are two instances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardInstance {
    pub id: InstanceId,
    pub card_id: String,
    pub owner: usize,
    pub controller: usize,
    /// Index into [`MatchState::zones`].
    pub zone: usize,
    /// Values that replace the card's printed values (field key -> value).
    #[serde(default)]
    pub overrides: BTreeMap<String, Value>,
}

/// A zone in play: one per player, or one shared by all.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneState {
    pub zone_id: String,
    /// `None` for a shared zone.
    pub owner: Option<usize>,
    /// Index 0 is the top of the zone.
    pub cards: Vec<InstanceId>,
}

/// A zone named by its key and owner, as used in commands and events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneRef {
    pub zone: String,
    pub owner: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Outcome {
    Won { reason: String },
    Lost { reason: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub index: usize,
    /// Resource id -> amount.
    pub resources: BTreeMap<String, i64>,
    /// Element id -> amount in this player's element pool.
    pub pools: BTreeMap<String, i64>,
    pub outcome: Option<Outcome>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Status {
    Playing,
    Finished { winners: Vec<usize>, reason: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub seq: u32,
    pub turn: u32,
    pub event: Event,
}

/// The whole state of a match. Contains hidden information and the random
/// generator's state, so it is never sent to players as is: use a view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchState {
    pub players: Vec<PlayerState>,
    pub zones: Vec<ZoneState>,
    pub instances: BTreeMap<InstanceId, CardInstance>,
    pub next_instance: InstanceId,
    /// Counts every player's turns; the first turn of the match is 1.
    pub turn: u32,
    pub active_player: usize,
    pub first_player: usize,
    /// Index into the rules' phases.
    pub phase: usize,
    pub status: Status,
    pub developer_mode: bool,
    pub rng: u64,
    pub log: Vec<LogEntry>,
}

/// Where a moved card goes in an ordered zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Position {
    #[default]
    Top,
    Bottom,
    Random,
}

/// A player's intent. Commands marked "developer" only work in developer
/// (hotseat testing) matches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Command {
    /// Move to the next phase (or the next turn after the last phase).
    NextPhase,
    /// Go through the remaining phases and pass the turn.
    EndTurn,
    /// Play a card from the acting player's hand. `zone` defaults to the
    /// first zone the card may be played to.
    #[serde(rename_all = "camelCase")]
    PlayCard { instance: InstanceId, zone: Option<String> },
    /// Discard from hand while it is over the maximum hand size.
    #[serde(rename_all = "camelCase")]
    Discard { instance: InstanceId },
    Concede,
    /// Developer: a player draws cards.
    #[serde(rename_all = "camelCase")]
    Draw { player: usize, count: u32 },
    /// Developer: move a card to any zone.
    #[serde(rename_all = "camelCase")]
    MoveCard { instance: InstanceId, zone: String, owner: Option<usize>, #[serde(default)] position: Position },
    /// Developer: shuffle a zone.
    #[serde(rename_all = "camelCase")]
    Shuffle { zone: String, owner: Option<usize> },
    /// Developer: add to (or, when negative, take from) a player's resource.
    #[serde(rename_all = "camelCase")]
    AdjustResource { player: usize, resource: String, amount: i64 },
    /// Developer: add to (or take from) a player's element pool.
    #[serde(rename_all = "camelCase")]
    AdjustPool { player: usize, element: String, amount: i64 },
    /// Developer: change a card's value in play (`null` restores the printed value).
    #[serde(rename_all = "camelCase")]
    SetValue { instance: InstanceId, field: String, value: Value },
}

impl Command {
    pub fn is_developer(&self) -> bool {
        matches!(
            self,
            Command::Draw { .. }
                | Command::MoveCard { .. }
                | Command::Shuffle { .. }
                | Command::AdjustResource { .. }
                | Command::AdjustPool { .. }
                | Command::SetValue { .. }
        )
    }
}

/// Something that happened. Card fields are `None` in a player's view when
/// that player may not see the card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    #[serde(rename_all = "camelCase")]
    MatchStarted { first_player: usize },
    #[serde(rename_all = "camelCase")]
    TurnStarted { player: usize, turn: u32 },
    #[serde(rename_all = "camelCase")]
    PhaseStarted { player: usize, phase: String },
    #[serde(rename_all = "camelCase")]
    CardMoved { instance: Option<InstanceId>, card_id: Option<String>, from: ZoneRef, to: ZoneRef, cause: MoveCause },
    #[serde(rename_all = "camelCase")]
    CardPlayed { instance: Option<InstanceId>, card_id: Option<String>, player: usize, to: ZoneRef },
    #[serde(rename_all = "camelCase")]
    ResourceChanged { player: usize, resource: String, from: i64, to: i64 },
    #[serde(rename_all = "camelCase")]
    PoolChanged { player: usize, element: String, from: i64, to: i64 },
    #[serde(rename_all = "camelCase")]
    ValueChanged { instance: Option<InstanceId>, card_id: Option<String>, field: String, from: Value, to: Value },
    #[serde(rename_all = "camelCase")]
    Shuffled { zone: ZoneRef },
    #[serde(rename_all = "camelCase")]
    DrawFailed { player: usize },
    /// Something the engine could not do yet or chose to skip, in words.
    #[serde(rename_all = "camelCase")]
    Note { text: String },
    #[serde(rename_all = "camelCase")]
    PlayerLost { player: usize, reason: String },
    #[serde(rename_all = "camelCase")]
    PlayerWon { player: usize, reason: String },
    #[serde(rename_all = "camelCase")]
    MatchEnded { winners: Vec<usize>, reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MoveCause {
    Setup,
    Draw,
    Play,
    Discard,
    StateCheck,
    Developer,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error, Serialize)]
#[serde(tag = "type", content = "message", rename_all = "camelCase")]
pub enum EngineError {
    #[error("cannot start the match: {0}")]
    Setup(String),
    #[error("the match is over")]
    MatchOver,
    #[error("it is not your turn")]
    NotYourTurn,
    #[error("only available in developer test matches")]
    DeveloperOnly,
    #[error("{0}")]
    Invalid(String),
    /// A card cannot be played; each entry is one unmet condition.
    #[error("cannot play this card: {}", .0.join("; "))]
    PlayRefused(Vec<String>),
    #[error("replay diverged at command {index}: {message}")]
    Replay { index: usize, message: String },
}
