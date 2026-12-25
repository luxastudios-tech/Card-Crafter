//! Matches over real connections between two endpoints on this computer.

mod common;

use cardforge_core::engine::Command;
use cardforge_net::net::*;
use cardforge_net::protocol::*;
use cardforge_net::OnlineGame;
use common::*;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Two computers with a player each.
struct Two {
    dir: tempfile::TempDir,
    ann: Identity,
    ben: Identity,
}

fn quiet() -> OnChange {
    Arc::new(|| {})
}

impl Two {
    fn new() -> Two {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("game.cfgame"), &demo_world().file).unwrap();
        let id = |who: &str| Identity::load(&dir.path().join(who)).unwrap();
        Two {
            ann: id("ann"),
            ben: id("ben"),
            dir,
        }
    }

    fn file(&self) -> PathBuf {
        self.dir.path().join("game.cfgame")
    }

    async fn host(&self, on_lan: bool) -> Hosting {
        let offer = Offer {
            game: demo_world().games[0].clone(),
            file: self.file(),
            publisher: "Test Studio".into(),
            terms: Terms::default(),
            name: "Ann".into(),
            on_lan,
        };
        Hosting::open(&self.ann, offer, quiet()).await.unwrap()
    }

    async fn guest(&self) -> Joining {
        Joining::open(&self.ben, quiet()).await.unwrap()
    }
}

/// The code as the other player gets it.
fn sent(h: &Hosting) -> Invite {
    Invite::parse(&h.invite().code()).unwrap()
}

/// Wait until the table looks like that.
async fn until(t: &Table, what: &str, ok: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let start = Instant::now();
    loop {
        let s = t.snapshot();
        if ok(&s) {
            return s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "waited for {what}, but: {:?} {:?} {:?}",
            s.phase,
            s.closed,
            s.refused
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn both_ready(h: &Hosting, g: &Table) {
    until(&h.table, "two players", |s| {
        s.players == [Some("Ann".into()), Some("Ben".into())]
    })
    .await;
    until(g, "a seat", |s| s.phase == Phase::Lobby).await;
    let [a, b] = demo_world().apart();
    h.table.choose_deck(a).await.unwrap();
    g.choose_deck(b).await.unwrap();
    for t in [&h.table, g] {
        until(t, "the match", |s| s.phase == Phase::Playing).await;
    }
}

/// Play up to `most` commands, or to the end.
async fn play(h: &Hosting, g: &Table, r: &mut R, most: usize) {
    for _ in 0..most {
        let now = until(&h.table, "a view", |s| s.phase != Phase::Lobby).await;
        if now.phase == Phase::Finished {
            return;
        }
        let p = now.to_act;
        let t = [&h.table, g][p];
        let s = until(t, "the same view", |s| s.version >= now.version).await;
        let c = pick(s.view.as_ref().unwrap(), p, r);
        t.command(s.version, c).await.unwrap();
        until(t, "an answer", |n| {
            n.version > s.version || n.refusals > s.refusals
        })
        .await;
        if t.snapshot().version > s.version {
            // The other player's screen follows.
            let v = t.snapshot().version;
            until(&h.table, "the host's view", |s| s.version >= v).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_whole_match_over_a_connection_with_the_game_from_the_host() {
    let two = Two::new();
    let h = two.host(false).await;
    let joining = two.guest().await;
    let invite = sent(&h);

    let info = joining.look(&invite).await.unwrap();
    assert_eq!(
        (info.host.as_str(), &info.game),
        ("Ann", &demo_world().games[0].tag)
    );
    let dest = two.dir.path().join("fetched.cfgame");
    joining.fetch(&invite, &dest, |_, _| {}).await.unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), demo_world().file);

    let game = demo_world().games[1].clone();
    let g = joining.join(&invite, game, "Ben", quiet()).unwrap();
    both_ready(&h, &g).await;
    let mut r = R(3);
    play(&h, &g, &mut r, 150).await;
    // Nobody waits for a long match to end by itself.
    let s = g.snapshot();
    if s.phase == Phase::Playing {
        g.command(s.version, Command::Concede).await.unwrap();
    }
    for t in [&h.table, &g] {
        let s = until(t, "the end", |s| s.phase == Phase::Finished).await;
        assert_eq!((s.fair, s.unfair_because), (Some(true), None));
        assert!(t.record().is_some());
    }
    // Once it is over, the host leaving changes nothing for the guest.
    h.close().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(g.snapshot().phase, Phase::Finished);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_connection_comes_back_to_the_same_match() {
    let two = Two::new();
    let h = two.host(false).await;
    let joining = two.guest().await;
    let game = demo_world().games[1].clone();
    let g = joining.join(&sent(&h), game, "Ben", quiet()).unwrap();
    both_ready(&h, &g).await;
    let mut r = R(5);
    play(&h, &g, &mut r, 20).await;

    h.hang_up().await;
    until(&g, "the loss", |s| s.reconnecting).await;
    until(&h.table, "word of it", |s| s.away == [1]).await;
    until(&g, "the way back", |s| !s.reconnecting).await;
    until(&h.table, "word of it", |s| s.away.is_empty()).await;

    play(&h, &g, &mut r, 20).await;
    let s = h.table.snapshot();
    if s.phase == Phase::Playing {
        h.table.command(s.version, Command::Concede).await.unwrap();
    }
    let s = until(&g, "the end", |s| s.phase == Phase::Finished).await;
    assert_eq!((s.fair, s.unfair_because), (Some(true), None));
}

#[tokio::test(flavor = "multi_thread")]
async fn who_does_not_fit_is_turned_away_with_a_reason() {
    let two = Two::new();
    let h = two.host(false).await;
    let joining = two.guest().await;
    let game = demo_world().games[1].clone();

    // Another lobby's code for the same computer.
    let other = Hosting::open(
        &two.ann,
        Offer {
            game: game.clone(),
            file: two.file(),
            publisher: String::new(),
            terms: Terms::default(),
            name: "Ann".into(),
            on_lan: false,
        },
        quiet(),
    )
    .await
    .unwrap();
    let old = sent(&other);
    other.close().await;
    let e = joining.look(&old).await.unwrap_err();
    assert!(
        e.0.contains("can't be reached") || e.0.contains("not valid"),
        "{e}"
    );

    // Another version of the game.
    let mut tag = game.tag.clone();
    tag.version = "1.3.0".into();
    let newer = with_tag(tag);
    let g = joining.join(&sent(&h), newer, "Ben", quiet()).unwrap();
    let s = until(&g, "a refusal", |s| s.phase == Phase::Closed).await;
    let closed = s.closed.unwrap();
    assert_eq!(closed.reason, Some(CloseReason::Version));
    assert!(closed.message.contains("1.0.0") && closed.message.contains("1.3.0"));

    // The lobby is as open as before, and closing it tells who waits.
    let g = joining.join(&sent(&h), game, "Ben", quiet()).unwrap();
    until(&g, "a seat", |s| s.phase == Phase::Lobby).await;
    h.close().await;
    let s = until(&g, "the end of the lobby", |s| s.phase == Phase::Closed).await;
    assert!(s.closed.unwrap().message.contains("the host closed"));
}

/// The same game as another version would call itself.
fn with_tag(tag: GameTag) -> Arc<OnlineGame> {
    let mut w = world(|_| {});
    let g = Arc::get_mut(&mut w.games[1]).unwrap();
    g.tag = tag;
    w.games[1].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lobby_shows_on_the_network_only_when_the_host_wants() {
    let two = Two::new();
    let hidden = two.host(false).await;
    let joining = two.guest().await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(joining.lobbies().is_empty());
    hidden.close().await;

    let h = two.host(true).await;
    let start = Instant::now();
    let lobby = loop {
        if let Some(l) = joining.lobbies().pop() {
            break l;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "no lobby found");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(lobby.info.host, "Ann");
    let invite = Invite::parse(&lobby.code).unwrap();
    let game = demo_world().games[1].clone();
    let g = joining.join(&invite, game, "Ben", quiet()).unwrap();
    both_ready(&h, &g).await;
}
