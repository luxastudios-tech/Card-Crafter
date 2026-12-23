//! Asset management: import, type validation, stable references, removal to
//! trash, and missing-file detection.
//!
//! Assets are ordinary files under `<project>/assets/<kind>/`, registered in
//! the `assets` table. Everything else refers to an asset by its id; the
//! stored path is relative to the project root with forward slashes.

use crate::db::Database;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{now_iso, now_stamp, sha256_file, unique_path};
use crate::project::{Project, ASSET_KINDS};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Default maximum size of one imported file.
pub const MAX_ASSET_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AssetKind {
    Artwork,
    Icons,
    Backgrounds,
    Fonts,
    /// Sound effects and music.
    Sounds,
    Other,
}

impl AssetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AssetKind::Artwork => "artwork",
            AssetKind::Icons => "icons",
            AssetKind::Backgrounds => "backgrounds",
            AssetKind::Fonts => "fonts",
            AssetKind::Sounds => "sounds",
            AssetKind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> CoreResult<Self> {
        Ok(match s {
            "artwork" => AssetKind::Artwork,
            "icons" => AssetKind::Icons,
            "backgrounds" => AssetKind::Backgrounds,
            "fonts" => AssetKind::Fonts,
            "sounds" => AssetKind::Sounds,
            "other" => AssetKind::Other,
            _ => return Err(CoreError::Validation(format!("unknown asset kind \"{s}\""))),
        })
    }

    fn accepts(self, t: FileType) -> bool {
        match self {
            AssetKind::Fonts => t.is_font(),
            AssetKind::Sounds => t.is_audio(),
            AssetKind::Artwork | AssetKind::Icons | AssetKind::Backgrounds => t.is_image(),
            AssetKind::Other => true,
        }
    }
}

/// File types CardForge accepts, detected from content (not the extension).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FileType {
    Png,
    Jpeg,
    Webp,
    Svg,
    Ttf,
    Otf,
    Woff,
    Woff2,
    Mp3,
    Ogg,
    Wav,
    Flac,
}

impl FileType {
    pub fn mime(self) -> &'static str {
        match self {
            FileType::Png => "image/png",
            FileType::Jpeg => "image/jpeg",
            FileType::Webp => "image/webp",
            FileType::Svg => "image/svg+xml",
            FileType::Ttf => "font/ttf",
            FileType::Otf => "font/otf",
            FileType::Woff => "font/woff",
            FileType::Woff2 => "font/woff2",
            FileType::Mp3 => "audio/mpeg",
            FileType::Ogg => "audio/ogg",
            FileType::Wav => "audio/wav",
            FileType::Flac => "audio/flac",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            FileType::Png => "png",
            FileType::Jpeg => "jpg",
            FileType::Webp => "webp",
            FileType::Svg => "svg",
            FileType::Ttf => "ttf",
            FileType::Otf => "otf",
            FileType::Woff => "woff",
            FileType::Woff2 => "woff2",
            FileType::Mp3 => "mp3",
            FileType::Ogg => "ogg",
            FileType::Wav => "wav",
            FileType::Flac => "flac",
        }
    }

    pub fn is_image(self) -> bool {
        matches!(
            self,
            FileType::Png | FileType::Jpeg | FileType::Webp | FileType::Svg
        )
    }

    pub fn is_font(self) -> bool {
        matches!(
            self,
            FileType::Ttf | FileType::Otf | FileType::Woff | FileType::Woff2
        )
    }

    pub fn is_audio(self) -> bool {
        matches!(
            self,
            FileType::Mp3 | FileType::Ogg | FileType::Wav | FileType::Flac
        )
    }
}

/// Detect a file's type from its first bytes.
pub fn detect_type(head: &[u8]) -> Option<FileType> {
    if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(FileType::Png);
    }
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(FileType::Jpeg);
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return Some(FileType::Webp);
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WAVE" {
        return Some(FileType::Wav);
    }
    if head.starts_with(b"OggS") {
        return Some(FileType::Ogg);
    }
    if head.starts_with(b"fLaC") {
        return Some(FileType::Flac);
    }
    // MP3: an ID3 tag, or straight into an MPEG audio layer III frame
    // (11 sync bits, then layer bits 01). JPEG (FF D8) was checked above.
    if head.starts_with(b"ID3") || (head.len() >= 2 && head[0] == 0xFF && head[1] & 0xE6 == 0xE2) {
        return Some(FileType::Mp3);
    }
    if head.starts_with(b"wOF2") {
        return Some(FileType::Woff2);
    }
    if head.starts_with(b"wOFF") {
        return Some(FileType::Woff);
    }
    if head.starts_with(b"OTTO") {
        return Some(FileType::Otf);
    }
    if head.starts_with(&[0x00, 0x01, 0x00, 0x00]) || head.starts_with(b"true") {
        return Some(FileType::Ttf);
    }
    // SVG: UTF-8 text whose first element is <svg> (after optional BOM, XML
    // declaration, comments and doctype).
    let text = std::str::from_utf8(head).ok().or_else(|| {
        // head may end mid-character; retry without the last 3 bytes
        std::str::from_utf8(&head[..head.len().saturating_sub(3)]).ok()
    })?;
    let t = text.trim_start_matches('\u{feff}').trim_start();
    if t.starts_with('<') && t.contains("<svg") {
        return Some(FileType::Svg);
    }
    None
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub kind: AssetKind,
    pub relative_path: String,
    pub original_filename: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub mime: String,
    pub imported_at: String,
    /// Who made it, when the creator filled that in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<AssetCredit>,
    /// For a touched-up picture: what it was made from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited: Option<AssetEdit>,
}

/// Who made an asset, where it came from and how it may be used.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AssetCredit {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub artist: String,
    /// A web address, book or store page.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub license: String,
}

pub const MAX_ARTIST: usize = 100;
pub const MAX_SOURCE: usize = 500;
pub const MAX_CREDIT_LICENSE: usize = 200;

impl AssetCredit {
    pub fn is_empty(&self) -> bool {
        self.artist.is_empty() && self.source.is_empty() && self.license.is_empty()
    }

    /// Trimmed, and checked for length and line breaks. `None` when empty.
    pub fn cleaned(&self) -> CoreResult<Option<AssetCredit>> {
        let one = |v: &str, max: usize, what: &str| -> CoreResult<String> {
            let v = v.trim();
            if v.chars().count() > max {
                return Err(CoreError::Validation(format!(
                    "the {what} can be at most {max} characters"
                )));
            }
            if v.chars().any(char::is_control) {
                return Err(CoreError::Validation(format!(
                    "the {what} must be a single line of text"
                )));
            }
            Ok(v.to_string())
        };
        let c = AssetCredit {
            artist: one(&self.artist, MAX_ARTIST, "artist")?,
            source: one(&self.source, MAX_SOURCE, "source")?,
            license: one(&self.license, MAX_CREDIT_LICENSE, "license")?,
        };
        Ok((!c.is_empty()).then_some(c))
    }

    /// The stored form: checked JSON, or `None` when there is nothing to store.
    pub fn to_column(credit: Option<&AssetCredit>) -> CoreResult<Option<String>> {
        Ok(match credit {
            None => None,
            Some(c) => c
                .cleaned()?
                .map(|c| serde_json::to_string(&c).unwrap_or_default()),
        })
    }
}

/// How a touched-up picture was made: the asset it came from, and the edits
/// (a document of the touch-up screen, kept as it is).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetEdit {
    pub from: String,
    #[serde(default)]
    pub edits: serde_json::Value,
}

impl Asset {
    fn from_row(r: &Row<'_>) -> rusqlite::Result<Self> {
        let kind: String = r.get("kind")?;
        Ok(Asset {
            id: r.get("id")?,
            kind: AssetKind::parse(&kind).unwrap_or(AssetKind::Other),
            relative_path: r.get("relative_path")?,
            original_filename: r.get("original_filename")?,
            sha256: r.get("sha256")?,
            size_bytes: r.get::<_, i64>("size_bytes")? as u64,
            mime: r.get("mime")?,
            imported_at: r.get("imported_at")?,
            credit: json_column(r, "credit")?,
            edited: json_column(r, "edited")?,
        })
    }
}

/// An optional JSON column; a value this version cannot read counts as empty.
fn json_column<T: serde::de::DeserializeOwned>(
    r: &Row<'_>,
    name: &str,
) -> rusqlite::Result<Option<T>> {
    let v: Option<String> = r.get(name)?;
    Ok(v.and_then(|v| serde_json::from_str(&v).ok()))
}

/// What to do when a different file with the same name already exists.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConflictPolicy {
    /// Keep both: the new file gets a `-2`, `-3`, ... suffix.
    #[default]
    Rename,
    /// Refuse the import.
    Cancel,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportOptions {
    pub on_conflict: ConflictPolicy,
    /// Import even if an identical file (same SHA-256) is already registered.
    pub allow_duplicate: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ImportOutcome {
    Imported {
        asset: Asset,
    },
    /// An identical file already exists; nothing was copied.
    Duplicate {
        existing: Asset,
    },
}

fn ensure_writable(p: &Project) -> CoreResult<()> {
    if p.is_read_only() {
        Err(CoreError::Validation("project is open read-only".into()))
    } else {
        Ok(())
    }
}

/// Import a file into the project's assets.
pub fn import(
    project: &Project,
    src: &Path,
    kind: AssetKind,
    opts: ImportOptions,
) -> CoreResult<ImportOutcome> {
    ensure_writable(project)?;
    let meta = fs::metadata(src).at(src)?;
    if !meta.is_file() {
        return Err(CoreError::Validation(format!(
            "{} is not a file",
            src.display()
        )));
    }
    if meta.len() > MAX_ASSET_BYTES {
        return Err(CoreError::Validation(format!(
            "{} is {} MB; the limit is {} MB",
            src.display(),
            meta.len() / (1024 * 1024),
            MAX_ASSET_BYTES / (1024 * 1024)
        )));
    }
    let mut head = vec![0u8; 4096];
    let n = fs::File::open(src).at(src)?.read(&mut head).at(src)?;
    head.truncate(n);
    let ftype = detect_type(&head).ok_or_else(|| {
        CoreError::UnsupportedType(format!(
            "{} is not a supported image (PNG, JPEG, WebP, SVG) or font (TTF, OTF, WOFF, WOFF2)",
            src.display()
        ))
    })?;
    if !kind.accepts(ftype) {
        return Err(CoreError::UnsupportedType(format!(
            "a {} file cannot be imported as {}",
            ftype.extension().to_uppercase(),
            kind.as_str()
        )));
    }

    let hash = sha256_file(src)?;
    if !opts.allow_duplicate {
        if let Some(existing) = find_by_hash(project.db(), &hash)? {
            return Ok(ImportOutcome::Duplicate { existing });
        }
    }

    let original = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "asset".into());
    let file_name = normalized_file_name(&original, ftype);
    let dir = project.root().join("assets").join(kind.as_str());
    fs::create_dir_all(&dir).at(&dir)?;
    let mut target = dir.join(&file_name);
    if target.exists() {
        match opts.on_conflict {
            ConflictPolicy::Cancel => {
                return Err(CoreError::AlreadyExists(format!(
                    "assets/{}/{file_name}",
                    kind.as_str()
                )))
            }
            ConflictPolicy::Rename => target = unique_path(&target),
        }
    }

    // Copy into a temp file inside the project, then move into place.
    let tmp = project
        .root()
        .join(".cardforge")
        .join(format!("import-{}.tmp", uuid::Uuid::new_v4().simple()));
    fs::copy(src, &tmp).at(src)?;
    if target.exists() {
        let _ = fs::remove_file(&tmp);
        return Err(CoreError::AlreadyExists(target.display().to_string()));
    }
    fs::rename(&tmp, &target).at(&target)?;

    let rel = relative_string(project.root(), &target)?;
    let now = now_iso();
    let asset = Asset {
        id: uuid::Uuid::new_v4().to_string(),
        kind,
        relative_path: rel,
        original_filename: original,
        sha256: hash,
        size_bytes: meta.len(),
        mime: ftype.mime().into(),
        imported_at: now.clone(),
        credit: None,
        edited: None,
    };
    let insert = project.db().with_transaction(|tx| {
        tx.execute(
            "INSERT INTO assets(id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                asset.id,
                asset.kind.as_str(),
                asset.relative_path,
                asset.original_filename,
                asset.sha256,
                asset.size_bytes as i64,
                asset.mime,
                now
            ],
        )?;
        Ok(())
    });
    if let Err(e) = insert {
        // Keep disk and database consistent: undo the copy we just made.
        let _ = fs::remove_file(&target);
        return Err(e);
    }
    tracing::info!(id = %asset.id, path = %asset.relative_path, "asset imported");
    Ok(ImportOutcome::Imported { asset })
}

/// Import a file held in memory (from a frame file, or a picture edited in
/// the app) under a file name, with the same checks as [`import`].
pub fn import_bytes(
    project: &Project,
    file_name: &str,
    bytes: &[u8],
    kind: AssetKind,
    opts: ImportOptions,
) -> CoreResult<ImportOutcome> {
    ensure_writable(project)?;
    let name = Path::new(file_name)
        .file_name()
        .map(|n| crate::fsutil::safe_folder_name(&n.to_string_lossy()))
        .unwrap_or_else(|| "asset".into());
    // `import` reads files, so the bytes pass through a folder of their own.
    let dir = project
        .root()
        .join(".cardforge")
        .join(format!("incoming-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&dir).at(&dir)?;
    let src = dir.join(name);
    let out = fs::write(&src, bytes)
        .at(&src)
        .and_then(|()| import(project, &src, kind, opts));
    let _ = fs::remove_dir_all(&dir);
    out
}

/// Save a picture edited in the app as a new asset. The picture it was made
/// from stays as it is; the new one remembers it and the edits, and keeps its
/// credit. When the result is identical to a file already in the project,
/// that one is returned.
pub fn save_edited(
    project: &Project,
    from: &str,
    file_name: &str,
    data_base64: &str,
    edits: serde_json::Value,
) -> CoreResult<Asset> {
    use base64::Engine;
    let source = get(project, from)?;
    if !source.mime.starts_with("image/") {
        return Err(CoreError::Validation(format!(
            "{} is not a picture",
            source.original_filename
        )));
    }
    let raw = data_base64
        .split_once("base64,")
        .map(|(_, d)| d)
        .unwrap_or(data_base64);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .map_err(|e| CoreError::Validation(format!("the picture data is not readable: {e}")))?;
    let mut asset = match import_bytes(
        project,
        file_name,
        &bytes,
        source.kind,
        ImportOptions::default(),
    )? {
        ImportOutcome::Duplicate { existing } => return Ok(existing),
        ImportOutcome::Imported { asset } => asset,
    };
    asset.edited = Some(AssetEdit {
        from: from.into(),
        edits,
    });
    asset.credit = source.credit;
    project.db().with_transaction(|tx| {
        tx.execute(
            "UPDATE assets SET credit = ?2, edited = ?3 WHERE id = ?1",
            params![
                asset.id,
                AssetCredit::to_column(asset.credit.as_ref())?,
                serde_json::json!(asset.edited).to_string()
            ],
        )?;
        Ok(())
    })?;
    Ok(asset)
}

fn normalized_file_name(original: &str, t: FileType) -> String {
    let stem = Path::new(original)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut stem = crate::fsutil::safe_folder_name(&stem);
    if stem == "Untitled" && original.trim().is_empty() {
        stem = "asset".into();
    }
    format!("{stem}.{}", t.extension())
}

fn relative_string(root: &Path, p: &Path) -> CoreResult<String> {
    let rel = p
        .strip_prefix(root)
        .map_err(|_| CoreError::Validation(format!("{} is outside the project", p.display())))?;
    Ok(rel.to_string_lossy().replace('\\', "/"))
}

pub fn find_by_hash(db: &Database, hash: &str) -> CoreResult<Option<Asset>> {
    Ok(db
        .conn()
        .query_row(
            "SELECT * FROM assets WHERE sha256 = ?1 ORDER BY imported_at LIMIT 1",
            [hash],
            Asset::from_row,
        )
        .optional()?)
}

pub fn get(project: &Project, id: &str) -> CoreResult<Asset> {
    project
        .db()
        .conn()
        .query_row("SELECT * FROM assets WHERE id = ?1", [id], Asset::from_row)
        .optional()?
        .ok_or_else(|| CoreError::NotFound(format!("asset {id}")))
}

pub fn list(project: &Project) -> CoreResult<Vec<Asset>> {
    let conn = project.db().conn();
    let mut stmt = conn.prepare("SELECT * FROM assets ORDER BY kind, relative_path")?;
    let rows = stmt
        .query_map([], Asset::from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Set (or, with an empty credit, clear) who made each of these assets.
/// All of them change, or none.
pub fn set_credit(project: &Project, ids: &[String], credit: &AssetCredit) -> CoreResult<usize> {
    ensure_writable(project)?;
    let stored = AssetCredit::to_column(Some(credit))?;
    project.db().with_transaction(|tx| {
        for id in ids {
            let n = tx.execute(
                "UPDATE assets SET credit = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, stored, now_iso()],
            )?;
            if n == 0 {
                return Err(CoreError::NotFound(format!("asset {id}")));
            }
        }
        Ok(ids.len())
    })
}

/// Resolve a stored relative path to an absolute path, refusing anything that
/// would point outside `<project>/assets/`.
pub fn safe_resolve(project_root: &Path, relative: &str) -> CoreResult<PathBuf> {
    let rel = Path::new(relative);
    if rel.is_absolute() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(CoreError::Validation(format!(
            "asset path \"{relative}\" is not a safe relative path"
        )));
    }
    if rel
        .components()
        .next()
        .map(|c| c.as_os_str() != "assets")
        .unwrap_or(true)
    {
        return Err(CoreError::Validation(format!(
            "asset path \"{relative}\" is outside assets/"
        )));
    }
    Ok(project_root.join(rel))
}

/// Absolute path of an asset's file (which may be missing on disk).
pub fn resolve(project: &Project, id: &str) -> CoreResult<(Asset, PathBuf)> {
    let a = get(project, id)?;
    let p = safe_resolve(project.root(), &a.relative_path)?;
    Ok((a, p))
}

/// Remove an asset: its file is moved to `backups/trash/` (not deleted) and
/// the action is recorded in the audit log. Requires explicit confirmation.
pub fn remove(project: &Project, id: &str, confirmed: bool) -> CoreResult<PathBuf> {
    ensure_writable(project)?;
    if !confirmed {
        return Err(CoreError::Cancelled(
            "removing an asset needs confirmation".into(),
        ));
    }
    let (asset, path) = resolve(project, id)?;
    let users = {
        let conn = project.db().conn();
        let state = crate::setup::refs::State::load(&conn)?;
        crate::setup::refs::usages_of(&state, &crate::setup::refs::Target::Asset(id.to_string()))
    };
    if !users.is_empty() {
        let names: Vec<String> = users.iter().take(10).map(|u| u.describe()).collect();
        return Err(CoreError::Validation(format!(
            "\"{}\" is still used by {}. Remove those uses first.",
            asset.original_filename,
            names.join(", ")
        )));
    }
    let trash_dir = project.root().join("backups").join("trash");
    fs::create_dir_all(&trash_dir).at(&trash_dir)?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| id.to_string());
    let trashed = unique_path(&trash_dir.join(format!("{}-{file_name}", now_stamp())));
    let moved = if path.exists() {
        fs::rename(&path, &trashed).at(&path)?;
        true
    } else {
        false
    };
    let res = project.db().with_transaction(|tx| {
        tx.execute("DELETE FROM assets WHERE id = ?1", [id])?;
        Database::audit(
            tx,
            "asset.remove",
            id,
            &serde_json::json!({
                "relativePath": asset.relative_path,
                "trashedTo": if moved { Some(relative_string(project.root(), &trashed)?) } else { None },
            }),
        )?;
        Ok(())
    });
    if let Err(e) = res {
        if moved {
            let _ = fs::rename(&trashed, &path);
        }
        return Err(e);
    }
    Ok(trashed)
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    /// Registered, but the file is gone.
    pub missing: Vec<Asset>,
    /// Registered, but the file's size (or hash, in deep mode) changed.
    pub changed: Vec<Asset>,
    /// Files under assets/ that are not registered.
    pub untracked: Vec<String>,
}

/// Compare the registry against the files on disk.
pub fn scan(project: &Project, deep: bool) -> CoreResult<ScanReport> {
    let mut report = ScanReport::default();
    let assets = list(project)?;
    let mut known = std::collections::HashSet::new();
    for a in assets {
        known.insert(a.relative_path.clone());
        let p = safe_resolve(project.root(), &a.relative_path)?;
        match fs::metadata(&p) {
            Err(_) => report.missing.push(a),
            Ok(m) => {
                if m.len() != a.size_bytes || (deep && sha256_file(&p)? != a.sha256) {
                    report.changed.push(a);
                }
            }
        }
    }
    for kind in ASSET_KINDS {
        let dir = project.root().join("assets").join(kind);
        if !dir.exists() {
            continue;
        }
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).at(&d)? {
                let e = e.at(&d)?;
                let p = e.path();
                let ft = e.file_type().at(&p)?;
                if ft.is_dir() {
                    stack.push(p);
                } else if ft.is_file() {
                    let rel = relative_string(project.root(), &p)?;
                    if !known.contains(&rel) {
                        report.untracked.push(rel);
                    }
                }
            }
        }
    }
    report.untracked.sort();
    Ok(report)
}

/// Register a file already inside `assets/` (found by [`scan`]) without copying it.
pub fn adopt(project: &Project, relative: &str) -> CoreResult<Asset> {
    ensure_writable(project)?;
    let path = safe_resolve(project.root(), relative)?;
    let kind_str = Path::new(relative)
        .components()
        .nth(1)
        .map(|c| c.as_os_str().to_string_lossy().to_string());
    let kind = AssetKind::parse(kind_str.as_deref().unwrap_or("other"))?;
    let mut head = vec![0u8; 4096];
    let n = fs::File::open(&path).at(&path)?.read(&mut head).at(&path)?;
    head.truncate(n);
    let ftype = detect_type(&head).ok_or_else(|| CoreError::UnsupportedType(relative.into()))?;
    if !kind.accepts(ftype) {
        return Err(CoreError::UnsupportedType(format!(
            "{relative} does not belong in {}",
            kind.as_str()
        )));
    }
    let meta = fs::metadata(&path).at(&path)?;
    let now = now_iso();
    let asset = Asset {
        id: uuid::Uuid::new_v4().to_string(),
        kind,
        relative_path: relative.replace('\\', "/"),
        original_filename: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        sha256: sha256_file(&path)?,
        size_bytes: meta.len(),
        mime: ftype.mime().into(),
        imported_at: now.clone(),
        credit: None,
        edited: None,
    };
    project.db().with_transaction(|tx| {
        tx.execute(
            "INSERT INTO assets(id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![asset.id, asset.kind.as_str(), asset.relative_path, asset.original_filename, asset.sha256,
                    asset.size_bytes as i64, asset.mime, now],
        )?;
        Ok(())
    })?;
    Ok(asset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_types_from_content() {
        assert_eq!(
            detect_type(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]),
            Some(FileType::Png)
        );
        assert_eq!(detect_type(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(FileType::Jpeg));
        assert_eq!(detect_type(b"RIFF\0\0\0\0WEBPVP8 "), Some(FileType::Webp));
        assert_eq!(
            detect_type(b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            Some(FileType::Svg)
        );
        assert_eq!(detect_type(b"OTTO\0\0"), Some(FileType::Otf));
        assert_eq!(detect_type(&[0, 1, 0, 0, 0]), Some(FileType::Ttf));
        assert_eq!(detect_type(b"wOF2...."), Some(FileType::Woff2));
        assert_eq!(detect_type(b"ID3\x04\0\0"), Some(FileType::Mp3));
        assert_eq!(detect_type(&[0xFF, 0xFB, 0x90, 0x64]), Some(FileType::Mp3));
        assert_eq!(detect_type(b"OggS\0\x02"), Some(FileType::Ogg));
        assert_eq!(detect_type(b"RIFF\0\0\0\0WAVEfmt "), Some(FileType::Wav));
        assert_eq!(detect_type(b"fLaC\0\0\0\x22"), Some(FileType::Flac));
        assert!(AssetKind::Sounds.accepts(FileType::Ogg));
        assert!(!AssetKind::Sounds.accepts(FileType::Png));
        assert!(!AssetKind::Artwork.accepts(FileType::Mp3));
        assert_eq!(detect_type(b"MZ\x90\0"), None); // a Windows .exe renamed to .png
        assert_eq!(detect_type(b"hello world"), None);
    }

    #[test]
    fn safe_resolve_rejects_escapes() {
        let root = Path::new("/p");
        assert!(safe_resolve(root, "assets/artwork/a.png").is_ok());
        assert!(safe_resolve(root, "../x.png").is_err());
        assert!(safe_resolve(root, "assets/../../x").is_err());
        assert!(safe_resolve(root, "database/game.db").is_err());
        assert!(safe_resolve(root, "/etc/passwd").is_err());
    }
}
