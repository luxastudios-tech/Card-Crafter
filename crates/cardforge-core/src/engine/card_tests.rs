//! Card tests: moves a creator recorded once, with the board they led to.
//! Running a test plays the same moves on the game as it is now and says
//! what came out differently.
//!
//! A test is a file in the project's `matches/tests/` folder, like a
//! replay: the match record and the expected result.

use super::bench::{game_def, Bench};
use super::*;
use crate::error::{CoreError, CoreResult};
use crate::extensions::Registry;
use crate::project::Project;
use std::path::PathBuf;

const FORMAT: u32 = 1;
const MAX_NAME: usize = 80;
/// Most differences listed for one test.
const MAX_DIFFERENCES: usize = 40;

/// One card at the end of a test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardFact {
    /// For messages only; a renamed card is still the same card.
    pub name: String,
    pub zone: ZoneRef,
    pub owner: usize,
    pub controller: usize,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tapped: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub face_down: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_to: Option<InstanceId>,
    /// The space of the board it stands on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Space>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, i64>,
    /// Cards in play: their numbers and keywords as they stand.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
}

/// Where a match stands, in the terms a creator cares about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcomes {
    pub turn: u32,
    pub active_player: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// Winners, once the match is over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winners: Option<Vec<usize>>,
    /// The question a player has to answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<String>,
    pub resources: Vec<BTreeMap<String, i64>>,
    pub pools: Vec<BTreeMap<String, i64>>,
    pub cards: BTreeMap<InstanceId, CardFact>,
    /// Match-wide states by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, i64>,
}

/// The stored file of a card test.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardTestFile {
    pub format: u32,
    pub name: String,
    pub saved_at: String,
    pub record: MatchRecord,
    pub expected: Outcomes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TestStatus {
    /// The same result as when it was recorded.
    Same,
    /// Every move still works, but something came out differently.
    Different,
    /// A move is refused now, so the test stops there.
    Stopped,
    /// The match cannot start, or the file cannot be read.
    CannotStart,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardTestResult {
    /// File name in the project's `matches/tests/` folder.
    pub file: String,
    pub name: String,
    pub saved_at: String,
    pub commands: usize,
    /// Cards the recorded moves play or use, by id.
    pub cards: Vec<String>,
    pub status: TestStatus,
    /// What is different, in words.
    pub messages: Vec<String>,
}

/// What the test compares in `game`.
pub fn outcomes(game: &Game) -> Outcomes {
    let (def, s) = (game.def(), game.state());
    Outcomes {
        turn: s.turn,
        active_player: s.active_player,
        phase: def.phase_ids().get(s.phase).cloned(),
        winners: match &s.status {
            Status::Playing => None,
            Status::Finished { winners, .. } => Some(winners.clone()),
        },
        waiting: s.choice.as_ref().map(|c| c.prompt.clone()),
        resources: s.players.iter().map(|p| p.resources.clone()).collect(),
        pools: s.players.iter().map(|p| p.pools.clone()).collect(),
        cards: s
            .instances
            .values()
            .map(|i| (i.id, card_fact(def, s, i)))
            .collect(),
        states: s.states.clone(),
    }
}

fn card_fact(def: &GameDef, s: &MatchState, i: &CardInstance) -> CardFact {
    let zone = &s.zones[i.zone];
    let card = def.cards.get(&i.card_id);
    let in_play =
        def.zone(&zone.zone_id).map(|z| z.role) == Some(crate::setup::model::ZoneRole::Play);
    let fields = card
        .and_then(|c| def.card_types.get(&c.card_type_id))
        .map(|(_, t)| t.fields.as_slice())
        .unwrap_or_default();
    CardFact {
        name: card.map(|c| c.name.clone()).unwrap_or_default(),
        zone: ZoneRef {
            zone: zone.zone_id.clone(),
            owner: zone.owner,
        },
        owner: i.owner,
        controller: i.controller,
        tapped: i.tapped,
        face_down: i.face_down,
        attached_to: i.attached_to,
        place: i.place,
        counters: i
            .counters
            .iter()
            .filter(|(_, n)| **n != 0)
            .map(|(k, n)| (k.clone(), *n))
            .collect(),
        values: if in_play {
            fields
                .iter()
                .filter(|f| f.kind == crate::setup::model::FieldKind::Number)
                .filter_map(|f| Some((f.id.clone(), values::number_value(def, i, &f.id)?)))
                .collect()
        } else {
            BTreeMap::new()
        },
        keywords: if in_play {
            let mut k: Vec<String> = values::keywords(def, i)
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            k.sort();
            k.dedup();
            k
        } else {
            vec![]
        },
    }
}

/// Everything that differs, in words. Things the game no longer has (a
/// deleted resource) count only when the test expected something of them.
pub fn differences(def: &GameDef, expected: &Outcomes, got: &Outcomes) -> Vec<String> {
    let mut out = vec![];
    let player = |p: usize| format!("Player {}", p + 1);
    if expected.winners != got.winners {
        let say = |w: &Option<Vec<usize>>| match w {
            None => "the match goes on".to_string(),
            Some(w) if w.is_empty() => "the match is a draw".to_string(),
            Some(w) => format!(
                "{} won",
                w.iter()
                    .map(|p| player(*p))
                    .collect::<Vec<_>>()
                    .join(" and ")
            ),
        };
        out.push(format!(
            "Now {}; before, {}.",
            say(&got.winners),
            say(&expected.winners)
        ));
    }
    if (expected.turn, expected.active_player, &expected.phase)
        != (got.turn, got.active_player, &got.phase)
    {
        let say = |o: &Outcomes| {
            format!(
                "turn {}, {}'s {}",
                o.turn,
                player(o.active_player),
                o.phase
                    .as_deref()
                    .map(|p| format!("{} phase", def.phase_name(p)))
                    .unwrap_or_else(|| "turn".into())
            )
        };
        out.push(format!("It ends in {}, not {}.", say(got), say(expected)));
    }
    if expected.waiting.is_some() != got.waiting.is_some() {
        out.push(match (&expected.waiting, &got.waiting) {
            (None, Some(q)) => format!("A player is now asked: \"{q}\"."),
            (Some(q), _) => format!("Nobody is asked \"{q}\" any more."),
            _ => String::new(),
        });
    }
    let amounts = |out: &mut Vec<String>,
                   a: &[BTreeMap<String, i64>],
                   b: &[BTreeMap<String, i64>],
                   name: &dyn Fn(&str) -> String| {
        for (p, (x, y)) in a.iter().zip(b).enumerate() {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                let (want, have) = (x.get(k), y.get(k));
                // Added to or taken out of the game since, and never used.
                if want.or(have).copied() == Some(0) && (want.is_none() || have.is_none()) {
                    continue;
                }
                if want.is_none() {
                    continue;
                }
                if want != have {
                    out.push(format!(
                        "{}'s {} is {}, not {}.",
                        player(p),
                        name(k),
                        have.map_or("gone".into(), |n| n.to_string()),
                        want.copied().unwrap_or(0)
                    ));
                }
            }
        }
    };
    amounts(&mut out, &expected.resources, &got.resources, &|k| {
        def.resource(k)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "resource".into())
    });
    amounts(&mut out, &expected.pools, &got.pools, &|k| {
        let e = def.elements.iter().find(|(id, _)| id == k);
        format!("{} pool", e.map_or("any element", |(_, n)| n.as_str()))
    });

    for (id, want) in &expected.states {
        // A state taken out of the game since is no change of result.
        let Some(have) = got.states.get(id).filter(|n| *n != want) else {
            continue;
        };
        out.push(format!(
            "{} is {}, not {}.",
            states::name(def, id),
            states::value_name(def, id, *have),
            states::value_name(def, id, *want)
        ));
    }

    let place = |z: &ZoneRef| match z.owner {
        Some(o) => format!("{}'s {}", player(o), def.zone_name(&z.zone)),
        None => def.zone_name(&z.zone).to_string(),
    };
    let ids: std::collections::BTreeSet<&InstanceId> =
        expected.cards.keys().chain(got.cards.keys()).collect();
    for id in ids {
        let (want, have) = match (expected.cards.get(id), got.cards.get(id)) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => {
                out.push(format!("{} is gone; it was in {}.", a.name, place(&a.zone)));
                continue;
            }
            (None, Some(b)) => {
                out.push(format!("{} is new, in {}.", b.name, place(&b.zone)));
                continue;
            }
            (None, None) => continue,
        };
        let who = format!("{} ({})", have.name, player(have.owner));
        if want.zone != have.zone {
            out.push(format!(
                "{who} is in {}, not {}.",
                place(&have.zone),
                place(&want.zone)
            ));
            // Its numbers in another place say nothing more.
            continue;
        }
        if want.controller != have.controller {
            out.push(format!(
                "{who} is controlled by {}, not {}.",
                player(have.controller),
                player(want.controller)
            ));
        }
        for (a, b, yes, no) in [
            (want.tapped, have.tapped, "tapped", "not tapped"),
            (want.face_down, have.face_down, "face down", "face up"),
        ] {
            if a != b {
                out.push(format!("{who} is {} now.", if b { yes } else { no }));
            }
        }
        if want.attached_to != have.attached_to {
            let on = |o: &Outcomes, h: Option<InstanceId>| {
                h.and_then(|h| o.cards.get(&h))
                    .map_or("nothing".to_string(), |c| c.name.clone())
            };
            out.push(format!(
                "{who} is attached to {}, not {}.",
                on(got, have.attached_to),
                on(expected, want.attached_to)
            ));
        }
        // A board added to the game later is no change of result.
        if let Some(a) = want.place.filter(|a| have.place != Some(*a)) {
            out.push(match have.place {
                Some(b) => format!(
                    "{who} stands on {}, not {}.",
                    spaces::space_words(def, b),
                    spaces::space_words(def, a)
                ),
                None => format!(
                    "{who} stands on no space, not on {}.",
                    spaces::space_words(def, a)
                ),
            });
        }
        for (label, a, b) in [
            ("counters", &want.counters, &have.counters),
            ("", &want.values, &have.values),
        ] {
            let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
            for k in keys {
                if a.get(k) == b.get(k) {
                    continue;
                }
                let name = if label.is_empty() {
                    field_label(def, k)
                } else {
                    format!("{k} {label}")
                };
                // A field added to the card type later is no change of result.
                if label.is_empty() && !a.contains_key(k) {
                    continue;
                }
                let say = |v: Option<&i64>| v.map_or("none".to_string(), |n| n.to_string());
                out.push(format!(
                    "{who} has {name} {}, not {}.",
                    say(b.get(k)),
                    say(a.get(k))
                ));
            }
        }
        for (list, other, verb) in [
            (&have.keywords, &want.keywords, "has"),
            (&want.keywords, &have.keywords, "no longer has"),
        ] {
            for k in list.iter().filter(|k| !other.contains(k)) {
                let name = def
                    .keywords
                    .iter()
                    .find(|(id, _, _)| id == k)
                    .map_or("a keyword", |(_, n, _)| n.as_str());
                out.push(format!("{who} {verb} {name}."));
            }
        }
    }
    out
}

fn field_label(def: &GameDef, field: &str) -> String {
    def.card_types
        .values()
        .flat_map(|(_, t)| &t.fields)
        .find(|f| f.id == field)
        .map_or_else(|| field.to_string(), |f| f.label.clone())
}

/// Cards the commands play or use, in order.
fn played_cards(game: &Game, record: &MatchRecord) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in &record.commands {
        let id = match &c.command {
            Command::PlayCard { instance, .. }
            | Command::Activate { instance, .. }
            | Command::Attack { instance, .. }
            | Command::Block { instance, .. } => instance,
            _ => continue,
        };
        let Some(i) = game.state().instances.get(id) else {
            continue;
        };
        let card = i.copied_from.as_deref().unwrap_or(&i.card_id);
        let card = crate::setup::back::front_of(card).unwrap_or(card);
        if !out.iter().any(|x| x == card) {
            out.push(card.to_string());
        }
    }
    out
}

fn tests_dir(project: &Project) -> PathBuf {
    project.root().join("matches").join("tests")
}

/// The path of a test, refusing anything but a plain `name.json` in the
/// tests folder.
fn test_path(project: &Project, file: &str) -> CoreResult<PathBuf> {
    let ok = file.ends_with(".json")
        && file.len() <= 80
        && !file.starts_with('.')
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !ok {
        return Err(CoreError::Validation(format!("not a card test: {file}")));
    }
    Ok(tests_dir(project).join(file))
}

fn read(project: &Project, file: &str) -> CoreResult<CardTestFile> {
    let t: CardTestFile = crate::fsutil::read_json(&test_path(project, file)?)?;
    if t.format > FORMAT {
        return Err(CoreError::Validation(
            "this test was made by a newer version of Homebrew".into(),
        ));
    }
    Ok(t)
}

fn write(project: &Project, file: &str, t: &CardTestFile) -> CoreResult<()> {
    if project.is_read_only() {
        return Err(CoreError::Validation("the project is read-only".into()));
    }
    let path = test_path(project, file)?;
    std::fs::create_dir_all(tests_dir(project))
        .map_err(|e| CoreError::Other(format!("cannot save the card test: {e}")))?;
    crate::fsutil::write_json_atomic(&path, t)?;
    Ok(())
}

fn test_name(name: &str) -> CoreResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CoreError::Validation("give the card test a name".into()));
    }
    Ok(name.chars().take(MAX_NAME).collect())
}

/// The moves of `game` from step `from` on, as a match of their own that
/// starts on the board at that step.
fn from_step(game: &Game, from: usize) -> Result<MatchRecord, String> {
    let record = game.record();
    if from == 0 {
        return Ok(record.clone());
    }
    let mut start =
        Game::new(game.shared_def(), record.setup.clone()).map_err(|e| e.to_string())?;
    for c in &record.commands[..from] {
        start
            .apply(c.player, c.command.clone())
            .map_err(|e| e.to_string())?;
    }
    let data = board::capture_numbered(start.def(), start.state())?;
    let setup = MatchSetup {
        seed: rng::unseed(start.state().rng),
        decks: vec![vec![]; record.setup.decks.len()],
        first_player: None,
        leaders: vec![],
        secondary: vec![],
        board: Some(Box::new(crate::setup::scenario::ScenarioSnapshot {
            id: String::new(),
            name: String::new(),
            data,
        })),
        ..record.setup.clone()
    };
    Ok(MatchRecord {
        setup,
        commands: record.commands[from..].to_vec(),
        ..record.clone()
    })
}

/// Save the running match's moves from step `from` to step `to` (none: the
/// end) as a test, with where they led as the expected result.
pub fn save(
    project: &Project,
    bench: &Bench,
    name: &str,
    from: usize,
    to: Option<usize>,
) -> CoreResult<String> {
    let name = test_name(name)?;
    let live = bench.game();
    let all = live.record().commands.len();
    let to = to.unwrap_or(all).min(all);
    if from >= to {
        return Err(CoreError::Validation(
            "a card test needs at least one move; play the card first".into(),
        ));
    }
    let mut game = Game::new(live.shared_def(), live.record().setup.clone())
        .map_err(|e| CoreError::Validation(e.to_string()))?;
    for c in &live.record().commands[..to] {
        game.apply(c.player, c.command.clone())
            .map_err(|e| CoreError::Validation(e.to_string()))?;
    }
    let expected = outcomes(&game);
    let record = from_step(&game, from)
        .map_err(|e| CoreError::Validation(format!("the test cannot start at that step: {e}")))?;
    // The shortened match must end the same, or the test would fail at once.
    let same = Game::replay(live.shared_def(), &record)
        .is_ok_and(|g| differences(live.def(), &expected, &outcomes(&g)).is_empty());
    let record = if same { record } else { game.record().clone() };
    let mut file = format!("{}.json", crate::fsutil::now_stamp());
    let mut n = 2;
    while tests_dir(project).join(&file).exists() {
        file = format!("{}-{n}.json", crate::fsutil::now_stamp());
        n += 1;
    }
    write(
        project,
        &file,
        &CardTestFile {
            format: FORMAT,
            name,
            saved_at: crate::fsutil::now_iso(),
            record,
            expected,
        },
    )?;
    Ok(file)
}

/// Every test file, newest first.
pub fn list(project: &Project) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(tests_dir(project)) else {
        return vec![];
    };
    let mut out: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|f| test_path(project, f).is_ok())
        .collect();
    out.sort_by(|a, b| b.cmp(a));
    out
}

/// Tests read from the project, ready to run away from it (running them
/// takes no lock on the project).
pub struct TestRun {
    /// The game as each format the tests use plays it.
    defs: BTreeMap<Option<String>, Result<Arc<GameDef>, String>>,
    tests: Vec<(String, Result<CardTestFile, String>)>,
}

/// Read the project's tests, or only `file`.
pub fn prepare(project: &Project, registry: &Registry, file: Option<&str>) -> TestRun {
    let files = match file {
        Some(f) => vec![f.to_string()],
        None => list(project),
    };
    let tests: Vec<_> = files
        .into_iter()
        .map(|f| {
            let t = read(project, &f).map_err(|e| e.to_string());
            (f, t)
        })
        .collect();
    // Building the game is the slow part: once for each format used.
    let mut defs = BTreeMap::new();
    for t in tests.iter().filter_map(|(_, t)| t.as_ref().ok()) {
        let format = &t.record.setup.format;
        if !defs.contains_key(format) {
            let def = game_def(project, registry, format.as_deref()).map_err(|e| e.to_string());
            defs.insert(format.clone(), def);
        }
    }
    TestRun { defs, tests }
}

impl TestRun {
    pub fn run(self) -> Vec<CardTestResult> {
        let defs = self.defs;
        self.tests
            .into_iter()
            .map(|(file, t)| match t {
                Ok(t) => run_one(&defs[&t.record.setup.format], file, &t),
                Err(e) => CardTestResult {
                    name: file.clone(),
                    file,
                    saved_at: String::new(),
                    commands: 0,
                    cards: vec![],
                    status: TestStatus::CannotStart,
                    messages: vec![format!("The test could not be read: {e}")],
                },
            })
            .collect()
    }
}

fn run_one(def: &Result<Arc<GameDef>, String>, file: String, t: &CardTestFile) -> CardTestResult {
    let mut out = CardTestResult {
        file,
        name: t.name.clone(),
        saved_at: t.saved_at.clone(),
        commands: t.record.commands.len(),
        cards: vec![],
        status: TestStatus::CannotStart,
        messages: vec![],
    };
    let started = match def {
        Ok(d) => Game::new(d.clone(), t.record.setup.clone()).map_err(|e| e.to_string()),
        Err(e) => Err(e.clone()),
    };
    let mut game = match started {
        Ok(g) => g,
        Err(e) => {
            out.messages.push(format!("The match cannot start: {e}"));
            return out;
        }
    };
    for (i, c) in t.record.commands.iter().enumerate() {
        if let Err(e) = game.apply(c.player, c.command.clone()) {
            out.cards = played_cards(&game, &t.record);
            out.status = TestStatus::Stopped;
            out.messages.push(format!(
                "Move {} of {} is refused now: {e}",
                i + 1,
                t.record.commands.len()
            ));
            return out;
        }
    }
    out.cards = played_cards(&game, &t.record);
    let mut diff = differences(game.def(), &t.expected, &outcomes(&game));
    out.status = if diff.is_empty() {
        TestStatus::Same
    } else {
        TestStatus::Different
    };
    if diff.len() > MAX_DIFFERENCES {
        let more = diff.len() - MAX_DIFFERENCES;
        diff.truncate(MAX_DIFFERENCES);
        diff.push(format!("And {more} more."));
    }
    out.messages = diff;
    out
}

/// The result as it is now is right: expect it from now on. Refused when a
/// move no longer works, because then there is no result to expect.
pub fn accept(project: &Project, registry: &Registry, file: &str) -> CoreResult<()> {
    let mut t = read(project, file)?;
    let def = game_def(project, registry, t.record.setup.format.as_deref())?;
    let game = Game::replay(def, &t.record)
        .map_err(|e| CoreError::Validation(format!("this test no longer plays to its end: {e}")))?;
    t.expected = outcomes(&game);
    write(project, file, &t)
}

pub fn rename(project: &Project, file: &str, name: &str) -> CoreResult<()> {
    let mut t = read(project, file)?;
    t.name = test_name(name)?;
    write(project, file, &t)
}

pub fn delete(project: &Project, file: &str) -> CoreResult<()> {
    if project.is_read_only() {
        return Err(CoreError::Validation("the project is read-only".into()));
    }
    std::fs::remove_file(test_path(project, file)?)
        .map_err(|e| CoreError::Other(format!("cannot delete the card test: {e}")))
}

/// Open a test as the bench match, to watch it move by move on the game as
/// it is now. The second value says where it stops, when it does.
pub fn open(
    project: &Project,
    registry: &Registry,
    file: &str,
) -> CoreResult<(Bench, Option<String>)> {
    Bench::from_record(project, registry, read(project, file)?.record)
}
