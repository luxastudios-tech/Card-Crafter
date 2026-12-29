//! Live updates: the folder a creator uploads, and what an installed game
//! accepts from it.

use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, game::DeckMode};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::{self, demo};
use cardforge_core::updates::{self, check_address, LiveSettings, NewsItem, Switch, LIVE_FILE};
use cardforge_core::{decks, extensions, CoreError};
use std::path::{Path, PathBuf};

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn message<T: std::fmt::Debug>(r: Result<T, CoreError>) -> String {
    match r.unwrap_err() {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

struct Author {
    _dir: tempfile::TempDir,
    project: Project,
    key: PublisherKey,
}

const ADDRESS: &str = "https://five-realms.pages.dev/";

impl Author {
    fn new() -> Author {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "Five Realms", "").unwrap();
        demo::add(&project).unwrap();
        decks::add_demo(&project).unwrap();
        let mut rules = serde_json::to_value(setup::get_rules(project.db()).unwrap()).unwrap();
        rules["progression"] = serde_json::json!({ "currencies": [
            { "id": "gems", "currency": { "name": "Gems", "starting": 100 } },
            { "id": "flakes", "currency": { "name": "Flakes", "starting": 30 } }] });
        let title = |id: &str| serde_json::json!({ "id": id, "sells": { "type": "title", "title": id }, "price": { "currency": "gems", "amount": 1 } });
        rules["campaigns"] = serde_json::json!({ "shops": [{ "id": "market", "name": "Market", "items": [title("hat"), title("scarf")] }] });
        rules["live"] = serde_json::json!({ "events": [{ "id": "winter", "name": "Winter Fair",
            "dates": { "from": "2020-01-01", "until": "" }, "currencies": ["flakes"], "items": ["market/scarf"] }] });
        setup::save_rules(&project, &serde_json::from_value(rules).unwrap()).unwrap();
        Author {
            _dir: dir,
            project,
            key: PublisherKey::generate("Test Studio").unwrap(),
        }
    }

    fn save(&self, f: impl FnOnce(&mut LiveSettings)) {
        let mut s = updates::settings(&self.project).unwrap();
        f(&mut s);
        updates::save_settings(&self.project, s).unwrap();
    }

    fn publish(&mut self, version: &str) -> PathBuf {
        let mut req = publish::defaults(&self.project).unwrap().request;
        req.version = version.into();
        req.deck_mode = DeckMode::Builder;
        req.notes = format!("Notes of {version}");
        let reg = extensions::discover(&[], &sandbox());
        publish::player_terms::save(&self.project, "Be kind to each other.").unwrap();
        publish::publish(&mut self.project, &reg, &sandbox(), &self.key, &req, None)
            .unwrap()
            .path
    }

    fn make(&self) -> PathBuf {
        updates::make(&self.project, &self.key).unwrap().folder
    }
}

/// An author with live updates on, and a player who has 1.0.0 and agreed.
fn setting() -> (Author, tempfile::TempDir, Library, String) {
    let mut a = Author::new();
    a.save(|s| {
        s.enabled = true;
        s.address = "five-realms.pages.dev".into();
    });
    let file = a.publish("1.0.0");
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&file, &sandbox()).unwrap();
    assert_eq!(g.live_address.as_deref(), Some(ADDRESS));
    lib.live_allow(&g.id, true).unwrap();
    (a, data, lib, g.id)
}

fn live_bytes(folder: &Path) -> Vec<u8> {
    std::fs::read(folder.join(LIVE_FILE)).unwrap()
}

/// What the Player downloads, part by part.
fn download(lib: &Library, id: &str, folder: &Path) -> Vec<u8> {
    let r = lib.live_release(id).unwrap();
    let mut all = vec![];
    for p in &r.parts {
        let b = std::fs::read(folder.join(&p.file)).unwrap();
        updates::check_part(p, &b).unwrap();
        all.extend(b);
    }
    all
}

#[test]
fn addresses_are_tidied_and_checked() {
    for (typed, kept) in [
        ("five-realms.pages.dev", "https://five-realms.pages.dev/"),
        (" https://A.Example/Game ", "https://a.example/Game/"),
        (
            "https://a.example/g/index.html?x=1#y",
            "https://a.example/g/",
        ),
        ("https://a.example/homebrew-live.json", "https://a.example/"),
        ("https://a.example:8443", "https://a.example:8443/"),
    ] {
        assert_eq!(check_address(typed).as_deref(), Ok(kept), "{typed}");
        assert_eq!(check_address(kept).as_deref(), Ok(kept), "{kept}");
    }
    for bad in [
        "",
        "http://a.example",
        "file:///etc/passwd",
        "https://",
        "https://me:secret@a.example",
        "https://a.example/../x",
        "my site.example",
        "localhost.",
        "mysite",
    ] {
        assert!(check_address(bad).is_err(), "{bad}");
    }
}

#[test]
fn an_update_reaches_an_installed_game() {
    let (mut a, _data, lib, id) = setting();
    // The same version is online: nothing to do.
    let folder = a.make();
    lib.live_found(&id, &live_bytes(&folder)).unwrap();
    assert_eq!(lib.live(&id).unwrap().unwrap().update, None);
    assert!(message(lib.live_release(&id)).contains("newest"));

    a.publish("1.1.0");
    assert!(!updates::screen(&a.project).unwrap().up_to_date);
    let folder = a.make();
    assert!(updates::screen(&a.project).unwrap().up_to_date);
    for f in ["index.html", LIVE_FILE] {
        assert!(folder.join(f).is_file(), "{f}");
    }
    let how = std::fs::read_to_string(folder.parent().unwrap().join("HOW TO UPLOAD.txt")).unwrap();
    assert!(how.contains("\r\n") && !how.contains("\r\r"));
    lib.live_found(&id, &live_bytes(&folder)).unwrap();
    let offer = lib.live(&id).unwrap().unwrap().update.unwrap();
    assert_eq!(offer.version, "1.1.0");
    assert_eq!(offer.notes, "Notes of 1.1.0");
    assert!(!offer.needs_newer_player);

    let bytes = download(&lib, &id, &folder);
    let r = lib.live_release(&id).unwrap();
    let mut wrong = bytes.clone();
    let n = wrong.len() / 2;
    wrong[n] ^= 1;
    assert!(updates::check_part(&r.parts[0], &wrong).is_err());
    assert!(lib.live_install(&id, &r, &wrong, &sandbox()).is_err());
    assert_eq!(lib.get(&id).unwrap().version, "1.0.0");
    let g = lib.live_install(&id, &r, &bytes, &sandbox()).unwrap();
    assert_eq!(g.version, "1.1.0");
    // The answer and the address outlive the update.
    let live = lib.live(&id).unwrap().unwrap();
    assert_eq!((live.allowed, live.update), (Some(true), None));
}

#[test]
fn only_the_publishers_own_newest_file_counts() {
    let (mut a, _data, lib, id) = setting();
    let old = live_bytes(&a.make());
    a.publish("1.1.0");
    let new = live_bytes(&a.make());
    lib.live_found(&id, &new).unwrap();
    assert!(message(lib.live_found(&id, &old)).contains("older"));

    let text = String::from_utf8(new.clone()).unwrap();
    let changed = text.replace("1.1.0", "9.9.9");
    assert_ne!(text, changed);
    assert!(message(lib.live_found(&id, changed.as_bytes())).contains("changed after"));
    assert!(message(lib.live_found(&id, b"<html>not found</html>")).contains("not an update"));
    // Signed by someone else, under their own key or the publisher's name.
    let other = PublisherKey::generate("Someone").unwrap();
    let foreign = text.replace(&a.key.public_key(), &other.public_key());
    assert!(message(lib.live_found(&id, foreign.as_bytes())).contains("different publisher"));
    assert!(message(updates::open_live_file(
        &new,
        "a.other",
        &a.key.public_key()
    ))
    .contains("different game"));
    // None of it changed what is known.
    let offer = lib.live(&id).unwrap().unwrap().update.unwrap();
    assert_eq!(offer.version, "1.1.0");
}

#[test]
fn nothing_is_looked_up_without_the_players_yes() {
    let (_a, _data, lib, id) = setting();
    assert_eq!(lib.live_address(&id).unwrap(), ADDRESS);
    lib.live_allow(&id, false).unwrap();
    assert!(message(lib.live_address(&id)).contains("may not look online"));

    let mut quiet = Author::new();
    let file = quiet.publish("1.0.0");
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&file, &sandbox()).unwrap();
    assert_eq!(lib.live(&g.id).unwrap(), None);
    assert!(lib.live_address(&g.id).is_err());
    // Its creator is told why no files can be made.
    assert!(message(updates::make(&quiet.project, &quiet.key)).contains("switched off"));
    quiet.save(|s| {
        s.enabled = true;
        s.address = ADDRESS.into();
    });
    let blocked = updates::screen(&quiet.project).unwrap().blocked.unwrap();
    assert!(blocked.contains("before live updates were on"), "{blocked}");
}

#[test]
fn switches_change_days_and_can_be_taken_back() {
    let (a, _data, lib, id) = setting();
    let project = lib.open(&id).unwrap();
    let published = setup::get_rules(project.db()).unwrap();
    assert!(!lib.live_apply(&id, &project).unwrap());

    a.save(|s| {
        s.switches.events.insert("winter".into(), Switch::Off);
        s.switches
            .events
            .insert("not-in-this-version".into(), Switch::Off);
        s.switches.items.insert("market/hat".into(), Switch::Off);
    });
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    assert!(lib.live_apply(&id, &project).unwrap());
    assert!(!lib.live_apply(&id, &project).unwrap());
    let r = setup::get_rules(project.db()).unwrap();
    assert!(!r.live.events[0].dates.now());
    let items = &r.campaigns.shops[0].items;
    assert!(!items[0].dates.now(), "the hat is switched off");
    assert!(!items[1].dates.now(), "the scarf follows its event");
    assert!(!r.progression.currencies[1].dates.now());

    a.save(|s| {
        s.switches.events.insert(
            "winter".into(),
            Switch::On {
                from: String::new(),
                until: "2999-01-01".into(),
            },
        );
        s.switches.items.clear();
    });
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    assert!(lib.live_apply(&id, &project).unwrap());
    let r = setup::get_rules(project.db()).unwrap();
    assert!(r.live.events[0].dates.now());
    assert!(r.campaigns.shops[0].items.iter().all(|i| i.dates.now()));

    // A player who says no gets the game as it was published.
    lib.live_allow(&id, false).unwrap();
    assert!(lib.live_apply(&id, &project).unwrap());
    assert_eq!(setup::get_rules(project.db()).unwrap(), published);
}

#[test]
fn news_is_told_once() {
    let (a, _data, lib, id) = setting();
    a.save(|s| {
        s.news.push(NewsItem {
            title: " Hello ".into(),
            ..NewsItem::default()
        })
    });
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    let news = |unread| {
        let n = lib.live(&id).unwrap().unwrap().news;
        assert_eq!((n.len(), n[0].unread), (1, unread));
        assert_eq!(n[0].item.title, "Hello");
    };
    news(true);
    lib.live_news_read(&id).unwrap();
    news(false);
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    news(false);

    let mut s = updates::settings(&a.project).unwrap();
    s.news.push(NewsItem::default());
    assert!(message(updates::save_settings(&a.project, s)).contains("title"));
}

#[test]
fn online_matches_can_need_the_newest_version_and_a_whole_copy() {
    let (mut a, data, lib, id) = setting();
    // Nothing was looked up yet, so nothing is asked for.
    assert!(!lib.live_checks_again(&id).unwrap());
    a.save(|s| s.checks.again = false);
    a.publish("1.1.0");
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    lib.live_ready_for_match(&id).unwrap();

    a.save(|s| s.checks.newest_only = true);
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    assert!(message(lib.live_ready_for_match(&id)).contains("1.1.0"));

    a.save(|s| {
        s.checks.newest_only = false;
        s.checks.again = true;
    });
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    assert!(lib.live_checks_again(&id).unwrap());
    lib.live_ready_for_match(&id).unwrap();
    let file = data.path().join("games").join(&id).join("game.cfgame");
    let mut b = std::fs::read(&file).unwrap();
    let n = b.len() / 2;
    b[n] ^= 1;
    std::fs::write(&file, b).unwrap();
    assert!(message(lib.live_ready_for_match(&id)).contains("damaged"));
    // Whoever said no plays on as before.
    lib.live_allow(&id, false).unwrap();
    lib.live_ready_for_match(&id).unwrap();
}

#[test]
fn a_new_address_needs_a_new_version() {
    let (mut a, _data, _lib, _id) = setting();
    a.save(|s| s.address = "https://other.example".into());
    assert!(message(updates::make(&a.project, &a.key)).contains("earlier web address"));
    a.publish("1.1.0");
    a.make();
    let other = PublisherKey::generate("Someone").unwrap();
    assert!(message(updates::make(&a.project, &other)).contains("different publisher key"));
    assert!(message(updates::make_starter(&a.project)).contains("already made"));
}

#[test]
fn a_starter_folder_opens_a_site_before_the_first_publish() {
    let a = Author::new();
    let folder = updates::make_starter(&a.project).unwrap();
    let html = std::fs::read_to_string(folder.join("index.html")).unwrap();
    assert!(html.contains("Five Realms"));
}

#[test]
fn what_is_switched_off_is_not_sold_another_way() {
    let mut a = Author::new();
    let deck = decks::list(a.project.db()).unwrap()[0].clone();
    let mut rules = serde_json::to_value(setup::get_rules(a.project.db()).unwrap()).unwrap();
    let look = |id: &str| serde_json::json!({ "id": id, "name": id, "kind": "sleeve", "price": { "currency": "gems", "amount": 1 } });
    rules["progression"]["looks"] = serde_json::json!([look("ember"), look("tide"), look("dusk")]);
    let items = rules["campaigns"]["shops"][0]["items"]
        .as_array_mut()
        .unwrap();
    for l in ["ember", "tide"] {
        items.push(serde_json::json!({ "id": l, "sells": { "type": "look", "lookId": l }, "price": { "currency": "gems", "amount": 1 } }));
    }
    rules["packs"] = serde_json::json!({ "enabled": true,
        "packs": [{ "id": "den", "name": "Den", "price": 10 }],
        "shop": { "enabled": true, "currency": { "name": "Coins", "starting": 500 }, "decks": [{ "deckId": deck.id, "price": 5 }] } });
    setup::save_rules(&a.project, &serde_json::from_value(rules).unwrap()).unwrap();
    a.save(|s| {
        s.enabled = true;
        s.address = ADDRESS.into();
        s.switches.items.insert("market/ember".into(), Switch::Off);
        s.switches.looks.insert("dusk".into(), Switch::Off);
        s.switches.packs.insert("den".into(), Switch::Off);
        s.switches.decks.insert(deck.id.clone(), Switch::Off);
    });
    let file = a.publish("1.0.0");
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let id = lib.install(&file, &sandbox()).unwrap().id;
    lib.live_allow(&id, true).unwrap();
    let project = lib.open(&id).unwrap();
    let there = setup::get_rules(project.db()).unwrap().packs.shop.decks[0].clone();
    assert_ne!(
        there.deck_id, deck.id,
        "installed decks get ids of their own"
    );
    assert!(there.dates.now());
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    assert!(lib.live_apply(&id, &project).unwrap());

    let r = setup::get_rules(project.db()).unwrap();
    let sold = |id: &str| r.progression.look(id).unwrap().price.is_some();
    assert!(!sold("ember") && sold("tide") && !sold("dusk"));
    assert!(!r.packs.packs[0].dates.now());
    assert!(!r.packs.shop.decks[0].dates.now());
    assert!(message(lib.buy_look(&id, &project, "ember")).contains("not for sale"));
    lib.buy_look(&id, &project, "tide").unwrap();
}

#[test]
fn switching_updates_off_reaches_the_copies_players_have() {
    let (mut a, _data, lib, id) = setting();
    a.save(|s| {
        s.news.push(NewsItem {
            title: "Hello".into(),
            ..NewsItem::default()
        });
        s.switches.items.insert("market/hat".into(), Switch::Off);
    });
    let project = lib.open(&id).unwrap();
    let published = setup::get_rules(project.db()).unwrap();
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    lib.live_news_read(&id).unwrap();
    assert!(lib.live_apply(&id, &project).unwrap());
    assert!(lib.live(&id).unwrap().unwrap().checks.at_start);

    a.save(|s| s.enabled = false);
    let s = updates::screen(&a.project).unwrap();
    assert_eq!((s.up_to_date, s.blocked), (false, None), "one more upload");
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    assert!(updates::screen(&a.project).unwrap().up_to_date);
    let v = lib.live(&id).unwrap().unwrap();
    assert!(v.news.is_empty() && v.checks.is_default());
    assert!(lib.live_apply(&id, &project).unwrap());
    assert_eq!(setup::get_rules(project.db()).unwrap(), published);

    // A version made meanwhile has no address, and can still be sent.
    let file = a.publish("1.1.0");
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    let offer = lib.live(&id).unwrap().unwrap().update.unwrap();
    assert_eq!(offer.version, "1.1.0");
    drop(project);
    lib.install(&file, &sandbox()).unwrap();
    assert_eq!(lib.live(&id).unwrap(), None);
}

#[test]
fn news_that_was_read_stays_read_when_updates_are_back() {
    let (a, _data, lib, id) = setting();
    a.save(|s| {
        s.news.push(NewsItem {
            title: "Hello".into(),
            ..NewsItem::default()
        })
    });
    lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    lib.live_news_read(&id).unwrap();
    for on in [false, true] {
        a.save(|s| s.enabled = on);
        lib.live_found(&id, &live_bytes(&a.make())).unwrap();
    }
    let news = lib.live(&id).unwrap().unwrap().news;
    assert_eq!((news.len(), news[0].unread), (1, false));
}

#[test]
fn the_files_can_go_into_the_folder_of_a_site() {
    let (mut a, _data, lib, id) = setting();
    let repo = tempfile::tempdir().unwrap();
    let site = repo.path().join("updates");
    std::fs::create_dir(&site).unwrap();
    let find = |address| updates::site_folder(repo.path(), address);
    assert_eq!(find("https://a.example/updates/"), repo.path());
    std::fs::create_dir(repo.path().join(".git")).unwrap();
    assert_eq!(find("https://a.example/updates/"), site);
    assert_eq!(find("https://a.example/"), repo.path());
    assert_eq!(find("https://a.example/other/"), repo.path());

    std::fs::write(site.join("index.html"), "my own page").unwrap();
    std::fs::write(site.join("mine.bin"), "my own file").unwrap();
    assert!(message(updates::copy_to_site(&a.project, &site)).contains("make the update files"));
    a.make();
    updates::copy_to_site(&a.project, &site).unwrap();
    a.publish("1.1.0");
    a.make();
    updates::copy_to_site(&a.project, &site).unwrap();
    lib.live_found(&id, &live_bytes(&site)).unwrap();
    let r = lib.live_release(&id).unwrap();
    updates::check_release(&r, &download(&lib, &id, &site)).unwrap();
    let mut names: Vec<String> = std::fs::read_dir(&site)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let part = r.parts[0].file.clone();
    assert_eq!(names, [&part, LIVE_FILE, "index.html", "mine.bin"]);
    let page = std::fs::read_to_string(site.join("index.html")).unwrap();
    assert_eq!(page, "my own page");

    let inside = updates::folder(&a.project).join(updates::UPLOAD_FOLDER);
    assert!(message(updates::copy_to_site(&a.project, &inside)).contains("not one inside"));
    let mut b = Author::new();
    b.save(|s| {
        s.enabled = true;
        s.address = ADDRESS.into();
    });
    let mut req = publish::defaults(&b.project).unwrap().request;
    req.game_id = "someone.other-realms".into();
    req.deck_mode = DeckMode::Builder;
    publish::player_terms::save(&b.project, "Be kind to each other.").unwrap();
    let reg = extensions::discover(&[], &sandbox());
    publish::publish(&mut b.project, &reg, &sandbox(), &b.key, &req, None).unwrap();
    b.make();
    assert!(message(updates::copy_to_site(&b.project, &site)).contains("another game"));
}
