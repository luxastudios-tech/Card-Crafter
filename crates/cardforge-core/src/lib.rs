//! CardForge core: everything that is not UI.
//!
//! This crate has no dependency on Tauri or any windowing code, so it can be
//! tested headlessly and reused later by a game server.

pub mod addons;
pub mod assets;
pub mod backup;
pub mod config;
pub mod db;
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
pub mod packs;
pub mod player;
pub mod project;
pub mod publish;
pub mod replays;
pub mod scripting;
pub mod setup;

pub use error::{CoreError, CoreResult};
