//! Goods for real money: what a game says about its store, using receipts,
//! and taking goods back when a sale is undone.

use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, game::DeckMode};
use cardforge_core::purchases::{self, tidy_code, Signed, StoreAddress, StoreBook, StoreKeys};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use cardforge_core::{decks, extensions, CoreError};
use serde_json::{json, Value};
use std::path::PathBuf;

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn message<T: std::fmt::Debug>(r: Result<T, CoreError>) -> String {
    match r.unwrap_err() {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

/// Stands in for the receipt service.
struct Service {
    key: PublisherKey,
}

impl Service {
    fn sign(&self, v: Value) -> Signed {
        let content = v.to_string();
        Signed {
            signature: self.key.sign(content.as_bytes()),
            content,
        }
    }
    fn receipt(&self, game: &str, order: &str, item: &str, device: &str) -> Signed {
        self.sign(json!({ "format": "homebrew.receipt", "game": game, "order": order, "item": item, "device": device, "issued": "2026-12-29T00:00:00Z" }))
    }
    fn status(&self, game: &str, device: &str, cancelled: &[&str]) -> Signed {
        self.sign(json!({ "format": "homebrew.status", "game": game, "device": device, "at": "2026-12-29T00:00:00Z", "cancelled": cancelled }))
    }
}

struct Setting {
    _dirs: [tempfile::TempDir; 2],
    author: Project,
    key: PublisherKey,
    service: Service,
    lib: Library,
    game: String,
}

fn paid(id: &str, sells: Value) -> Value {
    json!({ "id": id, "sells": sells, "price": {}, "paid": { "amount": 499, "currency": "USD" } })
}

fn publish_it(
    author: &mut Project,
    key: &PublisherKey,
    version: &str,
    addon: Option<Vec<u8>>,
) -> Result<PathBuf, CoreError> {
    let mut req = publish::defaults(author).unwrap().request;
    req.version = version.into();
    req.deck_mode = DeckMode::Builder;
    let reg = extensions::discover(&[], &sandbox());
    publish::player_terms::save(author, "Be kind to each other.").unwrap();
    publish::publish_with(author, &reg, &sandbox(), key, &req, None, addon).map(|r| r.path)
}

impl Setting {
    fn new() -> Setting {
        let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let mut author = Project::create(dirs[0].path(), "Five Realms", "").unwrap();
        demo::add(&author).unwrap();
        decks::add_demo(&author).unwrap();
        let deck = decks::list(author.db()).unwrap()[0].id.clone();
        let card = State::load(&author.db().conn()).unwrap().cards[0]
            .id
            .clone();
        let mut rules = serde_json::to_value(setup::get_rules(author.db()).unwrap()).unwrap();
        rules["progression"] = json!({
            "currencies": [{ "id": "gems", "currency": { "name": "Gems", "starting": 10 } }],
            "looks": [{ "id": "ember", "name": "Ember sleeves", "kind": "sleeve", "color": "#e8590c" }] });
        let look = json!({ "type": "look", "lookId": "ember" });
        let mut bundle = paid("bundle", look.clone());
        bundle["with"] = json!([{ "type": "currency", "currency": "gems", "amount": 50 }, { "type": "card", "cardId": card, "count": 3 }]);
        bundle["decks"] = json!([deck]);
        rules["campaigns"] = json!({ "shops": [{ "id": "market", "name": "Market", "items": [paid("ember", look), bundle, paid("gems", json!({ "type": "currency", "currency": "gems", "amount": 500 })), paid("crate", json!({ "type": "unlockPack", "packId": "crate", "count": 2 })), paid("deck", json!({ "type": "deck", "deckId": deck }))] }] });
        rules["live"] = json!({ "unlockPacks": [{ "id": "crate", "name": "Gem crate", "look": {}, "rewards": [{ "type": "currency", "currency": "gems", "amount": 5 }] }] });
        setup::save_rules(&author, &serde_json::from_value(rules).unwrap()).unwrap();
        let key = PublisherKey::generate("Test Studio").unwrap();
        let service = Service {
            key: PublisherKey::generate("Store").unwrap(),
        };
        assert!(message(publish_it(&mut author, &key, "1.0.0", None))
            .contains("the store is not set up"));
        purchases::save(
            &author,
            &StoreAddress {
                address: "five-realms-store.example.workers.dev".into(),
                key: service.key.public_key(),
                page: "https://example.itch.io/five-realms?from=game".into(),
            },
        )
        .unwrap();
        assert!(message(publish_it(&mut author, &key, "1.0.0", None))
            .contains("the purchases addon has to be installed"));
        let file = publish_it(&mut author, &key, "1.0.0", Some(b"the addon".to_vec())).unwrap();
        let lib = Library::new(dirs[1].path());
        let game = lib.install(&file, &sandbox()).unwrap().id;
        Setting {
            _dirs: dirs,
            author,
            key,
            service,
            lib,
            game,
        }
    }

    fn open(&self) -> Project {
        self.lib.open(&self.game).unwrap()
    }

    fn gems(&self) -> u64 {
        self.lib.progress(&self.game, &self.open()).unwrap().money[0].amount
    }

    fn looks(&self) -> Vec<String> {
        self.lib.progress(&self.game, &self.open()).unwrap().looks
    }

    fn cards(&self) -> u32 {
        self.lib
            .pulled(&self.game, &self.open())
            .unwrap()
            .values()
            .sum()
    }

    fn take(&self, order: &str, item: &str) -> Result<purchases::Received, CoreError> {
        let device = self.lib.device(&self.game)?;
        self.lib.take_receipt(
            &self.game,
            &self.open(),
            &self.service.receipt(&self.game, order, item, &device),
        )
    }
}

#[test]
fn codes_are_read_however_they_are_typed() {
    let good = Some("HB.ABCD-0123-JKMN-PQRS".to_string());
    for t in [
        "HB.ABCD-0123-JKMN-PQRS",
        " hb.abcd o1 23jkmn pqrs ".replace("o1 23", "0123").as_str(),
        "hb.ABCDOI23JKMNPQRS",
    ] {
        assert_eq!(tidy_code(t), good, "{t}");
    }
    for t in [
        "WINTER26",
        "HB.ABCD",
        "HB.ABCD-0123-JKMN-PQRU",
        "ABCD-0123-JKMN-PQRS",
        "",
    ] {
        assert_eq!(tidy_code(t), None, "{t}");
    }
    assert!(
        cardforge_core::codes::is_purchase_code("hb.oops")
            && !cardforge_core::codes::is_purchase_code("HBO")
            && !cardforge_core::codes::is_purchase_code("é")
    );
}

#[test]
fn a_game_names_its_store_and_carries_the_addon() {
    let s = Setting::new();
    let v = s.lib.store_view(&s.game).unwrap().unwrap();
    assert_eq!(
        (v.host.as_str(), v.seller.as_str(), v.bought.len()),
        ("five-realms-store.example.workers.dev", "Test Studio", 0)
    );
    assert_eq!(v.page, "https://example.itch.io/five-realms?from=game");
    let to = s.lib.package_path(&s.game).unwrap().with_extension("out");
    assert!(s.lib.addon_of(&s.game, &to).unwrap());
    assert_eq!(std::fs::read(&to).unwrap(), b"the addon");
    // Real money is never paid with the game's own.
    let e = s
        .lib
        .single_shop(&s.game, &s.open(), "market", Some("gems"), false);
    assert!(message(e).contains("sold for real money"));
    // Another name for this computer in every game, and the same one later.
    let d = s.lib.device(&s.game).unwrap();
    assert_eq!((d.len(), &d), (32, &s.lib.device(&s.game).unwrap()));
    assert_ne!(d, s.lib.device("other.game").unwrap());
}

#[test]
fn a_receipt_gives_everything_once() {
    let s = Setting::new();
    let got = s.take("o1", "market/bundle").unwrap();
    assert_eq!(
        (got.rewards.len(), got.decks.len(), got.again),
        (3, 1, false)
    );
    let cards = s.cards();
    assert!(cards > 3, "the deck's cards and three more");
    assert_eq!((s.gems(), s.looks()), (60, vec!["ember".to_string()]));

    // The same code again brings back only what lasts.
    let got = s.take("o1", "market/bundle").unwrap();
    assert!(got.again && got.rewards.len() == 1 && got.decks.is_empty());
    assert_eq!((s.gems(), s.cards()), (60, cards));
    // Nobody is sent to pay for what they have, or kept from more of the rest.
    let page = |item| s.lib.page_for(&s.game, &s.open(), item);
    assert!(message(page("market/ember")).contains("already have everything"));
    assert!(message(page("market/deck")).contains("already have everything"));
    assert!(page("market/bundle").is_ok() && page("market/gems").is_ok());
    // Another sale of the same thing counts.
    s.take("o2", "market/gems").unwrap();
    assert_eq!(s.gems(), 560);
    assert_eq!(s.lib.store_view(&s.game).unwrap().unwrap().bought.len(), 2);
}

#[test]
fn only_this_store_this_game_and_this_computer() {
    let s = Setting::new();
    let device = s.lib.device(&s.game).unwrap();
    let p = s.open();
    let take = |r: Signed| message(s.lib.take_receipt(&s.game, &p, &r));
    let other = Service {
        key: PublisherKey::generate("Other").unwrap(),
    };
    assert!(take(other.receipt(&s.game, "o", "market/gems", &device))
        .contains("not from this game's store"));
    let mut changed = s.service.receipt(&s.game, "o", "market/ember", &device);
    changed.content = changed.content.replace("ember", "gems");
    assert!(take(changed).contains("not from this game's store"));
    assert!(
        take(s.service.receipt("other.game", "o", "market/gems", &device)).contains("another game")
    );
    assert!(take(
        s.service
            .receipt(&s.game, "o", "market/gems", "someone else")
    )
    .contains("another computer"));
    assert!(
        take(s.service.receipt(&s.game, "o", "market/gone", &device))
            .contains("look for an update")
    );
    assert!(take(s.service.status(&s.game, &device, &[])).contains("not for this question"));
    drop(p);
    assert_eq!(s.gems(), 10);

    // A purchases file copied from another computer shows nothing.
    s.take("o1", "market/ember").unwrap();
    let id = s._dirs[1].path().join("computer.json");
    std::fs::write(&id, format!(r#"{{"secret":"{}"}}"#, "0".repeat(64))).unwrap();
    assert!(s
        .lib
        .store_view(&s.game)
        .unwrap()
        .unwrap()
        .bought
        .is_empty());
}

#[test]
fn an_undone_sale_takes_its_goods_back() {
    let s = Setting::new();
    s.take("o1", "market/bundle").unwrap();
    s.take("o2", "market/ember").unwrap();
    s.take("o3", "market/gems").unwrap();
    let device = s.lib.device(&s.game).unwrap();
    assert_eq!(s.lib.orders_to_ask(&s.game).unwrap(), ["o1", "o2", "o3"]);
    let status = |list: &[&str]| {
        s.lib.take_status(
            &s.game,
            &s.open(),
            &s.service.status(&s.game, &device, list),
        )
    };

    // Nothing undone: asked once a day.
    assert!(status(&[]).unwrap().is_empty());
    assert!(s.lib.orders_to_ask(&s.game).unwrap().is_empty());

    // The look stays, because another purchase brought it too.
    let gone = status(&["o1", "unknown"]).unwrap();
    assert_eq!((gone.len(), gone[0].order.as_str()), (1, "o1"));
    assert_eq!((s.gems(), s.cards(), s.looks().len()), (510, 0, 1));
    assert!(status(&["o1"]).unwrap().is_empty(), "never twice");
    status(&["o1", "o2"]).unwrap();
    assert!(s.looks().is_empty());

    // Spent currency can't be taken back; it stops at nothing.
    status(&["o1", "o2", "o3"]).unwrap();
    assert_eq!(s.gems(), 10);
    assert!(message(s.take("o3", "market/gems")).contains("cancelled by its seller"));
    let v = s.lib.store_view(&s.game).unwrap().unwrap();
    assert!(v.bought.iter().all(|b| b.cancelled));
}

#[test]
fn unlock_packs_and_decks_can_be_sold_and_undone() {
    let s = Setting::new();
    s.take("o1", "market/crate").unwrap();
    s.take("o2", "market/deck").unwrap();
    assert!(s.cards() > 3);
    let open = || s.lib.open_unlock_pack(&s.game, &s.open(), "crate");
    assert_eq!(open().unwrap().progress.unlocks["crate"], 1);
    let device = s.lib.device(&s.game).unwrap();
    let signed = s.service.status(&s.game, &device, &["o1", "o2"]);
    s.lib.take_status(&s.game, &s.open(), &signed).unwrap();
    assert!(message(open()).contains("you have no"));
    // What came out of the opened one stays.
    assert_eq!((s.cards(), s.gems()), (0, 15));
    let sold = purchases::products(&State::load(&s.author.db().conn()).unwrap());
    let facts: Vec<_> = (sold.iter().map(|p| (p.id.as_str(), p.spends, p.chance))).collect();
    assert_eq!(
        facts,
        [
            ("market/ember", false, false),
            ("market/bundle", true, true),
            ("market/gems", true, true),
            ("market/crate", true, true),
            ("market/deck", true, false)
        ]
    );
}

#[test]
fn the_creators_keys_stay_out_of_the_project_and_can_be_backed_up() {
    let s = Setting::new();
    let here = tempfile::tempdir().unwrap();
    let book = StoreBook::new(here.path());
    let id = s.author.manifest().id.clone();
    let file = here.path().join("backup.json");
    assert!(message(book.back_up(&s.author, &file)).contains("no keys"));
    let keys = StoreKeys {
        key: s.service.key.public_key(),
        secret: "private".into(),
        admin: "admin".into(),
    };
    book.save(&id, &keys).unwrap();
    book.back_up(&s.author, &file).unwrap();
    let project = std::fs::read_to_string(s.author.root().join(purchases::FILE)).unwrap();
    assert!(!project.contains("private"));

    // On another computer, where the project says nothing about it yet.
    let there = tempfile::tempdir().unwrap();
    let other = StoreBook::new(there.path());
    let page = purchases::load(&s.author).unwrap().page;
    purchases::save(
        &s.author,
        &StoreAddress {
            page: page.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    let back = other.restore(&s.author, &file).unwrap();
    assert!(back.ready() && back.page == page && back.key == keys.key);
    assert_eq!(other.load(&id).unwrap(), Some(keys));
    std::fs::write(&file, "{}").unwrap();
    assert!(message(other.restore(&s.author, &file)).contains("not the backup"));
    assert!(other.load("../x").is_err());
}

#[test]
fn purchases_survive_an_update() {
    let mut s = Setting::new();
    s.take("o1", "market/bundle").unwrap();
    let before = s.cards();
    let file = publish_it(&mut s.author, &s.key, "1.1.0", Some(b"the addon".to_vec())).unwrap();
    s.lib.install(&file, &sandbox()).unwrap();
    assert_eq!((s.cards(), s.gems(), s.looks().len()), (before, 60, 1));
    assert_eq!(s.lib.store_view(&s.game).unwrap().unwrap().bought.len(), 1);
}

#[test]
fn the_rules_and_the_store_are_checked() {
    let s = Setting::new();
    let save = |f: &dyn Fn(&mut Value)| {
        let mut r = serde_json::to_value(setup::get_rules(s.author.db()).unwrap()).unwrap();
        f(&mut r["campaigns"]["shops"][0]["items"][0]["paid"]);
        message(setup::save_rules(
            &s.author,
            &serde_json::from_value(r).unwrap(),
        ))
    };
    assert!(save(&|p| p["currency"] = json!("dollars")).contains("three letters"));
    assert!(save(&|p| p["amount"] = json!(0)).contains("can't be zero"));
    assert!(save(&|p| p["page"] = json!("javascript:alert(1)")).contains("codes are sold"));
    let store = |f: &dyn Fn(&mut StoreAddress)| {
        let mut a = purchases::load(&s.author).unwrap();
        f(&mut a);
        message(purchases::save(&s.author, &a))
    };
    assert!(store(&|a| a.address = "http://example.com".into()).contains("https://"));
    assert!(store(&|a| a.key = "nonsense".into()).contains("key is damaged"));
}
