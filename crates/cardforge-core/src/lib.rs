//! CardForge core: everything that is not UI.
//!
//! This crate has no dependency on Tauri or any windowing code, so it can be
//! tested headlessly and reused later by a game server.

pub mod addons;
pub mod agreements;
pub mod assets;
pub mod backup;
pub mod campaign;
pub mod codes;
pub mod config;
pub mod crafting;
pub mod db;
pub mod deals;
pub mod decks;
pub mod effects;
pub mod engine;
pub mod error;
pub mod exports;
pub mod extensions;
pub mod feedback;
pub mod frames;
pub mod fsutil;
pub mod images;
pub mod limited;
pub mod live;
pub mod packs;
pub mod player;
pub mod plugins;
pub mod preview;
pub mod progress;
pub mod project;
pub mod publish;
pub mod purchases;
pub mod replays;
pub mod run;
pub mod scripting;
pub mod setup;
pub mod stats;
pub mod terms;
pub mod tournament;
pub mod updates;
mod versus;
pub mod whats_new;

pub use error::{CoreError, CoreResult};
