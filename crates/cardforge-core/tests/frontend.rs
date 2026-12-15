//! The game's front end (`rules.frontEnd`): validation, references, the
//! table look extras, and players' profiles in CardForge Player.

use cardforge_core::assets::{self, AssetKind, ConflictPolicy, ImportOptions, ImportOutcome};
use cardforge_core::player::{check_profile, PlayerProfile};
use cardforge_core::project::Project;
use cardforge_core::setup::frontend::*;
use cardforge_core::setup::model::*;
use cardforge_core::setup::{self, ItemInput};
use cardforge_core::CoreError;
use serde_json::json;
use std::collections::HashSet;

fn new_project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Front End Test", "").unwrap();
    (d, p)
}

fn basic_rules() -> GameRules {
    serde_json::from_value(json!({
        "zones": [
            {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
            {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
            {"id": "field", "name": "Field", "role": "play"}
        ],
        "phases": [{"id": "main", "name": "Main"}]
    }))
    .unwrap()
}

fn message(e: CoreError) -> String {
    match e {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

fn front(v: serde_json::Value) -> FrontEnd {
    serde_json::from_value(v).unwrap()
}

fn home() -> serde_json::Value {
    json!({
        "enabled": true,
        "startScreen": "home",
        "theme": {"backgroundColor": "#101820", "button": {"color": "#2b3350", "radius": 1.5}},
        "screens": [
            {"id": "home", "name": "Home", "blocks": [
                {"id": "title1", "kind": "title", "box": {"x": 20, "y": 5, "w": 60, "h": 20}},
                {"id": "menu1", "kind": "menu", "box": {"x": 38, "y": 40, "w": 24, "h": 50}, "items": [
                    {"label": "Play", "action": {"type": "screen", "screenId": "play"}},
                    {"label": "Collection", "action": {"type": "collection"}},
                    {"label": "Quit", "action": {"type": "quit"}}
                ]},
                {"id": "text1", "kind": "text", "text": "**Welcome**", "size": 4, "align": "left", "box": {"x": 2, "y": 90, "w": 30, "h": 8}}
            ]},
            {"id": "play", "name": "Play", "showMenu": true, "blocks": [
                {"id": "b1", "kind": "button", "label": "Against the computer", "action": {"type": "play", "mode": "computer"}, "box": {"x": 30, "y": 40, "w": 40, "h": 10}},
                {"id": "b2", "kind": "button", "label": "Back", "action": {"type": "back"}, "box": {"x": 30, "y": 60, "w": 40, "h": 10}}
            ]}
        ],
        "menu": {"items": [{"label": "Home", "action": {"type": "screen", "screenId": "home"}}], "onBuiltIn": true},
        "collection": {"locked": "silhouette", "showCounts": false, "showCompletion": true, "cardSize": 150},
        "profile": {"enabled": true, "titles": ["Rookie", "Champion"], "favoriteCard": true, "cardAvatars": true},
        "tableLooks": [{"id": "look1", "name": "Night", "table": {"theme": {"backgroundColor": "#000010"}}}]
    })
}

#[test]
fn a_front_end_round_trips_and_an_untouched_one_is_left_out() {
    let (_d, p) = new_project();
    let mut r = basic_rules();
    r.front_end = front(home());
    setup::save_rules(&p, &r).unwrap();
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.rules.front_end, r.front_end);
    assert_eq!(snap.rules.front_end.start().unwrap().id, "home");
    let plain = serde_json::to_value(basic_rules()).unwrap();
    assert!(plain.get("frontEnd").is_none());
    // Defaults are written out only when changed.
    let v = serde_json::to_value(&r).unwrap();
    assert!(v["frontEnd"]["screens"][0]["blocks"][0]
        .get("opacity")
        .is_none());
}

#[test]
fn broken_front_ends_are_refused_with_plain_messages() {
    let (_d, p) = new_project();
    type Change = Box<dyn Fn(&mut serde_json::Value)>;
    let cases: Vec<(Change, &str)> = vec![
        (
            Box::new(|v| {
                v["screens"][0]["blocks"][1]["items"][0]["action"]["screenId"] = json!("gone")
            }),
            "opens a screen that no longer exists",
        ),
        (
            Box::new(|v| v["startScreen"] = json!("gone")),
            "start screen no longer exists",
        ),
        (Box::new(|v| v["screens"] = json!([])), "has no screens"),
        (
            Box::new(|v| v["theme"]["textColor"] = json!("red")),
            "front end text color",
        ),
        (
            Box::new(|v| v["screens"][1]["id"] = json!("home")),
            "unique id",
        ),
        (
            Box::new(|v| v["screens"][0]["blocks"][1]["items"][0]["label"] = json!("  ")),
            "needs a label",
        ),
        (
            Box::new(|v| v["screens"][0]["blocks"][0]["box"]["w"] = json!(0)),
            "outside the screen or has no size",
        ),
        (
            Box::new(|v| v["profile"]["titles"] = json!(["Ace", "ace"])),
            "listed twice",
        ),
        (
            Box::new(|v| v["collection"]["cardSize"] = json!(10)),
            "collection card height",
        ),
        (
            Box::new(|v| v["theme"]["button"]["radius"] = json!(90)),
            "corner rounding",
        ),
        (
            Box::new(|v| v["tableLooks"][0]["table"]["theme"]["barColor"] = json!("blue")),
            "table look \"Night\": turn bar color",
        ),
        (
            Box::new(|v| v["tableLooks"][0]["id"] = json!("default")),
            "needs a unique id",
        ),
    ];
    for (edit, want) in cases {
        let mut v = home();
        edit(&mut v);
        let mut r = basic_rules();
        r.front_end = front(v);
        let e = message(setup::save_rules(&p, &r).unwrap_err());
        assert!(e.contains(want), "expected \"{want}\" in \"{e}\"");
    }
    // Unknown block kinds and actions never load.
    let mut v = home();
    v["screens"][0]["blocks"][0]["kind"] = json!("webpage");
    assert!(serde_json::from_value::<FrontEnd>(v).is_err());
    let mut v = home();
    v["screens"][1]["blocks"][0]["action"] = json!({"type": "runProgram"});
    assert!(serde_json::from_value::<FrontEnd>(v).is_err());
}

fn png(d: &std::path::Path, p: &Project, name: &str) -> String {
    let file = d.join(name);
    std::fs::write(
        &file,
        [
            0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99,
            0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ],
    )
    .unwrap();
    match assets::import(
        p,
        &file,
        AssetKind::Other,
        ImportOptions {
            on_conflict: ConflictPolicy::Rename,
            allow_duplicate: true,
        },
    )
    .unwrap()
    {
        ImportOutcome::Imported { asset } => asset.id,
        other => panic!("{other:?}"),
    }
}

#[test]
fn images_the_front_end_and_table_looks_use_cannot_be_deleted() {
    let (d, p) = new_project();
    let logo = png(d.path(), &p, "logo.png");
    let avatar = png(d.path(), &p, "avatar.png");
    let frame = png(d.path(), &p, "frame.png");
    let button = png(d.path(), &p, "button.png");
    let mut r = basic_rules();
    let mut v = home();
    v["theme"]["logoAssetId"] = json!(logo);
    v["profile"]["avatarAssetIds"] = json!([avatar]);
    v["tableLooks"][0]["table"]["zones"] =
        json!({"field": {"frame": {"imageAssetId": frame, "imageSlice": 25}}});
    r.front_end = front(v);
    r.table.theme.button_asset_id = Some(button.clone());
    setup::save_rules(&p, &r).unwrap();
    for (id, want) in [
        (&logo, "front end logo"),
        (&avatar, "profile avatar"),
        (&frame, "table look \"Night\": table zone frame image"),
        (&button, "table button image"),
    ] {
        let e = message(assets::remove(&p, id, true).unwrap_err());
        assert!(e.contains(want), "expected \"{want}\" in \"{e}\"");
    }
    // A missing image is refused when saving.
    let mut v = home();
    v["theme"]["logoAssetId"] = json!(uuid::Uuid::new_v4().to_string());
    r.front_end = front(v);
    assert!(setup::save_rules(&p, &r).is_err());
    // Zone frame edges are checked.
    let mut r = basic_rules();
    r.table.zones.insert(
        "field".into(),
        serde_json::from_value(json!({"frame": {"imageAssetId": frame, "imageSlice": 80}}))
            .unwrap(),
    );
    assert!(message(setup::save_rules(&p, &r).unwrap_err()).contains("edge must be 1 to 50"));
}

#[test]
fn a_computer_opponent_a_play_button_names_cannot_be_deleted() {
    let (_d, p) = new_project();
    let mut r = basic_rules();
    setup::save_rules(&p, &r).unwrap();
    let opp = setup::save_item(
        &p,
        SetupKind::AiOpponent,
        ItemInput {
            id: None,
            name: "Fire Devotee".into(),
            data: json!({}),
        },
    )
    .unwrap();
    let mut v = home();
    v["screens"][1]["blocks"][0]["action"]["opponent"] = json!(opp.id);
    r.front_end = front(v);
    setup::save_rules(&p, &r).unwrap();
    let e = message(setup::delete_item(&p, SetupKind::AiOpponent, &opp.id, true).unwrap_err());
    assert!(e.contains("front end play button"), "{e}");
}

#[test]
fn a_profile_only_takes_what_the_game_offers() {
    let mut r = basic_rules();
    r.front_end = front(home());
    r.front_end.profile.avatar_asset_ids = vec!["a1".into()];
    let exists = |c: &str| c == "card1" || c == "card2";
    let owned: HashSet<String> = ["card1".to_string()].into();
    let ok = PlayerProfile {
        name: "  Sam ".into(),
        avatar_asset_id: Some("a1".into()),
        title: Some("Champion".into()),
        favorite_card_id: Some("card1".into()),
        ..Default::default()
    };
    assert_eq!(
        check_profile(&ok, &r, &exists, Some(&owned)).unwrap().name,
        "Sam"
    );
    let bad = [
        (
            PlayerProfile {
                avatar_asset_id: Some("other".into()),
                ..Default::default()
            },
            "does not offer that avatar",
        ),
        (
            PlayerProfile {
                avatar_card_id: Some("card2".into()),
                ..Default::default()
            },
            "only pick a card you have",
        ),
        (
            PlayerProfile {
                avatar_card_id: Some("card1".into()),
                avatar_asset_id: Some("a1".into()),
                ..Default::default()
            },
            "pick one avatar",
        ),
        (
            PlayerProfile {
                title: Some("Emperor".into()),
                ..Default::default()
            },
            "does not offer that title",
        ),
        (
            PlayerProfile {
                name: "x".repeat(41),
                ..Default::default()
            },
            "at most 40",
        ),
    ];
    for (p, want) in bad {
        let e = check_profile(&p, &r, &exists, Some(&owned)).unwrap_err();
        assert!(e.contains(want), "expected \"{want}\" in \"{e}\"");
    }
    // Without card packs every card counts as owned.
    let any = PlayerProfile {
        avatar_card_id: Some("card2".into()),
        ..Default::default()
    };
    assert!(check_profile(&any, &r, &exists, None).is_ok());
    r.front_end.profile.card_avatars = false;
    assert!(check_profile(&any, &r, &exists, None).is_err());
}
