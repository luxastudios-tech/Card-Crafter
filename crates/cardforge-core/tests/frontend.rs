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
fn a_play_button_does_without_a_deleted_computer_opponent() {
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
    let uses = setup::usages(p.db(), SetupKind::AiOpponent, &opp.id).unwrap();
    assert!((uses.iter()).any(|u| u.detail == "front end play button" && !u.blocking));
    setup::delete_item(&p, SetupKind::AiOpponent, &opp.id, true).unwrap();
    let now = setup::get_rules(p.db()).unwrap();
    assert!(!json!(now).to_string().contains(&opp.id));
    assert_eq!(now.front_end.screens.len(), r.front_end.screens.len());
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

// ------------------------------------------------------------ movement

fn moving_home() -> serde_json::Value {
    let mut v = home();
    v["transition"] = json!({"kind": "slide", "ms": 400});
    v["theme"]["backdrop"] =
        json!({"motion": "pan", "seconds": 60.0, "particles": {"kind": "snow", "count": 50}});
    v["theme"]["button"]["hoverMotion"] = json!("grow");
    let s = &mut v["screens"][0];
    s["transition"] = json!({"kind": "none", "ms": 350});
    s["backdrop"] = json!({"seconds": 20.0, "particles": {"kind": "leaves", "count": 30, "size": 150, "color": "#e8890c"}});
    let blocks = s["blocks"].as_array_mut().unwrap();
    blocks[0]["motion"] =
        json!({"enter": "fromTop", "enterDelay": 200, "loop": "float", "loopSeconds": 6.0});
    blocks.push(json!({"id": "grass", "kind": "scenery", "scene": "grass", "color": "#4c9a2a", "amount": 150,
        "box": {"x": 0, "y": 80, "w": 100, "h": 20}}));
    v
}

#[test]
fn movement_round_trips_and_out_of_range_movement_is_refused() {
    let (_d, p) = new_project();
    let mut r = basic_rules();
    r.front_end = front(moving_home());
    setup::save_rules(&p, &r).unwrap();
    let stored = setup::snapshot(p.db()).unwrap().rules.front_end;
    assert_eq!(stored, r.front_end);
    let text = serde_json::to_value(&stored).unwrap();
    // Only what is set is written, so front ends without movement stay as they were.
    assert_eq!(
        text["screens"][0]["blocks"][0]["motion"],
        json!({"enter": "fromTop", "enterDelay": 200, "loop": "float", "loopSeconds": 6.0})
    );
    assert!(text["screens"][1].get("transition").is_none());

    for (path, bad, expect) in [
        ("/transition/ms", json!(5), "screen change"),
        (
            "/theme/backdrop/seconds",
            json!(0.0),
            "seconds for one round",
        ),
        ("/theme/backdrop/particles/count", json!(5000), "particles"),
        ("/screens/0/backdrop/particles/color", json!("red"), "color"),
        (
            "/screens/0/blocks/0/motion/loopSeconds",
            json!(0.0),
            "seconds for one round",
        ),
        (
            "/screens/0/blocks/0/motion/enterDelay",
            json!(90000),
            "appears",
        ),
        ("/screens/0/blocks/3/amount", json!(9999), "amount"),
        ("/screens/0/blocks/3/color", json!("green"), "color"),
    ] {
        let mut v = moving_home();
        *v.pointer_mut(path).unwrap() = bad;
        let mut r = basic_rules();
        r.front_end = front(v);
        let m = message(setup::save_rules(&p, &r).unwrap_err());
        assert!(m.contains(expect), "{path}: {m}");
    }
}

#[test]
fn sprite_sheets_copies_and_particle_pictures_are_checked_and_keep_their_images() {
    let (d, p) = new_project();
    let (flag, leaf) = (png(d.path(), &p, "flag.png"), png(d.path(), &p, "leaf.png"));
    let with = |sheet: serde_json::Value, count: u32| {
        let mut v = moving_home();
        v["screens"][0]["backdrop"]["particles"]["assetId"] = json!(leaf);
        v["screens"][0]["blocks"]
            .as_array_mut()
            .unwrap()
            .push(json!({
            "id": "flags", "kind": "image", "assetId": flag, "sheet": sheet,
            "scatter": {"count": count, "width": 10.0, "vary": 20, "mirror": true},
            "box": {"x": 0, "y": 50, "w": 100, "h": 20}}));
        let mut r = basic_rules();
        r.front_end = front(v);
        r
    };
    let ok = json!({"columns": 4, "rows": 2, "frames": 7, "fps": 12.0});
    setup::save_rules(&p, &with(ok.clone(), 20)).unwrap();
    let used: Vec<String> = with(ok.clone(), 20)
        .front_end
        .assets()
        .into_iter()
        .map(|(_, a)| a.to_string())
        .collect();
    assert!(used.contains(&flag) && used.contains(&leaf));
    for (sheet, count, expect) in [
        (
            json!({"columns": 4, "rows": 2, "frames": 9, "fps": 12.0}),
            20,
            "frames",
        ),
        (
            json!({"columns": 90, "rows": 1, "fps": 12.0}),
            20,
            "columns",
        ),
        (
            json!({"columns": 4, "rows": 1, "fps": 500.0}),
            20,
            "frames a second",
        ),
        (ok, 1000, "copies"),
    ] {
        let m = message(setup::save_rules(&p, &with(sheet, count)).unwrap_err());
        assert!(m.contains(expect), "{m}");
    }
}

/// A daily gifts page of the creator's own.
fn gifts() -> serde_json::Value {
    let at = |y: u32| json!({"x": 5, "y": y, "w": 90, "h": 20});
    json!({"id": "gifts", "name": "Daily gifts", "scene": "morning", "blocks": [
        {"id": "name", "kind": "gifts", "part": "name", "box": at(2)},
        {"id": "days", "kind": "gifts", "part": "days", "label": "Login #", "box": at(25),
         "days": {"columns": 5, "gap": 2.0, "readyFill": "#5a3a12", "noWords": true}},
        {"id": "take", "kind": "gifts", "part": "take", "label": "Claim", "box": at(75)},
        {"id": "home", "kind": "button", "label": "Home", "box": at(50),
         "action": {"type": "screen", "screenId": "home"}}
    ]})
}

#[test]
fn the_daily_gifts_page_is_kept_checked_and_holds_on_to_its_pictures() {
    let (d, p) = new_project();
    let picture = png(d.path(), &p, "day.png");
    let mut r = basic_rules();
    let mut v = home();
    v["gifts"] = gifts();
    v["gifts"]["blocks"][1]["days"]["imageAssetId"] = json!(picture);
    r.front_end = front(v);
    setup::save_rules(&p, &r).unwrap();
    let kept = setup::get_rules(p.db()).unwrap().front_end;
    assert!(kept.gifts.is_some());
    assert_eq!(kept, r.front_end);
    let e = message(assets::remove(&p, &picture, true).unwrap_err());
    assert!(e.contains("day picture"), "{e}");

    type Change = fn(&mut serde_json::Value);
    let broken: [(Change, &str); 6] = [
        (|g| g["blocks"][2]["hidden"] = json!(true), "Take button"),
        (|g| g["blocks"][2]["part"] = json!("note"), "Take button"),
        (|g| g["blocks"][1]["days"]["columns"] = json!(15), "1 to 14"),
        (|g| g["blocks"][1]["days"]["fill"] = json!("red"), "color"),
        (|g| g["scene"] = json!("../x"), "not valid"),
        (
            |g| g["blocks"][3]["action"]["screenId"] = json!("gone"),
            "no longer exists",
        ),
    ];
    for (change, want) in broken {
        let mut v = home();
        v["gifts"] = gifts();
        change(&mut v["gifts"]);
        r.front_end = front(v);
        let e = message(setup::save_rules(&p, &r).unwrap_err());
        assert!(e.contains(want), "expected \"{want}\" in \"{e}\"");
    }
}

#[test]
fn the_loading_screen_is_checked_and_kept() {
    let (_d, p) = new_project();
    let with = |loading: serde_json::Value| {
        let mut r = basic_rules();
        r.front_end = front(json!({ "loading": loading }));
        r
    };
    for (loading, says) in [
        (json!({"text": "x".repeat(81)}), "at most 80"),
        (json!({"textColor": "url(x)"}), "loading screen text color"),
        (json!({"scene": "../x"}), "loading screen background"),
        (json!({"tips": [" "]}), "is empty"),
        (json!({"tips": vec!["x"; 31]}), "at most 30 tips"),
        (
            json!({"backgroundAssetId": "gone"}),
            "loading screen background",
        ),
    ] {
        let e = message(setup::save_rules(&p, &with(loading.clone())).unwrap_err());
        assert!(e.contains(says), "{loading}: {e}");
    }
    let good = json!({
        "text": "Opening the gates", "sign": "ring", "place": "bottom",
        "accentColor": "#ffcf7d", "tips": ["Rest often."],
        "backdrop": {"particles": {"kind": "embers"}}
    });
    setup::save_rules(&p, &with(good.clone())).unwrap();
    let kept = serde_json::to_value(setup::get_rules(p.db()).unwrap().front_end).unwrap();
    for (key, value) in good.as_object().unwrap() {
        if key != "backdrop" {
            assert_eq!(&kept["loading"][key], value);
        }
    }
    // A game without one saves nothing about it.
    assert!(serde_json::to_value(FrontEnd::default())
        .unwrap()
        .get("loading")
        .is_none());
    let look = front(json!({"loading": {"backgroundAssetId": "a", "logoAssetId": "b"}}));
    let used: Vec<_> = look
        .assets()
        .into_iter()
        .map(|(_, a)| a.to_string())
        .collect();
    assert_eq!(used, ["a", "b"]);
}
