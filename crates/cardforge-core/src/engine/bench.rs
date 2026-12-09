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
    /// Who sits in each seat (names); empty for "Player 1", "Player 2".
    #[serde(default)]
    pub seats: Vec<super::Seat>,
    /// Ask at every response window even if the rules auto-pass.
    #[serde(default)]
    pub always_ask: bool,
    /// Each player's leader card id (games with a leader rule).
    #[serde(default)]
    pub leaders: Vec<Option<String>>,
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
                seats: setup.seats,
                always_ask: setup.always_ask,
                leaders: setup.leaders,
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
        self.apply_at(player, command, viewer, None)
    }

    /// Like `apply`, refusing a command chosen on an older view (`version`).
    pub fn apply_at(
        &mut self,
        player: usize,
        command: Command,
        viewer: Viewer,
        version: Option<usize>,
    ) -> CoreResult<BenchView> {
        let error = self
            .game
            .apply_at(player, command, version)
            .err()
            .map(|e| e.to_string());
        self.view(viewer, error)
    }

    /// Where a project's game table match is saved after every command.
    pub fn saved_path(project: &Project) -> std::path::PathBuf {
        project.root().join("matches").join("table.json")
    }

    /// Save the match record (setup and commands) so the match can be
    /// resumed after a crash or restart.
    pub fn save_record(&self, project: &Project) -> CoreResult<()> {
        let path = Self::saved_path(project);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| CoreError::Other(format!("cannot save the match: {e}")))?;
        }
        crate::fsutil::write_json_atomic(&path, self.game.record())
    }

    /// Forget the saved match (it ended or a new one starts).
    pub fn clear_saved(project: &Project) {
        let _ = std::fs::remove_file(Self::saved_path(project));
    }

    /// Whether a saved match exists, and how many commands it has.
    pub fn saved(project: &Project) -> Option<usize> {
        let path = Self::saved_path(project);
        crate::fsutil::read_json::<super::MatchRecord>(&path)
            .ok()
            .map(|r| r.commands.len())
    }

    /// Replay the saved match on the project as it is now. Fails if the
    /// cards or rules changed so that the match plays out differently.
    pub fn resume(project: &Project, registry: &Registry) -> CoreResult<Bench> {
        let record: super::MatchRecord = crate::fsutil::read_json(&Self::saved_path(project))?;
        let def = game_def(project, registry)?;
        let game = Game::replay(def, &record).map_err(|e| {
            CoreError::Other(format!(
                "the saved match cannot be resumed because the game changed since it was played ({e})"
            ))
        })?;
        Ok(Bench {
            project_id: project.summary().id.clone(),
            game,
        })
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
