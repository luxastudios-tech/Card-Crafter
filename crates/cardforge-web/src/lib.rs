//! The only code that fetches files from a web address: a game's live
//! updates, from the address its creator chose
//! ([`cardforge_core::updates`]). The request names the file and nothing
//! else: no game version, no player. What arrives is checked by the core.

use cardforge_core::updates::{self, Part, Release, LIVE_FILE, MAX_LIVE_FILE};
use cardforge_core::CoreError;
use std::fmt;
use std::sync::OnceLock;
use std::time::Duration;

/// Long enough for a slow connection, short enough to wait for.
const ANSWER: Duration = Duration::from_secs(6);
/// A download that brings nothing for so long has stopped.
const SILENCE: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum WebError {
    /// No answer: no internet, a wrong address, or the site is down.
    Unreachable,
    /// The site answers, but not with this file.
    Missing(String),
    /// What arrived is not what its publisher made.
    Wrong(CoreError),
}

impl fmt::Display for WebError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WebError::Unreachable => f.write_str("the web address does not answer"),
            WebError::Missing(file) => write!(f, "\"{file}\" is not at the web address"),
            WebError::Wrong(CoreError::Validation(m)) => f.write_str(m),
            WebError::Wrong(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for WebError {}

impl From<WebError> for CoreError {
    fn from(e: WebError) -> Self {
        match e {
            WebError::Wrong(e) => e,
            other => CoreError::Validation(other.to_string()),
        }
    }
}

/// The same encryption code online matches use; the other one rustls offers
/// needs more tools to build on Windows.
#[allow(deprecated)]
fn encryption() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        // Fails only when the program already chose one.
        let _ = encryption().install_default();
        reqwest::Client::builder()
            .user_agent("Homebrew")
            .referer(false)
            .connect_timeout(ANSWER)
            .read_timeout(SILENCE)
            .redirect(reqwest::redirect::Policy::custom(|a| {
                // Never from a protected address to an open one.
                let open = a.url().scheme() != "https";
                let was_open = a.previous().iter().all(|u| u.scheme() != "https");
                if a.previous().len() > 5 || (open && !was_open) {
                    a.stop()
                } else {
                    a.follow()
                }
            }))
            .build()
            .expect("the settings are fixed")
    })
}

/// One file, of at most `max` bytes. `got` hears how much each piece brings.
async fn get(
    address: &str,
    file: &str,
    max: u64,
    got: &mut impl FnMut(u64),
) -> Result<Vec<u8>, WebError> {
    let missing = || WebError::Missing(file.to_string());
    let unreachable = |_| WebError::Unreachable;
    let mut answer = client()
        .get(format!("{address}{file}"))
        // A copy kept along the way could be an old one.
        .header("cache-control", "no-cache")
        .send()
        .await
        .map_err(unreachable)?;
    if answer.status().is_server_error() || answer.status().as_u16() == 429 {
        return Err(WebError::Unreachable);
    }
    if !answer.status().is_success() {
        return Err(missing());
    }
    let mut all = vec![];
    while let Some(piece) = answer.chunk().await.map_err(unreachable)? {
        if (all.len() + piece.len()) as u64 > max {
            return Err(missing());
        }
        got(piece.len() as u64);
        all.extend_from_slice(&piece);
    }
    Ok(all)
}

/// The signed file that says what is new, unchecked. Gives up after a few
/// seconds, so a game never waits long for it.
pub async fn live_file(address: &str) -> Result<Vec<u8>, WebError> {
    tokio::time::timeout(ANSWER, get(address, LIVE_FILE, MAX_LIVE_FILE, &mut |_| {}))
        .await
        .unwrap_or(Err(WebError::Unreachable))
}

/// Download a version and put it together. Each part is checked as it
/// arrives. `got` hears how many bytes there are so far.
pub async fn release(
    address: &str,
    release: &Release,
    mut got: impl FnMut(u64),
) -> Result<Vec<u8>, WebError> {
    let mut all = vec![];
    let mut sum = 0;
    for part in &release.parts {
        all.extend(
            fetch_part(address, part, &mut |n| {
                sum += n;
                got(sum);
            })
            .await?,
        );
    }
    Ok(all)
}

async fn fetch_part(
    address: &str,
    part: &Part,
    got: &mut impl FnMut(u64),
) -> Result<Vec<u8>, WebError> {
    let bytes = get(address, &part.file, part.size, got).await?;
    updates::check_part(part, &bytes).map_err(WebError::Wrong)?;
    Ok(bytes)
}
