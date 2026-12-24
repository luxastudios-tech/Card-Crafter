//! Playing a tutorial: a scenario whose steps lead Player 1 through a match.
//!
//! The match itself is an ordinary one with a fixed seed. Beside it the
//! bench keeps a [`Run`]: which step is on, and how far the opponents'
//! script got. A step lets through only the move it asks for, unless it is
//! a free one or the move cannot be made just now (then the player must
//! never be stuck). Everything the run knows follows from the recorded
//! commands, so a saved match goes on where it was.

use super::actions::{payment_sets, playable, works, Actions, CombatMoves};
use super::ai::AiLevel;
use super::bench::{Bench, BenchSetup};
use super::view::MatchView;
use super::*;
use crate::error::{CoreError, CoreResult};
use crate::extensions::Registry;
use crate::project::Project;
use crate::setup::model::{SetupKind, ZoneRole};
use crate::setup::scenario::ScenarioData;
use crate::setup::tutorial::*;
use crate::setup::{get_item, list_items, ItemInput};

/// Every player learns with the same cards and the same luck.
const SEED: u64 = 1;
/// Who is led through the steps.
pub const LEARNER: usize = 0;
/// Longest check, in moves.
const MAX_MOVES: usize = 3_000;

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// The project's tutorials, in the order of the scenario list.
pub fn tutorials(project: &Project) -> CoreResult<Vec<(String, String, ScenarioData)>> {
    Ok(list_items(&project.db().conn(), SetupKind::Scenario)?
        .into_iter()
        .filter_map(|i| {
            let d: ScenarioData = serde_json::from_value(i.data).ok()?;
            d.tutorial.is_some().then_some((i.id, i.name, d))
        })
        .collect())
}

fn data(record: &MatchRecord) -> Option<&TutorialData> {
    record.setup.board.as_ref()?.data.tutorial.as_ref()
}

/// Whether the match started from a tutorial's board.
pub fn is_tutorial(record: &MatchRecord) -> bool {
    data(record).is_some()
}

/// The tutorial whose steps a developer match can become.
pub(crate) fn recorded_in(record: &MatchRecord) -> Option<String> {
    let b = record.setup.board.as_ref()?;
    (record.setup.developer_mode && b.data.tutorial.is_some()).then(|| b.id.clone())
}

/// The match of a tutorial: Player 1 learns, the others follow the script
/// and play normally where it ends.
pub fn setup(project: &Project, id: &str, name: &str) -> CoreResult<BenchSetup> {
    let item = get_item(&project.db().conn(), SetupKind::Scenario, id)?
        .ok_or_else(|| CoreError::NotFound("that tutorial no longer exists".into()))?;
    let d: ScenarioData = serde_json::from_value(item.data)
        .map_err(|e| refuse(format!("tutorial \"{}\" could not be read: {e}", item.name)))?;
    if d.tutorial.is_none() {
        return Err(refuse(format!("\"{}\" is not a tutorial", item.name)));
    }
    let players = crate::setup::get_rules(project.db())?.players as usize;
    Ok(BenchSetup {
        format: None,
        decks: vec![vec![]; players],
        seed: Some(SEED),
        first_player: None,
        developer: false,
        seats: (0..players)
            .map(|p| Seat {
                name: if p == LEARNER {
                    name.to_string()
                } else {
                    String::new()
                },
                ai: (p != LEARNER).then_some(AiLevel::Normal),
                ..Default::default()
            })
            .collect(),
        always_ask: false,
        leaders: vec![],
        secondary: vec![],
        opponents: vec![],
        scenario: Some(id.to_string()),
        keep_decks: false,
        background: Default::default(),
    })
}

/// A developer match on the tutorial's board, to play what its steps will
/// ask. `computer`: the computer plays the others, else the creator does.
pub fn recording(project: &Project, id: &str, computer: bool) -> CoreResult<BenchSetup> {
    let mut s = setup(project, id, "")?;
    s.developer = true;
    if !computer {
        s.seats.iter_mut().for_each(|x| x.ai = None);
    }
    Ok(s)
}

// ------------------------------------------------------------------- moves

fn card_of(s: &MatchState, id: InstanceId) -> String {
    s.instances
        .get(&id)
        .map(|i| i.card_id.clone())
        .unwrap_or_default()
}

/// A command as a tutorial writes it, as the match stands before it.
/// `None`: not something a tutorial can ask for.
fn as_move(s: &MatchState, c: &Command) -> Option<TutorialMove> {
    let cards = |ids: &[InstanceId]| ids.iter().map(|i| card_of(s, *i)).collect();
    Some(match c {
        Command::PlayCard {
            instance,
            zone,
            onto,
            payment,
            pool_payment,
            face_down,
            x,
            materials,
            space,
        } => TutorialMove::Play {
            card_id: card_of(s, *instance),
            zone: zone.clone(),
            space: *space,
            onto: onto.map(|o| card_of(s, o)),
            x: *x,
            face_down: *face_down,
            payment: cards(payment),
            pool_payment: pool_payment.clone(),
            materials: cards(materials),
        },
        Command::Activate {
            instance,
            ability,
            payment,
            pool_payment,
            x,
        } => TutorialMove::Activate {
            card_id: card_of(s, *instance),
            ability: ability.clone(),
            x: *x,
            payment: cards(payment),
            pool_payment: pool_payment.clone(),
        },
        Command::Choose { options } => {
            let choice = s.choice.as_ref()?;
            TutorialMove::Choose {
                picks: Some(options.iter().map(|i| pick_of(s, choice, *i)).collect()),
            }
        }
        Command::NextPhase => TutorialMove::NextPhase,
        Command::EndTurn => TutorialMove::EndTurn,
        Command::Pass => TutorialMove::Pass,
        Command::DrawCard => TutorialMove::Draw,
        Command::Reveal { instance } => TutorialMove::Reveal {
            card_id: card_of(s, *instance),
        },
        Command::Discard { instance } => TutorialMove::Discard {
            card_id: card_of(s, *instance),
        },
        Command::Buy { instance } => TutorialMove::Buy {
            card_id: card_of(s, *instance),
        },
        Command::Attack { instance, target } => {
            let card_id = card_of(s, *instance);
            match target {
                Some(t) => TutorialMove::Attack {
                    card_id,
                    target: Some(target_of(s, t)),
                },
                None => TutorialMove::StayBack { card_id },
            }
        }
        Command::Block { instance, attacker } => TutorialMove::Block {
            card_id: card_of(s, *instance),
            attacker: attacker.map(|a| card_of(s, a)),
            none: attacker.is_none(),
        },
        Command::SplitDamage { attacker, amounts } => TutorialMove::SplitDamage {
            card_id: card_of(s, *attacker),
            amounts: amounts.clone(),
        },
        Command::FightOn => TutorialMove::FightOn,
        Command::HandOver { player } => TutorialMove::HandOver { player: *player },
        _ => return None,
    })
}

fn pick_of(s: &MatchState, choice: &PendingChoice, index: usize) -> TutorialPick {
    match choice.options.get(index) {
        Some(t) => target_of(s, t),
        None => TutorialPick::Answer { index },
    }
}

fn target_of(s: &MatchState, t: &TargetValue) -> TutorialPick {
    match t {
        TargetValue::Card { instance } => TutorialPick::Card {
            card_id: card_of(s, *instance),
            player: s.instances.get(instance).map_or(0, |i| i.controller),
        },
        TargetValue::Player { player } => TutorialPick::Player { player: *player },
    }
}

/// A space of the player's own side need not say so.
fn same_space(a: &Space, b: &Space) -> bool {
    (a.column, a.row) == (b.column, b.row)
        && (a.side.is_none() || b.side.is_none() || a.side == b.side)
}

/// Whether what the player did is what was asked. How they paid for it is
/// up to them.
fn same(asked: &TutorialMove, did: &TutorialMove) -> bool {
    use TutorialMove::*;
    let agree = |a: &Option<String>, b: &Option<String>| a.is_none() || b.is_none() || a == b;
    match (asked, did) {
        (
            Play {
                card_id,
                zone,
                space,
                onto,
                x,
                face_down,
                ..
            },
            Play {
                card_id: c,
                zone: z,
                space: to,
                onto: o,
                x: n,
                face_down: f,
                ..
            },
        ) => {
            card_id == c
                && face_down == f
                && agree(zone, z)
                && space.is_none_or(|a| to.is_some_and(|b| same_space(&a, &b)))
                && agree(onto, o)
                && (x.is_none() || x == n)
        }
        (
            Activate {
                card_id,
                ability,
                x,
                ..
            },
            Activate {
                card_id: c,
                ability: a,
                x: n,
                ..
            },
        ) => card_id == c && ability == a && (x.is_none() || x == n),
        (Choose { picks: None }, Choose { .. }) => true,
        (Choose { picks: Some(a) }, Choose { picks: Some(b) }) => {
            let mut left = b.clone();
            a.len() == b.len()
                && a.iter().all(|p| {
                    left.iter()
                        .position(|q| q == p)
                        .map(|i| left.remove(i))
                        .is_some()
                })
        }
        (
            Attack {
                card_id,
                target: None,
            },
            Attack { card_id: c, .. },
        ) => card_id == c,
        (
            Block {
                card_id,
                attacker: None,
                none: false,
            },
            Block {
                card_id: c,
                none: false,
                ..
            },
        ) => card_id == c,
        _ => asked == did,
    }
}

/// The command that makes the move now, or why it cannot be made.
fn resolve(
    def: &GameDef,
    s: &MatchState,
    player: usize,
    m: &TutorialMove,
) -> Result<Command, String> {
    let name = |id: &str| def.card_name(id);
    // The player's own copies of a card: in hand first, then in play.
    let copies = |card_id: &str| -> Vec<InstanceId> {
        let place = |z: usize| match def.zone(&s.zones[z].zone_id).map(|d| d.role) {
            Some(ZoneRole::Hand) => 0,
            Some(ZoneRole::Play) => 1,
            _ => 2,
        };
        let mut out: Vec<(usize, InstanceId)> = s
            .instances
            .values()
            .filter(|i| i.controller == player && i.card_id == card_id)
            .map(|i| (place(i.zone), i.id))
            .collect();
        out.sort_unstable();
        out.into_iter().map(|(_, id)| id).collect()
    };
    // Different copies for cards named more than once.
    let named = |ids: &[String], not: InstanceId| -> Option<Vec<InstanceId>> {
        let mut out: Vec<InstanceId> = vec![];
        for c in ids {
            let id = copies(c)
                .into_iter()
                .find(|i| *i != not && !out.contains(i))?;
            out.push(id);
        }
        Some(out)
    };
    let simple = |c: Command, why: &str| {
        if works(def, s, player, &c) {
            Ok(c)
        } else {
            Err(why.to_string())
        }
    };
    let own_turn = || {
        if s.choice.is_some() {
            "a choice has to be made first"
        } else {
            "it is not possible at this point"
        }
    };
    match m {
        TutorialMove::Play {
            card_id,
            zone,
            space,
            onto,
            x,
            face_down,
            payment,
            pool_payment,
            materials,
        } => {
            for id in copies(card_id) {
                let base =
                    |onto: Option<InstanceId>, payment: Vec<InstanceId>, zone| Command::PlayCard {
                        instance: id,
                        zone,
                        onto,
                        payment,
                        pool_payment: pool_payment.clone(),
                        face_down: *face_down,
                        x: *x,
                        materials: named(materials, id).unwrap_or_default(),
                        space: *space,
                    };
                let ontos: Vec<Option<InstanceId>> = match onto {
                    Some(o) => copies(o).into_iter().map(Some).collect(),
                    None => vec![None],
                };
                let pays = named(payment, id).unwrap_or_default();
                for o in ontos {
                    let c = base(o, pays.clone(), zone.clone());
                    if works(def, s, player, &c) {
                        return Ok(c);
                    }
                }
                // Written by hand, a card that needs picks has none.
                let Some(p) = playable(def, s, player, id) else {
                    continue;
                };
                let ontos = std::iter::once(None).chain(p.onto.iter().copied().map(Some));
                for o in ontos {
                    let sets = payment_sets(&p.pay_with, p.pay_with.len());
                    for pay in std::iter::once(vec![]).chain(sets) {
                        let zone = zone.clone().or_else(|| p.zones.first().cloned());
                        let c = base(o, pay, zone);
                        if works(def, s, player, &c) {
                            return Ok(c);
                        }
                    }
                }
            }
            Err(format!("{} cannot be played at this point", name(card_id)))
        }
        TutorialMove::Activate {
            card_id,
            ability,
            x,
            payment,
            pool_payment,
        } => copies(card_id)
            .into_iter()
            .map(|id| Command::Activate {
                instance: id,
                ability: ability.clone(),
                payment: named(payment, id).unwrap_or_default(),
                pool_payment: pool_payment.clone(),
                x: *x,
            })
            .find(|c| works(def, s, player, c))
            .ok_or_else(|| {
                format!(
                    "the ability of {} cannot be used at this point",
                    name(card_id)
                )
            }),
        TutorialMove::Choose { picks } => {
            let c = s
                .choice
                .as_ref()
                .filter(|c| c.player == player)
                .ok_or("there is nothing to choose at this point")?;
            let options = match picks {
                None => (0..c.min as usize).collect(),
                Some(picks) => {
                    let count = c.options.len().max(c.labels.len());
                    let mut out: Vec<usize> = vec![];
                    for p in picks {
                        let i = (0..count)
                            .find(|i| !out.contains(i) && pick_of(s, c, *i) == *p)
                            .ok_or("what it should choose is not offered")?;
                        out.push(i);
                    }
                    out
                }
            };
            simple(Command::Choose { options }, "that answer is not allowed")
        }
        TutorialMove::NextPhase => simple(Command::NextPhase, own_turn()),
        TutorialMove::EndTurn => simple(Command::EndTurn, own_turn()),
        TutorialMove::Pass => simple(Command::Pass, own_turn()),
        TutorialMove::Draw => simple(Command::DrawCard, "no card can be drawn at this point"),
        TutorialMove::Reveal { card_id } => copies(card_id)
            .into_iter()
            .map(|instance| Command::Reveal { instance })
            .find(|c| works(def, s, player, c))
            .ok_or_else(|| format!("{} cannot be turned face up", name(card_id))),
        TutorialMove::Discard { card_id } => copies(card_id)
            .into_iter()
            .map(|instance| Command::Discard { instance })
            .find(|c| works(def, s, player, c))
            .ok_or_else(|| format!("{} cannot be discarded at this point", name(card_id))),
        TutorialMove::Buy { card_id } => super::markets::for_sale(def, s)
            .into_iter()
            .filter(|id| card_of(s, *id) == *card_id)
            .map(|instance| Command::Buy { instance })
            .find(|c| works(def, s, player, c))
            .ok_or_else(|| format!("{} cannot be bought at this point", name(card_id))),
        TutorialMove::Attack { card_id, target } => super::fight::attacks(def, s, player)
            .into_iter()
            .filter(|(id, _)| card_of(s, *id) == *card_id)
            // Another copy than one that attacks already, when there is one.
            .min_by_key(|(id, _)| {
                let f = s.fight.as_ref();
                f.is_some_and(|f| f.attacks.iter().any(|a| a.attacker == *id))
            })
            .and_then(|(instance, targets)| {
                let mut fits = targets
                    .into_iter()
                    .filter(|t| target.as_ref().is_none_or(|x| target_of(s, t) == *x));
                fits.next().map(|t| Command::Attack {
                    instance,
                    target: Some(t),
                })
            })
            .filter(|c| works(def, s, player, c))
            .ok_or_else(|| format!("{} cannot attack like that at this point", name(card_id))),
        TutorialMove::StayBack { card_id } => copies(card_id)
            .into_iter()
            .map(|instance| Command::Attack {
                instance,
                target: None,
            })
            .find(|c| works(def, s, player, c))
            .ok_or_else(|| format!("{} is not attacking", name(card_id))),
        TutorialMove::Block {
            card_id,
            attacker,
            none,
        } => {
            let against: Vec<Option<InstanceId>> = if *none {
                vec![None]
            } else {
                s.fight
                    .iter()
                    .flat_map(|f| f.attacks.iter().map(|a| a.attacker))
                    .filter(|a| attacker.as_ref().is_none_or(|x| card_of(s, *a) == *x))
                    .map(Some)
                    .collect()
            };
            // A copy that does not block yet comes first.
            let mut blockers = copies(card_id);
            if let Some(f) = s.fight.as_ref().filter(|_| !*none) {
                blockers.sort_by_key(|b| f.attacks.iter().any(|a| a.blockers.contains(b)));
            }
            blockers
                .into_iter()
                .flat_map(|instance| {
                    against.iter().map(move |a| Command::Block {
                        instance,
                        attacker: *a,
                    })
                })
                .find(|c| works(def, s, player, c))
                .ok_or_else(|| format!("{} cannot block like that at this point", name(card_id)))
        }
        TutorialMove::SplitDamage { card_id, amounts } => copies(card_id)
            .into_iter()
            .map(|attacker| Command::SplitDamage {
                attacker,
                amounts: amounts.clone(),
            })
            .find(|c| works(def, s, player, c))
            .ok_or_else(|| {
                format!(
                    "the damage of {} cannot be split like that at this point",
                    name(card_id)
                )
            }),
        TutorialMove::FightOn => simple(Command::FightOn, "there is no attack to go on with"),
        TutorialMove::HandOver { player: to } => simple(
            Command::HandOver { player: *to },
            "that teammate cannot act at this point",
        ),
    }
}

// --------------------------------------------------------------------- run

/// How far a tutorial being played is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Run {
    step: usize,
    /// The first entry of the script not played yet.
    script: usize,
}

/// What the player may do now.
enum Now<'a> {
    /// All steps are done, or the match is over.
    Done,
    /// The opponents are acting.
    Waiting,
    /// A message to read first; `true`: they may play meanwhile.
    Read(&'a TutorialStep, bool),
    /// Only this command's move (or any, when the step is free).
    Move(&'a TutorialStep, &'a TutorialMove, Command),
    /// A question or a chance to respond that no step is about.
    Aside,
    /// The step's move cannot be made: anything goes, and it can be skipped.
    Stuck(&'a TutorialStep),
}

impl Run {
    /// The run of a match, worked out from its commands. `None`: no
    /// tutorial, or a developer match on its board.
    pub(crate) fn of(game: &Game) -> Option<Run> {
        let record = game.record();
        let t = data(record)?;
        if record.setup.developer_mode {
            return None;
        }
        let mut run = Run { step: 0, script: 0 };
        if record.commands.is_empty() {
            return Some(run);
        }
        let mut g = Game::new(game.def_arc(), record.setup.clone()).ok()?;
        for c in &record.commands {
            // Nobody could move while a message had to be read, so it was.
            while let Some(s) = t.steps.get(run.step) {
                let held = s.wait.is_none() && !s.free && (c.player == LEARNER || s.early);
                if !held {
                    break;
                }
                run.step += 1;
            }
            let m = as_move(g.state(), &c.command);
            let turn = g.state().turn;
            g.apply(c.player, c.command.clone()).ok()?;
            run.did(t, c.player, m.as_ref(), turn);
        }
        Some(run)
    }

    /// Take note of a move that was made (`m` as it stood before it).
    fn did(&mut self, t: &TutorialData, player: usize, m: Option<&TutorialMove>, turn: u32) {
        let Some(m) = m else { return };
        if player == LEARNER {
            // A message that does not hold the player up may be left behind.
            let mut left = t.steps.iter().enumerate().skip(self.step);
            let next = left.find(|(_, s)| s.wait.is_some() || !s.free);
            if let Some((i, s)) = next {
                if s.wait.as_ref().is_some_and(|w| same(w, m)) {
                    self.step = i + 1;
                }
            }
            return;
        }
        let next = t
            .script
            .iter()
            .enumerate()
            .skip(self.script)
            .take_while(|(_, x)| x.turn <= turn)
            .find(|(_, x)| x.turn == turn && x.player == player && same(&x.action, m));
        if let Some((i, _)) = next {
            self.script = i + 1;
        }
    }

    pub(crate) fn finished(&self, game: &Game) -> Option<String> {
        let b = game.record().setup.board.as_ref()?;
        let steps = b.data.tutorial.as_ref()?.steps.len();
        (self.step >= steps).then(|| b.id.clone())
    }

    fn now<'a>(&self, game: &'a Game) -> Now<'a> {
        let s = game.state();
        let Some(step) = data(game.record()).and_then(|t| t.steps.get(self.step)) else {
            return Now::Done;
        };
        if s.status != Status::Playing {
            return Now::Done;
        }
        let mine = super::bench::to_act(game) == LEARNER;
        let Some(m) = &step.wait else {
            return if mine || step.early {
                Now::Read(step, step.free)
            } else {
                Now::Waiting
            };
        };
        if !mine {
            return Now::Waiting;
        }
        match resolve(game.def(), s, LEARNER, m) {
            Ok(c) => Now::Move(step, m, c),
            Err(_)
                if s.choice.is_some()
                    || s.priority.is_some()
                    || super::fight::waits_for(s).is_some()
                    || super::secret::waits_for(s).is_some() =>
            {
                Now::Aside
            }
            Err(_) => Now::Stuck(step),
        }
    }

    /// The opponents wait for the player to read a message.
    pub(crate) fn holds(&self, game: &Game) -> bool {
        matches!(self.now(game), Now::Read(_, false))
    }

    /// Why the player may not do this now, if they may not.
    pub(crate) fn refuses(&self, game: &Game, player: usize, c: &Command) -> Option<String> {
        if player != LEARNER || matches!(c, Command::Concede) {
            return None;
        }
        match self.now(game) {
            Now::Read(_, false) => Some("read the message first, then press Next".into()),
            Now::Move(step, asked, _) if !step.free => {
                let did = as_move(game.state(), c);
                (!did.is_some_and(|d| same(asked, &d)))
                    .then(|| "the tutorial asks for something else now".into())
            }
            _ => None,
        }
    }

    /// Note a command about to be applied; pass the result to [`Run::made`].
    pub(crate) fn note(game: &Game, c: &Command) -> (Option<TutorialMove>, u32) {
        (as_move(game.state(), c), game.state().turn)
    }

    pub(crate) fn made(&mut self, game: &Game, player: usize, note: (Option<TutorialMove>, u32)) {
        if let Some(t) = data(game.record()) {
            self.did(t, player, note.0.as_ref(), note.1);
        }
    }

    /// The player pressed Next (or skips a move that cannot be made).
    pub(crate) fn next(&mut self, game: &Game) {
        if matches!(self.now(game), Now::Read(..) | Now::Stuck(_)) {
            self.step += 1;
        }
    }

    /// What the script has an opponent do now, if it still does.
    pub(crate) fn scripted(&self, game: &Game, player: usize) -> Option<Command> {
        let s = game.state();
        data(game.record())?
            .script
            .iter()
            .skip(self.script)
            .filter(|x| x.turn == s.turn && x.player == player)
            .find_map(|x| resolve(game.def(), s, player, &x.action).ok())
    }

    /// Leave only what the step asks for in the player's list of actions.
    pub(crate) fn narrow(&self, game: &Game, a: &mut Actions) {
        a.concede = false;
        let now = self.now(game);
        let asked = match &now {
            Now::Read(_, false) => None,
            Now::Move(step, m, _) if !step.free => Some(*m),
            _ => return,
        };
        let s = game.state();
        let card = |i: &InstanceId, id: &str| card_of(s, *i) == id;
        a.play.retain_mut(|p| match asked {
            Some(TutorialMove::Play {
                card_id,
                zone,
                space,
                ..
            }) if card(&p.instance, card_id) => {
                if let Some(to) = space {
                    p.spaces.retain(|x| same_space(to, x));
                }
                if let Some(z) = zone {
                    p.zones.retain(|x| x == z);
                }
                !p.zones.is_empty()
            }
            _ => false,
        });
        a.activate.retain(|u| {
            matches!(asked, Some(TutorialMove::Activate { card_id, ability, .. })
                if card(&u.instance, card_id) && u.ability == *ability)
        });
        a.reveal.retain(
            |i| matches!(asked, Some(TutorialMove::Reveal { card_id }) if card(i, card_id)),
        );
        a.buy
            .retain(|i| matches!(asked, Some(TutorialMove::Buy { card_id }) if card(i, card_id)));
        a.pass &= asked == Some(&TutorialMove::Pass);
        a.next_phase &= asked == Some(&TutorialMove::NextPhase);
        a.end_turn &= asked == Some(&TutorialMove::EndTurn);
        a.draw &= asked == Some(&TutorialMove::Draw);
        a.choose &= matches!(asked, Some(TutorialMove::Choose { .. }));
    }

    /// The same for what the player can do in the combat system.
    pub(crate) fn narrow_fight(&self, game: &Game, c: &mut CombatMoves) {
        let now = self.now(game);
        let asked = match &now {
            Now::Read(_, false) => None,
            Now::Move(step, m, _) if !step.free => Some(*m),
            _ => return,
        };
        let s = game.state();
        let fits = |c: Command| {
            as_move(s, &c).is_some_and(|did| asked.is_some_and(|asked| same(asked, &did)))
        };
        c.attack.retain_mut(|a| {
            a.targets.retain(|t| {
                fits(Command::Attack {
                    instance: a.instance,
                    target: Some(*t),
                })
            });
            !a.targets.is_empty()
        });
        c.block.retain_mut(|b| {
            b.attackers.retain(|x| {
                fits(Command::Block {
                    instance: b.instance,
                    attacker: Some(*x),
                })
            });
            !b.attackers.is_empty()
        });
        c.fight_on &= matches!(
            asked,
            Some(TutorialMove::FightOn | TutorialMove::SplitDamage { .. })
        );
    }

    pub(crate) fn view(&self, game: &Game, v: &MatchView) -> Option<TutorialView> {
        let b = game.record().setup.board.as_ref()?;
        let t = b.data.tutorial.as_ref()?;
        let mut out = TutorialView {
            id: b.id.clone(),
            name: b.name.clone(),
            step: self.step.min(t.steps.len()),
            steps: t.steps.len(),
            state: TutorialState::Waiting,
            text: String::new(),
            free: false,
            point: None,
            to: None,
        };
        let point = |p: &Option<TutorialPoint>| p.as_ref().and_then(|p| spot(p, v));
        match self.now(game) {
            Now::Done => {
                out.state = TutorialState::Done;
                if self.step >= t.steps.len() {
                    out.text = t.ending.clone();
                }
            }
            Now::Waiting => {}
            Now::Aside => out.state = TutorialState::Aside,
            Now::Read(s, free) => {
                out.state = TutorialState::Read;
                out.text = s.text.clone();
                out.free = free;
                out.point = point(&s.point);
            }
            Now::Stuck(s) => {
                out.state = TutorialState::Stuck;
                out.text = s.text.clone();
                out.free = true;
                out.point = point(&s.point);
            }
            Now::Move(s, _, c) => {
                out.state = TutorialState::Move;
                out.text = s.text.clone();
                out.free = s.free;
                let (at, to) = used_by(&c, game, v);
                out.point = point(&s.point).or(at);
                out.to = to;
            }
        }
        Some(out)
    }
}

/// What the screen shows of the tutorial.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TutorialView {
    pub id: String,
    pub name: String,
    /// Steps done.
    pub step: usize,
    pub steps: usize,
    pub state: TutorialState,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The player may do anything, not only what the message says.
    pub free: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<Spot>,
    /// Where a card played goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Spot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TutorialState {
    /// The opponents are acting.
    Waiting,
    /// A message to read; Next goes on.
    Read,
    /// The match waits for the move the message asks for.
    Move,
    /// A question or a chance to respond that no step is about.
    Aside,
    /// The move asked for cannot be made now; the step can be skipped.
    Stuck,
    Done,
}

/// Something on the table to point at.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Spot {
    Card { instance: InstanceId },
    Zone { zone: String, owner: Option<usize> },
    Player { player: usize },
    Button { button: TutorialButton },
}

/// Where the thing a step names is on the table the player sees.
fn spot(p: &TutorialPoint, v: &MatchView) -> Option<Spot> {
    Some(match p {
        TutorialPoint::Card { card_id, player } => Spot::Card {
            instance: v
                .zones
                .iter()
                .flat_map(|z| z.cards.iter().flatten())
                .find(|c| c.card_id == *card_id && c.controller == *player)?
                .instance,
        },
        TutorialPoint::Zone { zone, player } => {
            let owner = v
                .zones
                .iter()
                .find(|z| z.zone == *zone && z.owner.is_none_or(|o| o == *player))?
                .owner;
            Spot::Zone {
                zone: zone.clone(),
                owner,
            }
        }
        TutorialPoint::Player { player } => Spot::Player { player: *player },
        TutorialPoint::Button { button } => Spot::Button { button: *button },
    })
}

/// What a command uses, and where a played card goes.
fn used_by(c: &Command, game: &Game, v: &MatchView) -> (Option<Spot>, Option<Spot>) {
    let button = |button| (Some(Spot::Button { button }), None);
    match c {
        Command::PlayCard { instance, zone, .. } => {
            let to = zone.as_ref().or_else(|| {
                let a = v.actions.as_ref()?;
                a.play
                    .iter()
                    .find(|p| p.instance == *instance)?
                    .zones
                    .first()
            });
            let to = to.and_then(|z| {
                spot(
                    &TutorialPoint::Zone {
                        zone: z.clone(),
                        player: LEARNER,
                    },
                    v,
                )
            });
            (
                Some(Spot::Card {
                    instance: *instance,
                }),
                to,
            )
        }
        Command::Activate { instance, .. }
        | Command::Reveal { instance }
        | Command::Discard { instance }
        | Command::Buy { instance } => (
            Some(Spot::Card {
                instance: *instance,
            }),
            None,
        ),
        Command::Choose { options } => {
            let pick = options
                .first()
                .and_then(|i| game.state().choice.as_ref()?.options.get(*i));
            let at = pick.map(|p| match p {
                TargetValue::Card { instance } => Spot::Card {
                    instance: *instance,
                },
                TargetValue::Player { player } => Spot::Player { player: *player },
            });
            (at, None)
        }
        Command::Attack { instance, target } => {
            let to = target.as_ref().map(|t| match t {
                TargetValue::Card { instance } => Spot::Card {
                    instance: *instance,
                },
                TargetValue::Player { player } => Spot::Player { player: *player },
            });
            let card = Spot::Card {
                instance: *instance,
            };
            (Some(card), to)
        }
        Command::Block { instance, attacker } => (
            Some(Spot::Card {
                instance: *instance,
            }),
            attacker.map(|instance| Spot::Card { instance }),
        ),
        Command::SplitDamage { attacker, .. } => (
            Some(Spot::Card {
                instance: *attacker,
            }),
            None,
        ),
        Command::FightOn => button(TutorialButton::FightOn),
        Command::NextPhase => button(TutorialButton::NextPhase),
        Command::EndTurn => button(TutorialButton::EndTurn),
        Command::Pass => button(TutorialButton::Pass),
        Command::DrawCard => button(TutorialButton::Draw),
        _ => (None, None),
    }
}

// --------------------------------------------------------------- recording

/// What a step that asks for this move says until the creator rewrites it.
fn wording(def: &GameDef, s: &MatchState, m: &TutorialMove) -> String {
    let name = |id: &str| def.card_name(id);
    match m {
        TutorialMove::Play {
            card_id,
            space: Some(to),
            ..
        } => format!(
            "Play {} on {}.",
            name(card_id),
            super::spaces::space_words(def, *to)
        ),
        TutorialMove::Play { card_id, .. } => format!("Play {}.", name(card_id)),
        TutorialMove::Attack { card_id, target } => match target {
            Some(TutorialPick::Card { card_id: at, .. }) => {
                format!("Attack {} with {}.", name(at), name(card_id))
            }
            Some(TutorialPick::Player { player }) => {
                format!("Attack Player {} with {}.", player + 1, name(card_id))
            }
            _ => format!("Attack with {}.", name(card_id)),
        },
        TutorialMove::StayBack { card_id } => {
            format!("Take {} out of the attack.", name(card_id))
        }
        TutorialMove::Block {
            card_id,
            attacker: Some(a),
            ..
        } => format!("Block {} with {}.", name(a), name(card_id)),
        TutorialMove::Block {
            card_id,
            none: true,
            ..
        } => format!("Don't block with {} after all.", name(card_id)),
        TutorialMove::Block { card_id, .. } => format!("Block with {}.", name(card_id)),
        TutorialMove::SplitDamage { card_id, .. } => {
            format!("Split the damage of {} among its blockers.", name(card_id))
        }
        TutorialMove::FightOn => match s.fight.as_ref().map(|f| f.step) {
            Some(FightStep::Blockers) => "Finish blocking.".into(),
            Some(FightStep::Split) => "Deal the damage.".into(),
            _ => "Send the attack.".into(),
        },
        TutorialMove::Activate {
            card_id, ability, ..
        } => {
            let what = s
                .instances
                .values()
                .find(|i| i.card_id == *card_id)
                .and_then(|i| {
                    values::usable_abilities(def, i)
                        .into_iter()
                        .find(|h| h.ability.id == *ability)
                })
                .map(|h| h.ability.name)
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| "the ability".into());
            format!("Use {what} of {}.", name(card_id))
        }
        TutorialMove::Choose { picks } => {
            let picks: Vec<String> = picks
                .iter()
                .flatten()
                .map(|p| match p {
                    TutorialPick::Card { card_id, .. } => name(card_id),
                    TutorialPick::Player { player: LEARNER } => "yourself".into(),
                    TutorialPick::Player { player } => format!("Player {}", player + 1),
                    TutorialPick::Answer { index } => s
                        .choice
                        .as_ref()
                        .and_then(|c| c.labels.get(*index).cloned())
                        .map_or("an answer".into(), |l| format!("\"{l}\"")),
                })
                .collect();
            if picks.is_empty() {
                "Choose nothing this time.".into()
            } else {
                format!("Choose {}.", picks.join(" and "))
            }
        }
        TutorialMove::HandOver { player } => format!("Let Player {} act.", player + 1),
        TutorialMove::NextPhase => "Go to the next phase.".into(),
        TutorialMove::EndTurn => "End your turn.".into(),
        TutorialMove::Pass => "You could respond here. Press Pass to let it happen.".into(),
        TutorialMove::Draw => "Draw a card.".into(),
        TutorialMove::Reveal { card_id } => format!("Turn {} face up.", name(card_id)),
        TutorialMove::Buy { card_id } => format!("Buy {}.", name(card_id)),
        TutorialMove::Discard { card_id } => {
            format!("You have too many cards. Discard {}.", name(card_id))
        }
    }
}

/// Turn the moves of the match on the bench into the steps and the script
/// of the tutorial it was started from. Messages of steps that ask for the
/// same moves as before are kept. Returns how many steps there are.
pub fn keep_recording(project: &Project, bench: &Bench) -> CoreResult<usize> {
    let record = bench.game().record();
    let id = match &record.setup.board {
        Some(b) if b.data.tutorial.is_some() => b.id.clone(),
        _ => return Err(refuse("this match did not start from a tutorial")),
    };
    let mut item = get_item(&project.db().conn(), SetupKind::Scenario, &id)?
        .ok_or_else(|| CoreError::NotFound("that tutorial no longer exists".into()))?;
    let mut d: ScenarioData = serde_json::from_value(item.data)
        .map_err(|e| refuse(format!("the tutorial could not be read: {e}")))?;
    let old = d.tutorial.take().unwrap_or_default();
    let mut kept = old.steps.into_iter().peekable();
    let mut on_track = true;
    let mut steps: Vec<TutorialStep> = vec![];
    let mut script = vec![];
    let def = bench.game().def_arc();
    let mut g = Game::new(def.clone(), record.setup.clone())
        .map_err(|e| refuse(format!("the match cannot be read: {e}")))?;
    for c in without_taken_back(&record.commands) {
        let s = g.state();
        let action = as_move(s, &c.command).ok_or_else(|| {
            refuse(
                "a tutorial cannot use testing tools such as drawing extra cards or changing numbers; undo them and play on",
            )
        })?;
        if c.player == LEARNER {
            if on_track {
                while let Some(s) = kept.next_if(|s| s.wait.is_none()) {
                    steps.push(s);
                }
            }
            let again =
                kept.next_if(|s| on_track && s.wait.as_ref().is_some_and(|w| same(w, &action)));
            on_track &= again.is_some();
            steps.push(again.unwrap_or_else(|| TutorialStep {
                text: wording(&def, s, &action),
                wait: Some(action),
                ..Default::default()
            }));
        } else {
            script.push(ScriptedMove {
                turn: s.turn,
                player: c.player,
                action,
            });
        }
        g.apply(c.player, c.command.clone())
            .map_err(|e| refuse(format!("the match cannot be read: {e}")))?;
    }
    if steps.is_empty() {
        return Err(refuse("play at least one move as Player 1 first"));
    }
    // Messages after the last move stay last.
    if on_track {
        while let Some(s) = kept.next_if(|s| s.wait.is_none()) {
            steps.push(s);
        }
    }
    let count = steps.len();
    d.tutorial = Some(TutorialData {
        steps,
        script,
        ..old_rest(old.ending, old.order)
    });
    item.data = serde_json::to_value(d)
        .map_err(|e| CoreError::Other(format!("the tutorial could not be saved: {e}")))?;
    crate::setup::save_item(
        project,
        SetupKind::Scenario,
        ItemInput {
            id: Some(item.id),
            name: item.name,
            data: item.data,
        },
    )?;
    Ok(count)
}

/// The moves of a recording, without cards that were placed face down and
/// taken back again.
fn without_taken_back(commands: &[RecordedCommand]) -> Vec<&RecordedCommand> {
    let mut out: Vec<&RecordedCommand> = vec![];
    for c in commands {
        if let Command::TakeBack { instance: back } = &c.command {
            let placed = out.iter().rposition(|x| {
                x.player == c.player
                    && matches!(&x.command, Command::PlayCard { instance, .. } if instance == back)
            });
            if let Some(i) = placed {
                out.remove(i);
                continue;
            }
        }
        out.push(c);
    }
    out
}

fn old_rest(ending: String, order: Option<u32>) -> TutorialData {
    TutorialData {
        ending,
        order,
        ..Default::default()
    }
}

// ---------------------------------------------------------------- checking

/// Whether a tutorial can be followed from the first step to the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TutorialCheck {
    /// The step (from 0) that does not work, and why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<StepProblem>,
    /// Steps before which the player has something to answer that no step
    /// is about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub asides: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepProblem {
    pub step: usize,
    pub why: String,
}

/// A tutorial ready to be followed away from the project.
pub struct TutorialJob {
    bench: Bench,
}

pub fn prepare(project: &Project, registry: &Registry, id: &str) -> CoreResult<TutorialJob> {
    Ok(TutorialJob {
        bench: Bench::start(project, registry, setup(project, id, "")?)?,
    })
}

impl TutorialJob {
    /// Follow every step as it is written. `think`: let the computer play
    /// where the script has nothing; without it the check ends there.
    pub fn run(mut self, think: bool) -> TutorialCheck {
        let b = &mut self.bench;
        b.hurry();
        let mut asides = vec![];
        let problem = |step: usize, why: String, asides: &Vec<usize>| TutorialCheck {
            problem: Some(StepProblem { step, why }),
            asides: asides.clone(),
        };
        let total = data(b.game().record()).map_or(0, |t| t.steps.len());
        if total == 0 {
            return problem(0, "the tutorial has no steps yet".into(), &asides);
        }
        for _ in 0..MAX_MOVES {
            let Some(run) = b.tutorial_run() else { break };
            let game = b.game();
            let command = match run.now(game) {
                Now::Done if run.step < total => {
                    return problem(
                        run.step,
                        "the match is already over before this step".into(),
                        &asides,
                    )
                }
                Now::Done => break,
                Now::Read(..) => {
                    b.tutorial_next();
                    continue;
                }
                Now::Move(_, _, c) => c,
                Now::Stuck(s) => {
                    let why = s
                        .wait
                        .as_ref()
                        .and_then(|m| resolve(game.def(), game.state(), LEARNER, m).err());
                    return problem(run.step, why.unwrap_or_default(), &asides);
                }
                Now::Aside => {
                    if asides.last() != Some(&run.step) {
                        asides.push(run.step);
                    }
                    match &game.state().choice {
                        Some(c) => Command::Choose {
                            options: (0..c.min as usize).collect(),
                        },
                        None if game.state().priority.is_some()
                            || super::secret::waits_for(game.state()).is_some() =>
                        {
                            Command::Pass
                        }
                        None => Command::FightOn,
                    }
                }
                Now::Waiting => {
                    let step = run.step;
                    if !think && !b.follows_script() {
                        break;
                    }
                    let before = b.game().record().commands.len();
                    let went = b.ai_step(Viewer::Player(LEARNER)).is_ok();
                    if !went || b.game().record().commands.len() == before {
                        return problem(
                            step,
                            "the opponent cannot go on before this step".into(),
                            &asides,
                        );
                    }
                    continue;
                }
            };
            let step = run.step;
            let error = match b.apply(LEARNER, command, Viewer::Player(LEARNER)) {
                Ok(v) => v.error,
                Err(e) => Some(e.to_string()),
            };
            if let Some(e) = error {
                return problem(step, e, &asides);
            }
        }
        TutorialCheck {
            problem: None,
            asides,
        }
    }
}
