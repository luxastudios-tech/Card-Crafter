//! Replays in Homebrew Player: the last matches of a game whose creator
//! turned them on (`rules.table.replays`), kept to watch again and to share
//! as a file.
//!
//! A replay names the game's items by their published keys, so it survives
//! an update of the game and works on another computer. It is only shown
//! when it plays out exactly as it did: a file from someone else must come
//! from the same version of the game, and a match that ends differently now
//! is refused instead of showing something that never happened.

use crate::addons::install;
use crate::engine::bench::Bench;
use crate::engine::theater::Theater;
use crate::engine::{puzzle, tutorial, Status, ENGINE_RULES_VERSION};
use crate::error::{CoreError, CoreResult};
use crate::extensions::Registry;
use crate::feedback::ReportedMatch;
use crate::fsutil::{now_iso, now_stamp, read_json, write_json_atomic};
use crate::player::{InstalledGame, Library};
use crate::project::Project;
use crate::setup::refs::State;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "cfreplay";
const FORMAT: &str = "homebrew-replay";
const FORMAT_VERSION: u32 = 1;
/// Matches kept besides the ones the player marked to keep.
pub const KEEP_LAST: usize = 20;
/// A long match is well under a megabyte.
const MAX_FILE: u64 = 20 * 1024 * 1024;

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// A stored replay, and the file a player shares.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplayFile {
    format: String,
    format_version: u32,
    game_id: String,
    game_name: String,
    game_version: String,
    played_at: String,
    players: Vec<String>,
    winners: Vec<usize>,
    /// Kept until the player removes it. Not part of a shared file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    favorite: bool,
    #[serde(rename = "match")]
    played: ReportedMatch,
}

/// A replay in the list.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptReplay {
    /// File name in the game's replays folder.
    pub file: String,
    pub game_version: String,
    pub played_at: String,
    /// The players' names, empty where nobody typed one.
    pub players: Vec<String>,
    pub winners: Vec<usize>,
    pub turns: u32,
    pub favorite: bool,
}

/// What to watch in the Player.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum ReplaySource {
    /// One of the player's own.
    Kept { file: String },
    /// A file someone shared.
    Shared { path: PathBuf },
}

impl Library {
    fn replay_path(&self, game_id: &str, file: &str) -> CoreResult<PathBuf> {
        let ok = file.ends_with(".json")
            && file.len() <= 80
            && !file.starts_with('.')
            && file
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        if !ok {
            return Err(refuse(format!("not a replay: {file}")));
        }
        Ok(self.replays_dir(game_id)?.join(file))
    }

    /// Every stored replay, newest first. Unreadable files are left out.
    fn stored_replays(&self, game_id: &str) -> CoreResult<Vec<(String, ReplayFile)>> {
        let Ok(entries) = std::fs::read_dir(self.replays_dir(game_id)?) else {
            return Ok(vec![]);
        };
        let mut out: Vec<(String, ReplayFile)> = entries
            .flatten()
            .filter_map(|e| {
                let file = e.file_name().to_string_lossy().to_string();
                self.replay_path(game_id, &file).ok()?;
                Some((file, read_json(&e.path()).ok()?))
            })
            .collect();
        out.sort_by(|a, b| (&b.1.played_at, &b.0).cmp(&(&a.1.played_at, &a.0)));
        Ok(out)
    }

    /// Keep a finished match, in games that keep them. Safe to call again.
    /// The oldest matches beyond the last [`KEEP_LAST`] go, except favorites.
    pub fn keep_replay(&self, game_id: &str, project: &Project, bench: &Bench) -> CoreResult<()> {
        let game = bench.game();
        let Status::Finished { winners, .. } = &game.state().status else {
            return Ok(());
        };
        // Puzzles and tutorials are not matches of the player's own.
        if puzzle::is_puzzle(game.record())
            || tutorial::is_tutorial(game.record())
            || !State::load(&project.db().conn())?.rules.table.replays
        {
            return Ok(());
        }
        let stored = self.stored_replays(game_id)?;
        let record = game.record();
        let known = |r: &ReplayFile| {
            r.played.record.setup.seed == record.setup.seed
                && r.played.record.commands.len() == record.commands.len()
                && r.played.turn == game.state().turn
        };
        if stored.iter().any(|(_, r)| known(r)) {
            return Ok(());
        }
        let installed = self.get(game_id)?;
        let seats = &record.setup.seats;
        let replay = ReplayFile {
            format: FORMAT.into(),
            format_version: FORMAT_VERSION,
            game_id: game_id.into(),
            game_name: installed.name,
            game_version: installed.version,
            played_at: now_iso(),
            players: (0..game.state().players.len())
                .map(|p| seats.get(p).map(|s| s.name.clone()).unwrap_or_default())
                .collect(),
            winners: winners.clone(),
            favorite: false,
            played: ReportedMatch::of(project, game_id, game)?,
        };
        let dir = self.replays_dir(game_id)?;
        std::fs::create_dir_all(&dir).map_err(|e| CoreError::io(&dir, e))?;
        let stamp = now_stamp();
        let path = (1..)
            .map(|n| match n {
                1 => dir.join(format!("{stamp}.json")),
                n => dir.join(format!("{stamp}-{n}.json")),
            })
            .find(|p| !p.exists())
            .expect("a free name");
        write_json_atomic(&path, &replay)?;
        for (file, _) in stored
            .iter()
            .filter(|(_, r)| !r.favorite)
            .skip(KEEP_LAST - 1)
        {
            let _ = std::fs::remove_file(dir.join(file));
        }
        Ok(())
    }

    pub fn replays(&self, game_id: &str) -> CoreResult<Vec<KeptReplay>> {
        Ok(self
            .stored_replays(game_id)?
            .into_iter()
            .map(|(file, r)| KeptReplay {
                file,
                game_version: r.game_version,
                played_at: r.played_at,
                players: r.players,
                winners: r.winners,
                turns: r.played.turn,
                favorite: r.favorite,
            })
            .collect())
    }

    /// Keep a replay for good, or let it go with the other old ones.
    pub fn favorite_replay(&self, game_id: &str, file: &str, favorite: bool) -> CoreResult<()> {
        let path = self.replay_path(game_id, file)?;
        let mut r: ReplayFile = read_json(&path)?;
        r.favorite = favorite;
        write_json_atomic(&path, &r)
    }

    pub fn delete_replay(&self, game_id: &str, file: &str) -> CoreResult<()> {
        let path = self.replay_path(game_id, file)?;
        std::fs::remove_file(&path).map_err(|e| CoreError::io(&path, e))
    }

    /// Write a replay for someone else to watch. It shows both hands.
    pub fn share_replay(&self, game_id: &str, file: &str, dest: &Path) -> CoreResult<PathBuf> {
        let mut r: ReplayFile = read_json(&self.replay_path(game_id, file)?)?;
        r.favorite = false;
        let mut path = dest.to_path_buf();
        if path.extension().is_none() {
            path.set_extension(EXTENSION);
        }
        write_json_atomic(&path, &r)?;
        Ok(path)
    }

    /// Set up a replay for watching, or say why it cannot be shown.
    pub fn watch_replay(
        &self,
        game_id: &str,
        project: &Project,
        registry: &Registry,
        source: &ReplaySource,
    ) -> CoreResult<Theater> {
        let installed = self.get(game_id)?;
        let r = match source {
            ReplaySource::Kept { file } => read_json(&self.replay_path(game_id, file)?)?,
            ReplaySource::Shared { path } => read_shared(path, &installed)?,
        };
        let mut played = r.played;
        played.use_ids(&install::item_ids(project, game_id)?)?;
        let theater = Theater::open(project, registry, played.record, Some(&played.outcomes));
        if let Ok(t) = &theater {
            if t.info().changed.is_none() {
                return theater;
            }
        }
        Err(refuse(if r.game_version == installed.version {
            "this replay does not play out the way the match did, so it is not shown".into()
        } else {
            format!(
                "this match was played on version {} of {}; version {} plays it differently, so it cannot be shown",
                r.game_version, installed.name, installed.version
            )
        }))
    }
}

/// A shared file, checked to be of the installed game and version.
fn read_shared(path: &Path, installed: &InstalledGame) -> CoreResult<ReplayFile> {
    let size = std::fs::metadata(path)
        .map_err(|e| CoreError::io(path, e))?
        .len();
    if size > MAX_FILE {
        return Err(refuse("this file is too large to be a replay"));
    }
    let bad = || refuse("this file is not a replay");
    let raw: Value = read_json(path).map_err(|_| bad())?;
    if raw["format"] != FORMAT {
        return Err(bad());
    }
    let newer = "this replay was saved by a newer version of Homebrew Player; update it to watch";
    if raw["formatVersion"].as_u64() > Some(FORMAT_VERSION as u64) {
        return Err(refuse(newer));
    }
    let r: ReplayFile = serde_json::from_value(raw).map_err(|_| bad())?;
    if r.game_id != installed.id {
        return Err(refuse(format!(
            "this is a replay of another game, \"{}\"",
            r.game_name
        )));
    }
    if r.game_version != installed.version {
        return Err(refuse(format!(
            "this replay is from version {} of {}, and you have version {}; both need the same version to watch it",
            r.game_version, installed.name, installed.version
        )));
    }
    if r.played.record.rules_version > ENGINE_RULES_VERSION {
        return Err(refuse(newer));
    }
    Ok(r)
}
