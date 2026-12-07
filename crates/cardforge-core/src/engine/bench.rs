//! The effect test bench: one developer (hotseat) match on the open
//! project's rules and cards, with Lua effects loaded. The app keeps one
//! bench per open project; the game table (Phase 7) will use the same
//! engine commands.

use super::{Command, EngineError, Game, GameDef, MatchSetup, MatchView, Viewer};
use crate::error::{CoreError, CoreResult};
use crate::extensions::Registry;
use crate::project::Project;
use crate::setup::refs::State;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// What the bench is asked to start.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchSetup {
    /// Card ids per player, one entry per copy (two players).
    pub decks: Vec<Vec<String>>,
    /// Missing: a seed from the clock, shown in the view so the match can be repeated.
    #[serde(default)]
    pub seed: Option<u64>,
    #[serde(default)]
    pub first_player: Option<usize>,
    /// Developer test match (both hands, developer commands). False: a
    /// hotseat match with the rules and hidden information enforced.
    #[serde(default = "yes")]
    pub developer: bool,
}

fn yes() -> bool {
    true
}

pub struct Bench {
    /// The project the match belongs to.
    pub project_id: String,
    game: Game,
}

/// The view after a command, with the command's error when it was refused
/// (a refused command changes nothing).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchView {
    pub view: MatchView,
    pub seed: u64,
    pub decks: Vec<Vec<String>>,
    pub commands: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The player who must act now: the one choosing, then the one who may
    /// respond, else the active player. The table hands the device to them.
    pub to_act: usize,
}

fn engine(e: EngineError) -> CoreError {
    CoreError::Validation(e.to_string())
}

/// The game definition for the open project, with its Lua effects.
pub fn game_def(project: &Project, registry: &Registry) -> CoreResult<Arc<GameDef>> {
    let state = State::load(&project.db().conn())?;
    Ok(Arc::new(
        GameDef::from_state(&state)
            .map_err(engine)?
            .with_scripts(registry),
    ))
}

impl Bench {
    pub fn start(project: &Project, registry: &Registry, setup: BenchSetup) -> CoreResult<Bench> {
        let def = game_def(project, registry)?;
        let seed = setup.seed.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(1)
        });
        let game = Game::new(
            def,
            MatchSetup {
                seed,
                decks: setup.decks,
                first_player: setup.first_player,
                developer_mode: setup.developer,
            },
        )
        .map_err(engine)?;
        Ok(Bench {
            project_id: project.summary().id.clone(),
            game,
        })
    }

    /// Start again with the same decks and seed, on the project as it is now
    /// (so edited cards and effects are picked up).
    pub fn restart(&mut self, project: &Project, registry: &Registry) -> CoreResult<()> {
        let def = game_def(project, registry)?;
        self.game = Game::new(def, self.game.record().setup.clone()).map_err(engine)?;
        Ok(())
    }

    pub fn view(&self, viewer: Viewer, error: Option<String>) -> CoreResult<BenchView> {
        let record = self.game.record();
        Ok(BenchView {
            view: self.game.view(viewer).map_err(engine)?,
            seed: record.setup.seed,
            decks: record.setup.decks.clone(),
            commands: record.commands.len(),
            error,
            to_act: self.to_act(),
        })
    }

    /// Run a command for a player. A refused command is reported in the
    /// view's `error`, not as a failure, so the screen always stays current.
    pub fn apply(
        &mut self,
        player: usize,
        command: Command,
        viewer: Viewer,
    ) -> CoreResult<BenchView> {
        let error = self
            .game
            .apply(player, command)
            .err()
            .map(|e| e.to_string());
        self.view(viewer, error)
    }

    pub fn to_act(&self) -> usize {
        let s = self.game.state();
        s.choice
            .as_ref()
            .map(|c| c.player)
            .or(s.priority.as_ref().map(|p| p.player))
            .unwrap_or(s.active_player)
    }

    pub fn game(&self) -> &Game {
        &self.game
    }
}
