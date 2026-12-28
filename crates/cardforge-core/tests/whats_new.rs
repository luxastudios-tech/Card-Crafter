//! "What's new": what an update of a published game added, changed and
//! removed, for its players and for the creator before publishing.

use cardforge_core::decks;
use cardforge_core::extensions;
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, game::DeckMode, key::PublisherKey};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::cards::CardInput;
use cardforge_core::setup::model::Card;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{cards, demo};
use serde_json::json;
use std::path::PathBuf;

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

struct Author {
    _dir: tempfile::TempDir,
    project: Project,
    key: PublisherKey,
}

impl Author {
    fn new() -> Author {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "Five Realms", "").unwrap();
        demo::add(&project).unwrap();
        decks::add_demo(&project).unwrap();
        Author {
            _dir: dir,
            project,
            key: PublisherKey::generate("Test Studio").unwrap(),
        }
    }

    fn publish(&mut self, version: &str, notes: &str, hide: bool) -> PathBuf {
        let mut req = publish::defaults(&self.project).unwrap().request;
        assert_eq!(req.notes, "", "notes start empty for each version");
        req.version = version.into();
        req.deck_mode = DeckMode::Builder;
        req.notes = notes.into();
        req.hide_changes = hide;
        let reg = extensions::discover(&[], &sandbox());
        publish::player_terms::save(&self.project, "Be kind to each other.").unwrap();
        publish::publish(&mut self.project, &reg, &sandbox(), &self.key, &req, None)
            .unwrap()
            .path
    }

    fn card(&self, name: &str) -> Card {
        card(&self.project, name)
    }

    fn save(&self, c: &Card) {
        cards::save(&self.project, input(c)).unwrap();
    }
}

fn card(p: &Project, name: &str) -> Card {
    State::load(&p.db().conn())
        .unwrap()
        .cards
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no card {name}"))
}

fn input(c: &Card) -> CardInput {
    serde_json::from_value(json!({
        "id": (!c.id.is_empty()).then_some(&c.id), "cardTypeId": c.card_type_id, "name": c.name, "values": c.values,
        "templateId": c.template_id, "layout": c.layout,
    }))
    .unwrap()
}

#[test]
fn players_see_what_every_update_brought() {
    let mut a = Author::new();
    let v1 = a.publish("1.0.0", "Hello!", false);
    assert!(publish::changes_since(&a.project)
        .unwrap()
        .unwrap()
        .is_empty());

    // A game with nothing changed on its cards has nothing to tell.
    let same = a.publish("1.0.1", "", false);

    // Change a number and an ability, add a card and take one out.
    let list = State::load(&a.project.db().conn()).unwrap();
    let ty = |c: &Card| list.card_type(&c.card_type_id).unwrap().clone();
    let ability_field = |c: &Card| {
        ty(c)
            .fields
            .iter()
            .find(|f| f.kind == cardforge_core::setup::model::FieldKind::Abilities)
            .map(|f| f.id.clone())
    };
    let mut strong = list
        .cards
        .iter()
        .find(|c| {
            c.values.get("attack").is_some_and(|v| v.is_i64())
                && ability_field(c)
                    .and_then(|f| c.values.get(&f).cloned())
                    .is_some_and(|v| v.as_array().is_some_and(|x| !x.is_empty()))
        })
        .unwrap()
        .clone();
    let before = strong.values["attack"].as_i64().unwrap();
    strong.values.insert("attack".into(), json!(before + 3));
    let af = ability_field(&strong).unwrap();
    strong.values.get_mut(&af).unwrap()[0]["name"] = json!("Changed name");
    a.save(&strong);
    let mut fresh = a.card(&list.cards[0].name);
    fresh.name = "Frost Fox".into();
    fresh.id.clear();
    cards::save(&a.project, input(&fresh)).unwrap();
    let used: std::collections::HashSet<String> = decks::list(a.project.db())
        .unwrap()
        .into_iter()
        .flat_map(|d| d.cards.into_iter().map(|c| c.card_id).chain(d.leader_id))
        .collect();
    let gone = list
        .cards
        .iter()
        .find(|c| {
            !used.contains(&c.id)
                && c.id != strong.id
                && !serde_json::to_string(&list.cards.iter().map(|x| &x.values).collect::<Vec<_>>())
                    .unwrap()
                    .contains(&c.id)
        })
        .unwrap()
        .clone();
    cards::trash(&a.project, std::slice::from_ref(&gone.id)).unwrap();

    // The creator sees the same before publishing.
    let mine = publish::changes_since(&a.project).unwrap().unwrap();
    assert_eq!(mine.added, [a.card("Frost Fox").id]);
    assert_eq!(mine.removed, std::slice::from_ref(&gone.name));
    assert_eq!(mine.changed.len(), 1);
    assert_eq!(mine.changed[0].card, strong.id);
    let v2 = a.publish("1.1.0", "Foxes everywhere.", false);

    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let view = |lib: &Library, id: &str| lib.changes(id, &lib.open(id).unwrap()).unwrap();
    let g = lib.install(&v1, &sandbox()).unwrap();
    assert_eq!(
        view(&lib, &g.id),
        Default::default(),
        "a new game has no news"
    );
    lib.install(&same, &sandbox()).unwrap();
    assert_eq!(
        view(&lib, &g.id),
        Default::default(),
        "nothing changed on any card"
    );

    lib.install(&v2, &sandbox()).unwrap();
    let p = lib.open(&g.id).unwrap();
    let v = lib.changes(&g.id, &p).unwrap();
    assert!(v.unseen);
    assert_eq!(v.versions.len(), 1);
    let x = &v.versions[0];
    assert_eq!((x.from.as_str(), x.version.as_str()), ("1.0.1", "1.1.0"));
    assert_eq!(x.notes.len(), 1);
    assert_eq!(x.notes[0].text, "Foxes everywhere.");
    assert_eq!(x.cards.added, [card(&p, "Frost Fox").id]);
    assert_eq!(x.cards.removed, std::slice::from_ref(&gone.name));
    assert_eq!(x.cards.changed.len(), 1);
    let c = &x.cards.changed[0];
    let here = card(&p, &strong.name);
    assert_eq!(c.card, here.id);
    let attack = c.changes.iter().find(|f| !f.before.is_empty()).unwrap();
    assert_eq!(
        (attack.before.clone(), attack.after.clone()),
        (before.to_string(), (before + 3).to_string())
    );
    // Abilities come back in this install's own ids.
    let ab = c
        .changes
        .iter()
        .find(|f| !f.abilities_after.is_null())
        .unwrap();
    assert_eq!(ab.abilities_after, here.values[&af]);
    assert_ne!(ab.abilities_before, ab.abilities_after);

    drop(p);
    lib.changes_seen(&g.id).unwrap();
    assert!(!view(&lib, &g.id).unseen);

    // A creator can keep the cards to themselves; the words still show.
    let mut fox = a.card("Frost Fox");
    fox.values.insert("attack".into(), json!(9));
    a.save(&fox);
    let v3 = a.publish("1.2.0", "Something changed…", true);
    lib.install(&v3, &sandbox()).unwrap();
    let v = view(&lib, &g.id);
    assert!(v.unseen);
    assert_eq!(v.versions.len(), 2);
    assert!(v.versions[0].cards.is_empty());

    // Someone who skipped versions reads all the notes at once.
    let other = tempfile::tempdir().unwrap();
    let lib = Library::new(other.path());
    lib.install(&v1, &sandbox()).unwrap();
    lib.install(&v3, &sandbox()).unwrap();
    let v = view(&lib, &g.id);
    let texts: Vec<_> = v.versions[0]
        .notes
        .iter()
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(texts, ["Something changed…", "Foxes everywhere."]);
}
