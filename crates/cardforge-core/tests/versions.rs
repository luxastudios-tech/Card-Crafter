//! Alternate versions of a card: saving, moving between projects, decks,
//! packs and collections, and what a match shows.

mod support;

use cardforge_core::assets::{self, AssetKind, ImportOptions, ImportOutcome};
use cardforge_core::decks::{self, DeckEntry, DeckInput};
use cardforge_core::engine::{Command, Game, GameDef, MatchSetup, Seat, Viewer};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::packs;
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish;
use cardforge_core::publish::game::DeckMode;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::card_io::{self, CardImportOptions, ConflictPolicy};
use cardforge_core::setup::cards::{self, CardInput, CardQuery};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::studio::{self, FindReplace};
use cardforge_core::setup::versions::{self, CardVersion, CARD_VERSIONS_KEY};
use cardforge_core::setup::{self, demo, templates};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

const SCOUT: &str = "Ember Scout";
const PACK: &str = "6f0a4b1e-2f0e-4c39-9f6a-222222222222";

struct T {
    dir: tempfile::TempDir,
    p: Project,
}

fn new() -> T {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Versions", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    T { dir, p }
}

fn prints(l: &[(&str, u32)]) -> BTreeMap<String, u32> {
    l.iter().map(|(k, n)| (k.to_string(), *n)).collect()
}

fn state(p: &Project) -> State {
    State::load(&p.db().conn()).unwrap()
}

fn card(p: &Project, name: &str) -> Card {
    cards::list(p.db(), &CardQuery::default())
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
}

fn save(p: &Project, c: &Card, list: Value) -> cardforge_core::CoreResult<Card> {
    let mut values = c.values.clone();
    values.insert(CARD_VERSIONS_KEY.into(), list);
    cards::save(
        p,
        CardInput {
            id: Some(c.id.clone()),
            card_type_id: c.card_type_id.clone(),
            name: c.name.clone(),
            values,
            parked: None,
            template_id: Some(c.template_id.clone()),
            layout: Some(c.layout.clone()),
        },
    )
}

impl T {
    fn art(&self) -> String {
        let file = self.dir.path().join("full-art.png");
        std::fs::write(&file, support::PNG).unwrap();
        let opts = ImportOptions {
            allow_duplicate: true,
            ..Default::default()
        };
        match assets::import(&self.p, &file, AssetKind::Artwork, opts).unwrap() {
            ImportOutcome::Imported { asset } => asset.id,
            o => panic!("{o:?}"),
        }
    }

    fn template(&self, name: &str) -> String {
        state(&self.p)
            .templates
            .iter()
            .find(|(i, _)| i.name == name)
            .unwrap()
            .0
            .id
            .clone()
    }

    /// Ember Scout with a full art version: own picture, template and text.
    fn full_art(&self, chance: f64) -> Card {
        save(
            &self.p,
            &card(&self.p, SCOUT),
            json!([{
                "id": "full", "name": "Full art", "templateId": self.template("Spell frame"),
                "values": {"art": self.art(), "text": "Seen at dawn."}, "packChance": chance
            }]),
        )
        .unwrap()
    }
}

fn of(c: &Card) -> Vec<CardVersion> {
    versions::of_values(&c.values)
}

#[test]
fn a_version_keeps_looks_only_and_is_checked() {
    let t = new();
    let scout = card(&t.p, SCOUT);
    let saved = save(
        &t.p,
        &scout,
        json!([{"id": "a", "name": " Promo ", "values": {"text": "Hi", "attack": 99, "gone": 1, "art": null}}]),
    )
    .unwrap();
    let v = &of(&saved)[0];
    assert_eq!(v.name, "Promo");
    assert_eq!(
        v.values.keys().collect::<Vec<_>>(),
        ["text"],
        "rule fields never differ"
    );
    assert_eq!(saved.values["attack"], scout.values["attack"]);

    let bad = |l: Value| save(&t.p, &scout, l).unwrap_err().to_string();
    assert!(bad(json!([{"id": "a", "name": "X", "templateId": "nope"}])).contains("template"));
    assert!(bad(json!([{"id": "a", "name": "X", "values": {"art": "nope"}}])).contains("X"));
    assert!(bad(json!([{"id": "a", "name": ""}])).contains("name"));

    // No versions left: the key goes, and the card is as it always was.
    let none = save(&t.p, &saved, json!([])).unwrap();
    assert!(!none.values.contains_key(CARD_VERSIONS_KEY));
    assert_eq!(none.values, scout.values);
}

#[test]
fn a_versions_template_is_pinned_and_updated_on_its_own() {
    let t = new();
    let c = t.full_art(0.0);
    let tpl = t.template("Spell frame");
    let pinned = of(&c)[0].template_version;
    assert!(pinned.is_some());
    let side = versions::side_id(&c.id, "full");

    let (item, mut data) = state(&t.p)
        .templates
        .iter()
        .find(|(i, _)| i.id == tpl)
        .cloned()
        .unwrap();
    data.width += 1;
    let input = setup::ItemInput {
        id: Some(tpl.clone()),
        name: item.name,
        data: serde_json::to_value(&data).unwrap(),
    };
    setup::save_item(&t.p, SetupKind::Template, input).unwrap();
    let next = templates::publish(&t.p, &tpl, "").unwrap();
    assert!(next > pinned.unwrap());
    assert_eq!(of(&card(&t.p, SCOUT))[0].template_version, pinned);
    // Saving the card again does not move it either.
    let again = save(&t.p, &c, c.values[CARD_VERSIONS_KEY].clone()).unwrap();
    assert_eq!(of(&again)[0].template_version, pinned);

    let preview = templates::update_preview(t.p.db(), &tpl, next).unwrap();
    assert!(preview.cards.iter().any(|x| x.card_id == side));
    templates::apply_version(&t.p, &tpl, next, Some(&[side])).unwrap();
    let after = card(&t.p, SCOUT);
    assert_eq!(of(&after)[0].template_version, Some(next));
    assert_eq!(
        after.template_version, c.template_version,
        "the card itself stays"
    );
    // The template cannot be deleted while only a version uses it.
    let usage = setup::usages(t.p.db(), SetupKind::Template, &tpl).unwrap();
    assert!(format!("{usage:?}").contains("Full art"));
}

#[test]
fn versions_travel_in_card_files_and_find_replace() {
    let t = new();
    t.full_art(5.0);
    // Find and replace reaches a version's texts.
    let fr = FindReplace {
        find: "dawn".into(),
        replace: "dusk".into(),
        match_case: false,
        whole_words: false,
        names: false,
        ids: vec![],
    };
    let done = studio::find_replace(&t.p, &fr, None, true).unwrap();
    assert!(format!("{done:?}").contains("(Full art)"), "{done:?}");
    let c = card(&t.p, SCOUT);
    assert_eq!(of(&c)[0].values["text"], "Seen at dusk.");

    for ext in ["json", "csv"] {
        let file: PathBuf = t.dir.path().join(format!("cards.{ext}"));
        let q = CardQuery::default();
        if ext == "json" {
            card_io::export_json(&t.p, &q, &file).unwrap();
        } else {
            card_io::export_csv(&t.p, &q, &file).unwrap();
        }
        // Back into the same project, as copies.
        let r = card_io::import(
            &t.p,
            &file,
            CardImportOptions {
                on_conflict: ConflictPolicy::Copy,
                commit: true,
            },
        )
        .unwrap();
        assert!(r.problems.is_empty(), "{ext}: {:?}", r.problems);
        let copies: Vec<Card> = cards::list(t.p.db(), &CardQuery::default())
            .unwrap()
            .into_iter()
            .filter(|x| x.name.starts_with(SCOUT) && x.id != c.id)
            .collect();
        assert!(!copies.is_empty());
        for x in &copies {
            assert_eq!(of(x), of(&c), "{ext}");
        }
        cards::trash(
            &t.p,
            &copies.iter().map(|x| x.id.clone()).collect::<Vec<_>>(),
        )
        .unwrap();
    }
}

fn def(p: &Project) -> Arc<GameDef> {
    Arc::new(GameDef::from_state(&state(p)).unwrap())
}

fn start(p: &Project, id: &str, seats: Vec<Seat>) -> Game {
    Game::new(
        def(p),
        MatchSetup {
            board: None,
            format: None,
            seed: 11,
            decks: vec![vec![id.to_string(); 20]; 2],
            first_player: Some(0),
            developer_mode: true,
            seats,
            always_ask: false,
            leaders: vec![],
            secondary: vec![],
            background: Default::default(),
        },
    )
    .unwrap()
}

#[test]
fn a_match_shows_each_copy_as_it_is_and_plays_the_same() {
    let t = new();
    let id = t.full_art(0.0).id;
    let seats = || {
        vec![
            Seat {
                prints: BTreeMap::from([(id.clone(), prints(&[("holo", 1), ("v:full", 2)]))]),
                ..Default::default()
            },
            Seat {
                prints: BTreeMap::from([(id.clone(), prints(&[("v:full", 20)]))]),
                ..Default::default()
            },
        ]
    };
    let g = start(&t.p, &id, seats());
    let plain = start(&t.p, &id, vec![]);
    // The looks change nothing in the match itself.
    let mut same = g.state().clone();
    assert_eq!(same.prints.len(), 23);
    same.prints.clear();
    assert_eq!(&same, plain.state());

    let mine: Vec<&String> = same
        .instances
        .values()
        .filter(|i| i.owner == 0)
        .filter_map(|i| g.state().prints.get(&i.id))
        .collect();
    assert_eq!(mine.len(), 3);
    assert_eq!(mine.iter().filter(|p| **p == "v:full").count(), 2);

    // The other player's hidden cards do not say what they are.
    let v = serde_json::to_string(&g.view(Viewer::Player(0)).unwrap()).unwrap();
    assert!(v.matches("\"print\":\"v:full\"").count() <= 2);
    let all = serde_json::to_value(g.view(Viewer::Developer).unwrap()).unwrap();
    assert!(all.to_string().matches("\"print\":\"v:full\"").count() >= 20);

    // The record brings the same copies back.
    let again = Game::replay(def(&t.p), g.record()).unwrap();
    assert_eq!(again.state(), g.state());
    // A trial copy (computer players, undo) keeps them.
    let mut g2 = g;
    let _ = g2.apply(0, Command::EndTurn);
    assert_eq!(g2.state().prints.len(), 23);
}

#[test]
fn decks_keep_which_copies_are_which() {
    let t = new();
    let id = t.full_art(0.0).id;
    let input = DeckInput {
        name: "Mixed".into(),
        cards: vec![DeckEntry {
            card_id: id.clone(),
            count: 3,
        }],
        prints: BTreeMap::from([
            (id.clone(), prints(&[("holo", 2), ("v:full", 2)])),
            ("someone-else".into(), prints(&[("holo", 1)])),
        ]),
        ..Default::default()
    };
    let d = decks::save(&t.p, input).unwrap();
    // Never more than the deck has, and only its own cards.
    let want = BTreeMap::from([(id.clone(), prints(&[("holo", 2), ("v:full", 1)]))]);
    assert_eq!(d.prints, want);
    assert_eq!(decks::get(t.p.db(), &d.id).unwrap().prints, want);
    let copy = decks::duplicate(&t.p, &d.id).unwrap();
    assert_eq!(copy.prints, want);
    let file = decks::export(&t.p, &d.id).unwrap();
    let back = decks::import(&t.p, &file).unwrap();
    assert_eq!(back.deck.prints, want);
    // A deck without any is stored as before.
    let plain = decks::list(t.p.db())
        .unwrap()
        .into_iter()
        .find(|x| x.prints.is_empty())
        .unwrap();
    assert!(serde_json::to_value(&plain)
        .unwrap()
        .get("prints")
        .is_none());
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

fn publish_game(p: &mut Project) -> PathBuf {
    let mut req = publish::defaults(p).unwrap().request;
    req.version = "1.0.0".into();
    req.deck_mode = DeckMode::Builder;
    req.decks = decks::list(p.db())
        .unwrap()
        .into_iter()
        .map(|d| d.id)
        .collect();
    let key = PublisherKey::generate("Test Studio").unwrap();
    let reg = registry(p);
    publish::player_terms::save(p, "Be kind to each other.").unwrap();
    publish::publish(p, &reg, &sandbox(), &key, &req, None)
        .unwrap()
        .path
}

#[test]
fn players_collect_versions_and_see_each_kind_they_own() {
    let mut t = new();
    let c = t.full_art(30.0);
    let mut rules = setup::get_rules(t.p.db()).unwrap();
    rules.packs.enabled = true;
    rules.packs.collection = CollectionMode::Copies;
    rules.packs.locked_cards = vec![c.id.clone()];
    rules.packs.foils = vec![FoilKind {
        id: "holo".into(),
        name: "Holo".into(),
        weight: 1,
        ..Default::default()
    }];
    rules.packs.packs = vec![CardPack {
        id: PACK.into(),
        name: "Booster".into(),
        cards_per_pack: 30,
        cards: vec![c.id.clone()],
        foil_chance: 30.0,
        ..Default::default()
    }];
    setup::save_rules(&t.p, &rules).unwrap();

    // Versions roll on their own stream: the same seed pulls the same cards.
    let s = state(&t.p);
    let ids = vec![c.id.clone(); 1000];
    let rolled = packs::roll_versions(&s, &ids, 5);
    let n = rolled.iter().flatten().count();
    assert!((230..370).contains(&n), "{n} of 1000 at 30%");
    assert_eq!(packs::roll_versions(&s, &ids, 5), rolled);

    // A premade deck keeps the publisher's copies.
    let premade = decks::list(t.p.db())
        .unwrap()
        .into_iter()
        .find(|d| d.cards.iter().any(|e| e.card_id == c.id))
        .unwrap();
    decks::save(
        &t.p,
        DeckInput {
            format_id: None,
            id: Some(premade.id),
            name: "Showcase".into(),
            description: premade.description,
            cards: premade.cards,
            leader_id: premade.leader_id,
            kind: premade.kind,
            secondary_id: premade.secondary_id,
            prints: BTreeMap::from([(c.id.clone(), prints(&[("v:full", 1)]))]),
        },
    )
    .unwrap();
    let file = publish_game(&mut t.p);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&file, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let mine = card(&project, SCOUT);
    let v = &of(&mine)[0];
    // The version arrived whole: its own picture and template are in the game.
    let st = state(&project);
    assert_eq!(v.id, "full");
    assert!(st.exists(SetupKind::Template, v.template_id.as_ref().unwrap()));
    let asset = v.values["art"].as_str().unwrap();
    assert!(assets::list(&project)
        .unwrap()
        .iter()
        .any(|a| a.id == asset));
    let premade = lib.decks(&g.id, &project).unwrap();
    let premade = premade.iter().find(|d| d.deck.name == "Showcase").unwrap();
    assert_eq!(premade.deck.prints[&mine.id], prints(&[("v:full", 1)]));

    let o = lib.open_pack(&g.id, &project, PACK).unwrap();
    let kinds =
        |f: &dyn Fn(&packs::PulledCard) -> bool| o.cards.iter().filter(|c| f(c)).count() as u32;
    let full = kinds(&|c| c.version.as_deref() == Some("full") && c.foil.is_none());
    let holo = kinds(&|c| c.version.is_none() && c.foil.is_some());
    assert!(full > 0 && holo > 0);
    let status = lib.pack_status(&g.id, &project).unwrap();
    let own = status.cards.iter().find(|x| x.card_id == mine.id).unwrap();
    assert_eq!(own.pulled, 30, "every copy counts, whatever it looks like");
    assert_eq!(own.foils["v:full"], full);
    assert_eq!(own.foils["holo"], holo);

    // The owner's case: a normal, a foil and a full art are all in the deck.
    let entry = |count| {
        vec![DeckEntry {
            card_id: mine.id.clone(),
            count,
        }]
    };
    let deck = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                name: "Three".into(),
                cards: entry(3),
                ..Default::default()
            },
        )
        .unwrap();
    let pick = prints(&[("holo", 1), ("v:full", 1)]);
    let d = lib
        .set_deck_prints(&g.id, &project, &deck.deck.id, &mine.id, Some(&pick))
        .unwrap();
    assert_eq!(d.deck.prints[&mine.id], pick, "one of each, and one normal");
    // Fewer copies keep the choice, as far as it fits.
    let d = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                id: Some(deck.deck.id.clone()),
                name: "Three".into(),
                cards: entry(1),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(d.deck.prints[&mine.id].values().sum::<u32>(), 1);
}

#[test]
fn without_packs_every_version_is_free_to_use() {
    let mut t = new();
    t.full_art(0.0);
    let file = publish_game(&mut t.p);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&file, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let mine = card(&project, SCOUT);
    let deck = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                name: "Free".into(),
                cards: vec![DeckEntry {
                    card_id: mine.id.clone(),
                    count: 2,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    assert!(deck.deck.prints.is_empty(), "plain until chosen");
    let two = prints(&[("v:full", 2)]);
    let d = lib
        .set_deck_prints(&g.id, &project, &deck.deck.id, &mine.id, Some(&two))
        .unwrap();
    assert_eq!(d.deck.prints[&mine.id], two);
    let foil = prints(&[("holo", 1)]);
    assert!(lib
        .set_deck_prints(&g.id, &project, &deck.deck.id, &mine.id, Some(&foil))
        .is_err());
}
