//! Trying a game as one of its players, before it is published: Homebrew
//! builds it as publishing would ([`crate::publish::publish_trial`]) and
//! opens it in Homebrew Player with a data folder of its own, where the day
//! and what the player owns can be changed.

use crate::error::{CoreError, CoreResult};
use crate::fsutil::write_json_atomic;
use crate::player::Library;
use crate::project::Project;
use crate::setup::dates::parse_day;
use crate::setup::refs::State;
use serde::{Deserialize, Serialize};

/// What a rich player has of every currency.
pub const RICH: u64 = 100_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Persona {
    /// Opens the game for the first time.
    #[default]
    New,
    /// Keeps everything and has plenty of every currency.
    Rich,
}

/// Environment variable that tells Homebrew Player it is a preview: a
/// [`Start`] as JSON.
pub const START_VAR: &str = "CARDFORGE_PREVIEW";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Start {
    pub persona: Persona,
    /// `2026-12-31`; empty: today.
    pub day: String,
}

impl Start {
    pub fn check(&self) -> CoreResult<()> {
        if self.day.is_empty() || parse_day(&self.day).is_some() {
            Ok(())
        } else {
            Err(CoreError::Validation(format!(
                "\"{}\" is not a day",
                self.day
            )))
        }
    }
}

impl Library {
    /// Become a new or a rich player. Only for a preview's own folder: a new
    /// player's progress is gone.
    pub fn become_player(&self, game: &str, project: &Project, p: Persona) -> CoreResult<()> {
        if p == Persona::New {
            // The match they left belongs to the player who was.
            crate::engine::bench::Bench::clear_saved(project);
            return self.forget_player(game);
        }
        let rules = State::load(&project.db().conn())?.rules;
        let mut store = self.load_collection(game)?;
        store.fill_wallet(&rules, RICH);
        write_json_atomic(&self.collection_file(game)?, &store)
    }
}
