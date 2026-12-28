//! Official plugins: programs that add features to Homebrew without being
//! part of it. A plugin is one `.cfplugin` file signed with an official key.
//!
//! Unlike addons, which only carry data and sandboxed Lua, a plugin carries a
//! program. It runs beside the app as its own process and is trusted only
//! because of its signature, so nothing from an unsigned package is ever run
//! or kept. See `docs/plugins.md`.

pub mod card_text;
pub mod host;
pub mod manifest;
pub mod package;
pub mod process;
pub mod store;

/// Version of what the app offers plugins: the messages between them and the
/// manifest's meaning. Plugins ask for a range of it (`hostApi`).
pub const HOST_API: &str = "1.0.0";
pub const EXTENSION: &str = "cfplugin";

/// The keys whose plugins Homebrew runs (`official-keys.json`, base64
/// Ed25519 public keys). Published with the source; the secret halves are not.
pub fn official_keys() -> Vec<String> {
    serde_json::from_str(include_str!("official-keys.json")).unwrap_or_default()
}

/// The program folder of the system this Homebrew runs on.
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

fn refuse(msg: impl Into<String>) -> crate::error::CoreError {
    crate::error::CoreError::Validation(msg.into())
}
