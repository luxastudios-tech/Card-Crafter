//! Events, leftover currency, daily deals, bundles, limits, login gifts,
//! reward tracks and trying the game as a player, in a published game. The
//! tests move the program's clock, so they take turns.

use cardforge_core::decks;
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::{Command, Seat, Viewer};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::player::Library;
use cardforge_core::preview::{Persona, RICH};
use cardforge_core::progress::{NewsKind, ProgressView};
use cardforge_core::project::Project;
use cardforge_core::publish;
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::dates::{parse_day, pretend};
use cardforge_core::setup::model::GameRules;
use cardforge_core::setup::{self, demo};
use cardforge_core::CoreError;
use serde_json::{json, Value};
use std::sync::{Mutex, MutexGuard};

static CLOCK: Mutex<()> = Mutex::new(());

struct Clock(#[allow(dead_code)] MutexGuard<'static, ()>);
impl Clock {
    fn at(day: &str) -> Self {
        let c = Clock(CLOCK.lock().unwrap_or_else(|p| p.into_inner()));
        c.set(day);
        c
    }
    fn set(&self, day: &str) {
        pretend(Some(parse_day(day).unwrap()));
    }
}
impl Drop for Clock {
    fn drop(&mut self) {
        pretend(None);
    }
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

fn message<T: std::fmt::Debug>(r: Result<T, CoreError>) -> String {
    match r.unwrap_err() {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

/// The demo game with a change to its rules, as JSON.
fn author(f: impl FnOnce(&mut Value, &[decks::Deck])) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Five Realms", "Five elements.").unwrap();
    demo::add(&project).unwrap();
    decks::add_demo(&project).unwrap();
    let all = decks::list(project.db()).unwrap();
    edit(&project, |v| f(v, &all)).unwrap();
    (dir, project)
}

fn edit(p: &Project, f: impl FnOnce(&mut Value)) -> Result<GameRules, CoreError> {
    let mut v = serde_json::to_value(setup::get_rules(p.db()).unwrap()).unwrap();
    f(&mut v);
    setup::save_rules(p, &serde_json::from_value(v).unwrap())
}

struct Played {
    lib: Library,
    id: String,
    game: Project,
    _dir: tempfile::TempDir,
}

fn play(author: &mut Project) -> Played {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("trial.cfgame");
    let reg = registry(author);
    // Nothing was written for players yet; trying the game out goes ahead.
    publish::publish_trial(author, &reg, &sandbox(), &file).unwrap();
    assert_eq!(publish::game::read_manifest(&file).unwrap().terms, None);
    let lib = Library::new(&dir.path().join("data"));
    let id = lib.install(&file, &sandbox()).unwrap().id;
    Played {
        game: lib.open(&id).unwrap(),
        lib,
        id,
        _dir: dir,
    }
}

impl Played {
    fn progress(&self) -> ProgressView {
        self.lib.progress(&self.id, &self.game).unwrap()
    }
    fn money(&self, id: &str) -> u64 {
        let v = self.progress();
        v.money.iter().find(|m| m.id == id).unwrap().amount
    }
    fn buy(&self, item: &str, deal: bool) -> Result<cardforge_core::campaign::ShopView, CoreError> {
        (self.lib).single_shop(&self.id, &self.game, "stall", Some(item), deal)
    }
    fn news(&self) -> Vec<(NewsKind, String)> {
        let n = self.lib.take_news(&self.id).unwrap();
        n.into_iter().map(|n| (n.kind, n.name)).collect()
    }
    /// Player 1 wins.
    fn win(&self, seed: u64) {
        let cards = self.lib.decks(&self.id, &self.game).unwrap()[0]
            .deck
            .card_ids();
        let mut b = Bench::start(
            &self.game,
            &registry(&self.game),
            BenchSetup {
                scenario: None,
                keep_decks: false,
                format: None,
                decks: vec![cards.clone(), cards],
                seed: Some(seed),
                first_player: Some(0),
                developer: false,
                seats: vec![Seat::default(), Seat::default()],
                always_ask: false,
                leaders: vec![],
                secondary: vec![],
                opponents: vec![],
                background: Default::default(),
            },
        )
        .unwrap();
        b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
        (self.lib)
            .match_ended(&self.id, &self.game, b.game())
            .unwrap();
    }
}

fn currency(id: &str, start: u32, win: u32) -> Value {
    json!({"id": id, "currency": {"name": id, "starting": start, "perWin": win, "perLoss": 0, "perMatch": 0, "minTurns": 0}})
}

fn item(id: &str, amount: u32) -> Value {
    json!({"id": id, "sells": {"type": "title", "title": id}, "price": {"currency": "gems", "amount": amount}})
}

fn with(mut v: Value, more: Value) -> Value {
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

#[test]
fn an_event_switches_everything_on_and_off_and_comes_back_next_year() {
    let clock = Clock::at("2026-12-10");
    let (_d, mut author) = author(|v, all| {
        v["progression"] =
            json!({"currencies": [currency("gems", 0, 0), currency("candy", 5, 10)]});
        v["campaigns"] = json!({
            "list": [{"id": "sleigh", "name": "Sleigh ride", "map": {"id": "m", "name": "Map"},
                "stops": [{"id": "a", "name": "A", "x": 50.0, "y": 50.0, "size": 9.0, "does": {"type": "battle", "deck": all[1].id}}]}],
            "shops": [{"id": "stall", "name": "Stall", "items": [
                with(item("star", 4), json!({"price": {"currency": "candy", "amount": 4}})), item("hat", 0)]}]});
        v["live"] = json!({
            "events": [{
                "id": "winter", "name": "Winter Fair", "announce": 7,
                "dates": {"from": "2026-12-20", "until": "2027-01-05", "yearly": true},
                "banner": {"title": "Snow!"}, "shops": ["stall", "gone"],
                "currencies": ["candy", "gone"], "items": ["stall/star", "stall/gone"], "campaigns": ["sleigh"], "tracks": ["path"],
                "leftover": {"type": "convert", "into": {"to": "gems", "per": 10, "gives": 3}},
                "quests": [{"id": "q", "name": "Win twice", "kind": "win", "count": 2, "rewards": [{"type": "currency", "currency": "candy", "amount": 7}]}]
            }],
            "tracks": [{"id": "path", "name": "Winter path", "perWin": 10, "perQuest": 15, "perLoss": 0, "perMatch": 0, "minTurns": 0, "steps": [
                {"id": "two", "points": 35, "rewards": [{"type": "title", "title": "Snow King"}]},
                {"id": "one", "points": 10, "rewards": [{"type": "currency", "currency": "gems", "amount": 1}]}]}]});
    });
    // What the event lists has its days, and what is gone is forgotten.
    let r = setup::get_rules(author.db()).unwrap();
    let days = r.live.events[0].dates.clone();
    assert_eq!(r.live.events[0].currencies, ["candy"]);
    assert_eq!(r.live.events[0].items, ["stall/star"]);
    assert_eq!(r.live.events[0].shops, ["stall"]);
    assert_eq!(r.campaigns.list[0].dates, days);
    assert_eq!(r.live.tracks[0].dates, days);
    assert!(r.progression.currencies[1].expires);

    let p = play(&mut author);
    let live = || p.progress().live.unwrap();
    let campaigns = || p.lib.campaigns(&p.id, &p.game).unwrap().len();
    assert!(live().events.is_empty(), "ten days before nobody is told");
    assert!(message(p.buy("star", false)).contains("not on sale today"));
    assert_eq!((p.money("candy"), campaigns()), (0, 0));
    clock.set("2026-12-15");
    let soon = live().events;
    assert_eq!((soon.len(), soon[0].on), (1, false));
    assert!(live().tracks.is_empty());

    clock.set("2026-12-20");
    assert_eq!((p.money("candy"), campaigns()), (5, 1));
    p.win(1);
    assert_eq!(p.money("candy"), 15);
    assert_eq!(live().tracks[0].points, 10);
    p.news();
    p.win(2);
    // The quest pays, and its points reach the second prize too.
    assert_eq!(p.money("candy"), 32);
    let t = live().tracks[0].clone();
    assert_eq!((t.points, t.given.len()), (35, 2));
    assert!(p.progress().titles.contains(&"Snow King".to_string()));
    let kinds: Vec<_> = p.news().into_iter().map(|n| n.0).collect();
    assert!(kinds.contains(&NewsKind::Event) && kinds.contains(&NewsKind::Track));
    p.buy("star", false).unwrap();
    assert_eq!(p.money("candy"), 28);
    clock.set("2027-01-05");
    assert_eq!(p.money("candy"), 28);

    // Over: every 10 became 3 gems, once, and nothing of it is left.
    clock.set("2027-01-06");
    assert_eq!((p.money("candy"), p.money("gems")), (0, 7));
    assert_eq!(p.money("gems"), 7);
    assert_eq!(p.news(), [(NewsKind::Leftover, "28 candy".to_string())]);
    p.win(3);
    assert_eq!(p.money("candy"), 0);
    let step = cardforge_core::campaign::Step::Restart;
    assert!(
        message(p.lib.campaign_step(&p.id, &p.game, "sleigh", &step)).contains("not open today")
    );
    let fight = p
        .lib
        .campaign_fight(&p.id, &p.game, "sleigh", "x", None, None, "Ada");
    assert!(message(fight).contains("not open today"));

    // A year on it starts anew.
    clock.set("2027-12-24");
    assert_eq!(p.money("candy"), 5);
    let v = live();
    assert_eq!(v.events[0].dates.until, "2028-01-05");
    assert_eq!((v.events[0].quests[0].n, v.tracks[0].points), (0, 0));
    p.win(4);
    assert_eq!(p.money("candy"), 15);
    assert_eq!(live().tracks[0].given, ["one"]);
}

#[test]
fn kept_currency_waits_and_an_unseen_end_still_pays() {
    let clock = Clock::at("2026-12-20");
    let rules = |leftover: Value| {
        move |v: &mut Value, _: &[decks::Deck]| {
            v["progression"] =
                json!({"currencies": [currency("gems", 0, 0), currency("candy", 0, 10)]});
            v["live"] = json!({"events": [{"id": "e", "name": "E", "currencies": ["candy"],
                "dates": {"from": "2026-12-20", "until": "2026-12-21", "yearly": true}, "leftover": leftover}]});
        }
    };
    let (_d, mut a) = author(rules(json!({"type": "keep"})));
    let p = play(&mut a);
    p.win(1);
    clock.set("2027-06-01");
    p.win(2);
    assert_eq!(p.money("candy"), 10, "kept, and not earned now");
    clock.set("2027-12-20");
    p.win(3);
    assert_eq!(p.money("candy"), 20);

    // The player comes back only for the next event: a match pays first.
    clock.set("2026-12-20");
    let into = json!({"to": "gems", "per": 1, "gives": 2});
    let (_d, mut a) = author(rules(json!({"type": "convert", "into": into})));
    let p = play(&mut a);
    p.win(1);
    clock.set("2027-12-20");
    p.win(2);
    assert_eq!((p.money("candy"), p.money("gems")), (10, 20));

    // Without a last day it goes on for good.
    edit(&a, |v| {
        v["live"]["events"][0]["dates"] = json!({"from": "2026-12-20"});
    })
    .unwrap();
    let p = play(&mut a);
    p.win(1);
    clock.set("2029-01-01");
    p.win(2);
    assert_eq!(p.money("candy"), 20);
}

#[test]
fn deals_bundles_and_limits() {
    let clock = Clock::at("2026-12-21");
    let (_d, mut author) = author(|v, all| {
        v["packs"]["enabled"] = json!(true);
        v["packs"]["packs"] = json!([]);
        v["progression"] = json!({"currencies": [currency("gems", 1000, 0)]});
        let bundle = with(
            item("bundle", 100),
            json!({
            "name": "Starter bundle", "limit": 1, "decks": [all[0].id, "deleted"],
            "with": [{"type": "currency", "currency": "gems", "amount": 30}]}),
        );
        v["campaigns"] = json!({"shops": [{"id": "stall", "name": "Stall",
            "featured": [{"id": "f", "banner": {"title": "Look"}, "item": "bundle"}],
            "daily": {"slots": 1, "picks": [{"item": "a", "off": 25, "only": true}, {"item": "b", "off": 50}, {"item": "gone", "off": 5}]},
            "items": [item("a", 10), item("b", 11), with(item("day", 1), json!({"limit": 2, "limitEvery": "day"})), bundle]}]});
    });
    let p = play(&mut author);
    let look = || {
        (p.lib)
            .single_shop(&p.id, &p.game, "stall", None, false)
            .unwrap()
    };

    // Two deals take turns; "a" is never sold otherwise.
    let mut seen = vec![];
    for day in ["2026-12-21", "2026-12-22", "2026-12-23", "2026-12-24"] {
        clock.set(day);
        let deals = look().deals;
        assert_eq!(deals.len(), 1);
        let d = &deals[0];
        assert_eq!(d.price, if d.item == "a" { 8 } else { 6 });
        seen.push(d.item.clone());
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen, ["a", "b"]);
    assert!(message(p.buy("a", false)).contains("deal of the day"));
    let d = look().deals[0].clone();
    let other = if d.item == "a" { "b" } else { "a" };
    assert!(message(p.buy(other, true)).contains("not one of today's deals"));
    let before = p.money("gems");
    assert!(p.buy(&d.item, true).unwrap().deals[0].taken);
    assert_eq!(p.money("gems"), before - d.price as u64);
    assert!(message(p.buy(&d.item, true)).contains("already took"));

    // Two a day, then again tomorrow.
    p.buy("day", false).unwrap();
    assert_eq!(p.buy("day", false).unwrap().bought["stall/day"], 2);
    assert!(message(p.buy("day", false)).contains("all there is"));
    clock.set("2026-12-25");
    assert!(!look().bought.contains_key("stall/day"));
    p.buy("day", false).unwrap();

    // The bundle gives its deck, cards and all, once and for good.
    let before = p.money("gems");
    let b = p.buy("bundle", false).unwrap();
    assert_eq!((b.got.len(), b.got_decks.len()), (2, 1));
    assert_eq!(p.money("gems"), before - 100 + 30);
    assert!(p
        .lib
        .decks(&p.id, &p.game)
        .unwrap()
        .iter()
        .any(|d| d.deck.name == b.got_decks[0]));
    assert!(!p.lib.pulled(&p.id, &p.game).unwrap().is_empty());
    clock.set("2028-01-01");
    assert!(message(p.buy("bundle", false)).contains("all there is"));
}

#[test]
fn login_gifts_and_other_players() {
    let clock = Clock::at("2026-12-24");
    let (_d, mut author) = author(|v, _| {
        v["progression"] = json!({"currencies": [currency("gems", 0, 0)]});
        let day =
            |n: u32| json!({"rewards": [{"type": "currency", "currency": "gems", "amount": n}]});
        v["live"] =
            json!({"login": {"enabled": true, "again": true, "days": [day(1), {}, day(100)]}});
    });
    let before = publish::defaults(&author).unwrap();
    let p = play(&mut author);
    // Trying it out leaves nothing behind in the project.
    let after = publish::defaults(&author).unwrap();
    assert_eq!(before.previous_version, after.previous_version);
    let gift = || p.lib.take_gift(&p.id, &p.game);
    let login = || p.progress().live.unwrap().login.unwrap();
    assert!(login().ready);
    assert_eq!(gift().unwrap().live.unwrap().login.unwrap().taken, 1);
    assert_eq!(p.money("gems"), 1);
    assert!(message(gift()).contains("no gift to take today"));
    for day in ["2026-12-25", "2026-12-28", "2026-12-29"] {
        clock.set(day);
        gift().unwrap();
    }
    assert_eq!((p.money("gems"), login().taken), (102, 1));

    // A match on the table stays with the player who has it.
    let table = Bench::saved_path(&p.game);
    std::fs::create_dir_all(table.parent().unwrap()).unwrap();
    std::fs::write(&table, "{}").unwrap();
    p.lib.become_player(&p.id, &p.game, Persona::Rich).unwrap();
    assert!(table.exists());
    assert_eq!((p.money("gems"), login().taken), (RICH, 1));
    p.lib.become_player(&p.id, &p.game, Persona::New).unwrap();
    assert_eq!((p.money("gems"), login().taken), (0, 0));
    assert!(!table.exists());
}

#[test]
fn what_makes_no_sense_is_refused() {
    let (_d, a) = author(|v, _| {
        v["progression"] = json!({"currencies": [currency("gems", 0, 0), currency("candy", 0, 0)]});
    });
    let event = |id: &str, more: Value| {
        with(
            json!({"id": id, "name": id, "currencies": ["candy"], "dates": {"from": "2026-12-20", "until": "2026-12-21"}}),
            more,
        )
    };
    let refused = |live: Value| message(edit(&a, |v| v["live"] = live));
    assert!(
        refused(json!({"events": [event("a", json!({})), event("b", json!({}))]}))
            .contains("only follow one event's days")
    );
    let to = |to: &str| json!({"leftover": {"type": "convert", "into": {"to": to, "per": 1, "gives": 1}}});
    assert!(refused(json!({"events": [event("a", to("candy"))]})).contains("a currency that stays"));
    assert!(refused(
        json!({"events": [event("a", json!({"dates": {"from": "2026-12-20", "yearly": true}}))]})
    )
    .contains("every year"));
    assert!(refused(
        json!({"tracks": [{"id": "t", "name": "T", "steps": [{"id": "s", "points": 0}]}]})
    )
    .contains("needs 1 to"));
    assert!(
        refused(json!({"login": {"days": [{"rewards": [{"type": "look", "lookId": "x"}]}]}}))
            .contains("login gift 1")
    );
    // A game without any of it saves as before.
    let plain = serde_json::to_value(setup::get_rules(a.db()).unwrap()).unwrap();
    assert!(plain.get("live").is_none());
}
