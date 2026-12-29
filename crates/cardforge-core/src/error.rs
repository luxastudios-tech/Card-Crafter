//! Error type shared by every core module.
//!
//! Errors carry a stable machine-readable `code` (for the UI and tests) and a
//! human-readable message. They serialize to `{ "code": ..., "message": ... }`.

use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid JSON in {path}: {message}")]
    Json { path: PathBuf, message: String },
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("already exists: {0}")]
    AlreadyExists(String),
    #[error("project is locked by another Homebrew window: {0}")]
    Locked(PathBuf),
    #[error("project was saved by a newer Homebrew (needs {required}); this version is {current}")]
    TooNew { required: String, current: String },
    #[error("unsupported file type: {0}")]
    UnsupportedType(String),
    /// Starting this match would end another one that is not over.
    #[error("you have a match that is not over yet")]
    MatchWaiting,
    #[error("script error: {0}")]
    Script(String),
    #[error("operation cancelled: {0}")]
    Cancelled(String),
    #[error("{0}")]
    Other(String),
}

impl CoreError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        CoreError::Io {
            path: path.into(),
            source,
        }
    }

    /// Stable identifier used by the UI and by tests.
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::Io { .. } => "io",
            CoreError::Json { .. } => "invalid_json",
            CoreError::Database(_) => "database",
            CoreError::Validation(_) => "validation",
            CoreError::NotFound(_) => "not_found",
            CoreError::AlreadyExists(_) => "already_exists",
            CoreError::Locked(_) => "locked",
            CoreError::TooNew { .. } => "too_new",
            CoreError::UnsupportedType(_) => "unsupported_type",
            CoreError::MatchWaiting => "match_waiting",
            CoreError::Script(_) => "script",
            CoreError::Cancelled(_) => "cancelled",
            CoreError::Other(_) => "other",
        }
    }
}

impl Serialize for CoreError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("CoreError", 2)?;
        st.serialize_field("code", self.code())?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

pub type CoreResult<T> = Result<T, CoreError>;

/// Extension trait to attach a path to `std::io::Result`.
pub trait IoContext<T> {
    fn at(self, path: impl Into<PathBuf>) -> CoreResult<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> CoreResult<T> {
        self.map_err(|e| CoreError::io(path, e))
    }
}
