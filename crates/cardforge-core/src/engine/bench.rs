//! The effect test bench: one developer (hotseat) match on the open
//! project's rules and cards, with Lua effects loaded. The app keeps one
//! bench per open project; the game table (Phase 7) will use the same
//! engine commands.

use super::ai::{AiLevel, AiPlayer};
use super::{
    Command, EngineError, Game, GameDef, MatchRecord, MatchSetup, MatchView, RecordedCommand,
    Viewer,
};
use crate::error::{CoreError, CoreResult};
use crate::extensions::Registry;
use crate::project::Project;
use crate::setup::hub::Backing;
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
    /// Each player's secondary deck (games with a secondary deck rule):
    /// card ids, one entry per copy.
    #[serde(default)]
    pub secondary: Vec<Vec<String>>,
    /// A creator-made computer opponent (AI Opponents) for each seat, by
    /// id; `None` keeps the seat as given. The opponent is copied into the
    /// seat, with its handicap, and its deck when it always uses one.
    #[serde(default)]
    pub opponents: Vec<Option<String>>,
    /// Start from this scenario's board (by id) instead of a fresh deal. A
    /// deck the scenario names takes the place of the one in `decks`.
    #[serde(default)]
    pub scenario: Option<String>,
    /// The decks in `decks` stay, whatever decks the scenario names.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_decks: bool,
    /// The format of the game to play (`GameRules::formats`); none: the
    /// main one.
    #[serde(default)]
    pub format: Option<String>,
    /// What the table looks like in this match (a campaign's or an event's
    /// own background); empty: the game's table. Presentation only.
    #[serde(default, skip_serializing_if = "Backing::is_default")]
    pub background: Backing,
}

/// Copy the chosen scenario into the match, and use the decks it names.
fn set_board(
    project: &Project,
    setup: &mut BenchSetup,
) -> CoreResult<Option<Box<crate::setup::scenario::ScenarioSnapshot>>> {
    use crate::setup::{get_item, model::SetupKind, scenario};
    let Some(id) = setup.scenario.clone() else {
        return Ok(None);
    };
    let item = get_item(&project.db().conn(), SetupKind::Scenario, &id)?
        .ok_or_else(|| CoreError::NotFound("that scenario no longer exists".into()))?;
    let mut data: scenario::ScenarioData = serde_json::from_value(item.data).map_err(|e| {
        CoreError::Validation(format!("scenario \"{}\" could not be read: {e}", item.name))
    })?;
    if setup.keep_decks {
        // Only its board: a battle is won as any match is.
        data.puzzle = None;
        data.tutorial = None;
    }
    let snapshot = scenario::ScenarioSnapshot {
        id: item.id,
        name: item.name,
        data,
    };
    use_board(project, setup, &snapshot)?;
    Ok(Some(Box::new(snapshot)))
}

/// Give each player the deck the board asks for.
pub(crate) fn use_board(
    project: &Project,
    setup: &mut BenchSetup,
    board: &crate::setup::scenario::ScenarioSnapshot,
) -> CoreResult<()> {
    // A match against a boss has a seat for each deck, whatever the rules say.
    if setup.decks.len() < 2 || !fights_boss(project, setup)? {
        setup.decks.resize(project_players(project)?, vec![]);
    }
    let d = &board.data;
    let deck_zone = deck_zone(project)?;
    for (p, given) in setup.decks.iter_mut().enumerate() {
        let wanted = (d.players.get(p))
            .and_then(|x| x.deck_id.as_ref())
            .filter(|_| !setup.keep_decks);
        if let Some(id) = wanted {
            let deck = crate::decks::get(project.db(), id).map_err(|_| {
                CoreError::Validation(format!(
                    "scenario \"{}\" gives player {} a deck that no longer exists; pick another in the scenario",
                    board.name,
                    p + 1
                ))
            })?;
            *given = deck.card_ids();
            if setup.leaders.len() <= p {
                setup.leaders.resize(p + 1, None);
            }
            setup.leaders[p] = deck.leader_id.clone();
        } else if d
            .cards
            .iter()
            .any(|c| c.player == p && Some(&c.zone) == deck_zone.as_ref())
        {
            given.clear();
        }
    }
    if setup.leaders.iter().all(Option::is_none) {
        setup.leaders.clear();
    }
    Ok(())
}

fn project_rules(project: &Project) -> CoreResult<crate::setup::model::GameRules> {
    Ok(crate::setup::load_rules_row(&project.db().conn())?.unwrap_or_default())
}

fn project_players(project: &Project) -> CoreResult<usize> {
    Ok(project_rules(project)?.players as usize)
}

/// Whether one of the chosen computer opponents is a boss.
fn fights_boss(project: &Project, setup: &BenchSetup) -> CoreResult<bool> {
    use crate::setup::{get_item, model::SetupKind};
    for id in setup.opponents.iter().flatten() {
        let item = get_item(&project.db().conn(), SetupKind::AiOpponent, id)?;
        if item.is_some_and(|i| i.data.get("boss").is_some_and(|b| !b.is_null())) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn deck_zone(project: &Project) -> CoreResult<Option<String>> {
    Ok(project_rules(project)?
        .zones
        .iter()
        .find(|z| z.role == crate::setup::model::ZoneRole::Deck)
        .map(|z| z.id.clone()))
}

/// Put the chosen computer opponents into the seats: a copy of each, its
/// handicap, and its deck when it always plays the same one.
fn seat_opponents(project: &Project, setup: &mut BenchSetup) -> CoreResult<()> {
    use crate::setup::opponents::{DeckChoice, OpponentSnapshot};
    use crate::setup::{get_item, model::SetupKind};
    for (p, id) in setup.opponents.clone().into_iter().enumerate() {
        let Some(id) = id else { continue };
        if p >= setup.decks.len() {
            return Err(CoreError::Validation(format!(
                "there is no player {}",
                p + 1
            )));
        }
        let item = get_item(&project.db().conn(), SetupKind::AiOpponent, &id)?
            .ok_or_else(|| CoreError::NotFound("that computer opponent no longer exists".into()))?;
        let data: crate::setup::opponents::AiOpponentData =
            serde_json::from_value(item.data.clone()).map_err(|e| {
                CoreError::Validation(format!(
                    "computer opponent \"{}\" could not be read: {e}",
                    item.name
                ))
            })?;
        let mut prints = None;
        if let DeckChoice::Always { deck_id } = &data.deck {
            let deck = crate::decks::get(project.db(), deck_id).map_err(|_| {
                CoreError::Validation(format!(
                    "computer opponent \"{}\" always plays a deck that no longer exists; pick another in AI Opponents",
                    item.name
                ))
            })?;
            // In a real match the opponent keeps to the format's decks too.
            if deck.format_id != setup.format && !setup.developer {
                return Err(CoreError::Validation(format!(
                    "computer opponent \"{}\" always plays a deck built for another format; pick another opponent or format",
                    item.name
                )));
            }
            setup.decks[p] = deck.card_ids();
            prints = Some(deck.prints.clone());
            if setup.leaders.len() <= p {
                setup.leaders.resize(p + 1, None);
            }
            setup.leaders[p] = deck.leader_id.clone();
            if setup.leaders.iter().all(Option::is_none) {
                setup.leaders.clear();
            }
        }
        if setup.seats.len() <= p {
            setup
                .seats
                .resize(setup.decks.len().max(p + 1), super::Seat::default());
        }
        let seat = &mut setup.seats[p];
        if let Some(prints) = prints {
            seat.prints = prints;
        }
        if seat.name.is_empty() {
            seat.name = item.name.clone();
        }
        seat.ai = Some(data.base.into());
        seat.handicap = (!data.handicap.is_empty()).then(|| data.handicap.clone());
        seat.opponent = Some(OpponentSnapshot {
            id: item.id.clone(),
            name: item.name.clone(),
            data,
        });
    }
    Ok(())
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
    /// Log length at the start (first entry) and after each accepted command,
    /// so each step of the history can be named by its log lines.
    marks: Vec<u32>,
    /// Commands taken back with Undo, the next one to redo last.
    redo: Vec<RecordedCommand>,
    /// A copy of the match at an earlier step, for looking back.
    past: Option<Game>,
    /// Creator-made opponents' talk lines: who listens, and what was said.
    talkers: Vec<super::talk::Talker>,
    talk: Vec<super::talk::TalkLine>,
    /// The computer's moves and why, for the loss report.
    ai_moves: Vec<super::report::AiMoveNote>,
    /// Why the computer lost, once a developer match it lost is over.
    report: Option<super::report::LossReport>,
    /// Work out loss reports (off for background checks).
    reports: bool,
    /// Playtest notes pinned to steps of this match, in step order.
    notes: Vec<MatchNote>,
    /// The replay the notes are kept in, and whether it was made only to
    /// keep them (then it goes when the last note does).
    notes_file: Option<(String, bool)>,
    /// How far the tutorial being played is, when the match is one.
    tutorial: Option<super::tutorial::Run>,
}

/// Most talk lines a view carries (the latest).
const TALK_IN_VIEW: usize = 40;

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
    /// A tutorial says what it does.
    told: Option<Command>,
}

/// What the computer decided, ready to send back to the bench.
pub struct AiDecision {
    player: usize,
    version: usize,
    command: Command,
    reason: String,
    weighed: Vec<(Command, f64)>,
}

impl AiDecision {
    /// Who decided, on which version of the match, what, and why.
    pub(crate) fn into_parts(self) -> (usize, usize, Command, String) {
        (self.player, self.version, self.command, self.reason)
    }
}

impl AiJob {
    pub(crate) fn for_player(ai: AiPlayer, game: &Game) -> AiJob {
        AiJob {
            ai,
            def: game.def_arc(),
            state: game.state().clone(),
            version: game.record().commands.len(),
            told: None,
        }
    }

    /// Think. Takes from a moment to several seconds depending on the level.
    pub fn run(&self) -> AiDecision {
        let (command, reason, weighed) = match &self.told {
            Some(c) => (c.clone(), "as the tutorial says".into(), vec![]),
            None => match self.ai.choose_in(&self.def, &self.state) {
                Some(m) => (m.command, m.reason, m.weighed),
                None => (Command::Pass, "nothing to do".into(), vec![]),
            },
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
    /// The creator-made opponent's name, when one plays the seat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What the computer read from the rules before the match.
    pub study: Vec<String>,
    /// Its staged goals now: on track, behind, met (creator-made opponents).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub stages: Vec<String>,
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

/// A playtest note, pinned to a step of a match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchNote {
    pub id: u32,
    /// Commands played when it was written.
    pub step: usize,
    /// The turn it was then, to name the note by.
    pub turn: u32,
    pub text: String,
}

/// Longest playtest note, in characters.
pub const MAX_NOTE: usize = 2_000;
/// Most notes on one match.
pub const MAX_NOTES: usize = 500;

/// A saved replay of a test bench match.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayFile {
    pub format: u32,
    pub name: String,
    pub saved_at: String,
    /// Playtest notes, in step order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<MatchNote>,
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
    /// How many playtest notes it carries.
    #[serde(skip_serializing_if = "is_zero")]
    pub notes: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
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
    /// The format the match is played in; none: the main one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// The match's own table background; empty: the game's table.
    #[serde(skip_serializing_if = "Backing::is_default")]
    pub background: Backing,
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
    /// What creator-made opponents said (talk lines), oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub ai_talk: Vec<super::talk::TalkLine>,
    /// Developer matches only: why the computer lost, once it has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai_report: Option<super::report::LossReport>,
    /// Playtest notes on this match, in step order.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub notes: Vec<MatchNote>,
    /// The puzzle being played, when the match is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub puzzle: Option<super::puzzle::PuzzleView>,
    /// The tutorial being played, when the match is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tutorial: Option<super::tutorial::TutorialView>,
    /// A developer match on this tutorial's board: its moves can become steps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub records_tutorial: Option<String>,
    /// Developer view only: what the player who must act can do now, to
    /// highlight it (a player's own view has it in `view.actions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hints: Option<super::actions::Actions>,
    /// Undo and history (test bench only; the game table leaves it out).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<BenchTools>,
}

fn engine(e: EngineError) -> CoreError {
    CoreError::Validation(e.to_string())
}

/// The game definition for the open project as one of its formats plays
/// it, with its Lua effects.
pub fn game_def(
    project: &Project,
    registry: &Registry,
    format: Option<&str>,
) -> CoreResult<Arc<GameDef>> {
    let mut state = State::load(&project.db().conn())?;
    state.rules.use_format(format)?;
    Ok(Arc::new(
        GameDef::from_state(&state)
            .map_err(engine)?
            .with_scripts(registry),
    ))
}

impl Bench {
    pub fn start(project: &Project, registry: &Registry, setup: BenchSetup) -> CoreResult<Bench> {
        let def = game_def(project, registry, setup.format.as_deref())?;
        let game = Game::new(def, match_setup(project, setup)?).map_err(engine)?;
        Ok(Bench::with_game(project, game))
    }

    /// Start the match a campaign, a run, a tournament or a tutorial set up,
    /// or go on with it when it is the one that was left. Refuses to end
    /// another match that is not over ([`CoreError::MatchWaiting`]); forget
    /// that one first with [`Bench::clear_saved`].
    pub fn start_or_go_on(
        project: &Project,
        registry: &Registry,
        setup: BenchSetup,
    ) -> CoreResult<Bench> {
        let seeded = setup.seed.is_some();
        if let Some(left) = Self::left(project) {
            let new = match_setup(project, setup.clone())?;
            let same = seeded
                && left.seed == new.seed
                && left.decks == new.decks
                && left.leaders == new.leaders
                && left.secondary == new.secondary;
            if !same {
                return Err(CoreError::MatchWaiting);
            }
            // After an update the match may not play out as it did; it is
            // then dealt again.
            if let Ok(b) = Self::resume(project, registry) {
                return Ok(b);
            }
        }
        Self::start(project, registry, setup)
    }

    /// The match that was left and can be gone on with. Puzzles and
    /// tutorials do not count: they start from the beginning anyway.
    fn left(project: &Project) -> Option<MatchSetup> {
        crate::fsutil::read_json::<MatchRecord>(&Self::saved_path(project))
            .ok()
            .filter(|r| !super::puzzle::is_puzzle(r) && !super::tutorial::is_tutorial(r))
            .map(|r| r.setup)
    }

    /// A bench for a match that belongs to no open screen (Quick check).
    pub(crate) fn detached(game: Game) -> Bench {
        let mut b = Bench {
            project_id: String::new(),
            game,
            ai: vec![],
            ai_note: None,
            ai_weighed: vec![],
            ai_pause_ms: None,
            ai_streak: (0, 0),
            marks: vec![],
            redo: vec![],
            past: None,
            talkers: vec![],
            talk: vec![],
            ai_moves: vec![],
            report: None,
            reports: true,
            notes: vec![],
            notes_file: None,
            tutorial: None,
        };
        b.tutorial = super::tutorial::Run::of(&b.game);
        b.marks = vec![b.log_len(); b.game.record().commands.len() + 1];
        b.study();
        b
    }
}

/// The match setup for a bench setup: the chosen opponents copied into
/// their seats, and the seed (from the clock when none is given).
pub(crate) fn match_setup(project: &Project, mut setup: BenchSetup) -> CoreResult<MatchSetup> {
    seat_opponents(project, &mut setup)?;
    let board = set_board(project, &mut setup)?;
    {
        let seed = setup.seed.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(1)
        });
        Ok(MatchSetup {
            board,
            seed,
            decks: setup.decks,
            first_player: setup.first_player,
            developer_mode: setup.developer,
            seats: setup.seats,
            always_ask: setup.always_ask,
            leaders: setup.leaders,
            secondary: setup.secondary,
            format: setup.format,
            background: setup.background,
        })
    }
}

impl Bench {
    fn with_game(project: &Project, game: Game) -> Bench {
        let mut b = Bench::detached(game);
        b.project_id = project.summary().id.clone();
        b
    }

    /// Set up the computer players named in the seats (reading the rules
    /// and the decks of this match).
    fn study(&mut self) {
        let setup = &self.game.record().setup;
        let cards = setup.cards_by_player();
        let def = self.game.def();
        self.ai = setup
            .seats
            .iter()
            .enumerate()
            .filter_map(|(p, seat)| match (&seat.opponent, seat.ai) {
                (Some(o), _) => Some(AiPlayer::with_opponent(def, p, o, &cards)),
                (None, Some(level)) => Some(AiPlayer::new(def, p, level, &cards)),
                (None, None) => None,
            })
            .filter(|a| a.player < setup.decks.len())
            .collect();
        self.ai_note = None;
        self.ai_weighed.clear();
        self.ai_pause_ms = None;
        self.ai_streak = (0, 0);
        self.listen();
    }

    /// Start the talk lines again from the beginning of the match.
    pub(crate) fn listen(&mut self) {
        let setup = &self.game.record().setup;
        let def = self.game.def();
        self.talkers = setup
            .seats
            .iter()
            .enumerate()
            .filter_map(|(p, seat)| {
                seat.opponent
                    .as_ref()
                    .and_then(|o| super::talk::Talker::new(def, p, o, setup.seed))
            })
            .collect();
        self.talk.clear();
        // Command by command, as it was heard live (at most one line each).
        let marks = self.marks.clone();
        for upto in marks {
            self.hear_upto(upto);
        }
        self.hear();
    }

    /// Let the opponents hear what just happened.
    fn hear(&mut self) {
        self.hear_upto(u32::MAX);
    }

    fn hear_upto(&mut self, upto: u32) {
        let def = self.game.def_arc();
        let s = self.game.state();
        for t in self.talkers.iter_mut() {
            if let Some(line) = t.hear(&def, s, upto) {
                self.talk.push(line);
            }
        }
    }

    /// Everything the opponents said so far.
    pub(crate) fn talk(&self) -> &[super::talk::TalkLine] {
        &self.talk
    }

    /// The computer player who must act now, if any.
    fn ai_to_act(&self) -> Option<&AiPlayer> {
        if self.tutorial.is_some_and(|t| t.holds(&self.game)) {
            return None;
        }
        self.ai.iter().find(|a| a.to_act(self.game.state()))
    }

    /// The computer's next decision, to run with [`AiJob::run`] (outside
    /// any lock) and send back with [`Bench::ai_apply`]. `None` when no
    /// computer player has to act.
    pub fn ai_job(&self) -> Option<AiJob> {
        let ai = self.ai_to_act()?;
        let mut job = AiJob::for_player(ai.clone(), &self.game);
        job.told = self
            .tutorial
            .and_then(|t| t.scripted(&self.game, ai.player));
        Some(job)
    }

    /// The tutorial whose last step the player has done.
    pub fn finished_tutorial(&self) -> Option<String> {
        self.tutorial?.finished(&self.game)
    }

    pub(crate) fn tutorial_run(&self) -> Option<super::tutorial::Run> {
        self.tutorial
    }

    /// Whether a tutorial's script says what the opponent does next.
    pub(crate) fn follows_script(&self) -> bool {
        self.ai_job().is_some_and(|j| j.told.is_some())
    }

    /// Go on after a message of the tutorial was read.
    pub fn tutorial_next(&mut self) {
        if let Some(mut t) = self.tutorial {
            t.next(&self.game);
            self.tutorial = Some(t);
        }
    }

    /// Send a command to the match, noting it for the tutorial.
    fn send(
        &mut self,
        player: usize,
        command: Command,
        version: Option<usize>,
    ) -> Result<(), String> {
        let Some(mut t) = self.tutorial else {
            return self
                .game
                .apply_at(player, command, version)
                .map(|_| ())
                .map_err(|e| e.to_string());
        };
        if let Some(why) = t.refuses(&self.game, player, &command) {
            return Err(why);
        }
        let note = super::tutorial::Run::note(&self.game, &command);
        self.game
            .apply_at(player, command, version)
            .map_err(|e| e.to_string())?;
        t.made(&self.game, player, note);
        self.tutorial = Some(t);
        Ok(())
    }

    fn log_len(&self) -> u32 {
        self.game.state().log.len() as u32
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
            tries.push((
                Command::Choose {
                    options: (0..min).collect(),
                },
                "first allowed answer".into(),
            ));
        }
        tries.push((Command::Pass, "passes".into()));
        tries.push((Command::EndTurn, "ends the turn".into()));
        tries.push((Command::NextPhase, "moves on".into()));
        // Over the hand limit nothing else is allowed at the end of a turn.
        let hand = &self.game.def().hand_zone;
        if let Some(instance) = s
            .zones
            .iter()
            .find(|z| z.zone_id == *hand && z.owner == Some(d.player))
            .and_then(|z| z.cards.last().copied())
        {
            tries.push((
                Command::Discard { instance },
                "has too many cards in hand".into(),
            ));
        }
        let weighed: Vec<String> = d
            .weighed
            .iter()
            .map(|(c, v)| {
                format!(
                    "{} ({:+.1})",
                    describe_command(self.game.def(), self.game.state(), d.player, c),
                    v
                )
            })
            .collect();
        for (cmd, why) in tries {
            let what = describe_command(self.game.def(), self.game.state(), d.player, &cmd);
            let mana = matches!(&cmd, Command::Activate { ability, .. }
                if self.ai.iter().any(|a| a.is_mana_ability(ability)));
            if self.send(d.player, cmd.clone(), None).is_ok() {
                self.ai_moves.push(super::report::AiMoveNote {
                    index: self.game.record().commands.len() - 1,
                    player: d.player,
                    reason: why.clone(),
                });
                self.after_command();
                let pause = pause_after(&cmd, mana, self.game.record().commands.len());
                self.ai_pause_ms = Some(
                    self.ai
                        .iter()
                        .find(|a| a.player == d.player)
                        .map_or(pause, |a| a.pause(pause)),
                );
                self.ai_note = Some(format!("Player {}: {} ({})", d.player + 1, what, why));
                self.ai_weighed = if cmd == d.command { weighed } else { vec![] };
                return self.view(viewer, None);
            }
        }
        // Nothing worked: the computer concedes rather than hold the match.
        if self.game.apply(d.player, Command::Concede).is_ok() {
            self.after_command();
        }
        self.ai_note = Some(format!(
            "Player {} had no move it could make and conceded.",
            d.player + 1
        ));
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
        let ms = match last.command {
            Command::EndTurn => 1_300,
            _ => 900,
        };
        // Paced like the computer that acts next.
        Some(self.ai_to_act().map_or(ms, |a| a.pause(ms)))
    }

    /// Make every computer player think quickly (background checks).
    pub fn hurry(&mut self) {
        self.ai = self.ai.iter().map(AiPlayer::hurried).collect();
        self.reports = false;
    }

    /// Once a developer match is over and a computer seat lost: work out
    /// why (once; undo clears it).
    fn update_report(&mut self) {
        let s = self.game.state();
        if !self.reports || self.report.is_some() || !s.developer_mode {
            return;
        }
        let super::Status::Finished { winners, .. } = &s.status else {
            return;
        };
        let Some(ai) = self.ai.iter().find(|a| !winners.contains(&a.player)) else {
            return;
        };
        self.report = super::report::loss_report(
            self.game.def_arc(),
            self.game.record(),
            ai.player,
            ai,
            &self.ai_moves,
        );
    }

    /// Forget the computer's moves after the first `n` commands.
    fn forget_after(&mut self, n: usize) {
        self.ai_moves.retain(|m| m.index < n);
        self.report = None;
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
        let def = game_def(
            project,
            registry,
            self.game.record().setup.format.as_deref(),
        )?;
        self.game = Game::new(def, self.game.record().setup.clone()).map_err(engine)?;
        self.tutorial = super::tutorial::Run::of(&self.game);
        self.marks = vec![self.log_len()];
        self.study();
        self.forget_after(0);
        self.redo.clear();
        self.past = None;
        // A new match: the notes stay with the replay of the old one.
        self.notes.clear();
        self.notes_file = None;
        Ok(())
    }

    pub fn view(&self, viewer: Viewer, error: Option<String>) -> CoreResult<BenchView> {
        let record = self.game.record();
        let mut view = self.game.view(viewer).map_err(engine)?;
        let tutorial = self.tutorial.and_then(|t| {
            if let Some(a) = view
                .actions
                .as_mut()
                .filter(|_| viewer == Viewer::Player(super::tutorial::LEARNER))
            {
                t.narrow(&self.game, a);
            }
            if let Some(c) = view
                .combat
                .as_mut()
                .filter(|_| viewer == Viewer::Player(super::tutorial::LEARNER))
            {
                t.narrow_fight(&self.game, c);
            }
            t.view(&self.game, &view)
        });
        Ok(BenchView {
            view,
            seed: record.setup.seed,
            decks: record.setup.decks.clone(),
            commands: record.commands.len(),
            format: record.setup.format.clone(),
            background: record.setup.background.clone(),
            error,
            to_act: self.to_act(),
            ai: self
                .ai
                .iter()
                .map(|a| AiSeat {
                    player: a.player,
                    level: a.level,
                    name: a.opponent_name().map(str::to_string),
                    study: a.summary(),
                    stages: a.stage_lines(self.game.def(), self.game.state()),
                })
                .collect(),
            ai_to_act: self.ai_to_act().is_some(),
            ai_note: self.ai_note.clone(),
            ai_weighed: if viewer == Viewer::Developer {
                self.ai_weighed.clone()
            } else {
                vec![]
            },
            ai_pause_ms: self.pause_now(),
            ai_talk: self.talk[self.talk.len().saturating_sub(TALK_IN_VIEW)..].to_vec(),
            ai_report: self
                .report
                .clone()
                .filter(|_| self.game.state().developer_mode),
            notes: self.notes.clone(),
            puzzle: super::puzzle::view(&self.game),
            tutorial,
            records_tutorial: super::tutorial::recorded_in(record),
            hints: (viewer == Viewer::Developer && self.reports && self.ai_to_act().is_none())
                .then(|| {
                    super::actions::available(self.game.def(), self.game.state(), self.to_act())
                }),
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
        self.tutorial = super::tutorial::Run::of(&self.game);
        self.marks = marks;
        self.forget_after(len - steps);
        // Notes on moments that were taken back stay, at the new end.
        for n in &mut self.notes {
            n.step = n.step.min(len - steps);
        }
        self.past = None;
        self.ai_note = None;
        self.ai_weighed.clear();
        self.ai_streak = (0, 0);
        self.listen();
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
        self.hear();
        self.update_report();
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
            format: record.setup.format.clone(),
            background: record.setup.background.clone(),
            commands: step,
            error: None,
            to_act,
            ai: vec![],
            ai_to_act: false,
            ai_note: None,
            ai_weighed: vec![],
            ai_pause_ms: None,
            ai_talk: vec![],
            ai_report: None,
            notes: self.notes.clone(),
            // Looking back, not playing.
            puzzle: None,
            tutorial: None,
            records_tutorial: None,
            hints: None,
            tools: Some(self.tools(Some(step))),
        })
    }

    /// The board on the screen (the live one, or the one being looked back
    /// at) as a scenario. Only for matches where both hands may be seen.
    pub fn as_scenario(
        &self,
        step: Option<usize>,
    ) -> CoreResult<crate::setup::scenario::ScenarioData> {
        let past;
        let game = match step {
            Some(n) if n < self.game.record().commands.len() => {
                past = self.rebuilt(n)?.0;
                &past
            }
            _ => &self.game,
        };
        let live = self.game.state();
        if !live.developer_mode && live.status == super::Status::Playing {
            return Err(CoreError::Validation(
                "a board with hidden hands can be saved as a scenario once the match is over"
                    .into(),
            ));
        }
        super::board::capture(game.def(), game.state()).map_err(CoreError::Validation)
    }

    /// Where a project's saved test bench replays are kept.
    pub fn replays_dir(project: &Project) -> std::path::PathBuf {
        project.root().join("matches").join("replays")
    }

    /// Save the match so far as a replay. Returns its file name. A replay
    /// that was only made to keep this match's notes becomes this one.
    pub fn save_replay(&mut self, project: &Project, name: &str) -> CoreResult<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::Validation("give the replay a name".into()));
        }
        let reuse = self.notes_file.take_if(|(_, only_notes)| *only_notes);
        let file = match reuse {
            Some((f, _)) => f,
            None => new_replay_file(project),
        };
        self.write_replay(project, &file, name, self.game.record().clone())?;
        if !self.notes.is_empty() {
            self.notes_file = Some((file.clone(), false));
        }
        Ok(file)
    }

    fn write_replay(
        &self,
        project: &Project,
        file: &str,
        name: &str,
        record: MatchRecord,
    ) -> CoreResult<()> {
        let dir = Self::replays_dir(project);
        std::fs::create_dir_all(&dir)
            .map_err(|e| CoreError::Other(format!("cannot save the replay: {e}")))?;
        let replay = ReplayFile {
            format: REPLAY_FORMAT,
            name: name.chars().take(80).collect(),
            saved_at: crate::fsutil::now_iso(),
            notes: self.notes.clone(),
            record,
        };
        crate::fsutil::write_json_atomic(&dir.join(file), &replay)?;
        Ok(())
    }

    /// Playtest notes on this match, in step order.
    pub fn notes(&self) -> &[MatchNote] {
        &self.notes
    }

    /// Pin a note to a step of the match (none: now) and save it with the
    /// match's moves, so it survives the match. `name` names the replay the
    /// first note makes.
    pub fn add_note(
        &mut self,
        project: &Project,
        step: Option<usize>,
        text: &str,
        name: &str,
    ) -> CoreResult<()> {
        let text = note_text(text)?;
        if self.notes.len() >= MAX_NOTES {
            return Err(CoreError::Validation(format!(
                "a match can have at most {MAX_NOTES} notes"
            )));
        }
        let len = self.game.record().commands.len();
        let step = step.unwrap_or(len).min(len);
        let turn = if step == len {
            self.game.state().turn
        } else {
            match &self.past {
                Some(p) if p.record().commands.len() == step => p.state().turn,
                _ => self.rebuilt(step)?.0.state().turn,
            }
        };
        let before = self.notes.clone();
        let id = self.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        let at = self.notes.partition_point(|n| n.step <= step);
        self.notes.insert(
            at,
            MatchNote {
                id,
                step,
                turn,
                text,
            },
        );
        self.keep_notes(project, name, before)
    }

    /// Reword a note, or remove it (no text).
    pub fn edit_note(&mut self, project: &Project, id: u32, text: Option<&str>) -> CoreResult<()> {
        let at = self
            .notes
            .iter()
            .position(|n| n.id == id)
            .ok_or_else(|| CoreError::NotFound("that note no longer exists".into()))?;
        let before = self.notes.clone();
        match text {
            Some(t) => self.notes[at].text = note_text(t)?,
            None => {
                self.notes.remove(at);
            }
        }
        self.keep_notes(project, "", before)
    }

    /// Write the notes to their replay; when that fails, nothing changes.
    fn keep_notes(
        &mut self,
        project: &Project,
        name: &str,
        before: Vec<MatchNote>,
    ) -> CoreResult<()> {
        let r = self.write_notes(project, name);
        if r.is_err() {
            self.notes = before;
        }
        r
    }

    fn write_notes(&mut self, project: &Project, name: &str) -> CoreResult<()> {
        let mut record = self.game.record().clone();
        if let Some((file, only_notes)) = self.notes_file.clone() {
            let path = replay_path(project, &file)?;
            if only_notes && self.notes.is_empty() {
                let _ = std::fs::remove_file(path);
                self.notes_file = None;
                return Ok(());
            }
            // Deleted meanwhile, or no longer readable: start a new file.
            if let Ok(saved) = crate::fsutil::read_json::<ReplayFile>(&path) {
                let old = &saved.record.commands;
                let n = old.len().min(record.commands.len());
                let same = old[..n] == record.commands[..n];
                if same || only_notes {
                    // Never shorten a replay: it may hold steps this match
                    // could not play again.
                    if same && old.len() > record.commands.len() {
                        record = saved.record;
                    } else if same {
                        record.setup = saved.record.setup;
                    }
                    return self.write_replay(project, &file, &saved.name, record);
                }
            }
        }
        if self.notes.is_empty() {
            return Ok(());
        }
        let file = new_replay_file(project);
        let name = match name.trim() {
            "" => "Playtest notes",
            n => n,
        };
        self.write_replay(project, &file, name, record)?;
        self.notes_file = Some((file, true));
        Ok(())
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
                    notes: r.notes.len(),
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

    /// The match of a saved replay.
    pub fn replay_record(project: &Project, file: &str) -> CoreResult<MatchRecord> {
        let replay: ReplayFile = crate::fsutil::read_json(&replay_path(project, file)?)?;
        Ok(replay.record)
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
        let (mut b, stopped) = Bench::from_record(project, registry, replay.record)?;
        b.notes = replay.notes;
        b.notes_file = Some((file.to_string(), false));
        Ok((b, stopped))
    }

    /// Notes that came with a match from elsewhere; not saved until changed.
    pub(crate) fn set_notes(&mut self, notes: Vec<MatchNote>) {
        self.notes = notes;
    }

    /// A recorded match as the bench match, on the project as it is now. It
    /// stops before a command that is refused; the second value says why.
    pub(crate) fn from_record(
        project: &Project,
        registry: &Registry,
        record: MatchRecord,
    ) -> CoreResult<(Bench, Option<String>)> {
        let def = game_def(project, registry, record.setup.format.as_deref())?;
        // Watching shows both sides, also of a match played with hidden
        // hands; every command it accepted is accepted here too.
        let mut setup = record.setup;
        setup.developer_mode = true;
        let mut game = Game::new(def, setup).map_err(|e| {
            CoreError::Other(format!(
                "the replay cannot start because the game changed since it was saved ({e})"
            ))
        })?;
        let mut marks = vec![game.state().log.len() as u32];
        let mut stopped = None;
        let total = record.commands.len();
        for (i, c) in record.commands.into_iter().enumerate() {
            if let Err(e) = game.apply(c.player, c.command) {
                stopped = Some(format!(
                    "The replay stops after step {i} of {total}: step {} is refused now ({e}). The cards or rules changed since it was saved.",
                    i + 1
                ));
                break;
            }
            marks.push(game.state().log.len() as u32);
        }
        let mut b = Bench::with_game(project, game);
        b.marks = marks;
        b.update_report();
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
        let error = self.send(player, command, version).err();
        if error.is_none() {
            self.after_command();
        }
        self.view(viewer, error)
    }

    /// Bookkeeping after a new command: its history mark, and the undone
    /// commands can no longer be redone.
    fn after_command(&mut self) {
        self.marks.push(self.log_len());
        self.redo.clear();
        self.past = None;
        self.hear();
        self.update_report();
    }

    /// Where a project's game table match is saved after every command.
    pub fn saved_path(project: &Project) -> std::path::PathBuf {
        project.root().join("matches").join("table.json")
    }

    /// Save the match record (setup and commands) so the match can be
    /// resumed after a crash or restart. A match that is over leaves nothing
    /// to resume.
    pub fn save_record(&self, project: &Project) -> CoreResult<()> {
        if matches!(self.game.state().status, super::Status::Finished { .. }) {
            Self::clear_saved(project);
            return Ok(());
        }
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
        let def = game_def(project, registry, record.setup.format.as_deref())?;
        let game = Game::replay(def, &record).map_err(|e| {
            CoreError::Other(format!(
                "the saved match cannot be resumed because the game changed since it was played ({e})"
            ))
        })?;
        Ok(Bench::with_game(project, game))
    }

    pub fn to_act(&self) -> usize {
        to_act(&self.game)
    }

    pub fn game(&self) -> &Game {
        &self.game
    }
}

/// A command in a few words, for the computer's note.
fn describe_command(def: &GameDef, s: &super::MatchState, player: usize, c: &Command) -> String {
    let name = |id: &u32| {
        s.instances
            .get(id)
            .map(|i| def.card_name(&i.card_id))
            .unwrap_or_else(|| format!("card #{id}"))
    };
    if super::secret::picks(s, player) {
        // What it is stays a secret until everyone is ready.
        return match c {
            Command::Pass => "ready".into(),
            _ => "placed a card face down".into(),
        };
    }
    match c {
        Command::NextPhase => "next phase".into(),
        Command::EndTurn => "end turn".into(),
        Command::PlayCard {
            instance,
            face_down,
            ..
        } => {
            if *face_down {
                "played a card face down".into()
            } else {
                format!("played {}", name(instance))
            }
        }
        Command::Activate {
            instance, ability, ..
        } => {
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
        Command::TimeOut => "ran out of time".into(),
        Command::Discard { .. } => "discarded a card".into(),
        Command::Concede => "conceded".into(),
        Command::Attack {
            instance,
            target: Some(_),
        } => format!("attacks with {}", name(instance)),
        Command::Block {
            instance,
            attacker: Some(at),
        } => format!("blocks {} with {}", name(at), name(instance)),
        Command::Attack { .. }
        | Command::Block { .. }
        | Command::SplitDamage { .. }
        | Command::FightOn => "went on with the attack".into(),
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

/// A free file name for a new replay (two in one second get different names).
fn new_replay_file(project: &Project) -> String {
    let stamp = crate::fsutil::now_stamp();
    let dir = Bench::replays_dir(project);
    let mut file = format!("{stamp}.json");
    let mut n = 2;
    while dir.join(&file).exists() {
        file = format!("{stamp}-{n}.json");
        n += 1;
    }
    file
}

fn note_text(text: &str) -> CoreResult<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(CoreError::Validation("write something in the note".into()));
    }
    Ok(text.chars().take(MAX_NOTE).collect())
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
pub(crate) fn to_act(game: &Game) -> usize {
    game.to_act()
}

/// The player the match waits for.
pub(crate) fn must_act(s: &super::MatchState) -> usize {
    s.choice
        .as_ref()
        .map(|c| c.player)
        .or(s.priority.as_ref().map(|p| p.player))
        .or(super::fight::waits_for(s))
        .or(super::secret::waits_for(s))
        .unwrap_or(s.active_player)
}
