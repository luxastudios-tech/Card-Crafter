//! Application state: configuration, the open project, and well-known paths.

use cardforge_core::agreements::AgreementLog;
use cardforge_core::config::{AppConfig, ConfigNotice, ConfigStore};
use cardforge_core::plugins::host::Host;
use cardforge_core::plugins::manifest::RunsIn;
use cardforge_core::project::Project;
use cardforge_core::{CoreError, CoreResult};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Manager, Runtime, Window};

pub struct Paths {
    pub config_dir: PathBuf,
    pub log_dir: PathBuf,
    pub official_effects: PathBuf,
}

pub struct AppState {
    pub paths: Paths,
    store: ConfigStore,
    pub agreements: AgreementLog,
    config: Mutex<AppConfig>,
    project: Mutex<Option<Project>>,
    /// The effect test bench match, if one is running.
    pub bench: Mutex<Option<cardforge_core::engine::bench::Bench>>,
    /// The game table match (Game Studio > Play), if one is running.
    pub table: Mutex<Option<cardforge_core::engine::bench::Bench>>,
    /// The recorded match being watched, apart from the running ones.
    pub theater: Mutex<Option<cardforge_core::engine::theater::Theater>>,
    /// The keys of the creator's stores.
    pub stores: cardforge_core::purchases::StoreBook,
    /// Official plugins, installed and running.
    pub plugins: Arc<Host>,
    /// Downloads and other work of plugins that can be cancelled.
    pub jobs: Arc<crate::plugin_commands::Jobs>,
    pub startup_notices: Vec<ConfigNotice>,
    _log_guard: tracing_appender::non_blocking::WorkerGuard,
}

impl AppState {
    pub fn initialize<R: Runtime>(app: &AppHandle<R>) -> Result<Self, Box<dyn std::error::Error>> {
        let path = app.path();
        // CARDFORGE_DATA_ROOT puts every user folder under one directory.
        // Used by automated tests to run against an isolated, throwaway profile.
        let (config_dir, log_dir, documents, plugins_dir) =
            match std::env::var_os("CARDFORGE_DATA_ROOT") {
                Some(root) if !root.is_empty() => {
                    let root = PathBuf::from(root);
                    (
                        root.join("config"),
                        root.join("logs"),
                        root.join("Documents"),
                        root.join("plugins"),
                    )
                }
                _ => (
                    path.app_config_dir()?,
                    path.app_log_dir()?,
                    path.document_dir().or_else(|_| path.home_dir())?,
                    // Not the roaming folder: language models are gigabytes.
                    path.app_local_data_dir()?.join("plugins"),
                ),
            };
        let official_effects = path
            .resource_dir()
            .map(|d| d.join("builtin").join("effects"))
            .unwrap_or_else(|_| PathBuf::from("builtin/effects"));
        // Development builds read the effects straight from the repository.
        let official_effects = if official_effects.exists() {
            official_effects
        } else {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../builtin/effects")
        };

        std::fs::create_dir_all(&log_dir)?;
        let appender = tracing_appender::rolling::daily(&log_dir, "cardforge.log");
        let (writer, guard) = tracing_appender::non_blocking(appender);
        let _ = tracing_subscriber::fmt()
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| "info".into()),
            )
            .with_writer(writer)
            .with_ansi(false)
            .try_init();
        std::panic::set_hook(Box::new(|info| {
            tracing::error!(panic = %info, "unexpected panic");
            eprintln!("{info}");
        }));

        let store = ConfigStore::new(&config_dir, &documents);
        let agreements = AgreementLog::new(&config_dir);
        let stores = cardforge_core::purchases::StoreBook::new(&config_dir);
        let (config, notices) = store.load();
        for n in &notices {
            tracing::info!(message = %n.message, kind = ?n.kind, "configuration notice");
        }
        for dir in [
            &config.projects_directory,
            &config.custom_effects_directory,
            &config.addon_library_directory,
            &config.frames_directory,
        ] {
            if let Err(e) = std::fs::create_dir_all(dir) {
                tracing::warn!(dir = %dir.display(), error = %e, "could not create user folder");
            }
        }
        Ok(Self {
            paths: Paths {
                config_dir,
                log_dir,
                official_effects,
            },
            store,
            agreements,
            stores,
            config: Mutex::new(config),
            project: Mutex::new(None),
            bench: Mutex::new(None),
            table: Mutex::new(None),
            theater: Mutex::new(None),
            plugins: Arc::new(plugin_host(plugins_dir)),
            jobs: Arc::default(),
            startup_notices: notices,
            _log_guard: guard,
        })
    }

    pub fn config(&self) -> MutexGuard<'_, AppConfig> {
        self.config.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn project(&self) -> MutexGuard<'_, Option<Project>> {
        self.project.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn config_path(&self) -> PathBuf {
        self.store.path()
    }

    /// Apply a change to the configuration and persist it.
    pub fn update_config(&self, f: impl FnOnce(&mut AppConfig)) -> CoreResult<AppConfig> {
        let mut cfg = self.config();
        let mut next = cfg.clone();
        f(&mut next);
        self.store.save(&next)?;
        *cfg = next.clone();
        Ok(next)
    }

    pub fn with_project<T>(&self, f: impl FnOnce(&mut Project) -> CoreResult<T>) -> CoreResult<T> {
        let mut guard = self.project();
        let p = guard
            .as_mut()
            .ok_or_else(|| CoreError::Validation("no project is open".into()))?;
        f(p)
    }

    /// An action whose changes the user can undo. `label` names it ("Save
    /// card"); `of` is the table whose changed rows complete the name.
    pub fn change<T>(
        &self,
        label: &str,
        of: &str,
        f: impl FnOnce(&Project) -> CoreResult<T>,
    ) -> CoreResult<T> {
        self.with_project(|p| {
            let p = &*p;
            p.db().record(label, of, || f(p))
        })
    }

    pub fn remember_window<R: Runtime>(&self, window: &Window<R>) {
        let maximized = window.is_maximized().unwrap_or(false);
        let scale = window.scale_factor().unwrap_or(1.0);
        let size = window.inner_size().ok().map(|s| s.to_logical::<f64>(scale));
        let _ = self.update_config(|c| {
            c.ui.window.maximized = maximized;
            if let (false, Some(s)) = (maximized, size) {
                c.ui.window.width = s.width.round().max(900.0) as u32;
                c.ui.window.height = s.height.round().max(600.0) as u32;
            }
        });
    }

    /// Close the open project cleanly (releases its lock).
    pub fn shutdown(&self) {
        if let Some(p) = self.project().take() {
            tracing::info!(id = p.id(), "closing project on shutdown");
        }
        self.jobs.cancel_all();
        self.plugins.stop_all();
        tracing::info!("CardForge shutting down");
    }
}

/// Development builds also run plugins signed with the key named in
/// CARDFORGE_PLUGIN_KEY; the Homebrew people download never does.
fn plugin_host(dir: PathBuf) -> Host {
    #[cfg(debug_assertions)]
    if let Ok(key) = std::env::var("CARDFORGE_PLUGIN_KEY") {
        let mut keys = cardforge_core::plugins::official_keys();
        keys.push(key);
        return Host::trusting(dir, RunsIn::Studio, keys);
    }
    Host::new(dir, RunsIn::Studio)
}
