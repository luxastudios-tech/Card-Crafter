//! The effect test bench: one developer (hotseat) match on the open
//! project's rules and cards, with Lua effects loaded. The app keeps one
//! bench per open project; the game table (Phase 7) will use the same
//! engine commands.

use super::ai::{AiLevel, AiPlayer};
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
    /// Computer players, one per seat the computer plays.
    ai: Vec<AiPlayer>,
    /// The computer's last move and why, for the screen.
    ai_note: Option<String>,
    /// The other moves the computer weighed for its last move.
    ai_weighed: Vec<String>,
    /// How long the screen should wait before the computer's next move, so
    /// its pace feels like a person's (short after making mana, longer
    /// after playing a card).
    ai_pause_ms: Option<u32>,
    /// Commands the computer sent in a row this turn (a guard against a
    /// computer that never ends its turn).
    ai_streak: (u32, usize),
}

/// Most commands the computer may send in one turn before it is made to
/// end the turn.
const AI_MAX_PER_TURN: usize = 120;

/// One decision for the computer, taken out of the bench so the thinking
/// can run without holding the match (the app keeps answering meanwhile).
#[derive(Clone)]
pub struct AiJob {
    ai: AiPlayer,
    def: Arc<GameDef>,
    state: super::MatchState,
    version: usize,
}

/// What the computer decided, ready to send back to the bench.
pub struct AiDecision {
    player: usize,
    version: usize,
    command: Command,
    reason: String,
    weighed: Vec<(Command, f64)>,
}

impl AiJob {
    /// Think. Takes from a moment to several seconds depending on the level.
    pub fn run(&self) -> AiDecision {
        let (command, reason, weighed) = match self.ai.choose_in(&self.def, &self.state) {
            Some(m) => (m.command, m.reason, m.weighed),
            None => (Command::Pass, "nothing to do".into(), vec![]),
        };
        AiDecision {
            player: self.ai.player,
            version: self.version,
            command,
            reason,
            weighed,
        }
    }
}

/// One computer seat as the screen sees it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSeat {
    pub player: usize,
    pub level: AiLevel,
    /// What the computer read from the rules before the match.
    pub study: Vec<String>,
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
    /// Seats the computer plays.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ai: Vec<AiSeat>,
    /// The computer must act now: the screen asks it to (`ai step`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ai_to_act: bool,
    /// The computer's last move, in words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai_note: Option<String>,
    /// Developer view only (it can name cards in the computer's hand): the
    /// other moves the computer weighed for its last move and how much
    /// worse each looked, such as "end turn (-0.8)".
    pub ai_weighed: Vec<String>,
    /// How long to wait before asking for the computer's next move.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai_pause_ms: Option<u32>,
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
        Ok(Bench::with_game(project, game))
    }

    fn with_game(project: &Project, game: Game) -> Bench {
        let mut b = Bench {
            project_id: project.summary().id.clone(),
            game,
            ai: vec![],
            ai_note: None,
            ai_weighed: vec![],
            ai_pause_ms: None,
            ai_streak: (0, 0),
        };
        b.study();
        b
    }

    /// Set up the computer players named in the seats (reading the rules
    /// and the decks of this match).
    fn study(&mut self) {
        let setup = &self.game.record().setup;
        let def = self.game.def();
        self.ai = setup
            .seats
            .iter()
            .enumerate()
            .filter_map(|(p, seat)| seat.ai.map(|level| AiPlayer::new(def, p, level, &setup.decks)))
            .filter(|a| a.player < setup.decks.len())
            .collect();
        self.ai_note = None;
        self.ai_weighed.clear();
        self.ai_pause_ms = None;
        self.ai_streak = (0, 0);
    }

    /// The computer player who must act now, if any.
    fn ai_to_act(&self) -> Option<&AiPlayer> {
        self.ai.iter().find(|a| a.to_act(self.game.state()))
    }

    /// The computer's next decision, to run with [`AiJob::run`] (outside
    /// any lock) and send back with [`Bench::ai_apply`]. `None` when no
    /// computer player has to act.
    pub fn ai_job(&self) -> Option<AiJob> {
        let ai = self.ai_to_act()?.clone();
        Some(AiJob {
            ai,
            def: self.game.def_arc(),
            state: self.game.state().clone(),
            version: self.game.record().commands.len(),
        })
    }

    /// Send the computer's decision. A decision made on an older match is
    /// dropped (the view is returned unchanged). If the engine refuses it,
    /// the computer falls back to passing, ending the turn or the first
    /// allowed answer, so a match never gets stuck on the computer.
    pub fn ai_apply(&mut self, d: AiDecision, viewer: Viewer) -> CoreResult<BenchView> {
        if d.version != self.game.record().commands.len() {
            return self.view(viewer, None);
        }
        let s = self.game.state();
        let turn = s.turn as usize;
        if self.ai_streak.1 != turn {
            self.ai_streak = (0, turn);
        }
        self.ai_streak.0 += 1;
        let mut tries = vec![(d.command.clone(), d.reason.clone())];
        if self.ai_streak.0 as usize > AI_MAX_PER_TURN {
            tries.insert(0, (Command::EndTurn, "has acted enough this turn".into()));
        }
        let choice_min = s.choice.as_ref().map(|c| c.min as usize);
        if let Some(min) = choice_min {
            tries.push((Command::Choose { options: (0..min).collect() }, "first allowed answer".into()));
        }
        tries.push((Command::Pass, "passes".into()));
        tries.push((Command::EndTurn, "ends the turn".into()));
        tries.push((Command::NextPhase, "moves on".into()));
        let weighed: Vec<String> = d
            .weighed
            .iter()
            .map(|(c, v)| format!("{} ({:+.1})", describe_command(self.game.def(), self.game.state(), c), v))
            .collect();
        for (cmd, why) in tries {
            let what = describe_command(self.game.def(), self.game.state(), &cmd);
            let mana = matches!(&cmd, Command::Activate { ability, .. }
                if self.ai.iter().any(|a| a.is_mana_ability(ability)));
            if self.game.apply(d.player, cmd.clone()).is_ok() {
                self.ai_pause_ms = Some(pause_after(&cmd, mana, self.game.record().commands.len()));
                self.ai_note = Some(format!("Player {}: {} ({})", d.player + 1, what, why));
                self.ai_weighed = if cmd == d.command { weighed } else { vec![] };
                return self.view(viewer, None);
            }
        }
        // Nothing worked: the computer concedes rather than hold the match.
        let _ = self.game.apply(d.player, Command::Concede);
        self.ai_note = Some(format!("Player {} had no move it could make and conceded.", d.player + 1));
        self.view(viewer, None)
    }

    /// How long the screen waits before the computer's next move. After its
    /// own move: the pause that suits that move. After a person's move it
    /// "reads" the table first, a little longer when its turn has just
    /// begun, like a person planning their turn.
    fn pause_now(&self) -> Option<u32> {
        let Some(last) = self.game.record().commands.last() else {
            return Some(1_300);
        };
        if self.ai.iter().any(|a| a.player == last.player) {
            return self.ai_pause_ms;
        }
        Some(match last.command {
            Command::EndTurn => 1_300,
            _ => 900,
        })
    }

    /// Think and act once, in place (tests and simple callers).
    pub fn ai_step(&mut self, viewer: Viewer) -> CoreResult<BenchView> {
        match self.ai_job() {
            Some(job) => {
                let d = job.run();
                self.ai_apply(d, viewer)
            }
            None => self.view(viewer, None),
        }
    }

    /// Start again with the same decks and seed, on the project as it is now
    /// (so edited cards and effects are picked up).
    pub fn restart(&mut self, project: &Project, registry: &Registry) -> CoreResult<()> {
        let def = game_def(project, registry)?;
        self.game = Game::new(def, self.game.record().setup.clone()).map_err(engine)?;
        self.study();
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
            ai: self
                .ai
                .iter()
                .map(|a| AiSeat {
                    player: a.player,
                    level: a.level,
                    study: a.profile.summary.clone(),
                })
                .collect(),
            ai_to_act: self.ai_to_act().is_some(),
            ai_note: self.ai_note.clone(),
            ai_weighed: if viewer == Viewer::Developer { self.ai_weighed.clone() } else { vec![] },
            ai_pause_ms: self.pause_now(),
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
        Ok(Bench::with_game(project, game))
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

/// A command in a few words, for the computer's note.
fn describe_command(def: &GameDef, s: &super::MatchState, c: &Command) -> String {
    let name = |id: &u32| {
        s.instances
            .get(id)
            .map(|i| def.card_name(&i.card_id))
            .unwrap_or_else(|| format!("card #{id}"))
    };
    match c {
        Command::NextPhase => "next phase".into(),
        Command::EndTurn => "end turn".into(),
        Command::PlayCard { instance, face_down, .. } => {
            if *face_down {
                "played a card face down".into()
            } else {
                format!("played {}", name(instance))
            }
        }
        Command::Activate { instance, ability, .. } => {
            let ability = s
                .instances
                .get(instance)
                .and_then(|i| {
                    super::values::abilities(def, i)
                        .into_iter()
                        .find(|h| &h.ability.id == ability)
                        .map(|h| h.ability.name)
                })
                .unwrap_or_default();
            if ability.is_empty() {
                format!("used {}", name(instance))
            } else {
                format!("used {}: {}", name(instance), ability)
            }
        }
        Command::Pass => "pass".into(),
        Command::DrawCard => "drew a card".into(),
        Command::Reveal { .. } => "turned a card face up".into(),
        Command::Choose { .. } => "made a choice".into(),
        Command::Discard { .. } => "discarded a card".into(),
        Command::Concede => "conceded".into(),
        _ => "acted".into(),
    }
}

/// A person-like pause after the computer's move (milliseconds), so the
/// table can be followed: quick for making mana or passing, longer after
/// playing a card or attacking. Varies a little from move to move.
fn pause_after(c: &Command, mana: bool, n: usize) -> u32 {
    let base: u32 = match c {
        Command::Activate { .. } if mana => 350,
        Command::Pass | Command::DrawCard => 450,
        Command::NextPhase => 500,
        Command::EndTurn => 800,
        Command::PlayCard { .. } => 1_100,
        Command::Activate { .. } => 950,
        Command::Choose { .. } => 750,
        _ => 650,
    };
    // A steady wobble of up to a quarter either way.
    let wobble = ((n as u64).wrapping_mul(2_654_435_761) % 51) as u32; // 0..=50
    base * (75 + wobble) / 100
}
