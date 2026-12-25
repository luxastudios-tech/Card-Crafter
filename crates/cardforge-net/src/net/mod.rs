//! Real connections between computers: who a player is, invite codes, the
//! host's door, and a player's table that keeps itself up to date.
//!
//! Connections are encrypted and dialed by the other player's key, so a
//! computer that answers is the one the invite code names. Nothing here runs
//! before a player opens online play. On one network the computers reach each
//! other directly; over the internet a relay introduces them ([`Relay`]),
//! which a player can change or switch off.

mod host;
mod identity;
mod invite;
mod join;
mod link;
mod relay;
mod saved;
mod table;

pub use host::{Hosting, Offer, Reach};
pub use identity::Identity;
pub use invite::Invite;
pub use join::{Joining, LanLobby};
pub use relay::Relay;
pub use saved::{forget, saved, SavedMatch};
pub use table::{Phase, Snapshot, Table};

use crate::protocol::{GameTag, Terms};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Called whenever a [`Snapshot`] or the list of lobbies changed.
pub type OnChange = Arc<dyn Fn() + Send + Sync>;

/// What went wrong, in words for the player.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NetError(pub String);

pub(crate) fn net_error(why: impl Into<String>) -> NetError {
    NetError(why.into())
}

/// What a host tells someone with its invite before they join.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyInfo {
    pub protocol: u32,
    /// The host's name, as they typed it.
    pub host: String,
    pub game: GameTag,
    pub publisher: String,
    pub terms: Terms,
    /// Size of the game's `.cfgame`, which the host can send.
    pub file_size: u64,
}
