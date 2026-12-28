//! The messages between a player's app and the host, as JSON.

use cardforge_core::engine::{Command, RecordedCommand};
use cardforge_core::setup::goals::DeckStyle;
use cardforge_core::setup::versions::Prints;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

/// Bumped when the messages change so that older apps cannot follow.
pub const PROTOCOL_VERSION: u32 = 2;
/// Largest message a host reads. The largest honest one names a full deck.
pub const MAX_FROM_CLIENT: usize = 512 * 1024;
/// Largest message a player's app reads.
pub const MAX_FROM_HOST: usize = 32 * 1024 * 1024;
/// Longest player name, in characters.
pub const MAX_NAME: usize = 40;

/// Which game a computer has. Both sides need exactly the same one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTag {
    pub id: String,
    pub name: String,
    pub version: String,
    /// SHA-256 of the published package, which its publisher signed.
    pub package_hash: String,
    /// The rules and cards as this computer has them installed
    /// (`GameDef::fingerprint`).
    pub fingerprint: String,
    /// `ENGINE_RULES_VERSION` of the app.
    pub engine: u32,
}

/// What the host decides about the match, told before anyone commits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Terms {
    /// The format of the game to play; none: the main one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_limit: Option<TimeLimit>,
    /// How many seconds a player who lost the connection has to come back
    /// before the other may claim the win.
    pub wait: u32,
}

impl Default for Terms {
    fn default() -> Terms {
        Terms {
            format: None,
            time_limit: None,
            wait: 180,
        }
    }
}

impl Terms {
    /// The same terms within what makes sense.
    pub fn sensible(mut self) -> Terms {
        self.wait = self.wait.clamp(30, 3600);
        match &mut self.time_limit {
            Some(TimeLimit::Turn { turn, response }) => {
                *turn = (*turn).clamp(15, 3600);
                *response = (*response).clamp(10, 3600);
            }
            Some(TimeLimit::Match { total }) => *total = (*total).clamp(60, 6 * 3600),
            None => {}
        }
        self
    }
}

/// How long players may think, in seconds. Time stands still while a player
/// has no connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TimeLimit {
    /// For each turn, and for each answer during another player's turn. When
    /// it is over the player passes or their turn ends; the third time in a
    /// row they lose.
    Turn { turn: u32, response: u32 },
    /// For the whole match, as with a chess clock. Whoever has none left
    /// loses.
    Match { total: u32 },
}

/// How a player looks to the others: their profile picture (an image the
/// game offers, or a card) and the outline around it, by the game's ids.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Face {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_card_id: Option<String>,
    /// An outline look.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline_id: Option<String>,
}

impl Face {
    pub fn is_empty(&self) -> bool {
        *self == Face::default()
    }
}

/// The deck a player brings, by card id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckSubmission {
    /// One entry per copy.
    pub cards: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secondary: Vec<String>,
    #[serde(default, skip_serializing_if = "Prints::is_empty")]
    pub prints: Prints,
    #[serde(default, skip_serializing_if = "Prints::is_empty")]
    pub secondary_prints: Prints,
    #[serde(default, skip_serializing_if = "DeckStyle::is_empty")]
    pub style: DeckStyle,
}

/// What a player committed to: their deck and their part of the shuffle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opening {
    /// 32 random bytes, in hex.
    pub secret: String,
    pub deck: DeckSubmission,
}

/// A seat once every player has committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeatPromise {
    pub name: String,
    pub key: String,
    /// `fair::promise` of the player's [`Opening`].
    pub promise: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ClientMessage {
    /// The first message, also after losing the connection.
    #[serde(rename_all = "camelCase")]
    Hello {
        protocol: u32,
        /// The secret part of the invite code.
        invite: String,
        game: GameTag,
        name: String,
        /// Older apps send none, and hosts that are older leave it out.
        #[serde(default, skip_serializing_if = "Face::is_empty")]
        face: Face,
    },
    /// Fixes the player's deck and secret without showing them.
    Commit { promise: String },
    /// Shows them, once everyone's are fixed.
    Open { opening: Opening },
    /// Something the player does, chosen on the view numbered `version`.
    Command { version: usize, command: Command },
    /// The other player has been gone longer than agreed: end the match.
    Claim,
}

/// Why the host turned a player away or ended the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CloseReason {
    /// Wrong or old invite code.
    Invite,
    /// The two apps or games differ.
    Version,
    Full,
    /// The deck breaks the game's rules.
    Deck,
    /// A player left before the match began.
    PlayerLeft,
    /// The app sent something no honest app sends.
    Misbehaved,
    /// The match could not be started.
    Failed,
    /// The host left for now; the match can go on when they are back.
    Paused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HostMessage {
    /// The player has a seat.
    #[serde(rename_all = "camelCase")]
    Welcome {
        seat: usize,
        terms: Terms,
        /// `fair::host_promise`: fixes the host's part of the shuffle.
        host_promise: String,
    },
    /// Who sits where and how they look. Also sent when a player comes back
    /// to a match.
    Lobby {
        seats: Vec<Option<String>>,
        /// One for each seat, an empty one for an empty seat. Missing: the
        /// host's app is older.
        #[serde(default)]
        faces: Vec<Face>,
    },
    /// Everyone has committed. Nothing in it can change any more.
    Committed { seats: Vec<SeatPromise> },
    #[serde(rename_all = "camelCase")]
    View {
        version: usize,
        /// The player the match waits for.
        to_act: usize,
        /// The engine's `MatchView` for this player, with only the last
        /// lines of the log: the lines before number `logFrom` are as they
        /// were in the view sent before.
        log_from: usize,
        view: Value,
    },
    /// The player's last command was not possible; nothing changed.
    Refused { message: String },
    /// A player lost or regained their connection during the match.
    #[serde(rename_all = "camelCase")]
    Connection {
        seat: usize,
        connected: bool,
        /// Milliseconds until the others may claim the win.
        #[serde(default)]
        claim_in: u64,
    },
    /// With a time limit: how many milliseconds each player has left, and
    /// whose time runs now.
    Clock { left: Vec<u64>, running: Vec<usize> },
    /// The match is over: everything that was secret, to check it.
    Finished { disclosure: Disclosure },
    /// The host closes the connection.
    Closed {
        reason: CloseReason,
        message: String,
    },
}

/// Everything needed to play the match again after it is over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Disclosure {
    pub host_secret: String,
    pub openings: Vec<Opening>,
    pub commands: Vec<RecordedCommand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_by: Option<EndedBy>,
}

/// Why the host gave up for a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EndedBy {
    /// They were gone too long, and the other player claimed the win.
    Away,
    /// Their time ran out.
    Time,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WireError {
    #[error("the message is too large ({0} bytes)")]
    TooLarge(usize),
    #[error("the message could not be read: {0}")]
    Unreadable(String),
}

pub fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    serde_json::to_vec(message).expect("messages are plain data")
}

/// Read a message of at most `limit` bytes.
pub fn decode<T: DeserializeOwned>(bytes: &[u8], limit: usize) -> Result<T, WireError> {
    if bytes.len() > limit {
        return Err(WireError::TooLarge(bytes.len()));
    }
    serde_json::from_slice(bytes).map_err(|e| WireError::Unreadable(e.to_string()))
}
