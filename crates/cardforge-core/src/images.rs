//! Card image export helpers. The UI draws cards (SVG) and rasterizes them;
//! the core writes the PNG files and hands asset bytes to the renderer.

use crate::assets;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::atomic_write;
use crate::project::Project;
use base64::Engine;
use std::path::Path;

const MAX_PNG_BYTES: usize = 64 * 1024 * 1024;
const MAX_ASSET_BYTES: u64 = 32 * 1024 * 1024;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Write a PNG given as base64. Refuses anything that is not a PNG, a
/// destination without the `.png` extension, and existing files unless
/// `overwrite` is set.
pub fn write_png(dest: &Path, data_base64: &str, overwrite: bool) -> CoreResult<()> {
    let ext_ok = dest
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if !ext_ok {
        return Err(CoreError::Validation(
            "card images are saved as .png files".into(),
        ));
    }
    let raw = data_base64
        .split_once("base64,")
        .map(|(_, d)| d)
        .unwrap_or(data_base64);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .map_err(|_| CoreError::Validation("the image data is not valid".into()))?;
    if bytes.len() > MAX_PNG_BYTES {
        return Err(CoreError::Validation(
            "the image is larger than 64 MB".into(),
        ));
    }
    if !bytes.starts_with(PNG_MAGIC) {
        return Err(CoreError::Validation("the image data is not a PNG".into()));
    }
    if dest.exists() && !overwrite {
        return Err(CoreError::AlreadyExists(dest.display().to_string()));
    }
    atomic_write(dest, &bytes)
}

/// An asset of the open project as a `data:` URL, so a card drawing can be
/// rasterized with its images and fonts embedded.
pub fn asset_data_url(project: &Project, id: &str) -> CoreResult<String> {
    let (asset, path) = assets::resolve(project, id)?;
    let size = std::fs::metadata(&path)
        .map_err(|e| CoreError::io(&path, e))?
        .len();
    if size > MAX_ASSET_BYTES {
        return Err(CoreError::Validation(format!(
            "{} is too large to embed in a card image",
            asset.original_filename
        )));
    }
    let bytes = std::fs::read(&path).map_err(|e| CoreError::io(&path, e))?;
    Ok(format!(
        "data:{};base64,{}",
        asset.mime,
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}
