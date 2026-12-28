//! Downloads against a small web server on this computer.

use cardforge_core::addons::package::hash_bytes;
use cardforge_core::updates::{Part, Release, LIVE_FILE};
use cardforge_web::{live_file, release, WebError};
use std::collections::HashMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Serves `files` and gives back every request it was sent.
async fn serve(
    files: HashMap<String, (u16, Vec<u8>)>,
) -> (String, tokio::sync::mpsc::UnboundedReceiver<String>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/", l.local_addr().unwrap());
    let (tell, asked) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let mut b = vec![0; 4096];
            let n = s.read(&mut b).await.unwrap_or(0);
            let ask = String::from_utf8_lossy(&b[..n]).to_string();
            let path = ask.split(' ').nth(1).unwrap_or("/")[1..].to_string();
            let _ = tell.send(ask);
            let none = (404, b"<html>nothing here</html>".to_vec());
            let (status, body) = files.get(&path).cloned().unwrap_or(none);
            let to = if status == 302 {
                format!("location: {}\r\n", String::from_utf8_lossy(&body))
            } else {
                String::new()
            };
            let head = format!(
                "HTTP/1.1 {status} X\r\n{to}content-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes()).await;
            let _ = s.write_all(&body).await;
        }
    });
    (address, asked)
}

fn files(list: &[(&str, u16, &[u8])]) -> HashMap<String, (u16, Vec<u8>)> {
    (list.iter())
        .map(|(n, s, b)| (n.to_string(), (*s, b.to_vec())))
        .collect()
}

fn made_of(parts: &[(&str, &[u8])]) -> Release {
    let parts: Vec<Part> = (parts.iter())
        .map(|(f, b)| Part {
            file: f.to_string(),
            size: b.len() as u64,
            hash: hash_bytes(b),
        })
        .collect();
    Release {
        version: "1.0.0".into(),
        package_hash: String::new(),
        size: parts.iter().map(|p| p.size).sum(),
        published_at: String::new(),
        min_app_version: "0.1.0".into(),
        notes: String::new(),
        parts,
    }
}

#[tokio::test]
async fn the_live_file_is_fetched_and_the_request_tells_nothing() {
    let (address, mut asked) = serve(files(&[(LIVE_FILE, 200, b"{}")])).await;
    assert_eq!(live_file(&address).await.unwrap(), b"{}");
    let ask = asked.recv().await.unwrap().to_lowercase();
    assert!(ask.starts_with("get /homebrew-live.json http"));
    let mut names: Vec<&str> = (ask.lines().skip(1))
        .filter_map(|l| Some(l.split_once(':')?.0))
        .collect();
    names.sort();
    assert_eq!(names, ["accept", "cache-control", "host", "user-agent"]);
}

#[tokio::test]
async fn a_missing_file_and_a_silent_address_are_told_apart() {
    let (address, _asked) = serve(files(&[])).await;
    assert!(matches!(
        live_file(&address).await,
        Err(WebError::Missing(_))
    ));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let nobody = format!("http://{}/", l.local_addr().unwrap());
    drop(l);
    assert!(matches!(
        live_file(&nobody).await,
        Err(WebError::Unreachable)
    ));
    let (broken, _asked) = serve(files(&[(LIVE_FILE, 503, b"busy")])).await;
    assert!(matches!(
        live_file(&broken).await,
        Err(WebError::Unreachable)
    ));
}

#[tokio::test]
async fn a_server_that_never_answers_is_given_up_on() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/", l.local_addr().unwrap());
    let begun = std::time::Instant::now();
    assert!(matches!(
        live_file(&address).await,
        Err(WebError::Unreachable)
    ));
    assert!(begun.elapsed().as_secs() < 10);
}

#[tokio::test]
async fn a_moved_file_is_followed() {
    let list = [(LIVE_FILE, 302, &b"/other"[..]), ("other", 200, b"here")];
    let (address, _asked) = serve(files(&list)).await;
    assert_eq!(live_file(&address).await.unwrap(), b"here");
}

#[tokio::test]
async fn parts_are_put_together_and_changed_ones_refused() {
    let list = [
        ("a-1.bin", 200, &b"first "[..]),
        ("a-2.bin", 200, b"second"),
    ];
    let (address, _asked) = serve(files(&list)).await;
    let good = made_of(&[("a-1.bin", b"first "), ("a-2.bin", b"second")]);
    let mut so_far = vec![];
    let all = release(&address, &good, |n| so_far.push(n)).await.unwrap();
    assert_eq!(all, b"first second");
    assert_eq!(so_far.last(), Some(&12));

    let changed = made_of(&[("a-1.bin", b"first "), ("a-2.bin", b"sEcond")]);
    let r = release(&address, &changed, |_| {}).await;
    assert!(matches!(r, Err(WebError::Wrong(_))));
    // More than was announced is not even kept.
    let short = made_of(&[("a-1.bin", b"fir")]);
    assert!(release(&address, &short, |_| {}).await.is_err());
    let gone = made_of(&[("a-3.bin", b"x")]);
    let r = release(&address, &gone, |_| {}).await;
    assert!(matches!(r, Err(WebError::Missing(_))));
}
