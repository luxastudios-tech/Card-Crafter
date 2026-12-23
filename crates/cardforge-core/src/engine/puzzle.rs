//! Puzzles: scenarios a player solves by winning before the turn ends.
//!
//! A puzzle always starts the same way (same board, same seed), so what
//! works once works again. [`PuzzleJob`] looks for a line of play that wins
//! whatever the other players answer, trying every move the rules allow;
//! what it finds, or what the creator played themselves, is kept as the
//! puzzle's solution in `matches/puzzles.json` and played again to see
//! whether it still wins after the game changed.

use super::actions::available;
use super::ai::{AiLevel, AiPlayer};
use super::bench::{game_def, match_setup, Bench, BenchSetup};
use super::*;
use crate::error::{CoreError, CoreResult};
use crate::extensions::Registry;
use crate::project::Project;
use crate::setup::model::{PlayFace, SetupKind};
use crate::setup::scenario::ScenarioData;
use crate::setup::{get_item, list_items};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Every puzzle rolls the same dice each time it is played.
const SEED: u64 = 1;
/// Longest line of play looked at.
const MAX_LINE: usize = 80;
/// Most answers tried for one choice.
const MAX_ANSWERS: usize = 128;
/// Most values of X tried for one play.
const MAX_XS: i64 = 12;
/// How long the check looks for a solution.
const TIME: Duration = Duration::from_secs(20);

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// How a puzzle stands, for the creator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PuzzleState {
    /// The kept solution wins on the game as it is now.
    Solvable,
    /// No solution is known yet.
    Unchecked,
    /// The kept solution no longer wins.
    Broken,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PuzzleStatus {
    pub id: String,
    pub name: String,
    pub state: PuzzleState,
}

/// What a check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    /// A line of play wins whatever the others answer.
    Solved,
    /// Every line it could try fails.
    NoSolution,
    /// It ran out of time before trying everything.
    GaveUp,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PuzzleCheck {
    pub verdict: Verdict,
    /// The solution, move by move, in words.
    pub moves: Vec<String>,
    /// The solution uses the random generator (a coin, a shuffle): it works
    /// every time, but the player cannot know that beforehand.
    pub luck: bool,
    /// Positions looked at.
    pub tried: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Solutions {
    /// By scenario id.
    solutions: BTreeMap<String, Vec<RecordedCommand>>,
}

fn solutions_path(project: &Project) -> PathBuf {
    project.root().join("matches").join("puzzles.json")
}

fn load(project: &Project) -> Solutions {
    let path = solutions_path(project);
    if !path.exists() {
        return Solutions::default();
    }
    // Lost solutions are found again by checking the puzzles.
    crate::fsutil::read_json(&path).unwrap_or_default()
}

fn save(project: &Project, id: &str, commands: Option<Vec<RecordedCommand>>) -> CoreResult<()> {
    if project.is_read_only() {
        return Err(refuse("the project is read-only"));
    }
    let mut s = load(project);
    match commands {
        Some(c) => s.solutions.insert(id.to_string(), c),
        None => s.solutions.remove(id),
    };
    std::fs::create_dir_all(project.root().join("matches"))
        .map_err(|e| CoreError::Other(format!("cannot save the solution: {e}")))?;
    crate::fsutil::write_json_atomic(&solutions_path(project), &s)?;
    Ok(())
}

/// The project's puzzles, in the order players meet them.
pub fn puzzles(project: &Project) -> CoreResult<Vec<(String, String, ScenarioData)>> {
    Ok(list_items(&project.db().conn(), SetupKind::Scenario)?
        .into_iter()
        .filter_map(|i| {
            let d: ScenarioData = serde_json::from_value(i.data).ok()?;
            d.puzzle.is_some().then_some((i.id, i.name, d))
        })
        .collect())
}

/// Whether the board a match started from is a puzzle.
pub fn is_puzzle(record: &MatchRecord) -> bool {
    record
        .setup
        .board
        .as_ref()
        .is_some_and(|b| b.data.puzzle.is_some())
}

/// The match of a puzzle: the player to act solves it, the computer
/// answers for everyone else.
pub fn setup(project: &Project, id: &str, name: &str) -> CoreResult<BenchSetup> {
    let item = get_item(&project.db().conn(), SetupKind::Scenario, id)?
        .ok_or_else(|| CoreError::NotFound("that puzzle no longer exists".into()))?;
    let d: ScenarioData = serde_json::from_value(item.data)
        .map_err(|e| refuse(format!("puzzle \"{}\" could not be read: {e}", item.name)))?;
    if d.puzzle.is_none() {
        return Err(refuse(format!("\"{}\" is not a puzzle", item.name)));
    }
    let players = crate::setup::get_rules(project.db())?.players as usize;
    Ok(BenchSetup {
        format: None,
        decks: vec![vec![]; players],
        seed: Some(SEED),
        first_player: None,
        developer: false,
        seats: (0..players)
            .map(|p| {
                if p == d.active_player {
                    Seat {
                        name: name.to_string(),
                        ..Default::default()
                    }
                } else {
                    Seat {
                        ai: Some(AiLevel::Normal),
                        ..Default::default()
                    }
                }
            })
            .collect(),
        always_ask: false,
        leaders: vec![],
        secondary: vec![],
        opponents: vec![],
        scenario: Some(id.to_string()),
        keep_decks: false,
    })
}

/// How a puzzle being played stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Attempt {
    Playing,
    Solved,
    Failed,
}

/// How the attempt stands. `None`: the match is no puzzle.
pub fn attempt(game: &Game) -> Option<Attempt> {
    if !is_puzzle(game.record()) {
        return None;
    }
    let b = game.record().setup.board.as_ref()?;
    Some(standing(game.state(), b.data.turn, b.data.active_player))
}

/// What a puzzle's screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PuzzleView {
    pub id: String,
    pub name: String,
    /// What the creator wrote for the player to read.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// The player who solves it.
    pub player: usize,
    pub state: Attempt,
}

pub fn view(game: &Game) -> Option<PuzzleView> {
    let b = game.record().setup.board.as_ref()?;
    Some(PuzzleView {
        id: b.id.clone(),
        name: b.name.clone(),
        text: b.data.description.clone(),
        hint: b.data.puzzle.as_ref()?.hint.clone(),
        player: b.data.active_player,
        state: attempt(game)?,
    })
}

fn standing(s: &MatchState, turn: u32, player: usize) -> Attempt {
    match &s.status {
        // Won by an ability of the turn's end still counts; anything the
        // next turn brings does not.
        Status::Finished { winners, .. } if winners.contains(&player) && s.turn == turn => {
            Attempt::Solved
        }
        Status::Finished { .. } => Attempt::Failed,
        Status::Playing if s.turn != turn => Attempt::Failed,
        Status::Playing => Attempt::Playing,
    }
}

fn new_game(def: Arc<GameDef>, setup: MatchSetup) -> CoreResult<Game> {
    Game::new(def, setup).map_err(|e| refuse(format!("the puzzle cannot start: {e}")))
}

/// Play `commands` from the start; whether they solve the puzzle.
fn solves(def: Arc<GameDef>, setup: &MatchSetup, commands: &[RecordedCommand]) -> Option<Game> {
    let mut g = Game::new(def, setup.clone()).ok()?;
    for c in commands {
        if attempt(&g) != Some(Attempt::Playing) {
            break;
        }
        g.apply(c.player, c.command.clone()).ok()?;
    }
    (attempt(&g) == Some(Attempt::Solved)).then_some(g)
}

/// Every puzzle and whether its solution still wins.
pub fn statuses(project: &Project, registry: &Registry) -> CoreResult<Vec<PuzzleStatus>> {
    let list = puzzles(project)?;
    if list.is_empty() {
        return Ok(vec![]);
    }
    let known = load(project).solutions;
    let def = game_def(project, registry, None)?;
    list.into_iter()
        .map(|(id, name, _)| {
            let state = match known.get(&id) {
                None => PuzzleState::Unchecked,
                Some(c) => {
                    let ok = setup(project, &id, "")
                        .and_then(|s| match_setup(project, s))
                        .is_ok_and(|m| solves(def.clone(), &m, c).is_some());
                    if ok {
                        PuzzleState::Solvable
                    } else {
                        PuzzleState::Broken
                    }
                }
            };
            Ok(PuzzleStatus { id, name, state })
        })
        .collect()
}

/// Keep the match on the bench as the solution of the puzzle it started
/// from, once it was won in time.
pub fn keep_played(project: &Project, registry: &Registry, bench: &Bench) -> CoreResult<()> {
    let record = bench.game().record();
    let id = match &record.setup.board {
        Some(b) if b.data.puzzle.is_some() => b.id.clone(),
        _ => return Err(refuse("this match did not start from a puzzle")),
    };
    if attempt(bench.game()) != Some(Attempt::Solved) {
        return Err(refuse("win the match before the turn ends first"));
    }
    if record.commands.iter().any(|c| c.command.is_developer()) {
        return Err(refuse(
            "a solution cannot use testing tools such as moving cards or changing numbers",
        ));
    }
    let m = match_setup(project, setup(project, &id, "")?)?;
    if solves(game_def(project, registry, None)?, &m, &record.commands).is_none() {
        return Err(refuse(
            "these moves do not win when a player solves the puzzle; it may have changed since this match started, or luck helped",
        ));
    }
    save(project, &id, Some(record.commands.clone()))
}

/// A bench match that plays the kept solution, to watch it.
pub fn open_solution(
    project: &Project,
    registry: &Registry,
    id: &str,
) -> CoreResult<(Bench, Option<String>)> {
    let commands = load(project)
        .solutions
        .remove(id)
        .ok_or_else(|| refuse("no solution is known yet; check the puzzle first"))?;
    let setup = match_setup(project, setup(project, id, "")?)?;
    let def = game_def(project, registry, None)?;
    let mut record = new_game(def, setup)?.record().clone();
    record.commands = commands;
    // The creator watches it; the computer has no say in a recorded match.
    record.setup.seats.iter_mut().for_each(|s| s.ai = None);
    Bench::from_record(project, registry, record)
}

/// A puzzle ready to be checked away from the project.
pub struct PuzzleJob {
    id: String,
    def: Arc<GameDef>,
    setup: MatchSetup,
}

/// A solution found, to be kept in the project.
pub struct Found {
    id: String,
    commands: Option<Vec<RecordedCommand>>,
    pub check: PuzzleCheck,
}

pub fn prepare(project: &Project, registry: &Registry, id: &str) -> CoreResult<PuzzleJob> {
    Ok(PuzzleJob {
        id: id.to_string(),
        def: game_def(project, registry, None)?,
        setup: match_setup(project, setup(project, id, "")?)?,
    })
}

/// Keep the solution a check found. Finding none leaves an earlier one
/// alone: the creator may have played one the search cannot see.
pub fn keep(project: &Project, found: Found) -> CoreResult<PuzzleCheck> {
    if let Some(c) = found.commands {
        save(project, &found.id, Some(c))?;
    }
    Ok(found.check)
}

impl PuzzleJob {
    pub fn run(self) -> CoreResult<Found> {
        self.run_for(TIME)
    }

    pub fn run_for(self, time: Duration) -> CoreResult<Found> {
        let game = new_game(self.def.clone(), self.setup.clone())?;
        let board = self.setup.board.as_ref().map(|b| &b.data);
        let (turn, me) = board.map_or((1, 0), |b| (b.turn, b.active_player));
        let judge = AiPlayer::new(
            &self.def,
            me,
            AiLevel::Normal,
            &self.setup.cards_by_player(),
        );
        let mut s = Solver {
            def: &self.def,
            me,
            turn,
            judge,
            seen: HashSet::new(),
            tried: 0,
            ends: Instant::now() + time,
            stopped: false,
            cut: false,
        };
        let line = s.win(game.state(), 0);
        let mut check = PuzzleCheck {
            verdict: match (&line, s.stopped) {
                (Some(_), _) => Verdict::Solved,
                (None, true) => Verdict::GaveUp,
                (None, false) if s.cut => Verdict::GaveUp,
                (None, false) => Verdict::NoSolution,
            },
            moves: vec![],
            luck: false,
            tried: s.tried,
        };
        let Some(mut line) = line else {
            return Ok(Found {
                id: self.id,
                commands: None,
                check,
            });
        };
        // The line was found last move first.
        line.reverse();
        let mut game = new_game(self.def.clone(), self.setup.clone())?;
        let dice = game.state().rng;
        for c in &line {
            check.moves.push(words(&game, c));
            game.apply(c.player, c.command.clone())
                .map_err(|e| CoreError::Other(format!("the solution does not play: {e}")))?;
        }
        check.luck = game.state().rng != dice;
        Ok(Found {
            id: self.id,
            commands: Some(line),
            check,
        })
    }
}

/// A move in words, as it stands before it is made.
fn words(g: &Game, c: &RecordedCommand) -> String {
    let (def, s) = (g.def(), g.state());
    let who = format!("Player {}", c.player + 1);
    let card = |id: &InstanceId| {
        s.instances
            .get(id)
            .map_or("a card".to_string(), |i| def.card_name(&i.card_id))
    };
    match &c.command {
        Command::PlayCard {
            instance,
            onto,
            x,
            space,
            ..
        } => {
            let mut t = format!("{who} plays {}", card(instance));
            if let Some(to) = space {
                t.push_str(&format!(" on {}", super::spaces::space_words(def, *to)));
            }
            if let Some(o) = onto {
                t.push_str(&format!(" onto {}", card(o)));
            }
            if let Some(x) = x {
                t.push_str(&format!(" with X = {x}"));
            }
            t
        }
        Command::Activate {
            instance,
            ability,
            x,
            ..
        } => {
            let name = s
                .instances
                .get(instance)
                .and_then(|i| {
                    values::usable_abilities(def, i)
                        .into_iter()
                        .find(|h| h.ability.id == *ability)
                        .map(|h| h.ability.name.clone())
                })
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| "its ability".into());
            let x = x.map(|x| format!(" with X = {x}")).unwrap_or_default();
            format!("{who} uses {name} of {}{x}", card(instance))
        }
        Command::Choose { options } => {
            let picks: Vec<String> = s
                .choice
                .iter()
                .flat_map(|c| {
                    options.iter().map(|i| {
                        c.labels
                            .get(*i)
                            .cloned()
                            .unwrap_or_else(|| match c.options.get(*i) {
                                Some(TargetValue::Card { instance }) => card(instance),
                                Some(TargetValue::Player { player }) => {
                                    format!("Player {}", player + 1)
                                }
                                _ => "an option".into(),
                            })
                    })
                })
                .collect();
            if picks.is_empty() {
                format!("{who} chooses nothing")
            } else {
                format!("{who} chooses {}", picks.join(" and "))
            }
        }
        Command::Pass => format!("{who} does not respond"),
        Command::NextPhase => format!("{who} goes to the next phase"),
        Command::EndTurn => format!("{who} ends the turn"),
        Command::DrawCard => format!("{who} draws a card"),
        Command::Reveal { instance } => format!("{who} turns {} face up", card(instance)),
        Command::Discard { instance } => format!("{who} discards {}", card(instance)),
        Command::Buy { instance } => format!("{who} buys {}", card(instance)),
        Command::Attack { instance, target } => match target {
            Some(TargetValue::Card { instance: at }) => {
                format!("{who} attacks {} with {}", card(at), card(instance))
            }
            Some(TargetValue::Player { player }) => {
                format!(
                    "{who} attacks Player {} with {}",
                    player + 1,
                    card(instance)
                )
            }
            None => format!("{who} takes {} out of the attack", card(instance)),
        },
        Command::Block { instance, attacker } => match attacker {
            Some(a) => format!("{who} blocks {} with {}", card(a), card(instance)),
            None => format!("{who} takes {} back from blocking", card(instance)),
        },
        Command::SplitDamage { attacker, .. } => {
            format!("{who} splits the damage of {}", card(attacker))
        }
        Command::FightOn => match s.fight.as_ref().map(|f| (f.step, &f.attacks)) {
            Some((FightStep::Blockers, a)) if a.iter().all(|a| a.blockers.is_empty()) => {
                format!("{who} does not block")
            }
            Some((FightStep::Blockers, _)) => format!("{who} is done blocking"),
            Some((FightStep::Split, _)) => format!("{who} deals the damage"),
            _ => format!("{who} sends the attack"),
        },
        _ => format!("{who} makes a move"),
    }
}

/// Looks for a win by trying every move, best-looking first.
struct Solver<'a> {
    def: &'a GameDef,
    me: usize,
    turn: u32,
    judge: AiPlayer,
    /// Positions known not to win, and those being looked at.
    seen: HashSet<u128>,
    tried: usize,
    ends: Instant,
    /// Out of time.
    stopped: bool,
    /// Something was too long or had too many answers to try everything.
    cut: bool,
}

impl Solver<'_> {
    /// The winning line from `s`, last move first; `None` when there is none
    /// (or none was found in time).
    fn win(&mut self, s: &MatchState, depth: usize) -> Option<Vec<RecordedCommand>> {
        match standing(s, self.turn, self.me) {
            Attempt::Solved => return Some(vec![]),
            Attempt::Failed => return None,
            Attempt::Playing => {}
        }
        if depth >= MAX_LINE {
            self.cut = true;
            return None;
        }
        if self.stopped || Instant::now() >= self.ends {
            self.stopped = true;
            return None;
        }
        let key = position(s);
        // Known not to win, or on the way here: going round in circles gets
        // nobody closer.
        if !self.seen.insert(key) {
            return None;
        }
        let player = match (&s.choice, &s.priority) {
            (Some(c), _) => c.player,
            (None, Some(p)) => p.player,
            (None, None) => super::fight::waits_for(s).unwrap_or(s.active_player),
        };
        let mut next: Vec<(Command, MatchState)> = vec![];
        for command in self.moves(s, player) {
            self.tried += 1;
            let mut r = Runner::new(self.def, s.trial_copy());
            if r.command(player, &command).is_err() {
                continue;
            }
            r.after_action();
            next.push((command, r.s));
        }
        let line = if player == self.me {
            self.any(player, next, depth)
        } else {
            self.all(player, next, depth)
        };
        if line.is_some() {
            self.seen.remove(&key);
        }
        line
    }

    /// The solver's own move: one that wins is enough.
    fn any(
        &mut self,
        player: usize,
        next: Vec<(Command, MatchState)>,
        depth: usize,
    ) -> Option<Vec<RecordedCommand>> {
        let mut next: Vec<(f64, Command, MatchState)> = next
            .into_iter()
            .map(|(c, s)| {
                let v = match standing(&s, self.turn, self.me) {
                    Attempt::Solved => f64::INFINITY,
                    Attempt::Failed => f64::NEG_INFINITY,
                    Attempt::Playing => self.judge.assess(self.def, &s),
                };
                (v, c, s)
            })
            .collect();
        next.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, command, s) in next {
            if let Some(mut line) = self.win(&s, depth + 1) {
                line.push(RecordedCommand { player, command });
                return Some(line);
            }
        }
        None
    }

    /// Another player's move: every answer has to lose. The longest line is
    /// kept, as the one that shows the most.
    fn all(
        &mut self,
        player: usize,
        next: Vec<(Command, MatchState)>,
        depth: usize,
    ) -> Option<Vec<RecordedCommand>> {
        let mut best: Option<Vec<RecordedCommand>> = None;
        for (command, s) in next {
            let mut line = self.win(&s, depth + 1)?;
            line.push(RecordedCommand { player, command });
            if best.as_ref().is_none_or(|b| line.len() > b.len()) {
                best = Some(line);
            }
        }
        best
    }

    /// Everything `player` may do now.
    fn moves(&mut self, s: &MatchState, player: usize) -> Vec<Command> {
        if let Some(c) = &s.choice {
            let (answers, complete) = answers(c);
            self.cut |= !complete;
            return answers
                .into_iter()
                .map(|options| Command::Choose { options })
                .collect();
        }
        let a = available(self.def, s, player);
        let mut out = vec![];
        for p in &a.play {
            let Some(inst) = s.instances.get(&p.instance) else {
                continue;
            };
            let Some(card) = self.def.cards.get(&inst.card_id) else {
                continue;
            };
            let faces: &[bool] = match p.face {
                PlayFace::Up => &[false],
                PlayFace::Down => &[true],
                PlayFace::Choice => &[false, true],
            };
            // On top of nothing, unless the card needs to go onto one.
            let mut ontos: Vec<Option<InstanceId>> = vec![None];
            ontos.extend(
                actions::onto_cards(self.def, s, player, card, actions::MAX_ONTO)
                    .into_iter()
                    .map(Some),
            );
            let mut payments = vec![vec![]];
            let (pool, total) = actions::sacrifice_pool(self.def, s, player, card);
            payments.extend(actions::payment_sets(&pool, total));
            for zone in &p.zones {
                // Where it stands can decide who it reaches.
                let mut spaces: Vec<Option<Space>> = vec![None];
                if !p.spaces.is_empty() && super::spaces::stands(self.def, zone, &card.id) {
                    spaces = p.spaces.iter().copied().map(Some).collect();
                }
                for &face_down in faces {
                    for onto in &ontos {
                        for payment in &payments {
                            for x in self.xs(p.x) {
                                for space in &spaces {
                                    out.push(Command::PlayCard {
                                        instance: p.instance,
                                        zone: Some(zone.clone()),
                                        onto: *onto,
                                        payment: payment.clone(),
                                        pool_payment: Default::default(),
                                        face_down,
                                        x,
                                        materials: vec![],
                                        space: *space,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        for u in &a.activate {
            for x in self.xs(u.x) {
                out.push(Command::Activate {
                    instance: u.instance,
                    ability: u.ability.clone(),
                    payment: vec![],
                    pool_payment: Default::default(),
                    x,
                });
            }
        }
        out.extend(a.reveal.iter().map(|i| Command::Reveal { instance: *i }));
        out.extend(a.buy.iter().map(|i| Command::Buy { instance: *i }));
        self.fight_moves(s, player, &mut out);
        if a.draw {
            out.push(Command::DrawCard);
        }
        if a.pass {
            out.push(Command::Pass);
        }
        if a.next_phase {
            out.push(Command::NextPhase);
        }
        // Skipping the phases left matters only where one cannot step on.
        if a.end_turn && !a.next_phase {
            out.push(Command::EndTurn);
        }
        out
    }

    /// Attacks and blocks. Taking a card back is never needed: not picking
    /// it comes to the same.
    fn fight_moves(&mut self, s: &MatchState, player: usize, out: &mut Vec<Command>) {
        let Some(c) = actions::combat_moves(self.def, s, Some(player)) else {
            return;
        };
        // One order is enough: they all fight at the same time.
        let fighting = || s.fight.iter().flat_map(|f| &f.attacks);
        let last = fighting().map(|a| a.attacker).max();
        for a in c.attack.iter().filter(|a| Some(a.instance) > last) {
            out.extend(a.targets.iter().map(|t| Command::Attack {
                instance: a.instance,
                target: Some(*t),
            }));
        }
        let own = |id: &InstanceId| s.instances.get(id).is_some_and(|i| i.controller == player);
        let last = fighting()
            .flat_map(|a| a.blockers.iter().copied())
            .filter(own)
            .max();
        for b in c.block.iter().filter(|b| Some(b.instance) > last) {
            out.extend(b.attackers.iter().map(|a| Command::Block {
                instance: b.instance,
                attacker: Some(*a),
            }));
        }
        if !c.fight_on {
            return;
        }
        let split = s.fight.iter().filter(|f| f.step == FightStep::Split);
        for a in split
            .flat_map(|f| &f.attacks)
            .filter(|a| a.blockers.len() > 1)
        {
            let Some(total) = s
                .instances
                .get(&a.attacker)
                .map(|i| super::fight::power(self.def, i, true))
            else {
                continue;
            };
            let (ways, complete) = splits(total, a.blockers.len());
            self.cut |= !complete;
            out.extend(ways.into_iter().filter(|w| *w != a.split).map(|amounts| {
                Command::SplitDamage {
                    attacker: a.attacker,
                    amounts,
                }
            }));
        }
        out.push(Command::FightOn);
    }

    fn xs(&mut self, range: Option<actions::XRange>) -> Vec<Option<i64>> {
        let Some(r) = range else {
            return vec![None];
        };
        self.cut |= r.max - r.min >= MAX_XS;
        // The largest first: spending everything wins most often.
        (r.min.max(r.max - MAX_XS + 1)..=r.max)
            .rev()
            .map(Some)
            .collect()
    }
}

/// Every way to share damage among blockers, and whether that is really all
/// of them.
fn splits(total: i64, among: usize) -> (Vec<Vec<i64>>, bool) {
    let mut out: Vec<Vec<i64>> = vec![vec![]];
    let mut complete = true;
    for k in 0..among {
        let mut next = vec![];
        for w in &out {
            let left = total - w.iter().sum::<i64>();
            let from = if k + 1 == among { left } else { 0 };
            for n in from..=left {
                if next.len() == MAX_ANSWERS {
                    complete = false;
                    break;
                }
                next.push([w.as_slice(), &[n]].concat());
            }
        }
        out = next;
    }
    (out, complete)
}

/// Every answer to a choice, and whether that is really all of them.
fn answers(c: &PendingChoice) -> (Vec<Vec<usize>>, bool) {
    let n = if c.labels.is_empty() {
        c.options.len()
    } else {
        c.labels.len()
    };
    let (min, max) = (c.min as usize, (c.max as usize).min(n));
    let mut out: Vec<Vec<usize>> = vec![];
    for size in (min..=max).rev() {
        let mut pick: Vec<usize> = (0..size).collect();
        loop {
            if out.len() == MAX_ANSWERS {
                return (out, false);
            }
            out.push(pick.clone());
            // The next combination in order.
            let Some(i) = (0..size).rev().find(|&i| pick[i] < n - size + i) else {
                break;
            };
            pick[i] += 1;
            for j in i + 1..size {
                pick[j] = pick[j - 1] + 1;
            }
        }
    }
    (out, true)
}

/// Tells positions apart, whatever order of moves led to them.
fn position(s: &MatchState) -> u128 {
    let mut s = s.trial_copy();
    s.log.clear();
    s.scanned = 0;
    s.next_id = 0;
    let text = serde_json::to_string(&s).unwrap_or_default();
    let half = |salt: u8| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        salt.hash(&mut h);
        text.hash(&mut h);
        h.finish() as u128
    };
    half(1) << 64 | half(2)
}
