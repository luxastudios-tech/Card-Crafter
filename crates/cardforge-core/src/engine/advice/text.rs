//! Whether a card's words say what its abilities do. Words are free, so
//! only numbers are compared: when a card says 4 and does 3, one of the two
//! was changed and the other forgotten.

use super::*;
use crate::setup::auto_text::CARD_AUTO_TEXT_KEY;
use std::collections::BTreeSet;

const WORDS: [&str; 13] = [
    "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    "twice", "both",
];

/// The numbers from 2 up a text names, without its formatting.
fn numbers(text: &str) -> BTreeSet<i64> {
    let mut out = BTreeSet::new();
    let mut plain = String::new();
    // [color=#112233], [icon=…] and ~name.png~ are not read aloud.
    let mut rest = text;
    while let Some(i) = rest.find(['[', '~']) {
        plain.push_str(&rest[..i]);
        let end = if rest[i..].starts_with('[') { ']' } else { '~' };
        rest = &rest[i + 1..];
        let Some(n) = rest.find([end, '\n']) else {
            continue;
        };
        let inside = &rest[..n];
        if end == ']' && !inside.contains('=') && !inside.starts_with('/') {
            plain.push_str(inside);
        }
        plain.push(' ');
        rest = &rest[n + 1..];
    }
    plain.push_str(rest);
    for w in plain.split(|c: char| !c.is_alphanumeric()) {
        if let Ok(n) = w.parse::<i64>() {
            out.insert(n);
        } else if let Some(i) = WORDS.iter().position(|x| w.eq_ignore_ascii_case(x)) {
            out.insert(if i < 11 { i as i64 + 2 } else { 2 });
        }
    }
    out.retain(|n| *n > 1);
    out
}

/// Every number in a stored value.
fn all_numbers(v: &Value, out: &mut BTreeSet<i64>) {
    match v {
        Value::Number(n) => out.extend(n.as_i64().map(i64::abs)),
        Value::Array(l) => l.iter().for_each(|v| all_numbers(v, out)),
        Value::Object(o) => o.values().for_each(|v| all_numbers(v, out)),
        _ => {}
    }
}

/// The numbers a player has to know: how much, how many.
fn told(steps: &[Step], out: &mut BTreeSet<i64>) {
    each_step(steps, &mut |s| {
        if let Step::Effect { params, .. } = s {
            for key in ["amount", "count", "value"] {
                out.extend(literal(params.get(key)).map(i64::abs).filter(|n| *n > 1));
            }
        }
    });
}

fn list(numbers: &BTreeSet<i64>) -> String {
    let n: Vec<String> = numbers.iter().map(i64::to_string).collect();
    n.join(" and ")
}

/// What the text says and what the abilities use, where they disagree.
/// `also` are numbers the text may well mean without an ability using them.
fn disagree(text: &str, abilities: &[&Ability], also: &BTreeSet<i64>) -> Option<String> {
    let said = numbers(text);
    let (mut used, mut must) = (also.clone(), BTreeSet::new());
    for a in abilities {
        all_numbers(&serde_json::to_value(a).unwrap_or_default(), &mut used);
        told(&a.steps, &mut must);
    }
    let missing: BTreeSet<i64> = must.difference(&said).copied().collect();
    let extra: BTreeSet<i64> = said.difference(&used).copied().collect();
    if missing.is_empty() || extra.is_empty() {
        return None;
    }
    Some(format!(
        "The text says {}, but what happens uses {}.",
        list(&extra),
        list(&missing)
    ))
}

impl World<'_> {
    pub(super) fn check_text(&self, f: &Face, out: &mut Vec<Finding>) {
        let (Some(card), Some(list)) = (
            self.def.cards.get(&f.id),
            self.def.card_abilities.get(&f.id),
        ) else {
            return;
        };
        let place = || Place {
            kind: PlaceKind::Card,
            id: f.card.clone(),
            name: f.name.clone(),
            back: f.back,
        };
        let long: Vec<&str> = self
            .def
            .fields_of(card, FieldKind::LongText)
            .filter_map(Value::as_str)
            .collect();
        // Its other numbers: attack, cost, what a keyword is worth, and the
        // printed numbers of a card it makes.
        let mut also = BTreeSet::new();
        card.values.iter().for_each(|(_, v)| {
            if !v.is_array()
                || v.as_array()
                    .is_some_and(|l| l.iter().all(|x| x.get("steps").is_none()))
            {
                all_numbers(v, &mut also);
            }
        });
        for a in list {
            each_step(&a.steps, &mut |s| {
                if let Step::Effect { params, .. } = s {
                    let made = text_param(params, "card").and_then(|c| self.def.cards.get(c));
                    for v in made.into_iter().flat_map(|c| c.values.values()) {
                        all_numbers(v, &mut also);
                    }
                }
            });
        }
        for a in list.iter().filter(|a| !a.text.trim().is_empty()) {
            if let Some(message) = disagree(&a.text, &[a], &also) {
                out.push(Finding {
                    kind: FindingKind::Text,
                    place: place(),
                    ability_id: Some(a.id.clone()),
                    ability: a.name.clone(),
                    message,
                });
            }
        }
        if card.values.contains_key(CARD_AUTO_TEXT_KEY) {
            return;
        }
        let has_field = self
            .def
            .card_types
            .get(&card.card_type_id)
            .is_some_and(|(_, t)| t.fields.iter().any(|f| f.kind == FieldKind::LongText));
        let text = long.join("\n");
        let message = if text.trim().is_empty() {
            has_field.then(|| {
                "This card has abilities, but its text doesn't say anything about them.".into()
            })
        } else {
            disagree(&text, &list.iter().collect::<Vec<_>>(), &also)
        };
        out.extend(message.map(|message| Finding {
            kind: FindingKind::Text,
            place: place(),
            ability_id: None,
            ability: String::new(),
            message,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_without_the_formatting() {
        let n = |t: &str| numbers(t).into_iter().collect::<Vec<_>>();
        assert_eq!(n("Deal 3 damage. Draw two cards."), [2, 3]);
        assert_eq!(
            n("[color=#112233]Gain 12[/color] [icon=4.png] ~7.png~ life"),
            [12]
        );
        assert_eq!(n("Draw a card, once. ~ 5 and [6]"), [5, 6]);
        assert_eq!(n("Zieh 2 Karten"), [2]);
    }
}
