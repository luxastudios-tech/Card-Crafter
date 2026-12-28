//! The terms of use and the record of who agreed to which version.
//!
//! The text is `TERMS.txt` at the root of the repository; the installer shows
//! the same file. Agreements are kept in `terms.json` beside `config.json`, in
//! a file of their own, so that resetting the settings does not lose them.

use crate::error::CoreResult;
use crate::fsutil::{now_iso, now_stamp, write_json_atomic};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

/// The version people are asked to agree to. Raise it, and the version line in
/// `TERMS.txt`, whenever the text changes: everyone is then asked again.
pub const VERSION: u32 = 1;
const TEXT: &str = include_str!("../../../TERMS.txt");

/// The terms, with the same line ends on every computer.
pub fn text() -> String {
    TEXT.replace("\r\n", "\n")
}

/// SHA-256 of [`text`], kept with each agreement to show what was agreed to.
pub fn text_hash() -> String {
    hex::encode(Sha256::digest(text().as_bytes()))
}

/// One "I agree".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Agreement {
    pub version: u32,
    pub text_sha256: String,
    pub agreed_at: String,
    pub app_version: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    agreements: Vec<Agreement>,
}

/// Reads and writes `terms.json`.
#[derive(Debug, Clone)]
pub struct TermsStore {
    path: PathBuf,
}

impl TermsStore {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            path: config_dir.join("terms.json"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every agreement on this computer, oldest first. A missing or damaged
    /// record counts as none, so the person is asked again.
    pub fn agreements(&self) -> Vec<Agreement> {
        self.read().unwrap_or_default().agreements
    }

    fn read(&self) -> Option<Record> {
        serde_json::from_slice(&fs::read(&self.path).ok()?).ok()
    }

    /// The agreement to the version in force, if there is one.
    pub fn current(&self) -> Option<Agreement> {
        self.agreements()
            .into_iter()
            .rfind(|a| a.version == VERSION)
    }

    /// Write down that the person agreed to the version in force. Agreeing
    /// again changes nothing; earlier agreements are kept.
    pub fn agree(&self, app_version: &str) -> CoreResult<Agreement> {
        if let Some(a) = self.current() {
            return Ok(a);
        }
        let record = self.read();
        if record.is_none() && self.path.exists() {
            let kept = self
                .path
                .with_file_name(format!("terms.damaged-{}.json", now_stamp()));
            let _ = fs::rename(&self.path, kept);
        }
        let mut record = record.unwrap_or_default();
        let agreement = Agreement {
            version: VERSION,
            text_sha256: text_hash(),
            agreed_at: now_iso(),
            app_version: app_version.into(),
        };
        record.agreements.push(agreement.clone());
        write_json_atomic(&self.path, &record)?;
        Ok(agreement)
    }
}
