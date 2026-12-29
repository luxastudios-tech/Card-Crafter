//! The `.cfgame` file: a signed, read-only snapshot of a game.
//!
//! Layout (a zip; nothing else is allowed):
//!
//! | File | What |
//! |---|---|
//! | `game.json` | [`GameManifest`]: identity, publisher, compatibility, and the SHA-256 of every other file |
//! | `game.sig` | Ed25519 signature of the exact bytes of `game.json`, by the publisher key |
//! | `content/game.cfaddon` | The whole game as a `game` addon, read with the addon reader and all its checks |
//! | `content/decks.json` | Premade decks, naming cards by their addon keys |
//! | `content/faces.json` | Per-card layout adjustments, by card key |
//! | `cover.<png/jpg/webp>` | Optional cover image |
//! | `plugins/purchases.cfplugin` | The purchases addon, in games that sell for real money |
//!
//! Because `game.json` lists the hash of every file and the signature covers
//! `game.json`, changing any byte of the package breaks the check. The hash
//! of `game.json` is the package hash two players compare before an online
//! match.

use super::key;
use crate::addons::manifest::{AddonType, CONTENT_FORMAT};
use crate::addons::package::{self, hash_bytes, Package};
use crate::assets::{detect_type, FileType};
use crate::engine::ENGINE_RULES_VERSION;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::project::APP_VERSION;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Seek, Write};
use std::path::Path;

pub const EXTENSION: &str = "cfgame";
pub const GAME_FORMAT: &str = "cardforge.game";
pub const GAME_FORMAT_VERSION: u32 = 1;
pub const DECKS_FORMAT: &str = "cardforge.game.decks";
pub const FACES_FORMAT: &str = "cardforge.game.faces";

pub const MANIFEST_FILE: &str = "game.json";
pub const SIGNATURE_FILE: &str = "game.sig";
pub const ADDON_FILE: &str = "content/game.cfaddon";
pub const DECKS_FILE: &str = "content/decks.json";
pub const FACES_FILE: &str = "content/faces.json";

const MAX_TEXT: u64 = 20 * 1024 * 1024;
const MAX_COVER: u64 = 20 * 1024 * 1024;
pub const PLUGIN_FILE: &str = "plugins/purchases.cfplugin";
const MAX_PLUGIN: u64 = 100 * 1024 * 1024;
const MAX_ADDON: u64 = 1024 * 1024 * 1024;

pub const MODIFIED: &str = "this game was modified after it was published";

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// How players get decks.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum DeckMode {
    /// Only the premade decks in the package.
    #[default]
    Premade,
    /// Premade decks, plus a deck builder over every card in the game.
    Builder,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Publisher {
    pub name: String,
    /// Base64 Ed25519 public key; updates must be signed by the same key.
    pub public_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameCompatibility {
    pub min_app_version: String,
    pub content_format: u32,
    pub engine_rules_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripting_api: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameManifest {
    pub format: String,
    pub format_version: u32,
    /// Stable across versions; the same as the game's addon id.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub publisher: Publisher,
    pub published_at: String,
    pub compatibility: GameCompatibility,
    #[serde(default)]
    pub decks: DeckMode,
    /// A version for testers: its players can write reports to the creator.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tester: bool,
    /// Path of the cover image in the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// The creator's notes about each version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whats_new: Option<crate::whats_new::WhatsNew>,
    /// Where the game looks for updates and news (see `crate::updates`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<crate::updates::LiveAddress>,
    /// The creator's terms, which players agree to before the game opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terms: Option<String>,
    /// Where codes for goods sold for real money are used (see
    /// `crate::purchases`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<crate::purchases::StoreAddress>,
    /// `sha256:<hex>` of every file except `game.json` and `game.sig`.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SignatureFile {
    pub algorithm: String,
    pub public_key: String,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeckCard {
    /// The card's key in the game addon.
    pub card: String,
    pub count: u32,
}

/// Copies per foil or version, by card key (see `setup::versions`).
pub type DeckPrints = crate::setup::versions::Prints;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PublishedDeck {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub cards: Vec<DeckCard>,
    /// The deck's leader, by card key (games with a leader rule).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
    /// Primary or secondary deck (older games' decks are primary).
    #[serde(default, skip_serializing_if = "crate::decks::DeckKind::is_primary")]
    pub kind: crate::decks::DeckKind,
    /// Which copies are foils or other versions of their card.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prints: DeckPrints,
    /// Primary decks: the secondary deck built together with this one, by
    /// its `id` in this file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<String>,
    /// The format the deck is built for; none: the main one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_id: Option<String>,
    /// The deck's id in the publisher's project, so the shop's deck list
    /// (which names decks by that id) can find it once installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Only for campaign battles: players do not find it among the premade
    /// decks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub campaign: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecksFile {
    pub format: String,
    pub format_version: u32,
    #[serde(default)]
    pub decks: Vec<PublishedDeck>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FacesFile {
    pub format: String,
    pub format_version: u32,
    /// Card key -> the card's layout adjustments (component id -> override).
    #[serde(default)]
    pub layouts: BTreeMap<String, Map<String, Value>>,
}

/// Everything that goes into a package, before it is signed.
pub struct Contents {
    pub manifest: GameManifest,
    pub addon: Vec<u8>,
    pub decks: DecksFile,
    pub faces: FacesFile,
    pub cover: Option<(FileType, Vec<u8>)>,
    /// The purchases addon, as a signed package.
    pub plugin: Option<Vec<u8>>,
}

/// A package whose signature, hashes and contents all passed.
#[derive(Debug, Clone)]
pub struct VerifiedGame {
    pub manifest: GameManifest,
    /// `sha256:<hex>` of `game.json`; identical packages have identical hashes.
    pub package_hash: String,
    pub addon: Package,
    pub decks: Vec<PublishedDeck>,
    pub faces: FacesFile,
    pub cover: Option<(FileType, Vec<u8>)>,
}

fn json_bytes<T: Serialize>(v: &T) -> CoreResult<Vec<u8>> {
    let mut b = serde_json::to_vec_pretty(v).map_err(|e| CoreError::Other(e.to_string()))?;
    b.push(b'\n');
    Ok(b)
}

/// Build and sign the package bytes. The manifest's `files` and `cover`
/// are filled in here.
pub fn write(mut c: Contents, signer: &key::PublisherKey) -> CoreResult<Vec<u8>> {
    let mut files: Vec<(String, Vec<u8>, bool)> = vec![
        (ADDON_FILE.into(), c.addon, false),
        (DECKS_FILE.into(), json_bytes(&c.decks)?, true),
        (FACES_FILE.into(), json_bytes(&c.faces)?, true),
    ];
    c.manifest.cover = None;
    if let Some((t, bytes)) = c.cover {
        let path = format!("cover.{}", t.extension());
        c.manifest.cover = Some(path.clone());
        files.push((path, bytes, false));
    }
    if let Some(bytes) = c.plugin {
        files.push((PLUGIN_FILE.into(), bytes, false));
    }
    c.manifest.publisher.public_key = signer.public_key();
    c.manifest.files = files
        .iter()
        .map(|(p, b, _)| (p.clone(), hash_bytes(b)))
        .collect();
    let manifest = json_bytes(&c.manifest)?;
    let sig = SignatureFile {
        algorithm: "ed25519".into(),
        public_key: signer.public_key(),
        signature: signer.sign(&manifest),
    };

    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let zerr = |e: zip::result::ZipError| CoreError::Other(format!("zip: {e}"));
        let ierr = |e: std::io::Error| CoreError::Other(format!("zip: {e}"));
        let mut z = zip::ZipWriter::new(&mut buf);
        let deflate = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        z.start_file(MANIFEST_FILE, deflate).map_err(zerr)?;
        z.write_all(&manifest).map_err(ierr)?;
        z.start_file(SIGNATURE_FILE, deflate).map_err(zerr)?;
        z.write_all(&json_bytes(&sig)?).map_err(ierr)?;
        for (path, bytes, text) in &files {
            z.start_file(path.as_str(), if *text { deflate } else { stored })
                .map_err(zerr)?;
            z.write_all(bytes).map_err(ierr)?;
        }
        z.finish().map_err(zerr)?;
    }
    Ok(buf.into_inner())
}

/// What `game.json` says about versions, read before anything else so a
/// newer package gets a clear message.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Head {
    format: Option<String>,
    format_version: Option<u32>,
    compatibility: Option<HeadCompat>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeadCompat {
    min_app_version: Option<String>,
    content_format: Option<u32>,
    engine_rules_version: Option<u32>,
}

fn newer(needs: &str) -> CoreError {
    refuse(format!(
        "this game was published with a newer Homebrew ({needs}); update Homebrew Player to play it"
    ))
}

fn check_head(raw: &[u8]) -> CoreResult<()> {
    let h: Head = serde_json::from_slice(raw)
        .map_err(|_| refuse("this file is not a Homebrew game (game.json is not valid)"))?;
    if h.format.as_deref() != Some(GAME_FORMAT) {
        return Err(refuse("this file is not a Homebrew game"));
    }
    if h.format_version.unwrap_or(0) > GAME_FORMAT_VERSION {
        return Err(newer(&format!(
            "game format {}",
            h.format_version.unwrap_or(0)
        )));
    }
    if let Some(c) = h.compatibility {
        if let Some(v) = c.min_app_version {
            let need = semver::Version::parse(&v)
                .map_err(|_| refuse("game.json has an invalid minimum version"))?;
            let have = semver::Version::parse(APP_VERSION).expect("app version is semver");
            if need > have {
                return Err(newer(&format!("version {v}")));
            }
        }
        if c.content_format.unwrap_or(1) > CONTENT_FORMAT {
            return Err(newer(&format!(
                "content format {}",
                c.content_format.unwrap_or(1)
            )));
        }
        if c.engine_rules_version.unwrap_or(1) > ENGINE_RULES_VERSION {
            return Err(newer(&format!(
                "rules engine version {}",
                c.engine_rules_version.unwrap_or(1)
            )));
        }
    }
    Ok(())
}

fn allowed(name: &str) -> Option<u64> {
    match name {
        MANIFEST_FILE | SIGNATURE_FILE | DECKS_FILE | FACES_FILE => Some(MAX_TEXT),
        ADDON_FILE => Some(MAX_ADDON),
        PLUGIN_FILE => Some(MAX_PLUGIN),
        "cover.png" | "cover.jpg" | "cover.webp" => Some(MAX_COVER),
        _ => None,
    }
}

/// Read every file of the package into memory, refusing anything outside
/// the layout and anything over its size limit (counted on the bytes read).
fn read_files<R: Read + Seek>(r: R) -> CoreResult<BTreeMap<String, Vec<u8>>> {
    let mut zip = zip::ZipArchive::new(r)
        .map_err(|_| refuse("this file is not a Homebrew game (it is not a zip file)"))?;
    if zip.len() > 16 {
        return Err(refuse("this file is not a Homebrew game (too many files)"));
    }
    let mut out = BTreeMap::new();
    let mut seen = HashSet::new();
    for i in 0..zip.len() {
        let mut e = zip
            .by_index(i)
            .map_err(|e| refuse(format!("the game file is damaged: {e}")))?;
        let name = e
            .name()
            .map_err(|_| refuse("an entry name is not valid UTF-8"))?
            .to_string();
        if e.is_dir() && (name == "content/" || name == "plugins/") {
            continue;
        }
        if e.is_symlink() || e.enclosed_name().is_none() {
            return Err(refuse(format!("\"{name}\" is not allowed in a game file")));
        }
        let Some(cap) = allowed(&name) else {
            return Err(refuse(format!(
                "\"{name}\" is not part of the Homebrew game format"
            )));
        };
        if !seen.insert(name.to_lowercase()) {
            return Err(refuse(format!("\"{name}\" appears twice")));
        }
        if e.size() > cap {
            return Err(refuse(format!(
                "\"{name}\" is larger than {} MB",
                cap / (1024 * 1024)
            )));
        }
        let mut bytes = Vec::with_capacity(e.size().min(cap) as usize);
        e.by_ref()
            .take(cap + 1)
            .read_to_end(&mut bytes)
            .map_err(|x| refuse(format!("\"{name}\" could not be read: {x}")))?;
        if bytes.len() as u64 > cap {
            return Err(refuse(format!(
                "\"{name}\" is larger than {} MB",
                cap / (1024 * 1024)
            )));
        }
        out.insert(name, bytes);
    }
    Ok(out)
}

/// Open and check a `.cfgame` file: format, signature, every file's hash,
/// then the game itself with the addon reader.
pub fn read(path: &Path) -> CoreResult<VerifiedGame> {
    let f = std::fs::File::open(path).at(path)?;
    read_from(f)
}

/// Only who made the game and what it says about itself, with the signature
/// checked: quick, also for a large game.
pub fn read_manifest(path: &Path) -> CoreResult<GameManifest> {
    let f = std::fs::File::open(path).at(path)?;
    let mut zip = zip::ZipArchive::new(f)
        .map_err(|_| refuse("this file is not a Homebrew game (it is not a zip file)"))?;
    let mut part = |name: &str| -> CoreResult<Vec<u8>> {
        let e = (zip.by_name(name))
            .map_err(|_| refuse(format!("the game file is damaged (no \"{name}\")")))?;
        let mut bytes = vec![];
        e.take(MAX_TEXT + 1)
            .read_to_end(&mut bytes)
            .map_err(|x| refuse(format!("\"{name}\" could not be read: {x}")))?;
        if bytes.len() as u64 > MAX_TEXT {
            return Err(refuse(format!("\"{name}\" is too large")));
        }
        Ok(bytes)
    };
    let raw = part(MANIFEST_FILE)?;
    check_head(&raw)?;
    signed_manifest(&raw, &part(SIGNATURE_FILE)?)
}

/// The purchases addon inside a game's file, if it carries one. It is not
/// trusted for being there: installing it checks its own signature.
pub fn plugin_bytes(path: &Path) -> CoreResult<Option<Vec<u8>>> {
    let manifest = read_manifest(path)?;
    let Some(hash) = manifest.files.get(PLUGIN_FILE) else {
        return Ok(None);
    };
    let damaged = |_| refuse(format!("{MODIFIED} (\"{PLUGIN_FILE}\" is missing)"));
    let f = std::fs::File::open(path).at(path)?;
    let mut zip = zip::ZipArchive::new(f).map_err(damaged)?;
    let mut bytes = vec![];
    (zip.by_name(PLUGIN_FILE).map_err(damaged)?)
        .take(MAX_PLUGIN + 1)
        .read_to_end(&mut bytes)
        .at(path)?;
    if !hash.eq_ignore_ascii_case(&hash_bytes(&bytes)) {
        return Err(refuse(format!("{MODIFIED} (\"{PLUGIN_FILE}\" changed)")));
    }
    Ok(Some(bytes))
}

pub fn read_bytes(bytes: &[u8]) -> CoreResult<VerifiedGame> {
    read_from(std::io::Cursor::new(bytes))
}

fn signed_manifest(raw: &[u8], sig_raw: &[u8]) -> CoreResult<GameManifest> {
    let sig: SignatureFile = serde_json::from_slice(sig_raw)
        .map_err(|_| refuse(format!("{MODIFIED} (damaged signature)")))?;
    let manifest: GameManifest =
        serde_json::from_slice(raw).map_err(|e| refuse(format!("game.json is not valid: {e}")))?;
    if sig.algorithm != "ed25519"
        || sig.public_key != manifest.publisher.public_key
        || !key::verify(&manifest.publisher.public_key, raw, &sig.signature)
    {
        return Err(refuse(format!("{MODIFIED} (its signature does not match)")));
    }
    if let Some(t) = &manifest.terms {
        super::player_terms::check_text(&crate::terms::plain(t)).map_err(refuse)?;
    }
    Ok(manifest)
}

fn read_from<R: Read + Seek>(r: R) -> CoreResult<VerifiedGame> {
    let mut files = read_files(r)?;
    let raw = files
        .remove(MANIFEST_FILE)
        .ok_or_else(|| refuse("this file is not a Homebrew game (it has no game.json)"))?;
    check_head(&raw)?;

    let sig_raw = files
        .remove(SIGNATURE_FILE)
        .ok_or_else(|| refuse(format!("{MODIFIED} (it is not signed)")))?;
    let manifest = signed_manifest(&raw, &sig_raw)?;

    // Every file is listed with its hash, and every listed file is present.
    for (name, bytes) in &files {
        match manifest.files.get(name) {
            Some(h) if h.eq_ignore_ascii_case(&hash_bytes(bytes)) => {}
            _ => return Err(refuse(format!("{MODIFIED} (\"{name}\" changed)"))),
        }
    }
    if let Some(missing) = manifest.files.keys().find(|k| !files.contains_key(*k)) {
        return Err(refuse(format!("{MODIFIED} (\"{missing}\" is missing)")));
    }

    let addon_bytes = files
        .remove(ADDON_FILE)
        .ok_or_else(|| refuse("the game file has no game content"))?;
    let addon = package::read_bytes(addon_bytes, ADDON_FILE)?;
    let am = &addon.manifest;
    if am.kind != AddonType::Game || !am.dependencies.is_empty() {
        return Err(refuse(
            "the game content must be a complete game with no dependencies",
        ));
    }
    if am.id != manifest.id || am.version != manifest.version {
        return Err(refuse("the game content does not match game.json"));
    }

    let decks: DecksFile = match files.remove(DECKS_FILE) {
        Some(b) => serde_json::from_slice(&b)
            .map_err(|e| refuse(format!("content/decks.json is not valid: {e}")))?,
        None => DecksFile {
            format: DECKS_FORMAT.into(),
            format_version: 1,
            decks: vec![],
        },
    };
    if decks.format != DECKS_FORMAT || decks.format_version > 1 {
        return Err(newer("deck format"));
    }
    let faces: FacesFile = match files.remove(FACES_FILE) {
        Some(b) => serde_json::from_slice(&b)
            .map_err(|e| refuse(format!("content/faces.json is not valid: {e}")))?,
        None => FacesFile {
            format: FACES_FORMAT.into(),
            format_version: 1,
            layouts: BTreeMap::new(),
        },
    };
    if faces.format != FACES_FORMAT || faces.format_version > 1 {
        return Err(newer("card face format"));
    }

    let cover = match &manifest.cover {
        Some(p) => {
            let b = files
                .remove(p)
                .ok_or_else(|| refuse(format!("{MODIFIED} (the cover is missing)")))?;
            match detect_type(&b) {
                Some(t) if t.is_image() && t != FileType::Svg => Some((t, b)),
                _ => return Err(refuse("the cover is not a PNG, JPEG or WebP image")),
            }
        }
        None => None,
    };

    Ok(VerifiedGame {
        package_hash: hash_bytes(&raw),
        manifest,
        addon,
        decks: decks.decks,
        faces,
        cover,
    })
}
