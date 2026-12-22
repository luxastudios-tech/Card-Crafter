//! Files the UI draws or composes and the core writes: print sheets, PDFs,
//! web pages and Tabletop Simulator decks. Only these types can be written,
//! each checked against its content, and never over an existing file unless
//! asked.

use crate::error::{CoreError, CoreResult};
use crate::fsutil::atomic_write;
use crate::project::Project;
use base64::Engine;
use std::collections::BTreeMap;
use std::path::Path;

const MAX_BYTES: usize = 512 * 1024 * 1024;

fn matches_type(ext: &str, b: &[u8]) -> bool {
    match ext {
        "png" => b.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => b.starts_with(&[0xFF, 0xD8, 0xFF]),
        "pdf" => b.starts_with(b"%PDF-"),
        "json" => serde_json::from_slice::<serde::de::IgnoredAny>(b).is_ok(),
        "html" | "txt" => std::str::from_utf8(b).is_ok(),
        _ => false,
    }
}

/// Write a file given as base64 (a `data:` URL is fine too).
pub fn write_file(dest: &Path, data_base64: &str, overwrite: bool) -> CoreResult<()> {
    let ext = dest
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "pdf" | "json" | "html" | "txt"
    ) {
        return Err(CoreError::Validation(format!(
            "\"{}\" is not a kind of file Homebrew exports",
            dest.display()
        )));
    }
    let raw = data_base64
        .split_once("base64,")
        .map(|(_, d)| d)
        .unwrap_or(data_base64);
    if raw.len() / 4 * 3 > MAX_BYTES {
        return Err(CoreError::Validation(
            "the file is larger than 512 MB".into(),
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .map_err(|_| CoreError::Validation("the file's data is not valid".into()))?;
    if !matches_type(&ext, &bytes) {
        return Err(CoreError::Validation(format!(
            "the data is not a .{ext} file"
        )));
    }
    if dest.exists() && !overwrite {
        return Err(CoreError::AlreadyExists(dest.display().to_string()));
    }
    atomic_write(dest, &bytes)
}

const SLIPS_KEY: &str = "print.slips";

/// Card id -> fingerprint of the playtest slip last printed for it, so only
/// changed cards need printing again. Kept with the project, never published.
pub fn printed_slips(project: &Project) -> CoreResult<BTreeMap<String, String>> {
    Ok(project
        .db()
        .get_meta(SLIPS_KEY)?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

/// Remember these slips as printed (others keep their mark).
pub fn mark_printed(project: &Project, slips: BTreeMap<String, String>) -> CoreResult<()> {
    if project.is_read_only() {
        return Err(CoreError::Validation("project is open read-only".into()));
    }
    let mut all = printed_slips(project)?;
    all.extend(slips);
    project
        .db()
        .set_meta(SLIPS_KEY, &serde_json::to_string(&all).unwrap_or_default())
}
