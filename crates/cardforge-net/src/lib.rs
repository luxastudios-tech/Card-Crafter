//! Online matches (Phase 8). One computer runs the match, the host; every
//! player's app, the host's own included, only sends commands and shows the
//! views it gets back.
//!
//! ```text
//!   ClientSession  ── ClientMessage ──►  HostSession ─► engine Game
//!   (one a player) ◄── HostMessage ───   (one a match)
//! ```
//!
//! Nothing here opens a connection: both sides take in bytes and give back
//! messages to send, so the same code runs in tests, over a local network
//! and over the internet. See `docs/online.md`.

pub mod client;
pub mod fair;
mod fresh;
pub mod game;
pub mod host;
pub mod protocol;
pub mod verify;

pub use client::{ClientSession, Update};
pub use game::OnlineGame;
pub use host::{HostSession, Outgoing};
pub use protocol::{ClientMessage, DeckSubmission, GameTag, HostMessage, Terms};
pub use verify::Verdict;
