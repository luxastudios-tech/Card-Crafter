//! From what the model read to ability data in Homebrew's own format.
//! Anything that does not fit is refused in words instead of bent into shape.

use crate::cut::{compares, Clause, Cond, Deck, Line, Link, Per, To};
use crate::game::{find, Game, Named};
use crate::reading::{says, Part, Pay, Step, Test, Which, SAME};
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

pub const NUMBERS: &[&str] = &[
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

/// Words for things a line has no way to say (`cut.rs` has taken out what it
/// knows). A sentence with one of them is turned down even when the model thinks it understood.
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
pub fn price(text: &str, g: &Game) -> Vec<Pay> {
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

/// A name in the text ("your other Knights") that is nowhere in the steps.
fn unheard(steps: &[Step], text: &str, g: &Game) -> Option<String> {
    let does = text.get(text.len().checked_sub(doing(text).len())?..)?;
    let known = [&g.elements, &g.resources, &g.keywords, &g.stats, &g.cards]
        .into_iter()
        .flatten()
        .map(|x| x.name.as_str())
        .chain(g.card_types.iter().map(|t| t.name.as_str()))
        .chain(g.discard_name.as_deref())
        .chain(g.play_name.as_deref())
        .chain(
            steps
                .iter()
                .flat_map(|s| [s.tribe.as_str(), s.name.as_str()]),
        )
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    // The first word has a capital anyway.
    does.split_whitespace()
        .skip(1)
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| w.chars().next().is_some_and(char::is_uppercase) && *w != "I")
        .find(|w| {
            let one = crate::reading::singular(&w.to_lowercase()).to_lowercase();
            !known.contains(&one)
        })
        .map(String::from)
}

/// Something that is done, read.
#[derive(Clone)]
struct Doing {
    steps: Vec<Step>,
    label: String,
    per: Option<Value>,
    with: Map<String, Value>,
    up_to: bool,
    /// The text says to what it is done.
    aimed: bool,
}

impl Doing {
    /// "Deal 4 damage instead" is done to what the sentence before said.
    fn aim_like(&mut self, before: &[What]) {
        let [What::Do(b)] = before else { return };
        if self.aimed {
            return;
        }
        for s in &mut self.steps {
            if let Some(like) = b.steps.iter().find(|x| x.what == s.what) {
                *s = Step {
                    n: s.n,
                    stat: s.stat.clone(),
                    name: s.name.clone(),
                    this_turn: s.this_turn,
                    ..like.clone()
                };
                self.with = b.with.clone();
                self.up_to = b.up_to;
            }
        }
    }
}

/// What a sentence adds to an ability.
#[derive(Clone)]
enum What {
    Do(Doing),
    Choose(Vec<Doing>),
    Deck(Deck, Map<String, Value>),
}

/// The steps of a sentence, and when they are done.
struct Block {
    what: Vec<What>,
    only_if: Option<Value>,
    /// The condition is about a card an earlier sentence picked.
    about_that: bool,
    /// What happens when the condition is false or the answer is no.
    otherwise: Vec<What>,
    /// "Instead": what happens when the condition is false was there first,
    /// and both are done to the same card.
    instead: bool,
    /// A player picks cards for it.
    picks: bool,
}

/// Sentences that happen at the same moment, as one ability.
struct Group {
    text: String,
    part: Part,
    /// "You may": the player is asked first.
    may: bool,
    price: Vec<Pay>,
    blocks: Vec<Block>,
    notes: Vec<String>,
}

fn turned_down(text: &str, why: String) -> Outcome {
    Outcome {
        text: text.into(),
        ability: None,
        problem: Some(why),
        skipped: false,
        notes: vec![],
    }
}

/// Everything a clause says, with the model's answers filled in.
struct Read {
    part: Part,
    block: Block,
    notes: Vec<String>,
    /// It speaks of a card without saying which: "it".
    of_that: bool,
}

fn read(c: &Clause, lines: &[Line], parts: &[Part], g: &Game) -> Result<Read, Box<Outcome>> {
    let missing = |what: String| {
        let why = format!("The assistant can't make this yet: {what}.");
        Box::new(turned_down("", why))
    };
    if let Some(why) = &c.cannot {
        return Err(missing(why.clone()));
    }
    let get = |line: usize| -> Result<(Part, &str), Box<Outcome>> {
        let part = parts.get(line).cloned().unwrap_or_default();
        match &part.cannot {
            Some(why) => Err(missing(why.clone())),
            None => Ok((part, lines[line].text.as_str())),
        }
    };
    let broken = |why: String| {
        let why = format!("The assistant could not make this: {why}.");
        Box::new(turned_down("", why))
    };
    let mut notes = vec![];
    let mut part = Part::default();
    if let Some(l) = c.when {
        let (p, text) = get(l)?;
        part = Part {
            tap: p.tap || p.when.starts_with("I use it") && taps(text),
            of: about(p.of.clone(), &p.when, text, g),
            pay: paid(&p, text, g, &mut notes),
            ..p
        };
    } else if c.acts.len() != 1 {
        part.when = SAME.into();
    }
    let mut doing = vec![];
    for a in &c.acts {
        let (mut p, text) = get(a.line)?;
        p.tap |= p.when.starts_with("I use it") && taps(text);
        if p.skip {
            // Something with a number or a colon is not flavor, and neither
            // is what follows a condition.
            let doubtful = !numbers(text).is_empty()
                || text.contains(':')
                || !c.only_if.is_empty()
                || c.link != Link::None;
            return Err(Box::new(if doubtful {
                turned_down("", "The assistant did not understand this part.".into())
            } else {
                Outcome {
                    skipped: true,
                    problem: None,
                    ..turned_down("", String::new())
                }
            }));
        }
        let steps = all_changes(p.steps.clone(), text, g);
        if let Some(v) = left_out(&steps, text) {
            notes.push(format!("The text says \"{v}\", and the ability does not."));
        }
        if let Some(w) = unheard(&steps, text, g) {
            notes.push(format!("The text says \"{w}\", and the ability does not."));
        }
        let pay = paid(&p, text, g, &mut notes);
        let used: Vec<i64> = {
            let steps = steps
                .iter()
                .flat_map(|s| [s.n.map(i64::abs), s.many.map(i64::from)])
                .flatten();
            let mut l: Vec<i64> = pay.iter().map(|c| c.n).chain(steps).collect();
            l.retain(|n| *n > 1);
            l.sort_unstable();
            l.dedup();
            l
        };
        if used != numbers(text) {
            notes.push("The numbers in the ability and in the text are not the same.".into());
        }
        doing.push(Doing {
            steps,
            label: label(text),
            per: match &a.per {
                None => None,
                Some(Per::Stat(field)) => Some(json!({"$field": field, "of": "this"})),
                Some(Per::Cards(l)) => {
                    let (p, _) = get(*l)?;
                    let f =
                        counted(&p.cards.unwrap_or_default(), &Map::new(), g).map_err(broken)?;
                    Some(json!({ "$count": f }))
                }
            },
            with: a.with.clone(),
            up_to: a.up_to,
            aimed: [" to ", " it", "this ", "enem", "your ", "each ", "oppo"]
                .iter()
                .any(|w| text.to_lowercase().contains(w)),
        });
        if c.acts.len() == 1 && c.when.is_none() {
            part = Part {
                pay,
                of: about(p.of.clone(), &p.when, text, g),
                ..p
            };
        }
    }
    let mut only_if = vec![];
    let mut about_that = false;
    for cond in &c.only_if {
        let (p, text) = get(cond.line)?;
        let t = p.test.unwrap_or_default();
        about_that |= t.card == "that card";
        only_if.push(condition(&t, text, cond, g).map_err(broken)?);
    }
    let of_that = doing
        .iter()
        .flat_map(|d| &d.steps)
        .any(|s| s.to == "that card");
    let picks = c.deck.is_some()
        || doing.iter().flat_map(|d| &d.steps).any(|s| {
            matches!(
                s.to.as_str(),
                "an enemy card"
                    | "one of my cards"
                    | "another of my cards"
                    | "any one card"
                    | "a card in my discard pile"
            )
        });
    let what = if let Some(d) = &c.deck {
        let which = match d.which {
            None => Map::new(),
            Some(l) => {
                let t = get(l)?.0.cards.unwrap_or_default();
                kind(&t.which(), g).map_err(broken)?
            }
        };
        What::Deck(d.clone(), which)
    } else if doing.len() == 1 {
        What::Do(doing.remove(0))
    } else {
        What::Choose(doing)
    };
    Ok(Read {
        part,
        block: Block {
            what: vec![what],
            only_if: match only_if.len() {
                0 => None,
                1 => only_if.pop(),
                _ => Some(json!({"type": "all", "conditions": only_if})),
            },
            about_that,
            otherwise: vec![],
            instead: false,
            picks,
        },
        notes,
        of_that,
    })
}

/// "Tap, pay 2 Energy: …" has to be tapped, also when the model forgets it.
fn taps(text: &str) -> bool {
    text.split_once(':').is_some_and(|(cost, _)| {
        let cost = cost.to_lowercase();
        says(&cost, "tap") || says(&cost, "exhaust")
    })
}

/// The cost of an ability, as the text spells it out.
fn paid(p: &Part, text: &str, g: &Game, notes: &mut Vec<String>) -> Vec<Pay> {
    if !p.when.starts_with("I use it") {
        return p.pay.clone();
    }
    let spelled = price(text, g);
    let pay = if spelled.is_empty() {
        p.pay.clone()
    } else {
        spelled
    };
    let clause = text.split_once(':').map_or("", |(c, _)| c).to_lowercase();
    let asks = says(&clause, "pay") && pay.is_empty();
    if asks {
        notes.push("The text has a cost that the ability does not.".into());
    }
    pay
}

/// The words on the button of a choice.
fn label(text: &str) -> String {
    let text = text.trim_end_matches('.');
    let mut c = text.chars();
    let whole: String = c
        .next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default();
    if whole.chars().count() <= 60 {
        return whole;
    }
    whole.chars().take(59).chain(['\u{2026}']).collect()
}

/// `clauses` and `lines` are what `cut` made of the sentences, `parts` what
/// the model said about the lines.
pub fn outcomes(
    parts: &[Part],
    clauses: &[Clause],
    lines: &[Line],
    sentences: &[String],
    g: &Game,
) -> Vec<Outcome> {
    let mut out: Vec<Result<Group, Outcome>> = vec![];
    for c in clauses {
        let text = sentences[c.from..c.until].join(" ");
        let read = match read(c, lines, parts, g) {
            Ok(r) => r,
            Err(e) => {
                out.push(Err(Outcome { text, ..*e }));
                continue;
            }
        };
        let may = text.to_lowercase().contains("you may ")
            && !matches!(&read.block.what[0], What::Deck(..));
        add(&mut out, c, read, text, may);
    }
    out.into_iter()
        .map(|o| o.map_or_else(|e| e, |p| outcome(p, g)))
        .collect()
}

/// Put a sentence into the ability it goes on with, or start a new one.
fn add(out: &mut Vec<Result<Group, Outcome>>, c: &Clause, r: Read, text: String, may: bool) {
    let Read {
        part,
        mut block,
        notes,
        of_that,
    } = r;
    let same = part.when == SAME;
    let last = match out.last_mut() {
        // Its beginning was not understood, so neither is this.
        Some(Err(e)) if (same || c.link != Link::None) && !e.skipped => {
            out.push(Err(turned_down(
                &text,
                "This goes on with a part the assistant could not make.".into(),
            )));
            return;
        }
        Some(Ok(g)) => Some(g),
        _ => None,
    };
    if c.link != Link::None {
        let nested = c.link != Link::Instead && block.only_if.is_some();
        let put = |g: &mut Group| {
            let last = g.blocks.last_mut()?;
            match c.link {
                Link::Then if g.may => last.what.append(&mut block.what),
                Link::Otherwise if g.may || last.only_if.is_some() => {
                    last.otherwise.append(&mut block.what);
                }
                Link::Instead if last.only_if.is_none() && !g.may => {
                    let before = std::mem::take(&mut last.what);
                    if let [What::Do(d)] = block.what.as_mut_slice() {
                        d.aim_like(&before);
                    }
                    *last = Block {
                        what: std::mem::take(&mut block.what),
                        only_if: block.only_if.take(),
                        about_that: block.about_that,
                        otherwise: before,
                        instead: true,
                        picks: last.picks,
                    };
                }
                _ => return None,
            }
            g.text = format!("{} {text}", g.text);
            g.notes.extend(notes.clone());
            Some(())
        };
        if nested || last.and_then(put).is_none() {
            out.push(Err(turned_down(
                &text,
                "The assistant can't tell what this goes on with.".into(),
            )));
        }
        return;
    }
    let price = c.price.clone();
    let group = |part: Part, block: Block, notes: Vec<String>| Group {
        text: text.clone(),
        part,
        may: may || !price.is_empty(),
        price: price.clone(),
        blocks: vec![block],
        notes,
    };
    let Some(last) = last else {
        let part = if same {
            // The first sentence, or after flavor: when it is played.
            Part {
                when: "this card is played".into(),
                ..part
            }
        } else {
            part
        };
        out.push(Ok(group(part, block, notes)));
        return;
    };
    let goes_on = same
        || (part.when == last.part.when
            && part.of == last.part.of
            && part.pay.is_empty()
            && !part.tap
            && !part.when.starts_with("I use it"));
    // Targets are picked before the first step, whether a condition will be
    // true or not. As an ability of its own nobody has to pick for nothing.
    // Not when it speaks of a card the sentence before picked, or belongs to
    // a cost that is paid once.
    let used = last.part.when.starts_with("I use it");
    let alone = |b: &Block| b.only_if.is_some() && (b.picks || last.part.when == "always");
    let before = last.blocks.last().is_some_and(alone);
    let bound = of_that || block.about_that || used;
    let apart = (before || alone(&block)) && !bound;
    if goes_on && !may && price.is_empty() && !last.may && !apart {
        last.text = format!("{} {text}", last.text);
        last.notes.extend(notes);
        match last.blocks.last_mut() {
            // "If you control a Bird, destroy an enemy Unit. Then tap it."
            Some(b) if block.only_if.is_none() && (of_that || b.only_if.is_none()) => {
                b.picks |= block.picks;
                b.what.append(&mut block.what);
            }
            _ => last.blocks.push(block),
        }
        return;
    }
    if goes_on && bound && last.may {
        out.push(Err(turned_down(
            &text,
            "The assistant can't tell what this goes on with.".into(),
        )));
        return;
    }
    let part = if same {
        Part {
            when: last.part.when.clone(),
            of: last.part.of.clone(),
            ..part
        }
    } else {
        part
    };
    out.push(Ok(group(part, block, notes)));
}

fn outcome(p: Group, g: &Game) -> Outcome {
    let mut notes = p.notes.clone();
    let (ability, problem) = match ability(&p, g, &mut notes) {
        Ok(a) => (Some(a), None),
        Err(e) => (
            None,
            Some(format!("The assistant could not make this: {e}.")),
        ),
    };
    let mut seen = vec![];
    notes.retain(|n| {
        let new = !seen.contains(n);
        seen.push(n.clone());
        new
    });
    Outcome {
        text: p.text,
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
    } else if let Some(c) = g.cards.iter().find(|c| is(&c.name)) {
        f.insert("cardId".into(), json!(c.id));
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

impl Test {
    fn which(&self) -> Which {
        Which {
            kind: self.kind.clone(),
            element: self.element.clone(),
            tribe: self.tribe.clone(),
        }
    }
}

/// The filter for cards that are counted.
fn counted(t: &Test, with: &Map<String, Value>, g: &Game) -> Result<Value, String> {
    let mut f = kind(&t.which(), g)?;
    let play = || need(&g.play, "play zone");
    let discard = || need(&g.discard, "discard pile");
    let (owner, zone) = match t.cards.as_str() {
        "my cards" => ("self", play()?),
        "my other cards" => {
            f.insert("excludeSelf".into(), json!(true));
            ("self", play()?)
        }
        "enemy cards" => ("opponent", play()?),
        "all cards" => ("any", play()?),
        "cards in my hand" => ("self", need(&g.hand, "hand")?),
        "cards in the enemy hand" => ("opponent", need(&g.hand, "hand")?),
        "cards in my discard pile" => ("self", discard()?),
        "cards in the enemy discard pile" => ("opponent", discard()?),
        _ => return Err("it does not say which cards are counted".into()),
    };
    f.insert("owner".into(), json!(owner));
    f.insert("zone".into(), json!(zone));
    f.extend(with.clone());
    Ok(Value::Object(f))
}

/// What has to be true, as a condition. How it compares comes from the text.
fn condition(t: &Test, text: &str, c: &Cond, g: &Game) -> Result<Value, String> {
    let (how, n) = compares(text);
    let low = text.to_lowercase();
    let mut not = c.not;
    let turn_around = |v: Value| json!({"type": "not", "condition": v});
    if t.cards.is_empty() && !c.with.is_empty() {
        return Err("it tests a card it does not count".into());
    }
    let says_not = ["not", "isn't", "doesn't", "don't", "no"]
        .iter()
        .any(|w| says(&low, w));
    let out = if !t.cards.is_empty() {
        // "You control an Imp" and "three Imps" are about at least that many.
        json!({"type": "matching", "filter": counted(t, &c.with, g)?, "comparison": how, "count": n})
    } else if !t.have.is_empty() {
        if ["opponent", "enemy", "their"]
            .iter()
            .any(|w| low.contains(w))
        {
            return Err("Homebrew can only check how much you have yourself".into());
        }
        let least = |n: i64| -> Result<Value, String> {
            Ok(if let Some(r) = find(&g.resources, &t.have) {
                json!({"type": "resourceAtLeast", "resourceId": r.id, "amount": n})
            } else {
                json!({"type": "poolAtLeast", "elementId": id(&g.elements, &t.have, "resource or element")?, "amount": n})
            })
        };
        match how {
            "atLeast" => least(n)?,
            "atMost" => turn_around(least(n + 1)?),
            _ => {
                json!({"type": "all", "conditions": [least(n)?, turn_around(least(n + 1)?)]})
            }
        }
    } else if !t.turn.is_empty() {
        not ^= says_not;
        json!({"type": "turnOf", "owner": if t.turn == "mine" { "self" } else { "opponent" }})
    } else if !t.card.is_empty() {
        let subject = if t.card == "this card" { "this" } else { THAT };
        if !t.stat.is_empty() {
            json!({"type": "valueCompare", "subject": subject, "field": id(&g.stats, &t.stat, "stat")?, "comparison": how, "value": n})
        } else {
            not ^= says_not;
            if !t.keyword.is_empty() {
                json!({"type": "hasKeyword", "subject": subject, "keywordId": id(&g.keywords, &t.keyword, "keyword")?})
            } else if t.tapped {
                json!({"type": "cardState", "subject": subject, "state": "tapped", "value": true})
            } else {
                let f = kind(&t.which(), g)?;
                let mut all = vec![];
                if f.contains_key("cardTypeId") {
                    // No condition asks for the type alone.
                    if f.len() == 1 {
                        return Err("Homebrew can't check a card's type yet".into());
                    }
                }
                if let Some(e) = f.get("elementId") {
                    all.push(json!({"type": "hasElement", "subject": subject, "elementId": e}));
                }
                if let Some(tag) = f.get("tag") {
                    all.push(json!({"type": "hasTag", "subject": subject, "tag": tag}));
                }
                match all.len() {
                    0 => return Err("it does not say what the card has to be".into()),
                    1 => all.remove(0),
                    _ => json!({"type": "all", "conditions": all}),
                }
            }
        }
    } else {
        return Err("it does not say what has to be true".into());
    };
    Ok(if not { turn_around(out) } else { out })
}

/// Stands for the card the text spoke of until it is known which that is.
const THAT: &str = "$that";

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

#[derive(Default)]
struct Targets {
    list: Vec<Value>,
    /// What "that card" means.
    that: Option<String>,
    /// What was taken out of the line that is being built.
    with: Map<String, Value>,
    /// `with` and "up to" have found their cards.
    placed: usize,
    up_to: bool,
    /// Nothing has to be picked: it may never happen.
    optional: bool,
    /// The same cards as before are meant.
    again: bool,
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
        f.extend(self.with.clone());
        let n = s.many.unwrap_or(1);
        let count = if chooser == "all" {
            json!({"min": 0, "max": 20})
        } else if self.up_to || self.optional {
            json!({"min": 0, "max": n})
        } else {
            json!({"min": n, "max": n})
        };
        // "+1 Attack and +1 Health" is about the same cards.
        if let Some(same) = self.list.iter().find(|t| {
            (chooser == "all" || self.again)
                && t["chooser"] == chooser
                && t["filter"] == Value::Object(f.clone())
        }) {
            // Counted once for a line that does two things to them.
            return Ok(same["key"].as_str().unwrap_or_default().into());
        }
        self.placed += 1;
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

pub fn is_player(to: &str) -> bool {
    matches!(to, "me" | "the enemy player" | "each player")
}

fn step(
    s: &Step,
    g: &Game,
    t: &mut Targets,
    always: bool,
    per: Option<&Value>,
    notes: &mut Vec<String>,
) -> Result<Value, String> {
    let n = s.n.unwrap_or(1);
    let mut params = Map::new();
    let mut set = |k: &str, v: Value| {
        params.insert(k.into(), v);
    };
    let positive = || {
        if let Some(v) = per {
            Ok(v.clone())
        } else if n > 0 {
            Ok(json!(n))
        } else {
            Err("it needs a number above 0".to_string())
        }
    };
    let (effect, target) = match s.what.as_str() {
        "damage" | "heal" => {
            set("amount", positive()?);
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
            set("count", positive()?);
            ("draw", t.players(s)?)
        }
        "discard" => {
            set("count", positive()?);
            notes.push(
                "The cards are discarded at random. To let the player pick, change it to a choice."
                    .into(),
            );
            ("discard", t.players(s)?)
        }
        "mill" => {
            set("count", positive()?);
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
            set("count", positive()?);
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
            if n < 0 && per.is_some() {
                return Err("Homebrew can't lower something by a counted number".into());
            }
            set("amount", per.cloned().unwrap_or(json!(n)));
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
                per,
                notes,
            );
        }
        "gain" | "lose" => {
            set("amount", positive()?);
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
            set("amount", positive()?);
            ("counter", t.cards(s, g, always)?)
        }
        "extra turn" => {
            set("count", positive()?);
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

/// Everything one ability is built from while its steps are made.
struct Builder<'a> {
    g: &'a Game,
    t: Targets,
    always: bool,
    /// Targets are picked before a player decides, so what only happens in
    /// one case can't insist on them.
    asked_early: bool,
    choices: usize,
    notes: Vec<String>,
}

impl Builder<'_> {
    fn doing(&mut self, d: &Doing) -> Result<Vec<Value>, String> {
        self.t.with = d.with.clone();
        self.t.up_to = d.up_to;
        self.t.placed = 0;
        let mut out = vec![];
        if d.per.is_some() {
            let first = &d.steps.first().ok_or("it does not say what happens")?.what;
            if d.steps.iter().any(|s| s.what != *first) {
                return Err("it does not say which amount is counted".into());
            }
        }
        for s in &d.steps {
            let listed = self.t.list.len();
            let made = step(
                s,
                self.g,
                &mut self.t,
                self.always,
                d.per.as_ref(),
                &mut self.notes,
            )?;
            if self.t.optional {
                for t in self.t.list[listed..]
                    .iter_mut()
                    .filter(|t| t["chooser"] == "controller")
                {
                    t["prompt"] = json!(d.label);
                    self.asked_early = true;
                }
            }
            // "2 for each" is 1 for each, twice.
            let times = if d.per.is_some() { s.n.unwrap_or(1) } else { 1 };
            if times > 1 {
                if s.what == "damage" || times > 5 {
                    return Err("Homebrew counts 1 for each card, not more".into());
                }
                if self.t.list.len() > listed && !matches!(s.what.as_str(), "change stat" | "heal")
                {
                    return Err("Homebrew counts 1 for each card, not more".into());
                }
            }
            for _ in 0..times {
                out.push(made.clone());
            }
        }
        let counts = matches!(&d.per, Some(v) if v.get("$count").is_some());
        let amounts = |s: &Step| {
            !matches!(
                s.what.as_str(),
                "damage"
                    | "heal"
                    | "draw"
                    | "discard"
                    | "mill"
                    | "create"
                    | "change stat"
                    | "gain"
                    | "lose"
                    | "add counter"
                    | "extra turn"
            )
        };
        if (counts || d.per.is_some()) && d.steps.iter().any(amounts) {
            return Err("it counts something that has no amount".into());
        }
        if (!d.with.is_empty() || d.up_to) && self.t.placed != 1 {
            return Err("it is not clear which cards are meant".into());
        }
        self.t.with.clear();
        self.t.up_to = false;
        Ok(out)
    }

    fn deck(&mut self, d: &Deck, which: &Map<String, Value>) -> Result<Vec<Value>, String> {
        let g = self.g;
        let deck = need(&g.deck, "deck")?;
        let mut all = json!({"zone": deck, "owner": "self"});
        if let Some(n) = d.top {
            all["top"] = json!(n);
        }
        let to = |t: To, target: &str| -> Result<Value, String> {
            let mut p = json!({});
            let zone = match t {
                To::Hand => need(&g.hand, "hand")?,
                To::Discard => need(&g.discard, "discard pile")?,
                To::Play => need(&g.play, "play zone")?,
                To::Top => deck,
                To::Bottom => {
                    p["position"] = json!("bottom");
                    deck
                }
            };
            p["to"] = json!(zone);
            let effect = if t == To::Play { "summon" } else { "move" };
            Ok(
                json!({"do": "effect", "effect": format!("cardforge.{effect}"), "target": target, "params": p}),
            )
        };
        if d.take == 0 {
            // All of them, back in any order.
            let key = self.t.add(
                json!({"kind": "card", "filter": all, "count": {"min": 0, "max": 20}, "chooser": "all"}),
                true,
            );
            let mut back = to(To::Top, &key)?;
            back["params"]["order"] = json!("chooser");
            return Ok(vec![back]);
        }
        let mut f = all.clone();
        for (k, v) in which.iter().chain(&d.with) {
            f[k] = v.clone();
        }
        // A deck may not have it, and nobody has to say so.
        let min = if d.up_to || d.top.is_none() || self.t.optional {
            0
        } else {
            d.take
        };
        let found = self.t.add(
            json!({"kind": "card", "filter": f, "count": {"min": min, "max": d.take}, "chooser": "controller", "see": true}),
            true,
        );
        let shuffle = json!({"do": "effect", "effect": "cardforge.shuffle", "target": "controller", "params": {"zone": deck}});
        let mut out = vec![];
        if d.top.is_none() && d.to == To::Top {
            out.push(shuffle);
            out.push(to(d.to, &found)?);
        } else {
            out.push(to(d.to, &found)?);
            if d.top.is_none() {
                out.push(shuffle);
            }
        }
        if d.top.is_none() && !d.shuffles {
            self.notes
                .push("The deck is shuffled after searching, which the text does not say.".into());
        }
        if let Some(rest) = d.rest {
            all["exclude"] = json!([found]);
            let key = self.t.add(
                json!({"kind": "card", "filter": all, "count": {"min": 0, "max": 20}, "chooser": "all"}),
                false,
            );
            out.push(to(rest, &key)?);
        }
        Ok(out)
    }

    fn what(&mut self, list: &[What]) -> Result<Vec<Value>, String> {
        let mut out = vec![];
        for w in list {
            match w {
                What::Do(d) => out.extend(self.doing(d)?),
                What::Deck(d, which) => {
                    if self.always {
                        return Err("an ability that is always on can't look for cards".into());
                    }
                    out.extend(self.deck(d, which)?);
                }
                What::Choose(options) => {
                    if self.always {
                        return Err("an ability that is always on can't ask".into());
                    }
                    let before = std::mem::replace(&mut self.t.optional, true);
                    let that = self.t.that.clone();
                    let mut list = vec![];
                    for d in options {
                        self.t.that = that.clone();
                        list.push(json!({"label": d.label, "steps": self.doing(d)?}));
                    }
                    self.t.optional = before;
                    // After a choice nobody knows which card "it" is.
                    self.t.that = None;
                    self.choices += 1;
                    let key = if self.choices == 1 {
                        "mode".to_string()
                    } else {
                        format!("mode{}", self.choices)
                    };
                    out.push(json!({"do": "chooseOne", "key": key, "options": list}));
                }
            }
        }
        Ok(out)
    }

    fn block(&mut self, b: &Block) -> Result<Vec<Value>, String> {
        let Some(c) = &b.only_if else {
            return self.what(&b.what);
        };
        if b.instead {
            // What was there first picks the cards; "deal 4 instead" is done
            // to the same ones.
            let otherwise = self.what(&b.otherwise)?;
            let condition = self.about(c)?;
            let known = self.t.list.len();
            self.t.again = true;
            let then = self.what(&b.what)?;
            self.t.again = false;
            if self.t.list.len() > known {
                return Err("\"instead\" is done to other cards".into());
            }
            return Ok(vec![
                json!({"do": "if", "condition": condition, "then": then, "else": otherwise}),
            ]);
        }
        let condition = self.about(c)?;
        let before = std::mem::replace(&mut self.t.optional, true);
        let then = self.what(&b.what)?;
        let otherwise = self.what(&b.otherwise)?;
        self.t.optional = before;
        let mut out = json!({"do": "if", "condition": condition, "then": then});
        if !otherwise.is_empty() {
            out["else"] = json!(otherwise);
        }
        Ok(vec![out])
    }

    /// Fill in which card a condition's "it" is.
    fn about(&self, c: &Value) -> Result<Value, String> {
        let text = c.to_string();
        if !text.contains(THAT) {
            return Ok(c.clone());
        }
        let that = self
            .t
            .that
            .as_ref()
            .ok_or("it does not say which card is meant")?;
        serde_json::from_str(&text.replace(THAT, that)).map_err(|e| e.to_string())
    }
}

/// What is paid, in the form costs have.
fn cost(pay: &[Pay], g: &Game) -> Result<Map<String, Value>, String> {
    let (mut resources, mut elements) = (Map::new(), Map::new());
    for c in pay {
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
    Ok(cost)
}

fn ability(p: &Group, g: &Game, notes: &mut Vec<String>) -> Result<Value, String> {
    let trigger = trigger(&p.part, g)?;
    let always = p.part.when == "always";
    let that = if about_another(&p.part.when) {
        "trigger"
    } else {
        "this"
    };
    let mut b = Builder {
        g,
        t: Targets {
            that: Some(that.into()),
            ..Targets::default()
        },
        always,
        asked_early: false,
        choices: 0,
        notes: vec![],
    };
    let mut a = json!({"abilityVersion": 1, "name": "", "trigger": trigger});
    if p.part.tap || !p.part.pay.is_empty() {
        if !p.part.when.starts_with("I use it") {
            return Err("only an ability the player uses can have a cost".into());
        }
        let mut cost = cost(&p.part.pay, g)?;
        if p.part.tap {
            cost.insert("tap".into(), json!(true));
        }
        a["cost"] = Value::Object(cost);
    }
    let mut steps = vec![];
    let mut otherwise = vec![];
    match p.blocks.as_slice() {
        // The whole ability depends on it.
        [one] if !one.instead && (one.otherwise.is_empty() || p.may) => {
            if let Some(c) = &one.only_if {
                a["condition"] = b.about(c)?;
            }
            steps = b.what(&one.what)?;
            if !one.otherwise.is_empty() {
                b.t.optional = true;
                otherwise = b.what(&one.otherwise)?;
            }
        }
        list => {
            if p.may && list.iter().any(|x| !x.otherwise.is_empty()) {
                return Err("it does not say what \"otherwise\" is about".into());
            }
            for x in list {
                steps.extend(b.block(x)?);
            }
        }
    }
    if p.may && always {
        return Err("an ability that is always on can't ask".into());
    }
    if p.may {
        let mut may = json!({"do": "may", "key": "agree", "steps": steps});
        if !p.price.is_empty() {
            may["cost"] = Value::Object(cost(&p.price, g)?);
        }
        if !otherwise.is_empty() {
            may["else"] = json!(otherwise);
        }
        steps = vec![may];
    }
    if !b.t.list.is_empty() {
        a["targets"] = json!(b.t.list);
    }
    a["steps"] = json!(steps);
    notes.append(&mut b.notes);
    if b.asked_early {
        notes.push("Homebrew asks for the target before it is known whether this part happens, so the player may leave it empty.".into());
    }
    Ok(a)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::reading::Reading;

    pub fn game() -> Game {
        serde_json::from_value(json!({
            "cardTypes": [{"id": "unit", "name": "Unit", "fights": true}, {"id": "spell", "name": "Spell"}],
            "elements": [{"id": "fire", "name": "Fire"}], "resources": [{"id": "hp", "name": "Health"}, {"id": "en", "name": "Energy"}],
            "keywords": [{"id": "swift", "name": "Swift"}], "stats": [{"id": "attack", "name": "Attack"}, {"id": "health", "name": "Health"}],
            "health": "health", "life": "hp", "hand": "hand", "discard": "discard", "play": "field", "deck": "deck", "cards": [{"id": "sk", "name": "Skeleton"}]
        }))
        .unwrap()
    }

    fn read(text: &str, parts: Value) -> Vec<Outcome> {
        let r: Reading = serde_json::from_value(json!({ "parts": parts })).unwrap();
        let sentences = crate::reading::sentences(text);
        let (clauses, lines) = crate::cut::cut(&sentences, &game());
        outcomes(&r.parts, &clauses, &lines, &sentences, &game())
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
            json!([{"when": "I use it", "steps": [{"do": "draw"}]}]),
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
        // Homebrew would do this to every Unit.
        let all = json!({"when": "always", "steps": [{"do": "change stat", "n": 1, "stat": "Attack", "to": "each of my cards", "type": "Unit"}]});
        assert!(
            read("Your brave Knights get +1 Attack.", json!([all]))[0].notes[0].contains("Knights")
        );
        // However sure the model is.
        let draw = json!({"when": "this card is played", "steps": [{"do": "draw", "to": "me"}]});
        for text in [
            "If you played a Unit this turn, draw a card.",
            "Draw cards equal to your Health.",
            "Draw X cards.",
            "Flip a coin.",
        ] {
            assert!(read(text, json!([draw]))[0].ability.is_none(), "{text}");
        }
        let on = json!({"when": SAME, "steps": [{"do": "draw", "to": "me"}]});
        assert!(read("Flip a coin. Then draw a card.", json!([on]))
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

    /// `check/shapes.json` has texts, what the model says about them and the
    /// abilities they become. Homebrew's own tests check that it accepts and
    /// can play every one of those. `SHAPES=write cargo test` writes the
    /// abilities anew.
    #[test]
    fn texts_become_the_abilities_homebrew_tests() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/check/shapes.json");
        let mut file: Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let game: Game = serde_json::from_value(file["game"].clone()).unwrap();
        let write = std::env::var("SHAPES").is_ok();
        for case in file["cases"].as_array_mut().unwrap() {
            let text = case["text"].as_str().unwrap().to_string();
            let sentences = crate::reading::sentences(&text);
            let (clauses, lines) = crate::cut::cut(&sentences, &game);
            let parts: Vec<Part> = serde_json::from_value(case["parts"].clone()).unwrap();
            assert_eq!(parts.len(), lines.len(), "{text}: {lines:?}");
            let made = outcomes(&parts, &clauses, &lines, &sentences, &game);
            let abilities: Vec<Value> = made
                .iter()
                .map(|o| o.ability.clone().unwrap_or_else(|| panic!("{text}: {o:?}")))
                .collect();
            if write {
                case["abilities"] = json!(abilities);
            } else {
                assert_eq!(case["abilities"], json!(abilities), "{text}");
            }
        }
        if write {
            let mut out = String::from("{\n\"game\": ");
            out += &file["game"].to_string();
            out += ",\n\"cases\": [\n";
            let cases = file["cases"].as_array().unwrap();
            out += &cases
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join(",\n");
            out += "\n]\n}\n";
            std::fs::write(path, out).unwrap();
        }
    }
}
