//! Card templates: versions, controlled updates, per-card choices and
//! adjustments, plus multiple elements, element costs and keywords in text.

use cardforge_core::project::Project;
use cardforge_core::setup::card_io::{self, CardImportOptions};
use cardforge_core::setup::cards::{self, CardInput, CardQuery};
use cardforge_core::setup::model::*;
use cardforge_core::setup::templates;
use cardforge_core::setup::{self, demo, ItemInput};
use serde_json::{json, Value};

struct Demo {
    dir: tempfile::TempDir,
    p: Project,
}

impl Demo {
    fn new() -> Demo {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Templates Test", "").unwrap();
        demo::add(&p).unwrap();
        Demo { dir, p }
    }
    fn snap(&self) -> setup::SetupSnapshot {
        setup::snapshot(self.p.db()).unwrap()
    }
    fn item(&self, kind: SetupKind, name: &str) -> SetupItem {
        let s = self.snap();
        let list = match kind {
            SetupKind::CardType => s.card_types,
            SetupKind::Element => s.elements,
            SetupKind::Resource => s.resources,
            SetupKind::Keyword => s.keywords,
            SetupKind::Requirement => s.requirements,
            SetupKind::Rarity => s.rarities,
            SetupKind::Template => s.templates,
            SetupKind::VisualEffect => s.visual_effects,
            SetupKind::AiOpponent => s.ai_opponents,
            SetupKind::CardSet => s.card_sets,
            SetupKind::Scenario => s.scenarios,
        };
        list.into_iter()
            .find(|i| i.name == name)
            .unwrap_or_else(|| panic!("{name}"))
    }
    fn id(&self, kind: SetupKind, name: &str) -> String {
        self.item(kind, name).id
    }
    fn card(&self, name: &str) -> Card {
        cards::list(self.p.db(), &CardQuery::default())
            .unwrap()
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
    }
    fn info(&self, template: &str) -> templates::TemplateInfo {
        let id = self.id(SetupKind::Template, template);
        self.snap()
            .template_info
            .into_iter()
            .find(|i| i.id == id)
            .unwrap()
    }
    fn save_template(&self, item: &SetupItem, data: Value) -> SetupItem {
        setup::save_item(
            &self.p,
            SetupKind::Template,
            ItemInput {
                id: Some(item.id.clone()),
                name: item.name.clone(),
                data,
            },
        )
        .unwrap()
    }
    fn edit(&self, card: &Card, f: impl FnOnce(&mut CardInput)) -> Card {
        let mut input = CardInput::values_only(
            Some(card.id.clone()),
            card.card_type_id.clone(),
            card.name.clone(),
            card.values.clone(),
        );
        f(&mut input);
        cards::save(&self.p, input).unwrap()
    }
}

#[test]
fn demo_templates_are_published_and_used_by_card_types() {
    let d = Demo::new();
    let s = d.snap();
    assert_eq!(s.templates.len(), 4);
    let unit = d.info("Unit frame");
    assert_eq!(
        (
            unit.latest_version,
            unit.has_draft_changes,
            unit.card_count,
            unit.outdated_count
        ),
        (1, false, 71, 0)
    );
    let unit_type: CardTypeData =
        serde_json::from_value(d.item(SetupKind::CardType, "Unit").data).unwrap();
    assert_eq!(
        unit_type.template_id.as_deref(),
        Some(d.id(SetupKind::Template, "Unit frame").as_str())
    );
    // Cards follow their type's default and are pinned to version 1.
    let scout = d.card("Ember Scout");
    assert_eq!(
        (scout.template_id.clone(), scout.template_version),
        (None, Some(1))
    );
    // The snapshot carries every version needed to draw the cards.
    assert_eq!(s.template_versions.len(), 4);
    assert!(setup::check_project(d.p.db()).unwrap().is_empty());
}

#[test]
fn publishing_does_not_change_cards_until_the_update_is_applied() {
    let d = Demo::new();
    let tpl = d.item(SetupKind::Template, "Unit frame");
    let mut data = tpl.data.clone();
    data["components"]
        .as_array_mut()
        .unwrap()
        .retain(|c| c["id"] != "rarity");
    let tpl = d.save_template(&tpl, data);
    assert!(
        d.info("Unit frame").has_draft_changes,
        "saving edits the working copy only"
    );

    // A card adjusts the rarity gem (removed in v2) and the artwork crop.
    let scout = d.card("Ember Scout");
    let layout =
        json!({"rarity": {"hidden": true}, "art": {"crop": {"x": 0.3, "y": 0.6, "zoom": 1.5}}});
    d.edit(&scout, |i| {
        i.layout = Some(layout.as_object().cloned().unwrap())
    });

    assert_eq!(
        templates::publish(&d.p, &tpl.id, "Removed rarity gem").unwrap(),
        2
    );
    assert_eq!(
        templates::publish(&d.p, &tpl.id, "").unwrap(),
        2,
        "nothing changed, no new version"
    );
    let info = d.info("Unit frame");
    assert_eq!(
        (
            info.latest_version,
            info.has_draft_changes,
            info.outdated_count
        ),
        (2, false, 71)
    );
    assert_eq!(
        d.card("Ember Scout").template_version,
        Some(1),
        "cards stay on version 1"
    );

    let preview = templates::update_preview(d.p.db(), &tpl.id, 2).unwrap();
    assert_eq!(preview.cards.len(), 71);
    let scout_update = preview
        .cards
        .iter()
        .find(|c| c.name == "Ember Scout")
        .unwrap();
    assert_eq!(scout_update.unused_adjustments, ["rarity"]);

    // Apply to one card, then the rest.
    assert_eq!(
        templates::apply_version(&d.p, &tpl.id, 2, Some(std::slice::from_ref(&scout.id))).unwrap(),
        1
    );
    let scout = d.card("Ember Scout");
    assert_eq!(scout.template_version, Some(2));
    assert_eq!(
        scout.layout["art"]["crop"]["zoom"],
        json!(1.5),
        "per-card adjustments are never overwritten"
    );
    assert!(
        scout.layout.contains_key("rarity"),
        "adjustments for removed components are kept"
    );
    assert!(
        templates::apply_version(&d.p, &tpl.id, 2, Some(std::slice::from_ref(&scout.id))).is_err(),
        "already up to date"
    );
    assert_eq!(
        templates::apply_version(&d.p, &tpl.id, 2, None).unwrap(),
        70
    );
    assert_eq!(d.info("Unit frame").outdated_count, 0);

    // Versions list and restore.
    let versions = templates::versions(d.p.db(), &tpl.id).unwrap();
    assert_eq!(
        versions
            .iter()
            .map(|v| (v.version, v.card_count))
            .collect::<Vec<_>>(),
        [(2, 71), (1, 0)]
    );
    assert_eq!(versions[0].note, "Removed rarity gem");
    let restored = templates::restore_version(&d.p, &tpl.id, 1).unwrap();
    assert_eq!(
        restored.data,
        templates::get_version(d.p.db(), &tpl.id, 1).unwrap().data
    );
    assert!(d.info("Unit frame").has_draft_changes);
}

#[test]
fn cards_choose_a_template_or_follow_their_type_default() {
    let d = Demo::new();
    let spell_frame = d.id(SetupKind::Template, "Spell frame");
    let scout = d.card("Ember Scout");
    let scout = d.edit(&scout, |i| i.template_id = Some(Some(spell_frame.clone())));
    assert_eq!(
        (scout.template_id.as_deref(), scout.template_version),
        (Some(spell_frame.as_str()), Some(1))
    );
    // Saving without a template choice keeps it.
    let scout = d.edit(&scout, |i| i.name = "Ember Scout".into());
    assert_eq!(scout.template_id.as_deref(), Some(spell_frame.as_str()));
    // `null` goes back to the type default.
    let scout = d.edit(&scout, |i| i.template_id = Some(None));
    assert_eq!(scout.template_id, None);
    // An unknown template is refused.
    let err = cards::save(&d.p, {
        let mut i = CardInput::values_only(
            Some(scout.id.clone()),
            scout.card_type_id.clone(),
            scout.name.clone(),
            scout.values.clone(),
        );
        i.template_id = Some(Some(uuid::Uuid::new_v4().to_string()));
        i
    })
    .unwrap_err();
    assert!(err.to_string().contains("template"), "{err}");

    // Changing the type's default moves cards that follow it to the new template's latest version.
    let tpl = d.item(SetupKind::Template, "Spell frame");
    let mut data = tpl.data.clone();
    data["cornerRadius"] = json!(10);
    d.save_template(&tpl, data);
    templates::publish(&d.p, &tpl.id, "").unwrap();
    let unit = d.item(SetupKind::CardType, "Unit");
    let mut ud = unit.data.clone();
    ud["templateId"] = json!(spell_frame);
    setup::save_item(
        &d.p,
        SetupKind::CardType,
        ItemInput {
            id: Some(unit.id.clone()),
            name: unit.name.clone(),
            data: ud,
        },
    )
    .unwrap();
    assert_eq!(d.card("Moss Golem").template_version, Some(2));
}

#[test]
fn templates_in_use_cannot_be_deleted_and_bad_layouts_are_refused() {
    let d = Demo::new();
    let tpl = d.item(SetupKind::Template, "Artifact frame");
    let err = setup::delete_item(&d.p, SetupKind::Template, &tpl.id, true)
        .unwrap_err()
        .to_string();
    assert!(err.contains("Artifact"), "{err}");

    let mut dup = tpl.data.clone();
    let first = dup["components"][0].clone();
    dup["components"].as_array_mut().unwrap().push(first);
    let err = setup::save_item(
        &d.p,
        SetupKind::Template,
        ItemInput {
            id: Some(tpl.id.clone()),
            name: tpl.name.clone(),
            data: dup,
        },
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("two components use the key"),
        "{err}"
    );

    let mut bad = tpl.data.clone();
    bad["components"][0]["fill"] = json!({"type": "fixed", "color": "red"});
    assert!(setup::save_item(
        &d.p,
        SetupKind::Template,
        ItemInput {
            id: Some(tpl.id.clone()),
            name: tpl.name.clone(),
            data: bad
        }
    )
    .is_err());
    let mut bad = tpl.data.clone();
    bad["width"] = json!(10);
    assert!(setup::save_item(
        &d.p,
        SetupKind::Template,
        ItemInput {
            id: Some(tpl.id.clone()),
            name: tpl.name.clone(),
            data: bad
        }
    )
    .is_err());
    // A tag separator is kept, and a very long one is refused.
    let mut sep = tpl.data.clone();
    sep["tagSeparator"] = json!(" • ");
    let saved = setup::save_item(
        &d.p,
        SetupKind::Template,
        ItemInput {
            id: Some(tpl.id.clone()),
            name: tpl.name.clone(),
            data: sep,
        },
    )
    .unwrap();
    assert_eq!(saved.data["tagSeparator"], json!(" • "));
    let mut bad = tpl.data.clone();
    bad["tagSeparator"] = json!(" ------------- ");
    assert!(setup::save_item(
        &d.p,
        SetupKind::Template,
        ItemInput {
            id: Some(tpl.id.clone()),
            name: tpl.name.clone(),
            data: bad
        }
    )
    .is_err());

    // A new template starts at version 1 and can be deleted while unused.
    let new = setup::save_item(
        &d.p,
        SetupKind::Template,
        ItemInput {
            id: None,
            name: "Blank".into(),
            data: json!({}),
        },
    )
    .unwrap();
    assert_eq!(templates::versions(d.p.db(), &new.id).unwrap().len(), 1);
    setup::delete_item(&d.p, SetupKind::Template, &new.id, true).unwrap();
}

#[test]
fn several_elements_keep_their_order_and_the_setting_converts_cards() {
    let d = Demo::new();
    let warden = d.card("Tide Warden");
    let (water, earth) = (
        d.id(SetupKind::Element, "Water"),
        d.id(SetupKind::Element, "Earth"),
    );
    assert_eq!(warden.values["element"], json!([water, earth]));
    let swapped = d.edit(&warden, |i| {
        i.values.insert("element".into(), json!([earth, water]));
    });
    assert_eq!(
        swapped.values["element"],
        json!([earth, water]),
        "order is kept: the first element drives element color"
    );
    assert!(
        cards::save(&d.p, {
            let mut i = CardInput::values_only(
                Some(warden.id.clone()),
                warden.card_type_id.clone(),
                warden.name.clone(),
                warden.values.clone(),
            );
            i.values.insert("element".into(), json!([earth, earth]));
            i
        })
        .is_err(),
        "an element cannot be listed twice"
    );

    // Turning "several values" off is refused while a card has two elements...
    let unit = d.item(SetupKind::CardType, "Unit");
    let single = |data: &Value| {
        let mut data = data.clone();
        for f in data["fields"].as_array_mut().unwrap() {
            if f["kind"] == "element" {
                f["multiple"] = json!(false);
            }
        }
        data
    };
    let err = setup::save_item(
        &d.p,
        SetupKind::CardType,
        ItemInput {
            id: Some(unit.id.clone()),
            name: unit.name.clone(),
            data: single(&unit.data),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Tide Warden"), "{err}");
    // ...and converts one-element lists to single values once allowed.
    d.edit(&d.card("Tide Warden"), |i| {
        i.values.insert("element".into(), json!([water]));
    });
    for name in [
        "Ashwing Drake",
        "Skyglass Seraph",
        "Sunforged Paladin",
        "Prism Phoenix",
        "Hexbound Ghoul",
        "Veil Wraith",
        "Sanctum Golem",
        "Solaron, Dawnstorm Herald",
        "Malzeth, the Veiled Lich",
    ] {
        let c = d.card(name);
        let first = c.values["element"][0].clone();
        d.edit(&c, |i| {
            i.values.insert("element".into(), json!([first]));
        });
    }
    setup::save_item(
        &d.p,
        SetupKind::CardType,
        ItemInput {
            id: Some(unit.id.clone()),
            name: unit.name.clone(),
            data: single(&unit.data),
        },
    )
    .unwrap();
    assert_eq!(d.card("Tide Warden").values["element"], json!(water));
    assert_eq!(
        d.card("Ember Scout").values["element"],
        json!(d.id(SetupKind::Element, "Fire"))
    );
}

#[test]
fn keywords_written_in_text_count_as_the_cards_keywords() {
    let d = Demo::new();
    assert_eq!(
        cards::braced_tokens("Has {Ranged} and {first strike}. {} {unclosed"),
        ["Ranged", "first strike"]
    );
    let ranged = d.id(SetupKind::Keyword, "Ranged");
    let names: Vec<String> = cards::query(
        d.p.db(),
        &CardQuery {
            keyword_ids: vec![ranged.clone()],
            ..Default::default()
        },
    )
    .unwrap()
    .cards
    .into_iter()
    .map(|c| c.name)
    .collect();
    assert!(names.contains(&"Spark Archer".to_string()), "{names:?}");
    // A keyword typed only in the text, in any case, is found.
    let golem = d.card("Moss Golem");
    let golem = d.edit(&golem, |i| {
        i.values.insert("keywords".into(), json!([]));
        i.values.insert("text".into(), json!("Has {RANGED}."));
    });
    let state = setup::refs::State::load(&d.p.db().conn()).unwrap();
    let ty = state.card_type(&golem.card_type_id).unwrap();
    assert_eq!(cards::text_keywords(&state, &golem, ty), [ranged]);
}

#[test]
fn element_costs_and_text_limits() {
    let d = Demo::new();
    let spell = d.item(SetupKind::CardType, "Spell");
    let mut data = spell.data.clone();
    let fields = data["fields"].as_array_mut().unwrap();
    fields.push(json!({"id": "mana", "label": "Mana", "kind": "elementCost"}));
    for f in fields.iter_mut() {
        if f["id"] == "text" {
            f["maxLength"] = json!(40);
            f["recommendedLength"] = json!(30);
        }
    }
    setup::save_item(
        &d.p,
        SetupKind::CardType,
        ItemInput {
            id: Some(spell.id.clone()),
            name: spell.name.clone(),
            data,
        },
    )
    .unwrap();

    let fire = d.id(SetupKind::Element, "Fire");
    let fb = d.card("Fireball");
    let fb = d.edit(&fb, |i| {
        i.values
            .insert("mana".into(), json!({ fire.clone(): 2, "any": 1 }));
    });
    assert_eq!(fb.values["mana"], json!({ fire.clone(): 2, "any": 1 }));
    let too_long = cards::save(&d.p, {
        let mut i = CardInput::values_only(
            Some(fb.id.clone()),
            fb.card_type_id.clone(),
            fb.name.clone(),
            fb.values.clone(),
        );
        i.values.insert("text".into(), json!("x".repeat(41)));
        i
    });
    assert!(too_long.unwrap_err().to_string().contains("at most 40"));
    // A recommended length above the maximum is refused.
    let spell = d.item(SetupKind::CardType, "Spell");
    let mut bad = spell.data.clone();
    for f in bad["fields"].as_array_mut().unwrap() {
        if f["id"] == "text" {
            f["recommendedLength"] = json!(50);
        }
    }
    assert!(setup::save_item(
        &d.p,
        SetupKind::CardType,
        ItemInput {
            id: Some(spell.id.clone()),
            name: spell.name.clone(),
            data: bad
        }
    )
    .is_err());

    // Element costs survive a CSV round trip by name.
    let csv = d.dir.path().join("spells.csv");
    let spell_id = d.id(SetupKind::CardType, "Spell");
    card_io::export_csv(
        &d.p,
        &CardQuery {
            card_type_ids: vec![spell_id],
            ids: vec![fb.id.clone()],
            ..Default::default()
        },
        &csv,
    )
    .unwrap();
    let text = std::fs::read_to_string(&csv).unwrap();
    assert!(
        text.contains("2 Fire; 1 Any") || text.contains("1 Any; 2 Fire"),
        "{text}"
    );
    let report = card_io::import(
        &d.p,
        &csv,
        CardImportOptions {
            on_conflict: card_io::ConflictPolicy::Copy,
            commit: true,
        },
    )
    .unwrap();
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let copy = cards::list(
        d.p.db(),
        &CardQuery {
            search: Some("Fireball".into()),
            ..Default::default()
        },
    )
    .unwrap()
    .into_iter()
    .find(|c| c.id != fb.id)
    .unwrap();
    assert_eq!(copy.values["mana"], json!({ fire: 2, "any": 1 }));
}

#[test]
fn rule_sets_share_templates_as_their_latest_version() {
    let a = Demo::new();
    let tpl = a.item(SetupKind::Template, "Spell frame");
    let mut data = tpl.data.clone();
    data["cornerRadius"] = json!(12);
    a.save_template(&tpl, data.clone());
    templates::publish(&a.p, &tpl.id, "").unwrap();
    data["cornerRadius"] = json!(99);
    a.save_template(&tpl, data); // unpublished draft: not shared

    let file = a.dir.path().join("rules.json");
    setup::ruleset::export(&a.p, &file).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let b = Project::create(dir.path(), "Other", "").unwrap();
    let opts = setup::ruleset::ImportOptions {
        include_rules: true,
        ..Default::default()
    };
    setup::ruleset::import(&b, &setup::ruleset::read_file(&file).unwrap(), opts).unwrap();
    let snap = setup::snapshot(b.db()).unwrap();
    let spell = snap
        .templates
        .iter()
        .find(|t| t.name == "Spell frame")
        .unwrap();
    assert_eq!(spell.data["cornerRadius"], json!(12.0));
    let info = snap
        .template_info
        .iter()
        .find(|i| i.id == spell.id)
        .unwrap();
    assert_eq!((info.latest_version, info.has_draft_changes), (1, false));
}

#[test]
fn card_images_are_written_only_as_png() {
    use base64::Engine;
    let dir = tempfile::tempdir().unwrap();
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let png = [b"\x89PNG\r\n\x1a\n".as_slice(), b"rest-of-file"].concat();
    let dest = dir.path().join("card.png");
    cardforge_core::images::write_png(
        &dest,
        &format!("data:image/png;base64,{}", b64(&png)),
        false,
    )
    .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), png);
    assert!(
        cardforge_core::images::write_png(&dest, &b64(&png), false).is_err(),
        "no silent overwrite"
    );
    cardforge_core::images::write_png(&dest, &b64(&png), true).unwrap();
    assert!(
        cardforge_core::images::write_png(&dir.path().join("x.png"), &b64(b"<html>"), false)
            .is_err()
    );
    assert!(
        cardforge_core::images::write_png(&dir.path().join("x.exe"), &b64(&png), false).is_err()
    );
}

#[test]
fn richer_components_are_saved_checked_and_count_their_icons() {
    use cardforge_core::assets::{self, AssetKind, ImportOptions, ImportOutcome};
    let d = Demo::new();
    let icon_file = d.dir.path().join("flame.svg");
    std::fs::write(&icon_file, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M5 0L10 10H0Z"/></svg>"#).unwrap();
    let icon = match assets::import(&d.p, &icon_file, AssetKind::Icons, ImportOptions::default())
        .unwrap()
    {
        ImportOutcome::Imported { asset } => asset,
        other => panic!("{other:?}"),
    };
    let tpl = d.item(SetupKind::Template, "Unit frame");
    let mut data = tpl.data.clone();
    let comps = data["components"].as_array_mut().unwrap();
    comps.push(json!({
        "id": "badge", "kind": "text", "shape": "shield", "group": "group_1",
        "fill": {"type": "element", "fallback": "#888888"},
        "gradient": {"to": {"type": "fixed", "color": "#000000"}, "angle": 90},
        "shadow": {"color": {"type": "fixed", "color": "#000000"}, "blur": 8, "x": 0, "y": 4, "opacity": 0.5},
        "font": {"outline": {"type": "fixed", "color": "#111111"}, "outlineWidth": 3, "letterSpacing": 2,
                 "shadow": {"color": {"type": "element", "fallback": "#ffffff"}, "blur": 6, "x": 0, "y": 0, "opacity": 0.8}}
    }));
    comps.push(json!({ "id": "flame", "kind": "shape", "shape": "custom", "shapeAssetId": icon.id, "group": "group_1",
                       "fill": {"type": "element", "fallback": "#888888"} }));
    let saved = d.save_template(&tpl, data.clone());
    let t: TemplateData = serde_json::from_value(saved.data.clone()).unwrap();
    let badge = t.components.iter().find(|c| c.id == "badge").unwrap();
    assert_eq!(badge.shape, ShapeKind::Shield);
    assert_eq!(badge.gradient.as_ref().unwrap().angle, 90.0);
    assert_eq!(badge.font.outline_width, 3.0);
    assert_eq!(badge.group.as_deref(), Some("group_1"));

    // The icon is in use, so it cannot be removed from the project.
    let err = assets::remove(&d.p, &icon.id, true)
        .unwrap_err()
        .to_string();
    assert!(err.contains("still used"), "{err}");

    // "All element colors" and up to 5 colors in a gradient.
    let mut multi = data.clone();
    let n = multi["components"].as_array().unwrap().len();
    multi["components"][n - 2]["fill"] = json!({"type": "elements", "fallback": "#888888"});
    multi["components"][n - 2]["gradient"] = json!({"stops": [{"type": "fixed", "color": "#000000"}, {"type": "elements", "fallback": "#111111"}], "angle": 90, "sharp": true});
    let saved = d.save_template(&tpl, multi.clone());
    assert_eq!(
        saved.data["components"][n - 2]["gradient"]["stops"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    multi["components"][n - 2]["gradient"]["stops"] =
        Value::Array(vec![json!({"type": "fixed", "color": "#000000"}); 5]);
    let r = setup::save_item(
        &d.p,
        SetupKind::Template,
        ItemInput {
            id: Some(tpl.id.clone()),
            name: tpl.name.clone(),
            data: multi,
        },
    );
    assert!(r.unwrap_err().to_string().contains("at most 5 colors"));

    // Out-of-range effects and bad group keys are refused.
    for (path, value) in [
        ("shadow", json!({"blur": 9999})),
        ("group", json!("no spaces")),
        (
            "gradient",
            json!({"to": {"type": "fixed", "color": "black"}}),
        ),
    ] {
        let mut bad = data.clone();
        let last = bad["components"].as_array_mut().unwrap().len() - 2;
        bad["components"][last][path] = value;
        let r = setup::save_item(
            &d.p,
            SetupKind::Template,
            ItemInput {
                id: Some(tpl.id.clone()),
                name: tpl.name.clone(),
                data: bad,
            },
        );
        assert!(r.is_err(), "{path} should be refused");
    }
}

#[test]
fn print_sheets_record_their_resolution() {
    use base64::Engine;
    // A 1 x 1 PNG.
    let one = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("sheet.png");
    cardforge_core::images::write_png_at(&dest, one, false, Some(300)).unwrap();
    let out = std::fs::read(&dest).unwrap();
    // pHYs follows IHDR: 8 signature + 25 IHDR bytes.
    assert_eq!(&out[37..41], b"pHYs");
    assert_eq!(u32::from_be_bytes(out[41..45].try_into().unwrap()), 11811);
    assert_eq!(u32::from_be_bytes(out[45..49].try_into().unwrap()), 11811);
    assert_eq!(out[49], 1);
    let crc = crc32fast::hash(&out[37..50]);
    assert_eq!(u32::from_be_bytes(out[50..54].try_into().unwrap()), crc);
    let raw = base64::engine::general_purpose::STANDARD
        .decode(one)
        .unwrap();
    assert_eq!(out.len(), raw.len() + 21);
    // Setting it again replaces it rather than adding a second one.
    let twice = cardforge_core::images::with_dpi(&out, 600).unwrap();
    assert_eq!(twice.len(), out.len());
    assert_eq!(u32::from_be_bytes(twice[41..45].try_into().unwrap()), 23622);
    // A truncated file is refused.
    assert!(cardforge_core::images::with_dpi(&out[..out.len() - 3], 300).is_err());
}

#[test]
fn back_sides_are_pinned_and_updated_like_fronts() {
    let d = Demo::new();
    let tpl = d.item(SetupKind::Template, "Spell frame");
    let before = d.info("Spell frame").card_count;
    let scout = d.card("Ember Scout");
    let mut values = scout.values.clone();
    values.insert(
        "$back".into(),
        json!({"templateId": tpl.id, "values": {"rules": "The rest of the story."}}),
    );
    let scout = d.edit(&scout, |i| i.values = values);
    let back = cardforge_core::setup::back::of_values(&scout.values).unwrap();
    assert_eq!(
        back.template_version,
        Some(1),
        "pinned to the latest version"
    );
    assert_eq!(
        d.info("Spell frame").card_count,
        before + 1,
        "counted with the fronts"
    );

    // A new version reaches the back side only when applied.
    let mut data = tpl.data.clone();
    data["components"]
        .as_array_mut()
        .unwrap()
        .retain(|c| c["id"] != "rarity");
    d.save_template(&tpl, data);
    assert_eq!(templates::publish(&d.p, &tpl.id, "").unwrap(), 2);
    let preview = templates::update_preview(d.p.db(), &tpl.id, 2).unwrap();
    let back_id = format!("{}#back", scout.id);
    let row = preview.cards.iter().find(|c| c.card_id == back_id).unwrap();
    assert_eq!(row.name, "Ember Scout (back)");
    templates::apply_version(&d.p, &tpl.id, 2, Some(std::slice::from_ref(&back_id))).unwrap();
    let scout = d.card("Ember Scout");
    let back = cardforge_core::setup::back::of_values(&scout.values).unwrap();
    assert_eq!(back.template_version, Some(2));
    assert_eq!(
        scout.template_version,
        Some(1),
        "the front stays where it was"
    );
    // The template can't be deleted while the back side uses it.
    let other = d.item(SetupKind::Template, "Spell frame");
    assert!(setup::delete_item(&d.p, SetupKind::Template, &other.id, true).is_err());
}
