//! Bonus codes, Unlock Packs and decks as rewards, in a published game.

use cardforge_core::codes::{Redeemed, Unlocked};
use cardforge_core::decks::{self, Deck};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish;
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::dates::{day_text, today};
use cardforge_core::setup::goals::Reward;
use cardforge_core::setup::unlocks::plain_code;
use cardforge_core::setup::{self, demo};
use cardforge_core::CoreError;
use serde_json::{json, Value};

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn message<T: std::fmt::Debug>(r: Result<T, CoreError>) -> String {
    match r.unwrap_err() {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

fn edit(p: &Project, f: impl FnOnce(&mut Value)) -> Result<(), CoreError> {
    let mut v = serde_json::to_value(setup::get_rules(p.db()).unwrap()).unwrap();
    f(&mut v);
    setup::save_rules(p, &serde_json::from_value(v).unwrap()).map(|_| ())
}

fn author() -> (tempfile::TempDir, Project, Vec<Deck>) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Five Realms", "Five elements.").unwrap();
    demo::add(&project).unwrap();
    decks::add_demo(&project).unwrap();
    let all = decks::list(project.db()).unwrap();
    (dir, project, all)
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
    let reg: Registry = extensions::discover(
        &[(EffectSource::Project, author.root().join("effects"))],
        &sandbox(),
    );
    publish::publish_trial(author, &reg, &sandbox(), &file).unwrap();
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
    fn redeem(&self, code: &str) -> Result<Redeemed, CoreError> {
        self.lib.redeem_code(&self.id, &self.game, code)
    }
    fn open(&self, pack: &str) -> Result<Unlocked, CoreError> {
        self.lib.open_unlock_pack(&self.id, &self.game, pack)
    }
    fn deck_names(&self) -> Vec<String> {
        let d = self.lib.decks(&self.id, &self.game).unwrap();
        d.into_iter().map(|d| d.deck.name).collect()
    }
    fn gems(&self) -> u64 {
        let p = self.lib.progress(&self.id, &self.game).unwrap();
        p.money.iter().find(|m| m.id == "gem").unwrap().amount
    }
}

fn gems(n: u32) -> Value {
    json!({"type": "currency", "currency": "gem", "amount": n})
}

/// A currency and two looks, for the rewards.
fn goods(v: &mut Value) {
    v["progression"] = json!({
        "currencies": [{"id": "gem", "currency": {"name": "Gems", "starting": 0, "perWin": 0, "perLoss": 0, "perMatch": 0, "minTurns": 0}}],
        "looks": [
            {"id": "red", "name": "Red sleeve", "kind": "sleeve", "color": "#aa0000"},
            {"id": "blue", "name": "Blue sleeve", "kind": "sleeve", "color": "#0000aa"},
        ],
    });
}

#[test]
fn codes_work_once_and_cannot_be_read_in_the_game() {
    let (_dir, mut p, _) = author();
    let day = day_text(today());
    edit(&p, |v| {
        goods(v);
        v["live"] = json!({"codes": [
            {"id": "a", "code": "Winter-26", "message": "Happy holidays!", "rewards": [gems(50)]},
            {"id": "b", "code": "OLDONE", "dates": {"until": "2001-01-01"}, "rewards": [gems(5)]},
            {"id": "c", "code": "SWITCHED", "off": true, "rewards": [gems(5)]},
            {"id": "d", "code": "TODAY", "dates": {"from": day, "until": day}, "rewards": [gems(7)]},
        ]});
    })
    .unwrap();
    let g = play(&mut p);
    // The creator still reads the words; the game has only fingerprints.
    let own = setup::get_rules(p.db()).unwrap().live.codes;
    assert_eq!(
        (own[0].code.as_str(), own[0].digest.as_str()),
        ("Winter-26", "")
    );
    let sent = setup::get_rules(g.game.db()).unwrap().live.codes;
    assert!(sent
        .iter()
        .all(|c| c.code.is_empty() && c.digest.len() == 64));

    assert!(message(g.redeem("WINTER27")).contains("check the spelling"));
    assert!(message(g.redeem("  ")).contains("type in"));
    assert!(message(g.redeem("oldone")).contains("does not work today"));
    assert!(message(g.redeem("switched")).contains("check the spelling"));
    assert!(message(g.redeem("hb.ABCD-EFGH")).contains("does not sell"));
    assert_eq!(g.gems(), 0);
    let got = g.redeem(" winter 26").unwrap();
    assert_eq!(got.message, "Happy holidays!");
    assert_eq!(got.rewards.len(), 1);
    assert_eq!(g.gems(), 50);
    assert!(message(g.redeem("WINTER-26")).contains("already"));
    g.redeem("today").unwrap();
    assert_eq!(g.gems(), 57);
}

#[test]
fn an_unlock_pack_gives_its_deck_currency_and_looks() {
    let (_dir, mut p, all) = author();
    let deck = all.iter().find(|d| d.kind.is_primary()).unwrap().clone();
    let look =
        |id: &str, weight: u32| json!({"weight": weight, "reward": {"type": "look", "lookId": id}});
    edit(&p, |v| {
        goods(v);
        v["live"] = json!({
            "codes": [{"id": "a", "code": "PACKS", "rewards": [
                {"type": "unlockPack", "packId": "start", "count": 1},
                {"type": "unlockPack", "packId": "sleeves", "count": 3},
            ]}],
            "unlockPacks": [
                {"id": "start", "name": "Starter", "rewards": [gems(100), {"type": "deck", "deckId": deck.id}]},
                {"id": "sleeves", "name": "Sleeves", "draws": 1, "chances": [look("red", 1), look("blue", 50)]},
            ],
        });
    })
    .unwrap();
    // Written down for players who cannot look the deck up yet.
    let rules = setup::get_rules(p.db()).unwrap();
    let Reward::Deck {
        name,
        cover_card_id,
        ..
    } = &rules.live.unlock_packs[0].rewards[1]
    else {
        panic!()
    };
    assert_eq!(name, &deck.name);
    assert!(!cover_card_id.is_empty());

    let g = play(&mut p);
    assert!(
        !g.deck_names().contains(&deck.name),
        "locked until it is given"
    );
    assert!(message(g.open("start")).contains("you have no"));
    assert_eq!(g.redeem("packs").unwrap().progress.unlocks["sleeves"], 3);
    let got = g.open("start").unwrap();
    assert_eq!(got.rewards.len(), 2);
    assert!(!got.progress.unlocks.contains_key("start"));
    assert_eq!(g.gems(), 100);
    assert!(g.deck_names().contains(&deck.name));
    assert!(message(g.open("start")).contains("you have no"));

    // Never the same look twice, and a pack with nothing new stays closed.
    let a = g.open("sleeves").unwrap().rewards;
    let b = g.open("sleeves").unwrap().rewards;
    assert_ne!(a, b);
    assert!(message(g.open("sleeves")).contains("stays closed"));
    let left = g.lib.progress(&g.id, &g.game).unwrap();
    assert_eq!(left.unlocks["sleeves"], 1);
    assert_eq!(left.looks.len(), 2);
}

#[test]
fn shops_sell_unlock_packs() {
    let (_dir, mut p, decks) = author();
    let deck = decks[0].id.clone();
    edit(&p, |v| {
        goods(v);
        v["progression"]["currencies"][0]["currency"]["starting"] = json!(30);
        v["live"] = json!({"unlockPacks": [{"id": "box", "name": "Box", "rewards": [gems(5)]}]});
        v["campaigns"] = json!({"shops": [{"id": "stall", "name": "Stall", "items": [
            {"id": "one", "sells": {"type": "unlockPack", "packId": "box", "count": 1}, "price": {"currency": "gem", "amount": 20}},
            {"id": "deck", "sells": {"type": "deck", "deckId": deck}, "price": {"currency": "gem", "amount": 5}},
        ]}]});
    })
    .unwrap();
    let g = play(&mut p);
    let buy = || {
        g.lib
            .single_shop(&g.id, &g.game, "stall", Some("one"), false)
    };
    buy().unwrap();
    assert_eq!(g.gems(), 10);
    g.open("box").unwrap();
    assert_eq!(g.gems(), 15);
    assert!(message(buy()).contains("costs 20"));
    // A deck is bought once, and costs nothing when there is nothing to get.
    let deck = || {
        g.lib
            .single_shop(&g.id, &g.game, "stall", Some("deck"), false)
    };
    deck().unwrap();
    assert!(message(deck()).contains("already have everything"));
    assert_eq!(g.gems(), 10);
}

#[test]
fn what_cannot_work_is_refused() {
    let (_dir, p, _) = author();
    let live = |live: Value| {
        message(edit(&p, |v| {
            goods(v);
            v["live"] = live;
        }))
    };
    assert_eq!(plain_code("win-ter 26"), "WINTER26");
    assert!(live(json!({"codes": [{"id": "a", "code": "x"}]})).contains("3 to 40"));
    assert!(live(json!({"codes": [{"id": "a", "code": "HB.123"}]})).contains("letters and digits"));
    assert!(
        live(json!({"codes": [{"id": "a", "code": "ab-cd"}, {"id": "b", "code": "ABCD"}]}))
            .contains("the same")
    );
    let inside = json!({"type": "unlockPack", "packId": "box", "count": 1});
    assert!(
        live(json!({"unlockPacks": [{"id": "box", "name": "Box", "rewards": [inside]}]}))
            .contains("cannot hold another")
    );
    assert!(
        live(json!({"codes": [{"id": "a", "code": "GOOD", "rewards": [inside]}]}))
            .contains("choose which Unlock Pack")
    );
}
