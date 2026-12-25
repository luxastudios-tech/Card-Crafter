//! Relays: servers that help two computers behind home routers find each
//! other, and pass their messages on when they cannot reach each other
//! directly. A relay sees who talks to whom and how much, but the messages
//! are encrypted for the two players only.

use super::{net_error, NetError};
use iroh::{RelayMap, RelayMode, RelayUrl};
use serde::{Deserialize, Serialize};

/// Longest address of a relay in an invite code.
pub(super) const MAX_URL: usize = 200;

/// The public relays run by the makers of iroh, which invite codes name by
/// their place in this list to stay short.
pub(super) const PUBLIC: [&str; 4] = [
    "https://use1-1.relay.n0.iroh.link./",
    "https://usw1-1.relay.n0.iroh.link./",
    "https://euc1-1.relay.n0.iroh.link./",
    "https://aps1-1.relay.n0.iroh.link./",
];

/// Which relays this player wants to use.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Relay {
    /// The free public ones.
    #[default]
    Public,
    /// The player's own.
    Own { url: String },
    /// None: only the player's own network or VPN, and nothing on the
    /// internet is contacted.
    Off,
}

impl Relay {
    /// Check what a player typed, and tidy it.
    pub fn checked(self) -> Result<Relay, NetError> {
        match self {
            Relay::Own { url } => Ok(Relay::Own {
                url: parse(&url)?.to_string(),
            }),
            other => Ok(other),
        }
    }

    pub(super) fn is_on(&self) -> bool {
        *self != Relay::Off
    }

    /// For a computer that hosts: one of these becomes its meeting point.
    pub(super) fn mode(&self) -> Result<RelayMode, NetError> {
        Ok(match self {
            Relay::Public => {
                let urls = PUBLIC.iter().map(|u| u.parse::<RelayUrl>());
                RelayMode::custom(urls.map(|u| u.expect("a fixed address")))
            }
            Relay::Own { url } => RelayMode::custom([parse(url)?]),
            Relay::Off => RelayMode::Disabled,
        })
    }

    /// For a computer that joins: relays are possible, but none is contacted
    /// until an invite code names one.
    pub(super) fn waiting(&self) -> RelayMode {
        if self.is_on() {
            RelayMode::Custom(RelayMap::empty())
        } else {
            RelayMode::Disabled
        }
    }
}

pub(super) fn parse(url: &str) -> Result<RelayUrl, NetError> {
    let url = url.trim();
    let web = url.starts_with("https://") || url.starts_with("http://");
    let short = url.len() < MAX_URL;
    (web && short)
        .then(|| url.parse().ok())
        .flatten()
        .filter(|u: &RelayUrl| u.host_str().is_some() && u.as_str().len() <= MAX_URL)
        .ok_or_else(|| {
            net_error("that is not a relay's address; it looks like https://relay.example.com")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_relays() {
        let own = |url: &str| Relay::Own { url: url.into() }.checked();
        assert_eq!(
            own(" https://relay.example.com ").unwrap(),
            Relay::Own {
                url: "https://relay.example.com/".into()
            }
        );
        let long = format!("https://{}.com", "a".repeat(300));
        for bad in [
            "",
            "relay.example.com",
            "file:///etc/passwd",
            "https://",
            &long,
        ] {
            assert!(own(bad).is_err(), "{bad}");
        }
        assert_eq!(Relay::Off.checked().unwrap(), Relay::Off);
    }

    #[test]
    fn the_public_relays_are_the_ones_of_the_library() {
        let ours = Relay::Public.mode().unwrap().relay_map().urls::<Vec<_>>();
        let theirs = RelayMode::Default.relay_map().urls::<Vec<_>>();
        assert_eq!(ours.len(), theirs.len());
        assert!(theirs.iter().all(|u| ours.contains(u)));
    }
}
