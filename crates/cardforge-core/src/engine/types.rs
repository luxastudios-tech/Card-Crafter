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
    /// Changes from effects, applied on top of the values.
    #[serde(default)]
    pub modifiers: Vec<Modifier>,
    #[serde(default)]
    pub counters: BTreeMap<String, i64>,
    /// The card this one is attached to (or placed under); it moves with it.
    #[serde(default)]
    pub attached_to: Option<InstanceId>,
    /// Ids of once-per-turn abilities used this turn.
    #[serde(default)]
    pub used_this_turn: Vec<String>,
    /// Created by an effect rather than coming from a deck.
    #[serde(default)]
    pub token: bool,
    /// Turned sideways (used, exhausted). Cleared when it changes zone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tapped: bool,
    /// Face down: only its controller may see what it is, and its
    /// abilities do not work. Cleared when it changes zone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub face_down: bool,
    /// Set while the card is a copy of another (`cardforge.become-copy`):
    /// the card it really is. It turns back when it changes zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied_from: Option<String>,
    /// The card's X, fixed when it was played (chosen or counted). Number
    /// fields and cost amounts printed as X use it. Cleared when it
    /// changes zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<i64>,
    /// While a "gain control" change is on the card: who controlled it
    /// before, to give it back when the change ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_base: Option<usize>,
    /// The "instead" change (index in `modifiers`) the card's controller
    /// picked for its next move, when several fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace_pick: Option<usize>,
    /// A token that has left play: with "tokens cease to exist" it can't
    /// move again, and is removed once nothing waiting refers to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left_play: bool,
    /// Started the match in its owner's secondary deck.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_secondary: bool,
    /// A card of a market that nobody has bought yet: it belongs to nobody
    /// (`owner` and `controller` mean nothing).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub common: bool,
    /// What the card remembers, by name ("remember" steps). Kept when it
    /// leaves play, so "when this leaves play" can still use it, and
    /// cleared when it comes into play again.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub memory: BTreeMap<String, Remembered>,
    /// The space of the board it stands on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Space>,
    /// The turn it came into play under its controller (kept only for the
    /// combat system).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrived: Option<Arrival>,
}

impl CardInstance {
    /// A card with nothing done to it yet.
    pub fn new(id: InstanceId, card_id: String, owner: usize, zone: usize) -> CardInstance {
        CardInstance {
            id,
            card_id,
            owner,
            controller: owner,
            zone,
            overrides: BTreeMap::new(),
            modifiers: vec![],
            counters: BTreeMap::new(),
            attached_to: None,
            used_this_turn: vec![],
            token: false,
            tapped: false,
            face_down: false,
            copied_from: None,
            x: None,
            control_base: None,
            replace_pick: None,
            left_play: false,
            from_secondary: false,
            common: false,
            memory: BTreeMap::new(),
            place: None,
            arrived: None,
        }
    }
}

/// Something a card remembers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Remembered {
    Targets {
        list: Vec<TargetValue>,
        /// Which cards they were (their card ids), for "any copy of it".
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cards: Vec<String>,
    },
    Element {
        id: String,
    },
    CardType {
        id: String,
    },
    Number {
        value: i64,
    },
}

/// Steps waiting for their moment ("later" steps).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scheduled {
    pub id: u32,
    pub when: crate::setup::ability::LaterMoment,
    /// The ability to put on the stack when the moment comes.
    pub entry: StackEntry,
}

/// A change to what a player's next cards cost ("the next card you play
/// costs 2 less Earth").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerCostChange {
    pub id: u64,
    /// Positive makes cards cost more, negative less. Neither resource nor
    /// element set: every resource cost. Element "all": every element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
    pub amount: i64,
    /// Only cards of this type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_type: Option<String>,
    /// Cards it still applies to; `None`: every card until it ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uses: Option<u32>,
    pub until: Until,
    pub origin: ModOrigin,
}

/// What a player-wide "instead" watches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayerReplaceWhen {
    /// The player would draw a card.
    Draw,
    /// A card the player owns would go to a discard zone, from anywhere.
    ToDiscard,
}

/// A player-wide "instead" (`cardforge.replace-player`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerReplacement {
    pub id: u64,
    pub when: PlayerReplaceWhen,
    /// Draw: the top card goes there instead (none: no card is drawn).
    /// To discard: the card goes there instead (its owner's copy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instead: Option<String>,
    /// Used up after it replaces once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    pub until: Until,
    pub origin: ModOrigin,
}

impl PlayerCostChange {
    /// The same change as a card modifier, to work out a card's cost.
    pub fn as_mod(&self) -> ModKind {
        ModKind::Cost {
            resource: self.resource.clone(),
            element: self.element.clone(),
            amount: self.amount,
        }
    }
}

/// A change an effect made to a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Modifier {
    pub id: u64,
    pub kind: ModKind,
    pub until: Until,
    pub origin: ModOrigin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ModKind {
    AddValue {
        field: String,
        amount: i64,
    },
    SetValue {
        field: String,
        value: i64,
    },
    /// Positive makes cards cost more, negative less. Neither resource nor
    /// element set: every resource cost.
    Cost {
        resource: Option<String>,
        element: Option<String>,
        amount: i64,
    },
    GrantKeyword {
        keyword: String,
        values: serde_json::Map<String, Value>,
    },
    RemoveKeyword {
        keyword: String,
    },
    /// May be played from the zone it is in (`cardforge.playable`). Once
    /// played, it moves to `after_play` after its "when played" abilities
    /// resolve, instead of where its card type sends it.
    #[serde(rename_all = "camelCase")]
    Playable {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after_play: Option<String>,
    },
    /// "Instead" (`cardforge.replace`): when the card would make this
    /// move, it goes to `instead` (its owner's copy), or with no zone it
    /// stays where it is with its damage removed, tapped.
    #[serde(rename_all = "camelCase")]
    Replace {
        when: ReplaceWhen,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instead: Option<String>,
        /// Used up after it replaces one move.
        #[serde(default)]
        once: bool,
    },
    /// Protection (`cardforge.protect`).
    #[serde(rename_all = "camelCase")]
    Protect {
        protection: Protection,
        /// Only against opponents of the card's controller (for "can't be
        /// targeted"); otherwise against everyone.
        #[serde(default)]
        from_opponents: bool,
        /// Damage prevented: 0 means all of it.
        #[serde(default)]
        amount: i64,
        /// Prevents the next `amount` damage, then is used up (otherwise
        /// every time damage is dealt).
        #[serde(default)]
        shield: bool,
        /// "Can't be destroyed" still lets state checks move the card when
        /// its value is lethal without counting damage (a stat lowered to
        /// 0 by an effect).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        stat_lethal: bool,
    },
    /// "Gain control" (`cardforge.gain-control`): the player controls the
    /// card while the change lasts.
    Control {
        player: usize,
    },
    /// "Can't attack" or "can't block" (`cardforge.restrict`).
    Restrict {
        what: Restriction,
    },
    /// "Can't be blocked" (`cardforge.restrict` with `beBlocked`), except
    /// by cards with the keyword when one is named (Flying).
    Evasion {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unless_keyword: Option<String>,
    },
    /// Damage this card deals past lethal to a card hits that card's
    /// controller's resource (`cardforge.trample`).
    Trample {
        resource: String,
    },
    /// Fights differently (`cardforge.combat-trait`).
    Combat {
        what: crate::setup::combat::CombatTrait,
    },
}

/// What a restriction stops the card from doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Restriction {
    /// Using its attack abilities.
    Attack,
    /// Being chosen to block.
    Block,
}

/// Which move a replacement watches for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReplaceWhen {
    /// From a Play zone to a Discard zone, whatever the cause.
    Destroyed,
    /// From a Play zone to any zone that is not a Play zone.
    LeavesPlay,
    /// From the hand to a Discard zone.
    Discarded,
}

/// What a protection modifier stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Protection {
    /// Can't be chosen as a target (chosen by a player or at random).
    Untargetable,
    /// Not moved to a discard zone by "destroy" or by state checks.
    Indestructible,
    /// Damage to it is lowered or prevented.
    PreventDamage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Until {
    Permanent,
    EndOfTurn {
        turn: u32,
    },
    EndOfPhase {
        turn: u32,
        phase: usize,
    },
    /// Turn ends left before it expires.
    TurnEnds {
        remaining: u32,
    },
    WhileSourceIn {
        source: InstanceId,
        zone: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ModOrigin {
    Effect {
        source: Option<InstanceId>,
    },
    /// Recomputed after every action from ongoing abilities.
    Ongoing {
        source: InstanceId,
        ability: String,
    },
}

/// A card or a player, as chosen for a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TargetValue {
    Card { instance: InstanceId },
    Player { player: usize },
}

/// Where an ability came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AbilityOrigin {
    Card,
    Keyword {
        keyword: String,
    },
    /// An innate ability of the card's type.
    #[serde(rename_all = "camelCase")]
    CardType {
        card_type: String,
    },
    /// An ability of a match-wide state.
    State {
        state: String,
    },
    /// An ability of the boss in this seat.
    Boss {
        player: usize,
    },
}

/// An ability waiting to resolve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackEntry {
    pub id: u32,
    pub controller: usize,
    pub source: Option<InstanceId>,
    pub origin: AbilityOrigin,
    pub ability: crate::setup::model::Ability,
    /// Keyword parameter values (for keyword behaviors).
    #[serde(default)]
    pub params: serde_json::Map<String, Value>,
    pub trigger_card: Option<InstanceId>,
    pub trigger_player: Option<usize>,
    /// The amount of the event that set this off (damage dealt), for
    /// `{"$damage": true}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_amount: Option<i64>,
    #[serde(default)]
    pub targets: BTreeMap<String, Vec<TargetValue>>,
    /// Set for the internal entry that moves a one-time card away after its
    /// "when played" abilities resolved.
    #[serde(default)]
    pub after_play: Option<String>,
    /// Answers to "you may" (0 = yes, 1 = no) and "choose one" (option
    /// index) steps, by step key.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub decisions: BTreeMap<String, usize>,
    /// With responses on: the entry that was on top of the stack when this
    /// one was put there (what it responds to).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub responds_to: Option<u32>,
    /// With responses on: every player has passed on this entry, so it may
    /// resolve.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answered: bool,
    /// Steps done later: numbers the ability that scheduled them had made.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub results: BTreeMap<String, i64>,
    /// Answers in `decisions` that only the player who gave them knows: the
    /// player, and how many answers there were to pick from.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub secrets: BTreeMap<String, (usize, usize)>,
}

/// With responses on: the player who may respond now, and who has passed
/// in a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Priority {
    pub player: usize,
    #[serde(default)]
    pub passed: Vec<usize>,
}

/// What happens once a response window at the end of a phase closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Resume {
    /// Move on to the next phase.
    NextPhase { turn: u32 },
    /// Keep ending the turn.
    EndTurn { turn: u32 },
}

/// A target choice the engine is waiting for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingChoice {
    pub player: usize,
    pub prompt: String,
    pub options: Vec<TargetValue>,
    pub min: u32,
    pub max: u32,
    /// Target group being chosen, or the key of the decision step.
    pub key: String,
    /// Set for a decision ("you may", "choose one"): the options in words.
    /// `options` is empty then, and picks are indexes into `labels`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// The chooser sees the offered cards even where they may not see the
    /// zone (searching a deck).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub see: bool,
    /// The other players do not learn the answer yet (a secret bid).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
    /// Picking a space of the board: the space each of `labels` stands for
    /// (none for "leave it here").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spaces: Vec<Option<Space>>,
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
    /// Card type id -> cards of that type this player played this turn
    /// (for card types with a plays-per-turn limit).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plays_this_turn: BTreeMap<String, u32>,
    /// Changes to what this player's next cards cost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cost_changes: Vec<PlayerCostChange>,
    /// Player-wide "instead" changes (`cardforge.replace-player`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replacements: Vec<PlayerReplacement>,
    /// Uses of abilities with a use limit: "turn:" keys are cleared when a
    /// turn starts, "game:" keys last the whole match.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub uses: BTreeMap<String, u32>,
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
    /// Copies that are foils or other versions of their card (see
    /// `setup::versions`). Only shown; no rule reads it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prints: BTreeMap<InstanceId, String>,
    pub next_instance: InstanceId,
    /// Counts every player's turns; the first turn of the match is 1.
    pub turn: u32,
    pub active_player: usize,
    pub first_player: usize,
    /// Index into the rules' phases.
    pub phase: usize,
    pub status: Status,
    pub developer_mode: bool,
    /// Ask every player at every response window, even when the rules skip
    /// players with nothing to respond with (an online table can force it so
    /// the pause does not reveal an empty hand).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always_ask: bool,
    pub rng: u64,
    pub log: Vec<LogEntry>,
    /// Abilities waiting to resolve; the last entry resolves first.
    #[serde(default)]
    pub stack: Vec<StackEntry>,
    /// Triggered abilities not yet put on the stack.
    #[serde(default)]
    pub pending_triggers: Vec<StackEntry>,
    /// The entry whose targets are being chosen.
    #[serde(default)]
    pub building: Option<StackEntry>,
    #[serde(default)]
    pub choice: Option<PendingChoice>,
    #[serde(default)]
    pub next_id: u64,
    /// Log entries already checked for triggers.
    #[serde(default)]
    pub scanned: usize,
    /// Set when a turn has ended: the next turn starts (for this player)
    /// once every ability waiting to resolve has resolved.
    #[serde(default)]
    pub next_turn: Option<usize>,
    /// Values custom effects keep between runs (`cardforge.state`), by
    /// "<effect id>/<key>".
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scratch: BTreeMap<String, Value>,
    /// Set by "go to phase": move on to that phase (or end the turn) once
    /// every ability waiting to resolve has resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goto: Option<GoTo>,
    /// Extra turns to take, in order, before turns pass on as usual.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_turns: Vec<usize>,
    /// Extra phases (indexes) to run after the current phase, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_phases: Vec<usize>,
    /// After extra phases: the phase the turn goes on with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_return: Option<usize>,
    /// With responses on: who may respond now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    /// With responses on: what to do once the current window closes with
    /// nothing waiting (moving on from a phase that has a response window).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<Resume>,
    /// The phase (turn, phase index) whose end-of-phase window has already
    /// been offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_window: Option<(u32, usize)>,
    /// Manual draw: cards the active player drew from their deck themselves
    /// this turn (counted against the draw limit).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn_draws: u32,
    /// Each player's leader card instance (games with a leader rule).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leaders: Vec<Option<InstanceId>>,
    /// Before the first turn: players deciding whether to mulligan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mulligan: Option<MulliganState>,
    /// Extra resources and cards per player (a computer opponent's
    /// handicap), from the match's seats. Empty: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handicaps: Vec<crate::setup::opponents::Handicap>,
    /// How each boss stands, by seat. Empty: no boss plays.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bosses: crate::setup::boss::Bosses,
    /// Steps that wait for a later moment, in the order they were made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scheduled: Vec<Scheduled>,
    /// Match-wide states by id: the position of the value, or the number.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, i64>,
    /// The attack going on (combat system).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fight: Option<Fight>,
    /// Team play: whose turns have been, and who is done in a shared turn.
    #[serde(default, skip_serializing_if = "super::teams::TeamPlay::is_unused")]
    pub teams: super::teams::TeamPlay,
    /// The secret phase going on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<super::secret::SecretTurn>,
}

impl MatchState {
    /// A copy for trying a command and throwing the result away (the actions
    /// list and response checks). It leaves out the match log, which grows
    /// all match long and is only read by views, keeping just the entries
    /// not yet checked for triggers. Listing every field here means a new
    /// field cannot be forgotten.
    pub(crate) fn trial_copy(&self) -> MatchState {
        let MatchState {
            players,
            zones,
            instances,
            // Only shown to players, never by a trial.
            prints: _,
            next_instance,
            turn,
            active_player,
            first_player,
            phase,
            status,
            developer_mode,
            always_ask,
            rng,
            log,
            stack,
            pending_triggers,
            building,
            choice,
            next_id,
            scanned,
            next_turn,
            scratch,
            goto,
            extra_turns,
            extra_phases,
            phase_return,
            priority,
            resume,
            phase_window,
            turn_draws,
            leaders,
            mulligan,
            handicaps,
            bosses,
            scheduled,
            states,
            fight,
            teams,
            secret,
        } = self;
        let unscanned = (*scanned).min(log.len());
        MatchState {
            players: players.clone(),
            zones: zones.clone(),
            instances: instances.clone(),
            prints: BTreeMap::new(),
            next_instance: *next_instance,
            turn: *turn,
            active_player: *active_player,
            first_player: *first_player,
            phase: *phase,
            status: status.clone(),
            developer_mode: *developer_mode,
            always_ask: *always_ask,
            rng: *rng,
            log: log[unscanned..].to_vec(),
            stack: stack.clone(),
            pending_triggers: pending_triggers.clone(),
            building: building.clone(),
            choice: choice.clone(),
            next_id: *next_id,
            scanned: 0,
            next_turn: *next_turn,
            scratch: scratch.clone(),
            goto: goto.clone(),
            extra_turns: extra_turns.clone(),
            extra_phases: extra_phases.clone(),
            phase_return: *phase_return,
            priority: priority.clone(),
            resume: *resume,
            phase_window: *phase_window,
            turn_draws: *turn_draws,
            leaders: leaders.clone(),
            mulligan: mulligan.clone(),
            handicaps: handicaps.clone(),
            bosses: bosses.clone(),
            scheduled: scheduled.clone(),
            states: states.clone(),
            fight: fight.clone(),
            teams: teams.clone(),
            secret: secret.clone(),
        }
    }
}

/// Mulligans in progress, before the first turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MulliganState {
    /// The player deciding now.
    pub player: usize,
    /// Mulligans each player has taken.
    pub taken: Vec<u32>,
    /// Players who still have to decide, in order (after `player`).
    pub waiting: Vec<usize>,
    /// Bottom-style mulligans: cards the deciding player still has to put
    /// on the bottom of their deck after keeping.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bottom_left: u32,
}

/// Where "go to phase" is taking the turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoTo {
    pub turn: u32,
    /// Phase index; `None` ends the turn.
    pub phase: Option<usize>,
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
    /// In a turn a whole team has together: let a teammate act now.
    HandOver {
        player: usize,
    },
    /// Play a card from the acting player's hand. `zone` defaults to the
    /// first zone the card may be played to. `onto` is the card it is placed
    /// on (evolution), `payment` the cards used to pay an element cost
    /// (sacrifice), and `poolPayment` how "any element" is paid from pools.
    #[serde(rename_all = "camelCase")]
    PlayCard {
        instance: InstanceId,
        #[serde(default)]
        zone: Option<String>,
        #[serde(default)]
        onto: Option<InstanceId>,
        #[serde(default)]
        payment: Vec<InstanceId>,
        #[serde(default)]
        pool_payment: BTreeMap<String, i64>,
        /// Put it into play face down.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        face_down: bool,
        /// X, for a card whose X the player chooses (default: the smallest).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<i64>,
        /// Cards given up as materials (summoning requirements that use
        /// materials); empty: the first matching cards.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        materials: Vec<InstanceId>,
        /// The space of the board it goes to (default: the first free one).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        space: Option<Space>,
    },
    /// In a secret phase: take back a card placed face down (`PlayCard`
    /// places one, `Pass` says the player is ready).
    TakeBack {
        instance: InstanceId,
    },
    /// Use an activated ability.
    #[serde(rename_all = "camelCase")]
    Activate {
        instance: InstanceId,
        ability: String,
        #[serde(default)]
        payment: Vec<InstanceId>,
        #[serde(default)]
        pool_payment: BTreeMap<String, i64>,
        /// X, for an ability with an X cost (default: the smallest).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<i64>,
    },
    /// Pass: do not respond (responses on).
    Pass,
    /// Draw a card from your deck yourself (manual draw rule), within the
    /// turn's draw limit, during your draw phase.
    DrawCard,
    /// Turn one of your face-down cards in play face up.
    #[serde(rename_all = "camelCase")]
    Reveal {
        instance: InstanceId,
    },
    /// Buy a card that is for sale in a market.
    #[serde(rename_all = "camelCase")]
    Buy {
        instance: InstanceId,
    },
    /// Combat system: attack with a card, or change what it attacks. Without
    /// a target it takes no part after all.
    #[serde(rename_all = "camelCase")]
    Attack {
        instance: InstanceId,
        target: Option<TargetValue>,
    },
    /// Combat system: block an attacker with a card, or take the card back.
    #[serde(rename_all = "camelCase")]
    Block {
        instance: InstanceId,
        attacker: Option<InstanceId>,
    },
    /// Combat system: how an attacker with several blockers splits its
    /// damage among them, in the order they are listed.
    #[serde(rename_all = "camelCase")]
    SplitDamage {
        attacker: InstanceId,
        amounts: Vec<i64>,
    },
    /// Combat system: done picking attackers, blockers or splits.
    FightOn,
    /// Answer the pending choice with indexes into its options.
    #[serde(rename_all = "camelCase")]
    Choose {
        options: Vec<usize>,
    },
    /// The chooser ran out of time on the pending choice: a "you may" is
    /// declined, a mulligan kept, an optional pick left empty, and anything
    /// else answered with a random valid option. Logged.
    TimeOut,
    /// Discard from hand while it is over the maximum hand size.
    #[serde(rename_all = "camelCase")]
    Discard {
        instance: InstanceId,
    },
    Concede,
    /// Developer: a player draws cards.
    #[serde(rename_all = "camelCase")]
    Draw {
        player: usize,
        count: u32,
    },
    /// Developer: move a card to any zone.
    #[serde(rename_all = "camelCase")]
    MoveCard {
        instance: InstanceId,
        zone: String,
        owner: Option<usize>,
        #[serde(default)]
        position: Position,
    },
    /// Developer: shuffle a zone.
    #[serde(rename_all = "camelCase")]
    Shuffle {
        zone: String,
        owner: Option<usize>,
    },
    /// Developer: add to (or, when negative, take from) a player's resource.
    #[serde(rename_all = "camelCase")]
    AdjustResource {
        player: usize,
        resource: String,
        amount: i64,
    },
    /// Developer: add to (or take from) a player's element pool.
    #[serde(rename_all = "camelCase")]
    AdjustPool {
        player: usize,
        element: String,
        amount: i64,
    },
    /// Developer: tap or untap a card, or turn it face down or up.
    #[serde(rename_all = "camelCase")]
    SetCardState {
        instance: InstanceId,
        state: crate::setup::model::CardStateKind,
        value: bool,
    },
    /// Developer: change a match-wide state (the position of a value, or
    /// a number).
    SetState {
        state: String,
        value: i64,
    },
    /// Developer: change a card's value in play (`null` restores the printed value).
    #[serde(rename_all = "camelCase")]
    SetValue {
        instance: InstanceId,
        field: String,
        value: Value,
    },
}

impl Command {
    /// Play a card with no placement or chosen payment.
    pub fn play(instance: InstanceId, zone: Option<String>) -> Command {
        Command::PlayCard {
            instance,
            zone,
            onto: None,
            payment: vec![],
            pool_payment: BTreeMap::new(),
            face_down: false,
            x: None,
            materials: vec![],
            space: None,
        }
    }

    pub fn is_developer(&self) -> bool {
        matches!(
            self,
            Command::Draw { .. }
                | Command::MoveCard { .. }
                | Command::Shuffle { .. }
                | Command::AdjustResource { .. }
                | Command::AdjustPool { .. }
                | Command::SetState { .. }
                | Command::SetValue { .. }
                | Command::SetCardState { .. }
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
    /// A match-wide state changed (positions of its values, or numbers).
    StateChanged { state: String, from: i64, to: i64 },
    /// A boss enters its next phase (counted from 0).
    BossPhase { player: usize, phase: usize },
    #[serde(rename_all = "camelCase")]
    TurnStarted { player: usize, turn: u32 },
    #[serde(rename_all = "camelCase")]
    PhaseStarted { player: usize, phase: String },
    #[serde(rename_all = "camelCase")]
    CardMoved {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        from: ZoneRef,
        to: ZoneRef,
        cause: MoveCause,
        /// It arrived face down: only its controller learns what it is.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        face_down: bool,
    },
    #[serde(rename_all = "camelCase")]
    CardPlayed {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        player: usize,
        to: ZoneRef,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        face_down: bool,
    },
    #[serde(rename_all = "camelCase")]
    ResourceChanged {
        player: usize,
        resource: String,
        from: i64,
        to: i64,
    },
    #[serde(rename_all = "camelCase")]
    PoolChanged {
        player: usize,
        element: String,
        from: i64,
        to: i64,
    },
    #[serde(rename_all = "camelCase")]
    ValueChanged {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        field: String,
        from: Value,
        to: Value,
    },
    #[serde(rename_all = "camelCase")]
    Shuffled { zone: ZoneRef },
    #[serde(rename_all = "camelCase")]
    DrawFailed { player: usize },
    /// Something the engine could not do yet or chose to skip, in words.
    #[serde(rename_all = "camelCase")]
    Note { text: String },
    /// A player chose not to respond.
    #[serde(rename_all = "camelCase")]
    Passed { player: usize },
    #[serde(rename_all = "camelCase")]
    TurnEnded { player: usize, turn: u32 },
    #[serde(rename_all = "camelCase")]
    AbilityTriggered {
        source: Option<InstanceId>,
        card_id: Option<String>,
        controller: usize,
        ability: String,
    },
    #[serde(rename_all = "camelCase")]
    AbilityActivated {
        source: Option<InstanceId>,
        card_id: Option<String>,
        controller: usize,
        ability: String,
    },
    #[serde(rename_all = "camelCase")]
    AbilityResolved {
        source: Option<InstanceId>,
        card_id: Option<String>,
        controller: usize,
        ability: String,
    },
    /// A resolving ability ran one of its actions: which effect, from which
    /// card, on what. The table uses it for visual effects; it changes
    /// nothing by itself.
    #[serde(rename_all = "camelCase")]
    EffectApplied {
        source: Option<InstanceId>,
        card_id: Option<String>,
        controller: usize,
        /// The ability's id.
        ability: String,
        effect: String,
        #[serde(default)]
        targets: Vec<TargetValue>,
    },
    #[serde(rename_all = "camelCase")]
    AbilityFizzled {
        source: Option<InstanceId>,
        card_id: Option<String>,
        ability: String,
        reason: String,
    },
    /// "Deal damage" hit a card or a player (after weakness, resistance
    /// and prevention), from `source` when a card dealt it.
    #[serde(rename_all = "camelCase")]
    Damaged {
        source: Option<InstanceId>,
        source_card_id: Option<String>,
        instance: Option<InstanceId>,
        card_id: Option<String>,
        player: Option<usize>,
        amount: i64,
    },
    /// A card's attack ability was put on the stack, at a card or a player.
    #[serde(rename_all = "camelCase")]
    Attacked {
        attacker: InstanceId,
        card_id: Option<String>,
        controller: usize,
        target: Option<InstanceId>,
        target_card_id: Option<String>,
        target_player: Option<usize>,
    },
    /// A card was chosen to block an attack.
    #[serde(rename_all = "camelCase")]
    Blocked {
        attacker: InstanceId,
        attacker_card_id: Option<String>,
        blocker: InstanceId,
        blocker_card_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    CounterChanged {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        name: String,
        from: i64,
        to: i64,
    },
    #[serde(rename_all = "camelCase")]
    KeywordChanged {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        keyword: String,
        gained: bool,
    },
    /// A player bought a card from a market.
    #[serde(rename_all = "camelCase")]
    CardBought {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        player: usize,
        market: String,
        resource: String,
        amount: i64,
    },
    /// A card was tapped or untapped, or turned face down or up.
    #[serde(rename_all = "camelCase")]
    CardStateChanged {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        state: crate::setup::model::CardStateKind,
        value: bool,
    },
    #[serde(rename_all = "camelCase")]
    CardAttached {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        to: InstanceId,
    },
    #[serde(rename_all = "camelCase")]
    CardDetached {
        instance: Option<InstanceId>,
        card_id: Option<String>,
    },
    /// A card took or changed its space on the board.
    #[serde(rename_all = "camelCase")]
    CardPlaced {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        from: Option<Space>,
        to: Space,
    },
    #[serde(rename_all = "camelCase")]
    TokenCreated {
        instance: Option<InstanceId>,
        card_id: Option<String>,
        player: usize,
        to: ZoneRef,
    },
    /// Cards shown to every player (`cardforge.reveal`). Never hidden.
    #[serde(rename_all = "camelCase")]
    CardsRevealed {
        player: usize,
        cards: Vec<InstanceId>,
        card_ids: Vec<String>,
    },
    /// Dice were rolled (`rolls`, in order); `total` is what counts.
    #[serde(rename_all = "camelCase")]
    DiceRolled {
        player: usize,
        sides: i64,
        rolls: Vec<i64>,
        plus: i64,
        total: i64,
    },
    /// A row was drawn from an ability's random table.
    #[serde(rename_all = "camelCase")]
    TableDrawn { player: usize, label: String },
    #[serde(rename_all = "camelCase")]
    ChoiceRequested { player: usize, prompt: String },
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
    Effect,
    Payment,
    /// Moved along with the card it is attached to.
    Attached,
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
    /// An ability cannot be used; each entry is one unmet condition.
    #[error("cannot use this ability: {}", .0.join("; "))]
    UseRefused(Vec<String>),
    #[error("replay diverged at command {index}: {message}")]
    Replay { index: usize, message: String },
    /// The command was chosen on an older view of the match.
    #[error("the match changed before this action arrived; look again and retry")]
    Stale { expected: usize, got: usize },
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A space of the board. In lanes, `row` counts a player's own spaces from
/// the front, and `side` is that player; a grid has no sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Space {
    pub column: u32,
    pub row: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<usize>,
}

/// When a card came into play, and under whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Arrival {
    pub turn: u32,
    pub player: usize,
}

/// An attack in the combat system, from picking attackers to the damage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fight {
    /// The attacking player.
    pub player: usize,
    pub step: FightStep,
    pub attacks: Vec<Strike>,
    /// Attacked players who still pick blockers, the current one first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub defenders: Vec<usize>,
    /// Something with First strike has dealt its damage.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub struck: Vec<InstanceId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FightStep {
    /// The attacking player picks attackers.
    Attackers,
    /// The attackers are set; players may respond.
    Attacked,
    /// Attacked players pick blockers.
    Blockers,
    /// The blockers are set; players may respond.
    Defended,
    /// The attacking player splits damage among several blockers.
    Split,
    /// First strike damage comes next.
    First,
    /// Damage has been dealt first; the rest comes next.
    Damage,
}

/// One attacking card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Strike {
    pub attacker: InstanceId,
    pub target: TargetValue,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blockers: Vec<InstanceId>,
    /// It was blocked, even if no blocker is left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blocked: bool,
    /// The player's own split among the blockers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub split: Vec<i64>,
}
