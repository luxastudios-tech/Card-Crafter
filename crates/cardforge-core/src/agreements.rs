//! The record of every "I agree" on this computer: `agreements/agreements.json`
//! in the app's data folder, with each agreed text beside it, by its hash.
//!
//! Entries are signed with a key made on this computer, and each one carries
//! the hash of the one before. The end of the list is signed as well. An
//! entry that was changed, added by hand, moved or removed is noticed: the
//! record then counts for nothing, is set aside, and the person is asked again.
//!
//! This shows edits; it cannot prevent them. Whoever controls the computer
//! also controls the key.

use crate::error::{CoreError, CoreResult};
use crate::fsutil::{atomic_write, now_iso, now_stamp, write_json_atomic};
use crate::publish::key::{verify, KeyStore, PublisherKey};
use crate::terms::Terms;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

/// One "I agree".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Agreement {
    pub number: usize,
    pub document: String,
    pub title: String,
    pub version: String,
    pub text_sha256: String,
    /// The boxes the person ticked.
    pub statements: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher_key: Option<String>,
    /// UTC, by this computer's clock.
    pub agreed_at: String,
    pub app_version: String,
    /// SHA-256 of the entry before; empty for the first.
    pub previous: String,
}

/// The entry's exact words, as they were signed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signed {
    content: String,
    signature: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Record {
    about: String,
    public_key: String,
    entries: Vec<Signed>,
    /// Signature over the number of entries and the hash of the last one.
    seal: String,
}

const ABOUT: &str = "Homebrew's record of the terms agreed to on this computer. It is signed: any change makes it invalid, and Homebrew asks again.";

fn hash(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

fn seal_of(entries: &[Signed]) -> String {
    let last = entries.last().map_or(String::new(), |e| hash(&e.content));
    format!("{} {last}", entries.len())
}

impl Record {
    /// Every entry, or `None` when anything was changed.
    fn checked(&self, key: &PublisherKey) -> Option<Vec<Agreement>> {
        let public = key.public_key();
        let good = |text: &str, sig: &str| verify(&public, text.as_bytes(), sig);
        if self.public_key != public || !good(&seal_of(&self.entries), &self.seal) {
            return None;
        }
        let mut out: Vec<Agreement> = vec![];
        let mut previous = String::new();
        for (i, e) in self.entries.iter().enumerate() {
            let a: Agreement = serde_json::from_str(&e.content).ok()?;
            if !good(&e.content, &e.signature) || a.number != i + 1 || a.previous != previous {
                return None;
            }
            previous = hash(&e.content);
            out.push(a);
        }
        Some(out)
    }
}

/// Reads and adds to the record.
#[derive(Debug, Clone)]
pub struct AgreementLog {
    dir: PathBuf,
    keys: KeyStore,
}

impl AgreementLog {
    /// `data_dir`: the app's own folder, never a project.
    pub fn new(data_dir: &Path) -> Self {
        let dir = data_dir.join("agreements");
        Self {
            keys: KeyStore::at(&dir),
            dir,
        }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join("agreements.json")
    }

    fn read(&self) -> Option<(PublisherKey, Record, Vec<Agreement>)> {
        let key = self.keys.load().ok()??;
        let record: Record = serde_json::from_slice(&fs::read(self.path()).ok()?).ok()?;
        let list = record.checked(&key)?;
        Some((key, record, list))
    }

    /// Every agreement, oldest first; none when the record was changed.
    pub fn list(&self) -> Vec<Agreement> {
        self.read().map(|(_, _, l)| l).unwrap_or_default()
    }

    /// There is a record, and it is not as Homebrew wrote it.
    pub fn changed(&self) -> bool {
        self.path().exists() && self.read().is_none()
    }

    /// The agreement to exactly this text, if there is one.
    pub fn current(&self, t: &Terms) -> Option<Agreement> {
        let text = t.text_sha256();
        (self.list().into_iter()).rfind(|a| {
            a.document == t.document
                && a.text_sha256 == text
                && a.publisher_key == t.publisher_key
                // A creator's terms stay agreed to from one version of the
                // game to the next while the text is the same.
                && (t.publisher_key.is_some() || a.version == t.version)
        })
    }

    /// Fails unless the person agreed to this text.
    pub fn require(&self, t: &Terms) -> CoreResult<()> {
        match self.current(t) {
            Some(_) => Ok(()),
            None => Err(CoreError::Validation(format!(
                "agree to \"{}\" first",
                t.title
            ))),
        }
    }

    /// Write down that the person agreed. `text_sha256` is the text they were
    /// shown. Agreeing again changes nothing; earlier agreements are kept.
    pub fn agree(&self, t: &Terms, text_sha256: &str, app_version: &str) -> CoreResult<Agreement> {
        if text_sha256 != t.text_sha256() {
            return Err(CoreError::Validation(
                "the terms have changed since they were shown; read them again".into(),
            ));
        }
        if let Some(a) = self.current(t) {
            return Ok(a);
        }
        let (key, mut record, list) = match self.read() {
            Some(x) => x,
            None => self.start_anew()?,
        };
        let agreement = Agreement {
            number: list.len() + 1,
            document: t.document.clone(),
            title: t.title.clone(),
            version: t.version.clone(),
            text_sha256: text_sha256.into(),
            statements: t.statements.clone(),
            publisher_key: t.publisher_key.clone(),
            agreed_at: now_iso(),
            app_version: app_version.into(),
            previous: (record.entries.last()).map_or(String::new(), |e| hash(&e.content)),
        };
        let content =
            serde_json::to_string(&agreement).map_err(|e| CoreError::Other(e.to_string()))?;
        record.entries.push(Signed {
            signature: key.sign(content.as_bytes()),
            content,
        });
        record.seal = key.sign(seal_of(&record.entries).as_bytes());
        atomic_write(
            &self.dir.join("texts").join(format!("{text_sha256}.txt")),
            t.text.as_bytes(),
        )?;
        write_json_atomic(&self.path(), &record)?;
        Ok(agreement)
    }

    /// A new record. One that was changed, or whose key is gone, is kept
    /// under another name.
    fn start_anew(&self) -> CoreResult<(PublisherKey, Record, Vec<Agreement>)> {
        let stamp = now_stamp();
        for p in [self.path(), self.keys.path()] {
            if p.exists() {
                let stem = p.file_stem().unwrap_or_default().to_string_lossy();
                let aside = p.with_file_name(format!("{stem}.changed-{stamp}.json"));
                fs::rename(&p, aside).map_err(|e| CoreError::io(&p, e))?;
            }
        }
        let key = self.keys.create("Agreements")?;
        let record = Record {
            about: ABOUT.into(),
            public_key: key.public_key(),
            ..Default::default()
        };
        Ok((key, record, vec![]))
    }
}
