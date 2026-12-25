//! Messages over a connection: each is its length (4 bytes) and then itself.

use super::{net_error, NetError};
use iroh::endpoint::{presets, Builder, Connection, Endpoint, RecvStream, SendStream};
use iroh::RelayMode;
use std::time::Duration;

/// The match itself.
pub const MATCH: &[u8] = b"homebrew/match";
/// Questions before joining: what is played, and the game's file.
pub const LOBBY: &[u8] = b"homebrew/lobby";

/// How long to try to reach a computer.
pub const REACH: Duration = Duration::from_secs(12);
/// How long an answer may take that needs no player.
pub const ANSWER: Duration = Duration::from_secs(15);

/// An endpoint that talks to no server but the relays it is given: there is
/// no lookup on the internet.
pub fn builder(key: &iroh::SecretKey, relays: RelayMode) -> Builder {
    Endpoint::builder(presets::Minimal)
        .secret_key(key.clone())
        .relay_mode(relays)
}

pub async fn write(to: &mut SendStream, message: &[u8]) -> Result<(), NetError> {
    let lost = |_| net_error("the connection was lost");
    let len = u32::try_from(message.len()).map_err(|_| net_error("the message is too large"))?;
    to.write_all(&len.to_be_bytes()).await.map_err(lost)?;
    to.write_all(message).await.map_err(lost)
}

/// The next message. One over `limit` is an error before it is read.
pub async fn read(from: &mut RecvStream, limit: usize) -> Result<Vec<u8>, NetError> {
    let lost = |_| net_error("the connection was lost");
    let mut len = [0u8; 4];
    from.read_exact(&mut len).await.map_err(lost)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > limit {
        return Err(net_error("the other computer sent too much"));
    }
    // Room is made as the bytes arrive, not because a length was claimed.
    let mut out = Vec::with_capacity(len.min(64 * 1024));
    while out.len() < len {
        let want = (len - out.len()).min(64 * 1024);
        let chunk = from
            .read_chunk(want)
            .await
            .map_err(|_| net_error("the connection was lost"))?;
        out.extend_from_slice(&chunk.ok_or_else(|| net_error("the connection was lost"))?);
    }
    Ok(out)
}

/// Let what was sent arrive, then close.
pub async fn finish(conn: &Connection, mut to: SendStream) {
    if to.finish().is_ok() {
        let _ = tokio::time::timeout(Duration::from_secs(5), to.stopped()).await;
    }
    conn.close(0u32.into(), b"done");
}
