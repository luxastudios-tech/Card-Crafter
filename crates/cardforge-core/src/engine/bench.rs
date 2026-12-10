//! The effect test bench: one developer (hotseat) match on the open
//! project's rules and cards, with Lua effects loaded. The app keeps one
//! bench per open project; the game table (Phase 7) will use the same
//! engine commands.

use super::{
    Command, EngineError, Game, GameDef, MatchRecord, MatchSetup, MatchView, RecordedCommand,
    Viewer,
};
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
    /// Log length at the start (first entry) and after each accepted command,
    /// so each step of the history can be named by its log lines.
    marks: Vec<u32>,
    /// Commands taken back with Undo, the next one to redo last.
    redo: Vec<RecordedCommand>,
    /// A copy of the match at an earlier step, for looking back.
    past: Option<Game>,
}

/// One accepted command in the match history.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryStep {
    pub player: usize,
    /// The command's type, such as `playCard` or `endTurn`.
    pub kind: String,
    /// The log's length after this command; its log lines are the ones after
    /// the previous step's `log_end`.
    pub log_end: u32,
}

/// The test bench's tools: the history for undo and looking back.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchTools {
    /// Log length before the first command (the start of the match).
    pub start_log: u32,
    pub history: Vec<HistoryStep>,
    /// How many undone commands Redo can play again.
    pub redo: usize,
    /// When looking back: the step shown (commands played so far); the
    /// match itself is still at the end of the history.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
}

/// A saved replay of a test bench match.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayFile {
    pub format: u32,
    pub name: String,
    pub saved_at: String,
    pub record: MatchRecord,
}

/// A saved replay in the list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaySummary {
    /// File name in the project's `matches/replays/` folder.
    pub file: String,
    pub name: String,
    pub saved_at: String,
    pub commands: usize,
    pub seed: u64,
}

const REPLAY_FORMAT: u32 = 1;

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
    /// Undo and history (test bench only; the game table leaves it out).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<BenchTools>,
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
        Ok(Bench::wrap(project, game))
    }

    fn wrap(project: &Project, game: Game) -> Bench {
        let mut b = Bench {
            project_id: project.summary().id.clone(),
            game,
            marks: vec![],
            redo: vec![],
            past: None,
        };
        b.marks = vec![b.log_len(); b.game.record().commands.len() + 1];
        b
    }

    fn log_len(&self) -> u32 {
        self.game.state().log.len() as u32
    }

    /// Start again with the same decks and seed, on the project as it is now
    /// (so edited cards and effects are picked up).
    pub fn restart(&mut self, project: &Project, registry: &Registry) -> CoreResult<()> {
        let def = game_def(project, registry)?;
        self.game = Game::new(def, self.game.record().setup.clone()).map_err(engine)?;
        self.marks = vec![self.log_len()];
        self.redo.clear();
        self.past = None;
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
            tools: None,
        })
    }

    /// The view with the test bench's tools (history, redo).
    pub fn tools_view(&self, viewer: Viewer, error: Option<String>) -> CoreResult<BenchView> {
        let mut v = self.view(viewer, error)?;
        v.tools = Some(self.history());
        Ok(v)
    }

    /// The tools for the live match.
    pub fn history(&self) -> BenchTools {
        self.tools(None)
    }

    fn tools(&self, step: Option<usize>) -> BenchTools {
        let commands = &self.game.record().commands;
        BenchTools {
            start_log: self.marks.first().copied().unwrap_or(0),
            history: commands
                .iter()
                .enumerate()
                .map(|(i, c)| HistoryStep {
                    player: c.player,
                    kind: command_kind(&c.command),
                    log_end: self.marks.get(i + 1).copied().unwrap_or(0),
                })
                .collect(),
            redo: self.redo.len(),
            step,
        }
    }

    /// A match on the same rules and cards with only the first `n` commands.
    fn rebuilt(&self, n: usize) -> CoreResult<(Game, Vec<u32>)> {
        let record = self.game.record();
        let mut g = Game::new(self.game.shared_def(), record.setup.clone()).map_err(engine)?;
        let mut marks = vec![g.state().log.len() as u32];
        for c in record.commands.iter().take(n) {
            g.apply(c.player, c.command.clone()).map_err(engine)?;
            marks.push(g.state().log.len() as u32);
        }
        Ok((g, marks))
    }

    /// Take back the last `steps` commands. They can be played again with
    /// `redo` until another command is sent.
    pub fn undo(&mut self, steps: usize) -> CoreResult<()> {
        let len = self.game.record().commands.len();
        let steps = steps.min(len);
        if steps == 0 {
            return Ok(());
        }
        let (game, marks) = self.rebuilt(len - steps)?;
        let removed = self.game.record().commands[len - steps..].to_vec();
        self.redo.extend(removed.into_iter().rev());
        self.game = game;
        self.marks = marks;
        self.past = None;
        Ok(())
    }

    /// Play the last undone command again. Fails (and forgets the undone
    /// commands) if it is refused, which cannot happen on an unchanged match.
    pub fn redo(&mut self) -> CoreResult<()> {
        let Some(c) = self.redo.pop() else {
            return Ok(());
        };
        if let Err(e) = self.game.apply(c.player, c.command) {
            self.redo.clear();
            return Err(engine(e));
        }
        self.marks.push(self.log_len());
        self.past = None;
        Ok(())
    }

    /// The match as it was after the first `step` commands, with the tools;
    /// at or past the end, the live match.
    pub fn view_at(&mut self, step: usize, viewer: Viewer) -> CoreResult<BenchView> {
        let len = self.game.record().commands.len();
        if step >= len {
            self.past = None;
            return self.tools_view(viewer, None);
        }
        let commands = &self.game.record().commands;
        let reuse = matches!(&self.past, Some(p) if p.record().commands.len() <= step);
        if !reuse {
            self.past = Some(self.rebuilt(0)?.0);
        }
        let past = self.past.as_mut().expect("set above");
        for c in &commands[past.record().commands.len()..step] {
            past.apply(c.player, c.command.clone()).map_err(engine)?;
        }
        let view = past.view(viewer).map_err(engine)?;
        let to_act = to_act(past);
        let record = self.game.record();
        Ok(BenchView {
            view,
            seed: record.setup.seed,
            decks: record.setup.decks.clone(),
            commands: step,
            error: None,
            to_act,
            tools: Some(self.tools(Some(step))),
        })
    }

    /// Where a project's saved test bench replays are kept.
    pub fn replays_dir(project: &Project) -> std::path::PathBuf {
        project.root().join("matches").join("replays")
    }

    /// Save the match so far as a replay. Returns its file name.
    pub fn save_replay(&self, project: &Project, name: &str) -> CoreResult<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::Validation("give the replay a name".into()));
        }
        let dir = Self::replays_dir(project);
        std::fs::create_dir_all(&dir)
            .map_err(|e| CoreError::Other(format!("cannot save the replay: {e}")))?;
        let file = format!("{}.json", crate::fsutil::now_stamp());
        let replay = ReplayFile {
            format: REPLAY_FORMAT,
            name: name.chars().take(80).collect(),
            saved_at: crate::fsutil::now_iso(),
            record: self.game.record().clone(),
        };
        crate::fsutil::write_json_atomic(&dir.join(&file), &replay)?;
        Ok(file)
    }

    /// The project's saved replays, newest first. Unreadable files are left out.
    pub fn list_replays(project: &Project) -> Vec<ReplaySummary> {
        let Ok(entries) = std::fs::read_dir(Self::replays_dir(project)) else {
            return vec![];
        };
        let mut out: Vec<ReplaySummary> = entries
            .flatten()
            .filter_map(|e| {
                let file = e.file_name().to_string_lossy().to_string();
                replay_path(project, &file).ok()?;
                let r: ReplayFile = crate::fsutil::read_json(&e.path()).ok()?;
                Some(ReplaySummary {
                    file,
                    name: r.name,
                    saved_at: r.saved_at,
                    commands: r.record.commands.len(),
                    seed: r.record.setup.seed,
                })
            })
            .collect();
        out.sort_by(|a, b| b.file.cmp(&a.file));
        out
    }

    pub fn delete_replay(project: &Project, file: &str) -> CoreResult<()> {
        let path = replay_path(project, file)?;
        std::fs::remove_file(path)
            .map_err(|e| CoreError::Other(format!("cannot delete the replay: {e}")))
    }

    /// Open a saved replay as the bench match, on the project as it is now.
    /// If the game changed so that a command is refused, the match stops
    /// before it and the second value says where and why.
    pub fn open_replay(
        project: &Project,
        registry: &Registry,
        file: &str,
    ) -> CoreResult<(Bench, Option<String>)> {
        let replay: ReplayFile = crate::fsutil::read_json(&replay_path(project, file)?)?;
        let def = game_def(project, registry)?;
        let mut game = Game::new(def, replay.record.setup.clone()).map_err(|e| {
            CoreError::Other(format!(
                "the replay cannot start because the game changed since it was saved ({e})"
            ))
        })?;
        let mut marks = vec![game.state().log.len() as u32];
        let mut stopped = None;
        let total = replay.record.commands.len();
        for (i, c) in replay.record.commands.into_iter().enumerate() {
            if let Err(e) = game.apply(c.player, c.command) {
                stopped = Some(format!(
                    "The replay stops after step {i} of {total}: step {} is refused now ({e}). The cards or rules changed since it was saved.",
                    i + 1
                ));
                break;
            }
            marks.push(game.state().log.len() as u32);
        }
        let mut b = Bench::wrap(project, game);
        b.marks = marks;
        Ok((b, stopped))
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
        if error.is_none() {
            self.marks.push(self.log_len());
            self.redo.clear();
            self.past = None;
        }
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
        Ok(Bench::wrap(project, game))
    }

    pub fn to_act(&self) -> usize {
        to_act(&self.game)
    }

    pub fn game(&self) -> &Game {
        &self.game
    }
}

/// A command's type name, such as `playCard`.
fn command_kind(c: &Command) -> String {
    match serde_json::to_value(c) {
        Ok(serde_json::Value::Object(m)) => m
            .get("type")
            .and_then(|t| t.as_str())
            .unwrap_or("command")
            .to_string(),
        Ok(serde_json::Value::String(s)) => s,
        _ => "command".into(),
    }
}

/// The path of a replay file, refusing anything but a plain `name.json`
/// in the replays folder.
fn replay_path(project: &Project, file: &str) -> CoreResult<std::path::PathBuf> {
    let ok = file.ends_with(".json")
        && file.len() <= 80
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        && !file.starts_with('.');
    if !ok {
        return Err(CoreError::Validation(format!("not a replay file: {file}")));
    }
    Ok(Bench::replays_dir(project).join(file))
}

/// The player who must act now in `game`.
fn to_act(game: &Game) -> usize {
    let s = game.state();
    s.choice
        .as_ref()
        .map(|c| c.player)
        .or(s.priority.as_ref().map(|p| p.player))
        .unwrap_or(s.active_player)
}
