//! Whole online matches through the real messages, honest and not: players
//! whose apps lie, a host that lies, and a search of every message for
//! things its receiver must not know.

use cardforge_core::decks;
use cardforge_core::engine::{Command, Status};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, PublishRequest};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::model::{GameRules, Visibility, ZoneRole};
use cardforge_core::setup::{self, demo};
use cardforge_net::host::ConnId;
use cardforge_net::protocol::*;
use cardforge_net::{fair, *};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

// ------------------------------------------------------------ two computers

struct World {
    /// The same game as two computers have it.
    games: [Arc<OnlineGame>; 2],
    decks: Vec<DeckSubmission>,
    names: HashMap<String, String>,
}

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn registry(p: &Project) -> Registry {
    extensions::discover(
        &[(EffectSource::Project, p.root().join("effects"))],
        &sandbox(),
    )
}

/// Publish the demo game with changed rules and install it on two computers.
fn world(change: impl FnOnce(&mut Value)) -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(dir.path(), "Five Realms", "Five elements.").unwrap();
    demo::add(&project).unwrap();
    decks::add_demo(&project).unwrap();
    let mut rules = serde_json::to_value(setup::get_rules(project.db()).unwrap()).unwrap();
    change(&mut rules);
    let rules: GameRules = serde_json::from_value(rules).unwrap();
    setup::save_rules(&project, &rules).unwrap();
    let mut req: PublishRequest = publish::defaults(&project).unwrap().request;
    req.version = "1.0.0".into();
    let list = decks::list(project.db()).unwrap();
    req.decks = list.into_iter().map(|d| d.id).collect();
    let reg = registry(&project);
    let key = PublisherKey::generate("Test Studio").unwrap();
    let file = publish::publish(&mut project, &reg, &sandbox(), &key, &req, None)
        .unwrap()
        .path;
    let mut out = vec![];
    let games = [0, 1].map(|_| {
        let data = tempfile::tempdir().unwrap();
        let lib = Library::new(data.path());
        let g = lib.install(&file, &sandbox()).unwrap();
        let p = lib.open(&g.id).unwrap();
        out = decks::list(p.db()).unwrap();
        Arc::new(OnlineGame::load(&p, &registry(&p), &g).unwrap())
    });
    let def = &games[0].format(None).unwrap().def;
    World {
        names: def
            .cards
            .iter()
            .map(|(id, c)| (id.clone(), c.name.clone()))
            .collect(),
        decks: out
            .iter()
            .map(|d| DeckSubmission {
                cards: d.card_ids(),
                leader: d.leader_id.clone(),
                ..Default::default()
            })
            .collect(),
        games,
    }
}

/// The demo game, where players answer each other and may play face down.
fn demo_world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        world(|r| {
            r["turn"]["responses"] = json!({"enabled": true, "autoPass": true});
            r["setup"]["mulligan"] = json!({"max": 1});
        })
    })
}

/// Everybody picks cards in secret, at the same time.
fn secret_world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        world(|r| {
            let main = r["phases"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|p| p["id"] == "main")
                .unwrap();
            main["secret"] = json!({"cards": 2});
        })
    })
}

impl World {
    /// The two decks with the fewest cards in common.
    fn apart(&self) -> [DeckSubmission; 2] {
        let mut pairs: Vec<_> = (self.decks.iter())
            .flat_map(|a| self.decks.iter().map(move |b| (a, b)))
            .collect();
        pairs.sort_by_key(|(a, b)| kinds(a).intersection(&kinds(b)).count());
        let (a, b) = pairs[0];
        assert!(kinds(b).difference(&kinds(a)).count() >= 10);
        [a.clone(), b.clone()]
    }
}

/// The different cards of a deck.
fn kinds(d: &DeckSubmission) -> HashSet<String> {
    d.cards.iter().chain(&d.leader).cloned().collect()
}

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
        let mut host =
            HostSession::new(w.games[0].clone(), Terms::default(), INVITE.into()).unwrap();
        host.use_secret("a".repeat(64));
        let mut t = Table {
            host,
            clients: [0, 1]
                .map(|p| ClientSession::new(w.games[p].clone(), ["Ann", "Ben"][p], INVITE)),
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

    fn verdict(&self, p: usize) -> &Verdict {
        match self.updates[p].last() {
            Some(Update::Finished(v)) => v,
            other => panic!("the match is not over for player {p}: {other:?}"),
        }
    }
}

/// Small deterministic generator (splitmix64).
struct R(u64);

impl R {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n.max(1) as u64) as usize
    }
}

fn number(v: &Value) -> u32 {
    v.as_u64().expect("a card number") as u32
}

/// Pick a move from nothing but the player's own view.
fn pick(view: &Value, p: usize, r: &mut R) -> Command {
    if view["choice"]["player"] == json!(p) {
        let c = &view["choice"];
        let n = c["options"].as_array().unwrap().len();
        let min = c["min"].as_u64().unwrap() as usize;
        let max = (c["max"].as_u64().unwrap() as usize).min(n);
        let count = max.max(min);
        let mut options: Vec<usize> = (0..n).collect();
        while options.len() > count {
            options.remove(r.below(options.len()));
        }
        return Command::Choose { options };
    }
    let a = &view["actions"];
    let mut list = vec![];
    for c in a["play"].as_array().unwrap() {
        for z in c["zones"].as_array().unwrap() {
            if c.get("payWith").is_none() && c.get("onto").is_none() {
                let zone = Some(z.as_str().unwrap().to_string());
                list.push(Command::play(number(&c["instance"]), zone));
            }
        }
    }
    for c in a["activate"].as_array().unwrap() {
        list.push(Command::Activate {
            instance: number(&c["instance"]),
            ability: c["ability"].as_str().unwrap().into(),
            payment: vec![],
            pool_payment: Default::default(),
            x: None,
        });
    }
    let picking = view["secret"]["picking"]
        .as_array()
        .is_some_and(|l| l.contains(&json!(p)));
    if !list.is_empty() && r.below(100) < 85 {
        return list.swap_remove(r.below(list.len()));
    }
    if a["pass"] == true || picking {
        Command::Pass
    } else if a["nextPhase"] == true {
        Command::NextPhase
    } else if a["endTurn"] == true {
        Command::EndTurn
    } else {
        // Too many cards in hand.
        let hand = view["zones"]
            .as_array()
            .unwrap()
            .iter()
            .find(|z| z["role"] == "hand" && z["owner"] == json!(p))
            .unwrap();
        Command::Discard {
            instance: number(&hand["cards"][0]["instance"]),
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
            connected: false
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
    };
    let out = t.host.receive(1, "somebody-else", &encode(&hello));
    assert!(matches!(
        out[0].message,
        HostMessage::Closed {
            reason: CloseReason::Full,
            ..
        }
    ));
    t.clients[1].reconnected();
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
            connected: false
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
