//! Bulk artwork import: list the pictures of a folder, then give each picked
//! picture to its cards in one step that can be put back. Which picture goes
//! to which card is decided on the screen, by file name.

use super::back::CARD_BACK_KEY;
use super::cards::{get_tx, save_with_state, CardInput};
use super::model::FieldKind;
use super::refs::State;
use crate::assets::{self, AssetKind, ImportOptions, ImportOutcome};
use crate::error::{CoreError, CoreResult, IoContext};
use crate::project::Project;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Most pictures one import lists.
pub const MAX_FILES: usize = 5000;
/// Folders inside the picked one are read this deep.
const MAX_DEPTH: usize = 4;
const MAX_PREVIEW_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArtFile {
    pub path: PathBuf,
    /// File name without its ending.
    pub name: String,
    pub file_name: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArtFolder {
    pub files: Vec<ArtFile>,
    /// Files that are not pictures this app can use.
    pub others: usize,
    /// There were more than [`MAX_FILES`] pictures.
    pub cut_short: bool,
}

/// The pictures among `paths`: files, and everything inside folders. Links
/// to other places are not followed.
pub fn find_pictures(paths: &[PathBuf]) -> CoreResult<ArtFolder> {
    let mut out = ArtFolder::default();
    for p in paths {
        let meta = fs::metadata(p).at(p)?;
        if meta.is_dir() {
            walk(p, 0, &mut out)?;
        } else {
            add(p, meta.len(), &mut out);
        }
    }
    out.files
        .sort_by_cached_key(|f| f.path.to_string_lossy().to_lowercase());
    out.files.dedup_by(|a, b| a.path == b.path);
    Ok(out)
}

fn walk(dir: &Path, depth: usize, out: &mut ArtFolder) -> CoreResult<()> {
    for entry in fs::read_dir(dir).at(dir)? {
        // A file that vanishes or cannot be read does not stop the others.
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(ty) = entry.file_type() else { continue };
        if name.starts_with('.') || ty.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ty.is_dir() {
            if depth < MAX_DEPTH {
                // An unreadable folder inside is skipped.
                let _ = walk(&path, depth + 1, out);
            }
        } else if let Ok(meta) = entry.metadata() {
            add(&path, meta.len(), out);
        }
    }
    Ok(())
}

fn add(path: &Path, size_bytes: u64, out: &mut ArtFolder) {
    if !picture_type(path).is_some_and(|t| t.is_image()) {
        out.others += 1;
        return;
    }
    if out.files.len() >= MAX_FILES {
        out.cut_short = true;
        return;
    }
    let text = |s: Option<&std::ffi::OsStr>| {
        s.map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    out.files.push(ArtFile {
        name: text(path.file_stem()),
        file_name: text(path.file_name()),
        path: path.to_path_buf(),
        size_bytes,
    });
}

/// What a file is, from its content.
fn picture_type(path: &Path) -> Option<assets::FileType> {
    let mut head = vec![0u8; 4096];
    let n = fs::File::open(path).ok()?.read(&mut head).ok()?;
    head.truncate(n);
    assets::detect_type(&head)
}

/// A picture outside the project as a `data:` URL, for the preview.
pub fn preview(path: &Path) -> CoreResult<String> {
    let ty = picture_type(path).filter(|t| t.is_image()).ok_or_else(|| {
        CoreError::UnsupportedType(format!("{} is not a picture", path.display()))
    })?;
    if fs::metadata(path).at(path)?.len() > MAX_PREVIEW_BYTES {
        return Err(CoreError::Validation(
            "the picture is too large to preview".into(),
        ));
    }
    let bytes = fs::read(path).at(path)?;
    Ok(format!(
        "data:{};base64,{}",
        ty.mime(),
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// An image field of a card, or of its back side.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArtTarget {
    pub card_id: String,
    pub field: String,
    #[serde(default)]
    pub back: bool,
}

/// A picture for one place; `None` empties it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImageChange {
    #[serde(flatten)]
    pub target: ArtTarget,
    pub asset_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtPick {
    pub path: PathBuf,
    pub targets: Vec<ArtTarget>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtReport {
    /// Pictures copied into the project.
    pub imported: usize,
    /// Pictures the project already had.
    pub reused: usize,
    /// Cards changed.
    pub updated: usize,
    /// What could not be done, by file or card.
    pub problems: Vec<String>,
    /// The earlier pictures, for [`set_images`] to put back.
    pub before: Vec<ImageChange>,
}

/// Import the picked pictures and set them on their cards. A picture or card
/// that fails is reported and the rest go on.
pub fn apply(project: &Project, picks: &[ArtPick]) -> CoreResult<ArtReport> {
    if project.is_read_only() {
        return Err(CoreError::Validation("project is open read-only".into()));
    }
    let mut report = ArtReport::default();
    let mut changes = vec![];
    for pick in picks.iter().filter(|p| !p.targets.is_empty()) {
        let asset = match assets::import(
            project,
            &pick.path,
            AssetKind::Artwork,
            ImportOptions::default(),
        ) {
            Ok(ImportOutcome::Imported { asset }) => {
                report.imported += 1;
                asset
            }
            Ok(ImportOutcome::Duplicate { existing }) => {
                report.reused += 1;
                existing
            }
            Err(e) => {
                report.problems.push(format!(
                    "{}: {e}",
                    pick.path
                        .file_name()
                        .map(|n| n.to_string_lossy())
                        .unwrap_or_default()
                ));
                continue;
            }
        };
        changes.extend(pick.targets.iter().map(|t| ImageChange {
            target: t.clone(),
            asset_id: Some(asset.id.clone()),
        }));
    }
    let set = set_images(project, &changes)?;
    report.updated = set.updated;
    report.problems.extend(set.problems);
    report.before = set.before;
    Ok(report)
}

/// Set pictures on cards in one transaction, and report what they had.
pub fn set_images(project: &Project, changes: &[ImageChange]) -> CoreResult<ArtReport> {
    project.db().with_transaction(|tx| {
        let state = State::load_setup(tx)?;
        let mut report = ArtReport::default();
        for c in changes {
            let t = &c.target;
            let Some(card) = get_tx(tx, &t.card_id)?.filter(|c| c.deleted_at.is_none()) else {
                report
                    .problems
                    .push("A card is no longer in the project.".into());
                continue;
            };
            let mut values = card.values.clone();
            let mut back = None;
            if t.back {
                let Some(Value::Object(b)) = values.get(CARD_BACK_KEY) else {
                    report
                        .problems
                        .push(format!("{}: it has no back side", card.name));
                    continue;
                };
                back = Some(b.clone());
            }
            let type_id = back
                .as_ref()
                .filter(|b| b.get("mode") == Some(&json!("face")))
                .and_then(|b| b.get("cardTypeId")?.as_str())
                .unwrap_or(&card.card_type_id);
            let known = state.card_type(type_id).is_some_and(|ty| {
                ty.fields
                    .iter()
                    .any(|f| f.id == t.field && f.kind == FieldKind::Image)
            });
            if !known {
                report.problems.push(format!(
                    "{}: its card type has no picture field \"{}\"",
                    card.name, t.field
                ));
                continue;
            }
            let new = c.asset_id.clone().map(Value::from).unwrap_or(Value::Null);
            let old = match &mut back {
                None => values.insert(t.field.clone(), new.clone()),
                Some(b) => {
                    let inner = b.entry("values").or_insert_with(|| json!({}));
                    let old = inner
                        .as_object_mut()
                        .and_then(|v| v.insert(t.field.clone(), new.clone()));
                    values.insert(CARD_BACK_KEY.into(), Value::Object(b.clone()));
                    old
                }
            };
            let old = old.and_then(|v| v.as_str().map(str::to_string));
            if old == c.asset_id {
                continue;
            }
            let input = CardInput::values_only(
                Some(card.id.clone()),
                card.card_type_id.clone(),
                card.name.clone(),
                values,
            );
            tx.execute_batch("SAVEPOINT art_card")?;
            match save_with_state(tx, &state, input, false) {
                Ok(_) => {
                    tx.execute_batch("RELEASE art_card")?;
                    report.updated += 1;
                    report.before.push(ImageChange {
                        target: t.clone(),
                        asset_id: old,
                    });
                }
                Err(e) => {
                    tx.execute_batch("ROLLBACK TO art_card; RELEASE art_card")?;
                    report.problems.push(format!("{}: {e}", card.name));
                }
            }
        }
        // Undone in the opposite order, a place set twice gets its first picture back.
        report.before.reverse();
        Ok(report)
    })
}
