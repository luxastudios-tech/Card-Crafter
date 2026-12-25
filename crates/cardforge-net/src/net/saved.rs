//! Matches kept on disk while they are played, so that both players can
//! close the app, or lose power, and go on later. Each file has one line of
//! what was agreed and then one line for everything that happened.

use super::{net_error, NetError};
use crate::client::{ClientHeader, ClientNote};
use crate::host::{HostHeader, HostNote};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// A player's place, on every player's computer.
const PLACE: &str = "place.jsonl";
/// The match itself, on the host's.
const MATCH: &str = "match.jsonl";

/// A match that can go on, for the screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedMatch {
    /// This computer runs it.
    pub hosting: bool,
    pub opponent: String,
    /// The game's version it is played with.
    pub version: String,
    /// When it began, in seconds since 1970.
    pub began: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PlaceHeader {
    pub hosting: bool,
    pub began: u64,
    /// The invite code to come back with; none for the host.
    pub code: Option<String>,
    pub place: ClientHeader,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MatchHeader {
    /// Where the invite code says the host is.
    pub port: u16,
    pub relay: Option<String>,
    pub name: String,
    pub on_lan: bool,
    pub kept: HostHeader,
}

pub(super) struct Kept<H, N> {
    pub header: H,
    pub notes: Vec<N>,
    keeper: Keeper,
}

/// The match kept in `dir`, if there is one that can go on.
pub fn saved(dir: &Path) -> Option<SavedMatch> {
    let kept: Kept<PlaceHeader, ClientNote> = read(&dir.join(PLACE))?;
    if kept.header.hosting && !dir.join(MATCH).exists() {
        return None;
    }
    let p = &kept.header.place;
    let other = p.seats.iter().enumerate().find(|(i, _)| *i != p.seat);
    Some(SavedMatch {
        hosting: kept.header.hosting,
        opponent: other.map(|(_, s)| s.name.clone()).unwrap_or_default(),
        version: p.game.version.clone(),
        began: kept.header.began,
    })
}

/// Give a kept match up.
pub fn forget(dir: &Path) -> Result<(), NetError> {
    for file in [PLACE, MATCH] {
        match std::fs::remove_file(dir.join(file)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(net_error(format!("the saved match can't be removed: {e}")))
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn read_place(dir: &Path) -> Option<Kept<PlaceHeader, ClientNote>> {
    read(&dir.join(PLACE))
}

pub(super) fn read_match(dir: &Path) -> Option<Kept<MatchHeader, HostNote>> {
    read(&dir.join(MATCH))
}

pub(super) fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map(|d| d.as_secs()).unwrap_or_default()
}

fn read<H: DeserializeOwned, N: DeserializeOwned>(path: &Path) -> Option<Kept<H, N>> {
    let bytes = std::fs::read(path).ok()?;
    let mut lines = bytes.split_inclusive(|b| *b == b'\n');
    let first = lines.next().filter(|l| l.ends_with(b"\n"))?;
    let header = serde_json::from_slice(first).ok()?;
    let mut good = first.len();
    let mut notes = vec![];
    for line in lines {
        // The app may have stopped in the middle of the last line.
        if !line.ends_with(b"\n") {
            break;
        }
        notes.push(serde_json::from_slice(line).ok()?);
        good += line.len();
    }
    Some(Kept {
        header,
        notes,
        keeper: Keeper {
            path: path.to_path_buf(),
            state: State::Kept(good as u64),
        },
    })
}

impl<H, N> Kept<H, N> {
    pub fn into_parts(self) -> (H, Vec<N>, Keeper) {
        (self.header, self.notes, self.keeper)
    }
}

/// Writes one of the files.
pub(super) struct Keeper {
    path: PathBuf,
    state: State,
}

enum State {
    /// Nothing is kept yet.
    New,
    /// There is a file from before, good up to here.
    Kept(u64),
    Open(File),
    /// It could not be written; the match goes on without.
    Off,
}

impl Keeper {
    pub fn place(dir: &Path) -> Keeper {
        Keeper::new(dir.join(PLACE))
    }

    pub fn of_match(dir: &Path) -> Keeper {
        Keeper::new(dir.join(MATCH))
    }

    fn new(path: PathBuf) -> Keeper {
        Keeper {
            path,
            state: State::New,
        }
    }

    /// Keep `notes`, and before the first ones the header. They are on the
    /// disk when this returns.
    pub fn keep<H: Serialize, N: Serialize>(
        &mut self,
        header: impl FnOnce() -> Option<H>,
        notes: &[N],
    ) {
        if let Err(e) = self.write(header, notes) {
            // A file with a gap would be worse than none.
            tracing::error!(error = %e, "the match can't be saved");
            self.state = State::Off;
            let _ = std::fs::remove_file(&self.path);
        }
    }

    /// Start the file over with another header and everything so far.
    pub fn replace<H: Serialize, N: Serialize>(
        &mut self,
        header: &H,
        notes: &[N],
    ) -> std::io::Result<()> {
        let next = self.path.with_extension("new");
        let mut whole = Keeper::new(next.clone());
        whole.write(|| Some(header), notes)?;
        let size = std::fs::metadata(&next)?.len();
        // Closed first: Windows does not rename an open file.
        drop(whole);
        std::fs::rename(&next, &self.path)?;
        self.state = State::Kept(size);
        Ok(())
    }

    fn write<H: Serialize, N: Serialize>(
        &mut self,
        header: impl FnOnce() -> Option<H>,
        notes: &[N],
    ) -> std::io::Result<()> {
        let mut text = vec![];
        match &self.state {
            State::Off => return Ok(()),
            State::Open(_) => {}
            State::New => {
                let Some(header) = header() else {
                    return Ok(());
                };
                if let Some(dir) = self.path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let mut options = OpenOptions::new();
                options.write(true).create(true).truncate(true);
                // It holds what the other player must not see.
                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
                self.state = State::Open(options.open(&self.path)?);
                line(&mut text, &header)?;
            }
            State::Kept(good) => {
                let good = *good;
                let mut file = OpenOptions::new().write(true).open(&self.path)?;
                file.set_len(good)?;
                std::io::Seek::seek(&mut file, std::io::SeekFrom::End(0))?;
                self.state = State::Open(file);
            }
        }
        for n in notes {
            line(&mut text, n)?;
        }
        if let (State::Open(file), false) = (&mut self.state, text.is_empty()) {
            file.write_all(&text)?;
            file.sync_data()?;
        }
        Ok(())
    }

    /// The match is over: nothing to come back to.
    pub fn done(&mut self) {
        self.state = State::Off;
        let _ = std::fs::remove_file(&self.path);
    }
}

fn line(out: &mut Vec<u8>, what: &impl Serialize) -> std::io::Result<()> {
    serde_json::to_writer(&mut *out, what)?;
    out.push(b'\n');
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_cut_off_in_the_middle_goes_on_after_its_last_whole_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep").join(PLACE);
        let mut k = Keeper::new(path.clone());
        k.keep(|| None::<u32>, &[1]);
        assert!(!path.exists(), "nothing is kept before the match begins");
        k.keep(|| Some(7), &[1]);
        k.keep(|| Some(8), &[2]);
        drop(k);
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"3").unwrap();
        let (header, notes, mut k) = read::<u32, u32>(&path).unwrap().into_parts();
        assert_eq!((header, notes), (7, vec![1, 2]));
        k.keep(|| Some(9), &[4]);
        let kept = read::<u32, u32>(&path).unwrap();
        assert_eq!((kept.header, kept.notes), (7, vec![1, 2, 4]));

        std::fs::write(&path, "7\n1\nnonsense\n2\n").unwrap();
        assert!(read::<u32, u32>(&path).is_none(), "damaged in the middle");
        k.done();
        assert!(!path.exists());
    }
}
