//! Reading a `.cfaddon` file safely.
//!
//! A package is a zip with a fixed layout. [`read`] streams every entry once:
//! it refuses anything outside the layout, enforces size and count limits on
//! the bytes actually read (never on the sizes the zip claims), hashes every
//! file, sniffs asset types from their first bytes, and keeps only the small
//! text files (JSON, Lua, Markdown) in memory. Assets stay in the zip; an
//! install reads them again and checks their hash a second time.

use super::manifest::{self, AddonManifest};
use crate::assets::{detect_type, AssetKind, FileType};
use crate::error::{CoreError, CoreResult, IoContext};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const EXTENSION: &str = "cfaddon";
pub const MANIFEST_FILE: &str = "addon.json";
pub const SETUP_FILE: &str = "content/setup.json";
pub const CARDS_FILE: &str = "content/cards.json";
pub const DECKS_FILE: &str = "content/decks.json";

/// Hard limits on a package. Every one is checked on the bytes actually read.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_files: usize,
    pub max_total_bytes: u64,
    pub max_file_bytes: u64,
    /// JSON, Lua, Markdown and text files are kept in memory, so they are smaller.
    pub max_text_bytes: u64,
    /// Largest allowed expansion (uncompressed / compressed) for files over 1 MB.
    pub max_ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_files: 10_000,
            max_total_bytes: 2 * 1024 * 1024 * 1024,
            // Same limit as importing an asset, so every packaged file can be installed.
            max_file_bytes: crate::assets::MAX_ASSET_BYTES,
            max_text_bytes: 20 * 1024 * 1024,
            max_ratio: 100,
        }
    }
}

const RATIO_FLOOR: u64 = 1024 * 1024;
const MAX_PATH: usize = 255;
const MAX_SEGMENT: usize = 100;
const SNIFF_BYTES: usize = 512;

/// What a file in the package is, decided from its path (and, for images
/// and fonts, from its first bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryKind {
    Manifest,
    Readme,
    License,
    Setup,
    Cards,
    Asset(AssetKind, FileType),
    Preview(FileType),
    /// A file of a bundled Lua effect: `effects/<folder>/<file>`.
    EffectFile {
        folder: String,
        file: String,
    },
}

impl EntryKind {
    fn is_text(&self) -> bool {
        !matches!(self, EntryKind::Asset(..) | EntryKind::Preview(_))
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: String,
    pub kind: EntryKind,
    pub size: u64,
    /// `sha256:<hex>`, the form used in the manifest.
    pub hash: String,
}

/// Where a package's bytes come from, so an install can read its assets again.
#[derive(Clone)]
pub enum Origin {
    File(PathBuf),
    /// Built into CardForge (the official demo addon).
    Memory(Arc<Vec<u8>>),
}

impl std::fmt::Debug for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Origin::File(p) => write!(f, "File({})", p.display()),
            Origin::Memory(b) => write!(f, "Memory({} bytes)", b.len()),
        }
    }
}

/// A package that passed every structural and security check.
#[derive(Debug, Clone)]
pub struct Package {
    pub source: PathBuf,
    pub origin: Origin,
    /// Built into CardForge: may use the reserved `cardforge.` namespace.
    pub official: bool,
    pub manifest: AddonManifest,
    pub entries: Vec<Entry>,
    /// Contents of the text files (manifest, content, effects, readme, license), by path.
    pub texts: BTreeMap<String, String>,
}

impl Package {
    pub fn text(&self, path: &str) -> Option<&str> {
        self.texts.get(path).map(String::as_str)
    }

    pub fn assets(&self) -> impl Iterator<Item = &Entry> {
        self.entries
            .iter()
            .filter(|e| matches!(e.kind, EntryKind::Asset(..)))
    }

    /// Effect folders and their files, in name order.
    pub fn effect_folders(&self) -> BTreeMap<&str, Vec<&Entry>> {
        let mut out: BTreeMap<&str, Vec<&Entry>> = BTreeMap::new();
        for e in &self.entries {
            if let EntryKind::EffectFile { folder, .. } = &e.kind {
                out.entry(folder.as_str()).or_default().push(e);
            }
        }
        out
    }
}

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

fn allowed_layout() -> &'static str {
    "addon.json, README.md, LICENSE.txt, content/setup.json, content/cards.json, \
     assets/<artwork|icons|backgrounds|fonts|sounds>/<file>, effects/<folder>/<file>, preview/<file>"
}

/// Check a zip entry name as written, before trusting any library to clean it.
fn check_path(name: &str) -> Result<Vec<&str>, String> {
    if name.is_empty() || name.len() > MAX_PATH {
        return Err(format!(
            "\"{name}\" is not an allowed file name (1 to {MAX_PATH} characters)"
        ));
    }
    if name.contains('\\')
        || name.contains(':')
        || name.starts_with('/')
        || name.chars().any(char::is_control)
    {
        return Err(format!("\"{name}\" uses an absolute path, a drive or backslashes, which addons may not contain"));
    }
    let parts: Vec<&str> = name.trim_end_matches('/').split('/').collect();
    for p in &parts {
        if p.is_empty() || *p == "." || *p == ".." {
            return Err(format!("\"{name}\" tries to leave the addon folder"));
        }
        if p.starts_with('.') {
            return Err(format!(
                "\"{name}\" is a hidden file or folder, which addons may not contain"
            ));
        }
        if p.len() > MAX_SEGMENT {
            return Err(format!(
                "\"{name}\" has a name part longer than {MAX_SEGMENT} characters"
            ));
        }
    }
    Ok(parts)
}

fn valid_folder(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Where a file may live, from its path alone. Types are checked after reading.
enum Slot {
    Fixed(EntryKind),
    Asset(AssetKind),
    Preview,
}

fn classify(parts: &[&str]) -> Result<Slot, String> {
    let path = parts.join("/");
    Ok(match parts {
        [MANIFEST_FILE] => Slot::Fixed(EntryKind::Manifest),
        ["README.md"] => Slot::Fixed(EntryKind::Readme),
        ["LICENSE.txt"] => Slot::Fixed(EntryKind::License),
        ["content", "setup.json"] => Slot::Fixed(EntryKind::Setup),
        ["content", "cards.json"] => Slot::Fixed(EntryKind::Cards),
        ["content", "decks.json"] => {
            return Err("content/decks.json is reserved for decks, which this CardForge cannot import yet (they arrive with the Deck Builder)".into())
        }
        ["assets", kind, _file] => match *kind {
            "artwork" => Slot::Asset(AssetKind::Artwork),
            "icons" => Slot::Asset(AssetKind::Icons),
            "backgrounds" => Slot::Asset(AssetKind::Backgrounds),
            "fonts" => Slot::Asset(AssetKind::Fonts),
            "sounds" => Slot::Asset(AssetKind::Sounds),
            _ => return Err(format!("\"{path}\": asset folders are artwork, icons, backgrounds, fonts and sounds")),
        },
        ["preview", _file] => Slot::Preview,
        ["effects", folder, file] => {
            if !valid_folder(folder) {
                return Err(format!("\"{path}\": effect folder names use lowercase letters, digits, hyphens and underscores"));
            }
            if *file != crate::extensions::MANIFEST_FILE && !file.ends_with(".lua") {
                return Err(format!("\"{path}\": effect folders may only hold effect.json and .lua files"));
            }
            Slot::Fixed(EntryKind::EffectFile { folder: folder.to_string(), file: file.to_string() })
        }
        _ => return Err(format!("\"{path}\" is not part of the addon format (allowed: {})", allowed_layout())),
    })
}

/// Open, check and read a package. Any security or structure problem refuses
/// the whole file with a message naming the entry and the reason.
pub fn read(path: &Path, limits: Limits) -> CoreResult<Package> {
    let file = std::fs::File::open(path).at(path)?;
    read_from(
        file,
        Origin::File(path.to_path_buf()),
        path.to_path_buf(),
        false,
        limits,
    )
}

/// Read a package held in memory (an export being checked before it is
/// written). Not official: every check applies.
pub fn read_bytes(bytes: Vec<u8>, name: &str) -> CoreResult<Package> {
    let bytes = Arc::new(bytes);
    let cursor = std::io::Cursor::new(bytes.as_slice().to_vec());
    read_from(
        cursor,
        Origin::Memory(bytes),
        PathBuf::from(name),
        false,
        Limits::default(),
    )
}

/// Read a package built into CardForge. Official packages may use the
/// reserved `cardforge.` namespace; every other check is the same.
pub fn read_official(bytes: Vec<u8>, name: &str) -> CoreResult<Package> {
    let bytes = Arc::new(bytes);
    let cursor = std::io::Cursor::new(bytes.as_slice().to_vec());
    read_from(
        cursor,
        Origin::Memory(bytes),
        PathBuf::from(name),
        true,
        Limits::default(),
    )
}

fn read_from<R: Read + Seek>(
    reader: R,
    origin: Origin,
    source: PathBuf,
    official: bool,
    limits: Limits,
) -> CoreResult<Package> {
    let mut zip = zip::ZipArchive::new(reader)
        .map_err(|_| refuse("this file is not a CardForge addon (it is not a zip file)"))?;
    if zip.len() > limits.max_files {
        return Err(refuse(format!(
            "the addon holds {} files; the limit is {}",
            zip.len(),
            limits.max_files
        )));
    }

    let mut entries = Vec::new();
    let mut texts = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut total: u64 = 0;

    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| refuse(format!("the addon file is damaged: {e}")))?;
        let name = entry
            .name()
            .map_err(|_| refuse("an entry name is not valid UTF-8"))?
            .to_string();
        let parts = check_path(&name).map_err(refuse)?;
        if entry.enclosed_name().is_none() {
            return Err(refuse(format!(
                "\"{name}\" tries to leave the addon folder"
            )));
        }
        if entry.is_symlink() {
            return Err(refuse(format!(
                "\"{name}\" is a symbolic link, which addons may not contain"
            )));
        }
        if entry.is_dir() {
            continue;
        }
        let slot = classify(&parts).map_err(refuse)?;
        let path_key = parts.join("/");
        if !seen.insert(path_key.to_lowercase()) {
            return Err(refuse(format!(
                "\"{path_key}\" appears twice (names are compared without case, as on Windows)"
            )));
        }

        // Declared sizes are only a first filter; the real limits are enforced while reading.
        let declared = entry.size();
        let compressed = entry.compressed_size();
        let text = matches!(&slot, Slot::Fixed(k) if k.is_text());
        let cap = if text {
            limits.max_text_bytes
        } else {
            limits.max_file_bytes
        };
        if declared > cap {
            return Err(refuse(format!(
                "\"{path_key}\" is larger than {} MB",
                cap / (1024 * 1024)
            )));
        }
        if declared > RATIO_FLOOR
            && (compressed == 0 || declared / compressed.max(1) > limits.max_ratio)
        {
            return Err(refuse(format!(
                "\"{path_key}\" expands more than {} times when unpacked, which is refused as a possible zip bomb",
                limits.max_ratio
            )));
        }

        let mut hasher = Sha256::new();
        let mut head: Vec<u8> = Vec::new();
        let mut kept: Vec<u8> = Vec::new();
        let mut size: u64 = 0;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = entry
                .read(&mut buf)
                .map_err(|e| refuse(format!("\"{path_key}\" could not be read: {e}")))?;
            if n == 0 {
                break;
            }
            size += n as u64;
            total += n as u64;
            if size > cap {
                return Err(refuse(format!(
                    "\"{path_key}\" is larger than {} MB",
                    cap / (1024 * 1024)
                )));
            }
            if total > limits.max_total_bytes {
                return Err(refuse(format!(
                    "the addon is larger than {} MB when unpacked",
                    limits.max_total_bytes / (1024 * 1024)
                )));
            }
            if compressed > 0 && size > RATIO_FLOOR && size / compressed > limits.max_ratio {
                return Err(refuse(format!(
                    "\"{path_key}\" expands more than {} times when unpacked, which is refused as a possible zip bomb",
                    limits.max_ratio
                )));
            }
            hasher.update(&buf[..n]);
            if head.len() < SNIFF_BYTES {
                let take = (SNIFF_BYTES - head.len()).min(n);
                head.extend_from_slice(&buf[..take]);
            }
            if text {
                kept.extend_from_slice(&buf[..n]);
            }
        }

        let kind = match slot {
            Slot::Fixed(k) => k,
            Slot::Asset(asset_kind) => {
                let t = detect_type(&head).ok_or_else(|| {
                    refuse(format!("\"{path_key}\" is not a PNG, JPEG, WebP, SVG, font or sound file (checked from its contents, not its name)"))
                })?;
                let fits = match asset_kind {
                    AssetKind::Fonts => t.is_font(),
                    AssetKind::Sounds => t.is_audio(),
                    _ => t.is_image(),
                };
                if !fits {
                    return Err(refuse(format!(
                        "\"{path_key}\" is a {} file, which does not belong in assets/{}",
                        t.extension(),
                        asset_kind.as_str()
                    )));
                }
                EntryKind::Asset(asset_kind, t)
            }
            Slot::Preview => match detect_type(&head) {
                Some(t) if t.is_image() => EntryKind::Preview(t),
                _ => {
                    return Err(refuse(format!(
                        "\"{path_key}\" is not a PNG, JPEG, WebP or SVG image"
                    )))
                }
            },
        };
        if text {
            let s = String::from_utf8(kept)
                .map_err(|_| refuse(format!("\"{path_key}\" is not UTF-8 text")))?;
            texts.insert(path_key.clone(), s);
        }
        entries.push(Entry {
            path: path_key,
            kind,
            size,
            hash: format!("sha256:{}", hex::encode(hasher.finalize())),
        });
    }

    let raw = texts
        .get(MANIFEST_FILE)
        .ok_or_else(|| refuse("this file has no addon.json, so it is not a CardForge addon"))?;
    let manifest = manifest::parse(raw.as_bytes()).map_err(refuse)?;

    // Every file is listed with its hash, and every listed file is present.
    let mut problems = vec![];
    for e in entries.iter().filter(|e| e.kind != EntryKind::Manifest) {
        match manifest.files.get(&e.path) {
            None => problems.push(format!(
                "\"{}\" is in the file but not listed in addon.json",
                e.path
            )),
            Some(h) if !h.eq_ignore_ascii_case(&e.hash) => problems.push(format!(
                "\"{}\" does not match its hash in addon.json (changed or damaged)",
                e.path
            )),
            _ => {}
        }
    }
    for listed in manifest.files.keys() {
        if listed == MANIFEST_FILE {
            problems.push("addon.json cannot list a hash for itself".into());
        } else if !entries.iter().any(|e| &e.path == listed) {
            problems.push(format!(
                "\"{listed}\" is listed in addon.json but missing from the file"
            ));
        }
    }
    if !problems.is_empty() {
        return Err(refuse(problems.join("; ")));
    }

    Ok(Package {
        source,
        origin,
        official,
        manifest,
        entries,
        texts,
    })
}

/// Read one file of the package again, checking its hash a second time, so a
/// file changed on disk after it was checked is never installed.
pub fn read_entry(pkg: &Package, entry: &Entry) -> CoreResult<Vec<u8>> {
    fn get<R: Read + Seek>(r: R, e: &Entry) -> CoreResult<Vec<u8>> {
        let mut zip = zip::ZipArchive::new(r)
            .map_err(|e| refuse(format!("the addon file can no longer be read: {e}")))?;
        let mut f = zip
            .by_name(&e.path)
            .map_err(|_| refuse(format!("\"{}\" is no longer in the addon file", e.path)))?;
        let mut out = Vec::with_capacity(e.size as usize);
        f.by_ref()
            .take(e.size + 1)
            .read_to_end(&mut out)
            .map_err(|x| refuse(format!("\"{}\" could not be read: {x}", e.path)))?;
        Ok(out)
    }
    let bytes = match &pkg.origin {
        Origin::File(p) => get(std::fs::File::open(p).at(p)?, entry)?,
        Origin::Memory(b) => get(std::io::Cursor::new(b.as_slice()), entry)?,
    };
    if hash_bytes(&bytes) != entry.hash {
        return Err(refuse(format!(
            "\"{}\" changed after the addon was checked; check it again",
            entry.path
        )));
    }
    Ok(bytes)
}

/// Hash bytes the way the manifest lists them (`sha256:<hex>`).
pub fn hash_bytes(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}
