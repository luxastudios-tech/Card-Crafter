//! What the model is asked, and the fixed form its answer has.
//!
//! The model never writes ability data. The text is cut into numbered
//! sentences, and for each one the model says, in a small vocabulary built
//! from the game's own names, what it does, or that the vocabulary can't say
//! it. `build.rs` turns that into abilities.

use crate::cut::{lower, Ask, Line};
use crate::game::{Game, Named};
use serde::Deserialize;
use serde_json::{json, Value};

pub const WHEN: &[&str] = &[
    "this card is played",
    "this card is destroyed",
    "this card attacks",
    "this card blocks",
    "this card deals damage",
    "this card is damaged",
    "I play a card",
    "the enemy plays a card",
    "one of my cards is destroyed",
    "an enemy card is destroyed",
    "my turn starts",
    "my turn ends",
    "always",
    "I use it",
    "I use it, once per turn",
    SAME,
];

/// The sentence goes on with the one before it.
pub const SAME: &str = "same as before";

pub const DO: &[&str] = &[
    "damage",
    "heal",
    "draw",
    "discard",
    "mill",
    "destroy",
    "sacrifice",
    "return to hand",
    "return to play",
    "attach this",
    "create",
    "change stat",
    "give keyword",
    "gain",
    "lose",
    "tap",
    "untap",
    "add counter",
    "extra turn",
];

pub const TO: &[&str] = &[
    "me",
    "the enemy player",
    "each player",
    "this card",
    "that card",
    "an enemy card",
    "each enemy card",
    "a random enemy card",
    "one of my cards",
    "each of my cards",
    "each of my other cards",
    "another of my cards",
    "any one card",
    "each card",
    "a card in my discard pile",
];

/// Which cards a text counts.
pub const PLACES: &[&str] = &[
    "my cards",
    "my other cards",
    "enemy cards",
    "all cards",
    "cards in my hand",
    "cards in the enemy hand",
    "cards in my discard pile",
    "cards in the enemy discard pile",
];

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Reading {
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Part {
    /// Flavor text, or a keyword and nothing else.
    pub skip: bool,
    /// What the vocabulary could not say.
    pub cannot: Option<String>,
    pub when: String,
    /// Which cards "I play a card" and its like are about.
    pub of: Which,
    pub tap: bool,
    pub pay: Vec<Pay>,
    pub steps: Vec<Step>,
    #[serde(rename = "if")]
    pub test: Option<Test>,
    #[serde(rename = "which")]
    pub cards: Option<Test>,
}

/// What has to be true, or which cards are counted. How it compares is read
/// from the text.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Test {
    /// One of `PLACES`: how many cards there are.
    pub cards: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub element: String,
    pub tribe: String,
    /// How much of a resource or element the player has.
    pub have: String,
    /// "this card" or "that card", and what it is or has.
    pub card: String,
    pub stat: String,
    pub keyword: String,
    pub tapped: bool,
    /// "mine" or "the enemy's".
    pub turn: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Which {
    #[serde(rename = "type")]
    pub kind: String,
    pub element: String,
    pub tribe: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Pay {
    pub n: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Step {
    #[serde(rename = "do")]
    pub what: String,
    pub n: Option<i64>,
    pub stat: String,
    pub name: String,
    pub to: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub element: String,
    pub tribe: String,
    /// How many cards are chosen.
    pub many: Option<u32>,
    pub this_turn: bool,
}

/// Is `name`, or its plural, in the text? `text` is in lower case.
pub fn says(text: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    text.match_indices(&name).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after: String = text[i + name.len()..]
            .chars()
            .take_while(|c| c.is_alphanumeric())
            .collect();
        !before.is_some_and(char::is_alphanumeric) && matches!(after.as_str(), "" | "s" | "es")
    })
}

/// The JSON schema of an answer. Each line has its own, and it only offers
/// what that line mentions, so the model can't bring in a number, keyword or
/// element that isn't there.
pub fn schema(g: &Game, card_type: &str, lines: &[Line]) -> Value {
    let leaves = g.card_types.iter().any(|t| t.name == card_type && t.leaves);
    let mut before: Option<&String> = None;
    let parts: Vec<Value> = lines
        .iter()
        .map(|l| match l.ask {
            Ask::If => test(g, &l.text),
            Ask::Cards => answer("which", cards(g, &l.text, true)),
            Ask::Kind => answer("which", cards(g, &l.text, false)),
            _ => {
                let p = part(g, l, before, leaves);
                before = Some(&l.text);
                p
            }
        })
        .collect();
    object(
        json!({"parts": {"type": "array", "prefixItems": parts}}),
        &["parts"],
    )
}

fn answer(key: &str, what: Value) -> Value {
    json!({"anyOf": [object(json!({ key: what }), &[key]), cannot()]})
}

fn cannot() -> Value {
    object(
        json!({"cannot": {"type": "string", "minLength": 1, "maxLength": 60}}),
        &["cannot"],
    )
}

fn mentioned(text: &str, list: &[Named]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for x in list.iter().filter(|x| says(text, &x.name)) {
        if !out.contains(&x.name) {
            out.push(x.name.clone());
        }
    }
    out
}

/// Words that say nothing about the kind of a card.
const PLAIN: &[&str] = &[
    "a",
    "an",
    "any",
    "the",
    "of",
    "in",
    "on",
    "and",
    "or",
    "no",
    "not",
    "one",
    "ones",
    "other",
    "another",
    "card",
    "cards",
    "you",
    "your",
    "yours",
    "i",
    "my",
    "control",
    "controls",
    "controlled",
    "have",
    "has",
    "had",
    "is",
    "are",
    "was",
    "were",
    "it",
    "it's",
    "its",
    "that",
    "this",
    "there",
    "there's",
    "they",
    "their",
    "them",
    "opponent",
    "opponents",
    "opponent's",
    "enemy",
    "enemies",
    "player",
    "player's",
    "hand",
    "hands",
    "discard",
    "pile",
    "graveyard",
    "deck",
    "play",
    "field",
    "battlefield",
    "side",
    "board",
    "table",
    "at",
    "least",
    "most",
    "more",
    "less",
    "fewer",
    "than",
    "exactly",
    "each",
    "every",
    "all",
    "creature",
    "creatures",
    "minion",
    "minions",
    "monster",
    "monsters",
    "ally",
    "allies",
    "allied",
    "friendly",
    "don't",
    "do",
    "doesn't",
    "does",
    "empty",
    "own",
    "number",
    "currently",
    "left",
];

/// The words left when everything known is gone: what kind of creature.
fn tribes(g: &Game, text: &str) -> Vec<String> {
    let mut low = lower(text);
    // "A Skeleton card" is that card, not a kind.
    if let Some(c) = mentioned(&low, &g.cards)
        .into_iter()
        .max_by_key(String::len)
    {
        return vec![c];
    }
    let known = [&g.elements, &g.resources, &g.keywords, &g.stats]
        .into_iter()
        .flatten()
        .map(|x| x.name.to_lowercase())
        .chain(g.card_types.iter().map(|t| t.name.to_lowercase()))
        .chain(
            g.play_name
                .iter()
                .chain(&g.discard_name)
                .map(|n| n.to_lowercase()),
        );
    for name in known {
        if says(&low, &name) {
            low = low
                .split(&name)
                .map(|p| {
                    p.strip_prefix('s')
                        .filter(|r| !r.starts_with(char::is_alphanumeric))
                        .unwrap_or(p)
                })
                .collect::<Vec<_>>()
                .join(" ");
        }
    }
    low.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '-'))
        .filter(|w| {
            !w.is_empty()
                && !PLAIN.contains(w)
                && w.parse::<i64>().is_err()
                && !crate::build::NUMBERS.contains(w)
        })
        .map(singular)
        .collect()
}

/// "elves" is "Elf".
pub fn singular(word: &str) -> String {
    let one = match word {
        "elves" => "elf".into(),
        "dwarves" => "dwarf".into(),
        "wolves" => "wolf".into(),
        "thieves" => "thief".into(),
        "mice" => "mouse".into(),
        "fishermen" => "fisherman".into(),
        w => {
            if let Some(w) = w.strip_suffix("ies").filter(|w| w.len() > 1) {
                format!("{w}y")
            } else if w.ends_with("ches") || w.ends_with("shes") || w.ends_with("xes") {
                w[..w.len() - 2].into()
            } else if w.ends_with("ss") || w.ends_with("us") {
                w.into()
            } else {
                w.strip_suffix('s').unwrap_or(w).to_string()
            }
        }
    };
    let mut c = one.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Which cards a line speaks of; `places` also asks where they are.
fn cards(g: &Game, text: &str, places: bool) -> Value {
    let low = lower(text);
    let mut p = json!({});
    let mut need = vec![];
    if places {
        let foe = FOE.iter().any(|w| low.contains(w));
        let hand = says(&low, "hand");
        let discard = ["discard", "graveyard"].iter().any(|w| says(&low, w))
            || g.discard_name.as_ref().is_some_and(|n| says(&low, n));
        let mine = ["you", "your", "i", "my"].iter().any(|w| says(&low, w));
        let other = says(&low, "other") || says(&low, "another");
        let list: Vec<&str> = PLACES
            .iter()
            .copied()
            .filter(|w| match *w {
                "cards in my hand" => hand && !foe,
                "cards in the enemy hand" => hand && foe,
                "cards in my discard pile" => discard && !foe,
                "cards in the enemy discard pile" => discard && foe,
                _ if hand || discard => false,
                "my other cards" => other && !foe,
                "my cards" => mine && !other && !foe,
                "enemy cards" => foe,
                _ => !mine && !foe && !other,
            })
            .collect();
        p["cards"] = json!({ "enum": list });
        need.push("cards");
    }
    let types: Vec<Named> = g
        .card_types
        .iter()
        .map(|t| Named {
            id: t.id.clone(),
            name: t.name.clone(),
        })
        .collect();
    for (key, list) in [
        ("type", mentioned(&low, &types)),
        ("element", mentioned(&low, &g.elements)),
    ] {
        if !list.is_empty() {
            p[key] = json!({ "enum": list });
            need.push(key);
        }
    }
    let tribes = tribes(g, text);
    match tribes.len() {
        0 => {}
        1 => {
            p["tribe"] = json!({ "enum": tribes });
            need.push("tribe");
        }
        _ => p["tribe"] = json!({"type": "string", "minLength": 1, "maxLength": 24}),
    }
    object(p, &need)
}

/// What has to be true.
fn test(g: &Game, text: &str) -> Value {
    let low = lower(text);
    // "It is an Undead" is about one card, "you control an Undead" is not.
    let starts = |w: &str| low.starts_with(w);
    let one = starts("it ") || starts("it's ") || starts("this ") || starts("that ");
    let counts = [
        "control",
        "controls",
        "hand",
        "there",
        "discard",
        "graveyard",
    ]
    .iter()
    .any(|w| says(&low, w));
    let mut any = vec![];
    if !one || counts {
        any.push(cards(g, text, true));
    }
    let mut have = mentioned(&low, &g.resources);
    have.extend(mentioned(&low, &g.elements));
    if !have.is_empty() {
        any.push(object(json!({"have": {"enum": have}}), &["have"]));
    }
    let which = json!({"const": if starts("this ") { "this card" } else { "that card" }});
    let mut about = |key: &str, what: Value| {
        any.push(object(json!({"card": which, key: what}), &["card", key]));
    };
    for (key, list) in [
        ("stat", mentioned(&low, &g.stats)),
        ("keyword", mentioned(&low, &g.keywords)),
    ] {
        if !list.is_empty() {
            about(key, json!({ "enum": list }));
        }
    }
    if says(&low, "tapped") || says(&low, "exhausted") {
        about("tapped", json!({"const": true}));
    }
    if one {
        let mut kind = cards(g, text, false);
        if kind["properties"]
            .as_object()
            .is_some_and(|p| !p.is_empty())
        {
            kind["properties"]["card"] = which;
            if let Some(r) = kind["required"].as_array_mut() {
                r.insert(0, json!("card"));
            }
            any.push(kind);
        }
    }
    if says(&low, "turn") {
        let whose = if FOE.iter().any(|w| low.contains(w)) {
            "the enemy's"
        } else {
            "mine"
        };
        any.push(object(json!({"turn": {"const": whose}}), &["turn"]));
    }
    if any.is_empty() {
        return cannot();
    }
    answer("if", json!({ "anyOf": any }))
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
}

fn part(g: &Game, line: &Line, before: Option<&String>, leaves: bool) -> Value {
    let sentence = line.text.as_str();
    let text = sentence.to_lowercase();
    let first = !line.follows;
    // "Tap: destroy a Unit. This card gets +1 Attack." goes on with the use.
    let after_cost = before.is_some_and(|b| b.contains(':')) && !starts_moment(&text);
    let mentioned = |lists: &[&[Named]]| -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for x in lists
            .iter()
            .copied()
            .flatten()
            .filter(|x| says(&text, &x.name))
        {
            if !out.contains(&x.name) {
                out.push(x.name.clone());
            }
        }
        out
    };
    let all = |l: &[Named]| l.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
    let or_all = |some: Vec<String>, l: &[Named]| if some.is_empty() { all(l) } else { some };
    let has = |words: &[&str]| words.iter().any(|w| says(&text, w));

    let word = json!({"type": "string", "minLength": 1, "maxLength": 24});
    let kinds: Vec<&String> = g.card_types.iter().map(|t| &t.name).collect();
    let elements = mentioned(&[&g.elements]);
    let stats = or_all(mentioned(&[&g.stats]), &g.stats);
    let costs = or_all(mentioned(&[&g.resources, &g.elements]), &g.resources);

    let mut numbers = vec![1];
    numbers.extend(crate::build::numbers(sentence));
    numbers.extend(numbers.clone().iter().map(|n| -n));

    let discard = has(&["discard", "graveyard", "grave", "trash"])
        || g.discard_name.as_ref().is_some_and(|n| says(&text, n));
    let other = has(&["other", "another"]);
    let foe = FOE.iter().any(|w| text.contains(w));
    // "Your opponent's Units" are not yours.
    let own = text.replace("your opponent", "the opponent");
    let mine = ["your", "my", "yours"].iter().any(|w| says(&own, w)) || own.contains("you control");
    let any = has(&["any", "each", "every", "all"]) || !(foe || mine);
    // "It" after another sentence is the card that one spoke of.
    let this = first || has(&["this"]) || !has(&["it", "that"]);
    // "Your Units gain Swift" is about all of them.
    let all_mine = g.card_types.iter().any(|t| {
        let name = t.name.to_lowercase();
        text.contains(&format!("your {name}s")) && !text.contains(&format!("of your {name}s"))
    });
    // So is "Enemy Units get -1 Attack", but not "two enemy Units".
    let all_foe = g.card_types.iter().any(|t| {
        let name = t.name.to_lowercase();
        ["enemy ", "opponent's ", "opposing "].iter().any(|foe| {
            text.match_indices(&format!("{foe}{name}s")).any(|(i, _)| {
                let before = text[..i].trim_end();
                let before = before.strip_suffix("your").unwrap_or(before).trim_end();
                before.is_empty() || before.ends_with([',', ':', '.'])
            })
        })
    });
    // "It gains Swift": the card before it. Not "it deals 2 damage to …".
    let does = crate::build::doing(sentence);
    let of_that = ["it ", "they ", "that unit ", "those units "]
        .iter()
        .any(|w| {
            does.trim_start()
                .strip_prefix(w)
                .is_some_and(|r| r.starts_with("gain") || r.starts_with("get"))
        });
    let to: Vec<&str> = TO
        .iter()
        .copied()
        .filter(|t| match *t {
            t if of_that => t == "that card",
            "a card in my discard pile" => discard,
            "another of my cards" | "each of my other cards" => other && (mine || !foe),
            "one of my cards" => !other && !all_mine && (mine || !foe),
            "each of my cards" => !other && (mine || !foe),
            "an enemy card" | "a random enemy card" if all_foe => false,
            "a random enemy card" => foe && has(&["random"]),
            "an enemy card" | "each enemy card" => foe,
            "any one card" | "each card" => any,
            // The sentence says whose cards; it is not about a single one.
            "this card" | "that card"
                if (all_mine || all_foe) && !has(&["this", "it", "that", "them"]) =>
            {
                false
            }
            "this card" => this,
            _ => true,
        })
        .collect();
    // What ends with the turn is not always on.
    let ends = text.contains("this turn") || text.contains("end of turn");
    // The whole life of a spell is being played.
    let moment = text
        .split_once([',', ':'])
        .map_or(text.as_str(), |(a, _)| a);
    let moment_foe = FOE.iter().any(|w| moment.contains(w));
    let moment_mine = !moment_foe && (says(moment, "you") || says(moment, "your"));
    let event = ["when", "at the", "each time", "every time"]
        .iter()
        .any(|w| text.starts_with(w));
    let moment_other = event
        && !says(moment, "this")
        && (moment_foe || moment.contains("you control") || moment.contains("of your"));
    // Without a word about it, nothing else sets it off.
    let named = text.contains(':')
        || has(&["pay"])
        || [
            "when",
            "at the ",
            "each time",
            "every time",
            "after ",
            "upon ",
            "as soon",
            "each turn",
            "every turn",
            "once ",
        ]
        .iter()
        .any(|w| text.contains(w));
    let when: Vec<&str> = WHEN
        .iter()
        .copied()
        .filter(|w| match *w {
            // "While you control a Bird" lasts.
            "always" if line.ask == Ask::Lasting => !leaves,
            _ if line.ask == Ask::Lasting && !leaves => false,
            SAME => !first && !starts_moment(&text),
            _ if !named && after_cost => false,
            w if !named => w == "this card is played" || w == "always" && !leaves && !ends,
            // "Whenever a Unit you control is destroyed" is not about this card.
            w if w.starts_with("this card") && moment_other => false,
            "this card is played" => true,
            "my turn starts" | "my turn ends" => !leaves && !moment_foe,
            "one of my cards is destroyed" | "I play a card" => !leaves && !moment_foe,
            "an enemy card is destroyed" | "the enemy plays a card" => !leaves && !moment_mine,
            "always" => !leaves && !ends && !after_cost && !event,
            "I use it, once per turn" => !leaves && once_per_turn(&text),
            "I use it" => !leaves && !once_per_turn(&text) && (text.contains(':') || has(&["pay"])),
            _ => !leaves,
        })
        .collect();

    let one_of = |o: &mut Value, key: &str, list: &[String]| {
        if !list.is_empty() {
            o[key] = json!({ "enum": list });
        }
    };
    let mut which = json!({});
    // "Your other Knights" names a kind of creature, not a type.
    let typed = g.card_types.iter().any(|t| says(&text, &t.name))
        || has(&[
            "creature",
            "minion",
            "monster",
            "ally",
            "allies",
            "character",
        ]);
    if !kinds.is_empty() && typed {
        which["type"] = json!({ "enum": kinds });
    }
    one_of(&mut which, "element", &elements);
    which["tribe"] = word.clone();

    // Each kind of step has the parts it needs, and has to fill them in.
    let many: Vec<i64> = numbers
        .iter()
        .copied()
        .filter(|n| (2..=9).contains(n))
        .collect();
    let above: Vec<i64> = numbers.iter().copied().filter(|n| *n > 0).collect();
    let changed = !crate::build::changes(sentence, g).is_empty();
    let step = |dos: &[&str], fields: &[(&str, Value)], cards: bool| {
        let mut p = json!({"do": {"enum": dos}});
        let mut need = vec!["do"];
        for (k, v) in fields {
            p[*k] = v.clone();
            need.push(k);
        }
        let players: &[&str] =
            if has(&["each player", "both players", "all players"]) && !has(&["you"]) {
                &["each player"]
            } else {
                &["me", "the enemy player", "each player"]
            };
        // Only some things can be done to a player.
        let hits = matches!(dos[0], "damage" | "heal");
        let to: Vec<&str> = to
            .iter()
            .copied()
            .filter(|t| hits || !crate::build::is_player(t))
            .collect();
        p["to"] = if cards {
            json!({ "enum": to })
        } else {
            json!({ "enum": players })
        };
        need.push("to");
        if cards {
            for (k, v) in which.as_object().into_iter().flatten() {
                p[k] = v.clone();
            }
            if !many.is_empty() {
                p["many"] = json!({ "enum": many });
            }
        }
        object(p, &need)
    };
    let list = |l: &[i64]| json!({ "enum": l });
    let names = |l: Vec<String>| json!({ "enum": l });
    let mut steps = vec![];
    // "+2 Health" is a change that stays, not healing.
    let heals = !changed || has(&["heal", "restore", "recover"]);
    // "Lose 3 Health" is not damage.
    let hurts = !has(&["lose", "loses"]) || has(&["deal", "deals", "damage"]);
    let hits: Vec<&str> = [("damage", hurts), ("heal", heals)]
        .into_iter()
        .filter_map(|(w, on)| on.then_some(w))
        .collect();
    if !hits.is_empty() {
        steps.push(step(&hits, &[("n", list(&above))], true));
    }
    steps.push(step(
        &["draw", "discard", "mill"],
        &[("n", list(&above))],
        false,
    ));
    let mut cards = vec![
        "destroy",
        "sacrifice",
        "return to hand",
        "return to play",
        "tap",
    ];
    if has(&["attach", "equip", "attached"]) {
        cards.push("attach this");
    }
    if text.contains("untap") || text.contains("ready") {
        cards.push("untap");
    }
    steps.push(step(&cards, &[], true));
    let made = mentioned(&[&g.cards]);
    if !made.is_empty() {
        steps.push(step(
            &["create"],
            &[("n", list(&above)), ("name", names(made))],
            false,
        ));
    }
    if !stats.is_empty() {
        steps.push(step(
            &["change stat"],
            &[("n", list(&numbers)), ("stat", names(stats))],
            true,
        ));
    }
    let keywords = mentioned(&[&g.keywords]);
    if !keywords.is_empty() {
        steps.push(step(&["give keyword"], &[("name", names(keywords))], true));
    }
    if !costs.is_empty() && !changed {
        steps.push(step(
            &["gain", "lose"],
            &[("n", list(&above)), ("name", names(costs.clone()))],
            false,
        ));
    }
    if has(&["counter"]) {
        steps.push(step(
            &["add counter"],
            &[("n", list(&above)), ("name", word)],
            true,
        ));
    }
    if has(&["turn"]) {
        steps.push(step(&["extra turn"], &[("n", list(&above))], false));
    }
    if ends {
        for s in &mut steps {
            if s["properties"]["do"]["enum"][0] == "change stat"
                || s["properties"]["do"]["enum"][0] == "give keyword"
            {
                s["properties"]["this_turn"] = json!({"const": true});
            }
        }
    }

    // One thing happens for each "and" or comma, plus one.
    let doing = crate::build::doing(sentence);
    let joints: usize = [" and ", ",", " then ", "/", "&"]
        .iter()
        .map(|w| doing.matches(w).count())
        .sum();
    let most = (1 + joints).min(6);
    let mut does = json!({"when": {"enum": when}, "of": object(which, &[])});
    if text.contains(':') || has(&["pay"]) {
        if has(&["tap", "exhaust", "rotate"]) {
            does["tap"] = json!({"const": true});
        }
        if !costs.is_empty() {
            does["pay"] = json!({"type": "array", "minItems": 1, "maxItems": 3, "items": object(json!({"n": {"enum": numbers.iter().filter(|n| **n > 0).collect::<Vec<_>>()}, "name": {"enum": costs}}), &["n", "name"])});
        }
    }
    if line.ask == Ask::When {
        return object(does, &["when"]);
    }
    does["steps"] =
        json!({"type": "array", "minItems": 1, "maxItems": most, "items": {"anyOf": steps}});
    if line.ask == Ask::What {
        return json!({"anyOf": [object(json!({"steps": does["steps"]}), &["steps"]), cannot()]});
    }
    json!({"anyOf": [
        object(does, &["when", "steps"]),
        cannot(),
        object(json!({"skip": {"const": true}}), &["skip"]),
    ]})
}

/// How cards speak of the other player.
const FOE: &[&str] = &["enem", "oppo", "foe", "their", "rival", "hostile"];

/// Does the sentence say when it happens?
pub fn starts_moment(text: &str) -> bool {
    text.contains(':')
        || ["when", "at the", "each time", "once ", "every time"]
            .iter()
            .any(|w| text.starts_with(w))
}

fn once_per_turn(text: &str) -> bool {
    [
        "once per turn",
        "once each turn",
        "once a turn",
        "once every turn",
    ]
    .iter()
    .any(|w| text.contains(w))
}

/// The question about one card.
pub fn question(card_type: &str, lines: &[Line]) -> String {
    let mut out = if card_type.is_empty() {
        "Card".to_string()
    } else {
        card_type.to_string()
    };
    for (i, l) in lines.iter().enumerate() {
        let what = match l.ask {
            Ask::If => "If ",
            Ask::Cards | Ask::Kind => "Which cards: ",
            Ask::When => "Moment: ",
            Ask::What => "Effect: ",
            Ask::Do | Ask::Lasting => "",
        };
        out.push_str(&format!("\n{}. {what}{}", i + 1, l.text));
    }
    out
}

/// "When Flame Imp attacks" on Flame Imp is "When this card attacks".
pub fn named_this(text: &str, name: &str) -> String {
    if name.chars().count() < 3 {
        return text.into();
    }
    text.replace(name, "this card")
}

/// Cut plain text into sentences.
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        // Each point of a list is one of its own.
        if c == '•' {
            out.push(&text[start..i]);
            start = i;
        }
        let ends = matches!(c, '.' | '!' | '?' | ';')
            && chars.peek().is_none_or(|(_, n)| n.is_whitespace());
        if ends {
            out.push(&text[start..i + c.len_utf8()]);
            start = i + c.len_utf8();
        }
    }
    out.push(&text[start..]);
    out.into_iter()
        .map(str::trim)
        .filter(|s| s.chars().any(char::is_alphanumeric))
        .map(String::from)
        .collect()
}

/// The instructions, the same for every card of a game so they are read once.
pub fn instructions(g: &Game) -> String {
    let unit = g.fighter();
    let spell = g.spell();
    let stat = |i: usize| g.stats.get(i).map_or("Power", |s| &s.name);
    let element = g.elements.first().map_or("Fire", |e| &e.name);
    let resource = g.resources.first().map_or("Energy", |e| &e.name);
    let keyword = g.keywords.first().map_or("Guard", |k| &k.name);
    let list = |l: Vec<&str>| {
        if l.is_empty() {
            "none".to_string()
        } else {
            l.join(", ")
        }
    };
    let mut out = format!(
        "You read the rules text of a trading card and write down what it does as JSON. The lines are numbered. Give exactly one part for each line, in order.

\"when\": {when}.
\"do\": {does}.
\"to\": {to}.
\"cards\": {places}.
Card types: {types}. Elements: {elements}. Resources: {resources}. Keywords: {keywords}. Stats: {stats}.

Rules:
- A sentence of a {spell} with no moment named happens when \"this card is played\".
- A sentence that goes on with what the one before started is \"{SAME}\".
- A bonus with no end that a card gives to others while it is in play is \"always\". \"This turn\" or \"until end of turn\" is \"this_turn\": true.
- \"n\" is the number in the text. \"many\" is how many cards are chosen, when it is more than one. Leave out what the text does not say.
- \"tribe\" is a word for a kind of creature, in the singular (Goblin). It is never a card type.
- \"that card\" is the card the text just spoke of (\"it\").
- Adding a resource or element, also to a pool, is \"gain\".
- A cost before a colon goes in \"tap\" and \"pay\", with when \"I use it\".
- A sentence that is only flavor or only a keyword is {{\"skip\": true}}.
- \"If\" lines are what has to be true: {{\"if\": …}}. Say which cards are counted (\"cards\"), which resource the player has (\"have\"), what a card is or has (\"card\"), or whose \"turn\" it is. Leave out numbers.
- \"Which cards\" lines are {{\"which\": …}}. \"Moment\" lines only have \"when\" and its cost. \"Effect\" lines only have \"steps\".
- If a line needs something the lists do not have (a different action, copying, swapping), it is {{\"cannot\": what is missing}}. Never write something close instead.

Examples:\n",
        when = WHEN.join("; "),
        does = DO.join("; "),
        to = TO.join("; "),
        places = PLACES.join("; "),
        types = list(g.card_types.iter().map(|t| t.name.as_str()).collect()),
        elements = list(g.elements.iter().map(|t| t.name.as_str()).collect()),
        resources = list(g.resources.iter().map(|t| t.name.as_str()).collect()),
        keywords = list(g.keywords.iter().map(|t| t.name.as_str()).collect()),
        stats = list(g.stats.iter().map(|t| t.name.as_str()).collect()),
    );
    let does = |text: String| Line {
        ask: Ask::Do,
        text,
        follows: false,
    };
    let line = |ask: Ask, text: String| Line {
        ask,
        text,
        follows: false,
    };
    let mut example = |kind: &str, lines: &[Line], parts: Value| {
        out.push_str(&format!(
            "{}\n{}\n",
            question(kind, lines),
            json!({ "parts": parts })
        ));
    };
    example(
        spell,
        &[
            does(format!("Destroy an enemy {unit}.")),
            does("Your opponent discards 2 cards.".into()),
            does(format!("Return one of your {unit}s to your hand.")),
        ],
        json!([
            {"when": WHEN[0], "steps": [{"do": "destroy", "to": "an enemy card", "type": unit}]},
            {"when": SAME, "steps": [{"do": "discard", "n": 2, "to": "the enemy player"}]},
            {"when": SAME, "steps": [{"do": "return to hand", "to": "one of my cards", "type": unit}]}
        ]),
    );
    example(
        unit,
        &[
            does(format!("Your other Elves get +1 {}.", stat(0))),
            does(format!(
                "When this dies, deal 2 damage to your opponent and gain 1 {element}."
            )),
            does("The forest remembers.".into()),
        ],
        json!([
            {"when": "always", "steps": [{"do": "change stat", "n": 1, "stat": stat(0), "to": "each of my other cards", "tribe": "Elf"}]},
            {"when": "this card is destroyed", "steps": [{"do": "damage", "n": 2, "to": "the enemy player"}, {"do": "gain", "n": 1, "name": element, "to": "me"}]},
            {"skip": true}
        ]),
    );
    example(
        unit,
        &[
            does(format!(
                "Tap, 2 {resource}: One of your {unit}s gains {keyword} until end of turn."
            )),
            does("Untap it.".into()),
        ],
        json!([
            {"when": "I use it", "tap": true, "pay": [{"n": 2, "name": resource}], "steps": [{"do": "give keyword", "name": keyword, "to": "one of my cards", "type": unit, "this_turn": true}]},
            {"when": SAME, "steps": [{"do": "untap", "to": "that card"}]}
        ]),
    );
    example(
        unit,
        &[
            line(Ask::If, "you control three or more Elves".into()),
            does(format!(
                "Whenever you play a {element} {spell}, this gets +1 {} this turn.",
                stat(0)
            )),
            line(Ask::If, format!("it has 4 or more {}", stat(0))),
            does("Draw a card.".into()),
        ],
        json!([
            {"if": {"cards": "my cards", "tribe": "Elf"}},
            {"when": "I play a card", "of": {"type": spell, "element": element}, "steps": [{"do": "change stat", "n": 1, "stat": stat(0), "to": "this card", "this_turn": true}]},
            {"if": {"card": "that card", "stat": stat(0)}},
            {"when": SAME, "steps": [{"do": "draw", "n": 1, "to": "me"}]}
        ]),
    );
    example(
        unit,
        &[
            line(Ask::When, "When this enters play".into()),
            line(Ask::What, "draw two cards.".into()),
            line(Ask::What, format!("give an enemy {unit} -1 {}.", stat(0))),
            line(
                Ask::Cards,
                format!("{element} {spell} in your discard pile"),
            ),
            does("At the end of your turn, gain 1 Energy.".replace("Energy", resource)),
        ],
        json!([
            {"when": WHEN[0]},
            {"steps": [{"do": "draw", "n": 2, "to": "me"}]},
            {"steps": [{"do": "change stat", "n": -1, "stat": stat(0), "to": "an enemy card", "type": unit}]},
            {"which": {"cards": "cards in my discard pile", "type": spell, "element": element}},
            {"when": "my turn ends", "steps": [{"do": "gain", "n": 1, "name": resource, "to": "me"}]}
        ]),
    );
    example(
        spell,
        &[
            does(format!("Swap the {} of two {unit}s.", stat(0))),
            does("Copy it.".into()),
        ],
        json!([{"cannot": "swapping stats"}, {"cannot": "copying"}]),
    );
    out
}

/// Card text as plain words: icons become their names, formatting goes, and
/// keywords standing alone in braces are left out (the app reads those).
pub fn plain(text: &str) -> String {
    // The points of a list, however they are written.
    let text: String = text
        .lines()
        .map(|l| {
            let point = ["- ", "* ", "\u{2013} ", "\u{2022}"]
                .iter()
                .find_map(|p| l.trim_start().strip_prefix(p));
            point.map_or_else(|| format!("{l}\n"), |r| format!("\u{2022} {}\n", r.trim()))
        })
        .collect();
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(c) = rest.chars().next() {
        if let Some(end) = rest.strip_prefix('[').and_then(|r| r.find(']')) {
            let inside = &rest[1..=end];
            if let Some(icon) = inside.strip_prefix("icon=") {
                out.push_str(icon);
                rest = &rest[end + 2..];
                continue;
            }
            let tag = inside.trim_start_matches('/');
            if tag.starts_with("color") || tag.starts_with("font") {
                rest = &rest[end + 2..];
                continue;
            }
        }
        // ~fire.svg~ is a picture in the text.
        if let Some(end) = rest.strip_prefix('~').and_then(|r| r.find(['~', '\n'])) {
            let inside = &rest[1..=end];
            if let Some((name, _)) = inside
                .rsplit_once('.')
                .filter(|_| rest[end + 1..].starts_with('~'))
            {
                out.push_str(name.trim());
                out.push(' ');
                rest = &rest[end + 2..];
                continue;
            }
        }
        if let Some(r) = ["**", "__", "~~"].iter().find_map(|m| rest.strip_prefix(m)) {
            rest = r;
            continue;
        }
        if !matches!(c, '*' | '\\') {
            out.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    // "{Swift}. {Rally 2}." says nothing the app does not know.
    let mut text = String::new();
    let mut rest = out.as_str();
    while let Some(i) = rest.find('{') {
        let before = &rest[..i];
        let Some(end) = rest[i..].find('}') else {
            break;
        };
        let after = &rest[i + end + 1..];
        let alone = matches!(
            before.trim_end().chars().last(),
            None | Some('.' | ',' | '}')
        ) && matches!(
            after.trim_start().chars().next(),
            None | Some('.' | ',' | '{')
        );
        text.push_str(before);
        if alone {
            rest = after.trim_start().trim_start_matches(['.', ',']);
        } else {
            text.push_str(&rest[i + 1..i + end]);
            rest = after;
        }
    }
    text.push_str(rest);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cut_into_sentences() {
        assert_eq!(
            sentences("Gain 2.5 Mana. Draw!  Tap it; end"),
            ["Gain 2.5 Mana.", "Draw!", "Tap it;", "end"]
        );
        assert!(sentences(" . ").is_empty());
    }

    #[test]
    fn text_becomes_plain_words() {
        for (text, want) in [
            ("{Swift}. {Rally 2}. Draw a card.", "Draw a card."),
            ("{Swift}", ""),
            ("Your Birds have {Swift}.", "Your Birds have Swift."),
            (
                "Deal **2** damage.\n\n[icon=Fire] [color=#ff0000]now[/color]",
                "Deal 2 damage. Fire now",
            ),
            (
                "~Tap Card1.png~: Add one ~fire.svg~ to your pool.",
                "Tap Card1 : Add one fire to your pool.",
            ),
            ("a ~ b [note] é", "a ~ b [note] é"),
            ("{open", "{open"),
        ] {
            assert_eq!(plain(text), want);
        }
    }
}
