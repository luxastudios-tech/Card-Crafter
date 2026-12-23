//! The creator's own tools: card notes, saved documents, where a card is
//! used, find and replace, and deck versions.

use cardforge_core::decks::{self, versions, DeckEntry, DeckInput};
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardQuery};
use cardforge_core::setup::model::*;
use cardforge_core::setup::studio::{self, CardNotes, ChangeRef, FindReplace, Todo};
use cardforge_core::setup::{self, demo};
use serde_json::json;

struct T {
    _dir: tempfile::TempDir,
    p: Project,
}

fn new() -> T {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Studio Test", "").unwrap();
    demo::add(&p).unwrap();
    T { _dir: d, p }
}

impl T {
    fn card(&self, name: &str) -> Card {
        cards::list(self.p.db(), &CardQuery::default())
            .unwrap()
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
    }
}

fn find(find: &str, replace: &str) -> FindReplace {
    FindReplace {
        find: find.into(),
        replace: replace.into(),
        match_case: false,
        whole_words: false,
        names: true,
        ids: vec![],
    }
}

#[test]
fn notes_are_private_and_filterable() {
    let t = new();
    let scout = t.card("Ember Scout");
    let saved = studio::save_notes(
        &t.p,
        &scout.id,
        CardNotes {
            text: "SECRET-IDEA maybe too strong\n".into(),
            todos: vec![
                Todo {
                    text: " new art ".into(),
                    done: false,
                },
                Todo {
                    text: "  ".into(),
                    done: false,
                },
            ],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(saved.text, "SECRET-IDEA maybe too strong");
    assert_eq!(saved.todos.len(), 1);
    assert_eq!(saved.todos[0].text, "new art");
    // The card itself did not change, and still counts as demo content.
    let after = t.card("Ember Scout");
    assert_eq!(after.updated_at, scout.updated_at);
    assert!(after.is_demo);
    let filtered = |has_notes, open_todos| {
        cards::query(
            t.p.db(),
            &CardQuery {
                has_notes,
                open_todos,
                ..Default::default()
            },
        )
        .unwrap()
        .total
    };
    assert_eq!((filtered(true, false), filtered(false, true)), (1, 1));
    // Never in a card file or a rule set, nor found by search.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cards.json");
    setup::card_io::export_json(&t.p, &CardQuery::default(), &file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("Ember Scout") && !text.contains("SECRET-IDEA"));
    let hits = cards::query(
        t.p.db(),
        &CardQuery {
            search: Some("SECRET".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(hits.total, 0);
    // Editing the card keeps them; a copy starts without any.
    let mut input = cards::CardInput::values_only(
        Some(scout.id.clone()),
        scout.card_type_id.clone(),
        scout.name.clone(),
        scout.values.clone(),
    );
    input.name = "Ember Scout II".into();
    cards::save(&t.p, input).unwrap();
    let copy = cards::duplicate(&t.p, std::slice::from_ref(&scout.id)).unwrap();
    let all = studio::notes(t.p.db()).unwrap();
    assert!(all.contains_key(&scout.id) && !all.contains_key(&copy[0].id));
    // Everything ticked off: no open to-dos, still a note.
    studio::save_notes(
        &t.p,
        &scout.id,
        CardNotes {
            todos: vec![Todo {
                text: "new art".into(),
                done: true,
            }],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!((filtered(true, false), filtered(false, true)), (1, 0));
    studio::save_notes(&t.p, &scout.id, CardNotes::default()).unwrap();
    assert!(studio::notes(t.p.db()).unwrap().is_empty());
    assert!(studio::save_notes(&t.p, "nope", CardNotes::default()).is_err());
}

#[test]
fn documents_are_kept_by_name() {
    let t = new();
    assert_eq!(studio::document(t.p.db(), "searches").unwrap(), None);
    studio::save_document(&t.p, "searches", &json!([1])).unwrap();
    studio::save_document(&t.p, "searches", &json!([2])).unwrap();
    assert_eq!(
        studio::document(t.p.db(), "searches").unwrap(),
        Some(json!([2]))
    );
    assert!(studio::save_document(&t.p, "Not a name", &json!(1)).is_err());
}

#[test]
fn where_used_lists_decks_packs_cards_and_setup() {
    let t = new();
    let scout = t.card("Ember Scout");
    let other = t.card("Fireball");
    decks::save(
        &t.p,
        DeckInput {
            name: "Uses it".into(),
            cards: vec![DeckEntry {
                card_id: scout.id.clone(),
                count: 3,
            }],
            leader_id: Some(scout.id.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    let mut rules = setup::snapshot(t.p.db()).unwrap().rules;
    rules.packs.enabled = true;
    rules.packs.locked_cards = vec![scout.id.clone()];
    rules.packs.packs = vec![CardPack {
        id: uuid::Uuid::new_v4().to_string(),
        name: "Starter pack".into(),
        cards_per_pack: 1,
        cards: vec![scout.id.clone(), other.id.clone()],
        ..Default::default()
    }];
    setup::save_rules(&t.p, &rules).unwrap();
    let used = studio::where_used(&t.p, &scout.id).unwrap();
    let has = |kind: &str, name: &str, detail: &str| {
        assert!(
            used.iter()
                .any(|u| u.kind == kind && u.name == name && u.detail == detail),
            "{kind} {name} {detail}: {used:?}"
        )
    };
    has("deck", "Uses it", "leader, 3 copies");
    has("pack", "Starter pack", "in the pack's cards");
    has("rules", "Card packs", "has to be pulled from a pack");
    assert!(!used.iter().any(|u| u.name == "Game rules"));
    assert!(studio::where_used(&t.p, &uuid::Uuid::new_v4().to_string()).is_err());
}

#[test]
fn replacing_text_respects_case_and_whole_words() {
    let q = |find: &str, replace: &str, match_case, whole_words| FindReplace {
        match_case,
        whole_words,
        ..self::find(find, replace)
    };
    let r = |t: &str, q: FindReplace| studio::replace_text(t, &q);
    assert_eq!(
        r("Burn the burned", q("burn", "scorch", false, false)).unwrap(),
        "scorch the scorched"
    );
    assert_eq!(
        r("Burn the burned", q("burn", "scorch", false, true)).unwrap(),
        "scorch the burned"
    );
    assert_eq!(
        r("Burn the burned", q("burn", "scorch", true, false)).unwrap(),
        "Burn the scorched"
    );
    assert_eq!(r("É and é", q("é", "e", false, false)).unwrap(), "e and e");
    assert_eq!(r("aaa", q("aa", "b", false, false)).unwrap(), "ba");
    assert_eq!(
        r("2 damage.", q("damage.", "harm.", false, true)).unwrap(),
        "2 harm."
    );
    assert_eq!(r("same", q("same", "same", true, false)), None);
    assert_eq!(r("nothing", q("x", "y", false, false)), None);
}

#[test]
fn find_replace_previews_then_changes_only_what_was_picked() {
    let t = new();
    let q = find("ember", "Cinder");
    let preview = studio::find_replace(&t.p, &q, None, false).unwrap();
    assert!(preview.cards > 1);
    assert!(preview.problems.is_empty());
    assert_eq!(
        t.card("Ember Scout").name,
        "Ember Scout",
        "a preview saves nothing"
    );
    let scout = t.card("Ember Scout");
    let only = [ChangeRef {
        card_id: scout.id.clone(),
        place: "name".into(),
    }];
    let done = studio::find_replace(&t.p, &q, Some(&only), true).unwrap();
    assert_eq!((done.cards, done.changes.len()), (1, 1));
    let renamed = cards::get(t.p.db(), &scout.id).unwrap();
    assert_eq!(renamed.name, "Cinder Scout");
    assert_eq!(renamed.values, scout.values);
    let again = studio::find_replace(&t.p, &q, None, false).unwrap();
    assert_eq!(again.changes.len(), preview.changes.len() - 1);
    // A name that would get too long is reported and left alone.
    let long = find("Cinder Scout", &"x".repeat(80));
    let r = studio::find_replace(&t.p, &long, None, true).unwrap();
    assert_eq!((r.cards, r.problems.len()), (0, 1));
    assert_eq!(
        cards::get(t.p.db(), &scout.id).unwrap().name,
        "Cinder Scout"
    );
    assert!(studio::find_replace(&t.p, &find("", "x"), None, false).is_err());
}

#[test]
fn find_replace_reaches_the_back_side() {
    let t = new();
    let c = t.card("Ember Scout");
    let ty = setup::snapshot(t.p.db())
        .unwrap()
        .card_types
        .into_iter()
        .find(|i| i.id == c.card_type_id)
        .unwrap();
    let ty: CardTypeData = serde_json::from_value(ty.data).unwrap();
    let field = ty
        .fields
        .iter()
        .find(|f| matches!(f.kind, FieldKind::Text | FieldKind::LongText))
        .unwrap()
        .id
        .clone();
    let mut values = c.values.clone();
    values.insert(
        "$back".into(),
        json!({ "mode": "info", "name": "Zebra side", "values": { field.clone(): "A zebra text" } }),
    );
    cards::save(
        &t.p,
        cards::CardInput::values_only(Some(c.id.clone()), c.card_type_id, c.name, values),
    )
    .unwrap();
    let r = studio::find_replace(&t.p, &find("zebra", "horse"), None, true).unwrap();
    assert_eq!((r.cards, r.changes.len()), (1, 2));
    let back = &cards::get(t.p.db(), &c.id).unwrap().values["$back"];
    assert_eq!(back["name"], "horse side");
    assert_eq!(back["values"][&field], "A horse text");
}

#[test]
fn deck_versions_are_kept_noted_compared_and_restored() {
    let t = new();
    let (a, b) = (t.card("Ember Scout").id, t.card("Fireball").id);
    let entry = |id: &str, count| DeckEntry {
        card_id: id.into(),
        count,
    };
    let input = |id: Option<String>, cards| DeckInput {
        id,
        name: "Versions".into(),
        cards,
        ..Default::default()
    };
    let d = decks::save(&t.p, input(None, vec![entry(&a, 2)])).unwrap();
    assert_eq!(versions::list(t.p.db(), &d.id).unwrap().len(), 1);
    // Saving without a change adds nothing.
    decks::save(&t.p, input(Some(d.id.clone()), vec![entry(&a, 2)])).unwrap();
    assert_eq!(versions::list(t.p.db(), &d.id).unwrap().len(), 1);
    versions::set_note(&t.p, &d.id, None, "First try").unwrap();
    decks::save(&t.p, input(Some(d.id.clone()), vec![entry(&b, 4)])).unwrap();
    let list = versions::list(t.p.db(), &d.id).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].cards, vec![entry(&b, 4)]);
    assert_eq!(
        (list[1].note.as_str(), list[1].cards.clone()),
        ("First try", vec![entry(&a, 2)])
    );
    let back = versions::restore(&t.p, &d.id, list[1].id).unwrap();
    assert_eq!(back.cards, vec![entry(&a, 2)]);
    // The state before the restore is still there.
    let list = versions::list(t.p.db(), &d.id).unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[1].cards, vec![entry(&b, 4)]);
    // Old versions without a note make room; noted ones stay.
    for n in 1..=(versions::MAX_UNNAMED as u32 + 5) {
        decks::save(&t.p, input(Some(d.id.clone()), vec![entry(&b, n % 90 + 1)])).unwrap();
    }
    let list = versions::list(t.p.db(), &d.id).unwrap();
    assert_eq!(list.len(), versions::MAX_UNNAMED + 1);
    assert_eq!(list.last().unwrap().note, "First try");
    // Another deck's version is refused, and versions go with their deck.
    let other = decks::duplicate(&t.p, &d.id).unwrap();
    assert!(versions::restore(&t.p, &other.id, list[0].id).is_err());
    decks::delete(&t.p, &d.id, true).unwrap();
    assert!(versions::list(t.p.db(), &d.id).unwrap().is_empty());
    assert_eq!(versions::list(t.p.db(), &other.id).unwrap().len(), 1);
}

#[test]
fn a_deck_from_before_versions_keeps_its_first_state() {
    let t = new();
    let a = t.card("Ember Scout").id;
    decks::add_demo(&t.p).unwrap();
    let d = decks::list(t.p.db()).unwrap().remove(0);
    t.p.db()
        .conn()
        .execute("DELETE FROM deck_versions", [])
        .unwrap();
    decks::save(
        &t.p,
        DeckInput {
            id: Some(d.id.clone()),
            name: d.name.clone(),
            cards: vec![DeckEntry {
                card_id: a,
                count: 1,
            }],
            ..Default::default()
        },
    )
    .unwrap();
    let list = versions::list(t.p.db(), &d.id).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].cards, d.cards);
}

#[test]
fn cards_move_over_the_status_board() {
    let t = new();
    let (scout, before) = (t.card("Ember Scout"), t.card("Ember Scout").updated_at);
    let ids = [scout.id.clone()];
    let find = |status: &str| {
        cards::list(
            t.p.db(),
            &CardQuery {
                status: Some(status.into()),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let all = find("").len();
    assert_eq!(studio::board(t.p.db()).unwrap()[1].name, "Needs art");
    studio::set_status(&t.p, &ids, Some("testing")).unwrap();
    assert!(studio::set_status(&t.p, &ids, Some("nowhere")).is_err());
    assert_eq!(find("testing")[0].id, scout.id);
    assert_eq!(find("").len(), all - 1);
    assert_eq!(t.card("Ember Scout").updated_at, before);

    // A status is not a note, and saving notes does not move the card.
    let noted = CardQuery {
        has_notes: true,
        ..Default::default()
    };
    assert!(cards::list(t.p.db(), &noted).unwrap().is_empty());
    let note = CardNotes {
        text: "Hm".into(),
        ..Default::default()
    };
    studio::save_notes(&t.p, &scout.id, note).unwrap();
    assert_eq!(find("testing").len(), 1);
    assert_eq!(cards::list(t.p.db(), &noted).unwrap().len(), 1);

    // Removing a column takes its cards off the board and keeps their notes.
    let mut cols = studio::board(t.p.db()).unwrap();
    cols.retain(|c| c.id != "testing");
    cols[0].name = " Rough idea ".into();
    assert_eq!(
        studio::save_board(&t.p, &cols).unwrap()[0].name,
        "Rough idea"
    );
    assert_eq!(studio::board(t.p.db()).unwrap().len(), 3);
    let n = &studio::notes(t.p.db()).unwrap()[&scout.id];
    assert_eq!((n.status.as_deref(), n.text.as_str()), (None, "Hm"));
    cols[1].name = "rough IDEA".into();
    assert!(studio::save_board(&t.p, &cols).is_err());
    assert!(studio::save_board(&t.p, &[]).is_err());
}
