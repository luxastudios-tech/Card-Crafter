//! Player state: its own data folder, the library, and the open game.

use cardforge_core::agreements::AgreementLog;
use cardforge_core::engine::bench::Bench;
use cardforge_core::engine::theater::Theater;
use cardforge_core::player::Library;
use cardforge_core::plugins::host::Host;
use cardforge_core::plugins::manifest::RunsIn;
use cardforge_core::project::Project;
use cardforge_core::terms::Terms;
use cardforge_core::{CoreError, CoreResult};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Manager, Runtime};

pub struct OpenGame {
    pub id: String,
    pub project: Project,
}

pub struct PlayerState {
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    pub official_effects: PathBuf,
    /// The folder the program runs from; a standalone export keeps its game there.
    pub exe_dir: Option<PathBuf>,
    pub library: Library,
    /// The terms agreed to: ours, and those of the games.
    pub agreements: AgreementLog,
    game: Mutex<Option<OpenGame>>,
    pub table: Mutex<Option<Bench>>,
    /// The replay being watched, apart from the match on the table.
    pub theater: Mutex<Option<Theater>>,
    /// The plugins games brought.
    pub plugins: Arc<Host>,
    _log_guard: tracing_appender::non_blocking::WorkerGuard,
}

impl PlayerState {
    pub fn initialize<R: Runtime>(app: &AppHandle<R>) -> Result<Self, Box<dyn std::error::Error>> {
        let path = app.path();
        // CARDFORGE_PLAYER_DATA_ROOT: an isolated profile for automated tests.
        let (data_dir, log_dir) = match std::env::var_os("CARDFORGE_PLAYER_DATA_ROOT") {
            Some(root) if !root.is_empty() => {
                let root = PathBuf::from(root);
                (root.join("data"), root.join("logs"))
            }
            _ => (path.app_data_dir()?, path.app_log_dir()?),
        };
        let official_effects = path
            .resource_dir()
            .map(|d| d.join("builtin").join("effects"))
            .unwrap_or_else(|_| PathBuf::from("builtin/effects"));
        let official_effects = if official_effects.exists() {
            official_effects
        } else {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../builtin/effects")
        };
        std::fs::create_dir_all(&data_dir)?;
        std::fs::create_dir_all(&log_dir)?;
        let appender = tracing_appender::rolling::daily(&log_dir, "cardforge-player.log");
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
        let exe_dir = std::env::var_os("CARDFORGE_PLAYER_BUNDLE_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            });
        Ok(Self {
            library: Library::new(&data_dir),
            agreements: AgreementLog::new(&data_dir),
            plugins: Arc::new(plugin_host(data_dir.join("plugins"))),
            data_dir,
            log_dir,
            official_effects,
            exe_dir,
            game: Mutex::new(None),
            table: Mutex::new(None),
            theater: Mutex::new(None),
            _log_guard: guard,
        })
    }

    /// Refuses until the player agreed to our terms. Homebrew's own preview
    /// of a game asks for nothing.
    pub fn require_terms(&self) -> CoreResult<()> {
        if crate::preview::info().is_some() {
            return Ok(());
        }
        self.agreements.require(&Terms::player())
    }

    /// The same for the terms of a game's creator.
    pub fn require_game_terms(&self, id: &str) -> CoreResult<()> {
        if crate::preview::info().is_some() {
            return Ok(());
        }
        match self.library.terms(id)? {
            Some(t) => self.agreements.require(&t),
            None => Ok(()),
        }
    }

    pub fn game(&self) -> MutexGuard<'_, Option<OpenGame>> {
        self.game.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn table(&self) -> MutexGuard<'_, Option<Bench>> {
        self.table.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn theater(&self) -> MutexGuard<'_, Option<Theater>> {
        self.theater.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Run `f` on the open game.
    pub fn with_game<T>(
        &self,
        f: impl FnOnce(&str, &mut Project) -> CoreResult<T>,
    ) -> CoreResult<T> {
        let mut guard = self.game();
        let g = guard
            .as_mut()
            .ok_or_else(|| CoreError::Validation("no game is open".into()))?;
        f(&g.id, &mut g.project)
    }
}

/// Development builds also run plugins signed with the key named in
/// CARDFORGE_PLUGIN_KEY; the Player people download never does.
fn plugin_host(dir: PathBuf) -> Host {
    #[cfg(debug_assertions)]
    if let Ok(key) = std::env::var("CARDFORGE_PLUGIN_KEY") {
        let mut keys = cardforge_core::plugins::official_keys();
        keys.push(key);
        return Host::trusting(dir, RunsIn::Player, keys);
    }
    Host::new(dir, RunsIn::Player)
}
