//! From what the model read to ability data in Homebrew's own format.
//! Anything that does not fit is refused in words instead of bent into shape.

use crate::game::{find, Game, Named};
use crate::reading::{says, Part, Pay, Step, Which, SAME};
use serde::Serialize;
use serde_json::{json, Map, Value};

/// One part of the text, as the app shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Outcome {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ability: Option<Value>,
    /// Why there is no ability.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The assistant sees nothing to do here: flavor, or only a keyword.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
    /// What to look at before accepting it.
    pub notes: Vec<String>,
}

const NUMBERS: &[&str] = &[
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];

/// The numbers from 2 up in a text.
pub fn numbers(text: &str) -> Vec<i64> {
    let mut out: Vec<i64> = text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|w| match w {
            "twice" | "both" => Some(2),
            _ => w
                .parse()
                .ok()
                .or_else(|| NUMBERS.iter().position(|n| *n == w).map(|n| n as i64)),
        })
        .filter(|n| *n > 1)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Words for things a reading has no way to say. A sentence with one of them
/// is turned down even when the model thinks it understood.
const BEYOND: &[(&str, &str)] = &[
    ("if", "a condition"),
    ("unless", "a condition"),
    ("while", "a condition"),
    ("only", "a restriction"),
    ("can't", "a restriction"),
    ("cannot", "a restriction"),
    ("must", "a restriction"),
    ("instead", "replacing what would happen"),
    ("choose one", "a choice between effects"),
    ("or", "a choice"),
    ("may pay", "an optional cost"),
    ("for each", "counting"),
    ("equal to", "counting"),
    ("as many", "counting"),
    ("x", "an amount X"),
    ("up to", "\"up to\" a number"),
    ("half", "halving"),
    ("double", "doubling"),
    ("search", "searching"),
    ("look at", "looking at cards"),
    ("reveal", "revealing cards"),
    ("coin", "a coin flip"),
    ("die roll", "dice"),
    ("dice", "dice"),
    ("copy", "copying"),
    ("swap", "swapping"),
    ("exchange", "swapping"),
    ("control of", "taking control"),
    ("cost", "changing a cost"),
    ("costs", "changing a cost"),
    ("counter target", "stopping another card"),
    ("next turn", "something later"),
];

pub fn beyond(text: &str) -> Option<&'static str> {
    let words: Vec<String> = text
        .to_lowercase()
        .replace('\u{2019}', "'")
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect();
    BEYOND.iter().find_map(|(what, why)| {
        let what: Vec<&str> = what.split(' ').collect();
        words
            .windows(what.len())
            .any(|w| w.iter().zip(&what).all(|(a, b)| a == b))
            .then_some(*why)
    })
}

/// "Whenever you play a Fire Spell, …": the words before the comma say which
/// cards, also when the model left them out.
fn about(mut of: Which, when: &str, text: &str, g: &Game) -> Which {
    if !about_another(when) {
        return Which::default();
    }
    let clause = text
        .split_once([',', ':'])
        .map_or(text, |(a, _)| a)
        .to_lowercase();
    if of.kind.is_empty() {
        of.kind = g
            .card_types
            .iter()
            .find(|t| says(&clause, &t.name))
            .map(|t| t.name.clone())
            .unwrap_or_default();
    }
    if of.element.is_empty() {
        of.element = g
            .elements
            .iter()
            .find(|e| says(&clause, &e.name))
            .map(|e| e.name.clone())
            .unwrap_or_default();
    }
    of
}

/// The moments that are about some other card than this one.
fn about_another(when: &str) -> bool {
    matches!(
        when,
        "I play a card"
            | "the enemy plays a card"
            | "one of my cards is destroyed"
            | "an enemy card is destroyed"
    )
}

/// "+1 Attack and +2 Health": the changes a text spells out.
pub fn changes(text: &str, g: &Game) -> Vec<(i64, String)> {
    let text = text.to_lowercase().replace('\u{2212}', "-");
    let mut out = vec![];
    for (i, c) in text.char_indices().filter(|(_, c)| matches!(c, '+' | '-')) {
        let rest = &text[i + 1..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let Ok(n) = rest[..digits].parse::<i64>() else {
            continue;
        };
        let after = rest[digits..].trim_start();
        if let Some(s) = g
            .stats
            .iter()
            .find(|s| after.starts_with(&s.name.to_lowercase()))
        {
            out.push((if c == '-' { -n } else { n }, s.name.clone()));
        }
    }
    out
}

/// The model sometimes drops the second of two changes. The text is exact
/// about these, so they are put back.
fn all_changes(mut steps: Vec<Step>, text: &str, g: &Game) -> Vec<Step> {
    let Some(at) = steps.iter().rposition(|s| s.what == "change stat") else {
        return steps;
    };
    let mut next = at + 1;
    for (n, stat) in changes(text, g) {
        if !steps
            .iter()
            .any(|s| s.what == "change stat" && s.stat == stat && s.n == Some(n))
        {
            let like = Step {
                n: Some(n),
                stat,
                ..steps[at].clone()
            };
            steps.insert(next, like);
            next += 1;
        }
    }
    steps
}

/// "Pay 1 Air and 2 Energy: …": the cost a text spells out. The model may
/// not drop any of it.
fn price(text: &str, g: &Game) -> Vec<Pay> {
    let Some((cost, _)) = text.split_once(':') else {
        return vec![];
    };
    let cost = cost.to_lowercase();
    let words: Vec<&str> = cost
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .collect();
    let mut out: Vec<Pay> = vec![];
    for (i, w) in words.iter().enumerate() {
        let n = w.parse().ok().or_else(|| match *w {
            "a" | "an" => Some(1),
            _ => NUMBERS.iter().position(|x| x == w).map(|n| n as i64),
        });
        let rest = words[i + 1..].join(" ");
        let named = g.resources.iter().chain(&g.elements).find(|x| {
            rest.strip_prefix(&x.name.to_lowercase())
                .is_some_and(|r| !r.starts_with(char::is_alphanumeric))
        });
        if let (Some(n), Some(x)) = (n.filter(|n| *n > 0), named) {
            if !out.iter().any(|p| p.name == x.name) {
                out.push(Pay {
                    n,
                    name: x.name.clone(),
                });
            }
        }
    }
    out
}

/// Verbs that are always the same step.
const VERBS: &[(&str, &[&str])] = &[
    ("draw", &["draw"]),
    ("discard", &["discard"]),
    ("destroy", &["destroy"]),
    ("sacrifice", &["sacrifice"]),
    ("deal", &["damage"]),
    ("return", &["return to hand", "return to play"]),
    ("tap", &["tap"]),
    ("untap", &["untap"]),
    ("create", &["create"]),
    ("attach", &["attach this"]),
];

/// The part of a sentence that says what happens, without its moment or cost.
pub fn doing(text: &str) -> String {
    let text = text.to_lowercase();
    if let Some((_, does)) = text.split_once(':') {
        return does.into();
    }
    match text.split_once(',') {
        Some((_, does))
            if ["when", "at ", "each time", "whenever", "after"]
                .iter()
                .any(|w| text.starts_with(w)) =>
        {
            does.into()
        }
        _ => text,
    }
}

/// A verb of the text that no step does.
fn left_out(steps: &[Step], text: &str) -> Option<&'static str> {
    let text = doing(text).replace("discard pile", "");
    VERBS
        .iter()
        .find(|(verb, does)| {
            says(&text, verb) && !steps.iter().any(|s| does.contains(&s.what.as_str()))
        })
        .map(|(verb, _)| *verb)
}

/// Sentences that happen at the same moment, as one ability.
struct Group {
    text: String,
    part: Part,
    /// "You may": the player is asked first.
    may: bool,
    notes: Vec<String>,
}

pub fn outcomes(parts: Vec<Part>, sentences: &[String], g: &Game) -> Vec<Outcome> {
    let turned_down = |text: &str, why: String| Outcome {
        text: text.into(),
        ability: None,
        problem: Some(why),
        skipped: false,
        notes: vec![],
    };
    let mut out: Vec<Result<Group, Outcome>> = vec![];
    for (i, text) in sentences.iter().enumerate() {
        let part = parts.get(i).cloned().unwrap_or_default();
        let missing = part.cannot.clone().or_else(|| {
            if part.skip {
                None
            } else {
                beyond(text).map(String::from)
            }
        });
        if let Some(what) = missing {
            out.push(Err(turned_down(
                text,
                format!("The assistant can't make this yet: {what}."),
            )));
            continue;
        }
        let spelled = price(text, g);
        let pay = if !spelled.is_empty() && part.when.starts_with("I use it") {
            spelled
        } else {
            part.pay
        };
        let part = Part {
            pay,
            of: about(part.of, &part.when, text, g),
            steps: all_changes(part.steps, text, g),
            ..part
        };
        let notes: Vec<String> = left_out(&part.steps, text)
            .map(|v| format!("The text says \"{v}\", and the ability does not."))
            .into_iter()
            .collect();
        if part.skip {
            // Something with a number or a colon is not flavor.
            let doubtful = !numbers(text).is_empty() || text.contains(':');
            out.push(Err(if doubtful {
                turned_down(text, "The assistant did not understand this part.".into())
            } else {
                Outcome {
                    skipped: true,
                    problem: None,
                    ..turned_down(text, String::new())
                }
            }));
            continue;
        }
        let may = text.to_lowercase().contains("you may ");
        let same = part.when == SAME;
        match out.last_mut() {
            Some(Ok(last))
                if !may
                    && !last.may
                    && (same
                        || (part.when == last.part.when
                            && part.of == last.part.of
                            && part.pay.is_empty()
                            && !part.tap
                            && !part.when.starts_with("I use it"))) =>
            {
                last.text = format!("{} {text}", last.text);
                last.part.steps.extend(part.steps);
                last.notes.extend(notes);
            }
            // Its beginning was not understood, so neither is this.
            Some(Err(e)) if same && !e.skipped => out.push(Err(turned_down(
                text,
                "This goes on with a part the assistant could not make.".into(),
            ))),
            _ if same && !may => {
                // The first sentence, or after flavor: when it is played.
                out.push(Ok(Group {
                    text: text.clone(),
                    part: Part {
                        when: "this card is played".into(),
                        ..part
                    },
                    may,
                    notes,
                }));
            }
            Some(Ok(last)) if same => {
                let when = last.part.when.clone();
                let of = last.part.of.clone();
                out.push(Ok(Group {
                    text: text.clone(),
                    part: Part { when, of, ..part },
                    may,
                    notes,
                }));
            }
            _ => out.push(Ok(Group {
                text: text.clone(),
                part,
                may,
                notes,
            })),
        }
    }
    out.into_iter()
        .map(|o| o.map_or_else(|e| e, |p| outcome(&p, g)))
        .collect()
}

fn outcome(p: &Group, g: &Game) -> Outcome {
    let mut notes = p.notes.clone();
    let built = ability(&p.part, p.may, g, &mut notes);
    if built.is_ok() {
        let steps = p
            .part
            .steps
            .iter()
            .flat_map(|s| [s.n.map(i64::abs), s.many.map(i64::from)])
            .flatten();
        let mut used: Vec<i64> = p
            .part
            .pay
            .iter()
            .map(|c| c.n)
            .chain(steps)
            .filter(|n| *n > 1)
            .collect();
        used.sort_unstable();
        used.dedup();
        if used != numbers(&p.text) {
            notes.push("The numbers in the ability and in the text are not the same.".into());
        }
    }
    if built.is_ok() && p.part.when.starts_with("I use it") {
        let clause = p.text.split_once(':').map_or("", |(c, _)| c).to_lowercase();
        let asks = says(&clause, "pay") && p.part.pay.is_empty();
        let taps = (says(&clause, "tap") || says(&clause, "exhaust")) && !p.part.tap;
        if asks || taps {
            notes.push("The text has a cost that the ability does not.".into());
        }
    }
    let (ability, problem) = match built {
        Ok(a) => (Some(a), None),
        Err(e) => (
            None,
            Some(format!("The assistant could not make this: {e}.")),
        ),
    };
    Outcome {
        text: p.text.clone(),
        ability,
        problem,
        skipped: false,
        notes,
    }
}

fn id<'a>(list: &'a [Named], name: &str, what: &str) -> Result<&'a str, String> {
    find(list, name).map(|x| x.id.as_str()).ok_or_else(|| {
        if name.is_empty() {
            format!("it does not say which {what}")
        } else {
            format!("your game has no {what} called \"{name}\"")
        }
    })
}

fn need<'a>(x: &'a Option<String>, what: &str) -> Result<&'a str, String> {
    x.as_deref()
        .ok_or_else(|| format!("your game has no {what}"))
}

/// The parts of a card filter that say what kind of card.
fn kind(w: &Which, g: &Game) -> Result<Map<String, Value>, String> {
    let mut f = Map::new();
    let mut tribe = w.tribe.trim().to_string();
    if !w.kind.is_empty() {
        let t = g
            .card_types
            .iter()
            .find(|t| t.name == w.kind)
            .ok_or("it names a card type your game does not have")?;
        f.insert("cardTypeId".into(), json!(t.id));
    }
    if !w.element.is_empty() {
        f.insert(
            "elementId".into(),
            json!(id(&g.elements, &w.element, "element")?),
        );
    }
    // "Units" is a type and "Fire" an element, whatever the model called it.
    let is = |n: &str| {
        tribe.eq_ignore_ascii_case(n)
            || tribe
                .strip_suffix('s')
                .is_some_and(|t| t.eq_ignore_ascii_case(n))
    };
    if let Some(t) = g.card_types.iter().find(|t| is(&t.name)) {
        f.insert("cardTypeId".into(), json!(t.id));
        tribe.clear();
    } else if let Some(e) = g.elements.iter().find(|e| is(&e.name)) {
        f.insert("elementId".into(), json!(e.id));
        tribe.clear();
    } else if matches!(
        tribe.to_lowercase().as_str(),
        "card" | "cards" | "creature" | "creatures"
    ) {
        tribe.clear();
    }
    if !tribe.is_empty() {
        f.insert("tag".into(), json!(tribe));
    }
    Ok(f)
}

fn trigger(p: &Part, g: &Game) -> Result<Value, String> {
    let this = json!({"who": "this"});
    let others = |who: &str| -> Result<Value, String> {
        let mut s = kind(&p.of, g)?;
        s.insert("who".into(), json!(who));
        Ok(Value::Object(s))
    };
    let on = |event: &str, source: Value| json!({"event": event, "source": source});
    Ok(match p.when.as_str() {
        "this card is played" => on("played", this),
        "this card is destroyed" => on("destroyed", this),
        "this card attacks" => on("attacks", this),
        "this card blocks" => on("blocks", this),
        "this card deals damage" => on("dealsDamage", this),
        "this card is damaged" => on("damaged", this),
        "I play a card" => on("played", others("mine")?),
        "the enemy plays a card" => on("played", others("opponents")?),
        "one of my cards is destroyed" => on("destroyed", others("mine")?),
        "an enemy card is destroyed" => on("destroyed", others("opponents")?),
        "my turn starts" => json!({"event": "turnStarts", "whose": "self"}),
        "my turn ends" => json!({"event": "turnEnds", "whose": "self"}),
        "always" => json!({"event": "ongoing"}),
        "I use it" => json!({"event": "activated", "oncePerTurn": false}),
        "I use it, once per turn" => json!({"event": "activated", "oncePerTurn": true}),
        other => return Err(format!("\"{other}\" is not a moment Homebrew knows")),
    })
}

struct Targets {
    list: Vec<Value>,
    /// What "that card" means.
    that: Option<String>,
}

impl Targets {
    fn add(&mut self, mut spec: Value, that: bool) -> String {
        let key = format!("t{}", self.list.len() + 1);
        spec["key"] = json!(key);
        self.list.push(spec);
        if that {
            self.that = Some(key.clone());
        }
        key
    }

    /// A target group for cards, or the name of a card everything knows.
    fn cards(&mut self, s: &Step, g: &Game, always: bool) -> Result<String, String> {
        let mut f = kind(
            &Which {
                kind: s.kind.clone(),
                element: s.element.clone(),
                tribe: s.tribe.clone(),
            },
            g,
        )?;
        let (owner, chooser) = match s.to.as_str() {
            "this card" => return Ok("this".into()),
            "that card" => {
                return self
                    .that
                    .clone()
                    .ok_or_else(|| "it does not say which card is meant".into())
            }
            "an enemy card" => ("opponent", "controller"),
            "each enemy card" => ("opponent", "all"),
            "a random enemy card" => ("opponent", "random"),
            "one of my cards" => ("self", "controller"),
            "each of my cards" => ("self", "all"),
            "each of my other cards" => {
                f.insert("excludeSelf".into(), json!(true));
                ("self", "all")
            }
            "another of my cards" => {
                f.insert("excludeSelf".into(), json!(true));
                ("self", "controller")
            }
            "any one card" => ("any", "controller"),
            "each card" => ("any", "all"),
            "a card in my discard pile" => {
                f.insert("zone".into(), json!(need(&g.discard, "discard pile")?));
                ("self", "controller")
            }
            "" => return Err("it does not say which card".into()),
            _ => return Err(format!("\"{}\" can't be done to a player", s.what)),
        };
        if always && chooser != "all" {
            return Err("an ability that is always on can't ask for a choice".into());
        }
        if !f.contains_key("zone") {
            if let Some(z) = &g.play {
                f.insert("zone".into(), json!(z));
            }
        }
        f.insert("owner".into(), json!(owner));
        let n = s.many.unwrap_or(1);
        let count = if chooser == "all" {
            json!({"min": 0, "max": 20})
        } else {
            json!({"min": n, "max": n})
        };
        // "+1 Attack and +1 Health" is about the same cards.
        if let Some(same) = self.list.iter().find(|t| {
            chooser == "all" && t["chooser"] == "all" && t["filter"] == Value::Object(f.clone())
        }) {
            return Ok(same["key"].as_str().unwrap_or_default().into());
        }
        Ok(self.add(
            json!({"kind": "card", "filter": f, "count": count, "chooser": chooser}),
            true,
        ))
    }

    fn players(&mut self, s: &Step) -> Result<String, String> {
        Ok(match s.to.as_str() {
            "me" | "" => "controller".into(),
            "the enemy player" => "opponent".into(),
            "each player" => self.add(json!({"kind": "player", "player": "any", "count": {"min": 0, "max": 20}, "chooser": "all"}), false),
            _ => return Err(format!("\"{}\" is done by players, not cards", s.what)),
        })
    }
}

fn is_player(to: &str) -> bool {
    matches!(to, "me" | "the enemy player" | "each player")
}

fn step(
    s: &Step,
    g: &Game,
    t: &mut Targets,
    always: bool,
    notes: &mut Vec<String>,
) -> Result<Value, String> {
    let n = s.n.unwrap_or(1);
    let mut params = Map::new();
    let mut set = |k: &str, v: Value| {
        params.insert(k.into(), v);
    };
    let positive = || {
        if n > 0 {
            Ok(n)
        } else {
            Err("it needs a number above 0".to_string())
        }
    };
    let (effect, target) = match s.what.as_str() {
        "damage" | "heal" => {
            set("amount", json!(positive()?));
            let target = if is_player(&s.to) {
                set(
                    "resource",
                    json!(need(&g.life, "resource that damage to a player lowers")?),
                );
                t.players(s)?
            } else {
                set("field", json!(need(&g.health, "stat that damage lowers")?));
                t.cards(s, g, always)?
            };
            (if s.what == "heal" { "heal" } else { "damage" }, target)
        }
        "draw" => {
            set("count", json!(positive()?));
            ("draw", t.players(s)?)
        }
        "discard" => {
            set("count", json!(positive()?));
            notes.push(
                "The cards are discarded at random. To let the player pick, change it to a choice."
                    .into(),
            );
            ("discard", t.players(s)?)
        }
        "mill" => {
            set("count", json!(positive()?));
            ("mill", t.players(s)?)
        }
        "destroy" => ("destroy", t.cards(s, g, always)?),
        "sacrifice" => {
            if s.to.contains("enemy") || is_player(&s.to) {
                return Err("only your own cards can be sacrificed".into());
            }
            ("sacrifice", t.cards(s, g, always)?)
        }
        "return to hand" => {
            set("to", json!(need(&g.hand, "hand")?));
            set("side", json!("owner"));
            ("move", t.cards(s, g, always)?)
        }
        "return to play" => {
            if s.to != "a card in my discard pile" && s.to != "that card" {
                return Err("only a card from your discard pile can return to play".into());
            }
            set("to", json!(need(&g.play, "play zone")?));
            ("summon", t.cards(s, g, always)?)
        }
        "create" => {
            set("card", json!(id(&g.cards, &s.name, "card")?));
            set("zone", json!(need(&g.play, "play zone")?));
            set("count", json!(positive()?));
            if !is_player(&s.to) && !s.to.is_empty() {
                return Err("cards are created for a player".into());
            }
            ("create-token", t.players(s)?)
        }
        "change stat" => {
            set("field", json!(id(&g.stats, &s.stat, "stat")?));
            if n == 0 {
                return Err("it does not say by how much".into());
            }
            set("amount", json!(n));
            ("modify-value", t.cards(s, g, always)?)
        }
        "give keyword" => {
            set("keyword", json!(id(&g.keywords, &s.name, "keyword")?));
            ("add-keyword", t.cards(s, g, always)?)
        }
        // "Gain 2 Health" for a player is healing them.
        "gain"
            if g.life.is_some()
                && find(&g.resources, &s.name).map(|r| &r.id) == g.life.as_ref() =>
        {
            return step(
                &Step {
                    what: "heal".into(),
                    to: if s.to.is_empty() {
                        "me".into()
                    } else {
                        s.to.clone()
                    },
                    ..s.clone()
                },
                g,
                t,
                always,
                notes,
            );
        }
        "gain" | "lose" => {
            set("amount", json!(positive()?));
            if s.what == "lose" {
                set("mode", json!("subtract"));
            }
            let e = if let Some(r) = find(&g.resources, &s.name) {
                set("resource", json!(r.id));
                "modify-resource"
            } else {
                set(
                    "element",
                    json!(id(&g.elements, &s.name, "resource or element")?),
                );
                "modify-pool"
            };
            (e, t.players(s)?)
        }
        "attach this" => {
            // What is attached is this card; the chosen card is what it goes onto.
            let onto = t.cards(s, g, always)?;
            if onto == "this" {
                return Err("it does not say what to attach it to".into());
            }
            set("onto", json!(onto));
            ("attach", "this".into())
        }
        "tap" | "untap" => {
            set("mode", json!(s.what));
            ("tap", t.cards(s, g, always)?)
        }
        "add counter" => {
            if s.name.is_empty() {
                return Err("it does not say which counter".into());
            }
            set("name", json!(s.name));
            set("amount", json!(positive()?));
            ("counter", t.cards(s, g, always)?)
        }
        "extra turn" => {
            set("count", json!(positive()?));
            ("extra-turn", t.players(s)?)
        }
        other => return Err(format!("\"{other}\" is not something Homebrew can do")),
    };
    let lasting = matches!(effect, "modify-value" | "add-keyword");
    if always && !lasting {
        return Err(format!(
            "\"{}\" happens at a moment, so it can't be always on",
            s.what
        ));
    }
    if lasting && s.this_turn {
        params.insert("duration".into(), json!({"type": "endOfTurn"}));
    }
    Ok(
        json!({"do": "effect", "effect": format!("cardforge.{effect}"), "target": target, "params": params}),
    )
}

fn ability(p: &Part, may: bool, g: &Game, notes: &mut Vec<String>) -> Result<Value, String> {
    let trigger = trigger(p, g)?;
    let always = p.when == "always";
    let used = p.when.starts_with("I use it");
    let mut t = Targets {
        list: vec![],
        that: Some(
            if about_another(&p.when) {
                "trigger"
            } else {
                "this"
            }
            .into(),
        ),
    };
    let steps = p
        .steps
        .iter()
        .map(|s| step(s, g, &mut t, always, notes))
        .collect::<Result<Vec<_>, _>>()?;
    let mut a = json!({"abilityVersion": 1, "name": "", "trigger": trigger});
    if p.tap || !p.pay.is_empty() {
        if !used {
            return Err("only an ability the player uses can have a cost".into());
        }
        let (mut resources, mut elements) = (Map::new(), Map::new());
        for c in &p.pay {
            if let Some(r) = find(&g.resources, &c.name) {
                resources.insert(r.id.clone(), json!(c.n));
            } else {
                elements.insert(
                    id(&g.elements, &c.name, "resource or element")?.into(),
                    json!(c.n),
                );
            }
        }
        let mut cost = Map::new();
        for (k, v) in [("resources", resources), ("elements", elements)] {
            if !v.is_empty() {
                cost.insert(k.into(), Value::Object(v));
            }
        }
        if p.tap {
            cost.insert("tap".into(), json!(true));
        }
        a["cost"] = Value::Object(cost);
    }
    if !t.list.is_empty() {
        a["targets"] = json!(t.list);
    }
    if may && always {
        return Err("an ability that is always on can't ask".into());
    }
    a["steps"] = if may {
        json!([{"do": "may", "key": "agree", "steps": steps}])
    } else {
        json!(steps)
    };
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::Reading;

    pub fn game() -> Game {
        serde_json::from_value(json!({
            "cardTypes": [{"id": "unit", "name": "Unit", "fights": true}, {"id": "spell", "name": "Spell"}],
            "elements": [{"id": "fire", "name": "Fire"}], "resources": [{"id": "hp", "name": "Health"}, {"id": "en", "name": "Energy"}],
            "keywords": [{"id": "swift", "name": "Swift"}], "stats": [{"id": "attack", "name": "Attack"}, {"id": "health", "name": "Health"}],
            "health": "health", "life": "hp", "hand": "hand", "discard": "discard", "play": "field", "cards": [{"id": "sk", "name": "Skeleton"}]
        }))
        .unwrap()
    }

    fn read(text: &str, parts: Value) -> Vec<Outcome> {
        let r: Reading = serde_json::from_value(json!({ "parts": parts })).unwrap();
        outcomes(r.parts, &crate::reading::sentences(text), &game())
    }

    #[test]
    fn it_builds_homebrew_abilities() {
        let o = read(
            "Deal 3 damage to an enemy Unit. Tap it. At the start of your turn, draw a card.",
            json!([
                {"when": "this card is played", "steps": [{"do": "damage", "n": 3, "to": "an enemy card", "type": "Unit"}]},
                {"when": SAME, "steps": [{"do": "tap", "to": "that card"}]},
                {"when": "my turn starts", "steps": [{"do": "draw", "n": 1}]}
            ]),
        );
        assert_eq!(o.len(), 2);
        assert_eq!(o[0].text, "Deal 3 damage to an enemy Unit. Tap it.");
        assert!(o.iter().all(|o| o.notes.is_empty()), "{o:?}");
        let a = o[0].ability.as_ref().unwrap();
        assert_eq!(
            a["targets"],
            json!([{"kind": "card", "filter": {"cardTypeId": "unit", "zone": "field", "owner": "opponent"}, "count": {"min": 1, "max": 1}, "chooser": "controller", "key": "t1"}])
        );
        assert_eq!(
            a["steps"][0]["params"],
            json!({"amount": 3, "field": "health"})
        );
        assert_eq!(a["steps"][1]["target"], "t1");
    }

    #[test]
    fn it_reads_which_cards_a_moment_is_about() {
        let o = read(
            "Whenever you play a Fire Spell, draw a card.",
            json!([{"when": "I play a card", "steps": [{"do": "draw"}]}]),
        );
        assert_eq!(
            o[0].ability.as_ref().unwrap()["trigger"]["source"],
            json!({"cardTypeId": "spell", "elementId": "fire", "who": "mine"})
        );
    }

    #[test]
    fn both_of_two_changes_are_made() {
        let step = json!({"do": "change stat", "n": 1, "stat": "Attack", "to": "each of my cards"});
        let o = read(
            "Your Units get +1 Attack and +2 Health.",
            json!([{"when": "always", "steps": [step]}]),
        );
        let a = o[0].ability.as_ref().unwrap();
        assert_eq!(
            (&a["steps"][1]["params"], &a["steps"][1]["target"]),
            (&json!({"field": "health", "amount": 2}), &json!("t1"))
        );
        assert!(o[0].notes.is_empty());
    }

    #[test]
    fn a_cost_in_the_text_is_never_dropped() {
        let o = read(
            "Tap, pay two Energy and 1 Fire: draw a card.",
            json!([{"when": "I use it", "tap": true, "steps": [{"do": "draw"}]}]),
        );
        assert_eq!(
            o[0].ability.as_ref().unwrap()["cost"],
            json!({"resources": {"en": 2}, "elements": {"fire": 1}, "tap": true})
        );
        assert!(o[0].notes.is_empty(), "{o:?}");
        // Without a price in numbers the creator is told.
        let o = read(
            "Pay some Energy: draw a card.",
            json!([{"when": "I use it", "steps": [{"do": "draw"}]}]),
        );
        assert!(o[0].notes[0].contains("cost"));
    }

    #[test]
    fn you_may_asks_first() {
        let draw = json!({"when": "my turn starts", "steps": [{"do": "draw"}]});
        let o = read(
            "At the start of your turn, you may draw a card.",
            json!([draw]),
        );
        assert_eq!(o[0].ability.as_ref().unwrap()["steps"][0]["do"], "may");
    }

    #[test]
    fn it_says_what_it_can_not_do() {
        for (part, why) in [
            (
                json!({"when": "always", "steps": [{"do": "draw", "to": "me"}]}),
                "can't be always on",
            ),
            (
                json!({"when": "always", "steps": [{"do": "change stat", "n": 1, "stat": "Attack", "to": "an enemy card"}]}),
                "can't ask",
            ),
            (
                json!({"when": "my turn starts", "steps": [{"do": "create", "n": 1, "name": "Dragon"}]}),
                "no card called \"Dragon\"",
            ),
            (
                json!({"when": "my turn starts", "steps": [{"do": "sacrifice", "to": "an enemy card"}]}),
                "your own cards",
            ),
            (
                json!({"when": "my turn starts", "tap": true, "steps": [{"do": "draw"}]}),
                "can have a cost",
            ),
            (json!({"cannot": "swapping"}), "swapping"),
        ] {
            let o = read("Words.", json!([part]));
            assert!(
                o[0].ability.is_none() && o[0].problem.as_ref().unwrap().contains(why),
                "{o:?}"
            );
        }
        // However sure the model is.
        let draw = json!({"when": "this card is played", "steps": [{"do": "draw", "to": "me"}]});
        for text in [
            "If you control a Unit, draw a card.",
            "Draw a card for each Unit.",
            "Draw X cards.",
            "Flip a coin.",
        ] {
            assert!(read(text, json!([draw]))[0].ability.is_none(), "{text}");
        }
        let on = json!({"when": SAME, "steps": [{"do": "draw", "to": "me"}]});
        assert!(read("Flip a coin. Then draw a card.", json!([draw, on]))
            .iter()
            .all(|o| o.ability.is_none()));
    }

    #[test]
    fn it_points_at_what_looks_wrong() {
        let draw = |n: i64| json!([{"when": "this card is played", "steps": [{"do": "draw", "n": n, "to": "me"}]}]);
        assert!(read("Draw two cards.", draw(2))[0].notes.is_empty());
        assert!(read("Draw two cards.", draw(3))[0].notes[0].contains("numbers"));
        let damage = json!([{"when": "this card is played", "steps": [{"do": "damage", "n": 2, "to": "the enemy player"}]}]);
        assert!(read(
            "When played, deal 2 damage to the enemy player.",
            damage.clone()
        )[0]
        .notes
        .is_empty());
        assert!(
            read("Deal 2 damage to the enemy player and draw a card.", damage)[0].notes[0]
                .contains("draw")
        );
        let skip = json!([{"skip": true}]);
        assert!(read("The forest remembers.", skip.clone())[0].skipped);
        assert!(read("Gain 3 Health.", skip)[0].problem.is_some());
        assert!(
            read("Draw a card.", json!([]))[0].ability.is_none(),
            "an answer that stops early"
        );
    }
}
