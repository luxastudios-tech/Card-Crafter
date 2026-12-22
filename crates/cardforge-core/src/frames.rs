//! The creator's frame library: their own templates saved as starting frames
//! for any project. Each frame is one `.cfframe` file (JSON) in the frames
//! folder, holding the layout, the fields it was made for, and the pictures,
//! icons and fonts it uses, so a frame file also works on another computer.

use crate::assets::{self, AssetCredit, AssetKind, ImportOptions, ImportOutcome};
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{now_iso, now_stamp, safe_folder_name, unique_path, write_json_atomic};
use crate::project::Project;
use crate::setup::model::{SetupKind, TemplateData};
use crate::setup::validate;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "cfframe";
const FORMAT: &str = "cardforge.frame";
const FORMAT_VERSION: u32 = 1;
const MAX_NAME: usize = 60;
/// Everything in one frame file, encoded.
const MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;

/// A card field the frame shows, so its layers can be matched to the fields
/// of another card type.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FrameField {
    pub id: String,
    pub label: String,
    /// The field kind, as in card types.
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameAsset {
    pub kind: AssetKind,
    pub file_name: String,
    pub mime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<AssetCredit>,
    /// The file, base64.
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FrameFile {
    format: String,
    format_version: u32,
    name: String,
    #[serde(default)]
    saved_at: String,
    #[serde(default)]
    fields: Vec<FrameField>,
    data: Value,
    /// By the asset id the layout uses.
    #[serde(default)]
    assets: BTreeMap<String, FrameAsset>,
}

/// One frame as the "New template" screen shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    /// File name in the frames folder; names the frame in other calls.
    pub file: String,
    pub name: String,
    pub saved_at: String,
    pub fields: Vec<FrameField>,
    pub data: Value,
    /// Asset id in the layout -> `data:` URL, for the preview.
    pub images: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameLibrary {
    pub frames: Vec<Frame>,
    /// Files that could not be read, with the reason.
    pub problems: Vec<String>,
}

fn invalid(m: impl Into<String>) -> CoreError {
    CoreError::Validation(m.into())
}

/// The file of a frame, refusing anything that is not a plain file name.
fn frame_path(dir: &Path, file: &str) -> CoreResult<PathBuf> {
    let p = Path::new(file);
    let plain = p.components().count() == 1
        && p.file_name().and_then(|f| f.to_str()) == Some(file)
        && p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
    if !plain {
        return Err(invalid(format!("\"{file}\" is not a frame file")));
    }
    Ok(dir.join(file))
}

fn read(path: &Path) -> CoreResult<FrameFile> {
    let size = fs::metadata(path).at(path)?.len();
    if size > MAX_FILE_BYTES {
        return Err(invalid("the frame file is too large"));
    }
    let f: FrameFile = crate::fsutil::read_json(path)?;
    if f.format != FORMAT {
        return Err(invalid("this is not a Homebrew frame"));
    }
    if f.format_version > FORMAT_VERSION {
        return Err(invalid("this frame was saved by a newer Homebrew"));
    }
    let data = validate::item_data(SetupKind::Template, &f.data)?;
    Ok(FrameFile { data, ..f })
}

/// Asset ids a layout uses.
fn assets_of(d: &TemplateData) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in &d.components {
        for a in [&c.image_asset_id, &c.shape_asset_id, &c.font.asset_id]
            .into_iter()
            .flatten()
        {
            if !out.contains(a) {
                out.push(a.clone());
            }
        }
    }
    out
}

/// Every frame in the folder, by name.
pub fn list(dir: &Path) -> CoreResult<FrameLibrary> {
    let mut out = FrameLibrary {
        frames: vec![],
        problems: vec![],
    };
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(CoreError::io(dir, e)),
    };
    for entry in entries {
        let path = entry.at(dir)?.path();
        let Some(file) = path.file_name().and_then(|f| f.to_str()).map(String::from) else {
            continue;
        };
        if !path.is_file() || frame_path(dir, &file).is_err() {
            continue;
        }
        match read(&path) {
            Ok(f) => out.frames.push(Frame {
                file,
                name: f.name,
                saved_at: f.saved_at,
                fields: f.fields,
                data: f.data,
                images: f
                    .assets
                    .into_iter()
                    .filter(|(_, a)| a.mime.starts_with("image/"))
                    .map(|(id, a)| (id, format!("data:{};base64,{}", a.mime, a.data)))
                    .collect(),
            }),
            Err(e) => out.problems.push(format!("{file}: {e}")),
        }
    }
    out.frames
        .sort_by_key(|f| (f.name.to_lowercase(), f.file.clone()));
    out.problems.sort();
    Ok(out)
}

/// Save a layout of the open project as a frame. Never replaces a file.
pub fn save(
    dir: &Path,
    project: &Project,
    name: &str,
    data: Value,
    fields: Vec<FrameField>,
) -> CoreResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(invalid(format!(
            "a frame needs a name of at most {MAX_NAME} characters"
        )));
    }
    let data = validate::item_data(SetupKind::Template, &data)?;
    let doc: TemplateData =
        serde_json::from_value(data.clone()).map_err(|e| invalid(e.to_string()))?;
    let mut packed = BTreeMap::new();
    for id in assets_of(&doc) {
        let (asset, path) = assets::resolve(project, &id)?;
        let bytes = fs::read(&path).at(&path)?;
        packed.insert(
            id,
            FrameAsset {
                kind: asset.kind,
                file_name: asset.original_filename,
                mime: asset.mime,
                credit: asset.credit,
                data: base64::engine::general_purpose::STANDARD.encode(bytes),
            },
        );
    }
    fs::create_dir_all(dir).at(dir)?;
    let path = unique_path(&dir.join(format!("{}.{EXTENSION}", safe_folder_name(name))));
    write_json_atomic(
        &path,
        &FrameFile {
            format: FORMAT.into(),
            format_version: FORMAT_VERSION,
            name: name.into(),
            saved_at: now_iso(),
            fields,
            data,
            assets: packed,
        },
    )?;
    Ok(path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string())
}

/// Bring a frame into the open project: its pictures, icons and fonts are
/// imported (a file the project already has is reused), and the layout comes
/// back with the project's asset ids.
pub fn bring_in(dir: &Path, project: &Project, file: &str) -> CoreResult<Value> {
    let f = read(&frame_path(dir, file)?)?;
    let doc: TemplateData =
        serde_json::from_value(f.data.clone()).map_err(|e| invalid(e.to_string()))?;
    let wanted = assets_of(&doc);
    let mut ids: HashMap<String, String> = HashMap::new();
    for id in &wanted {
        let a = f
            .assets
            .get(id)
            .ok_or_else(|| invalid("the frame file is missing one of its pictures or fonts"))?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(a.data.trim())
            .map_err(|_| invalid(format!("{} in the frame is damaged", a.file_name)))?;
        let new = assets::import_bytes(
            project,
            &a.file_name,
            &bytes,
            a.kind,
            ImportOptions::default(),
        )?;
        let asset = match new {
            ImportOutcome::Imported { asset } => {
                if let Some(c) = &a.credit {
                    assets::set_credit(project, std::slice::from_ref(&asset.id), c)?;
                }
                asset
            }
            ImportOutcome::Duplicate { existing } => existing,
        };
        ids.insert(id.clone(), asset.id);
    }
    let mut data = f.data;
    if let Some(list) = data.get_mut("components").and_then(Value::as_array_mut) {
        for c in list {
            for at in ["/imageAssetId", "/shapeAssetId", "/font/assetId"] {
                if let Some(v) = c.pointer_mut(at) {
                    if let Some(new) = v.as_str().and_then(|s| ids.get(s)) {
                        *v = Value::String(new.clone());
                    }
                }
            }
        }
    }
    Ok(data)
}

/// Take a frame out of the library: its file moves to `removed/` in the
/// frames folder, so a mistake can be undone by moving it back.
pub fn remove(dir: &Path, file: &str) -> CoreResult<PathBuf> {
    let path = frame_path(dir, file)?;
    if !path.is_file() {
        return Err(CoreError::NotFound(format!("frame {file}")));
    }
    let bin = dir.join("removed");
    fs::create_dir_all(&bin).at(&bin)?;
    let to = unique_path(&bin.join(format!("{}-{file}", now_stamp())));
    fs::rename(&path, &to).at(&path)?;
    Ok(to)
}

/// Rename a frame (the name shown; its file keeps its name).
pub fn rename(dir: &Path, file: &str, name: &str) -> CoreResult<()> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(invalid(format!(
            "a frame needs a name of at most {MAX_NAME} characters"
        )));
    }
    let path = frame_path(dir, file)?;
    let mut f = read(&path)?;
    f.name = name.into();
    write_json_atomic(&path, &f)
}
