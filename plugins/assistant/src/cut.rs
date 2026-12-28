//! Takes the parts of a sentence that follow fixed patterns out of it before
//! the model reads it: conditions, choices, counting, "up to", which cards
//! are searched for. What is left are short lines that each say one thing,
//! and the model is asked about those.

use crate::build::{beyond, price, NUMBERS};
use crate::game::{find, Game};
use crate::reading::{says, starts_moment, Pay};
use serde_json::{json, Map, Value};

/// What the model is asked about a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// When it happens and what it does.
    Do,
    /// It lasts as long as something is true.
    Lasting,
    /// Only what it does; its moment is in a line of its own.
    What,
    /// Only when it happens.
    When,
    /// What has to be true.
    If,
    /// Which cards are counted.
    Cards,
    /// What kind of card is looked for.
    Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub ask: Ask,
    pub text: String,
    /// Another sentence comes before it.
    pub follows: bool,
}

/// Something that is done, with what was taken out of its line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Act {
    pub line: usize,
    pub per: Option<Per>,
    /// Which cards it is done to, as parts of a card filter.
    pub with: Map<String, Value>,
    pub up_to: bool,
}

/// What an amount is counted by.
#[derive(Debug, Clone, PartialEq)]
pub enum Per {
    /// The cards of a line.
    Cards(usize),
    /// A stat of this card.
    Stat(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cond {
    pub line: usize,
    pub not: bool,
    pub with: Map<String, Value>,
}

/// How a sentence hangs on the one before it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    None,
    /// "Otherwise", "If you don't".
    Otherwise,
    /// "If you do".
    Then,
    /// "…instead": in place of what the sentence before does.
    Instead,
}

/// Cards from the deck.
#[derive(Debug, Clone, PartialEq)]
pub struct Deck {
    /// Only this many from the top; `None` is the whole deck.
    pub top: Option<i64>,
    pub take: i64,
    /// The player may take fewer.
    pub up_to: bool,
    /// The line that says which cards.
    pub which: Option<usize>,
    pub with: Map<String, Value>,
    pub to: To,
    /// Where the others go.
    pub rest: Option<To>,
    pub shuffles: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum To {
    Hand,
    Play,
    Discard,
    Top,
    Bottom,
}

/// One sentence, or a few that only make sense together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clause {
    /// The sentences it was made of.
    pub from: usize,
    pub until: usize,
    pub link: Link,
    /// The line that says when, if it is not in the first act.
    pub when: Option<usize>,
    /// "May pay 2 Fire".
    pub price: Vec<Pay>,
    pub only_if: Vec<Cond>,
    /// More than one is a choice between them.
    pub acts: Vec<Act>,
    pub deck: Option<Deck>,
    /// Why it can't be made.
    pub cannot: Option<String>,
}

/// Words that start something that is done.
const STARTS: &[&str] = &[
    "deal",
    "draw",
    "destroy",
    "gain",
    "give",
    "heal",
    "return",
    "create",
    "discard",
    "tap",
    "untap",
    "sacrifice",
    "restore",
    "lose",
    "this",
    "it",
    "your",
    "you",
    "each",
    "take",
    "kill",
    "summon",
    "put",
    "add",
    "all",
    "enemy",
    "one of your",
];

pub fn lower(text: &str) -> String {
    text.to_ascii_lowercase().replace('\u{2019}', "'")
}

/// Where `word` stands on its own in a lower case text.
fn word_at(low: &str, word: &str) -> Option<usize> {
    low.match_indices(word)
        .find(|(i, _)| {
            let before = low[..*i].chars().next_back();
            let after = low[i + word.len()..].chars().next();
            !before.is_some_and(|c| c.is_alphanumeric() || c == '\'')
                && !after.is_some_and(|c| c.is_alphanumeric() || c == '\'')
        })
        .map(|(i, _)| i)
}

fn starts_doing(low: &str) -> bool {
    let low = low.trim_start();
    STARTS.iter().any(|w| {
        low.strip_prefix(w)
            .is_some_and(|r| r.starts_with(|c: char| !c.is_alphanumeric()))
    })
}

fn number(word: &str) -> Option<i64> {
    word.parse()
        .ok()
        .or_else(|| NUMBERS.iter().position(|n| *n == word).map(|n| n as i64))
}

fn first_number(low: &str) -> Option<i64> {
    low.split(|c: char| !c.is_alphanumeric()).find_map(number)
}

fn trim(text: &str) -> String {
    text.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, ',' | ';' | '.' | ':' | '\u{2014}' | '\u{2013}' | '•')
    })
    .to_string()
}

/// Two pieces of a sentence as one again.
fn join(a: &str, b: &str) -> String {
    let (a, b) = (a.trim_end(), b.trim_start());
    if a.is_empty() || b.is_empty() || b.starts_with(['.', ',', ';', '!']) {
        format!("{a}{b}")
    } else {
        format!("{a} {b}")
    }
}

struct Cutter<'a> {
    g: &'a Game,
    lines: Vec<Line>,
    follows: bool,
}

type Cut<T> = Result<T, String>;

impl Cutter<'_> {
    fn line(&mut self, ask: Ask, text: &str) -> usize {
        self.lines.push(Line {
            ask,
            text: text.trim().to_string(),
            follows: self.follows,
        });
        self.lines.len() - 1
    }

    /// "with 2 or less Attack", "with Flying": taken out of the text.
    fn with(&self, text: &mut String) -> Cut<Map<String, Value>> {
        let mut out = Map::new();
        for _ in 0..3 {
            let low = lower(text);
            let found = ["with", "that has", "that have"]
                .iter()
                .find_map(|w| word_at(&low, w).map(|i| (i, i + w.len())));
            let Some((from, after)) = found else { break };
            let rest = &low[after..];
            let (used, key, value) = self
                .stat_test(rest)
                .or_else(|| {
                    let r = rest.trim_start();
                    let k = self.g.keywords.iter().find(|k| {
                        r.strip_prefix(&k.name.to_lowercase())
                            .is_some_and(|r| !r.starts_with(char::is_alphanumeric))
                    })?;
                    let used = rest.len() - r.len() + k.name.len();
                    Some((used, "keywordId", json!(k.id)))
                })
                .ok_or("\"with\" something about a card")?;
            if low.starts_with("create") || low.contains(", create") {
                return Err("creating a card that is different from the original".into());
            }
            if out.insert(key.into(), value).is_some() {
                return Err("two tests on the same card".into());
            }
            *text = join(&text[..from], &text[after + used..]);
        }
        for (word, tapped) in [("untapped", false), ("tapped", true)] {
            let low = lower(text);
            // Not "if this is tapped", which says it about a card.
            let of_a_card = |i: &usize| low[i + word.len()..].contains(char::is_alphanumeric);
            if let Some(i) = word_at(&low, word).filter(of_a_card) {
                out.insert("tapped".into(), json!(tapped));
                *text = join(&text[..i], &text[i + word.len()..]);
                break;
            }
        }
        Ok(out)
    }

    /// "2 or less Attack", "Attack 2 or less", "at most 2 Attack": how much of
    /// the text it takes, and the test.
    fn stat_test(&self, low: &str) -> Option<(usize, &'static str, Value)> {
        let words: Vec<(usize, &str)> = low
            .split_whitespace()
            .map(|w| (w.as_ptr() as usize - low.as_ptr() as usize, w))
            .collect();
        let stat = |i: usize| {
            let from = words.get(i)?.0;
            let s = self.g.stats.iter().find(|s| {
                low[from..]
                    .strip_prefix(&s.name.to_lowercase())
                    .is_some_and(|r| !r.starts_with(char::is_alphanumeric))
            })?;
            Some((from + s.name.len(), s.id.clone()))
        };
        let word = |i: usize| {
            words
                .get(i)
                .map_or("", |w| w.1.trim_end_matches([',', '.', ';']))
        };
        let test = |end: usize, field: String, (c, n): (&str, i64)| {
            Some((
                end,
                "field",
                json!({"field": field, "comparison": c, "value": n}),
            ))
        };
        // The stat first: "Attack 2 or less".
        if let Some((end, field)) = stat(0) {
            let i = 1 + low[..end].split_whitespace().count() - 1;
            let n = number(word(i))?;
            let how = if word(i + 1) == "or" {
                or_word(word(i + 2))?
            } else {
                "exactly"
            };
            let last = words[if how == "exactly" { i } else { i + 2 }];
            let end = last.0 + last.1.trim_end_matches([',', '.', ';']).len();
            return test(end, field, (how, n));
        }
        if let Some(n) = number(word(0)) {
            if word(1) == "or" {
                let (end, field) = stat(3)?;
                return test(end, field, (or_word(word(2))?, n));
            }
            let (end, field) = stat(1)?;
            return test(end, field, ("exactly", n));
        }
        let n = number(word(2))?;
        let (end, field) = stat(3)?;
        let how = match (word(0), word(1)) {
            ("at", "least") => ("atLeast", n),
            ("at", "most") => ("atMost", n),
            ("more" | "greater", "than") => ("atLeast", n + 1),
            ("less" | "fewer", "than") => ("atMost", n - 1),
            _ => return None,
        };
        test(end, field, how)
    }

    /// "for each Bird you control", "equal to its Attack": taken out.
    fn per(&mut self, text: &mut String) -> Cut<Option<Per>> {
        let low = lower(text);
        if let Some(i) = word_at(&low, "for each") {
            let from = i + "for each".len();
            let end = low[from..].find(',').map_or(low.len(), |c| from + c);
            let what = trim(&text[from..end]);
            // Its own condition ("for each other Bird") stays with the cards.
            let line = self.line(Ask::Cards, &what);
            let after = text[end..].trim_start_matches(',').to_string();
            *text = join(&text[..i], &after);
            return Ok(Some(Per::Cards(line)));
        }
        let Some(i) = word_at(&low, "equal to") else {
            return Ok(None);
        };
        let from = i + "equal to".len();
        let rest = low[from..].trim_start();
        let start = low.len() - rest.len();
        let end = [" to ", ",", "."]
            .iter()
            .filter_map(|w| rest.find(w))
            .min()
            .map_or(low.len(), |c| start + c);
        let what = &low[start..end];
        let per = if let Some(w) = what.strip_prefix("the number of ") {
            let at = end - w.len();
            let words = text[at..end].to_string();
            Per::Cards(self.line(Ask::Cards, &words))
        } else {
            let of = ["this card's ", "this unit's ", "its ", "this "]
                .iter()
                .find_map(|p| what.strip_prefix(p))
                .or_else(|| {
                    // "this Creature's Attack", with the game's own word.
                    self.g.card_types.iter().find_map(|t| {
                        what.strip_prefix(&format!("this {}'s ", t.name.to_lowercase()))
                    })
                });
            let stat = of
                .and_then(|n| find(&self.g.stats, n.trim()))
                .ok_or("an amount equal to something else")?;
            Per::Stat(stat.id.clone())
        };
        *text = join(&text[..i], &text[end..]);
        Ok(Some(per))
    }

    /// A line for something that is done.
    fn act(&mut self, ask: Ask, text: &str) -> Cut<Act> {
        let mut text = text.to_string();
        let per = self.per(&mut text)?;
        // The moment keeps its own words: "When a Unit with Flying attacks".
        let split = if starts_moment(&lower(&text)) {
            text.find([',', ':']).map_or(0, |i| i + 1)
        } else {
            0
        };
        let (moment, mut does) = (text[..split].to_string(), text[split..].to_string());
        if word_at(&lower(&moment), "with").is_some() {
            return Err("\"with\" something about the card it happens to".into());
        }
        let with = self.with(&mut does)?;
        let mut up_to = false;
        if let Some(i) = word_at(&lower(&does), "up to") {
            up_to = true;
            does = join(&does[..i], &does[i + "up to".len()..]);
        }
        let text = join(&moment, &does);
        if let Some(why) = beyond(&text) {
            return Err(why.into());
        }
        let text = if text.ends_with(|c: char| c.is_alphanumeric()) {
            format!("{text}.")
        } else {
            text
        };
        Ok(Act {
            line: self.line(ask, &text),
            per,
            with,
            up_to,
        })
    }

    /// The words of a condition, without "if".
    fn conditions(&mut self, text: &str, not: bool) -> Cut<Vec<Cond>> {
        let low = lower(text);
        let mut cuts = vec![0];
        for (i, _) in low.match_indices(" and ") {
            let next = low[i + 5..].trim_start();
            if ["you ", "it ", "this ", "it's ", "your "]
                .iter()
                .any(|w| next.starts_with(w))
            {
                cuts.push(i);
            }
        }
        if not && cuts.len() > 1 {
            return Err("\"unless\" with two conditions".into());
        }
        cuts.push(text.len());
        let mut out = vec![];
        for w in cuts.windows(2) {
            let mut part = text[w[0]..w[1]].to_string();
            if w[0] > 0 {
                part = part[" and ".len()..].to_string();
            }
            let low = lower(&part);
            if let Some(why) = beyond_condition(&low) {
                return Err(format!("the condition \"{}\" ({why})", trim(&part)));
            }
            let with = self.with(&mut part)?;
            let line = self.line(Ask::If, &trim(&part));
            out.push(Cond { line, not, with });
        }
        Ok(out)
    }

    /// Take "if …" out of a sentence.
    fn only_if(&mut self, text: &mut String, lasting: &mut bool) -> Cut<Vec<Cond>> {
        let low = lower(text);
        let found = [
            ("only if", false, false),
            ("if", false, false),
            ("unless", true, false),
            ("as long as", false, true),
            ("while", false, true),
        ]
        .into_iter()
        .filter_map(|(w, not, lasts)| word_at(&low, w).map(|i| (i, w, not, lasts)))
        .min_by_key(|f| f.0);
        let Some((at, word, not, lasts)) = found else {
            return Ok(vec![]);
        };
        let before = low[..at].trim_end();
        let from = at + word.len();
        let (cond, rest) = if before.is_empty() || before.ends_with([',', ':']) {
            let end = low[from..]
                .find(',')
                .or_else(|| low[from..].find(" then "))
                .map(|c| from + c)
                .ok_or("a condition that does not end with a comma")?;
            let cond = text[from..end].to_string();
            let after = text[end..].trim_start_matches([',', ' ']);
            let after = after.strip_prefix("then ").unwrap_or(after);
            (cond, join(&text[..at], after))
        } else {
            if low[from..].contains(',') || low[from..].contains(':') {
                return Err("a condition in the middle of a sentence".into());
            }
            let rest = format!("{}.", trim(&text[..at]));
            (text[from..].to_string(), rest)
        };
        *lasting = lasts;
        *text = rest;
        if ["if", "unless", "while", "as long as"]
            .iter()
            .any(|w| word_at(&lower(text), w).is_some())
        {
            return Err("two conditions in one sentence".into());
        }
        self.conditions(&cond, not)
    }

    /// Searching, or looking at the top cards.
    fn deck(&mut self, text: &str) -> Cut<Deck> {
        let low = lower(text);
        let place = |low: &str| {
            let play = self.g.play_name.as_ref().is_some_and(|n| says(low, n));
            let discard = says(low, "discard")
                || says(low, "graveyard")
                || self.g.discard_name.as_ref().is_some_and(|n| says(low, n));
            [
                (says(low, "hand"), To::Hand),
                (discard, To::Discard),
                (says(low, "bottom"), To::Bottom),
                (low.contains("on top") || low.contains("the top"), To::Top),
                (
                    play || says(low, "play") || says(low, "field") || says(low, "battlefield"),
                    To::Play,
                ),
            ]
            .into_iter()
            .find(|p| p.0)
            .map(|p| p.1)
        };
        let extra = |low: &str| {
            let more = [
                "draw",
                "deal",
                "gain",
                "gains",
                "destroy",
                "heal",
                "discard a",
                "lose",
                "gets",
            ];
            more.iter().any(|w| word_at(low, w).is_some())
        };
        let shuffles = says(&low, "shuffle");
        if let Some(i) = low.find("your deck for ") {
            let from = i + "your deck for ".len();
            let end = [
                ",",
                ".",
                " and put",
                " and add",
                " and reveal",
                " and play",
                " and shuffle",
                " then",
            ]
            .iter()
            .filter_map(|w| low[from..].find(w))
            .min()
            .map_or(low.len(), |c| from + c);
            let mut what = text[from..end].to_string();
            let tail = &low[end..];
            if extra(tail) || word_at(tail, "if").is_some() || word_at(tail, "or").is_some() {
                return Err("searching with something more".into());
            }
            let mut up_to = false;
            if let Some(r) = lower(&what).strip_prefix("up to ") {
                up_to = true;
                what = what[what.len() - r.len()..].to_string();
            }
            let with = self.with(&mut what)?;
            let take = lower(&what)
                .split_whitespace()
                .next()
                .and_then(number)
                .unwrap_or(1);
            if let Some(why) = beyond(&what) {
                return Err(format!("searching for \"{what}\" ({why})"));
            }
            let to = place(&tail.replace("shuffle your deck", ""))
                .ok_or("searching without saying where the card goes")?;
            let which = Some(self.line(Ask::Kind, &what));
            return Ok(Deck {
                top: None,
                take,
                up_to,
                which,
                with,
                to,
                rest: None,
                shuffles,
            });
        }
        // "Look at the top 3 cards of your deck. Put one into your hand and
        // the rest on the bottom."
        let (looks, rest) = low
            .split_once("of your deck")
            .ok_or("looking at someone else's cards")?;
        let top = first_number(looks.rsplit("top").next().unwrap_or_default()).unwrap_or(1);
        if extra(rest) || word_at(rest, "if").is_some() || shuffles {
            return Err("looking at cards with something more".into());
        }
        let puts = rest
            .find("put ")
            .or_else(|| rest.find("add "))
            .or_else(|| rest.find("return "))
            .ok_or("looking at cards and leaving them there")?;
        let may = says(&rest[..puts], "may");
        let puts = &rest[puts + 4..];
        if ["them", "those cards", "it "]
            .iter()
            .any(|w| puts.trim_start().starts_with(w))
        {
            let back = says(puts, "back") && !says(puts, "bottom");
            if !back && place(puts) != Some(To::Top) {
                return Err("looking at cards and putting all of them somewhere".into());
            }
            return Ok(Deck {
                top: Some(top),
                take: 0,
                up_to: false,
                which: None,
                with: Map::new(),
                to: To::Top,
                rest: Some(To::Top),
                shuffles: false,
            });
        }
        let others = ["the rest", "the other", "the remaining"]
            .iter()
            .filter_map(|w| puts.find(w))
            .min()
            .ok_or("looking at cards without saying where the rest goes")?;
        let (one, others) = puts.split_at(others);
        let one = one.trim();
        let up_to = may || one.contains("up to ");
        let one = one.trim_start_matches("up to ");
        let what = one
            .split(" into ")
            .next()
            .unwrap_or_default()
            .split(" on ")
            .next()
            .unwrap_or_default();
        let to =
            place(&one[what.len()..]).ok_or("looking at cards without saying where one goes")?;
        let others = place(others).ok_or("looking at cards without saying where the rest goes")?;
        let mut what = what.to_string();
        let take = what.split_whitespace().next().and_then(number).unwrap_or(1);
        for w in [
            "from among them",
            "from among those cards",
            "among them",
            "of them",
            "of those cards",
            "of those",
        ] {
            what = what.replace(w, "");
        }
        let with = self.with(&mut what)?;
        if let Some(why) = beyond(&what) {
            return Err(format!("taking \"{}\" ({why})", what.trim()));
        }
        let any = matches!(
            what.split_whitespace()
                .filter(|w| number(w).is_none() && !matches!(*w, "a" | "an" | "any"))
                .collect::<Vec<_>>()
                .as_slice(),
            [] | ["card" | "cards"]
        );
        let which = (!any).then(|| self.line(Ask::Kind, &what));
        Ok(Deck {
            top: Some(top),
            take,
            up_to: up_to || which.is_some(),
            which,
            with,
            to,
            rest: Some(others),
            shuffles: false,
        })
    }

    fn clause(&mut self, asked: &[String], from: usize, c: &mut Clause) -> Cut<()> {
        let mut s = asked[from].trim_start_matches('•').trim().to_string();
        let next = |i: usize| asked.get(i).map(|t| lower(t));

        for (words, link) in [
            ("if you do,", Link::Then),
            ("if you don't,", Link::Otherwise),
            ("if you do not,", Link::Otherwise),
            ("if not,", Link::Otherwise),
            ("otherwise,", Link::Otherwise),
            ("otherwise", Link::Otherwise),
        ] {
            if lower(&s).starts_with(words) {
                c.link = link;
                s = s[words.len()..].trim().to_string();
                break;
            }
        }
        s = s.replace(" if able", "").replace(" if possible", "");

        // "You may pay 2 Fire. If you do, …", "you may pay 2 Fire to …".
        let low = lower(&s);
        if let Some(i) = low.find("you may pay ") {
            let after = i + "you may pay ".len();
            let to = low[after..].find(" to ").map(|t| after + t);
            let end = to.unwrap_or(low.len());
            c.price = price(&format!("{}:", &s[after..end]), self.g);
            if c.price.is_empty() {
                return Err("an optional cost it can't read".into());
            }
            let does = if let Some(to) = to {
                s[to + 4..].to_string()
            } else {
                let does = next(c.until)
                    .filter(|n| n.starts_with("if you do,"))
                    .map(|_| asked[c.until]["if you do,".len()..].to_string())
                    .ok_or("an optional cost without \"If you do\"")?;
                c.until += 1;
                does
            };
            s = join(&s[..i], &does);
        }

        let low = lower(&s);
        let searches = low.contains("search your deck") || low.contains("search through your deck");
        if searches || low.contains("look at the top") {
            // The next sentences say what happens with the cards.
            while let Some(n) = next(c.until) {
                let more = ["put ", "then", "shuffle", "reveal", "you may put ", "add "];
                if !more.iter().any(|w| n.starts_with(w)) {
                    break;
                }
                s = join(&s, &asked[c.until]);
                c.until += 1;
            }
            let low = lower(&s);
            let at = ["you may search", "search ", "you may look", "look at"]
                .iter()
                .filter_map(|w| low.find(w))
                .min()
                .unwrap_or(0);
            let mut head = s[..at].to_string();
            c.only_if = self.only_if_head(&mut head)?;
            if !trim(&head).is_empty() {
                c.when = Some(self.head(&head)?);
            }
            c.deck = Some(self.deck(&s[at..])?);
            return Ok(());
        }

        let mut lasting = false;
        c.only_if = self.only_if(&mut s, &mut lasting)?;
        if let [one] = c.only_if.as_slice() {
            let text = self.lines[one.line].text.clone();
            s = of_them(&s, &text)?;
        }
        if let Some(i) = word_at(&lower(&s), "instead") {
            if c.only_if.is_empty() || from == 0 {
                return Err("replacing what would happen".into());
            }
            c.link = Link::Instead;
            s = join(&s[..i], &s[i + "instead".len()..]);
        }

        if let Some((head, options)) = self.options(asked, &s, c)? {
            if !trim(&head).is_empty() {
                c.when = Some(self.head(&head)?);
            }
            for o in options {
                let a = self.act(Ask::What, &o)?;
                c.acts.push(a);
            }
            return Ok(());
        }
        let ask = if lasting { Ask::Lasting } else { Ask::Do };
        c.acts = vec![self.act(ask, &s)?];
        Ok(())
    }

    /// A moment in a line of its own.
    fn head(&mut self, head: &str) -> Cut<usize> {
        let head = head.trim().trim_end_matches([',', ' ']);
        if let Some(why) = beyond(head) {
            return Err(why.into());
        }
        Ok(self.line(Ask::When, head))
    }

    fn only_if_head(&mut self, head: &mut String) -> Cut<Vec<Cond>> {
        if lower(head).split_whitespace().next().is_none() {
            return Ok(vec![]);
        }
        let mut lasting = false;
        let conds = self.only_if(head, &mut lasting)?;
        if lasting {
            return Err("searching for as long as something is true".into());
        }
        Ok(conds)
    }

    /// What comes before a choice, and what can be chosen.
    fn options(
        &mut self,
        asked: &[String],
        s: &str,
        c: &mut Clause,
    ) -> Cut<Option<(String, Vec<String>)>> {
        let low = lower(s);
        // The rest of a list may be in sentences of its own.
        let mut more = vec![];
        if ["choose one", "choose two", "choose three", "choose any"]
            .iter()
            .any(|w| low.contains(w))
        {
            while let Some(t) = asked.get(c.until) {
                let goes_on = t.starts_with('•')
                    || lower(t).starts_with("or ")
                    || asked[c.until - 1].ends_with(';');
                if !goes_on {
                    break;
                }
                more.push(t);
                c.until += 1;
            }
        }
        for w in [
            "choose two",
            "choose three",
            "choose any",
            "one or both",
            "one or more",
        ] {
            if low.contains("choose") && low.contains(w) {
                return Err("choosing more than one of several effects".into());
            }
        }
        let after = |i: usize, w: &str| {
            let rest = s[i + w.len()..].trim_start();
            (rest.is_empty() || rest.starts_with([':', '\u{2014}', '\u{2013}', '-', '•', '.']))
                .then(|| rest.trim_start_matches([':', '\u{2014}', '\u{2013}', '-', '.', ' ']))
        };
        let start = ["you may choose one", "choose one"]
            .iter()
            .find_map(|w| low.find(w).and_then(|i| after(i, w).map(|r| (i, r))));
        let mut list: Vec<String> = vec![];
        let head;
        if let Some((i, rest)) = start {
            head = s[..i].to_string();
            list.extend(alternatives(rest, true));
            for t in more {
                list.extend(alternatives(t, false));
            }
            if list.len() < 2 {
                return Err("a choice it can't take apart".into());
            }
        } else {
            // "Draw a card or gain 2 Health."
            let split = if starts_moment(&low) {
                s.find([',', ':']).map_or(0, |i| i + 1)
            } else {
                0
            };
            if low[..split].contains("you may") || low[split..].trim_start().starts_with("you may")
            {
                return Ok(None);
            }
            head = s[..split].to_string();
            list.extend(alternatives(&s[split..], false));
            if list.len() < 2 {
                return Ok(None);
            }
        }
        if list.len() > 6 {
            return Err("a choice between more than six effects".into());
        }
        Ok(Some((head, list)))
    }
}

/// "If your opponent controls two Units, damage each of them": says which
/// cards "them" is, because the model reads that line on its own.
fn of_them(does: &str, cond: &str) -> Cut<String> {
    let low = lower(cond);
    let Some(i) = word_at(&lower(does), "of them") else {
        return Ok(does.into());
    };
    let whose = [
        ("you control ", "of your "),
        ("your opponent controls ", "of your opponent's "),
        ("the enemy controls ", "of your opponent's "),
        ("an opponent controls ", "of your opponent's "),
    ]
    .iter()
    .find_map(|(w, of)| low.strip_prefix(w).map(|r| (cond.len() - r.len(), of)));
    let (at, of) = whose.ok_or("which cards \"them\" are")?;
    let counts = [
        "at", "least", "most", "exactly", "or", "more", "less", "fewer", "than", "a", "an",
    ];
    let which: Vec<&str> = cond[at..]
        .split_whitespace()
        .skip_while(|w| number(&lower(w)).is_some() || counts.contains(&lower(w).as_str()))
        .collect();
    let named = format!("{of}{}", which.join(" "));
    Ok(format!(
        "{}{named}{}",
        &does[..i],
        &does[i + "of them".len()..]
    ))
}

/// "draw two cards, deal 2 damage or gain 3 Health". Commas only count in a
/// list that follows "choose one".
fn alternatives(text: &str, commas: bool) -> Vec<String> {
    let low = lower(text);
    let mut cuts = vec![(0, 0)];
    for w in ["•", "; or ", ";", ", or ", " or "] {
        for (i, _) in low.match_indices(w) {
            let to = i + w.len();
            let marked = w != " or " && w != ", or ";
            if (marked || starts_doing(&low[to..])) && !cuts.iter().any(|c| i < c.1 && to > c.0) {
                cuts.push((i, to));
            }
        }
    }
    if commas && cuts.len() > 1 {
        for (i, _) in low.match_indices(", ") {
            if starts_doing(&low[i + 2..]) && !cuts.iter().any(|c| i < c.1 && i + 2 > c.0) {
                cuts.push((i, i + 2));
            }
        }
    }
    cuts.sort_unstable();
    let ends = cuts.iter().skip(1).map(|c| c.0).chain([text.len()]);
    cuts.iter()
        .zip(ends)
        .map(|(c, end)| trim(&text[c.1..end]))
        .map(|t| {
            let or = lower(&t).starts_with("or ");
            trim(if or { &t[3..] } else { &t })
        })
        .filter(|t| !t.is_empty())
        .map(|t| format!("{t}."))
        .collect()
}

fn or_word(word: &str) -> Option<&'static str> {
    match word {
        "more" | "greater" | "higher" => Some("atLeast"),
        "less" | "fewer" | "lower" => Some("atMost"),
        _ => None,
    }
}

/// How a text compares: "three or more", "no", "more than 2", "a".
pub fn compares(text: &str) -> (&'static str, i64) {
    let low = lower(text);
    let words: Vec<&str> = low
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty())
        .collect();
    let at = words.iter().position(|w| number(w).is_some());
    let Some(i) = at else {
        let none = ["no", "don't", "doesn't", "empty", "without", "not"];
        return if words.iter().any(|w| none.contains(w)) {
            ("atMost", 0)
        } else {
            ("atLeast", 1)
        };
    };
    let n = number(words[i]).unwrap_or(1);
    let get = |i: usize| words.get(i).copied().unwrap_or("");
    if get(i + 1) == "or" {
        if let Some(how) = or_word(get(i + 2)) {
            return (how, n);
        }
    }
    let before = |k: usize| i.checked_sub(k).map_or("", |i| words[i]);
    match (before(2), before(1)) {
        ("at", "most") => ("atMost", n),
        ("more" | "greater", "than") => ("atLeast", n + 1),
        ("less" | "fewer", "than") => ("atMost", n - 1),
        (_, "exactly") => ("exactly", n),
        _ if n == 0 => ("atMost", 0),
        _ => ("atLeast", n),
    }
}

/// Conditions the engine or the vocabulary has no words for.
fn beyond_condition(low: &str) -> Option<&'static str> {
    let has = |w: &str| word_at(low, w).is_some();
    if ["this turn", "last turn", "since", "already", "first time"]
        .iter()
        .any(|w| has(w))
    {
        return Some("what happened earlier");
    }
    if ["heads", "tails", "coin"].iter().any(|w| has(w)) {
        return Some("a coin flip");
    }
    let mut plain = low.to_string();
    for w in ["more", "less", "fewer", "greater", "higher", "lower"] {
        plain = plain.replace(&format!(" or {w}"), "");
    }
    if word_at(&plain, "or").is_some() || has("both") || has("either") {
        return Some("one of two things");
    }
    if let Some(i) = word_at(low, "than") {
        let next = low[i + 4..].split_whitespace().next().unwrap_or_default();
        if number(next.trim_end_matches([',', '.'])).is_none() {
            return Some("comparing two amounts");
        }
    }
    if has("same") || has("different") || has("total") {
        return Some("comparing cards");
    }
    None
}

/// Take sentences apart into clauses and the lines the model reads.
pub fn cut(asked: &[String], g: &Game) -> (Vec<Clause>, Vec<Line>) {
    let mut cutter = Cutter {
        g,
        lines: vec![],
        follows: false,
    };
    let mut out = vec![];
    let mut at = 0;
    while at < asked.len() {
        let mut c = Clause {
            from: at,
            until: at + 1,
            ..Clause::default()
        };
        let lines = cutter.lines.len();
        cutter.follows = at > 0;
        if let Err(why) = cutter.clause(asked, at, &mut c) {
            // Nothing to ask about it, but the next sentence may say "it".
            cutter.lines.truncate(lines);
            c = Clause {
                from: at,
                until: c.until,
                cannot: Some(why),
                ..Clause::default()
            };
        }
        at = c.until;
        out.push(c);
    }
    (out, cutter.lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::tests::game;
    use crate::reading::sentences;

    fn lines(text: &str) -> (Vec<Clause>, Vec<(Ask, String)>) {
        let (c, l) = cut(&sentences(text), &game());
        (c, l.into_iter().map(|l| (l.ask, l.text)).collect())
    }

    fn says_lines(text: &str, want: &[(Ask, &str)]) -> Vec<Clause> {
        let (c, l) = lines(text);
        let l: Vec<(Ask, &str)> = l.iter().map(|(a, t)| (*a, t.as_str())).collect();
        assert_eq!(l, want, "{text}\n{c:?}");
        c
    }

    #[test]
    fn conditions_are_taken_out() {
        let you = (Ask::If, "you control a Unit");
        for (text, want) in [
            (
                "If you control a Unit, draw a card.",
                (Ask::Do, "draw a card."),
            ),
            (
                "Draw a card if you control a Unit.",
                (Ask::Do, "Draw a card."),
            ),
            (
                "When this is played, if you control a Unit, draw a card.",
                (Ask::Do, "When this is played, draw a card."),
            ),
            (
                "As long as you control a Unit, this gets +1 Attack.",
                (Ask::Lasting, "this gets +1 Attack."),
            ),
        ] {
            says_lines(text, &[you, want]);
        }
        let c = says_lines(
            "Draw a card unless you control a Unit. Otherwise, gain 1 Health.",
            &[you, (Ask::Do, "Draw a card."), (Ask::Do, "gain 1 Health.")],
        );
        assert!(c[0].only_if[0].not && c[1].link == Link::Otherwise);
        let c = says_lines(
            "Deal 2 damage to an enemy Unit. If you control a Unit, deal 4 damage instead.",
            &[
                (Ask::Do, "Deal 2 damage to an enemy Unit."),
                you,
                (Ask::Do, "deal 4 damage."),
            ],
        );
        assert_eq!(c[1].link, Link::Instead);
        let c = says_lines(
            "If you control a Unit and it's your turn, draw a card.",
            &[you, (Ask::If, "it's your turn"), (Ask::Do, "draw a card.")],
        );
        assert_eq!(c[0].only_if.len(), 2);
        says_lines(
            "If your opponent controls at least two Units, deal 1 damage to each of them.",
            &[
                (Ask::If, "your opponent controls at least two Units"),
                (Ask::Do, "deal 1 damage to each of your opponent's Units."),
            ],
        );
    }

    #[test]
    fn choices_become_lines() {
        let two = [
            (Ask::What, "Draw a card."),
            (Ask::What, "Deal 2 damage to an enemy Unit."),
        ];
        for text in [
            "Choose one: Draw a card, or Deal 2 damage to an enemy Unit.",
            "Choose one \u{2014} Draw a card; or Deal 2 damage to an enemy Unit.",
            "Choose one: \u{2022} Draw a card. \u{2022} Deal 2 damage to an enemy Unit.",
            "Draw a card or Deal 2 damage to an enemy Unit.",
        ] {
            let c = says_lines(text, &two);
            assert_eq!((c.len(), c[0].acts.len()), (1, 2), "{text}");
        }
        says_lines(
            "When this is played, choose one: draw a card, gain 1 Health, or tap a Unit.",
            &[
                (Ask::When, "When this is played"),
                (Ask::What, "draw a card."),
                (Ask::What, "gain 1 Health."),
                (Ask::What, "tap a Unit."),
            ],
        );
    }

    #[test]
    fn searching_is_read_whole() {
        let c = says_lines(
            "Search your deck for a Fire Unit with 2 or less Attack, put it into your hand, then shuffle your deck.",
            &[(Ask::Kind, "a Fire Unit")],
        );
        let d = c[0].deck.as_ref().unwrap();
        assert_eq!((d.to, d.take, d.shuffles, d.top), (To::Hand, 1, true, None));
        assert_eq!(
            d.with["field"],
            json!({"field": "attack", "comparison": "atMost", "value": 2})
        );
        let c = says_lines(
            "When this is played, look at the top three cards of your deck. Put one into your hand and the rest on the bottom of your deck. Draw a card.",
            &[(Ask::When, "When this is played"), (Ask::Do, "Draw a card.")],
        );
        let d = c[0].deck.as_ref().unwrap();
        assert_eq!(
            (d.top, d.take, d.to, d.rest),
            (Some(3), 1, To::Hand, Some(To::Bottom))
        );
        let c = says_lines(
            "Look at the top 3 cards of your deck, then put them back in any order.",
            &[],
        );
        assert_eq!(c[0].deck.as_ref().unwrap().take, 0);
    }

    #[test]
    fn amounts_and_which_cards_are_taken_out() {
        let c = says_lines(
            "This gets +1 Attack for each other Unit you control.",
            &[
                (Ask::Cards, "other Unit you control"),
                (Ask::Do, "This gets +1 Attack."),
            ],
        );
        assert_eq!(c[0].acts[0].per, Some(Per::Cards(0)));
        says_lines(
            "Deal damage equal to the number of Units you control to an enemy Unit.",
            &[
                (Ask::Cards, "Units you control"),
                (Ask::Do, "Deal damage to an enemy Unit."),
            ],
        );
        let c = says_lines(
            "Deal damage equal to this Unit's Attack to an enemy Unit.",
            &[(Ask::Do, "Deal damage to an enemy Unit.")],
        );
        assert_eq!(c[0].acts[0].per, Some(Per::Stat("attack".into())));
        let c = says_lines(
            "Destroy up to two tapped enemy Units with Swift.",
            &[(Ask::Do, "Destroy two enemy Units.")],
        );
        assert!(c[0].acts[0].up_to);
        assert_eq!(
            json!(c[0].acts[0].with),
            json!({"keywordId": "swift", "tapped": true})
        );
    }

    #[test]
    fn an_optional_cost_belongs_to_what_it_pays_for() {
        for text in [
            "When this attacks, you may pay 2 Energy. If you do, draw a card.",
            "When this attacks, you may pay 2 Energy to draw a card.",
        ] {
            let c = says_lines(text, &[(Ask::Do, "When this attacks, draw a card.")]);
            assert_eq!(
                c[0].price,
                [Pay {
                    n: 2,
                    name: "Energy".into()
                }]
            );
        }
    }

    #[test]
    fn it_compares() {
        for (text, want) in [
            ("you control three or more Units", ("atLeast", 3)),
            ("you control no Units", ("atMost", 0)),
            ("you control another Unit", ("atLeast", 1)),
            ("you have more than 4 cards in hand", ("atLeast", 5)),
            ("you have fewer than 3 cards in hand", ("atMost", 2)),
            ("you have exactly 2 Energy", ("exactly", 2)),
            ("this has at most 2 Attack", ("atMost", 2)),
        ] {
            assert_eq!(compares(text), want, "{text}");
        }
    }

    #[test]
    fn it_knows_what_it_can_not_take_apart() {
        for text in [
            "If you control more Units than your opponent, draw a card.",
            "If you played a Spell this turn, draw a card.",
            "Choose two: draw a card; gain 1 Health; or tap a Unit.",
            "Search your deck for a Unit.",
            "Destroy a Unit with a funny name.",
            "If a Unit would be destroyed, draw a card instead.",
            "Look at your opponent's hand.",
            "Deal damage equal to the enemy's Health.",
        ] {
            let (c, l) = lines(text);
            assert!(
                c.len() == 1 && c[0].cannot.is_some() && l.is_empty(),
                "{text}: {c:?}"
            );
        }
    }
}
