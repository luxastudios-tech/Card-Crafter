//! CardForge Player's library: installing, updating and removing published
//! games, and players' own decks (Phase 7, milestone 5).

use cardforge_core::decks::{self, DeckEntry, DeckInput};
use cardforge_core::engine::{Game, GameDef, MatchSetup};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::player::{self, InstallAction, Library};
use cardforge_core::project::Project;
use cardforge_core::publish::game::DeckMode;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, PublishRequest};
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{cards, demo};
use cardforge_core::CoreError;
use std::path::{Path, PathBuf};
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

fn message(e: CoreError) -> String {
    match e {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

struct Author {
    _dir: tempfile::TempDir,
    project: Project,
    key: PublisherKey,
}

impl Author {
    fn new() -> Author {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "Five Realms", "Five elements.").unwrap();
        demo::add(&project).unwrap();
        decks::add_demo(&project).unwrap();
        Author {
            _dir: dir,
            project,
            key: PublisherKey::generate("Test Studio").unwrap(),
        }
    }

    fn publish(&mut self, version: &str, mode: DeckMode) -> PathBuf {
        let mut req: PublishRequest = publish::defaults(&self.project).unwrap().request;
        req.version = version.into();
        req.deck_mode = mode;
        req.decks = decks::list(self.project.db())
            .unwrap()
            .into_iter()
            .take(2)
            .map(|d| d.id)
            .collect();
        let reg = registry(&self.project);
        publish::player_terms::save(&self.project, "Be kind to each other.").unwrap();
        publish::publish(&mut self.project, &reg, &sandbox(), &self.key, &req, None)
            .unwrap()
            .path
    }
}

fn card_id(p: &Project, name: &str) -> String {
    State::load(&p.db().conn())
        .unwrap()
        .cards
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
        .id
}

#[test]
fn a_game_installs_opens_and_plays() {
    let mut author = Author::new();
    let file = author.publish("1.0.0", DeckMode::Builder);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    assert!(lib.list().unwrap().is_empty());

    let check = lib.check(&file).unwrap();
    assert_eq!(check.action, InstallAction::Install);
    let g = lib.install(&file, &sandbox()).unwrap();
    assert_eq!(g.name, "Five Realms");
    assert_eq!(g.publisher, "Test Studio");
    assert_eq!(g.premade_decks, 2);
    assert_eq!(lib.list().unwrap(), vec![g.clone()]);
    // The creator's terms come from the signed file.
    let terms = lib.terms(&g.id).unwrap().unwrap();
    assert_eq!(terms.text, "Be kind to each other.");
    assert_eq!(terms.document, format!("game:{}", g.id));
    assert!(terms.statements[0].contains("Test Studio, not with LUXA Studios"));
    assert_eq!(
        lib.check(&file).unwrap().action,
        InstallAction::AlreadyInstalled
    );
    // Installing the same file again changes nothing.
    assert_eq!(
        lib.install(&file, &sandbox()).unwrap().installed_at,
        g.installed_at
    );

    let project = lib.open(&g.id).unwrap();
    let ds = lib.decks(&g.id, &project).unwrap();
    assert_eq!(ds.len(), 2);
    assert!(ds.iter().all(|d| d.premade));
    for d in &ds {
        assert!(lib.check_deck(&g.id, &project, &d.deck.id).unwrap().valid);
    }
    let state = State::load(&project.db().conn()).unwrap();
    let def = Arc::new(GameDef::from_state(&state).unwrap());
    let game = Game::new(
        def,
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 1,
            decks: vec![ds[0].deck.card_ids(), ds[1].deck.card_ids()],
            first_player: Some(0),
            developer_mode: false,
            seats: vec![],
            always_ask: false,
            leaders: vec![ds[0].deck.leader_id.clone(), ds[1].deck.leader_id.clone()],
            background: Default::default(),
        },
    );
    assert!(game.is_ok(), "{:?}", game.err());
}

#[test]
fn players_decks_survive_an_update_and_premade_decks_are_read_only() {
    let mut author = Author::new();
    let v1 = author.publish("1.0.0", DeckMode::Builder);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&v1, &sandbox()).unwrap();

    let project = lib.open(&g.id).unwrap();
    let premade = lib.decks(&g.id, &project).unwrap()[0].deck.clone();
    let mine = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                format_id: None,
                prints: Default::default(),
                secondary_id: None,
                kind: Default::default(),
                id: None,
                name: "My deck".into(),
                description: String::new(),
                cards: premade.cards.clone(),
                leader_id: None,
            },
        )
        .unwrap();
    assert!(!mine.premade);
    assert_eq!(mine.deck.cards, premade.cards);
    // Premade decks cannot be changed or deleted.
    let e = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                format_id: None,
                prints: Default::default(),
                secondary_id: None,
                kind: Default::default(),
                id: Some(premade.id.clone()),
                name: "Changed".into(),
                description: String::new(),
                cards: vec![],
                leader_id: None,
            },
        )
        .unwrap_err();
    assert!(message(e).contains("premade"));
    assert!(lib.delete_deck(&g.id, &premade.id).is_err());
    let names: Vec<String> = mine
        .deck
        .cards
        .iter()
        .map(|e| cards::get(project.db(), &e.card_id).unwrap().name)
        .collect();
    drop(project);

    // The author adds a card and publishes 1.1.0; the player updates.
    let fireball = cards::get(author.project.db(), &card_id(&author.project, "Fireball")).unwrap();
    cards::save(
        &author.project,
        cards::CardInput {
            id: None,
            card_type_id: fireball.card_type_id,
            name: "Brand New".into(),
            values: fireball.values,
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap();
    let v2 = author.publish("1.1.0", DeckMode::Builder);
    assert_eq!(
        lib.check(&v2).unwrap().action,
        InstallAction::Update {
            from: "1.0.0".into()
        }
    );
    let g2 = lib.install(&v2, &sandbox()).unwrap();
    assert_eq!(g2.version, "1.1.0");
    assert_eq!(lib.list().unwrap().len(), 1);

    // The player's deck still holds the same cards in the new version.
    let project = lib.open(&g.id).unwrap();
    let again = lib
        .decks(&g.id, &project)
        .unwrap()
        .into_iter()
        .find(|d| d.deck.id == mine.deck.id)
        .unwrap();
    let names2: Vec<String> = again
        .deck
        .cards
        .iter()
        .map(|e| cards::get(project.db(), &e.card_id).unwrap().name)
        .collect();
    assert_eq!(names, names2);
    assert_eq!(again.missing_cards, 0);
    assert!(card_id(&project, "Brand New").len() > 10);

    // An older version is refused now.
    let e = message(lib.install(&v1, &sandbox()).unwrap_err());
    assert!(e.contains("not newer"), "{e}");

    // Removing the game keeps the player's decks for a reinstall.
    drop(project);
    lib.remove(&g.id).unwrap();
    assert!(lib.list().unwrap().is_empty());
    lib.install(&v2, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    assert!(lib
        .decks(&g.id, &project)
        .unwrap()
        .iter()
        .any(|d| d.deck.name == "My deck"));
}

#[test]
fn only_the_same_publisher_can_update() {
    let mut author = Author::new();
    let v1 = author.publish("1.0.0", DeckMode::Premade);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&v1, &sandbox()).unwrap();

    // Someone else publishes the same game id with their own key.
    author.key = PublisherKey::generate("Someone Else").unwrap();
    let fake = author.publish("2.0.0", DeckMode::Premade);
    let check = lib.check(&fake).unwrap();
    assert!(
        matches!(&check.action, InstallAction::Refused { reason } if reason.contains("different publisher")),
        "{:?}",
        check.action
    );
    assert!(message(lib.install(&fake, &sandbox()).unwrap_err()).contains("different publisher"));
    assert_eq!(
        lib.get(&g.id).unwrap().version,
        "1.0.0",
        "the installed game is untouched"
    );

    // A game that only uses premade decks does not let players build decks.
    let project = lib.open(&g.id).unwrap();
    let card = card_id(&project, "Fireball");
    let e = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                format_id: None,
                prints: Default::default(),
                secondary_id: None,
                kind: Default::default(),
                id: None,
                name: "Mine".into(),
                description: String::new(),
                cards: vec![DeckEntry {
                    card_id: card,
                    count: 1,
                }],
                leader_id: None,
            },
        )
        .unwrap_err();
    assert!(message(e).contains("premade decks"));
}

#[test]
fn a_damaged_file_is_never_installed() {
    let mut author = Author::new();
    let v1 = author.publish("1.0.0", DeckMode::Premade);
    let mut bytes = std::fs::read(&v1).unwrap();
    let i = bytes.len() / 2;
    bytes[i] ^= 1;
    let bad = v1.with_file_name("bad.cfgame");
    std::fs::write(&bad, bytes).unwrap();
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    assert!(lib.check(&bad).is_err());
    assert!(lib.install(&bad, &sandbox()).is_err());
    assert!(lib.list().unwrap().is_empty());
    // No staging folder is left behind.
    let games = data.path().join("games");
    let left: Vec<_> = if games.exists() {
        std::fs::read_dir(&games).unwrap().collect()
    } else {
        vec![]
    };
    assert!(left.is_empty());
}

#[test]
fn a_standalone_folder_finds_its_game() {
    let dir = tempfile::tempdir().unwrap();
    assert!(player::bundled_game(dir.path()).is_none());
    std::fs::write(dir.path().join("MyGame.exe"), b"").unwrap();
    std::fs::write(dir.path().join("my-game-1.0.0.cfgame"), b"").unwrap();
    assert_eq!(
        player::bundled_game(dir.path()).as_deref(),
        Some(Path::new(&dir.path().join("my-game-1.0.0.cfgame")))
    );
}

fn official_effects() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../builtin/effects")
}

#[test]
fn a_standalone_zip_unpacks_into_a_playable_game() {
    use cardforge_core::publish::standalone;
    use std::io::Read;
    let mut author = Author::new();
    let game = author.publish("1.2.0", DeckMode::Builder);
    let tools = tempfile::tempdir().unwrap();
    let exe = tools.path().join("cardforge-player.exe");
    std::fs::write(&exe, b"MZ pretend player").unwrap();
    let name = standalone::default_zip_name("Five Realms", "1.2.0", &exe);
    assert_eq!(name, "FiveRealms-1.2.0-windows.zip");
    let dest = tools.path().join("out").join(&name);

    let r = standalone::pack(&game, &exe, &official_effects(), &dest).unwrap();
    assert_eq!(r.program, "Five Realms.exe");
    assert_eq!(r.platform, "windows");
    assert_eq!(r.version, "1.2.0");
    assert!(r.size > 0 && dest.is_file());
    assert!(!dest.with_extension("partial").exists());

    let mut zip = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
    let names: Vec<String> = zip.file_names().map(|n| n.unwrap().to_string()).collect();
    assert!(
        names.iter().all(|n| n.starts_with("Five Realms/")),
        "{names:?}"
    );
    let mut exe_bytes = vec![];
    zip.by_name("Five Realms/Five Realms.exe")
        .unwrap()
        .read_to_end(&mut exe_bytes)
        .unwrap();
    assert_eq!(exe_bytes, b"MZ pretend player");
    let game_entry = format!("Five Realms/{}-1.2.0.cfgame", r.game_id);
    let mut game_bytes = vec![];
    zip.by_name(&game_entry)
        .unwrap()
        .read_to_end(&mut game_bytes)
        .unwrap();
    assert_eq!(
        game_bytes,
        std::fs::read(&game).unwrap(),
        "the game is packed unchanged"
    );
    assert!(names
        .iter()
        .any(|n| n.starts_with("Five Realms/builtin/effects/") && n.ends_with(".json")));
    assert!(names.contains(&"Five Realms/README.txt".to_string()));

    // Unpacked, the folder finds its own game, which installs and opens.
    let unpacked = tempfile::tempdir().unwrap();
    zip.extract(unpacked.path()).unwrap();
    let folder = unpacked.path().join("Five Realms");
    let found = player::bundled_game(&folder).unwrap();
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&found, &sandbox()).unwrap();
    assert_eq!(g.version, "1.2.0");
    lib.open(&g.id).unwrap();
}

#[test]
fn a_standalone_zip_is_never_made_from_a_damaged_game_or_without_the_player() {
    use cardforge_core::publish::standalone;
    let mut author = Author::new();
    let game = author.publish("1.0.0", DeckMode::Premade);
    let tools = tempfile::tempdir().unwrap();
    let exe = tools.path().join("cardforge-player.exe");
    let dest = tools.path().join("game.zip");
    let missing = standalone::pack(&game, &exe, &official_effects(), &dest).unwrap_err();
    assert!(message(missing).contains("Homebrew Player was not found"));

    std::fs::write(&exe, b"MZ").unwrap();
    let mut bytes = std::fs::read(&game).unwrap();
    let i = bytes.len() / 2;
    bytes[i] ^= 1;
    let bad = tools.path().join("bad.cfgame");
    std::fs::write(&bad, bytes).unwrap();
    assert!(standalone::pack(&bad, &exe, &official_effects(), &dest).is_err());
    assert!(!dest.exists() && !dest.with_extension("partial").exists());
}

#[test]
fn standalone_names_are_safe_file_names() {
    use cardforge_core::publish::standalone::file_name;
    assert_eq!(file_name("Five Realms"), "Five Realms");
    assert_eq!(file_name("  Dragons: Rise / Fall?  "), "Dragons Rise Fall");
    assert_eq!(file_name("..."), "Game");
    assert_eq!(file_name("con"), "con game");
    assert_eq!(file_name("Café des Dés"), "Café des Dés");
    assert!(file_name(&"x".repeat(200)).len() <= 60);
}

#[test]
fn a_players_deck_keeps_its_leader_across_an_update() {
    let mut author = Author::new();
    let v1 = author.publish("1.0.0", DeckMode::Builder);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&v1, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let premade = lib.decks(&g.id, &project).unwrap()[0].deck.clone();
    let leader = premade
        .leader_id
        .clone()
        .expect("the demo game's decks have leaders");
    let mine = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                format_id: None,
                prints: Default::default(),
                secondary_id: None,
                kind: Default::default(),
                id: None,
                name: "Mine".into(),
                description: String::new(),
                cards: premade.cards.clone(),
                leader_id: Some(leader.clone()),
            },
        )
        .unwrap();
    assert_eq!(mine.deck.leader_id.as_deref(), Some(leader.as_str()));
    assert!(
        lib.check_deck(&g.id, &project, &mine.deck.id)
            .unwrap()
            .valid
    );
    drop(project);

    let v2 = author.publish("1.1.0", DeckMode::Builder);
    lib.install(&v2, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let after = lib
        .decks(&g.id, &project)
        .unwrap()
        .into_iter()
        .find(|d| d.deck.name == "Mine")
        .unwrap();
    // Ids change with a new install; the leader is the same card by key.
    let name_of = |p: &Project, id: &str| {
        State::load(&p.db().conn())
            .unwrap()
            .cards
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
            .name
    };
    assert_eq!(after.missing_cards, 0);
    let new_leader = after.deck.leader_id.clone().expect("leader kept");
    assert_eq!(
        name_of(&project, &new_leader),
        premade_leader_name(&author, &premade)
    );
    assert!(
        lib.check_deck(&g.id, &project, &after.deck.id)
            .unwrap()
            .valid
    );
}

fn premade_leader_name(author: &Author, deck: &decks::Deck) -> String {
    let premade = decks::list(author.project.db())
        .unwrap()
        .into_iter()
        .find(|d| d.name == deck.name)
        .unwrap();
    let id = premade.leader_id.unwrap();
    State::load(&author.project.db().conn())
        .unwrap()
        .cards
        .into_iter()
        .find(|c| c.id == id)
        .unwrap()
        .name
}

/// Deck files carry card keys, so a deck moves between the published game
/// in the Player and the project it was published from, whatever the ids.
#[test]
fn deck_files_move_between_the_player_and_the_project_by_card_key() {
    let mut author = Author::new();
    let v1 = author.publish("1.0.0", DeckMode::Builder);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&v1, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();

    let source = decks::list(author.project.db()).unwrap()[0].clone();
    let mut file = decks::export(&author.project, &source.id).unwrap();
    assert_eq!(file.game.as_ref().unwrap().id, g.id);
    assert_eq!(
        file.project.as_ref().unwrap().id,
        author.project.manifest().id
    );
    assert!(file.cards.iter().all(|e| e.key.is_some()));
    assert!(file.leader.as_ref().unwrap().key.is_some());
    // Names that match nothing: only the keys can find the cards.
    for e in file.cards.iter_mut().chain(file.leader.iter_mut()) {
        e.name = format!("renamed {}", e.name);
    }

    let imp = lib.import_deck(&g.id, &project, &file).unwrap();
    assert!(imp.matched_by_name.is_empty(), "{:?}", imp.matched_by_name);
    assert!(imp.unmatched.is_empty(), "{:?}", imp.unmatched);
    assert_eq!(imp.other_source, None);
    assert!(!imp.deck.premade);
    // The game ships this deck as a premade deck, so the import is a copy.
    assert_eq!(imp.deck.deck.name, format!("{} (copy)", source.name));
    assert_eq!(imp.deck.deck.size(), source.size());
    let name_in = |p: &Project, id: &str| {
        State::load(&p.db().conn())
            .unwrap()
            .cards
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
            .name
    };
    assert_eq!(
        name_in(&project, imp.deck.deck.leader_id.as_deref().unwrap()),
        name_in(&author.project, source.leader_id.as_deref().unwrap())
    );
    // Importing again names the copy.
    let again = lib.import_deck(&g.id, &project, &file).unwrap();
    assert_eq!(again.deck.deck.name, format!("{} (copy 2)", source.name));

    // Back from the Player into the project: ids differ, keys match.
    let mut back = lib.export_deck(&g.id, &project, &imp.deck.deck.id).unwrap();
    assert_eq!(back.game.as_ref().unwrap().name, "Five Realms");
    for e in back.cards.iter_mut().chain(back.leader.iter_mut()) {
        e.name = String::from("nothing by this name");
    }
    let home = decks::import(&author.project, &back).unwrap();
    assert!(home.matched_by_name.is_empty() && home.unmatched.is_empty());
    assert_eq!(home.other_source, None);
    assert_eq!(home.deck.cards, source.cards);
    assert_eq!(home.deck.leader_id, source.leader_id);

    // A deck from another game is matched by name and says where it came from.
    let mut other = lib.export_deck(&g.id, &project, &imp.deck.deck.id).unwrap();
    other.game = Some(decks::DeckFileSource {
        id: "someone.else".into(),
        name: "Other game".into(),
    });
    let o = lib.import_deck(&g.id, &project, &other).unwrap();
    assert_eq!(o.other_source.as_deref(), Some("Other game"));
    assert!(o.unmatched.is_empty());
}

#[test]
fn premade_only_games_refuse_imported_decks() {
    let mut author = Author::new();
    let v1 = author.publish("1.0.0", DeckMode::Premade);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&v1, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let premade = lib.decks(&g.id, &project).unwrap()[0].deck.clone();
    // Exporting a premade deck works; importing needs a game that allows building.
    let file = lib.export_deck(&g.id, &project, &premade.id).unwrap();
    assert_eq!(file.cards.len(), premade.cards.len());
    assert!(message(lib.import_deck(&g.id, &project, &file).unwrap_err()).contains("premade"));
}

#[test]
fn a_front_end_travels_with_the_game_and_the_profile_survives_an_update() {
    use cardforge_core::player::PlayerProfile;
    use cardforge_core::setup;
    let mut author = Author::new();
    let a = &author.project;
    let avatar = cardforge_core::assets::list(a)
        .unwrap()
        .into_iter()
        .find(|x| x.mime.starts_with("image/"))
        .expect("the demo has images")
        .id;
    let first = State::load(&a.db().conn()).unwrap().cards[0].name.clone();
    let fav = card_id(a, &first);
    let mut rules = State::load(&a.db().conn()).unwrap().rules;
    rules.front_end = serde_json::from_value(serde_json::json!({
        "enabled": true,
        "screens": [{"id": "home", "name": "Home", "blocks": [
            {"id": "cards1", "kind": "cards", "cardIds": [fav], "box": {"x": 10, "y": 10, "w": 40, "h": 40}},
            {"id": "p", "kind": "profile", "box": {"x": 70, "y": 2, "w": 25, "h": 10}}
        ]}],
        "profile": {"avatarAssetIds": [avatar], "titles": ["Champion"], "favoriteCard": true}
    }))
    .unwrap();
    setup::save_rules(a, &rules).unwrap();
    let v1 = author.publish("1.0.0", DeckMode::Builder);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&v1, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let state = State::load(&project.db().conn()).unwrap();
    let f = &state.rules.front_end;
    assert!(f.enabled);
    // Ids in the front end point at the installed game's own card and image.
    let shown = match &f.screens[0].blocks[0].kind {
        cardforge_core::setup::frontend::BlockKind::Cards { card_ids, .. } => card_ids[0].clone(),
        other => panic!("{other:?}"),
    };
    assert!(state.cards.iter().any(|c| c.id == shown));
    let installed_avatar = f.profile.avatar_asset_ids[0].clone();
    assert!(cardforge_core::assets::get(&project, &installed_avatar).is_ok());

    assert_eq!(
        lib.profile(&g.id, &project).unwrap(),
        PlayerProfile::default()
    );
    let saved = lib
        .save_profile(
            &g.id,
            &project,
            &PlayerProfile {
                name: "Sam".into(),
                avatar_asset_id: Some(installed_avatar.clone()),
                title: Some("Champion".into()),
                favorite_card_id: Some(shown.clone()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(saved.name, "Sam");
    assert_eq!(saved.favorite_card_id.as_deref(), Some(shown.as_str()));
    let e = lib
        .save_profile(
            &g.id,
            &project,
            &PlayerProfile {
                title: Some("Emperor".into()),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert!(message(e).contains("title"));
    drop(project);

    // An update keeps the profile, by stable keys.
    let v2 = author.publish("1.1.0", DeckMode::Builder);
    lib.install(&v2, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let after = lib.profile(&g.id, &project).unwrap();
    assert_eq!(after.name, "Sam");
    assert_eq!(after.title.as_deref(), Some("Champion"));
    assert!(after.avatar_asset_id.is_some());
    assert!(after.favorite_card_id.is_some());
}

/// Two computers that install the same file name everything alike, so they
/// can play a match with each other.
#[test]
fn every_computer_gives_a_games_items_the_same_ids() {
    let mut author = Author::new();
    let file = author.publish("1.0.0", DeckMode::Builder);
    let installed = || {
        let data = tempfile::tempdir().unwrap();
        let lib = Library::new(data.path());
        let g = lib.install(&file, &sandbox()).unwrap();
        let project = lib.open(&g.id).unwrap();
        let state = State::load(&project.db().conn()).unwrap();
        let def = GameDef::from_state(&state)
            .unwrap()
            .with_scripts(&registry(&project));
        let mut decks: Vec<_> = decks::list(project.db()).unwrap();
        for d in &mut decks {
            d.created_at.clear();
            d.updated_at.clear();
        }
        (def.fingerprint(), decks)
    };
    let (a, b) = (installed(), installed());
    assert_eq!(a.0, b.0);
    assert_eq!(a.1, b.1);
    // The project it was made from has its own ids.
    let state = State::load(&author.project.db().conn()).unwrap();
    assert_ne!(GameDef::from_state(&state).unwrap().fingerprint(), a.0);
}

/// A game installed by an older Player has ids only that computer knows.
#[test]
fn an_older_install_gets_the_shared_ids_and_keeps_its_match() {
    let mut author = Author::new();
    let file = author.publish("1.0.0", DeckMode::Builder);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&file, &sandbox()).unwrap();
    assert!(!lib.share_ids(&g.id, &sandbox()).unwrap());

    let own = "0b0e7a52-5f0c-4c55-9d3e-3f6f0a3c1b11";
    let project = lib.open(&g.id).unwrap();
    let shared = card_id(&project, "Fireball");
    {
        let conn = project.db().conn();
        conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
        for (table, column) in [("cards", "id"), ("addon_items", "item_id")] {
            let sql = format!("UPDATE {table} SET {column} = '{own}' WHERE {column} = '{shared}'");
            assert_eq!(conn.execute(&sql, []).unwrap(), 1, "{table}");
        }
    }
    let table = project.root().join("matches").join("table.json");
    std::fs::create_dir_all(table.parent().unwrap()).unwrap();
    std::fs::write(&table, format!(r#"{{"setup":{{"decks":[["{own}"]]}}}}"#)).unwrap();
    drop(project);

    assert!(lib.share_ids(&g.id, &sandbox()).unwrap());
    let project = lib.open(&g.id).unwrap();
    assert_eq!(card_id(&project, "Fireball"), shared);
    let kept = std::fs::read_to_string(&table).unwrap();
    assert!(kept.contains(&shared) && !kept.contains(own), "{kept}");
    drop(project);
    assert!(!lib.share_ids(&g.id, &sandbox()).unwrap());
}
