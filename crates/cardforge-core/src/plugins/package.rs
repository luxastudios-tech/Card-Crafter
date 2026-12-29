//! Reading, unpacking, building and signing `.cfplugin` files.
//!
//! The signature is checked on the exact bytes of `plugin.json` before
//! anything else in the file is believed. The manifest lists the hash of every
//! other file, and unpacking checks each one as it is written.

use super::manifest::PluginManifest;
use super::refuse;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::publish::key::{self, PublisherKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

pub const MANIFEST_FILE: &str = "plugin.json";
pub const SIGNATURE_FILE: &str = "plugin.sig";
const MAX_MANIFEST: u64 = 1024 * 1024;
const MAX_FILES: usize = 500;
/// The whole package, unpacked. Larger things are downloads.
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureFile {
    pub algorithm: String,
    pub public_key: String,
    pub signature: String,
}

type Zip = zip::ZipArchive<BufReader<File>>;

fn open(path: &Path) -> CoreResult<Zip> {
    let f = File::open(path).at(path)?;
    let zip = zip::ZipArchive::new(BufReader::new(f))
        .map_err(|_| refuse("this file is not a Homebrew plugin (it is not a zip file)"))?;
    if zip.len() > MAX_FILES {
        return Err(refuse(
            "this file is not a Homebrew plugin (too many files)",
        ));
    }
    Ok(zip)
}

fn small(zip: &mut Zip, name: &str) -> CoreResult<Option<Vec<u8>>> {
    let e = match zip.by_name(name) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(refuse(format!("the plugin file is damaged: {e}"))),
    };
    let mut out = Vec::new();
    e.take(MAX_MANIFEST + 1)
        .read_to_end(&mut out)
        .map_err(|e| refuse(format!("\"{name}\" could not be read: {e}")))?;
    if out.len() as u64 > MAX_MANIFEST {
        return Err(refuse(format!("\"{name}\" is too large")));
    }
    Ok(Some(out))
}

/// Check a manifest against its signature. `trusted` are the keys whose
/// plugins may run; with none matching, nothing in the package is used.
pub fn verify(
    manifest: &[u8],
    signature: Option<&[u8]>,
    trusted: &[String],
) -> CoreResult<PluginManifest> {
    let sig = signature
        .ok_or_else(|| refuse("this plugin is not signed, so Homebrew will not run it"))?;
    let sig: SignatureFile =
        serde_json::from_slice(sig).map_err(|_| refuse("this plugin's signature is damaged"))?;
    if !trusted.iter().any(|k| k == sig.public_key.trim()) {
        return Err(refuse(
            "this is not an official Homebrew plugin, so Homebrew will not run it",
        ));
    }
    if sig.algorithm != "ed25519" || !key::verify(&sig.public_key, manifest, &sig.signature) {
        return Err(refuse(
            "this plugin was changed after it was signed, so Homebrew will not run it",
        ));
    }
    parse(manifest)
}

fn parse(manifest: &[u8]) -> CoreResult<PluginManifest> {
    let m: PluginManifest = serde_json::from_slice(manifest)
        .map_err(|e| refuse(format!("plugin.json is not valid: {e}")))?;
    m.check()
        .map_err(|e| refuse(format!("this plugin can't be used: {e}")))?;
    Ok(m)
}

/// Where a file may be in a package. Names are checked as written.
fn allowed(name: &str) -> bool {
    let plain = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && !s.starts_with('.')
            && !s.ends_with('.')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    match name.split('/').collect::<Vec<_>>()[..] {
        ["README.md" | "LICENSE.txt"] => true,
        ["licenses" | "data", file] => plain(file),
        ["bin", system, file] => plain(system) && plain(file),
        _ => false,
    }
}

pub fn hash_hex(h: Sha256) -> String {
    format!("sha256:{}", hex::encode(h.finalize()))
}

/// Read the manifest and check its signature, without unpacking anything.
pub fn inspect(path: &Path, trusted: &[String]) -> CoreResult<PluginManifest> {
    let mut zip = open(path)?;
    head(&mut zip, trusted).map(|(m, _, _)| m)
}

fn head(zip: &mut Zip, trusted: &[String]) -> CoreResult<(PluginManifest, Vec<u8>, Vec<u8>)> {
    let raw = manifest_bytes(zip)?;
    let sig = small(zip, SIGNATURE_FILE)?;
    let m = verify(&raw, sig.as_deref(), trusted)?;
    Ok((m, raw, sig.unwrap_or_default()))
}

fn manifest_bytes(zip: &mut Zip) -> CoreResult<Vec<u8>> {
    small(zip, MANIFEST_FILE)?
        .ok_or_else(|| refuse("this file is not a Homebrew plugin (it has no plugin.json)"))
}

/// Go through every file but the manifest and signature, checking its place,
/// size and hash. `sink` gets the bytes; a file is complete only when the
/// whole call succeeds.
fn each_file(
    zip: &mut Zip,
    files: &BTreeMap<String, String>,
    mut sink: impl FnMut(&str) -> CoreResult<Box<dyn Write>>,
) -> CoreResult<()> {
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut e = zip
            .by_index(i)
            .map_err(|e| refuse(format!("the plugin file is damaged: {e}")))?;
        let name = e
            .name()
            .map_err(|_| refuse("a file name is not valid UTF-8"))?
            .to_string();
        if e.is_dir() {
            continue;
        }
        if !seen.insert(name.to_lowercase()) {
            return Err(refuse(format!("\"{name}\" appears twice")));
        }
        if name == MANIFEST_FILE || name == SIGNATURE_FILE {
            continue;
        }
        if e.is_symlink() || !allowed(&name) {
            return Err(refuse(format!(
                "\"{name}\" is not part of the plugin format"
            )));
        }
        let want = files.get(&name).ok_or_else(|| {
            refuse(format!(
                "this plugin was changed after it was signed (\"{name}\" was added)"
            ))
        })?;
        let mut out = sink(&name)?;
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = e
                .read(&mut buf)
                .map_err(|x| refuse(format!("\"{name}\" could not be read: {x}")))?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > MAX_TOTAL {
                return Err(refuse("the plugin is larger than 1 GB"));
            }
            hash.update(&buf[..n]);
            out.write_all(&buf[..n]).at(name.as_str())?;
        }
        out.flush().at(name.as_str())?;
        if !want.eq_ignore_ascii_case(&hash_hex(hash)) {
            return Err(refuse(format!(
                "this plugin was changed after it was signed (\"{name}\" changed)"
            )));
        }
    }
    if let Some(missing) = files.keys().find(|f| !seen.contains(&f.to_lowercase())) {
        return Err(refuse(format!(
            "this plugin is not complete (\"{missing}\" is missing)"
        )));
    }
    Ok(())
}

/// Check the whole package and unpack it into `dest`, which must not exist.
pub fn unpack(path: &Path, dest: &Path, trusted: &[String]) -> CoreResult<PluginManifest> {
    let mut zip = open(path)?;
    let (m, raw, sig) = head(&mut zip, trusted)?;
    std::fs::create_dir_all(dest).at(dest)?;
    let programs: HashSet<&String> = m.programs.values().collect();
    each_file(&mut zip, &m.files, |name| {
        let to = dest.join(name);
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).at(dir)?;
        }
        let f = File::create(&to).at(&to)?;
        #[cfg(unix)]
        if programs.contains(&name.to_string()) {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(std::fs::Permissions::from_mode(0o755))
                .at(&to)?;
        }
        Ok(Box::new(BufWriter::new(f)))
    })?;
    #[cfg(not(unix))]
    let _ = programs;
    for (name, bytes) in [(MANIFEST_FILE, &raw), (SIGNATURE_FILE, &sig)] {
        let to = dest.join(name);
        std::fs::write(&to, bytes).at(&to)?;
    }
    Ok(m)
}

fn zerr(e: zip::result::ZipError) -> CoreError {
    CoreError::Other(format!("zip: {e}"))
}

/// Pack a folder that holds `plugin.json` (its `files` are filled in here)
/// and the files beside it into an unsigned package.
pub fn build(folder: &Path, out: &Path) -> CoreResult<PluginManifest> {
    fn walk(root: &Path, dir: &Path, list: &mut Vec<String>) -> CoreResult<()> {
        for e in std::fs::read_dir(dir).at(dir)? {
            let p = e.at(dir)?.path();
            if p.is_dir() {
                walk(root, &p, list)?;
            } else if let Ok(rel) = p.strip_prefix(root) {
                let parts: Vec<_> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .collect();
                list.push(parts.join("/"));
            }
        }
        Ok(())
    }
    let mut names = Vec::new();
    walk(folder, folder, &mut names)?;
    names.retain(|n| n != MANIFEST_FILE && n != SIGNATURE_FILE);
    names.sort();
    if let Some(bad) = names.iter().find(|n| !allowed(n)) {
        return Err(refuse(format!(
            "\"{bad}\" is not part of the plugin format"
        )));
    }
    let mut m: PluginManifest = crate::fsutil::read_json(&folder.join(MANIFEST_FILE))?;
    m.files = names
        .iter()
        .map(|n| {
            Ok((
                n.clone(),
                format!("sha256:{}", crate::fsutil::sha256_file(&folder.join(n))?),
            ))
        })
        .collect::<CoreResult<_>>()?;
    m.check().map_err(refuse)?;
    let raw = serde_json::to_vec_pretty(&m).map_err(|e| CoreError::Other(e.to_string()))?;

    let f = File::create(out).at(out)?;
    let mut z = zip::ZipWriter::new(BufWriter::new(f));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    z.start_file(MANIFEST_FILE, opt).map_err(zerr)?;
    z.write_all(&raw).at(out)?;
    for n in &names {
        z.start_file(n.as_str(), opt).map_err(zerr)?;
        let p = folder.join(n);
        std::io::copy(&mut File::open(&p).at(&p)?, &mut z).at(&p)?;
    }
    z.finish().map_err(zerr)?.flush().at(out)?;
    Ok(m)
}

/// Pack an unpacked plugin again, with the signature it came with.
pub fn repack(folder: &Path, trusted: &[String]) -> CoreResult<Vec<u8>> {
    let read = |n: &str| {
        let p = folder.join(n);
        std::fs::read(&p).at(&p)
    };
    let (raw, sig) = (read(MANIFEST_FILE)?, read(SIGNATURE_FILE)?);
    let m = verify(&raw, Some(&sig), trusted)?;
    let mut buf = std::io::Cursor::new(vec![]);
    let mut z = zip::ZipWriter::new(&mut buf);
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut add = |name: &str, bytes: &[u8]| -> CoreResult<()> {
        z.start_file(name, opt).map_err(zerr)?;
        z.write_all(bytes).at(folder)
    };
    add(MANIFEST_FILE, &raw)?;
    add(SIGNATURE_FILE, &sig)?;
    for (name, want) in &m.files {
        let bytes = read(name)?;
        if !want.eq_ignore_ascii_case(&hash_hex(Sha256::new_with_prefix(&bytes))) {
            return Err(refuse("the plugin's files were changed; install it again"));
        }
        add(name, &bytes)?;
    }
    z.finish().map_err(zerr)?;
    Ok(buf.into_inner())
}

/// Sign a package made by [`build`]. Every file is checked against the
/// manifest first, so a key never vouches for a damaged package.
pub fn sign(path: &Path, out: &Path, signer: &PublisherKey) -> CoreResult<PluginManifest> {
    if out.exists() {
        return Err(CoreError::AlreadyExists(out.display().to_string()));
    }
    let mut zip = open(path)?;
    let raw = manifest_bytes(&mut zip)?;
    let m = parse(&raw)?;
    each_file(&mut zip, &m.files, |_| Ok(Box::new(std::io::sink())))?;
    let sig = SignatureFile {
        algorithm: "ed25519".into(),
        public_key: signer.public_key(),
        signature: signer.sign(&raw),
    };
    let tmp = out.with_extension("part");
    let done = (|| {
        let mut z = zip::ZipWriter::new(BufWriter::new(File::create(&tmp).at(&tmp)?));
        z.start_file(SIGNATURE_FILE, zip::write::SimpleFileOptions::default())
            .map_err(zerr)?;
        z.write_all(&serde_json::to_vec_pretty(&sig).map_err(|e| CoreError::Other(e.to_string()))?)
            .at(&tmp)?;
        for i in 0..zip.len() {
            let e = zip.by_index_raw(i).map_err(zerr)?;
            if e.name().is_ok_and(|n| n == SIGNATURE_FILE) {
                continue;
            }
            z.raw_copy_file(e).map_err(zerr)?;
        }
        z.finish().map_err(zerr)?.flush().at(&tmp)?;
        std::fs::rename(&tmp, out).at(out)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.map(|()| m)
}
