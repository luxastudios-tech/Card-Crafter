//! A leader built the way a creator would build "Tim, the Thief": he never
//! leaves the Leader zone, his triggered ability works from there and
//! watches for cards with a tag, his spell book (the secondary deck) may
//! only hold some kinds of cards, and he sets the player's health.

use cardforge_core::decks::{self, DeckEntry, DeckKind};
use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, ItemInput};
use serde_json::{json, Value};
use std::sync::Arc;

struct World {
    _dir: tempfile::TempDir,
    p: Project,
    life: String,
    alteration: String,
    destruction: String,
    prankster: String,
    unit: String,
    spell: String,
}

fn item(p: &Project, kind: SetupKind, name: &str, data: Value) -> String {
    setup::save_item(
        p,
        kind,
        ItemInput {
            id: None,
            name: name.into(),
            data,
        },
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
    .id
}

fn fields() -> Value {
    json!([
        {"id": "element", "label": "Magic", "kind": "element"},
        {"id": "kw", "label": "Keywords", "kind": "keywords"},
        {"id": "abilities", "label": "Abilities", "kind": "abilities"},
        {"id": "subtypes", "label": "Subtypes", "kind": "tags"},
        {"id": "supertype", "label": "Supertype", "kind": "text", "maxLength": 40},
        {"id": "kind", "label": "Kind", "kind": "choice", "options": ["Treasure", "Junk"]}
    ])
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Thieves", "").unwrap();
        let rules: GameRules = serde_json::from_value(json!({
            "players": 2,
            "zones": [
                {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
                {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
                {"id": "field", "name": "Field", "role": "play"},
                {"id": "grave", "name": "Grave", "role": "discard"},
                {"id": "leader", "name": "Leader zone", "role": "other"},
                {"id": "spellbook", "name": "Spell book", "role": "other", "visibility": "owner"}
            ],
            "phases": [{"id": "main", "name": "Main"}],
            "setup": {"startingHand": 0}
        }))
        .unwrap();
        setup::save_rules(&p, &rules).unwrap();
        let life = item(
            &p,
            SetupKind::Resource,
            "Health",
            json!({"color": "#ff3333", "startingValue": 20}),
        );
        let alteration = item(
            &p,
            SetupKind::Element,
            "Alteration",
            json!({"color": "#aa66ff"}),
        );
        let destruction = item(
            &p,
            SetupKind::Element,
            "Destruction",
            json!({"color": "#ff6600"}),
        );
        let prankster = item(&p, SetupKind::Keyword, "Prankster", json!({}));
        let unit = item(
            &p,
            SetupKind::CardType,
            "Unit",
            json!({"fields": fields(), "restrictions": {"playZones": ["field"]}}),
        );
        let spell = item(
            &p,
            SetupKind::CardType,
            "Spell",
            json!({"fields": fields(), "restrictions": {"playZones": ["field"]}, "afterPlay": "grave"}),
        );
        let w = World {
            _dir: dir,
            p,
            life,
            alteration,
            destruction,
            prankster,
            unit,
            spell,
        };
        let mut r = setup::get_rules(w.p.db()).unwrap();
        r.deck.min_size = 50;
        r.deck.max_size = Some(50);
        r.deck.max_copies = None;
        r.deck.leader = Some(LeaderRule {
            label: "Leader".into(),
            start_zone: "leader".into(),
            stays: true,
            leader_stats: true,
            ..Default::default()
        });
        r.deck.secondary = Some(SecondaryDeckRule {
            primary_label: "Main deck".into(),
            label: "Spell book".into(),
            zone: "spellbook".into(),
            max_size: Some(10),
            ..Default::default()
        });
        setup::save_rules(&w.p, &r).unwrap();
        w
    }

    fn card(&self, ty: &str, name: &str, values: Value) -> String {
        let values = values.as_object().cloned().unwrap_or_default();
        cards::save(
            &self.p,
            CardInput::values_only(None, ty.to_string(), name.into(), values),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .id
    }

    fn state(&self) -> State {
        State::load(&self.p.db().conn()).unwrap()
    }

    fn def(&self) -> Arc<GameDef> {
        Arc::new(GameDef::from_state(&self.state()).unwrap())
    }

    /// Tim: Alteration, 14 health, a spell book of at most 3 Alteration,
    /// Prankster or Raccoon cards, and "Good thiefin'".
    fn tim(&self) -> String {
        self.card(
            &self.unit,
            "Tim, the Thief",
            json!({
                "element": self.alteration,
                "abilities": [{
                    "id": "good-thiefin",
                    "name": "Good thiefin'",
                    "trigger": {"event": "played", "source": {"who": "mine", "tag": "Treasure"}},
                    "worksIn": "leader",
                    "targets": [{
                        "key": "spell",
                        "filter": {"zone": "spellbook", "owner": "self", "cardTypeId": self.spell},
                        "chooser": "random"
                    }],
                    "steps": [{"do": "may", "key": "cast", "prompt": "Cast a spell from your spell book?",
                               "steps": [{"do": "effect", "effect": "cardforge.play-card", "target": "spell"}]}]
                }],
                "$leader": {
                    "resources": {&self.life: {"starting": 14, "max": 14}},
                    "secondaryMaxSize": 3,
                    "secondaryDeckRules": [{
                        "name": "Tim's spells",
                        "filter": {"elementId": self.alteration},
                        "orFilters": [{"keywordId": self.prankster}, {"tag": "Raccoon"}],
                        "everyCard": true
                    }]
                }
            }),
        )
    }
}

fn zone<'a>(g: &'a Game, id: &str, owner: usize) -> &'a ZoneState {
    g.state()
        .zones
        .iter()
        .find(|z| z.zone_id == id && z.owner == Some(owner))
        .unwrap()
}

fn fetch(g: &mut Game, p: usize, card: &str, to: &str) -> InstanceId {
    let id = *zone(g, "deck", p)
        .cards
        .iter()
        .find(|i| g.state().instances[i].card_id == card)
        .expect("card in deck");
    g.apply(
        p,
        Command::MoveCard {
            instance: id,
            zone: to.into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    id
}

fn zone_of(g: &Game, id: InstanceId) -> String {
    g.state().zones[g.state().instances[&id].zone]
        .zone_id
        .clone()
}

fn notes(g: &Game) -> Vec<String> {
    g.state()
        .log
        .iter()
        .filter_map(|e| match &e.event {
            Event::Note { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn entries(list: &[(&str, u32)]) -> Vec<DeckEntry> {
    list.iter()
        .map(|(c, n)| DeckEntry {
            card_id: c.to_string(),
            count: *n,
        })
        .collect()
}

#[test]
fn tim_the_thief_casts_a_random_spell_when_treasure_is_played() {
    let w = World::new();
    let tim = w.tim();
    let coin = w.card(&w.unit, "Gold coin", json!({"subtypes": ["Treasure"]}));
    let rock = w.card(&w.unit, "Rock", json!({}));
    let hurl = w.card(
        &w.spell,
        "Hurl",
        json!({"element": w.alteration, "abilities": [{
            "id": "hurl", "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 2, "resource": w.life}, "target": "opponent"}]
        }]}),
    );
    let game = |w: &World| {
        Game::new(
            w.def(),
            MatchSetup {
                board: None,
                format: None,
                secondary: vec![vec![hurl.clone()], vec![]],
                seed: 5,
                decks: vec![
                    vec![coin.clone(), coin.clone(), rock.clone()],
                    vec![rock.clone()],
                ],
                first_player: Some(0),
                developer_mode: true,
                seats: vec![],
                always_ask: false,
                leaders: vec![Some(tim.clone()), None],
                background: Default::default(),
            },
        )
        .unwrap()
    };
    let mut g = game(&w);
    let leader = zone(&g, "leader", 0).cards[0];
    // Tim sets his player's health: 14, and no more.
    assert_eq!(g.state().players[0].resources[&w.life], 14);
    assert_eq!(g.state().players[1].resources[&w.life], 20);

    // A card without the Treasure tag does not set him off.
    let r = fetch(&mut g, 0, &rock, "hand");
    g.apply(0, Command::play(r, None)).unwrap();
    assert!(g.state().choice.is_none());

    // A Treasure does, from the Leader zone: "may" asks, then a random spell
    // from the spell book is played for free.
    let c = fetch(&mut g, 0, &coin, "hand");
    g.apply(0, Command::play(c, None)).unwrap();
    assert!(g.state().choice.is_some(), "Tim's ability asks first");
    g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    assert_eq!(g.state().players[1].resources[&w.life], 18, "Hurl was cast");
    assert!(zone(&g, "spellbook", 0).cards.is_empty());
    assert_eq!(zone(&g, "grave", 0).cards.len(), 1);
    assert_eq!(zone_of(&g, leader), "leader");

    // Without "works in", the same ability only works in play, so it does
    // not trigger from the Leader zone.
    let state = w.state();
    let mut card = state.cards.iter().find(|c| c.id == tim).unwrap().clone();
    card.values["abilities"][0]
        .as_object_mut()
        .unwrap()
        .remove("worksIn");
    cards::save(
        &w.p,
        CardInput::values_only(Some(tim.clone()), w.unit.clone(), card.name, card.values),
    )
    .unwrap();
    let mut g = game(&w);
    let c = fetch(&mut g, 0, &coin, "hand");
    g.apply(0, Command::play(c, None)).unwrap();
    assert!(g.state().choice.is_none());
    assert_eq!(zone(&g, "spellbook", 0).cards.len(), 1);
}

#[test]
fn a_leader_that_stays_never_leaves_its_zone() {
    let w = World::new();
    let tim = w.tim();
    let sweep = w.card(
        &w.spell,
        "Sweep",
        json!({"abilities": [{
            "id": "sweep", "trigger": {"event": "played"},
            "targets": [{"key": "all", "filter": {"zone": "leader", "owner": "any"}, "chooser": "all", "count": {"min": 0, "max": 10}}],
            "steps": [{"do": "effect", "effect": "cardforge.move", "params": {"to": "grave"}, "target": "all"}]
        }]}),
    );
    let mut g = Game::new(
        w.def(),
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 5,
            decks: vec![vec![sweep.clone()], vec![sweep.clone()]],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![Some(tim.clone()), None],
            background: Default::default(),
        },
    )
    .unwrap();
    let leader = zone(&g, "leader", 0).cards[0];
    let s = fetch(&mut g, 0, &sweep, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    assert_eq!(zone_of(&g, leader), "leader");
    assert!(
        notes(&g)
            .iter()
            .any(|n| n.contains("never leaves the Leader zone")),
        "{:?}",
        notes(&g)
    );
    // It can't be played either.
    let err = g.apply(0, Command::play(leader, None)).unwrap_err();
    assert!(err.to_string().contains("never leaves"), "{err}");
    // Developer moves on the test bench still can.
    g.apply(
        0,
        Command::MoveCard {
            instance: leader,
            zone: "grave".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(zone_of(&g, leader), "grave");

    // The switch needs a starting zone other than the hand, and can't be on
    // with "can be played from there".
    let mut r = setup::get_rules(w.p.db()).unwrap();
    r.deck.leader.as_mut().unwrap().playable_from_start = true;
    assert!(setup::save_rules(&w.p, &r).is_err());
    r.deck.leader.as_mut().unwrap().playable_from_start = false;
    r.deck.leader.as_mut().unwrap().start_zone = String::new();
    assert!(setup::save_rules(&w.p, &r).is_err());
}

#[test]
fn the_spell_book_takes_only_cards_that_match_any_of_the_leaders_kinds() {
    let w = World::new();
    let tim = w.tim();
    let shift = w.card(&w.spell, "Shift", json!({"element": w.alteration}));
    let prank = w.card(
        &w.spell,
        "Whoopee",
        json!({"element": w.destruction, "kw": [w.prankster]}),
    );
    let bandit = w.card(&w.spell, "Bandit", json!({"subtypes": ["raccoon"]}));
    let blast = w.card(&w.spell, "Blast", json!({"element": w.destruction}));
    let state = w.state();

    let ok = decks::check_kind(
        &state,
        &entries(&[(&shift, 1), (&prank, 1), (&bandit, 1)]),
        Some(&tim),
        DeckKind::Secondary,
    );
    assert!(ok.valid, "{:?}", ok.problems);

    let wrong = decks::check_kind(
        &state,
        &entries(&[(&shift, 1), (&blast, 1)]),
        Some(&tim),
        DeckKind::Secondary,
    );
    assert!(!wrong.valid);
    let p = wrong
        .problems
        .iter()
        .find(|p| p.message.contains("Tim's spells"))
        .expect("the rule is broken");
    assert!(p.message.contains("Blast"), "{}", p.message);
    assert_eq!(p.card_ids, vec![blast.clone()]);

    // Tim sets the most cards to 3.
    let big = decks::check_kind(
        &state,
        &entries(&[(&shift, 4)]),
        Some(&tim),
        DeckKind::Secondary,
    );
    assert!(!big.valid);

    // A rule must still have a minimum or a maximum unless it is about
    // every card, and "or" kinds are checked like the first one.
    let mut r = setup::get_rules(w.p.db()).unwrap();
    r.deck.custom = vec![DeckRule {
        name: "Only Alteration or Prankster".into(),
        filter: DeckCardFilter {
            element_id: Some(w.alteration.clone()),
            ..Default::default()
        },
        or_filters: vec![DeckCardFilter {
            keyword_id: Some(w.prankster.clone()),
            ..Default::default()
        }],
        every_card: true,
        ..Default::default()
    }];
    setup::save_rules(&w.p, &r).unwrap();
    r.deck.custom[0].or_filters[0].keyword_id = Some("nope".into());
    assert!(setup::save_rules(&w.p, &r).is_err());
    r.deck.custom[0].or_filters.clear();
    r.deck.custom[0].every_card = false;
    assert!(setup::save_rules(&w.p, &r).is_err());
}

#[test]
fn has_tag_conditions_check_the_triggering_card() {
    let w = World::new();
    let watcher = w.card(
        &w.unit,
        "Watcher",
        json!({"abilities": [{
            "id": "watch",
            "trigger": {"event": "played", "source": {"who": "any"}},
            "condition": {"type": "hasTag", "subject": "trigger", "tag": "treasure"},
            "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "seen", "amount": 1}, "target": "this"}]
        }]}),
    );
    let coin = w.card(&w.unit, "Gold coin", json!({"subtypes": ["Treasure"]}));
    let rock = w.card(&w.unit, "Rock", json!({}));
    let mut g = Game::new(
        w.def(),
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 5,
            decks: vec![
                vec![watcher.clone(), coin.clone(), rock.clone()],
                vec![rock.clone()],
            ],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![None, None],
            background: Default::default(),
        },
    )
    .unwrap();
    let wa = fetch(&mut g, 0, &watcher, "field");
    let r = fetch(&mut g, 0, &rock, "hand");
    g.apply(0, Command::play(r, None)).unwrap();
    let c = fetch(&mut g, 0, &coin, "hand");
    g.apply(0, Command::play(c, None)).unwrap();
    let seen = g.state().instances[&wa]
        .counters
        .get("seen")
        .copied()
        .unwrap_or(0);
    assert_eq!(seen, 1, "only the Treasure counted");
}

/// A tag counts wherever the card shows it: a tags field, a choice field or
/// a word of a one-line text field such as the Supertype.
#[test]
fn tag_filters_match_supertype_and_choice_fields() {
    let w = World::new();
    let watcher = w.card(
        &w.unit,
        "Watcher",
        json!({"abilities": [{
            "id": "watch",
            "trigger": {"event": "played", "source": {"who": "any", "tag": "Treasure "}},
            "condition": {"type": "hasTag", "subject": "trigger", "tag": "treasure"},
            "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "seen", "amount": 1}, "target": "this"}]
        }]}),
    );
    let both = w.card(
        &w.unit,
        "Gilded idol",
        json!({"supertype": "Treasure", "subtypes": ["Treasure"]}),
    );
    let sup = w.card(
        &w.unit,
        "Old crown",
        json!({"supertype": "Legendary Treasure"}),
    );
    let choice = w.card(&w.unit, "Chest", json!({"kind": "Treasure"}));
    let junk = w.card(
        &w.unit,
        "Bent nail",
        json!({"supertype": "Treasured", "kind": "Junk"}),
    );
    let mut g = Game::new(
        w.def(),
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 5,
            decks: vec![
                vec![
                    watcher.clone(),
                    both.clone(),
                    sup.clone(),
                    choice.clone(),
                    junk.clone(),
                ],
                vec![junk.clone()],
            ],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![None, None],
            background: Default::default(),
        },
    )
    .unwrap();
    let wa = fetch(&mut g, 0, &watcher, "field");
    for card in [&junk, &both, &sup, &choice] {
        let c = fetch(&mut g, 0, card, "hand");
        g.apply(0, Command::play(c, None)).unwrap();
    }
    let seen = g.state().instances[&wa]
        .counters
        .get("seen")
        .copied()
        .unwrap_or(0);
    assert_eq!(seen, 3, "every Treasure counted, the junk did not");
}
