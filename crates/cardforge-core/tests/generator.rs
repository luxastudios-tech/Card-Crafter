//! The card generator: planning, budgets, abilities, creating and undoing
//! batches, the "needs ability" tag, and recipes.

use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardQuery};
use cardforge_core::setup::generator::{self as gen, AbilityRule, Range, Recipe, Weighted};
use cardforge_core::setup::model::*;
use cardforge_core::setup::{self, demo};
use serde_json::{json, Value};
use std::time::Instant;

struct Demo {
    _dir: tempfile::TempDir,
    p: Project,
    snap: setup::SetupSnapshot,
}

impl Demo {
    fn new() -> Demo {
        let d = tempfile::tempdir().unwrap();
        let p = Project::create(d.path(), "Generator Test", "").unwrap();
        demo::add(&p).unwrap();
        let snap = setup::snapshot(p.db()).unwrap();
        Demo { _dir: d, p, snap }
    }
    fn id(&self, list: &[SetupItem], name: &str) -> String {
        list.iter()
            .find(|i| i.name == name)
            .unwrap_or_else(|| panic!("{name}"))
            .id
            .clone()
    }
    fn unit(&self) -> String {
        self.id(&self.snap.card_types, "Unit")
    }
    fn spell(&self) -> String {
        self.id(&self.snap.card_types, "Spell")
    }
    /// The default recipe, making only Units and Spells.
    fn recipe(&self) -> Recipe {
        let mut r = gen::default_recipe(self.p.db()).unwrap();
        r.card_types = vec![
            Weighted {
                id: self.unit(),
                weight: 3.0,
                bonus: 0.0,
            },
            Weighted {
                id: self.spell(),
                weight: 1.0,
                bonus: 0.0,
            },
        ];
        r
    }
    fn count(&self, q: CardQuery) -> usize {
        cards::query(self.p.db(), &q).unwrap().total
    }
}

fn element_list(c: &gen::GeneratedCard) -> Vec<String> {
    match c.values.get("element") {
        Some(Value::Array(a)) => a.iter().map(|x| x.as_str().unwrap().to_string()).collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => vec![],
    }
}

#[test]
fn same_seed_same_cards_and_exact_shares() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.count = 40;
    r.hybrid_share = 25.0;
    r.colorless_share = 0.0;
    let a = gen::preview(d.p.db(), &r, Some(11)).unwrap();
    let b = gen::preview(d.p.db(), &r, Some(11)).unwrap();
    let c = gen::preview(d.p.db(), &r, Some(12)).unwrap();
    assert_eq!(a.cards, b.cards, "same recipe and seed give the same cards");
    assert_ne!(a.cards, c.cards);
    assert_eq!(a.cards.len(), 40);

    // Types 3:1, rarities 60/30/10 exactly.
    let units = a
        .cards
        .iter()
        .filter(|c| c.card_type_id == d.unit())
        .count();
    assert_eq!(units, 30);
    let rar = |n: &str| {
        let id = d.id(&d.snap.rarities, n);
        a.cards
            .iter()
            .filter(|c| c.values.get("rarity") == Some(&json!(id)))
            .count()
    };
    assert_eq!((rar("Common"), rar("Uncommon"), rar("Rare")), (24, 12, 4));
    assert_eq!(a.summary.by_rarity.values().sum::<usize>(), 40);

    // A quarter of each type's cards are hybrids; every card is valid.
    let hybrids = a.cards.iter().filter(|c| element_list(c).len() > 1).count();
    assert_eq!(
        hybrids, 11,
        "25% of 30 Units (8) and of 10 Spells (3), rounded per type: {hybrids}"
    );
    for c in &a.cards {
        assert!(c.problems.is_empty(), "{}: {:?}", c.name, c.problems);
        assert!(!c.name.is_empty());
    }
    let names: std::collections::HashSet<String> =
        a.cards.iter().map(|c| c.name.to_lowercase()).collect();
    assert_eq!(names.len(), 40, "names are unique");
}

#[test]
fn hybrids_follow_allowed_pairs_and_pay_with_their_elements() {
    let d = Demo::new();
    let fire = d.id(&d.snap.elements, "Fire");
    let air = d.id(&d.snap.elements, "Air");
    let water = d.id(&d.snap.elements, "Water");
    let mut r = d.recipe();
    r.count = 20;
    r.elements = vec![
        Weighted {
            id: fire.clone(),
            weight: 1.0,
            bonus: 0.0,
        },
        Weighted {
            id: air.clone(),
            weight: 1.0,
            bonus: 0.0,
        },
        Weighted {
            id: water.clone(),
            weight: 1.0,
            bonus: 0.0,
        },
    ];
    r.hybrid_share = 100.0;
    r.hybrid_sets = vec![vec![fire.clone(), air.clone()]];
    r.cost.min = 3;
    r.cost.max = 3;
    let p = gen::preview(d.p.db(), &r, Some(3)).unwrap();
    for c in &p.cards {
        assert_eq!(
            element_list(c),
            vec![fire.clone(), air.clone()],
            "{}",
            c.name
        );
        let cost = c.values["cost"].as_object().unwrap();
        assert!(
            cost.contains_key(&fire) && cost.contains_key(&air),
            "{cost:?}"
        );
        assert_eq!(cost.values().map(|v| v.as_i64().unwrap()).sum::<i64>(), 3);
        assert!(c.points.iter().any(|l| l.label.contains("2 elements")));
    }
}

#[test]
fn colorless_cards_cost_any() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.card_types = vec![Weighted {
        id: d.unit(),
        weight: 1.0,
        bonus: 0.0,
    }];
    r.count = 10;
    r.colorless_share = 100.0;
    let p = gen::preview(d.p.db(), &r, Some(5)).unwrap();
    for c in &p.cards {
        assert!(element_list(c).is_empty());
        let cost = c.values["cost"].as_object().unwrap();
        assert!(cost.keys().all(|k| k == "any"), "{cost:?}");
    }
}

#[test]
fn the_power_slider_moves_budgets_or_costs() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.count = 60;
    r.power.variety = "low".into();
    let avg = |r: &Recipe| {
        gen::preview(d.p.db(), r, Some(21))
            .unwrap()
            .summary
            .average_budget
    };
    let same = avg(&r);
    r.power.slider = 3;
    let strong = avg(&r);
    r.power.slider = -2;
    let weak = avg(&r);
    assert!(
        (strong / same - 1.3).abs() < 0.05,
        "+30%: {same} -> {strong}"
    );
    assert!((weak / same - 0.8).abs() < 0.05, "-20%: {same} -> {weak}");

    // Through cost: same budgets, cheaper cards.
    r.power.slider = 3;
    r.power.apply_to = "cost".into();
    let p = gen::preview(d.p.db(), &r, Some(21)).unwrap();
    assert!((p.summary.average_budget - same).abs() < 0.2);
    let total = |p: &gen::Preview| -> i64 {
        p.cards
            .iter()
            .map(|c| {
                c.values["cost"]
                    .as_object()
                    .unwrap()
                    .values()
                    .map(|v| v.as_i64().unwrap())
                    .sum::<i64>()
            })
            .sum()
    };
    r.power.slider = 0;
    let base = gen::preview(d.p.db(), &r, Some(21)).unwrap();
    assert!(total(&p) < total(&base), "{} < {}", total(&p), total(&base));
}

#[test]
fn rarer_cards_get_more_points_and_calibration_reads_the_demo() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.card_types = vec![Weighted {
        id: d.unit(),
        weight: 1.0,
        bonus: 0.0,
    }];
    r.count = 30;
    r.cost.min = 3;
    r.cost.max = 3;
    r.power.variety = "low".into();
    for w in r.rarities.iter_mut() {
        w.weight = 1.0;
    }
    r.rarities[2].bonus = 0.5;
    let p = gen::preview(d.p.db(), &r, Some(8)).unwrap();
    let rare = d.id(&d.snap.rarities, "Rare");
    let common = d.id(&d.snap.rarities, "Common");
    let avg = |id: &str| {
        let l: Vec<f64> = p
            .cards
            .iter()
            .filter(|c| c.slot.rarity_id.as_deref() == Some(id))
            .map(|c| c.budget)
            .collect();
        l.iter().sum::<f64>() / l.len() as f64
    };
    assert!(
        avg(&rare) > avg(&common) * 1.35,
        "{} vs {}",
        avg(&rare),
        avg(&common)
    );
    let cal = p
        .calibration
        .iter()
        .find(|c| c.card_type_id == d.unit())
        .unwrap();
    assert!(cal.used && cal.cards >= 8, "{cal:?}");
    assert!(cal.per_cost > 0.5 && cal.per_cost < 4.0, "{cal:?}");
}

#[test]
fn keywords_respect_limits_and_values() {
    let d = Demo::new();
    let air = d.id(&d.snap.elements, "Air");
    let flying = d.id(&d.snap.keywords, "Flying");
    let rally = d.id(&d.snap.keywords, "Rally");
    let mut r = d.recipe();
    r.count = 60;
    r.keywords_per_card = Range { min: 2, max: 2 };
    for k in r.keywords.iter_mut() {
        if k.keyword_id == flying {
            k.element_ids = vec![air.clone()];
            k.weight = 5.0;
        }
        if k.keyword_id == rally {
            k.value = Range { min: 2, max: 3 };
        }
    }
    let p = gen::preview(d.p.db(), &r, Some(4)).unwrap();
    let mut saw_rally = false;
    for c in &p.cards {
        let Some(kws) = c.values.get("keywords") else {
            continue;
        };
        for k in kws.as_array().unwrap() {
            if k.as_str() == Some(flying.as_str()) {
                assert!(element_list(c).contains(&air), "{} has Flying", c.name);
            }
            if k.get("id").and_then(|v| v.as_str()) == Some(rally.as_str()) {
                let v = k["values"]
                    .as_object()
                    .unwrap()
                    .values()
                    .next()
                    .unwrap()
                    .as_i64()
                    .unwrap();
                assert!((1..=3).contains(&v));
                saw_rally = true;
            }
        }
        assert_ne!(c.card_type_id, d.spell(), "Spells have no keywords field");
    }
    assert!(saw_rally);
}

#[test]
fn simple_abilities_are_real_abilities() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.count = 80;
    r.abilities_per_card = Range { min: 1, max: 1 };
    r.abilities = gen::PATTERNS
        .iter()
        .filter(|p| **p != "custom")
        .map(|p| AbilityRule {
            pattern: p.to_string(),
            weight: 1.0,
            amount: Range { min: 1, max: 2 },
            target: if *p == "damage" {
                "card".into()
            } else {
                String::new()
            },
            ..Default::default()
        })
        .collect();
    let p = gen::preview(d.p.db(), &r, Some(9)).unwrap();
    assert!(
        p.warnings.iter().all(|w| !w.contains("not generated")),
        "{:?}",
        p.warnings
    );
    let mut names = std::collections::HashSet::new();
    for c in &p.cards {
        assert!(c.problems.is_empty(), "{}: {:?}", c.name, c.problems);
        if let Some(Value::Array(a)) = c.values.get("abilities") {
            for ab in a {
                names.insert(ab["name"].as_str().unwrap().to_string());
                assert!(!ab["text"].as_str().unwrap().is_empty());
            }
            let text = c.values["text"].as_str().unwrap();
            assert!(text.ends_with('.'), "{text}");
        }
    }
    assert!(names.len() >= 8, "most patterns appear: {names:?}");

    // They save and pass the core's checks.
    let rep = gen::create(&d.p, "abilities", p.seed, &p.cards).unwrap();
    assert_eq!(rep.created, 80, "{:?}", rep.skipped);
}

#[test]
fn custom_abilities_copied_from_a_card() {
    let d = Demo::new();
    let fireball = cards::list(
        d.p.db(),
        &CardQuery {
            search: Some("Fireball".into()),
            ..Default::default()
        },
    )
    .unwrap()
    .into_iter()
    .find(|c| c.name == "Fireball")
    .unwrap();
    let ab = fireball.values["abilities"][0].clone();
    let mut r = d.recipe();
    r.card_types = vec![Weighted {
        id: d.spell(),
        weight: 1.0,
        bonus: 0.0,
    }];
    r.count = 6;
    r.abilities = vec![AbilityRule {
        pattern: "custom".into(),
        weight: 1.0,
        points: 5.0,
        ability: Some(ab.clone()),
        text: "Deal 3 damage to a Unit.".into(),
        ..Default::default()
    }];
    r.abilities_per_card = Range { min: 1, max: 1 };
    r.cost.min = 2;
    r.cost.max = 2;
    let p = gen::preview(d.p.db(), &r, Some(1)).unwrap();
    let ids: Vec<String> = p
        .cards
        .iter()
        .map(|c| c.values["abilities"][0]["id"].as_str().unwrap().to_string())
        .collect();
    for c in &p.cards {
        let a = &c.values["abilities"][0];
        assert_eq!(a["steps"], ab["steps"]);
        assert_eq!(c.values["text"], json!("Deal 3 damage to a Unit."));
        assert!(c.points.iter().any(|l| l.points == 5.0));
    }
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "each copy gets its own ability id");
}

#[test]
fn create_notes_filters_and_undo() {
    let d = Demo::new();
    let before = d.count(CardQuery::default());
    let mut r = d.recipe();
    r.count = 20;
    r.custom_ability_share = 25.0;
    r.custom_ability_points = 3.0;
    let p = gen::preview(d.p.db(), &r, Some(2)).unwrap();
    assert_eq!(p.summary.needs_ability, 5);
    let tagged: Vec<&gen::GeneratedCard> =
        p.cards.iter().filter(|c| c.slot.needs_ability).collect();
    assert!(tagged.iter().all(|c| c.reserved == 3.0));

    let rep = gen::create(&d.p, "Test batch", p.seed, &p.cards).unwrap();
    assert_eq!(rep.created, 20);
    assert_eq!(d.count(CardQuery::default()), before + 20);
    assert_eq!(
        d.count(CardQuery {
            generated_batch: Some(rep.batch_id.clone()),
            ..Default::default()
        }),
        20
    );
    assert_eq!(
        d.count(CardQuery {
            needs_ability: true,
            ..Default::default()
        }),
        5
    );
    let n = gen::notes(d.p.db(), &rep.card_ids[0]).unwrap().unwrap();
    assert_eq!(n.batch_id, rep.batch_id);
    assert_eq!(n.recipe, "Test batch");
    assert!(
        gen::notes(d.p.db(), &before_card(&d)).unwrap().is_none(),
        "other cards have none"
    );

    // Adding an ability by hand ends the tag; clearing it does too.
    let needs = cards::list(
        d.p.db(),
        &CardQuery {
            needs_ability: true,
            ..Default::default()
        },
    )
    .unwrap();
    let first = needs[0].clone();
    let mut values = first.values.clone();
    let mut list = values
        .get("abilities")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    list.push(json!({"abilityVersion": 1, "id": uuid::Uuid::new_v4().to_string(), "name": "Mine",
        "trigger": {"event": "played", "source": {"who": "this"}},
        "steps": [{"do": "effect", "effect": "cardforge.draw", "target": "controller", "params": {"count": 1}}]}));
    values.insert("abilities".into(), Value::Array(list));
    cards::save(
        &d.p,
        cards::CardInput::values_only(
            Some(first.id.clone()),
            first.card_type_id.clone(),
            first.name.clone(),
            values,
        ),
    )
    .unwrap();
    assert_eq!(
        d.count(CardQuery {
            needs_ability: true,
            ..Default::default()
        }),
        4
    );
    gen::clear_needs_ability(&d.p, &[needs[1].id.clone()]).unwrap();
    assert_eq!(
        d.count(CardQuery {
            needs_ability: true,
            ..Default::default()
        }),
        3
    );

    // Undo keeps the edited card unless asked.
    let b = gen::batches(d.p.db()).unwrap();
    assert_eq!(b.len(), 1);
    assert_eq!((b[0].cards, b[0].edited), (20, 1));
    assert_eq!(gen::undo_batch(&d.p, &rep.batch_id, false).unwrap(), 19);
    assert_eq!(d.count(CardQuery::default()), before + 1);
    assert_eq!(gen::undo_batch(&d.p, &rep.batch_id, true).unwrap(), 1);
    assert_eq!(d.count(CardQuery::default()), before);
    assert_eq!(
        d.count(CardQuery {
            trashed: true,
            ..Default::default()
        }),
        20,
        "undo moves cards to the trash"
    );
    assert!(gen::batches(d.p.db()).unwrap().is_empty());
}

fn before_card(d: &Demo) -> String {
    cards::list(
        d.p.db(),
        &CardQuery {
            search: Some("Fireball".into()),
            ..Default::default()
        },
    )
    .unwrap()
    .into_iter()
    .find(|c| c.name == "Fireball")
    .unwrap()
    .id
}

#[test]
fn names_never_clash_with_existing_cards() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.count = 30;
    r.names.first = vec![gen::WordList {
        key: String::new(),
        words: vec!["Same".into()],
    }];
    r.names.last = vec![gen::WordList {
        key: String::new(),
        words: vec!["Name".into()],
    }];
    let p = gen::preview(d.p.db(), &r, Some(1)).unwrap();
    gen::create(&d.p, "a", p.seed, &p.cards).unwrap();
    // A second batch from the same preview gets new names on create.
    let rep = gen::create(&d.p, "b", p.seed, &p.cards).unwrap();
    assert_eq!(rep.created, 30);
    r.names.mode = "numbered".into();
    let p = gen::preview(d.p.db(), &r, Some(1)).unwrap();
    assert!(p.cards[0].name.ends_with("001"), "{}", p.cards[0].name);
}

#[test]
fn reroll_keeps_the_slot() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.count = 5;
    let p = gen::preview(d.p.db(), &r, Some(1)).unwrap();
    let c = &p.cards[0];
    let taken: Vec<String> = p.cards.iter().map(|c| c.name.clone()).collect();
    let again = gen::reroll(d.p.db(), &r, &c.slot, 999, &taken).unwrap();
    assert_eq!(again.slot, c.slot);
    assert!(!taken.contains(&again.name));
}

#[test]
fn recipes_save_export_and_import() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.name = "Fire commons".into();
    let item = gen::save_recipe(&d.p, None, &r).unwrap();
    assert!(
        gen::save_recipe(&d.p, None, &r).is_err(),
        "names are unique"
    );
    r.count = 33;
    let item2 = gen::save_recipe(&d.p, Some(item.id.clone()), &r).unwrap();
    assert_eq!(item2.id, item.id);
    let list = gen::list_recipes(d.p.db()).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].recipe.count, 33);

    let text = gen::export_recipe(d.p.db(), &r).unwrap();
    // Another project made from the same demo has other ids? It keeps
    // ids it has; here we change ids to force name matching.
    let other = Demo::new();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    let unit = d.unit();
    let fake = uuid::Uuid::new_v4().to_string();
    let s = v.to_string().replace(&unit, &fake);
    v = serde_json::from_str(&s).unwrap();
    let imp = gen::import_recipe(other.p.db(), &v.to_string()).unwrap();
    assert!(imp.missing.is_empty(), "{:?}", imp.missing);
    assert!(
        imp.recipe.card_types.iter().any(|w| w.id == other.unit()),
        "matched Unit by name"
    );
    assert!(gen::import_recipe(other.p.db(), "{\"format\":\"nope\"}").is_err());

    gen::delete_recipe(&d.p, &item.id).unwrap();
    assert!(gen::list_recipes(d.p.db()).unwrap().is_empty());
}

#[test]
fn bad_recipes_are_refused() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.count = 0;
    assert!(gen::preview(d.p.db(), &r, Some(1)).is_err());
    r.count = 501;
    assert!(gen::preview(d.p.db(), &r, Some(1)).is_err());
    r.count = 5;
    r.card_types.clear();
    assert!(gen::preview(d.p.db(), &r, Some(1)).is_err());
}

#[test]
fn five_hundred_cards_preview_quickly() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.count = 500;
    r.hybrid_share = 20.0;
    r.keywords_per_card = Range { min: 0, max: 2 };
    let t = Instant::now();
    let p = gen::preview(d.p.db(), &r, Some(1)).unwrap();
    let ms = t.elapsed().as_millis();
    assert_eq!(p.cards.len(), 500);
    // 2 s is the release target; debug builds get more room.
    let limit = if cfg!(debug_assertions) {
        15_000
    } else {
        2_000
    };
    assert!(ms < limit, "{ms} ms");
}

fn ability_triggers(cards: &[gen::GeneratedCard]) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    for c in cards {
        if let Some(Value::Array(a)) = c.values.get("abilities") {
            for ab in a {
                let ev = ab["trigger"]["event"].as_str().unwrap_or("").to_string();
                *out.entry(ev).or_insert(0) += 1;
            }
        }
    }
    out
}

fn simple_patterns() -> Vec<AbilityRule> {
    gen::PATTERNS
        .iter()
        .filter(|p| **p != "custom")
        .map(|p| AbilityRule {
            pattern: p.to_string(),
            weight: 1.0,
            amount: Range { min: 1, max: 2 },
            target: if *p == "damage" {
                "card".into()
            } else {
                String::new()
            },
            ..Default::default()
        })
        .collect()
}

#[test]
fn variety_mixes_roles_triggers_targets_and_names() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.count = 60;
    r.abilities_per_card = Range { min: 1, max: 1 };
    r.abilities = simple_patterns();
    let p = gen::preview(d.p.db(), &r, Some(5)).unwrap();
    for c in &p.cards {
        assert!(c.problems.is_empty(), "{}: {:?}", c.name, c.problems);
    }
    // Cards with stats get roles, spread over the batch.
    let roles: std::collections::HashSet<&str> = p
        .cards
        .iter()
        .map(|c| c.slot.role.as_str())
        .filter(|r| !r.is_empty())
        .collect();
    assert!(roles.len() >= 5, "{roles:?}");
    // Abilities happen at more moments than "when played".
    let triggers = ability_triggers(&p.cards);
    assert!(triggers.len() >= 4, "{triggers:?}");
    let played = triggers.get("played").copied().unwrap_or(0);
    let total: usize = triggers.values().sum();
    assert!(played * 10 < total * 7, "{triggers:?}");
    // Texts say so.
    let texts: Vec<String> = p
        .cards
        .iter()
        .filter_map(|c| {
            c.values
                .get("text")
                .and_then(|v| v.as_str())
                .map(String::from)
        })
        .collect();
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("At the start of your turn")),
        "{texts:?}"
    );
    // Aggressive cards lean to Attack, defenders to Health.
    let avg = |role: &str, field: &str| {
        let v: Vec<f64> = p
            .cards
            .iter()
            .filter(|c| c.slot.role == role)
            .filter_map(|c| c.values.get(field).and_then(|v| v.as_f64()))
            .collect();
        v.iter().sum::<f64>() / v.len().max(1) as f64
    };
    let lean = |role: &str| avg(role, "attack") - avg(role, "health");
    assert!(
        lean("aggressive") > lean("defender"),
        "{} {}",
        lean("aggressive"),
        lean("defender")
    );
    // They all save.
    let rep = gen::create(&d.p, "variety", p.seed, &p.cards).unwrap();
    assert_eq!(rep.created, 60, "{:?}", rep.skipped);

    // Name shapes: endings appear with the starter lists.
    let mut r2 = gen::default_recipe(d.p.db()).unwrap();
    r2.count = 60;
    let p2 = gen::preview(d.p.db(), &r2, Some(3)).unwrap();
    assert!(
        p2.cards
            .iter()
            .any(|c| c.name.contains(" of ") || c.name.contains(", the ")),
        "{:?}",
        p2.cards.iter().map(|c| &c.name).collect::<Vec<_>>()
    );
}

#[test]
fn variety_switched_off_keeps_played_abilities_and_plain_names() {
    let d = Demo::new();
    let mut r = d.recipe();
    r.count = 40;
    r.abilities_per_card = Range { min: 1, max: 1 };
    r.abilities = simple_patterns();
    r.variety = gen::VarietyRule {
        roles: false,
        triggers: false,
        targets: false,
        spread: false,
    };
    r.names.patterns = false;
    let p = gen::preview(d.p.db(), &r, Some(5)).unwrap();
    let triggers = ability_triggers(&p.cards);
    for k in triggers.keys() {
        assert!(
            ["played", "activated", "destroyed"].contains(&k.as_str()),
            "{triggers:?}"
        );
    }
    assert!(p.cards.iter().all(|c| c.slot.role.is_empty()));
}
