//! Publishing a signed `.cfgame` and opening it again (Phase 7, milestone 4).

use cardforge_core::engine::{Game, GameDef, MatchSetup};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::project::Project;
use cardforge_core::publish::game::{self, DeckMode, GameManifest, SignatureFile};
use cardforge_core::publish::key::{KeyStore, PublisherKey};
use cardforge_core::publish::{self, PublishRequest};
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, cards, demo};
use cardforge_core::{decks, CoreError};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

fn sandbox() -> Sandbox {
    Sandbox::new(LuaLimits::default()).unwrap()
}

fn registry(p: &Project) -> Registry {
    extensions::discover(
        &[(EffectSource::Project, p.root().join("effects"))],
        &sandbox(),
    )
}

fn demo_project(d: &Path) -> Project {
    let p = Project::create(d, "Five Realms", "A game of five elements.").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    p
}

fn request(p: &Project) -> PublishRequest {
    let mut r = publish::defaults(p).unwrap().request;
    r.decks = decks::list(p.db())
        .unwrap()
        .into_iter()
        .take(2)
        .map(|d| d.id)
        .collect();
    r
}

fn message(e: CoreError) -> String {
    match e {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

/// Replace every id in `v` with a label that is the same in both projects,
/// so two projects with different ids can be compared.
fn normalize(v: &mut Value, labels: &HashMap<String, String>) {
    match v {
        Value::String(s) => {
            if let Some(l) = labels.get(s.as_str()) {
                *s = l.clone();
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| normalize(x, labels)),
        Value::Object(o) => {
            let old = std::mem::take(o);
            for (k, mut x) in old {
                normalize(&mut x, labels);
                o.insert(labels.get(&k).cloned().unwrap_or(k), x);
            }
        }
        _ => {}
    }
}

/// The whole game as plain data: rules, every setup item and every card,
/// with ids replaced by names (assets by their content hash).
fn game_data(p: &Project) -> Value {
    let conn = p.db().conn();
    let mut labels = HashMap::new();
    for k in SetupKind::ALL {
        for i in setup::list_items(&conn, k).unwrap() {
            labels.insert(i.id.clone(), format!("{}:{}", k.label(), i.name));
        }
    }
    let state = State::load(&conn).unwrap();
    for c in &state.cards {
        labels.insert(c.id.clone(), format!("card:{}", c.name));
    }
    let mut st = conn.prepare("SELECT id, sha256 FROM assets").unwrap();
    for r in st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .unwrap()
    {
        let (id, sha) = r.unwrap();
        labels.insert(id, format!("asset:{sha}"));
    }
    let mut items = BTreeMap::new();
    for k in SetupKind::ALL {
        for i in setup::list_items(&conn, k).unwrap() {
            let mut data = i.data.clone();
            normalize(&mut data, &labels);
            items.insert(format!("{}:{}", k.label(), i.name), data);
        }
    }
    let mut card_data = BTreeMap::new();
    for c in state.cards.iter().filter(|c| c.deleted_at.is_none()) {
        let mut v = json!({
            "type": c.card_type_id,
            "values": c.values,
            "template": c.template_id,
            "layout": c.layout,
        });
        normalize(&mut v, &labels);
        card_data.insert(c.name.clone(), v);
    }
    drop(st);
    drop(conn);
    let mut rules = serde_json::to_value(setup::get_rules(p.db()).unwrap()).unwrap();
    normalize(&mut rules, &labels);
    json!({ "rules": rules, "items": items, "cards": card_data })
}

/// The files of a zip, in order.
fn unzip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut b = vec![];
            f.read_to_end(&mut b).unwrap();
            (f.name().unwrap().to_string(), b)
        })
        .collect()
}

fn rezip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        for (n, b) in files {
            z.start_file(n.as_str(), zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }
    buf.into_inner()
}

fn edit(bytes: &[u8], name: &str, f: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut files = unzip(bytes);
    let e = files.iter_mut().find(|(n, _)| n == name).unwrap();
    f(&mut e.1);
    rezip(&files)
}

/// Sign an edited manifest with `key`, as someone else would.
fn resign(bytes: &[u8], key: &PublisherKey, f: impl FnOnce(&mut GameManifest)) -> Vec<u8> {
    let mut files = unzip(bytes);
    let mut m: GameManifest =
        serde_json::from_slice(&files.iter().find(|(n, _)| n == "game.json").unwrap().1).unwrap();
    f(&mut m);
    m.publisher.public_key = key.public_key();
    let raw = serde_json::to_vec_pretty(&m).unwrap();
    let sig = SignatureFile {
        algorithm: "ed25519".into(),
        public_key: key.public_key(),
        signature: key.sign(&raw),
    };
    for (n, b) in files.iter_mut() {
        if n == "game.json" {
            *b = raw.clone();
        } else if n == "game.sig" {
            *b = serde_json::to_vec(&sig).unwrap();
        }
    }
    rezip(&files)
}

struct Published {
    _dir: tempfile::TempDir,
    project: Project,
    key: PublisherKey,
    path: std::path::PathBuf,
    bytes: Vec<u8>,
}

fn published() -> Published {
    let dir = tempfile::tempdir().unwrap();
    let mut project = demo_project(dir.path());
    // A card with its own layout adjustment, to check card faces travel.
    let fireball = State::load(&project.db().conn())
        .unwrap()
        .cards
        .into_iter()
        .find(|c| c.name == "Fireball")
        .unwrap();
    let mut layout = serde_json::Map::new();
    layout.insert(
        "name".into(),
        json!({ "fontSize": 30.0, "text": "FIREBALL!" }),
    );
    cards::save(
        &project,
        cards::CardInput {
            id: Some(fireball.id.clone()),
            card_type_id: fireball.card_type_id.clone(),
            name: fireball.name.clone(),
            values: fireball.values.clone(),
            parked: None,
            template_id: None,
            layout: Some(layout),
        },
    )
    .unwrap();

    let store = KeyStore::new(&dir.path().join("config"));
    let key = store.create("Test Studio").unwrap();
    let reg = registry(&project);
    let req = request(&project);
    publish::player_terms::save(&project, "Be kind to each other.").unwrap();
    let res = publish::publish(&mut project, &reg, &sandbox(), &key, &req, None).unwrap();
    assert!(res.path.ends_with("exports/five-realms-1.0.0.cfgame"));
    let bytes = std::fs::read(&res.path).unwrap();
    Published {
        _dir: dir,
        project,
        key,
        path: res.path,
        bytes,
    }
}

#[test]
fn a_published_game_reopens_with_identical_rules_and_card_faces() {
    let p = published();
    let g = game::read(&p.path).unwrap();
    assert_eq!(g.manifest.name, "Five Realms");
    assert_eq!(g.manifest.version, "1.0.0");
    assert_eq!(g.manifest.publisher.name, "Test Studio");
    assert_eq!(g.manifest.publisher.public_key, p.key.public_key());
    assert_eq!(g.decks.len(), 2);
    assert!(g.package_hash.starts_with("sha256:"));
    // Reading the same bytes again gives the same package hash.
    assert_eq!(
        game::read_bytes(&p.bytes).unwrap().package_hash,
        g.package_hash
    );

    let target = tempfile::tempdir().unwrap();
    let installed = publish::install_game(&g, target.path(), &sandbox()).unwrap();
    let (a, b) = (game_data(&installed.project), game_data(&p.project));
    if a != b {
        let dir = std::env::temp_dir();
        let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap();
        std::fs::write(dir.join("publish-installed.json"), pretty(&a)).unwrap();
        std::fs::write(dir.join("publish-source.json"), pretty(&b)).unwrap();
        panic!(
            "the reopened game differs; compare publish-source.json and publish-installed.json in {}",
            dir.display()
        );
    }

    // The premade decks hold the same cards.
    assert_eq!(installed.decks.len(), 2);
    let names = |proj: &Project, id: &str| -> Vec<(String, u32)> {
        let d = decks::get(proj.db(), id).unwrap();
        let mut v: Vec<(String, u32)> = d
            .cards
            .iter()
            .map(|e| (cards::get(proj.db(), &e.card_id).unwrap().name, e.count))
            .collect();
        v.sort();
        v
    };
    let req = request(&p.project);
    for (src, dst) in req.decks.iter().zip(&installed.decks) {
        assert_eq!(names(&p.project, src), names(&installed.project, dst));
        assert!(decks::check_deck(&installed.project, dst).unwrap().valid);
    }

    // And a match can start from them.
    let state = State::load(&installed.project.db().conn()).unwrap();
    let def = Arc::new(GameDef::from_state(&state).unwrap());
    let deck = |id: &str| decks::get(installed.project.db(), id).unwrap().card_ids();
    // Premade decks keep their leaders (the demo game has a leader rule).
    assert!(installed
        .decks
        .iter()
        .all(|id| decks::get(installed.project.db(), id)
            .unwrap()
            .leader_id
            .is_some()));
    let game = Game::new(
        def,
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 3,
            decks: vec![deck(&installed.decks[0]), deck(&installed.decks[1])],
            first_player: Some(0),
            developer_mode: false,
            seats: vec![],
            always_ask: false,
            leaders: installed
                .decks
                .iter()
                .take(2)
                .map(|id| decks::get(installed.project.db(), id).unwrap().leader_id)
                .collect(),
            background: Default::default(),
        },
    );
    assert!(game.is_ok(), "{:?}", game.err());
}

#[test]
fn a_changed_byte_is_refused() {
    let p = published();
    // A deck list changed after publishing.
    let bad = edit(&p.bytes, "content/decks.json", |b| {
        let s = String::from_utf8(b.clone())
            .unwrap()
            .replacen("\"count\": 2", "\"count\": 3", 1);
        *b = s.into_bytes();
    });
    let e = message(game::read_bytes(&bad).unwrap_err());
    assert!(e.contains(game::MODIFIED), "{e}");

    // One byte flipped inside the game content.
    let bad = edit(&p.bytes, "content/game.cfaddon", |b| {
        let i = b.len() / 2;
        b[i] ^= 1;
    });
    assert!(message(game::read_bytes(&bad).unwrap_err()).contains(game::MODIFIED));

    // The manifest itself edited (a new name) without the key.
    let bad = edit(&p.bytes, "game.json", |b| {
        let s = String::from_utf8(b.clone())
            .unwrap()
            .replace("Five Realms", "My Realms");
        *b = s.into_bytes();
    });
    let e = message(game::read_bytes(&bad).unwrap_err());
    assert!(e.contains("signature does not match"), "{e}");

    // The signature removed.
    let files: Vec<_> = unzip(&p.bytes)
        .into_iter()
        .filter(|(n, _)| n != "game.sig")
        .collect();
    assert!(message(game::read_bytes(&rezip(&files)).unwrap_err()).contains("not signed"));

    // An extra file added.
    let mut files = unzip(&p.bytes);
    files.push(("run.exe".into(), b"MZ".to_vec()));
    assert!(message(game::read_bytes(&rezip(&files)).unwrap_err()).contains("not part of"));
}

#[test]
fn a_different_key_cannot_pass_as_the_publisher_or_update_the_game() {
    let p = published();
    let original = game::read_bytes(&p.bytes).unwrap().manifest;
    let thief = PublisherKey::generate("Someone Else").unwrap();

    // Claiming the original publisher's key with another key's signature.
    let mut files = unzip(&p.bytes);
    let raw = files
        .iter()
        .find(|(n, _)| n == "game.json")
        .unwrap()
        .1
        .clone();
    for (n, b) in files.iter_mut() {
        if n == "game.sig" {
            *b = serde_json::to_vec(&SignatureFile {
                algorithm: "ed25519".into(),
                public_key: original.publisher.public_key.clone(),
                signature: thief.sign(&raw),
            })
            .unwrap();
        }
    }
    let e = message(game::read_bytes(&rezip(&files)).unwrap_err());
    assert!(e.contains("signature does not match"), "{e}");

    // A copy re-signed under another key is a valid package on its own...
    let copy = resign(&p.bytes, &thief, |m| m.version = "1.1.0".into());
    let e = message(game::read_bytes(&copy).unwrap_err());
    // ...except its content still says 1.0.0, so the version edit is caught.
    assert!(e.contains("does not match game.json"), "{e}");
    let copy = resign(&p.bytes, &thief, |_| {});
    let copy = game::read_bytes(&copy).unwrap();
    // ...but it can never update the original game.
    let mut newer = copy.manifest.clone();
    newer.version = "2.0.0".into();
    let e = message(publish::check_update(&original, &newer).unwrap_err());
    assert!(e.contains("different publisher"), "{e}");

    // The real publisher can, with a newer version only.
    let mut update = original.clone();
    update.version = "1.0.1".into();
    publish::check_update(&original, &update).unwrap();
    let e = message(publish::check_update(&update, &original).unwrap_err());
    assert!(e.contains("not newer"), "{e}");
}

#[test]
fn a_newer_format_asks_for_a_newer_cardforge() {
    let p = published();
    let k = &p.key;
    for (what, f) in [
        (
            "game format",
            Box::new(|m: &mut GameManifest| m.format_version = 99)
                as Box<dyn Fn(&mut GameManifest)>,
        ),
        (
            "rules engine",
            Box::new(|m: &mut GameManifest| m.compatibility.engine_rules_version = 99),
        ),
        (
            "version 99.0.0",
            Box::new(|m: &mut GameManifest| m.compatibility.min_app_version = "99.0.0".into()),
        ),
        (
            "content format",
            Box::new(|m: &mut GameManifest| m.compatibility.content_format = 99),
        ),
    ] {
        let bytes = resign(&p.bytes, k, |m| f(m));
        let e = message(game::read_bytes(&bytes).unwrap_err());
        assert!(
            e.contains("newer Homebrew") && e.contains(what),
            "{what}: {e}"
        );
    }
    let e = message(game::read_bytes(b"not a zip").unwrap_err());
    assert!(e.contains("not a Homebrew game"), "{e}");
}

#[test]
fn checks_block_a_publish_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = demo_project(dir.path());
    let key = PublisherKey::generate("Me").unwrap();
    let reg = registry(&project);

    // A game needs terms for its players.
    let check = publish::check(&project, &reg, None, &request(&project)).unwrap();
    assert_eq!(check.errors.len(), 1, "{:?}", check.errors);
    assert!(check.errors[0].contains("no terms for its players"));
    let r = request(&project);
    assert!(publish::publish(&mut project, &reg, &sandbox(), &key, &r, None).is_err());
    publish::player_terms::save(&project, "Be kind to each other.").unwrap();

    let check = publish::check(&project, &reg, None, &request(&project)).unwrap();
    assert!(check.ok(), "{:?}", check.errors);
    assert!(!check.has_key);
    assert!(check.cards > 0 && check.decks == 2);

    // Premade decks only, but none picked.
    let mut req = request(&project);
    req.decks.clear();
    let c = publish::check(&project, &reg, Some(&key), &req).unwrap();
    assert!(c
        .errors
        .iter()
        .any(|e| e.contains("at least one premade deck")));
    req.deck_mode = DeckMode::Builder;
    let c = publish::check(&project, &reg, Some(&key), &req).unwrap();
    assert!(c.ok(), "{:?}", c.errors);
    assert!(c.warnings.iter().any(|w| w.contains("build their own")));

    // The game id can be chosen before the first publish, and must be valid.
    assert!(publish::defaults(&project).unwrap().game_id_editable);
    let mut req = request(&project);
    req.game_id = "Bad Id".into();
    let c = publish::check(&project, &reg, Some(&key), &req).unwrap();
    assert!(
        c.errors.iter().any(|e| e.contains("Bad Id")),
        "{:?}",
        c.errors
    );
    req.game_id = "studio.five-realms".into();
    let c = publish::check(&project, &reg, Some(&key), &req).unwrap();
    assert!(c.ok(), "{:?}", c.errors);
    assert_eq!(c.game_id, "studio.five-realms");

    // Bad version and name.
    let mut req = request(&project);
    req.version = "one".into();
    req.name = " ".into();
    let c = publish::check(&project, &reg, Some(&key), &req).unwrap();
    assert_eq!(c.errors.len(), 2, "{:?}", c.errors);

    // A card on an older template version.
    project
        .db()
        .conn()
        .execute_batch(
            "INSERT INTO template_versions(template_id, version, data, note, created_at)
               SELECT template_id, 2, data, 'v2', created_at FROM template_versions WHERE version = 1;
             UPDATE cards SET template_version = 1 WHERE name = 'Fireball';",
        )
        .unwrap();
    let c = publish::check(&project, &reg, Some(&key), &request(&project)).unwrap();
    assert!(
        c.errors
            .iter()
            .any(|e| e.contains("Fireball") && e.contains("older version")),
        "{:?}",
        c.errors
    );
    let r = request(&project);
    publish::player_terms::save(&project, "Be kind to each other.").unwrap();
    let e = publish::publish(&mut project, &reg, &sandbox(), &key, &r, None).unwrap_err();
    assert!(message(e).contains("not published"));
    assert!(
        !project.root().join("exports").exists()
            || std::fs::read_dir(project.root().join("exports"))
                .unwrap()
                .next()
                .is_none()
    );
    project
        .db()
        .conn()
        .execute("DELETE FROM template_versions WHERE version = 2", [])
        .unwrap();

    // Publish, then the same version again is refused, and the next one is suggested.
    let req = request(&project);
    publish::player_terms::save(&project, "Be kind to each other.").unwrap();
    publish::publish(&mut project, &reg, &sandbox(), &key, &req, None).unwrap();
    let c = publish::check(&project, &reg, Some(&key), &req).unwrap();
    assert!(
        c.errors.iter().any(|e| e.contains("not newer")),
        "{:?}",
        c.errors
    );
    let d = publish::defaults(&project).unwrap();
    assert!(
        !d.game_id_editable,
        "the id is fixed after the first publish"
    );
    assert_eq!(d.request.version, "1.0.1");
    assert_eq!(d.previous_version.as_deref(), Some("1.0.0"));
    assert_eq!(d.request.decks, req.decks, "the deck choice is remembered");

    // An existing file is never replaced.
    let mut next = d.request.clone();
    next.version = "1.0.1".into();
    let dest = dir.path().join("taken.cfgame");
    std::fs::write(&dest, b"mine").unwrap();
    publish::player_terms::save(&project, "Be kind to each other.").unwrap();
    assert!(publish::publish(&mut project, &reg, &sandbox(), &key, &next, Some(&dest)).is_err());
    assert_eq!(std::fs::read(&dest).unwrap(), b"mine");

    // The game id stays the same across versions.
    publish::player_terms::save(&project, "Be kind to each other.").unwrap();
    let res = publish::publish(&mut project, &reg, &sandbox(), &key, &next, None).unwrap();
    assert_eq!(res.game_id, d.game_id);
}
