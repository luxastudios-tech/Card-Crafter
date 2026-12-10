//! Filesystem helpers: atomic writes, timestamps, safe copies.

use crate::error::{CoreError, CoreResult, IoContext};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Current UTC time as RFC 3339 with second precision, e.g. `2026-12-06T06:30:00Z`.
pub fn now_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Filesystem-safe timestamp, e.g. `20261206-063000`.
pub fn now_stamp() -> String {
    chrono::Utc::now().format("%Y%m%d-%H%M%S%3f").to_string()
}

/// Write `bytes` to `path` atomically: write a sibling temp file, flush and
/// sync it, then rename over the target. A crash mid-write never leaves a
/// truncated target file.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> CoreResult<()> {
    let dir = path
        .parent()
        .ok_or_else(|| CoreError::Other(format!("no parent directory for {}", path.display())))?;
    fs::create_dir_all(dir).at(dir)?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let tmp = dir.join(format!(
        ".{file_name}.{}.tmp",
        uuid::Uuid::new_v4().simple()
    ));
    {
        let mut f = fs::File::create(&tmp).at(&tmp)?;
        f.write_all(bytes).at(&tmp)?;
        f.sync_all().at(&tmp)?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(CoreError::io(path, e));
    }
    Ok(())
}

/// Serialize `value` as pretty JSON and write it atomically.
pub fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> CoreResult<()> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|e| CoreError::Json {
        path: path.into(),
        message: e.to_string(),
    })?;
    bytes.push(b'\n');
    atomic_write(path, &bytes)
}

/// Read and parse a JSON file.
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> CoreResult<T> {
    let bytes = fs::read(path).at(path)?;
    serde_json::from_slice(&bytes).map_err(|e| CoreError::Json {
        path: path.into(),
        message: e.to_string(),
    })
}

/// Recursively copy a directory. Skips entries for which `skip` returns true
/// (relative path from `src`). Refuses to overwrite existing files.
pub fn copy_dir_filtered(src: &Path, dst: &Path, skip: &dyn Fn(&Path) -> bool) -> CoreResult<()> {
    fn walk(root: &Path, cur: &Path, dst: &Path, skip: &dyn Fn(&Path) -> bool) -> CoreResult<()> {
        for entry in fs::read_dir(cur).at(cur)? {
            let entry = entry.at(cur)?;
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            if skip(&rel) {
                continue;
            }
            let ft = entry.file_type().at(&path)?;
            let target = dst.join(&rel);
            if ft.is_symlink() {
                continue; // never follow links out of a project
            } else if ft.is_dir() {
                fs::create_dir_all(&target).at(&target)?;
                walk(root, &path, dst, skip)?;
            } else {
                if target.exists() {
                    return Err(CoreError::AlreadyExists(target.display().to_string()));
                }
                if let Some(p) = target.parent() {
                    fs::create_dir_all(p).at(p)?;
                }
                fs::copy(&path, &target).at(&path)?;
            }
        }
        Ok(())
    }
    fs::create_dir_all(dst).at(dst)?;
    walk(src, src, dst, skip)
}

/// Return a path that does not exist yet by appending `-2`, `-3`, ... before
/// the extension.
pub fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    (2..)
        .map(|n| dir.join(format!("{stem}-{n}{ext}")))
        .find(|p| !p.exists())
        .expect("infinite iterator")
}

/// Turn a display name into a safe folder name (Windows-safe characters only).
pub fn safe_folder_name(name: &str) -> String {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let mut s: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    s = s.trim().trim_end_matches('.').trim().to_string();
    if s.is_empty() {
        s = "Untitled".into();
    }
    if RESERVED.contains(&s.to_uppercase().as_str()) {
        s.push('_');
    }
    s.chars().take(80).collect()
}

/// SHA-256 of a file, hex encoded.
pub fn sha256_file(path: &Path) -> CoreResult<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = fs::File::open(path).at(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).at(path)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_content() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.json");
        atomic_write(&p, b"one").unwrap();
        atomic_write(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        // no temp files left behind
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    }

    #[test]
    fn unique_path_appends_suffix() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("art.png");
        assert_eq!(unique_path(&p), p);
        fs::write(&p, b"x").unwrap();
        assert_eq!(unique_path(&p), d.path().join("art-2.png"));
    }

    #[test]
    fn safe_folder_names() {
        assert_eq!(safe_folder_name("My: Game?"), "My_ Game_");
        assert_eq!(safe_folder_name("  "), "Untitled");
        assert_eq!(safe_folder_name("con"), "con_");
        assert_eq!(safe_folder_name("Dots..."), "Dots");
    }
}

/// At most `max` bytes of `s`, cut at a character boundary, with "…" when cut.
pub fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

#[cfg(test)]
mod clip_tests {
    #[test]
    fn clip_cuts_at_a_character_boundary() {
        assert_eq!(super::clip("abc", 5), "abc");
        assert_eq!(super::clip("abcdef", 3), "abc…");
        assert_eq!(super::clip("ééé", 3), "é…");
    }
}
