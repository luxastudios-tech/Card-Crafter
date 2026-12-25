//! Tester feedback: a tester version of a published game lets its players
//! write a report file with a note and a replay of the match they are in,
//! and the creator reads those files back into the project.
//!
//! An installed game has ids of its own, so a report names every item of
//! the game by its key; reading it puts the project's own ids back. A report
//! holds only what the tester sees listed: the note, the name typed, the
//! game's version and the match.

use crate::addons::install;
use crate::engine::bench::{Bench, MatchNote, MAX_NOTE};
use crate::engine::card_tests::{differences, outcomes, Outcomes};
use crate::engine::{Game, MatchRecord};
use crate::error::{CoreError, CoreResult};
use crate::extensions::Registry;
use crate::fsutil::{now_iso, now_stamp, read_json, write_json_atomic};
use crate::project::Project;
use crate::setup::back;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "cfreport";
const FORMAT: &str = "homebrew-report";
const FORMAT_VERSION: u32 = 1;
/// A long match is well under a megabyte.
const MAX_FILE: u64 = 20 * 1024 * 1024;
const MAX_NAME: usize = 60;

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

fn unwritable(e: serde_json::Error) -> CoreError {
    CoreError::Other(format!("cannot write the report: {e}"))
}

/// A kind and key: what an item of a published game is called everywhere.
pub(crate) type ItemKey = (String, String);

/// The file a tester sends.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReportFile {
    format: String,
    format_version: u32,
    /// Told apart from every other report, so one is not added twice.
    id: String,
    game_id: String,
    game_name: String,
    game_version: String,
    written_at: String,
    #[serde(default)]
    tester: String,
    note: String,
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    played: Option<ReportedMatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReportedMatch {
    /// The turn it was when this was written.
    pub turn: u32,
    pub record: MatchRecord,
    /// Where the match stood, to notice that it goes differently now.
    pub outcomes: Outcomes,
    /// The game's items the match names, by the id used here.
    #[serde(default)]
    items: BTreeMap<String, ItemKey>,
}

/// A report kept in the project, in `matches/reports/`. The match uses the
/// project's own ids.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredReport {
    report: ReportFile,
    added_at: String,
    #[serde(default)]
    done: bool,
}

/// A report in the list.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReportSummary {
    /// File name in the project's `matches/reports/` folder.
    pub file: String,
    pub game_version: String,
    pub written_at: String,
    pub tester: String,
    pub note: String,
    /// The turn it was written on, when it has a match to watch.
    pub turn: Option<u32>,
    pub done: bool,
}

/// Which game a report is about.
pub struct ReportedGame<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub version: &'a str,
}

/// Replace every id in `v` that `new_id` knows, wherever it stands.
pub(crate) fn rename_ids(v: &mut Value, new_id: &dyn Fn(&str) -> Option<String>) {
    let rename = |s: &str| match back::front_of(s) {
        Some(front) => new_id(front).map(|n| format!("{n}{}", &s[front.len()..])),
        None => new_id(s),
    };
    match v {
        Value::String(s) => {
            if let Some(n) = rename(s) {
                *s = n;
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|x| rename_ids(x, new_id)),
        Value::Object(map) => {
            for (k, mut x) in std::mem::take(map) {
                rename_ids(&mut x, new_id);
                map.insert(rename(&k).unwrap_or(k), x);
            }
        }
        _ => {}
    }
}

impl ReportedMatch {
    /// A match of an installed game, with the keys of everything it names.
    pub(crate) fn of(project: &Project, game_id: &str, game: &Game) -> CoreResult<Self> {
        let keys: HashMap<String, ItemKey> = install::item_ids(project, game_id)?
            .into_iter()
            .map(|(key, id)| (id, key))
            .collect();
        let mut m = ReportedMatch {
            turn: game.state().turn,
            record: game.record().clone(),
            outcomes: outcomes(game),
            items: BTreeMap::new(),
        };
        let named = std::cell::RefCell::new(BTreeMap::new());
        rename_ids(&mut serde_json::to_value(&m).map_err(unwritable)?, &|id| {
            if let Some(k) = keys.get(id) {
                named.borrow_mut().insert(id.to_string(), k.clone());
            }
            None
        });
        m.items = named.into_inner();
        Ok(m)
    }

    /// Name every item by this project's own ids, found by their keys.
    pub(crate) fn use_ids(&mut self, ids: &HashMap<ItemKey, String>) -> CoreResult<()> {
        let items = std::mem::take(&mut self.items);
        let mut v = serde_json::to_value(&*self).map_err(unwritable)?;
        rename_ids(&mut v, &|id| ids.get(items.get(id)?).cloned());
        *self = serde_json::from_value(v).map_err(unwritable)?;
        Ok(())
    }
}

/// Write a tester's report to `dest`: the note, and the match being played
/// (or just finished) when there is one.
pub fn write_report(
    project: &Project,
    game: ReportedGame,
    bench: Option<&Bench>,
    tester: &str,
    note: &str,
    dest: &Path,
) -> CoreResult<PathBuf> {
    let note = note.trim();
    if note.is_empty() {
        return Err(refuse("write what happened first"));
    }
    let played = match bench {
        None => None,
        Some(b) => Some(ReportedMatch::of(project, game.id, b.game())?),
    };
    let file = ReportFile {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        id: uuid::Uuid::new_v4().to_string(),
        game_id: game.id.into(),
        game_name: game.name.into(),
        game_version: game.version.into(),
        written_at: now_iso(),
        tester: tester.trim().chars().take(MAX_NAME).collect(),
        note: note.chars().take(MAX_NOTE).collect(),
        played,
    };
    let mut path = dest.to_path_buf();
    if path.extension().is_none() {
        path.set_extension(EXTENSION);
    }
    write_json_atomic(&path, &file)?;
    Ok(path)
}

fn reports_dir(project: &Project) -> PathBuf {
    project.root().join("matches").join("reports")
}

fn report_path(project: &Project, file: &str) -> CoreResult<PathBuf> {
    let ok = file.ends_with(".json")
        && file.len() <= 80
        && !file.starts_with('.')
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !ok {
        return Err(refuse(format!("not a tester report: {file}")));
    }
    Ok(reports_dir(project).join(file))
}

/// Every stored report, newest first. Unreadable files are left out.
fn stored(project: &Project) -> Vec<(String, StoredReport)> {
    let Ok(entries) = std::fs::read_dir(reports_dir(project)) else {
        return vec![];
    };
    let mut out: Vec<(String, StoredReport)> = entries
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().to_string();
            report_path(project, &file).ok()?;
            Some((file, read_json(&e.path()).ok()?))
        })
        .collect();
    out.sort_by(|a, b| b.1.report.written_at.cmp(&a.1.report.written_at));
    out
}

pub fn list(project: &Project) -> Vec<ReportSummary> {
    stored(project)
        .into_iter()
        .map(|(file, r)| ReportSummary {
            file,
            game_version: r.report.game_version,
            written_at: r.report.written_at,
            tester: r.report.tester,
            note: r.report.note,
            turn: r.report.played.map(|m| m.turn),
            done: r.done,
        })
        .collect()
}

/// The keys this project's items were published under, for the game a
/// report is about.
fn published_ids(project: &Project, game_id: &str) -> CoreResult<HashMap<ItemKey, String>> {
    let conn = project.db().conn();
    let mut st =
        conn.prepare("SELECT kind, item_key, item_id FROM addon_export_keys WHERE addon_id = ?1")?;
    let rows = st.query_map([game_id], |r| {
        Ok((
            (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
            r.get::<_, String>(2)?,
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Read a tester's file into the project. Returns its file name there.
pub fn add(project: &Project, path: &Path) -> CoreResult<String> {
    if project.is_read_only() {
        return Err(refuse("the project is read-only"));
    }
    let size = std::fs::metadata(path)
        .map_err(|e| CoreError::Other(format!("cannot read the report: {e}")))?
        .len();
    if size > MAX_FILE {
        return Err(refuse("this file is too large to be a tester report"));
    }
    let bad = || refuse("this file is not a tester report");
    let raw: Value = read_json(path).map_err(|_| bad())?;
    if raw["format"] != FORMAT {
        return Err(bad());
    }
    if raw["formatVersion"].as_u64() > Some(FORMAT_VERSION as u64) {
        return Err(refuse(
            "this report was written by a newer version of Homebrew Player; update Homebrew to read it",
        ));
    }
    let mut report: ReportFile = serde_json::from_value(raw).map_err(|_| bad())?;
    let ours = crate::publish::published_game(project);
    if ours.as_ref().map(|(id, _)| id) != Some(&report.game_id) {
        return Err(refuse(format!(
            "this report is about \"{}\" ({}), which was not published from this project",
            report.game_name, report.game_id
        )));
    }
    if stored(project)
        .iter()
        .any(|(_, r)| r.report.id == report.id)
    {
        return Err(refuse("this report is already in the list"));
    }
    report.note = report.note.trim().chars().take(MAX_NOTE).collect();
    report.tester = report.tester.trim().chars().take(MAX_NAME).collect();
    if let Some(m) = &mut report.played {
        m.use_ids(&published_ids(project, &report.game_id)?)
            .map_err(|_| bad())?;
    }
    let dir = reports_dir(project);
    std::fs::create_dir_all(&dir)
        .map_err(|e| CoreError::Other(format!("cannot save the report: {e}")))?;
    let stamp = now_stamp();
    let file = (1..)
        .map(|n| match n {
            1 => format!("{stamp}.json"),
            n => format!("{stamp}-{n}.json"),
        })
        .find(|f| !dir.join(f).exists())
        .unwrap_or_default();
    write_json_atomic(
        &dir.join(&file),
        &StoredReport {
            report,
            added_at: now_iso(),
            done: false,
        },
    )?;
    Ok(file)
}

/// Mark a report as dealt with, or not.
pub fn set_done(project: &Project, file: &str, done: bool) -> CoreResult<()> {
    if project.is_read_only() {
        return Err(refuse("the project is read-only"));
    }
    let path = report_path(project, file)?;
    let mut r: StoredReport = read_json(&path)?;
    r.done = done;
    write_json_atomic(&path, &r)?;
    Ok(())
}

pub fn delete(project: &Project, file: &str) -> CoreResult<()> {
    if project.is_read_only() {
        return Err(refuse("the project is read-only"));
    }
    std::fs::remove_file(report_path(project, file)?)
        .map_err(|e| CoreError::Other(format!("cannot delete the report: {e}")))
}

/// Open the reported match on the test bench, on the game as it is now, with
/// the tester's note pinned to its last step. The second value says why the
/// match does not end as the tester saw it, when it does not.
pub fn open(
    project: &Project,
    registry: &Registry,
    file: &str,
) -> CoreResult<(Bench, Option<String>)> {
    let r: StoredReport = read_json(&report_path(project, file)?)?;
    let m = r
        .report
        .played
        .ok_or_else(|| refuse("this report has no match to watch"))?;
    let (mut bench, stopped) = Bench::from_record(project, registry, m.record)?;
    let changed = stopped.or_else(|| {
        let now = outcomes(bench.game());
        let diff = differences(bench.game().def(), &m.outcomes, &now);
        diff.first().map(|d| {
            format!(
                "Your game has changed since version {}, so this match goes differently now. {d}",
                r.report.game_version
            )
        })
    });
    bench.set_notes(vec![MatchNote {
        id: 1,
        step: bench.game().record().commands.len(),
        turn: bench.game().state().turn,
        text: match r.report.tester.as_str() {
            "" => r.report.note,
            who => format!("{who}: {}", r.report.note),
        },
    }]);
    Ok((bench, changed))
}
