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
    write_png_at(dest, data_base64, overwrite, None)
}

/// [`write_png`], recording a print resolution (dots per inch) in the file,
/// so printing it at "actual size" gives real-size cards.
pub fn write_png_at(
    dest: &Path,
    data_base64: &str,
    overwrite: bool,
    dpi: Option<u32>,
) -> CoreResult<()> {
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
    let bytes = match dpi {
        Some(d) if (1..=10_000).contains(&d) => with_dpi(&bytes, d)?,
        Some(_) => {
            return Err(CoreError::Validation(
                "the print resolution must be 1 to 10000 dpi".into(),
            ))
        }
        None => bytes,
    };
    atomic_write(dest, &bytes)
}

/// Set a PNG's physical pixel size (`pHYs`), replacing any there is.
pub fn with_dpi(png: &[u8], dpi: u32) -> CoreResult<Vec<u8>> {
    let bad = || CoreError::Validation("the image data is not a valid PNG".into());
    if !png.starts_with(PNG_MAGIC) {
        return Err(bad());
    }
    let per_metre = (f64::from(dpi) / 0.0254).round() as u32;
    let mut data = Vec::with_capacity(9);
    data.extend_from_slice(&per_metre.to_be_bytes());
    data.extend_from_slice(&per_metre.to_be_bytes());
    data.push(1); // unit: metre
    let mut chunk = Vec::with_capacity(21);
    chunk.extend_from_slice(&9u32.to_be_bytes());
    chunk.extend_from_slice(b"pHYs");
    chunk.extend_from_slice(&data);
    chunk.extend_from_slice(&crc32fast::hash(&chunk[4..]).to_be_bytes());

    let mut out = Vec::with_capacity(png.len() + chunk.len());
    out.extend_from_slice(PNG_MAGIC);
    let mut at = PNG_MAGIC.len();
    let mut inserted = false;
    while at + 12 <= png.len() {
        let len = u32::from_be_bytes(png[at..at + 4].try_into().map_err(|_| bad())?) as usize;
        let end = at
            .checked_add(12 + len)
            .filter(|e| *e <= png.len())
            .ok_or_else(bad)?;
        let kind = &png[at + 4..at + 8];
        if kind != b"pHYs" {
            out.extend_from_slice(&png[at..end]);
        }
        if kind == b"IHDR" && !inserted {
            out.extend_from_slice(&chunk);
            inserted = true;
        }
        at = end;
    }
    if !inserted || at != png.len() {
        return Err(bad());
    }
    Ok(out)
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
