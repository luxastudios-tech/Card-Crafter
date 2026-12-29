//! Tauri commands for official plugins: the Plugins page, and the features
//! plugins add to the editors.

use crate::state::AppState;
use cardforge_core::plugins::card_text::{self, Ask, Part};
use cardforge_core::plugins::host::Host;
use cardforge_core::plugins::manifest::PluginManifest;
use cardforge_core::plugins::package;
use cardforge_core::plugins::store::{Installed, Offer};
use cardforge_core::publish::key::{KeyStore, PublisherKey};
use cardforge_core::{CoreError, CoreResult};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

/// Long jobs that can be cancelled, by name.
#[derive(Default)]
pub struct Jobs(Mutex<HashMap<String, Arc<AtomicBool>>>);

struct Job {
    jobs: Arc<Jobs>,
    name: String,
    stop: Arc<AtomicBool>,
}

impl Jobs {
    fn start(self: &Arc<Self>, name: String) -> Cmd<Job> {
        let mut all = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if all.contains_key(&name) {
            return Err(CoreError::Validation("this is already going on".into()));
        }
        let stop = Arc::new(AtomicBool::new(false));
        all.insert(name.clone(), stop.clone());
        Ok(Job {
            jobs: self.clone(),
            name,
            stop,
        })
    }

    fn cancel(&self, name: &str) {
        if let Some(s) = self.0.lock().unwrap_or_else(|p| p.into_inner()).get(name) {
            s.store(true, Ordering::Relaxed);
        }
    }

    pub fn cancel_all(&self) {
        for s in self.0.lock().unwrap_or_else(|p| p.into_inner()).values() {
            s.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let mut all = self.jobs.0.lock().unwrap_or_else(|p| p.into_inner());
        all.remove(&self.name);
    }
}

/// Run something slow without blocking the window.
pub(crate) async fn away<T: Send + 'static>(
    f: impl FnOnce() -> CoreResult<T> + Send + 'static,
) -> Cmd<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| CoreError::Other(e.to_string()))?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginList {
    plugins: Vec<Installed>,
    /// False while this Homebrew knows no official key, so no plugin can be
    /// installed.
    ready: bool,
    /// This computer has an official key, so it can sign plugins.
    signer: bool,
}

/// The publisher key of this computer, if it is an official one.
fn official_signer(config: &Path) -> CoreResult<Option<PublisherKey>> {
    let official = cardforge_core::plugins::official_keys();
    if official.is_empty() {
        return Ok(None);
    }
    Ok(KeyStore::new(config)
        .load()?
        .filter(|k| official.contains(&k.public_key())))
}

#[tauri::command]
pub async fn list_plugins(state: State<'_, AppState>) -> Cmd<PluginList> {
    let host = state.plugins.clone();
    let config = state.paths.config_dir.clone();
    away(move || {
        Ok(PluginList {
            plugins: host.store.list()?,
            ready: host.store.can_install(),
            // A damaged publisher key is the Publish screen's business.
            signer: official_signer(&config).is_ok_and(|k| k.is_some()),
        })
    })
    .await
}

/// For the makers of Homebrew: sign a package that was built but not signed.
#[tauri::command]
pub async fn sign_plugin(
    state: State<'_, AppState>,
    path: PathBuf,
    out: PathBuf,
) -> Cmd<PluginManifest> {
    let config = state.paths.config_dir.clone();
    away(move || {
        let key = official_signer(&config)?.ok_or_else(|| {
            CoreError::Validation("this computer has no official Homebrew key".into())
        })?;
        package::sign(&path, &out, &key)
    })
    .await
}

#[tauri::command]
pub async fn inspect_plugin(state: State<'_, AppState>, path: PathBuf) -> Cmd<Offer> {
    let host = state.plugins.clone();
    away(move || host.store.inspect(&path)).await
}

#[tauri::command]
pub async fn install_plugin(state: State<'_, AppState>, path: PathBuf) -> Cmd<Installed> {
    let host = state.plugins.clone();
    away(move || host.install(&path)).await
}

#[tauri::command]
pub async fn switch_plugin(state: State<'_, AppState>, id: String, on: bool) -> Cmd<Installed> {
    let host = state.plugins.clone();
    away(move || host.set_on(&id, on)).await
}

#[tauri::command]
pub async fn plugin_go_back(state: State<'_, AppState>, id: String) -> Cmd<Installed> {
    let host = state.plugins.clone();
    away(move || host.go_back(&id)).await
}

#[tauri::command]
pub async fn remove_plugin(state: State<'_, AppState>, id: String) -> Cmd<()> {
    let host = state.plugins.clone();
    away(move || host.remove(&id)).await
}

fn download_job(id: &str, download: &str) -> String {
    format!("download:{id}:{download}")
}

/// Get a file a plugin needs from the internet, or copy it from `file`.
/// `progress` gets the bytes so far.
#[tauri::command]
pub async fn plugin_download(
    state: State<'_, AppState>,
    id: String,
    download: String,
    file: Option<PathBuf>,
    progress: Channel<u64>,
) -> Cmd<Installed> {
    let host = state.plugins.clone();
    let job = state.jobs.start(download_job(&id, &download))?;
    away(move || {
        let mut told = Instant::now();
        let mut tell = |done: u64| {
            if told.elapsed() > Duration::from_millis(250) {
                told = Instant::now();
                let _ = progress.send(done);
            }
            !job.stop.load(Ordering::Relaxed)
        };
        // The plugin starts again with the file, or without holding it open.
        host.stop(&id);
        match file {
            Some(f) => host.store.import_download(&id, &download, &f, &mut tell)?,
            None => fetch(&host, &id, &download, &job.stop, &mut tell)?,
        }
        host.stop(&id);
        host.store.get(&id)
    })
    .await
}

#[tauri::command]
pub async fn remove_plugin_download(
    state: State<'_, AppState>,
    id: String,
    download: String,
) -> Cmd<Installed> {
    let host = state.plugins.clone();
    let job = state.jobs.start(download_job(&id, &download))?;
    away(move || {
        let _job = job;
        host.stop(&id);
        host.store.remove_download(&id, &download)?;
        host.store.get(&id)
    })
    .await
}

/// Cancel a download, or the reading of a card's text.
#[tauri::command]
pub fn cancel_plugin_job(state: State<'_, AppState>, name: String) {
    state.jobs.cancel(&name);
}

fn fetch(
    host: &Host,
    id: &str,
    download: &str,
    stop: &Arc<AtomicBool>,
    tell: &mut dyn FnMut(u64) -> bool,
) -> CoreResult<()> {
    let (d, have) = host.store.download_start(id, download)?;
    let (mut body, at) = Body::open(&d.url, have, stop.clone())?;
    host.store.receive(id, download, &mut body, at, tell)
}

const PATIENCE: Duration = Duration::from_secs(60);

/// A file coming from the internet. Reading it ends when the user cancels or
/// nothing arrives for a minute, whatever the connection does.
struct Body {
    from: Receiver<std::io::Result<Vec<u8>>>,
    left: Vec<u8>,
    at: usize,
    stop: Arc<AtomicBool>,
}

impl Body {
    /// Returns the byte it starts at: `have` if the server can go on there,
    /// or 0.
    fn open(url: &str, have: u64, stop: Arc<AtomicBool>) -> CoreResult<(Self, u64)> {
        let no = |e: ureq::Error| {
            CoreError::Other(match e {
                ureq::Error::StatusCode(c) => format!("the download is not available (code {c})"),
                e => format!("could not reach the download. Are you online? ({e})"),
            })
        };
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .tls_config(tls)
            .user_agent("Homebrew")
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(PATIENCE))
            .build()
            .into();
        let mut ask = agent.get(url);
        if have > 0 {
            ask = ask.header("Range", format!("bytes={have}-"));
        }
        let answer = ask.call().map_err(no)?;
        let goes_on = answer.status() == 206
            && answer
                .headers()
                .get("content-range")
                .and_then(|h| h.to_str().ok())
                .is_some_and(|r| r.starts_with(&format!("bytes {have}-")));
        let mut body = answer.into_body().into_reader();
        let (tx, from) = sync_channel(4);
        std::thread::spawn(move || loop {
            let mut buf = vec![0; 256 * 1024];
            let got = body.read(&mut buf).map(|n| {
                buf.truncate(n);
                buf
            });
            let last = got.as_ref().map_or(true, |b| b.is_empty());
            if tx.send(got).is_err() || last {
                return;
            }
        });
        let body = Body {
            from,
            left: vec![],
            at: 0,
            stop,
        };
        Ok((body, if goes_on { have } else { 0 }))
    }
}

impl Read for Body {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        use std::io::{Error, ErrorKind};
        if self.at == self.left.len() {
            let since = Instant::now();
            self.left = loop {
                match self.from.recv_timeout(Duration::from_millis(200)) {
                    Ok(b) => break b?,
                    Err(RecvTimeoutError::Disconnected) => break vec![],
                    Err(RecvTimeoutError::Timeout) => {
                        if self.stop.load(Ordering::Relaxed) {
                            return Err(Error::other("cancelled"));
                        }
                        if since.elapsed() > PATIENCE {
                            return Err(ErrorKind::TimedOut.into());
                        }
                    }
                }
            };
            self.at = 0;
        }
        let n = out.len().min(self.left.len() - self.at);
        out[..n].copy_from_slice(&self.left[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// Which plugin, if any, reads card text, and whether it has what it needs.
#[tauri::command]
pub async fn card_text_reader(state: State<'_, AppState>) -> Cmd<Option<Installed>> {
    let host = state.plugins.clone();
    away(move || host.offering(card_text::FEATURE)).await
}

/// Let the assistant read a card's text. `job` names it for cancelling.
#[tauri::command]
pub async fn read_card_text(
    state: State<'_, AppState>,
    ask: Ask,
    job: String,
    progress: Channel<Value>,
) -> Cmd<Vec<Part>> {
    let host = state.plugins.clone();
    let job = state.jobs.start(job)?;
    away(move || {
        card_text::read(&host, &ask, &job.stop, &mut |p| {
            let _ = progress.send(json!(p));
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_runs_once_and_can_be_cancelled() {
        let jobs = Arc::new(Jobs::default());
        let job = jobs.start("a".into()).unwrap();
        assert!(jobs.start("a".into()).is_err());
        jobs.cancel("b");
        assert!(!job.stop.load(Ordering::Relaxed));
        jobs.cancel("a");
        assert!(job.stop.load(Ordering::Relaxed));
        drop(job);
        assert!(jobs.start("a".into()).is_ok());
    }

    /// Needs the internet: `cargo test -p cardforge-app -- --ignored`.
    #[test]
    #[ignore]
    fn the_assistants_model_can_be_downloaded_and_gone_on_with() {
        let manifest: PluginManifest = serde_json::from_str(include_str!(
            "../../../plugins/assistant/package/plugin.json"
        ))
        .unwrap();
        let d = &manifest.downloads[0];
        let start = |have| Body::open(&d.url, have, Arc::default()).unwrap();
        let (mut body, at) = start(0);
        let mut magic = [0; 4];
        body.read_exact(&mut magic).unwrap();
        assert_eq!((at, &magic), (0, b"GGUF"));
        let (mut body, at) = start(d.size - 1000);
        let mut rest = vec![];
        body.read_to_end(&mut rest).unwrap();
        assert_eq!((at, rest.len()), (d.size - 1000, 1000));
    }
}
