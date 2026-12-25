//! Who a player is online: a key made on their own computer. There is no
//! account; whoever has the key is the same player as before.

use super::{net_error, NetError};
use iroh::SecretKey;
use std::io::Write;
use std::path::Path;

const FILE: &str = "player.key";

#[derive(Clone)]
pub struct Identity {
    pub(super) key: SecretKey,
}

impl Identity {
    /// The key kept in `dir`, made on first use. A damaged file is kept
    /// under another name and a new key takes its place: nothing but the
    /// link to earlier matches is lost with it.
    pub fn load(dir: &Path) -> Result<Identity, NetError> {
        let fail = |e: std::io::Error| net_error(format!("the player key could not be kept: {e}"));
        std::fs::create_dir_all(dir).map_err(fail)?;
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let mut bytes = [0u8; 32];
                if hex::decode_to_slice(text.trim(), &mut bytes).is_ok() {
                    return Ok(Identity {
                        key: SecretKey::from_bytes(&bytes),
                    });
                }
                tracing::warn!("the player key was damaged; making a new one");
                std::fs::rename(&path, dir.join("player.key.damaged")).map_err(fail)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // Not text any more: damaged as well.
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                std::fs::rename(&path, dir.join("player.key.damaged")).map_err(fail)?;
            }
            Err(e) => return Err(fail(e)),
        }
        let key = SecretKey::generate();
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path).map_err(fail)?;
        file.write_all(hex::encode(key.to_bytes()).as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(fail)?;
        Ok(Identity { key })
    }

    /// The public half, which other players see.
    pub fn id(&self) -> String {
        self.key.public().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_stays_the_same_and_a_damaged_one_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let first = Identity::load(dir.path()).unwrap().id();
        assert_eq!(Identity::load(dir.path()).unwrap().id(), first);
        std::fs::write(dir.path().join(FILE), [0xff, 0xfe, 0]).unwrap();
        let second = Identity::load(dir.path()).unwrap().id();
        assert_ne!(second, first);
        assert_eq!(Identity::load(dir.path()).unwrap().id(), second);
        assert!(dir.path().join("player.key.damaged").exists());
    }
}
