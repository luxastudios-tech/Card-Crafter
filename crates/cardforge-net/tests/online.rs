//! Whole online matches through the real messages, honest and not: players
//! whose apps lie, a host that lies, and a search of every message for
//! things its receiver must not know.

mod common;

use cardforge_core::engine::{Command, Status};
use cardforge_core::setup::model::{Visibility, ZoneRole};
use cardforge_net::client::ClientNote;
use cardforge_net::host::{ConnId, HostNote};
use cardforge_net::protocol::*;
use cardforge_net::{fair, *};
use common::*;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

// --------------------------------------------------------------- the table

const INVITE: &str = "invite-secret";

struct Table {
    host: HostSession,
    clients: [ClientSession; 2],
    /// What each player's app told its screen.
    updates: [Vec<Update>; 2],
    /// Every byte sent to each player before the match was over.
    heard: [Vec<String>; 2],
    /// Changes a message on its way from the host.
    meddle: Box<dyn FnMut(usize, HostMessage) -> HostMessage>,
    dishonest: Option<String>,
}

fn key(p: usize) -> String {
    format!("key-of-{p}")
}

impl Table {
    fn new(w: &World) -> Table {
        Table::with(w, |_, m| m)
    }

    fn with(w: &World, meddle: impl FnMut(usize, HostMessage) -> HostMessage + 'static) -> Table {
        Table::on(w, Terms::default(), meddle)
    }

    fn on(
        w: &World,
        terms: Terms,
        meddle: impl FnMut(usize, HostMessage) -> HostMessage + 'static,
    ) -> Table {
        let mut host = HostSession::new(w.games[0].clone(), terms, INVITE.into()).unwrap();
        host.use_secret("a".repeat(64));
        let mut t = Table {
            host,
            clients: [0, 1].map(|p| {
                ClientSession::new(
                    w.games[p].clone(),
                    ["Ann", "Ben"][p],
                    w.faces()[p].clone(),
                    INVITE,
                )
            }),
            updates: [vec![], vec![]],
            heard: [vec![], vec![]],
            meddle: Box::new(meddle),
            dishonest: None,
        };
        t.pump();
        t
    }

    fn begin(w: &World) -> Table {
        let mut t = Table::new(w);
        t.choose(w.apart());
        t
    }

    fn choose(&mut self, decks: [DeckSubmission; 2]) {
        for (c, (d, s)) in self
            .clients
            .iter_mut()
            .zip(decks.into_iter().zip(["b", "c"]))
        {
            c.choose_deck_with(d, s.repeat(64)).unwrap();
        }
        self.pump();
    }

    /// Carry messages back and forth, as bytes, until nobody has any.
    fn pump(&mut self) {
        loop {
            let mut idle = true;
            for p in 0..2 {
                for m in self.clients[p].outgoing() {
                    idle = false;
                    let out = self.host.receive(p as ConnId, &key(p), &encode(&m));
                    self.deliver(out);
                }
            }
            if idle {
                return;
            }
        }
    }

    fn deliver(&mut self, out: Vec<Outgoing>) {
        for o in out {
            let p = o.to as usize;
            if p > 1 {
                continue;
            }
            let m = (self.meddle)(p, o.message);
            let bytes = encode(&m);
            if !matches!(m, HostMessage::Finished { .. }) {
                self.heard[p].push(String::from_utf8(bytes.clone()).unwrap());
            }
            match self.clients[p].receive(&bytes) {
                Ok(u) => self.updates[p].extend(u),
                Err(e) => self.dishonest = Some(e.to_string()),
            }
        }
    }

    /// Let a minute-long match go by a second at a time.
    fn wait(&mut self, from: u64, seconds: u64) {
        for s in from + 1..=from + seconds {
            let now = Duration::from_secs(s);
            self.clients.iter_mut().for_each(|c| c.set_now(now));
            let out = self.host.tick(now);
            self.deliver(out);
        }
    }

    /// Something a changed app sends past its own `ClientSession`.
    fn raw(&mut self, p: usize, bytes: &[u8]) -> Vec<HostMessage> {
        let out = self.host.receive(p as ConnId, &key(p), bytes);
        let to_p = out.iter().filter(|o| o.to == p as ConnId);
        let answers = to_p.map(|o| o.message.clone()).collect();
        self.deliver(out);
        answers
    }

    fn view(&self, p: usize) -> &Value {
        self.updates[p]
            .iter()
            .rev()
            .find_map(|u| match u {
                Update::View { view, .. } => Some(view),
                _ => None,
            })
            .expect("a view was shown")
    }

    fn version(&self) -> usize {
        self.host.game().unwrap().record().commands.len()
    }

    fn act(&mut self, p: usize, c: Command) {
        self.clients[p].command(c);
        self.pump();
    }

    /// Play on like a hasty beginner until the match is over or `most`
    /// commands were tried. `watch` looks after every command.
    fn play(&mut self, r: &mut R, most: usize, mut watch: impl FnMut(&Table)) {
        for _ in 0..most {
            if self.host.is_over() {
                break;
            }
            let p = self.host.game().unwrap().to_act();
            let c = pick(self.view(p), p, r);
            self.act(p, c);
            watch(self);
        }
    }

    /// Who sits where and how they look, as player `p`'s app was told last.
    fn faces(&self, p: usize) -> &[Face] {
        let told = self.updates[p].iter().rev().find_map(|u| match u {
            Update::Lobby { faces, .. } => Some(faces),
            _ => None,
        });
        told.expect("the lobby was shown")
    }

    fn verdict(&self, p: usize) -> &Verdict {
        match self.updates[p].last() {
            Some(Update::Finished(v, _)) => v,
            other => panic!("the match is not over for player {p}: {other:?}"),
        }
    }
}

// ------------------------------------------------------------------ honest

/// Which of the other player's deck cards were ever where `p` could see
/// them, from the real state of the match.
fn note_seen(t: &Table, p: usize, from: usize, seen: &mut HashSet<String>) {
    let g = t.host.game().unwrap();
    let s = g.state();
    for i in s.instances.values() {
        let zone = g.def().zone(&s.zones[i.zone].zone_id).unwrap();
        let open = match zone.visibility {
            Visibility::Public => true,
            Visibility::Owner => i.controller == p,
            Visibility::Hidden => false,
        };
        if open && (!i.face_down || i.controller == p) {
            seen.insert(i.card_id.clone());
        }
    }
    // Shown by an effect, or seen on its way through.
    for e in &s.log[from..] {
        let v = serde_json::to_value(&e.event).unwrap();
        for id in v["cardIds"].as_array().into_iter().flatten() {
            seen.insert(id.as_str().unwrap().into());
        }
        for end in ["from", "to"] {
            let zone = v[end]["zone"].as_str().and_then(|z| g.def().zone(z));
            if zone.is_some_and(|z| z.visibility == Visibility::Public) && v["faceDown"] != true {
                seen.extend(v["cardId"].as_str().map(str::to_string));
            }
        }
    }
}

/// Play a match and search everything each player was sent.
fn play_and_search(w: &World, seed: u64, most: usize) -> Table {
    let mut t = Table::begin(w);
    let decks = w.apart();
    let mut seen = [HashSet::new(), HashSet::new()];
    let mut searched = [0, 0];
    let mut lines = 0;
    // Cards only the other player's deck has.
    let theirs = [0, 1].map(|p| {
        let own = kinds(&decks[p]);
        let mut theirs = kinds(&decks[1 - p]);
        theirs.retain(|c| !own.contains(c));
        theirs
    });
    let mut look = |t: &Table| {
        for p in 0..2 {
            note_seen(t, p, lines, &mut seen[p]);
            let secret: Vec<&String> = theirs[p].difference(&seen[p]).collect();
            for text in &t.heard[p][searched[p]..] {
                for id in &secret {
                    let name = &w.names[*id];
                    assert!(
                        !text.contains(id.as_str()) && !text.contains(&format!("\"{name}\"")),
                        "player {p} was told of {name}: {text}"
                    );
                }
                let seed = t.host.game().unwrap().record().setup.seed;
                assert!(!text.contains(&seed.to_string()), "the seed was sent");
                assert!(!text.contains("secret\":\""), "a secret was sent");
            }
            searched[p] = t.heard[p].len();
        }
        lines = t.host.game().unwrap().state().log.len();
    };
    look(&t);
    t.play(&mut R(seed), most, look);
    if !t.host.is_over() {
        t.act(0, Command::Concede);
    }
    for p in 0..2 {
        assert!(
            matches!(t.verdict(p), Verdict::Fair(_)),
            "{:?}",
            t.verdict(p)
        );
    }
    assert_eq!(t.dishonest, None);
    t
}

#[test]
fn a_whole_match_plays_and_checks_out_and_nothing_leaks() {
    let w = demo_world();
    assert_eq!(w.games[0].tag, w.games[1].tag);
    let t = play_and_search(w, 7, 2_000);
    let g = t.host.game().unwrap();
    assert!(g.state().turn > 4, "only {} turns", g.state().turn);
    assert!(
        !g.record()
            .commands
            .iter()
            .any(|c| c.command == Command::Concede),
        "the match did not end by itself"
    );
    // Both keep the same record, and it names the package.
    let (Verdict::Fair(a), Verdict::Fair(b)) = (t.verdict(0), t.verdict(1)) else {
        unreachable!()
    };
    assert_eq!(a, b);
    assert_eq!(a.package_hash.as_ref(), Some(&w.games[0].tag.package_hash));
    let largest = t.heard.iter().flatten().map(String::len).max().unwrap();
    let total: usize = t.heard[1].iter().map(String::len).sum();
    println!(
        "{} commands, {} turns; largest message {} KB, all of player 2's {} KB",
        g.record().commands.len(),
        g.state().turn,
        largest / 1024,
        total / 1024
    );
}

#[test]
fn players_see_each_others_picture_outline_and_sleeves() {
    let w = demo_world();
    let mut t = Table::new(w);
    for p in [0, 1] {
        assert_eq!(t.faces(p), w.faces());
    }
    let mut decks = w.apart();
    decks[0].style.sleeve = "red".into();
    decks[1].style.sleeve = "blue".into();
    t.choose(decks);
    for p in [0, 1] {
        let sleeve = |of: usize| t.view(p)["players"][of]["style"]["sleeve"].clone();
        assert_eq!([sleeve(0), sleeve(1)], [json!("red"), json!("blue")]);
    }
}

#[test]
fn a_look_the_game_does_not_have_is_left_out() {
    let w = demo_world();
    let strange = || Face {
        avatar_asset_id: Some("../../secret".into()),
        avatar_card_id: Some("no such card".into()),
        // A look, but no outline.
        outline_id: Some("red".into()),
    };
    // From a player with a changed app...
    let mut host = HostSession::new(w.games[0].clone(), Terms::default(), INVITE.into()).unwrap();
    let mut sam = ClientSession::new(w.games[1].clone(), "Sam", strange(), INVITE);
    let out = host.receive(7, "sam", &encode(&sam.outgoing()[0]));
    let told = out.iter().find_map(|o| match &o.message {
        HostMessage::Lobby { faces, .. } => Some(faces.clone()),
        _ => None,
    });
    assert_eq!(told.unwrap(), vec![Face::default(); 2]);
    // ...and from a host with one.
    let t = Table::with(w, move |_, m| match m {
        HostMessage::Lobby { seats, .. } => HostMessage::Lobby {
            seats,
            faces: vec![strange(); 2],
        },
        m => m,
    });
    assert_eq!(t.faces(1), vec![Face::default(); 2]);
}

#[test]
fn an_app_from_before_there_were_pictures_still_joins() {
    let w = demo_world();
    let hello = json!({
        "type": "hello", "protocol": PROTOCOL_VERSION, "invite": INVITE,
        "game": w.games[1].tag, "name": "Old",
    });
    let mut host = HostSession::new(w.games[0].clone(), Terms::default(), INVITE.into()).unwrap();
    let out = host.receive(7, "old", hello.to_string().as_bytes());
    assert!(matches!(out[0].message, HostMessage::Welcome { .. }));
    // And a host from then is understood.
    let mut c = ClientSession::new(w.games[1].clone(), "Ben", w.faces()[1].clone(), INVITE);
    let lobby = c.receive(br#"{"type":"lobby","seats":["Old",null]}"#);
    let faces = vec![];
    let players = vec![Some("Old".into()), None];
    assert_eq!(lobby, Ok(Some(Update::Lobby { players, faces })));
}

#[test]
fn players_pick_secretly_at_the_same_time() {
    let w = secret_world();
    let mut t = play_and_search(w, 11, 250);
    assert!(t.host.is_over());
    // Both chose on the same view: the second pick is still good.
    t = Table::begin(w);
    let mut r = R(3);
    while !(0..2).all(|p| t.host.game().unwrap().picks_secretly(p)) {
        t.play(&mut r, 1, |_| {});
    }
    let v = t.version();
    for p in 0..2 {
        let m = ClientMessage::Command {
            version: v,
            command: Command::Pass,
        };
        let answers = t.raw(p, &encode(&m));
        assert!(
            matches!(answers[0], HostMessage::View { .. }),
            "{answers:?}"
        );
    }
}

#[test]
fn a_player_who_drops_out_comes_back_to_the_same_match() {
    let w = demo_world();
    let mut t = Table::begin(w);
    let mut r = R(5);
    t.play(&mut r, 12, |_| {});
    let out = t.host.disconnected(1);
    t.deliver(out);
    assert_eq!(
        t.updates[0].last(),
        Some(&Update::Connection {
            seat: 1,
            connected: false,
            claim_in: Duration::from_secs(180),
        })
    );
    // The other one plays on where they can.
    for _ in 0..3 {
        if t.host.game().unwrap().to_act() == 0 {
            let c = pick(t.view(0), 0, &mut r);
            t.act(0, c);
        }
    }
    // Somebody else with the invite cannot take the seat.
    let hello = ClientMessage::Hello {
        protocol: PROTOCOL_VERSION,
        invite: INVITE.into(),
        game: w.games[1].tag.clone(),
        name: "Ben".into(),
        face: Face::default(),
    };
    let out = t.host.receive(1, "somebody-else", &encode(&hello));
    assert!(matches!(
        out[0].message,
        HostMessage::Closed {
            reason: CloseReason::Full,
            ..
        }
    ));
    t.clients[1].reconnected(Duration::from_secs(5));
    t.pump();
    assert_eq!(t.dishonest, None);
    let real = serde_json::to_value(
        t.host
            .game()
            .unwrap()
            .view(cardforge_core::engine::Viewer::Player(1))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(t.view(1), &real);
    t.play(&mut r, 20, |_| {});
    if !t.host.is_over() {
        t.act(1, Command::Concede);
    }
    assert!(matches!(t.verdict(1), Verdict::Fair(_)));
}

// --------------------------------------------------------- lying players

#[test]
fn the_wrong_game_app_or_invite_is_turned_away_with_a_reason() {
    let w = demo_world();
    let mut host = HostSession::new(w.games[0].clone(), Terms::default(), INVITE.into()).unwrap();
    let mut hello = |protocol, invite: &str, change: fn(&mut GameTag)| {
        let mut game = w.games[1].tag.clone();
        change(&mut game);
        let m = ClientMessage::Hello {
            protocol,
            invite: invite.into(),
            game,
            name: "Sam".into(),
            face: Face::default(),
        };
        let out = host.receive(9, "sam", &encode(&m));
        assert_eq!(out.len(), 1);
        assert!(out[0].close);
        match &out[0].message {
            HostMessage::Closed { reason, message } => (*reason, message.clone()),
            m => panic!("{m:?}"),
        }
    };
    let same = |_: &mut GameTag| {};
    let v = PROTOCOL_VERSION;
    assert_eq!(hello(v, "guess", same).0, CloseReason::Invite);
    assert_eq!(hello(v + 1, INVITE, same).0, CloseReason::Version);
    let (_, why) = hello(v, INVITE, |g| g.version = "1.2.0".into());
    assert!(
        why.contains("the host has version 1.0.0") && why.contains("Sam has version 1.2.0"),
        "{why}"
    );
    let (_, why) = hello(v, INVITE, |g| g.package_hash = "sha256:0".into());
    assert!(why.contains("not the same file"), "{why}");
    let (_, why) = hello(v, INVITE, |g| g.fingerprint = "0".into());
    assert!(why.contains("install it again"), "{why}");
    let (_, why) = hello(v, INVITE, |g| g.engine += 1);
    assert!(why.contains("update both"), "{why}");
    let (_, why) = hello(v, INVITE, |g| g.id = "other.game".into());
    assert!(why.contains("this match is of"), "{why}");
}

#[test]
fn a_changed_app_cannot_swap_or_smuggle_a_deck() {
    let w = demo_world();
    let [a, b] = w.apart();
    // Breaking the deck rules, past the player's own check.
    let mut stacked = b.clone();
    let best = stacked.cards[0].clone();
    stacked.cards = vec![best; 60];
    let mut unknown = b.clone();
    unknown.cards[0] = "no-such-card".into();
    let mut foil = b.clone();
    foil.prints
        .insert(b.cards[0].clone(), [("<script>".to_string(), 1)].into());
    for (deck, words) in [
        (stacked, "cop"),
        (unknown, "not in the game"),
        (foil, "version of a card"),
    ] {
        let mut t = Table::new(w);
        assert!(t.clients[1].choose_deck(deck.clone()).is_err());
        t.clients[0].choose_deck(a.clone()).unwrap();
        t.pump();
        let opening = Opening {
            secret: fair::new_secret(),
            deck,
        };
        let promise = fair::promise(&opening);
        t.host
            .receive(1, &key(1), &encode(&ClientMessage::Commit { promise }));
        let answers = t.raw(1, &encode(&ClientMessage::Open { opening }));
        match &answers[..] {
            [HostMessage::Closed {
                reason: CloseReason::Deck,
                message,
            }] => assert!(message.contains(words), "{message}"),
            other => panic!("{other:?}"),
        }
        assert!(t.host.is_over());
    }
    // Another deck than the one promised.
    let mut t = Table::new(w);
    t.clients[0].choose_deck(a.clone()).unwrap();
    t.pump();
    let promise = fair::promise(&Opening {
        secret: fair::new_secret(),
        deck: b.clone(),
    });
    t.host
        .receive(1, &key(1), &encode(&ClientMessage::Commit { promise }));
    let opening = Opening {
        secret: fair::new_secret(),
        deck: b,
    };
    let answers = t.raw(1, &encode(&ClientMessage::Open { opening }));
    assert!(matches!(
        answers[..],
        [HostMessage::Closed {
            reason: CloseReason::Misbehaved,
            ..
        }]
    ));
}

/// Every kind of command, aimed at `instance` and with absurd numbers.
fn probes(instance: u32, other: u32) -> Vec<Value> {
    let huge = i64::MAX;
    vec![
        json!({"type": "playCard", "instance": instance}),
        json!({"type": "playCard", "instance": instance, "zone": "field", "onto": other, "payment": [other, other], "materials": [other]}),
        json!({"type": "playCard", "instance": instance, "x": huge, "poolPayment": {"a": huge, "b": huge, "any": -huge}}),
        json!({"type": "playCard", "instance": instance, "space": {"column": u32::MAX, "row": u32::MAX}}),
        json!({"type": "activate", "instance": instance, "ability": "", "payment": [other], "poolPayment": {"any": huge, "x": huge}, "x": -huge}),
        json!({"type": "takeBack", "instance": instance}),
        json!({"type": "reveal", "instance": instance}),
        json!({"type": "buy", "instance": instance}),
        json!({"type": "discard", "instance": instance}),
        json!({"type": "attack", "instance": instance, "target": {"type": "card", "instance": other}}),
        json!({"type": "attack", "instance": instance, "target": {"type": "player", "player": 99}}),
        json!({"type": "block", "instance": instance, "attacker": other}),
        json!({"type": "splitDamage", "attacker": instance, "amounts": [huge, huge]}),
    ]
}

#[test]
fn a_changed_app_gets_nowhere_with_commands_the_game_does_not_allow() {
    let w = demo_world();
    let mut t = Table::begin(w);
    t.play(&mut R(21), 40, |_| {});
    let before = t.host.game().unwrap().state_hash();
    let g = t.host.game().unwrap();
    let to_act = g.to_act();
    let hidden: Vec<u32> = {
        let s = g.state();
        s.instances
            .values()
            .filter(|i| {
                let role = g.def().zone(&s.zones[i.zone].zone_id).unwrap().role;
                role == ZoneRole::Deck || (role == ZoneRole::Hand && i.controller != to_act)
            })
            .map(|i| i.id)
            .collect()
    };
    let v = t.version();
    let send = |t: &mut Table, p: usize, version: usize, command: Value| {
        // Straight to the host: these are far more than an honest app sends.
        let m = json!({"type": "command", "version": version, "command": command});
        let out = t.host.receive(p as ConnId, &key(p), &encode(&m));
        assert_eq!(out.len(), 1, "{command}: {out:?}");
        match &out[0].message {
            HostMessage::Refused { message } => message.clone(),
            other => panic!("{command}: {other:?}"),
        }
    };
    // Cards the player cannot see all get the same answer, whatever they
    // are, so asking teaches nothing. That goes for the own deck as well.
    let mut answers = HashSet::new();
    for id in hidden.iter().copied().chain([0, 9_999, u32::MAX]) {
        for c in probes(id, hidden[0]) {
            answers.insert(send(&mut t, to_act, v, c));
        }
    }
    assert_eq!(answers.len(), 1, "{answers:?}");
    // Cards in sight, with absurd numbers: refused, and nothing crashes.
    let field: Vec<u32> = t.view(to_act)["zones"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|z| z["cards"].as_array().cloned().unwrap_or_default())
        .map(|c| number(&c["instance"]))
        .collect();
    assert!(!field.is_empty());
    for id in field {
        for c in probes(id, id).into_iter().skip(1) {
            if c["type"] != "reveal" && c["type"] != "discard" {
                send(&mut t, to_act, v, c);
            }
        }
    }
    // Somebody else's turn, and boards that are gone.
    send(&mut t, 1 - to_act, v, json!({"type": "endTurn"}));
    send(&mut t, to_act, v - 1, json!({"type": "endTurn"}));
    send(&mut t, to_act, 0, json!({"type": "nextPhase"}));
    assert_eq!(t.host.game().unwrap().state_hash(), before);
    // The match goes on.
    t.play(&mut R(22), 5, |_| {});
    assert!(t.version() > v);
}

#[test]
fn a_changed_app_that_keeps_sending_nonsense_is_shown_out() {
    let w = demo_world();
    let v = json!(0);
    let nonsense: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"\xff\xfe{".to_vec(),
        b"{\"type\":\"command\"".to_vec(),
        vec![b'['; 100_000],
        vec![b' '; MAX_FROM_CLIENT + 1],
        encode(&json!({"type": "open", "opening": {"secret": "x", "deck": {"cards": []}}})),
        encode(&json!({"type": "commit", "promise": "00"})),
        // Commands of the developer's match, and the host's own.
        encode(
            &json!({"type": "command", "version": v, "command": {"type": "draw", "player": 1, "count": 9}}),
        ),
        encode(
            &json!({"type": "command", "version": v, "command": {"type": "adjustResource", "player": 0, "resource": "life", "amount": -99}}),
        ),
        encode(
            &json!({"type": "command", "version": v, "command": {"type": "setValue", "instance": 1, "field": "attack", "value": 99}}),
        ),
        encode(&json!({"type": "command", "version": v, "command": {"type": "timeOut"}})),
        encode(&json!({"type": "command", "version": 9_999, "command": {"type": "pass"}})),
    ];
    let mut t = Table::begin(w);
    let before = t.host.game().unwrap().state_hash();
    let mut sent = 0;
    'out: loop {
        for bytes in &nonsense {
            sent += 1;
            for m in t.raw(1, bytes) {
                match m {
                    HostMessage::Refused { .. } => {}
                    HostMessage::Closed {
                        reason: CloseReason::Misbehaved,
                        ..
                    } => break 'out,
                    other => panic!("{other:?}"),
                }
            }
            assert!(sent < 100, "still there");
        }
    }
    assert!(sent > nonsense.len(), "every kind was tried");
    assert_eq!(t.host.game().unwrap().state_hash(), before);
    // The other player is told, and their match is still there.
    assert_eq!(
        t.updates[0].last(),
        Some(&Update::Connection {
            seat: 1,
            connected: false,
            claim_in: Duration::from_secs(180),
        })
    );
    assert_eq!(t.host.game().unwrap().state().status, Status::Playing);
    // Before saying hello, one bad message is enough.
    let out = t.host.receive(7, "stranger", b"GET / HTTP/1.1");
    assert!(out[0].close);
}

// ------------------------------------------------------------ a lying host

/// A match that ends, with the host's words changed on the way to player 2.
fn with_lying_host(meddle: impl FnMut(usize, HostMessage) -> HostMessage + 'static) -> Table {
    let w = demo_world();
    let mut t = Table::with(w, meddle);
    t.choose(w.apart());
    if t.dishonest.is_none() {
        t.play(&mut R(31), 30, |_| {});
        if !t.host.is_over() {
            t.act(0, Command::Concede);
        }
    }
    t
}

fn unfair(meddle: impl FnMut(usize, HostMessage) -> HostMessage + 'static) -> String {
    let t = with_lying_host(meddle);
    match t.verdict(1) {
        Verdict::Unfair(why) => why.clone(),
        v => panic!("{v:?}"),
    }
}

fn disclosed(mut change: impl FnMut(&mut Disclosure) + 'static) -> String {
    unfair(move |p, mut m| {
        if let HostMessage::Finished { disclosure } = &mut m {
            if p == 1 {
                change(disclosure);
            }
        }
        m
    })
}

#[test]
fn a_host_that_rigs_the_shuffle_or_the_record_is_found_out() {
    // Picking a better secret after seeing the player's.
    let why = disclosed(|d| d.host_secret = fair::new_secret());
    assert!(why.contains("part of the shuffle"), "{why}");
    // Swapping its own deck, or the player's.
    let why = disclosed(|d| {
        let card = d.openings[0].deck.cards[0].clone();
        d.openings[0].deck.cards.push(card);
    });
    assert!(why.contains("Ann changed their deck"), "{why}");
    let why = disclosed(|d| {
        d.openings[1].deck.cards.pop();
    });
    assert!(why.contains("your deck"), "{why}");
    // Leaving moves out, or making one for the player.
    let why = disclosed(|d| {
        d.commands.remove(d.commands.len() / 2);
    });
    assert!(why.contains("move "), "{why}");
    let why = disclosed(|d| {
        d.commands.pop();
    });
    assert!(
        why.contains("left out") || why.contains("before it was over"),
        "{why}"
    );
    let why = disclosed(|d| {
        d.commands.last_mut().unwrap().player = 1;
    });
    assert!(why.contains("made for you by the host"), "{why}");
}

#[test]
fn a_host_that_shows_something_untrue_is_found_out() {
    // A little more life for the host, once.
    let mut n = 0;
    let why = unfair(move |p, mut m| {
        if let HostMessage::View { view, version, .. } = &mut m {
            if p == 1 && *version > 5 && n == 0 {
                n += 1;
                view["players"][0]["resources"][0]["value"] = json!(999);
            }
        }
        m
    });
    assert!(why.contains("not what the host showed"), "{why}");
}

#[test]
fn a_host_that_changes_what_was_agreed_is_stopped_at_once() {
    // Another promise in place of the player's own.
    let t = with_lying_host(|p, mut m| {
        if let HostMessage::Committed { seats } = &mut m {
            if p == 1 {
                seats[1].promise = "0".repeat(64);
            }
        }
        m
    });
    assert_eq!(t.dishonest.as_deref(), Some("the host changed your deck"));
    // The deck and secret were not shown to it.
    assert!(t.host.game().is_none());
    // The list again, with the host's own promise changed after the
    // player's deck and secret were shown.
    let w = demo_world();
    let mut t = Table::begin(w);
    let mut seats = t.clients[1].memory().seats.clone();
    seats[0].promise = "1".repeat(64);
    let e = t.clients[1].receive(&encode(&HostMessage::Committed { seats }));
    assert!(e
        .unwrap_err()
        .to_string()
        .contains("changed the players or their decks"));
    let e = t.clients[1].receive(&encode(&HostMessage::Welcome {
        seat: 1,
        terms: Terms::default(),
        host_promise: "2".repeat(64),
    }));
    assert!(e.unwrap_err().to_string().contains("after it was agreed"));
}

// ---------------------------------------------------------------- shuffles

#[test]
fn everybodys_secret_changes_the_shuffle() {
    let w = demo_world();
    let rules = &w.games[0].format(None).unwrap().def.rules;
    let openings: Vec<Opening> = w
        .apart()
        .into_iter()
        .map(|deck| Opening {
            secret: fair::new_secret(),
            deck,
        })
        .collect();
    let seats: Vec<SeatPromise> = openings
        .iter()
        .map(|o| SeatPromise {
            name: "x".into(),
            key: "k".into(),
            promise: fair::promise(o),
        })
        .collect();
    let host = fair::new_secret();
    let seed = |host: &str, openings: &[Opening]| {
        fair::match_setup(rules, &Terms::default(), host, &seats, openings).seed
    };
    let first = seed(&host, &openings);
    assert_eq!(first, seed(&host, &openings));
    assert_ne!(first, seed(&fair::new_secret(), &openings));
    for p in 0..2 {
        let mut other = openings.clone();
        other[p].secret = fair::new_secret();
        assert_ne!(first, seed(&host, &other));
    }
}

#[test]
fn a_cards_number_does_not_tell_when_it_was_drawn() {
    let t = Table::begin(demo_world());
    let g = t.host.game().unwrap();
    let s = g.state();
    for zone in &s.zones {
        let role = g.def().zone(&zone.zone_id).unwrap().role;
        if role == ZoneRole::Deck {
            let mut sorted = zone.cards.clone();
            sorted.sort_unstable();
            assert_ne!(zone.cards, sorted);
        }
    }
}

// ------------------------------------------- time, absence, and coming back

fn turns() -> Terms {
    Terms {
        time_limit: Some(TimeLimit::Turn {
            turn: 60,
            response: 20,
        }),
        ..Terms::default()
    }
}

fn started(w: &World, terms: Terms) -> Table {
    let mut t = Table::on(w, terms, |_, m| m);
    t.choose(w.apart());
    t
}

fn over(t: &Table, p: usize) -> (&Verdict, Option<EndedBy>) {
    match t.updates[p].last() {
        Some(Update::Finished(v, by)) => (v, *by),
        other => panic!("the match is not over for player {p}: {other:?}"),
    }
}

#[test]
fn whoever_does_nothing_passes_and_then_loses_and_it_checks_out() {
    for w in [demo_world(), secret_world()] {
        let mut t = started(w, turns());
        let mut r = R(8);
        t.play(&mut r, 10, |_| {});
        // Moving in time keeps the match going for longer than any limit.
        for i in 0..20 {
            t.wait(i * 9, 9);
            t.play(&mut r, 1, |_| {});
        }
        assert!(!t.host.is_over());
        let before = t.version();
        t.wait(180, 75);
        assert!(t.version() > before, "the host moved on for them");
        t.wait(255, 600);
        for p in [0, 1] {
            let (verdict, by) = over(&t, p);
            assert!(matches!(verdict, Verdict::Fair(_)), "{verdict:?}");
            assert_eq!(by, Some(EndedBy::Time));
        }
    }
}

#[test]
fn a_chess_clock_runs_for_the_whole_match() {
    let total = TimeLimit::Match { total: 100 };
    let terms = Terms {
        time_limit: Some(total),
        ..Terms::default()
    };
    let mut t = started(demo_world(), terms);
    let left = |t: &Table| {
        let clock = |u: &Update| match u {
            Update::Clock { left, running } => Some((left.clone(), running.clone())),
            _ => None,
        };
        t.updates[0].iter().rev().find_map(clock).unwrap()
    };
    let first = left(&t).1[0];
    t.wait(0, 30);
    // An answer, or a turn, does not give any time back.
    while t.host.game().unwrap().to_act() == first {
        t.play(&mut R(1), 1, |_| {});
    }
    assert_eq!(left(&t).0[first], 70_000);

    // Nobody loses time while someone has no connection.
    let out = t.host.disconnected(1);
    t.deliver(out);
    assert!(left(&t).1.is_empty());
    t.wait(30, 500);
    t.clients[1].reconnected(Duration::from_secs(500));
    t.pump();
    assert!(!t.host.is_over());
    let slow = left(&t).1[0];
    t.wait(530, 101);
    assert!(t.host.is_over());
    let s = t.host.game().unwrap().state();
    assert!(matches!(&s.status, Status::Finished { winners, .. } if *winners == [1 - slow]));
    for p in [0, 1] {
        assert!(matches!(
            over(&t, p),
            (Verdict::Fair(_), Some(EndedBy::Time))
        ));
    }
}

#[test]
fn the_win_can_be_claimed_only_after_the_wait() {
    let mut t = started(demo_world(), Terms::default());
    t.play(&mut R(2), 12, |_| {});
    let claim = |t: &mut Table| {
        t.clients[0].claim();
        t.pump();
    };
    claim(&mut t);
    assert!(!t.host.is_over(), "nobody is away");
    let out = t.host.disconnected(1);
    t.deliver(out);
    t.wait(0, 170);
    claim(&mut t);
    assert!(!t.host.is_over(), "too early");
    t.wait(170, 10);
    claim(&mut t);
    let s = t.host.game().unwrap().state();
    assert!(matches!(&s.status, Status::Finished { winners, .. } if *winners == [0]));
    assert!(matches!(
        over(&t, 0),
        (Verdict::Fair(_), Some(EndedBy::Away))
    ));
    // The other one sees why when they are back.
    t.clients[1].reconnected(Duration::from_secs(200));
    t.pump();
    assert!(matches!(
        over(&t, 1),
        (Verdict::Fair(_), Some(EndedBy::Away))
    ));
}

/// The host gives up for player 1, who was away for `away` seconds.
fn given_up_for(terms: Terms, away: Option<u64>) -> String {
    let mut t = started(demo_world(), terms);
    t.play(&mut R(2), 12, |_| {});
    if let Some(away) = away {
        let out = t.host.disconnected(1);
        t.deliver(out);
        // A changed host does not wait.
        let out = t.host.tick(Duration::from_secs(5000));
        t.deliver(out);
        t.clients[0].claim();
        t.pump();
        t.clients[1].reconnected(Duration::from_secs(away));
        t.pump();
    } else {
        // It says so while player 1 is there and has time left.
        t.meddle = Box::new(|_, mut m| {
            if let HostMessage::Finished { disclosure } = &mut m {
                disclosure.commands.last_mut().unwrap().player = 1;
                disclosure.ended_by = Some(EndedBy::Time);
            }
            m
        });
        t.act(0, Command::Concede);
    }
    match over(&t, 1).0 {
        Verdict::Unfair(why) => why.clone(),
        v => panic!("{v:?}"),
    }
}

#[test]
fn a_host_that_gives_up_for_a_player_too_early_is_found_out() {
    for why in [
        given_up_for(Terms::default(), Some(20)),
        given_up_for(Terms::default(), None),
        given_up_for(turns(), None),
    ] {
        assert!(why.contains("made for you by the host"), "{why}");
    }
}

/// Close both apps and open them again with nothing but what was kept.
fn close_and_reopen(t: Table, w: &World, notes: (Vec<HostNote>, [Vec<ClientNote>; 2])) -> Table {
    fn disk<T: serde::Serialize + serde::de::DeserializeOwned>(x: T) -> T {
        serde_json::from_slice(&serde_json::to_vec(&x).unwrap()).unwrap()
    }
    let host = disk(t.host.header().unwrap());
    let kept = [0, 1].map(|p| disk(t.clients[p].header().unwrap()));
    drop(t);
    let (hosts, players) = notes;
    let mut i = 0;
    let clients = kept.map(|k| {
        let c = ClientSession::restore(w.games[i].clone(), k, disk(players[i].clone())).unwrap();
        i += 1;
        c
    });
    let mut t = Table {
        host: HostSession::restore(w.games[0].clone(), host, disk(hosts)).unwrap(),
        clients,
        updates: [vec![], vec![]],
        heard: [vec![], vec![]],
        meddle: Box::new(|_, m| m),
        dishonest: None,
    };
    t.pump();
    t
}

#[test]
fn both_apps_can_be_closed_and_the_match_goes_on_where_it_was() {
    for (w, terms) in [
        (demo_world(), Terms::default()),
        (demo_world(), turns()),
        (secret_world(), Terms::default()),
    ] {
        let mut t = started(w, terms);
        let mut r = R(11);
        let mut notes = (vec![], [vec![], vec![]]);
        for _ in 0..4 {
            t.play(&mut r, 15, |_| {});
            assert!(!t.host.is_over(), "pick another seed");
            notes.0.extend(t.host.take_notes());
            for p in [0, 1] {
                notes.1[p].extend(t.clients[p].take_notes());
            }
            let before = t.host.game().unwrap().state().clone();
            t = close_and_reopen(t, w, notes.clone());
            assert_eq!(t.dishonest, None);
            assert_eq!(*t.host.game().unwrap().state(), before);
            assert_eq!([t.faces(0), t.faces(1)], [&w.faces(); 2]);
            // Everybody is back and nobody is told otherwise.
            for u in &t.updates {
                assert!(!matches!(
                    u.last(),
                    Some(Update::Connection {
                        connected: false,
                        ..
                    })
                ));
            }
        }
        t.act(1, Command::Concede);
        for p in [0, 1] {
            assert!(
                matches!(over(&t, p).0, Verdict::Fair(_)),
                "{:?}",
                over(&t, p)
            );
        }
    }
}

#[test]
fn a_saved_match_of_a_changed_game_does_not_go_on() {
    let mut t = started(demo_world(), Terms::default());
    t.play(&mut R(1), 5, |_| {});
    let other = secret_world().games[0].clone();
    let why = HostSession::restore(other.clone(), t.host.header().unwrap(), vec![]).err();
    assert!(why.unwrap().contains("changed since"));
    let why = ClientSession::restore(other, t.clients[1].header().unwrap(), vec![]).err();
    assert!(why.unwrap().contains("changed since"));
}

#[test]
fn a_required_side_deck_is_sent_and_checked() {
    let w = world(|r| {
        r["deck"]["secondary"] = json!({"primaryLabel": "Main", "label": "Spellbook",
            "zone": "command", "minSize": 3, "maxSize": 3, "required": true});
    });
    let game = w.games[0].format(None).unwrap();
    let mut deck = w.decks[0].clone();
    let why = game.check_deck(&deck).unwrap_err();
    assert!(why.starts_with("Spellbook: "), "{why}");
    deck.secondary = deck.cards[..3].to_vec();
    game.check_deck(&deck).unwrap();
}
