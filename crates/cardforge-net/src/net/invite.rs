//! Invite codes: the host's key, the lobby's secret, and where the host is
//! on its own network and behind which relay. Whoever has the code can join.

use super::{net_error, relay, NetError};
use data_encoding::BASE32_NOPAD;
use iroh::{EndpointAddr, EndpointId, RelayUrl, TransportAddr};
use sha2::{Digest, Sha256};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

/// Starts every code; the number changes when the format does.
const PREFIX: &str = "HB2";
const SECRET: usize = 16;
const CHECK: usize = 3;
/// More addresses than this only make the code longer.
const MAX_ADDRS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub(super) host: EndpointId,
    pub(super) secret: [u8; SECRET],
    /// The server that introduces players who are not on that network.
    pub(super) relay: Option<RelayUrl>,
    pub(super) addrs: Vec<SocketAddrV4>,
}

/// How a code names its relay: none, by its address, or from here on one of
/// the public ones.
const NO_RELAY: u8 = 0;
const NAMED: u8 = 1;
const FIRST_PUBLIC: u8 = 2;

impl Invite {
    pub(super) fn new(host: EndpointId, secret: [u8; SECRET], at: &EndpointAddr) -> Invite {
        let addrs = at.ip_addrs().filter_map(|a| match a {
            SocketAddr::V4(a) if stays_home(a.ip()) => Some(*a),
            _ => None,
        });
        Invite {
            host,
            secret,
            relay: at.relay_urls().next().cloned(),
            addrs: addrs.take(MAX_ADDRS).collect(),
        }
    }

    pub(super) fn new_secret() -> [u8; SECRET] {
        let mut s = [0u8; SECRET];
        getrandom::fill(&mut s).expect("the system has random numbers");
        s
    }

    /// The secret as the messages carry it.
    pub(super) fn password(&self) -> String {
        hex::encode(self.secret)
    }

    pub(super) fn address(&self) -> EndpointAddr {
        let addrs = self.addrs.iter().map(|a| TransportAddr::Ip((*a).into()));
        let relay = self.relay.iter().cloned().map(TransportAddr::Relay);
        EndpointAddr::from_parts(self.host, addrs.chain(relay))
    }

    /// For tests: the code without the host's own network.
    #[doc(hidden)]
    pub fn from_afar(&self) -> Invite {
        Invite {
            addrs: vec![],
            ..self.clone()
        }
    }

    /// Whether both codes are of the same lobby.
    pub(super) fn same_lobby(&self, other: &Invite) -> bool {
        (self.host, self.secret) == (other.host, other.secret)
    }

    pub fn code(&self) -> String {
        let mut b = self.host.as_bytes().to_vec();
        b.extend(self.secret);
        match self.relay.as_ref().map(|r| r.as_str()) {
            None => b.push(NO_RELAY),
            Some(url) => match relay::PUBLIC.iter().position(|p| *p == url) {
                Some(i) => b.push(FIRST_PUBLIC + i as u8),
                None => {
                    b.extend([NAMED, url.len() as u8]);
                    b.extend(url.as_bytes());
                }
            },
        }
        for a in &self.addrs {
            b.extend(a.ip().octets());
            b.extend(a.port().to_be_bytes());
        }
        let check = Sha256::digest(&b);
        b.extend(&check[..CHECK]);
        format!("{PREFIX}-{}", BASE32_NOPAD.encode(&b))
    }

    /// Read a code as someone pasted it: spaces, line breaks and lower case
    /// do not matter.
    pub fn parse(code: &str) -> Result<Invite, NetError> {
        let bad =
            || net_error("that is not a whole invite code; copy it again from the host's message");
        if code.len() > 1000 {
            return Err(bad());
        }
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let code = code.to_ascii_uppercase();
        let (prefix, body) = code.split_once('-').ok_or_else(bad)?;
        if prefix != PREFIX {
            let other = prefix.starts_with("HB");
            return Err(if other {
                net_error(
                    "this invite code is from another version of Homebrew Player; update both",
                )
            } else {
                bad()
            });
        }
        let b = BASE32_NOPAD.decode(body.as_bytes()).map_err(|_| bad())?;
        let body = b.len().checked_sub(CHECK).ok_or_else(bad)?;
        let (b, check) = b.split_at(body);
        if Sha256::digest(b)[..CHECK] != *check || b.len() < 32 + SECRET + 1 {
            return Err(bad());
        }
        let (host, rest) = b.split_at(32);
        let (secret, rest) = rest.split_at(SECRET);
        let (kind, rest) = rest.split_first().ok_or_else(bad)?;
        let (relay, places) = match *kind {
            NO_RELAY => (None, rest),
            NAMED => {
                let (len, rest) = rest.split_first().ok_or_else(bad)?;
                let (url, places) = rest.split_at_checked(usize::from(*len)).ok_or_else(bad)?;
                let url = std::str::from_utf8(url).map_err(|_| bad())?;
                (Some(relay::parse(url).map_err(|_| bad())?), places)
            }
            n => {
                let url = relay::PUBLIC.get(usize::from(n - FIRST_PUBLIC));
                (Some(relay::parse(url.ok_or_else(bad)?)?), rest)
            }
        };
        if places.len() % 6 != 0 || places.len() / 6 > MAX_ADDRS {
            return Err(bad());
        }
        let host = <&[u8; 32]>::try_from(host).map_err(|_| bad())?;
        Ok(Invite {
            host: EndpointId::from_bytes(host).map_err(|_| bad())?,
            secret: secret.try_into().map_err(|_| bad())?,
            relay,
            addrs: places
                .chunks(6)
                .map(|a| {
                    let ip = Ipv4Addr::new(a[0], a[1], a[2], a[3]);
                    SocketAddrV4::new(ip, u16::from_be_bytes([a[4], a[5]]))
                })
                .collect(),
        })
    }
}

/// An address that means nothing outside the player's own network or VPN. A
/// public address would tell everyone who sees the code where the host is.
pub(super) fn stays_home(ip: &Ipv4Addr) -> bool {
    let vpn = ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]);
    ip.is_private() || ip.is_link_local() || vpn
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    fn invite() -> Invite {
        let host = SecretKey::from_bytes(&[7; 32]).public();
        let at = ["203.0.113.9:4000", "192.168.1.20:5000", "100.70.0.3:5000"];
        let at = at.map(|a| TransportAddr::Ip(a.parse().unwrap()));
        Invite::new(host, [9; 16], &EndpointAddr::from_parts(host, at))
    }

    #[test]
    fn a_code_survives_being_pasted_and_hides_public_addresses() {
        let i = invite();
        assert_eq!(i.addrs.len(), 2);
        let code = i.code();
        assert_eq!(Invite::parse(&code).unwrap(), i);
        let messy = format!("  {}\n{} ", code[..20].to_lowercase(), &code[20..]);
        assert_eq!(Invite::parse(&messy).unwrap(), i);

        for url in [relay::PUBLIC[2], "http://relay.example.com:3340/"] {
            let i = Invite {
                relay: Some(url.parse().unwrap()),
                ..i.clone()
            };
            assert_eq!(Invite::parse(&i.code()).unwrap(), i);
        }
    }

    #[test]
    fn a_broken_code_is_refused() {
        let code = invite().code();
        let swapped = if code.as_bytes()[30] == b'A' {
            "B"
        } else {
            "A"
        };
        let typo = format!("{}{swapped}{}", &code[..30], &code[31..]);
        let long = "A".repeat(5000);
        for bad in [
            "",
            "HB2-",
            "hello",
            &code[..code.len() - 4],
            &typo,
            &long,
            "HB2-é",
        ] {
            assert!(Invite::parse(bad).is_err(), "{bad}");
        }
        let newer = Invite::parse(&code.replace("HB2", "HB3")).unwrap_err();
        assert!(newer.0.contains("another version"));
    }
}
