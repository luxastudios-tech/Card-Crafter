//! Asking web addresses, with limits on time and size.

use serde_json::Value;
use std::time::Duration;

/// Longer than any answer of a service or of Cloudflare.
const MAX_ANSWER: u64 = 4 * 1024 * 1024;

pub enum Trouble {
    /// No answer: offline, or the address is wrong.
    Away(String),
    /// Something answered, but not in JSON.
    Strange(u16),
}

pub struct Ask<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub bearer: Option<&'a str>,
    /// The kind of content, and the content.
    pub body: Option<(&'a str, &'a [u8])>,
}

/// Only https, or a test server on this computer in development builds.
fn allowed(url: &str) -> bool {
    url.starts_with("https://")
        || (cfg!(debug_assertions)
            && ["http://127.0.0.1:", "http://localhost:"]
                .iter()
                .any(|h| url.starts_with(h)))
}

/// The answer's code and its JSON, whatever the code is.
pub fn ask(a: &Ask) -> Result<(u16, Value), Trouble> {
    if !allowed(a.url) {
        return Err(Trouble::Away("the address is not https".into()));
    }
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent("Homebrew")
        // A key must not travel on to wherever an address points.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(40)))
        .build()
        .into();
    let mut r = ureq::http::Request::builder().method(a.method).uri(a.url);
    if let Some(b) = a.bearer {
        r = r.header("Authorization", format!("Bearer {b}"));
    }
    if let Some((kind, _)) = a.body {
        r = r.header("Content-Type", kind);
    }
    let away = |e: ureq::Error| Trouble::Away(e.to_string());
    let bad = |e: ureq::http::Error| Trouble::Away(e.to_string());
    let answer = match a.body {
        Some((_, b)) => agent.run(r.body(b).map_err(bad)?),
        None => agent.run(r.body(()).map_err(bad)?),
    };
    let mut answer = answer.map_err(away)?;
    let code = answer.status().as_u16();
    let bytes = (answer.body_mut().with_config())
        .limit(MAX_ANSWER)
        .read_to_vec()
        .map_err(away)?;
    let v = serde_json::from_slice(&bytes).map_err(|_| Trouble::Strange(code))?;
    Ok((code, v))
}
