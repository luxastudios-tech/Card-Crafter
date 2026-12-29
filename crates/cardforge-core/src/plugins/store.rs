//! The installed plugins, in a folder of the user's own data.
//!
//! ```text
//! plugins/
//!   state.json                      which are on, and which version is used
//!   <id>/versions/<version>/        an unpacked package
//!   <id>/downloads/<hash>           large files, shared by all versions
//! ```
//!
//! The signature is checked again each time a plugin is read, and the
//! program's hash each time it starts, so files changed on disk are not run.

use super::manifest::{Download, PluginManifest, RunsIn};
use super::package::{self, hash_hex, MANIFEST_FILE, SIGNATURE_FILE};
use super::{platform, refuse};
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{read_json, sha256_file, write_json_atomic};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const STATE_FILE: &str = "state.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    on: bool,
    version: String,
    /// The version used before the last update, kept to go back to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    previous: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    plugins: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadInfo {
    #[serde(flatten)]
    pub download: Download,
    pub ready: bool,
}

/// An installed plugin, for the Plugins page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub on: bool,
    pub version: String,
    pub previous: Option<String>,
    /// Missing when the installed files are damaged.
    pub manifest: Option<PluginManifest>,
    pub downloads: Vec<DownloadInfo>,
    /// Why it can't run.
    pub problem: Option<String>,
}

impl Installed {
    pub fn usable(&self) -> bool {
        self.on && self.problem.is_none() && self.manifest.is_some()
    }
}

/// What installing a file would do.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub manifest: PluginManifest,
    /// The installed version this would replace.
    pub replaces: Option<String>,
    /// Why it can't be installed.
    pub problem: Option<String>,
}

/// What to start, checked just before.
#[derive(Debug, Clone)]
pub struct Program {
    pub path: PathBuf,
    pub folder: PathBuf,
    pub manifest: PluginManifest,
    /// The downloads that are there, by id.
    pub downloads: BTreeMap<String, PathBuf>,
}

pub struct Store {
    root: PathBuf,
    trusted: Vec<String>,
    runs_in: RunsIn,
    lock: Mutex<()>,
}

impl Store {
    pub fn new(root: PathBuf, trusted: Vec<String>, runs_in: RunsIn) -> Self {
        Store {
            root,
            trusted,
            runs_in,
            lock: Mutex::new(()),
        }
    }

    fn state(&self) -> CoreResult<State> {
        let p = self.root.join(STATE_FILE);
        if p.exists() {
            read_json(&p)
        } else {
            Ok(State::default())
        }
    }

    fn change<T>(&self, f: impl FnOnce(&mut State) -> CoreResult<T>) -> CoreResult<T> {
        let _held = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut s = self.state()?;
        let out = f(&mut s)?;
        write_json_atomic(&self.root.join(STATE_FILE), &s)?;
        Ok(out)
    }

    fn versions(&self, id: &str) -> PathBuf {
        self.root.join(id).join("versions")
    }

    fn download_path(&self, id: &str, d: &Download) -> PathBuf {
        self.root
            .join(id)
            .join("downloads")
            .join(d.hash.trim_start_matches("sha256:").to_lowercase())
    }

    fn read(&self, id: &str, version: &str) -> CoreResult<PluginManifest> {
        let dir = self.versions(id).join(version);
        let raw = fs::read(dir.join(MANIFEST_FILE))
            .map_err(|_| refuse("its files are missing; install it again"))?;
        let sig = fs::read(dir.join(SIGNATURE_FILE)).ok();
        let m = package::verify(&raw, sig.as_deref(), &self.trusted)?;
        if m.id != id || m.version != version {
            return Err(refuse("its files were mixed up; install it again"));
        }
        Ok(m)
    }

    fn info(&self, id: &str, e: &Entry) -> Installed {
        let (manifest, problem) = match self.read(id, &e.version) {
            Ok(m) => {
                let p = m.check_fits(self.runs_in, &platform()).err();
                (Some(m), p)
            }
            Err(CoreError::Validation(m)) => (None, Some(m)),
            Err(x) => (None, Some(x.to_string())),
        };
        let downloads = manifest
            .iter()
            .flat_map(|m| &m.downloads)
            .map(|d| DownloadInfo {
                ready: fs::metadata(self.download_path(id, d)).is_ok_and(|f| f.len() == d.size),
                download: d.clone(),
            })
            .collect();
        Installed {
            id: id.into(),
            on: e.on,
            version: e.version.clone(),
            previous: e.previous.clone(),
            manifest,
            downloads,
            problem,
        }
    }

    /// Whether any key is trusted, so that something could be installed.
    pub fn can_install(&self) -> bool {
        !self.trusted.is_empty()
    }

    pub fn list(&self) -> CoreResult<Vec<Installed>> {
        Ok(self
            .state()?
            .plugins
            .iter()
            .map(|(id, e)| self.info(id, e))
            .collect())
    }

    pub fn get(&self, id: &str) -> CoreResult<Installed> {
        let s = self.state()?;
        s.plugins
            .get(id)
            .map(|e| self.info(id, e))
            .ok_or_else(|| CoreError::NotFound(format!("plugin {id}")))
    }

    /// Look at a file without installing it.
    pub fn inspect(&self, file: &Path) -> CoreResult<Offer> {
        let manifest = package::inspect(file, &self.trusted)?;
        let replaces = self
            .state()?
            .plugins
            .get(&manifest.id)
            .map(|e| e.version.clone());
        let problem = manifest
            .check_fits(self.runs_in, &platform())
            .err()
            .or_else(|| self.not_newer(&manifest, replaces.as_deref()));
        Ok(Offer {
            manifest,
            replaces,
            problem,
        })
    }

    fn not_newer(&self, m: &PluginManifest, installed: Option<&str>) -> Option<String> {
        let have = semver::Version::parse(installed?).ok()?;
        // A damaged copy may be put back.
        if m.semver() == have && self.read(&m.id, &m.version).is_err() {
            return None;
        }
        match m.semver().cmp(&have) {
            std::cmp::Ordering::Greater => None,
            std::cmp::Ordering::Equal => Some(format!("version {have} is already installed")),
            std::cmp::Ordering::Less => {
                Some(format!("a newer version ({have}) is already installed"))
            }
        }
    }

    /// Install or update. Nothing changes unless the whole file is good.
    /// Stop the plugin first: its files may be in use.
    pub fn install(&self, file: &Path) -> CoreResult<Installed> {
        let offer = self.inspect(file)?;
        if let Some(p) = offer.problem {
            return Err(refuse(p));
        }
        let staging = self
            .root
            .join(format!(".staging-{}", uuid::Uuid::new_v4().simple()));
        let done = (|| {
            let m = package::unpack(file, &staging, &self.trusted)?;
            // The file was read twice; it must still be the one looked at.
            if m != offer.manifest {
                return Err(refuse("the file changed while it was being installed"));
            }
            self.change(|s| {
                let to = self.versions(&m.id).join(&m.version);
                if to.exists() {
                    fs::remove_dir_all(&to).at(&to)?;
                }
                fs::create_dir_all(self.versions(&m.id)).at(&to)?;
                fs::rename(&staging, &to).at(&to)?;
                let old = s.plugins.get(&m.id).cloned();
                let previous = match &old {
                    Some(o) if o.version != m.version => Some(o.version.clone()),
                    Some(o) => o.previous.clone(),
                    None => None,
                };
                let e = Entry {
                    on: old.is_none_or(|o| o.on),
                    version: m.version.clone(),
                    previous,
                };
                s.plugins.insert(m.id.clone(), e.clone());
                Ok((m.id.clone(), e))
            })
        })();
        let _ = fs::remove_dir_all(&staging);
        let (id, e) = done?;
        self.tidy(&id, &e);
        Ok(self.info(&id, &e))
    }

    /// Remove versions and downloads nothing uses any more.
    fn tidy(&self, id: &str, e: &Entry) {
        let keep = [Some(&e.version), e.previous.as_ref()];
        let mut wanted = Vec::new();
        for v in keep.into_iter().flatten() {
            match self.read(id, v) {
                Ok(m) => wanted.extend(m.downloads.iter().map(|d| self.download_path(id, d))),
                // Not readable: leave the downloads alone.
                Err(_) => return,
            }
        }
        for f in fs::read_dir(self.versions(id))
            .into_iter()
            .flatten()
            .flatten()
        {
            if !keep
                .iter()
                .flatten()
                .any(|v| f.file_name().to_string_lossy() == **v)
            {
                let _ = fs::remove_dir_all(f.path());
            }
        }
        for f in fs::read_dir(self.root.join(id).join("downloads"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let p = f.path();
            if !wanted.iter().any(|w| *w == p || part(w) == p) {
                let _ = fs::remove_file(p);
            }
        }
    }

    pub fn set_on(&self, id: &str, on: bool) -> CoreResult<Installed> {
        let e = self.change(|s| {
            let e = s
                .plugins
                .get_mut(id)
                .ok_or_else(|| CoreError::NotFound(format!("plugin {id}")))?;
            e.on = on;
            Ok(e.clone())
        })?;
        Ok(self.info(id, &e))
    }

    /// Use the version from before the last update again.
    pub fn go_back(&self, id: &str) -> CoreResult<Installed> {
        let e = self.change(|s| {
            let e = s
                .plugins
                .get_mut(id)
                .ok_or_else(|| CoreError::NotFound(format!("plugin {id}")))?;
            let old = e
                .previous
                .clone()
                .ok_or_else(|| refuse("there is no earlier version to go back to"))?;
            self.read(id, &old)?;
            e.version = old;
            e.previous = None;
            Ok(e.clone())
        })?;
        self.tidy(id, &e);
        Ok(self.info(id, &e))
    }

    /// Remove a plugin and everything it downloaded.
    pub fn remove(&self, id: &str) -> CoreResult<()> {
        self.change(|s| {
            s.plugins
                .remove(id)
                .ok_or_else(|| CoreError::NotFound(format!("plugin {id}")))?;
            let dir = self.root.join(id);
            if dir.exists() {
                fs::remove_dir_all(&dir).at(&dir)?;
            }
            Ok(())
        })
    }

    /// An installed plugin as one signed file, for a game to carry.
    pub fn package(&self, id: &str) -> CoreResult<Vec<u8>> {
        let i = self.get(id)?;
        if !i.manifest.is_some_and(|m| m.in_games) {
            return Err(refuse("this plugin can't be part of a published game"));
        }
        package::repack(&self.versions(id).join(&i.version), &self.trusted)
    }

    /// Install the plugin a game brought, unless this version or a newer one
    /// is here already.
    pub fn install_carried(&self, file: &Path) -> CoreResult<Installed> {
        let m = package::inspect(file, &self.trusted)?;
        match self.get(&m.id) {
            Ok(i)
                if i.usable()
                    && i.manifest
                        .as_ref()
                        .is_some_and(|h| h.semver() >= m.semver()) =>
            {
                Ok(i)
            }
            _ => self.install(file),
        }
    }

    /// The program to start, with its hash checked.
    pub fn program(&self, id: &str) -> CoreResult<Program> {
        let i = self.get(id)?;
        if let Some(p) = i.problem {
            return Err(refuse(p));
        }
        if !i.on {
            return Err(refuse("this plugin is switched off"));
        }
        let m = i
            .manifest
            .ok_or_else(|| refuse("its files are missing; install it again"))?;
        let folder = self.versions(id).join(&i.version);
        let system = platform();
        // Everything in the program's folder can be loaded by it.
        for (name, want) in m
            .files
            .iter()
            .filter(|(n, _)| n.starts_with(&format!("bin/{system}/")))
        {
            let have = sha256_file(&folder.join(name))
                .map_err(|_| refuse("its files are missing; install it again"))?;
            if !want.eq_ignore_ascii_case(&format!("sha256:{have}")) {
                return Err(refuse("its files were changed; install it again"));
            }
        }
        let path = folder.join(&m.programs[&system]);
        let downloads = i
            .downloads
            .iter()
            .filter(|d| d.ready)
            .map(|d| (d.download.id.clone(), self.download_path(id, &d.download)))
            .collect();
        Ok(Program {
            path,
            folder,
            manifest: m,
            downloads,
        })
    }

    fn download(&self, id: &str, download: &str) -> CoreResult<Download> {
        self.get(id)?
            .manifest
            .and_then(|m| m.downloads.into_iter().find(|d| d.id == download))
            .ok_or_else(|| CoreError::NotFound(format!("download {download}")))
    }

    /// How much of a download is already there from an earlier try, and where
    /// the rest comes from.
    pub fn download_start(&self, id: &str, download: &str) -> CoreResult<(Download, u64)> {
        let d = self.download(id, download)?;
        let have = fs::metadata(part(&self.download_path(id, &d)))
            .map(|m| m.len())
            .unwrap_or(0);
        Ok((d.clone(), if have < d.size { have } else { 0 }))
    }

    /// Take a download from `from`, which starts at byte `at` (0, or what
    /// [`Self::download_start`] said). `progress` gets the bytes so far and
    /// stops it by returning false; what arrived is kept for the next try.
    pub fn receive(
        &self,
        id: &str,
        download: &str,
        from: &mut dyn Read,
        at: u64,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> CoreResult<()> {
        let d = self.download(id, download)?;
        let to = self.download_path(id, &d);
        let tmp = part(&to);
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir).at(dir)?;
        }
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; 1024 * 1024];
        let mut done = 0u64;
        let mut out = if at > 0 {
            let mut f = fs::OpenOptions::new()
                .read(true)
                .append(true)
                .open(&tmp)
                .at(&tmp)?;
            loop {
                let n = f.read(&mut buf).at(&tmp)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
                done += n as u64;
            }
            if done != at {
                return Err(refuse(
                    "the download can't go on where it stopped; try again",
                ));
            }
            f
        } else {
            File::create(&tmp).at(&tmp)?
        };
        loop {
            if !progress(done) {
                return Err(CoreError::Cancelled("the download".into()));
            }
            let n = from
                .read(&mut buf)
                .map_err(|e| CoreError::Other(format!("the download stopped: {e}")))?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > d.size {
                break;
            }
            hash.update(&buf[..n]);
            out.write_all(&buf[..n]).at(&tmp)?;
        }
        if done < d.size {
            out.flush().at(&tmp)?;
            return Err(CoreError::Other(
                "the download stopped early; try again to go on".into(),
            ));
        }
        out.sync_all().at(&tmp)?;
        drop(out);
        if done != d.size || !d.hash.eq_ignore_ascii_case(&hash_hex(hash)) {
            let _ = fs::remove_file(&tmp);
            return Err(refuse(format!("this is not the file \"{}\" needs", d.name)));
        }
        fs::rename(&tmp, &to).at(&to)
    }

    /// Use a file the user already has as a download. It is copied.
    pub fn import_download(
        &self,
        id: &str,
        download: &str,
        file: &Path,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> CoreResult<()> {
        let d = self.download(id, download)?;
        let mut f = File::open(file).at(file)?;
        if f.metadata().at(file)?.len() != d.size {
            return Err(refuse(format!("this is not the file \"{}\" needs", d.name)));
        }
        self.receive(id, download, &mut f, 0, progress)
    }

    pub fn remove_download(&self, id: &str, download: &str) -> CoreResult<()> {
        let p = self.download_path(id, &self.download(id, download)?);
        for p in [part(&p), p] {
            if p.exists() {
                fs::remove_file(&p).at(&p)?;
            }
        }
        Ok(())
    }
}

fn part(p: &Path) -> PathBuf {
    p.with_extension("part")
}
