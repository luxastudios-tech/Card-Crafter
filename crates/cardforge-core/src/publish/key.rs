//! The publisher key: an Ed25519 key pair that signs every published game.
//!
//! It is created the first time someone publishes and lives in CardForge's
//! own data folder (`<config dir>/publisher/key.json`), outside every
//! project, so all of a person's games share one identity. Losing it means
//! no more updates to those games under the same identity, so the Publish
//! screen offers a backup file and warns until one is made.

use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{atomic_write, now_iso};
use base64::Engine;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const KEY_FORMAT: &str = "cardforge.publisher-key";
pub const KEY_FORMAT_VERSION: u32 = 1;
pub const BACKUP_EXTENSION: &str = "cfkey";
const MAX_NAME: usize = 100;
const MAX_KEY_FILE: u64 = 64 * 1024;

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// The key file on disk. The backup file has the same shape.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyFile {
    format: String,
    format_version: u32,
    name: String,
    public_key: String,
    secret_key: String,
    created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backed_up_at: Option<String>,
}

/// The loaded key pair. The secret never leaves this struct except into a
/// backup file the person asked for.
pub struct PublisherKey {
    name: String,
    signing: SigningKey,
    created_at: String,
    backed_up_at: Option<String>,
}

impl std::fmt::Debug for PublisherKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PublisherKey")
            .field("name", &self.name)
            .field("public_key", &self.public_key())
            .finish_non_exhaustive()
    }
}

/// What the Publish screen shows about the key. No secret.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeyInfo {
    pub name: String,
    pub public_key: String,
    /// Short form of the public key for people to compare.
    pub fingerprint: String,
    pub created_at: String,
    pub backed_up_at: Option<String>,
}

/// Short, readable form of a public key: the first 16 hex digits of its
/// SHA-256 in groups of four.
pub fn fingerprint(public_key: &str) -> String {
    let h = hex::encode(Sha256::digest(public_key.as_bytes()));
    h.as_bytes()[..16]
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("-")
}

fn check_name(name: &str) -> CoreResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > MAX_NAME || n.chars().any(char::is_control) {
        return Err(refuse(format!(
            "the publisher name must be 1 to {MAX_NAME} characters"
        )));
    }
    Ok(n.to_string())
}

impl PublisherKey {
    /// A new random key pair.
    pub fn generate(name: &str) -> CoreResult<Self> {
        let name = check_name(name)?;
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret)
            .map_err(|e| CoreError::Other(format!("could not make a random key: {e}")))?;
        Ok(PublisherKey {
            name,
            signing: SigningKey::from_bytes(&secret),
            created_at: now_iso(),
            backed_up_at: None,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Base64 of the 32-byte Ed25519 public key.
    pub fn public_key(&self) -> String {
        b64().encode(self.signing.verifying_key().to_bytes())
    }

    pub fn info(&self) -> KeyInfo {
        let public_key = self.public_key();
        KeyInfo {
            name: self.name.clone(),
            fingerprint: fingerprint(&public_key),
            public_key,
            created_at: self.created_at.clone(),
            backed_up_at: self.backed_up_at.clone(),
        }
    }

    /// Base64 of the signature over `bytes`.
    pub fn sign(&self, bytes: &[u8]) -> String {
        b64().encode(self.signing.sign(bytes).to_bytes())
    }

    fn to_file(&self) -> KeyFile {
        KeyFile {
            format: KEY_FORMAT.into(),
            format_version: KEY_FORMAT_VERSION,
            name: self.name.clone(),
            public_key: self.public_key(),
            secret_key: b64().encode(self.signing.to_bytes()),
            created_at: self.created_at.clone(),
            backed_up_at: self.backed_up_at.clone(),
        }
    }

    fn from_file(f: KeyFile) -> CoreResult<Self> {
        if f.format != KEY_FORMAT {
            return Err(refuse("this is not a Homebrew publisher key file"));
        }
        if f.format_version > KEY_FORMAT_VERSION {
            return Err(refuse(
                "this publisher key file was made by a newer Homebrew",
            ));
        }
        let secret: [u8; 32] = b64()
            .decode(f.secret_key.trim())
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| refuse("the publisher key file is damaged (secret key)"))?;
        let key = PublisherKey {
            name: check_name(&f.name)?,
            signing: SigningKey::from_bytes(&secret),
            created_at: f.created_at,
            backed_up_at: f.backed_up_at,
        };
        if key.public_key() != f.public_key.trim() {
            return Err(refuse(
                "the publisher key file is damaged (its two halves do not match)",
            ));
        }
        Ok(key)
    }

    fn parse(bytes: &[u8]) -> CoreResult<Self> {
        let f: KeyFile = serde_json::from_slice(bytes)
            .map_err(|_| refuse("this is not a Homebrew publisher key file"))?;
        Self::from_file(f)
    }
}

/// Check a signature made by [`PublisherKey::sign`].
pub fn verify(public_key: &str, bytes: &[u8], signature: &str) -> bool {
    let Some(pk) = b64()
        .decode(public_key.trim())
        .ok()
        .and_then(|b| <[u8; 32]>::try_from(b).ok())
        .and_then(|b| VerifyingKey::from_bytes(&b).ok())
    else {
        return false;
    };
    let Some(sig) = b64()
        .decode(signature.trim())
        .ok()
        .and_then(|b| <[u8; 64]>::try_from(b).ok())
        .map(|b| Signature::from_bytes(&b))
    else {
        return false;
    };
    pk.verify_strict(bytes, &sig).is_ok()
}

/// Where the key lives: `<config dir>/publisher/key.json`.
#[derive(Debug, Clone)]
pub struct KeyStore {
    dir: PathBuf,
}

impl KeyStore {
    pub fn new(config_dir: &Path) -> Self {
        KeyStore {
            dir: config_dir.join("publisher"),
        }
    }

    /// A key of its own in another folder, for something that is not a game.
    pub(crate) fn at(dir: &Path) -> Self {
        KeyStore { dir: dir.into() }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join("key.json")
    }

    /// The key, if one was made. A damaged key file is an error, never
    /// silently replaced.
    pub fn load(&self) -> CoreResult<Option<PublisherKey>> {
        let p = self.path();
        if !p.exists() {
            return Ok(None);
        }
        let bytes = read_small(&p)?;
        PublisherKey::parse(&bytes).map(Some)
    }

    fn save(&self, key: &PublisherKey) -> CoreResult<()> {
        let mut bytes = serde_json::to_vec_pretty(&key.to_file())
            .map_err(|e| CoreError::Other(e.to_string()))?;
        bytes.push(b'\n');
        atomic_write(&self.path(), &bytes)
    }

    /// Make the key. Refused when one exists, so a key is never replaced by accident.
    pub fn create(&self, name: &str) -> CoreResult<PublisherKey> {
        if self.path().exists() {
            return Err(CoreError::AlreadyExists(
                "a publisher key already exists".into(),
            ));
        }
        let key = PublisherKey::generate(name)?;
        self.save(&key)?;
        Ok(key)
    }

    /// Change the publisher name shown in games published from now on.
    pub fn rename(&self, name: &str) -> CoreResult<PublisherKey> {
        let mut key = self
            .load()?
            .ok_or_else(|| CoreError::NotFound("publisher key".into()))?;
        key.name = check_name(name)?;
        self.save(&key)?;
        Ok(key)
    }

    /// Write a backup file and remember that one exists. An existing file is
    /// never overwritten.
    pub fn backup(&self, dest: &Path) -> CoreResult<KeyInfo> {
        let mut key = self
            .load()?
            .ok_or_else(|| CoreError::NotFound("publisher key".into()))?;
        if dest.exists() {
            return Err(CoreError::AlreadyExists(dest.display().to_string()));
        }
        let mut f = key.to_file();
        f.backed_up_at = None;
        let mut bytes =
            serde_json::to_vec_pretty(&f).map_err(|e| CoreError::Other(e.to_string()))?;
        bytes.push(b'\n');
        atomic_write(dest, &bytes)?;
        key.backed_up_at = Some(now_iso());
        self.save(&key)?;
        Ok(key.info())
    }

    /// Put a backed-up key back. Refused when a different key is in use, so
    /// a working identity is never lost by restoring over it.
    pub fn restore(&self, file: &Path) -> CoreResult<KeyInfo> {
        let mut key = PublisherKey::parse(&read_small(file)?)?;
        if let Some(current) = self.load()? {
            if current.public_key() == key.public_key() {
                return Ok(current.info());
            }
            return Err(CoreError::AlreadyExists(
                "a different publisher key is already in use here; restoring would replace it"
                    .into(),
            ));
        }
        key.backed_up_at = Some(now_iso());
        self.save(&key)?;
        Ok(key.info())
    }
}

fn read_small(p: &Path) -> CoreResult<Vec<u8>> {
    let len = std::fs::metadata(p).at(p)?.len();
    if len > MAX_KEY_FILE {
        return Err(refuse("this is not a Homebrew publisher key file"));
    }
    std::fs::read(p).at(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_and_verifies() {
        let k = PublisherKey::generate("Me").unwrap();
        let sig = k.sign(b"hello");
        assert!(verify(&k.public_key(), b"hello", &sig));
        assert!(!verify(&k.public_key(), b"hellO", &sig));
        let other = PublisherKey::generate("Other").unwrap();
        assert!(!verify(&other.public_key(), b"hello", &sig));
        assert!(!verify("not base64", b"hello", &sig));
    }

    #[test]
    fn store_creates_backs_up_and_restores() {
        let dir = tempfile::tempdir().unwrap();
        let store = KeyStore::new(dir.path());
        assert!(store.load().unwrap().is_none());
        let k = store.create("Studio").unwrap();
        assert!(store.create("Again").is_err());
        assert_eq!(store.load().unwrap().unwrap().public_key(), k.public_key());
        assert!(k.info().backed_up_at.is_none());

        let backup = dir.path().join("me.cfkey");
        let info = store.backup(&backup).unwrap();
        assert!(info.backed_up_at.is_some());
        assert!(store.backup(&backup).is_err(), "never overwrites");

        // A fresh machine restores the same identity.
        let other = tempfile::tempdir().unwrap();
        let store2 = KeyStore::new(other.path());
        let restored = store2.restore(&backup).unwrap();
        assert_eq!(restored.public_key, k.public_key());
        // A different key in use is never replaced.
        let third = tempfile::tempdir().unwrap();
        let store3 = KeyStore::new(third.path());
        store3.create("Someone").unwrap();
        assert!(store3.restore(&backup).is_err());

        // A tampered file is refused.
        let bad = dir.path().join("bad.cfkey");
        let text = std::fs::read_to_string(&backup).unwrap();
        let other_pk = PublisherKey::generate("X").unwrap().public_key();
        std::fs::write(&bad, text.replace(&k.public_key(), &other_pk)).unwrap();
        assert!(KeyStore::new(tempfile::tempdir().unwrap().path())
            .restore(&bad)
            .is_err());
    }
}
