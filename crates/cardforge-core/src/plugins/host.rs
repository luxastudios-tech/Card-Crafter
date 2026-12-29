//! The plugin host: the installed plugins and the ones that are running.
//! Homebrew and Homebrew Player each have one.

use super::manifest::{Access, RunsIn};
use super::process::Process;
use super::store::{Installed, Store};
use super::{official_keys, refuse, HOST_API};
use crate::error::CoreResult;
use crate::project::APP_VERSION;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const HELLO: Duration = Duration::from_secs(20);

pub struct Host {
    pub store: Store,
    running: Mutex<HashMap<String, Arc<Process>>>,
}

impl Host {
    pub fn new(root: PathBuf, runs_in: RunsIn) -> Self {
        Self::trusting(root, runs_in, official_keys())
    }

    /// A host that trusts other keys. For tests and development builds.
    pub fn trusting(root: PathBuf, runs_in: RunsIn, keys: Vec<String>) -> Self {
        Host {
            store: Store::new(root, keys, runs_in),
            running: Mutex::default(),
        }
    }

    fn running(&self) -> MutexGuard<'_, HashMap<String, Arc<Process>>> {
        self.running.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The running program of a plugin, started if needed.
    fn process(&self, id: &str) -> CoreResult<Arc<Process>> {
        let mut running = self.running();
        if let Some(p) = running.get(id).filter(|p| p.running()) {
            return Ok(p.clone());
        }
        let prog = self.store.program(id)?;
        let p = Process::start(&prog.path, &prog.folder)?;
        p.call(
            "hello",
            json!({"hostApi": HOST_API, "appVersion": APP_VERSION, "downloads": prog.downloads}),
            HELLO,
            &AtomicBool::new(false),
            &mut |_| {},
        )?;
        let p = Arc::new(p);
        running.insert(id.into(), p.clone());
        Ok(p)
    }

    /// The plugin that is on and offers a feature.
    pub fn offering(&self, feature: &str) -> CoreResult<Option<Installed>> {
        Ok(self.store.list()?.into_iter().find(|i| {
            i.usable()
                && i.manifest
                    .as_ref()
                    .is_some_and(|m| m.offers.iter().any(|o| o == feature))
        }))
    }

    /// Use a feature. `sends` is what of the project is in `params`, which the
    /// plugin must have asked for. A plugin that crashed is started again
    /// next time.
    pub fn ask(
        &self,
        feature: &str,
        sends: &[Access],
        params: Value,
        limit: Duration,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(Value),
    ) -> CoreResult<Value> {
        let i = self
            .offering(feature)?
            .ok_or_else(|| refuse("no plugin that can do this is installed and switched on"))?;
        let may = i.manifest.map(|m| m.access).unwrap_or_default();
        if sends.iter().any(|a| !may.contains(a)) {
            return Err(refuse(
                "this plugin did not ask for the part of your project this needs",
            ));
        }
        self.process(&i.id)?
            .call(feature, params, limit, cancel, progress)
    }

    pub fn stop(&self, id: &str) {
        let p = self.running().remove(id);
        if let Some(p) = p {
            p.stop();
        }
    }

    pub fn stop_all(&self) {
        let all: Vec<_> = self.running().drain().collect();
        for (_, p) in all {
            p.stop();
        }
    }

    pub fn install(&self, file: &Path) -> CoreResult<Installed> {
        self.stop(&self.store.inspect(file)?.manifest.id);
        self.store.install(file)
    }

    /// Bring the plugin a game carries. A running one is ended only when it
    /// is replaced.
    pub fn install_carried(&self, file: &Path) -> CoreResult<Installed> {
        let offer = self.store.inspect(file)?;
        if offer.problem.is_none() {
            self.stop(&offer.manifest.id);
        }
        self.store.install_carried(file)
    }

    pub fn set_on(&self, id: &str, on: bool) -> CoreResult<Installed> {
        self.stop(id);
        self.store.set_on(id, on)
    }

    pub fn go_back(&self, id: &str) -> CoreResult<Installed> {
        self.stop(id);
        self.store.go_back(id)
    }

    pub fn remove(&self, id: &str) -> CoreResult<()> {
        self.stop(id);
        self.store.remove(id)
    }
}
