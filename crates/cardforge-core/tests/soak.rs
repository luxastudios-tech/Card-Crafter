//! Soak test: random matches with random (valid) abilities and random rule
//! switches, checked after every command. It looks for crashes, stuck
//! matches, broken board state, hidden cards that leak into a view, action
//! lists that disagree with the engine, and replays that diverge.
//!
//! A small run is part of the normal tests. For a long hunt:
//! `SOAK_MATCHES=20000 SOAK_SEED=1 cargo test --release --test soak -- --nocapture`

use cardforge_core::effects::catalog::{builtins, EffectInfo, ParamInfo, ParamKind, Targets};
use cardforge_core::effects::{validate_abilities, AbilityHome};
use cardforge_core::engine::ai::{AiLevel, AiPlayer};
use cardforge_core::engine::board::capture;
use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::ability::Ability;
use cardforge_core::setup::boss::BossData;
use cardforge_core::setup::demo;
use cardforge_core::setup::markets::MarketDef;
use cardforge_core::setup::model::*;
use cardforge_core::setup::opponents::{AiOpponentData, OpponentSnapshot};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::scenario::{ScenarioData, ScenarioSnapshot};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Small deterministic generator (splitmix64).
struct R(u64);

impl R {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }
}

struct World {
    def: GameDef,
    zones: Vec<String>,
    phases: Vec<String>,
    elements: Vec<String>,
    resources: Vec<String>,
    keywords: Vec<String>,
    types: Vec<String>,
    cards: Vec<String>,
}

const FIELDS: [&str; 2] = ["attack", "health"];

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "Soak", "").unwrap();
        demo::add(&project).unwrap();
        let state = State::load(&project.db().conn()).unwrap();
        let mut def = GameDef::from_state(&state).unwrap();
        let mut zone = |v: Value| {
            def.rules.zones.push(serde_json::from_value(v).unwrap());
        };
        zone(json!({"id": "exile", "name": "Exile", "role": "other"}));
        zone(json!({"id": "extra", "name": "Extra", "role": "other", "visibility": "owner"}));
        zone(json!({"id": "arena", "name": "Arena", "role": "play", "shared": true}));
        zone(json!({"id": "bazaar", "name": "Bazaar", "shared": true}));
        zone(json!({"id": "supply", "name": "Supply", "shared": true, "visibility": "hidden"}));
        let mut cards: Vec<String> = def.cards.keys().cloned().collect();
        cards.sort();
        let mut types: Vec<String> = def.card_types.keys().cloned().collect();
        types.sort();
        World {
            zones: def.rules.zones.iter().map(|z| z.id.clone()).collect(),
            phases: def.phase_ids(),
            elements: def.elements.iter().map(|e| e.0.clone()).collect(),
            resources: def.resources.iter().map(|r| r.id.clone()).collect(),
            keywords: def.keywords.iter().map(|k| k.0.clone()).collect(),
            types,
            cards,
            def,
        }
    }

    fn owner(&self, r: &mut R) -> &'static str {
        r.pick(&[
            "self", "opponent", "any", "self", "opponent", "any", "ally", "team",
        ])
    }

    fn filter(&self, r: &mut R, earlier: &[String], depth: usize) -> Value {
        let mut f = Map::new();
        f.insert("owner".into(), json!(self.owner(r)));
        if r.chance(35) {
            f.insert("zone".into(), json!(r.pick(&self.zones)));
        }
        if r.chance(15) {
            f.insert("cardTypeId".into(), json!(r.pick(&self.types)));
        }
        if r.chance(8) {
            f.insert("keywordId".into(), json!(r.pick(&self.keywords)));
        }
        if r.chance(8) {
            f.insert("elementId".into(), json!(r.pick(&self.elements)));
        }
        if r.chance(10) {
            f.insert(
                "field".into(),
                json!({"field": r.pick(&FIELDS), "comparison": "atLeast", "value": r.below(4)}),
            );
        }
        if r.chance(20) {
            f.insert("excludeSelf".into(), json!(true));
        }
        if r.chance(8) {
            f.insert("tapped".into(), json!(r.chance(50)));
        }
        if r.chance(5) {
            f.insert("faceDown".into(), json!(r.chance(50)));
        }
        if r.chance(12) {
            f.insert("top".into(), json!(1 + r.below(4)));
        }
        if !earlier.is_empty() && r.chance(30) {
            f.insert("exclude".into(), json!([r.pick(earlier)]));
        }
        if r.chance(8) {
            f.insert(
                "memory".into(),
                json!({"key": "note", "sameName": r.chance(50)}),
            );
        }
        if r.chance(12) {
            f.insert(
                "near".into(),
                json!({"how": *r.pick(&["sameLane", "sameRow", "opposite", "nextTo", "within"]), "spaces": 1 + r.below(3)}),
            );
        }
        if r.chance(4) {
            f.insert("lane".into(), json!(1 + r.below(4)));
        }
        if depth == 0 && r.chance(10) {
            f.insert("condition".into(), self.condition(r, "candidate", 1));
        }
        Value::Object(f)
    }

    fn condition(&self, r: &mut R, subject: &str, depth: usize) -> Value {
        let cmp = *r.pick(&["atLeast", "atMost", "exactly"]);
        if depth > 0 && r.chance(10) {
            return json!({"type": "matching", "filter": {"near": {"how": "nextTo"}, "owner": self.owner(r)},
                "comparison": cmp, "count": r.below(3)});
        }
        match r.below(if depth > 1 { 12 } else { 15 }) {
            0 => {
                json!({"type": "resourceAtLeast", "resourceId": r.pick(&self.resources), "amount": r.below(6)})
            }
            1 => {
                json!({"type": "cardCount", "zone": r.pick(&self.zones), "owner": self.owner(r), "comparison": cmp, "count": r.below(4)})
            }
            2 => {
                json!({"type": "valueCompare", "subject": subject, "field": r.pick(&FIELDS), "comparison": cmp, "value": r.below(4)})
            }
            3 => {
                json!({"type": "hasKeyword", "subject": subject, "keywordId": r.pick(&self.keywords)})
            }
            4 => json!({"type": "inZone", "subject": subject, "zone": r.pick(&self.zones)}),
            5 => json!({"type": "turnOf", "owner": self.owner(r)}),
            6 => json!({"type": "phaseIs", "phase": r.pick(&self.phases)}),
            7 => {
                json!({"type": "counters", "subject": subject, "name": "mark", "comparison": cmp, "count": r.below(3)})
            }
            8 => {
                json!({"type": "cardState", "subject": subject, "state": "tapped", "value": r.chance(50)})
            }
            9 => json!({"type": "remembers", "key": "note"}),
            10 => json!({"type": "matchesMemory", "subject": subject, "key": "note"}),
            11 if r.chance(50) => {
                json!({"type": "matchState", "state": "sky", "value": *r.pick(&["sun", "rain", "hail"])})
            }
            11 => {
                json!({"type": "matchState", "state": "heat", "comparison": cmp, "amount": r.below(6)})
            }
            12 => json!({"type": "not", "condition": self.condition(r, subject, depth + 1)}),
            _ => json!({"type": *r.pick(&["all", "any"]), "conditions": [
                self.condition(r, subject, depth + 1), self.condition(r, subject, depth + 1)]}),
        }
    }

    fn source(&self, r: &mut R) -> Value {
        json!({"who": *r.pick(&["this", "this", "mine", "opponents", "any"])})
    }

    fn trigger(&self, r: &mut R) -> Value {
        let mut t = match r.below(25) {
            24 => json!({"event": "movedOnBoard"}),
            0..=2 => json!({"event": "played"}),
            3 => json!({"event": "entersZone", "zone": r.pick(&self.zones)}),
            4 => json!({"event": "leavesZone", "zone": r.pick(&self.zones)}),
            5 => json!({"event": *r.pick(&["drawn", "bought"])}),
            6 => json!({"event": "destroyed"}),
            7 => json!({"event": "valueChanged", "field": r.pick(&FIELDS)}),
            8 => json!({"event": "counterChanged"}),
            9 => json!({"event": "dealsDamage"}),
            10 => json!({"event": "damaged"}),
            11 => json!({"event": "attacks"}),
            12 => json!({"event": "blocks"}),
            13 => json!({"event": "blocked"}),
            14 => return json!({"event": "turnStarts", "whose": self.owner(r)}),
            15 => return json!({"event": "turnEnds", "whose": self.owner(r)}),
            16 => {
                return json!({"event": "phaseStarts", "phase": r.pick(&self.phases), "whose": self.owner(r)})
            }
            17 => {
                return json!({"event": "resourceChanged", "resourceId": r.pick(&self.resources), "whose": self.owner(r)})
            }
            18 | 19 => {
                return json!({"event": "activated", "oncePerTurn": r.chance(70), "speed": *r.pick(&["normal", "response"])})
            }
            20 => return json!({"event": "stateChanged", "state": "sky"}),
            21 => {
                return json!({"event": "stateChanged", "state": "heat", "reaches": 1 + r.below(5)})
            }
            _ => return json!({"event": "ongoing"}),
        };
        t["source"] = self.source(r);
        t
    }

    fn number(&self, r: &mut R, refs: &[String]) -> Value {
        match r.below(13) {
            7 => json!({"$state": *r.pick(&["sky", "heat"])}),
            0 => json!({"$field": r.pick(&FIELDS), "of": r.pick(refs)}),
            1 => json!({"$count": self.filter(r, &[], 1)}),
            2 => json!({"$excess": true}),
            3 => json!({"$damage": true}),
            4 => json!({"$counters": "mark", "of": r.pick(refs)}),
            5 => json!({"$memory": "note"}),
            6 => json!({"$result": *r.pick(&["roll", "row", "time"])}),
            _ => json!(r.below(5)),
        }
    }

    fn param(&self, r: &mut R, e: &EffectInfo, p: &ParamInfo, refs: &[String]) -> Option<Value> {
        let need = matches!(p.key, "field" | "resource")
            && (e.id.ends_with("damage") || e.id.ends_with("heal"));
        if !p.required && !need && r.chance(45) {
            return None;
        }
        Some(match p.kind {
            ParamKind::Integer => {
                if p.min == Some(1) || p.key == "count" || p.key == "uses" {
                    json!(1 + r.below(3))
                } else if p.min.is_none() && r.chance(40) {
                    json!(-(r.below(4) as i64))
                } else {
                    self.number(r, refs)
                }
            }
            ParamKind::Boolean => json!(r.chance(60)),
            ParamKind::Text => json!("mark"),
            ParamKind::Choice => json!(r.pick(&p.options)),
            ParamKind::Field => json!(r.pick(&FIELDS)),
            ParamKind::Zone => json!(r.pick(&self.zones)),
            ParamKind::Resource => json!(r.pick(&self.resources)),
            ParamKind::Element => json!(r.pick(&self.elements)),
            ParamKind::Keyword => json!(r.pick(&self.keywords)),
            ParamKind::Card => json!(r.pick(&self.cards)),
            ParamKind::CardType => json!(r.pick(&self.types)),
            ParamKind::Duration => match r.below(5) {
                0 => json!({"type": "permanent"}),
                1 => json!({"type": "endOfPhase"}),
                2 => json!({"type": "turns", "turns": 1 + r.below(3)}),
                3 => json!({"type": "whileSourceInZone"}),
                _ => json!({"type": "endOfTurn"}),
            },
            ParamKind::KeywordValues => return None,
            ParamKind::TargetRef => json!(r.pick(refs)),
            ParamKind::Phase => json!(r.pick(&self.phases)),
        })
    }

    fn effect(&self, r: &mut R, ongoing: bool, cards: &[String], players: &[String]) -> Value {
        let list: Vec<&EffectInfo> = builtins()
            .iter()
            .filter(|e| !ongoing || e.modifier)
            .collect();
        let e = *r.pick(&list);
        let mut params = Map::new();
        for p in &e.params {
            if let Some(v) = self.param(r, e, p, cards) {
                params.insert(p.key.into(), v);
            }
        }
        if ongoing {
            params.remove("duration");
        }
        let mut s = json!({"do": "effect", "effect": e.id, "params": params});
        let target = match e.targets {
            Targets::Cards => Some(r.pick(cards)),
            Targets::Players => Some(r.pick(players)),
            Targets::CardsOrPlayers if r.chance(60) => Some(r.pick(cards)),
            Targets::CardsOrPlayers => Some(r.pick(players)),
            Targets::None => None,
        };
        if let Some(t) = target {
            s["target"] = json!(t);
        }
        s
    }

    #[allow(clippy::too_many_arguments)]
    fn steps(
        &self,
        r: &mut R,
        ongoing: bool,
        cards: &[String],
        players: &[String],
        depth: usize,
        n: &mut usize,
    ) -> Value {
        let count = 1 + r.below(3);
        let out: Vec<Value> = (0..count)
            .map(|_| {
                if depth >= 2 || r.chance(65) {
                    return self.effect(r, ongoing, cards, players);
                }
                *n += 1;
                let key = format!("k{n}");
                let again = |r: &mut R, n: &mut usize| {
                    self.steps(r, ongoing, cards, players, depth + 1, n)
                };
                match r.below(if ongoing { 2 } else { 16 }) {
                    15 => {
                        let kind = r.below(3);
                        let mut who = players.to_vec();
                        let mut on = cards.to_vec();
                        if kind == 1 {
                            who.extend([key.clone(), format!("{key}_others")]);
                        } else if kind == 2 {
                            on.push(key.clone());
                        }
                        let then = self.steps(r, ongoing, &on, &who, depth + 1, n);
                        // Inside a pick, "each" is the player or their card.
                        let (mut who, mut on) = (who, on);
                        if kind == 2 { &mut on } else { &mut who }.push("each".into());
                        let mut each = |r: &mut R| self.steps(r, ongoing, &on, &who, depth + 1, n);
                        match kind {
                            0 => json!({"do": "secretPick", "key": key, "who": self.owner(r), "then": then,
                                "pick": {"kind": "option", "options": [
                                    {"label": "One", "steps": each(r)}, {"label": "Two", "steps": each(r)}]}}),
                            1 => json!({"do": "secretPick", "key": key, "who": self.owner(r), "then": then,
                                "each": each(r), "pick": {"kind": "number", "min": 0, "max": r.below(6), "lowest": r.chance(50)}}),
                            _ => json!({"do": "secretPick", "key": key, "who": self.owner(r), "then": then,
                                "each": each(r), "pick": {"kind": "card", "optional": r.chance(50),
                                    "filter": if r.chance(50) { json!({}) } else { json!({"zone": *r.pick(&["discard", "field"])}) }}}),
                        }
                    }
                    5 => json!({"do": "rollDice", "key": "roll", "count": at_least_one(self.number(r, cards)),
                        "sides": 2 + r.below(19), "plus": r.below(3),
                        "keep": *r.pick(&["all", "highest", "lowest"])}),
                    6 => json!({"do": "randomTable", "key": "row", "rows": [
                        {"label": "One", "weight": 1 + r.below(5), "steps": again(r, n)},
                        {"label": "Two", "steps": again(r, n)}]}),
                    7 => {
                        let mut s = json!({"do": "repeat", "key": "time", "max": 1 + r.below(6), "steps": again(r, n)});
                        match r.below(3) {
                            0 => s["times"] = at_least_one(self.number(r, cards)),
                            1 => s["until"] = self.condition(r, "this", 0),
                            _ => s["ask"] = json!(true),
                        }
                        s
                    }
                    8 => {
                        let event = *r.pick(&["turnStarts", "turnEnds", "phaseStarts"]);
                        let mut when = json!({"event": event, "whose": self.owner(r),
                            "skip": r.below(2), "times": 1 + r.below(2)});
                        if event == "phaseStarts" {
                            when["phase"] = json!(r.pick(&self.phases));
                        }
                        json!({"do": "later", "when": when, "steps": again(r, n)})
                    }
                    12 | 13 => {
                        let bid = r.chance(50);
                        let mut who = players.to_vec();
                        who.push(key.clone());
                        if bid {
                            who.push(format!("{key}_others"));
                        }
                        let mut inner =
                            |r: &mut R| self.steps(r, ongoing, cards, &who, depth + 1, n);
                        let mut s = if bid {
                            json!({"do": "bid", "resource": r.pick(&self.resources),
                                "allPay": r.chance(30), "min": 1 + r.below(2),
                                "then": inner(r), "else": inner(r)})
                        } else {
                            json!({"do": "vote", "options": [
                                {"label": "One", "steps": inner(r)},
                                {"label": "Two", "steps": inner(r)}]})
                        };
                        s["key"] = json!(key);
                        s["secret"] = json!(r.chance(60));
                        s["who"] = json!(self.owner(r));
                        s["tie"] = json!(*r.pick(&["random", "controller", "nobody"]));
                        s
                    }
                    14 => json!({"do": "moveOnBoard", "swap": r.chance(40), "optional": r.chance(40),
                        "chooser": *r.pick(&["controller", "opponent", "random"])}),
                    10 => json!({"do": "setState", "state": "sky", "change": match r.below(4) {
                        0 => json!({"kind": "next"}),
                        1 => json!({"kind": "random"}),
                        2 => json!({"kind": "number", "value": self.number(r, cards)}),
                        _ => json!({"kind": "value", "value": *r.pick(&["sun", "rain", "hail"])}),
                    }}),
                    11 => json!({"do": "setState", "state": "heat", "change": if r.chance(70) {
                        json!({"kind": "add", "amount": r.below(5) as i64 - 2})
                    } else {
                        json!({"kind": "number", "value": self.number(r, cards)})
                    }}),
                    9 => json!({"do": "remember", "key": "note", "what": match r.below(5) {
                        0 => json!({"kind": "element"}),
                        1 => json!({"kind": "cardType", "chooser": "opponent"}),
                        2 => json!({"kind": "number", "min": 0, "max": 4}),
                        3 => json!({"kind": "targets", "of": r.pick(cards)}),
                        _ => json!({"kind": "value", "value": self.number(r, cards)}),
                    }}),
                    0 => json!({"do": "if", "condition": self.condition(r, "this", 0),
                        "then": self.steps(r, ongoing, cards, players, depth + 1, n),
                        "else": self.steps(r, ongoing, cards, players, depth + 1, n)}),
                    1 => {
                        let t = r.pick(cards).clone();
                        let mut inner = cards.to_vec();
                        inner.push("each".into());
                        json!({"do": "forEach", "target": t,
                            "steps": self.steps(r, ongoing, &inner, players, depth + 1, n)})
                    }
                    2 => json!({"do": "may", "key": key,
                        "steps": self.steps(r, ongoing, cards, players, depth + 1, n),
                        "else": self.steps(r, ongoing, cards, players, depth + 1, n)}),
                    3 => json!({"do": "coinFlip",
                        "heads": self.steps(r, ongoing, cards, players, depth + 1, n),
                        "tails": self.steps(r, ongoing, cards, players, depth + 1, n)}),
                    _ => json!({"do": "chooseOne", "key": key,
                        "chooser": *r.pick(&["controller", "opponent", "random"]),
                        "options": [
                            {"label": "One", "steps": self.steps(r, ongoing, cards, players, depth + 1, n)},
                            {"label": "Two", "steps": self.steps(r, ongoing, cards, players, depth + 1, n)}]}),
                }
            })
            .collect();
        json!(out)
    }

    fn ability(&self, r: &mut R, id: usize) -> Value {
        let trigger = self.trigger(r);
        let event = trigger["event"].as_str().unwrap().to_string();
        let ongoing = event == "ongoing";
        let (mut cards, mut players) = (
            vec!["this".to_string()],
            ["controller", "opponent", "yourAllies", "yourTeam"]
                .map(String::from)
                .to_vec(),
        );
        if !ongoing {
            cards.push("trigger".into());
            cards.push("memory:note".into());
        }
        let mut targets = vec![];
        let mut keys: Vec<String> = vec![];
        for k in 0..r.below(3) {
            let key = format!("t{k}");
            if r.chance(20) {
                targets.push(
                    json!({"key": key, "kind": "player", "player": self.owner(r),
                    "chooser": if ongoing { "all" } else { "controller" }}),
                );
                players.push(key.clone());
                players.push(key);
                continue;
            }
            let chooser = if ongoing {
                "all"
            } else {
                *r.pick(&["controller", "controller", "opponent", "random", "all"])
            };
            let min = r.below(3);
            let mut t = json!({"key": key, "filter": self.filter(r, &keys, 0), "chooser": chooser,
                "count": {"min": min, "max": (min + r.below(3)).max(1)}});
            if matches!(chooser, "controller" | "opponent") && r.chance(30) {
                t["see"] = json!(true);
            }
            targets.push(t);
            cards.push(key.clone());
            cards.push(key.clone());
            keys.push(key);
        }
        let mut n = 0;
        let mut a = json!({"abilityVersion": 1, "id": format!("soak-{id}"), "name": format!("Soak {id}"),
            "trigger": trigger, "targets": targets,
            "steps": self.steps(r, ongoing, &cards, &players, 0, &mut n)});
        if event == "activated" && r.chance(60) {
            a["cost"] = json!({"tap": true});
        } else if event != "activated" && !ongoing && r.chance(85) {
            a["limit"] = json!({"per": "turn", "count": 1 + r.below(2)});
        }
        if r.chance(15) {
            a["condition"] = self.condition(r, "this", 0);
        }
        let mut made = vec![];
        results_made(&a["steps"], &mut made);
        only_results(&mut a, &made);
        a
    }

    /// The demo game with random rule switches and random abilities on some
    /// of its cards and keywords.
    fn game(&self, r: &mut R) -> GameDef {
        let mut def = self.def.clone();
        let rules = &mut def.rules;
        rules.tokens_vanish = r.chance(50);
        rules.combat.untargetable_stops_attacks = r.chance(30);
        rules.turn.order_triggers = r.chance(40);
        rules.setup.starting_hand = 3 + r.below(5) as u32;
        if r.chance(50) {
            rules.setup.mulligan = Some(
                serde_json::from_value(json!({"max": 1 + r.below(3), "fewerEachTime": r.below(2),
                    "style": *r.pick(&["shuffle", "bottom"])}))
                .unwrap(),
            );
        }
        if r.chance(50) {
            rules.turn.responses = serde_json::from_value(json!({"enabled": true,
                "resolve": *r.pick(&["oneAtATime", "wholeChain"]), "autoPass": r.chance(50)}))
            .unwrap();
            for p in rules.phases.iter_mut() {
                p.response_window = r.chance(40);
            }
        }
        if r.chance(35) {
            let n = rules.phases.len();
            let mut secret = json!({"cards": r.below(4), "lowest": r.chance(50)});
            if r.chance(50) {
                secret["order"] = json!(r.pick(&FIELDS));
            }
            rules.phases[r.below(n)].secret = Some(serde_json::from_value(secret).unwrap());
        }
        if r.chance(60) {
            rules.deck.secondary = Some(
                serde_json::from_value(json!({"primaryLabel": "Main", "label": "Extra",
                    "zone": "extra", "playable": r.chance(60), "returnToIt": r.chance(70),
                    "returnPlace": *r.pick(&["shuffle", "bottom"])}))
                .unwrap(),
            );
        }
        if let Some(l) = rules.deck.leader.as_mut() {
            l.stays = r.chance(30);
        }
        if r.chance(25) {
            for z in rules.zones.iter_mut().filter(|z| z.id == "field") {
                z.max_cards = None;
            }
        }
        let mut id = 0;
        let units: Vec<String> = self.cards.clone();
        for c in &units {
            if !r.chance(30) {
                continue;
            }
            let mut list = def.card_abilities.get(c).cloned().unwrap_or_default();
            for _ in 0..1 + r.below(2) {
                id += 1;
                if let Some(a) = valid(self.ability(r, id), AbilityHome::Card) {
                    list.push(a);
                }
            }
            def.card_abilities.insert(c.clone(), list);
        }
        for (_, _, data) in def.keywords.iter_mut() {
            if r.chance(35) {
                id += 1;
                if let Some(a) = valid(self.ability(r, id), AbilityHome::Keyword(&[])) {
                    data.behavior = Some(vec![a]);
                }
            }
        }
        if r.chance(60) {
            let mut some = |r: &mut R| -> Vec<Ability> {
                let count = 1 + r.below(2);
                (0..12)
                    .filter_map(|_| {
                        id += 1;
                        valid(self.ability(r, id), AbilityHome::State)
                    })
                    .take(count)
                    .collect()
            };
            let mut states: Vec<MatchStateDef> = serde_json::from_value(json!([
                {"id": "sky", "name": "Sky", "values": [{"id": "sun", "name": "Sun"},
                    {"id": "rain", "name": "Rain"}, {"id": "hail", "name": "Hail"}]},
                {"id": "heat", "name": "Heat", "min": 0, "max": 6, "start": r.below(4)}
            ]))
            .unwrap();
            for s in states.iter_mut() {
                if r.chance(60) {
                    s.abilities = some(r);
                }
                for v in s.values.iter_mut() {
                    if r.chance(60) {
                        v.abilities = some(r);
                    }
                }
                s.advance = r.chance(60).then(|| StateAdvance {
                    every: *r.pick(&[StateEvery::Turn, StateEvery::Round]),
                    by: r.below(4) as i64 - 1,
                });
            }
            cardforge_core::setup::states::validate(&states).unwrap();
            def.rules.states = states;
        }
        if r.chance(50) {
            let refill = *r.pick(&["atOnce", "turnStarts"]);
            let markets: Vec<MarketDef> = serde_json::from_value(json!([{
                "id": "market", "name": "Market", "row": "bazaar", "deck": "supply",
                "size": 1 + r.below(6), "refill": refill,
                "sweep": refill == "turnStarts" && r.chance(50),
                "resource": r.pick(&self.resources),
                "price": match r.below(3) {
                    0 => json!({"kind": "cost"}),
                    1 => json!({"kind": "field", "field": r.pick(&FIELDS)}),
                    _ => json!({"kind": "fixed", "amount": r.below(4)}),
                },
                "to": *r.pick(&["", "hand", "deck", "field"]),
                "place": *r.pick(&["top", "bottom", "random"]),
                "perTurn": r.below(3),
                "cards": units.iter().step_by(3).map(|c| json!({"cardId": c, "count": 1 + r.below(3)}))
                    .collect::<Vec<_>>(),
            }]))
            .unwrap();
            cardforge_core::setup::markets::validate(&markets, &def.rules.zones).unwrap();
            def.rules.markets = markets;
        }
        if r.chance(60) {
            let lanes = r.chance(50);
            let types: Vec<String> = def.card_types.keys().cloned().collect();
            let mut board = json!({"layout": if lanes { "lanes" } else { "grid" }, "zone": "field",
                "columns": 2 + r.below(4), "rows": if lanes { 1 + r.below(3) } else { 2 + r.below(4) },
                "diagonals": r.chance(30)});
            if r.chance(30) {
                board["cardTypes"] = json!([r.pick(&types)]);
            }
            if !lanes && r.chance(40) {
                board["placement"] = json!({"kind": "ownRows", "rows": 1 + r.below(2)});
            } else if r.chance(30) {
                board["placement"] = json!({"kind": "nextToOwn"});
            }
            def.rules.board = serde_json::from_value(board).unwrap();
            cardforge_core::setup::board::validate(def.rules.board.as_ref(), &def.rules.zones)
                .unwrap();
        }
        if r.chance(60) {
            let mut c = json!({"attack": "attack", "health": "health", "resource": r.pick(&self.resources),
                "taps": r.chance(60), "atOnce": r.chance(60), "fightBack": r.chance(70),
                "maxBlockers": r.below(3), "excess": r.chance(40), "once": r.chance(30)});
            if r.chance(40) {
                c["phase"] = json!(r.pick(&self.phases));
            }
            if r.chance(30) {
                c["defense"] = json!("defense");
            }
            if def.rules.board.is_some() && r.chance(60) {
                c["reach"] = if r.chance(50) {
                    json!({"kind": "lane"})
                } else {
                    json!({"kind": "within", "spaces": 1 + r.below(4)})
                };
            }
            def.rules.combat.system = serde_json::from_value(c).unwrap();
            def.rules.combat.blocking = r.chance(80);
            cardforge_core::setup::combat::validate(
                def.rules.combat.system.as_ref(),
                def.rules.board.as_ref(),
            )
            .unwrap();
        }
        if r.chance(40) {
            const SEATS: [&[u32]; 5] = [
                &[0, 1],
                &[0, 1, 0],
                &[0, 1, 0, 1],
                &[0, 1, 1, 1],
                &[0, 0, 1, 1],
            ];
            let seats = *r.pick(&SEATS);
            let shared: Vec<&String> = self.resources.iter().filter(|_| r.chance(40)).collect();
            def.rules.players = seats.len() as u32;
            def.rules.teams = serde_json::from_value(json!({"seats": seats, "shared": shared,
                "turns": if r.chance(50) { "together" } else { "alternate" }, "seeHands": r.chance(50)}))
            .unwrap();
            cardforge_core::setup::teams::validate(def.rules.teams.as_ref(), def.rules.players)
                .unwrap();
        }
        // Cards that cost nothing keep the board busy.
        let costs: Vec<String> = def
            .card_types
            .values()
            .flat_map(|(_, t)| t.fields.iter())
            .filter(|f| f.kind == FieldKind::ElementCost)
            .map(|f| f.id.clone())
            .collect();
        for c in &units {
            if r.chance(60) {
                if let Some(card) = def.cards.get_mut(c) {
                    for k in &costs {
                        card.values.remove(k);
                    }
                }
            }
        }
        def
    }
}

fn valid(v: Value, home: AbilityHome<'_>) -> Option<Ability> {
    let a: Ability = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e}: {v}"));
    match validate_abilities(std::slice::from_ref(&a), home) {
        Ok(()) => Some(a),
        Err(e) => {
            if std::env::var("SOAK_SHOW_INVALID").is_ok() {
                eprintln!("invalid: {e}");
            }
            None
        }
    }
}

/// The board is in one piece.
fn check_state(def: &GameDef, s: &MatchState) -> Result<(), String> {
    let mut seen: BTreeMap<u32, usize> = BTreeMap::new();
    for (z, zone) in s.zones.iter().enumerate() {
        for c in &zone.cards {
            let i = s
                .instances
                .get(c)
                .ok_or_else(|| format!("zone {} lists missing card {c}", zone.zone_id))?;
            if i.zone != z {
                return Err(format!(
                    "card {c} is listed in {} but says it is elsewhere",
                    zone.zone_id
                ));
            }
            if seen.insert(*c, z).is_some() {
                return Err(format!("card {c} is in two places"));
            }
        }
    }
    for (id, i) in &s.instances {
        if !seen.contains_key(id) {
            return Err(format!("card {id} is in no zone"));
        }
        if !def.cards.contains_key(&i.card_id) {
            return Err(format!("card {id} is an unknown card"));
        }
        if let Some(host) = i.attached_to {
            let h = s
                .instances
                .get(&host)
                .ok_or_else(|| format!("card {id} is attached to missing card {host}"))?;
            if h.zone != i.zone {
                return Err(format!("card {id} is not in the zone of its host {host}"));
            }
            let mut at = Some(host);
            let mut hops = 0;
            while let Some(x) = at {
                hops += 1;
                if hops > 50 {
                    return Err(format!("card {id} is attached in a circle"));
                }
                at = s.instances.get(&x).and_then(|i| i.attached_to);
            }
        }
        let zone = &s.zones[i.zone];
        let play = def.zone(&zone.zone_id).map(|z| z.role) == Some(ZoneRole::Play);
        let waiting = s.choice.is_some() || !s.stack.is_empty();
        if def.rules.tokens_vanish && i.left_play && !play && !waiting {
            return Err(format!("token {id} is still in {}", zone.zone_id));
        }
        if i.common && (zone.owner.is_some() || play) {
            return Err(format!("card {id} in {} belongs to nobody", zone.zone_id));
        }
        if i.attached_to.is_none() && zone.owner.is_some_and(|o| o != i.controller) {
            return Err(format!(
                "card {id} in Player {:?}'s {} is controlled by Player {}",
                zone.owner,
                zone.zone_id,
                i.controller + 1
            ));
        }
    }
    if let Some(b) = &def.rules.board {
        let mut taken = std::collections::HashSet::new();
        let mut waiting = vec![];
        for i in s.instances.values() {
            let zone = &s.zones[i.zone];
            let on = zone.zone_id == b.zone
                && i.attached_to.is_none()
                && !i.left_play
                && (b.card_types.is_empty()
                    || b.card_types.contains(&def.cards[&i.card_id].card_type_id));
            match i.place {
                Some(at) => {
                    if !on {
                        return Err(format!("card {} has a space but should not", i.id));
                    }
                    if at.column >= b.columns || at.row >= b.rows {
                        return Err(format!("card {} is off the board: {at:?}", i.id));
                    }
                    if at.side != zone.owner.filter(|_| b.is_lanes()) {
                        return Err(format!("card {} is on the wrong side: {at:?}", i.id));
                    }
                    if !taken.insert(at) {
                        return Err(format!("two cards share {at:?}"));
                    }
                }
                None if on => waiting.push(zone.owner),
                None => {}
            }
        }
        for owner in waiting {
            let side = owner.filter(|_| b.is_lanes());
            let used = taken.iter().filter(|t| t.side == side).count();
            if used < (b.columns * b.rows) as usize && s.status == Status::Playing {
                return Err("a card waits although there is a free space".into());
            }
        }
    }
    if let Some(x) = &s.secret {
        let waits = s.choice.is_some() || s.priority.is_some() || !x.picking.is_empty();
        if s.status == Status::Playing && !waits {
            return Err(format!("the secret phase is stuck: {x:?}"));
        }
    }
    if let Some(f) = &s.fight {
        let waits = s.choice.is_some()
            || s.priority.is_some()
            || matches!(f.step, FightStep::Attackers | FightStep::Split)
            || f.step == FightStep::Blockers && !f.defenders.is_empty();
        if f.attacks.is_empty() || s.status == Status::Playing && !waits {
            return Err(format!("the attack is stuck: {f:?}"));
        }
    }
    for (p, pl) in s.players.iter().enumerate() {
        for (rid, v) in &pl.resources {
            if let Some(res) = def.resource(rid) {
                // A boss can have as much as it started with.
                let boss = (def.bosses.get(&p))
                    .filter(|b| b.resource == *rid)
                    .and_then(|_| s.bosses.get(&p));
                let max = res
                    .data
                    .max_value
                    .map(|m| boss.map_or(m, |b| m.max(b.full)));
                if *v < res.data.min_value || max.is_some_and(|m| *v > m) {
                    return Err(format!("Player {} has {v} {}", p + 1, res.name));
                }
            }
        }
    }
    if let Some(c) = &s.choice {
        let n = if c.labels.is_empty() {
            c.options.len()
        } else {
            c.labels.len()
        };
        if c.min > c.max || c.min as usize > n || n == 0 {
            return Err(format!(
                "a choice that cannot be answered: \"{}\" {}..{} of {n}",
                c.prompt, c.min, c.max
            ));
        }
        if s.status != Status::Playing {
            return Err("a choice is open after the match ended".into());
        }
    }
    Ok(())
}

/// `p`'s view stays the same whatever the cards `p` may not see are.
fn check_hidden(def: &GameDef, g: &Game, p: usize) -> Result<(), String> {
    let v = serde_json::to_value(g.view(Viewer::Player(p)).map_err(|e| e.to_string())?).unwrap();
    // Choice options shown to somebody else.
    if let Some(c) = &g.state().choice {
        if c.player != p
            && !v["choice"]["options"]
                .as_array()
                .is_none_or(|o| o.is_empty())
        {
            return Err(format!(
                "Player {} sees the other player's options: {}",
                p + 1,
                v["choice"]
            ));
        }
    }
    // Cards in a zone the viewer cannot see never carry their name.
    let s = g.state();
    // Which cards the others placed face down is not told.
    if let Some(x) = &s.secret {
        let shown = def.rules.teams.as_ref().is_some_and(|t| t.see_hands);
        let told = v["secret"]["cards"].as_array().map_or(0, |c| c.len());
        let known = x
            .placed
            .iter()
            .filter(|c| c.player == p || shown && def.allied(c.player, p));
        if told != known.count() {
            return Err(format!("Player {} sees {}", p + 1, v["secret"]));
        }
    }
    for (z, zone) in s.zones.iter().enumerate() {
        let Some(d) = def.zone(&zone.zone_id) else {
            continue;
        };
        let hidden = match d.visibility {
            Visibility::Public => false,
            Visibility::Owner => zone.owner.is_some_and(|o| {
                let shown = def.rules.teams.as_ref().is_some_and(|t| t.see_hands);
                o != p && !(shown && def.allied(o, p))
            }),
            Visibility::Hidden => true,
        };
        if !hidden {
            continue;
        }
        if let Some(cards) = v["zones"][z]["cards"].as_array() {
            if cards.iter().any(|c| c["cardId"].is_string()) {
                return Err(format!("Player {} sees a card in {}", p + 1, zone.zone_id));
            }
        }
    }
    Ok(())
}

fn random_command(g: &Game, p: usize, r: &mut R) -> Command {
    let s = g.state();
    if let Some(c) = &s.choice {
        if r.chance(10) {
            return Command::TimeOut;
        }
        let n = if c.labels.is_empty() {
            c.options.len()
        } else {
            c.labels.len()
        };
        let k = c.min as usize + r.below((c.max.min(n as u32) - c.min) as usize + 1);
        let mut all: Vec<usize> = (0..n).collect();
        for i in (1..all.len()).rev() {
            all.swap(i, r.below(i + 1));
        }
        all.truncate(k);
        return Command::Choose { options: all };
    }
    let v = g.view(Viewer::Player(p)).unwrap();
    if !v.hand_over.is_empty() && s.fight.is_none() && s.priority.is_none() && r.chance(10) {
        let player = *r.pick(&v.hand_over);
        return Command::HandOver { player };
    }
    if let Some(x) = v.secret.as_ref().filter(|x| x.picking.contains(&p)) {
        let mine: Vec<InstanceId> = x
            .cards
            .iter()
            .copied()
            .filter(|c| s.instances[c].controller == p)
            .collect();
        if !mine.is_empty() && s.priority.is_none() && r.chance(15) {
            let instance = *r.pick(&mine);
            return Command::TakeBack { instance };
        }
    }
    let a = v.actions.unwrap();
    let fight = v.combat.unwrap_or_default();
    let mut list: Vec<Command> = vec![];
    for c in &a.play {
        for z in &c.zones {
            let mut cmd = Command::play(c.instance, Some(z.clone()));
            if let Command::PlayCard {
                onto,
                face_down,
                space,
                ..
            } = &mut cmd
            {
                *onto = c.onto.first().copied();
                *face_down = c.face == PlayFace::Down;
                if v.board.as_ref().is_some_and(|b| b.zone == *z)
                    && !c.spaces.is_empty()
                    && c.onto.is_empty()
                    && r.chance(80)
                {
                    *space = Some(*r.pick(&c.spaces));
                }
            }
            if c.pay_with.is_empty() {
                list.push(cmd.clone());
                list.push(cmd);
            }
        }
    }
    for x in &a.activate {
        list.push(Command::Activate {
            instance: x.instance,
            ability: x.ability.clone(),
            payment: vec![],
            pool_payment: BTreeMap::new(),
            x: None,
        });
    }
    for i in &a.reveal {
        list.push(Command::Reveal { instance: *i });
    }
    for i in &a.buy {
        list.push(Command::Buy { instance: *i });
    }
    for x in &fight.attack {
        for t in &x.targets {
            list.push(Command::Attack {
                instance: x.instance,
                target: Some(*t),
            });
        }
    }
    for x in &fight.block {
        for t in &x.attackers {
            list.push(Command::Block {
                instance: x.instance,
                attacker: Some(*t),
            });
        }
    }
    if fight.fight_on {
        list.push(Command::FightOn);
        list.push(Command::FightOn);
        let f = s.fight.as_ref().unwrap();
        for x in f.attacks.iter().filter(|_| f.step == FightStep::Attackers) {
            list.push(Command::Attack {
                instance: x.attacker,
                target: None,
            });
        }
    }
    if a.pass {
        list.push(Command::Pass);
    }
    if a.draw {
        list.push(Command::DrawCard);
    }
    if a.next_phase {
        list.push(Command::NextPhase);
    }
    if a.end_turn && r.chance(30) {
        list.push(Command::EndTurn);
    }
    if list.is_empty() {
        // Over the hand limit: only discarding is left.
        if let Some(z) = s
            .zones
            .iter()
            .find(|z| z.zone_id == "hand" && z.owner == Some(p))
        {
            if let Some(c) = z.cards.first() {
                return Command::Discard { instance: *c };
            }
        }
        return Command::NextPhase;
    }
    r.pick(&list).clone()
}

fn actor(s: &MatchState, r: &mut R) -> usize {
    if let Some(c) = &s.choice {
        return c.player;
    }
    if let Some(p) = &s.priority {
        return p.player;
    }
    // Placing cards face down: anyone who is not ready.
    if let Some(x) = s.secret.as_ref().filter(|x| !x.picking.is_empty()) {
        return *r.pick(&x.picking);
    }
    if let Some(f) = &s.fight {
        if f.step == FightStep::Blockers {
            return f.defenders[0];
        }
    }
    s.active_player
}

/// Sometimes one of the seats is a boss that the others fight together:
/// how many play, and what each seat brings.
fn table(w: &World, def: &GameDef, r: &mut R) -> (usize, Vec<Seat>) {
    if def.rules.teams.is_some() || !r.chance(35) {
        return (seats(def), vec![]);
    }
    let players = 2 + r.below(3);
    let boss = r.below(players);
    let mut id = 1000;
    let mut some = |r: &mut R| -> Vec<Ability> {
        (0..1 + r.below(2))
            .filter_map(|_| {
                id += 1;
                valid(w.ability(r, id), AbilityHome::Boss)
            })
            .collect()
    };
    let mut phases = vec![];
    for (i, percent) in [80, 50, 25].iter().enumerate().take(r.below(4)) {
        let mut p = json!({"id": format!("p{i}"), "name": format!("Phase {i}"),
            "at": {"kind": "percent", "percent": percent}, "draw": r.below(3), "abilities": some(r)});
        if r.chance(50) {
            p["summon"] = json!([{"cardId": r.pick(&w.cards), "count": 1 + r.below(2)}]);
        }
        phases.push(p);
    }
    let mut data = json!({"resource": r.pick(&w.resources), "amount": 5 + r.below(30),
        "perPlayer": {"amount": r.below(10), "startCards": r.below(2), "cardsPerTurn": r.below(2)},
        "abilities": some(r), "phases": phases});
    if r.chance(60) {
        data["turns"] = json!(*r.pick(&["together", "alternate"]));
    }
    let data: BossData = serde_json::from_value(data).unwrap();
    cardforge_core::setup::boss::validate(&data).unwrap();
    let mut list = vec![Seat::default(); players];
    list[boss].opponent = Some(OpponentSnapshot {
        id: "boss".into(),
        name: "Boss".into(),
        data: AiOpponentData {
            boss: Some(data),
            ..Default::default()
        },
    });
    (players, list)
}

/// A board saved from the middle of a match starts one that holds together.
fn check_saved_board(g: &Game, r: &mut R) -> Result<(), String> {
    let Ok(data) = capture(g.def(), g.state()) else {
        return Ok(());
    };
    let n = g.state().players.len();
    let start = |data: ScenarioData| {
        let setup = MatchSetup {
            decks: vec![vec![]; n],
            leaders: vec![],
            secondary: vec![],
            board: Some(Box::new(ScenarioSnapshot {
                id: String::new(),
                name: "Saved".into(),
                data,
            })),
            ..g.record().setup.clone()
        };
        Game::new(g.def_arc(), setup).map_err(|e| format!("a saved board does not start: {e}"))
    };
    let mut again = start(data)?;
    check_state(again.def(), again.state()).map_err(|e| format!("on a saved board: {e}"))?;
    for _ in 0..12 {
        if again.state().status != Status::Playing {
            break;
        }
        let p = actor(again.state(), r);
        let cmd = random_command(&again, p, r);
        again
            .apply(p, cmd.clone())
            .map_err(|e| format!("on a saved board {cmd:?} was offered and refused: {e}"))?;
        check_state(again.def(), again.state()).map_err(|e| format!("on a saved board: {e}"))?;
    }
    Ok(())
}

/// Players in the match: two, or as many as the teams have.
fn seats(def: &GameDef) -> usize {
    def.rules.teams.as_ref().map_or(2, |t| t.seats.len())
}

fn soak_match(w: &World, seed: u64, max: usize) -> Result<usize, String> {
    let mut r = R(seed.wrapping_mul(0x1000_0001));
    let def = Arc::new(w.game(&mut r));
    let decks = demo::decks();
    let (players, sitting) = table(w, &def, &mut r);
    let two: Vec<usize> = (0..players).map(|_| r.below(decks.len())).collect();
    let extra = |r: &mut R| -> Vec<String> { (0..6).map(|_| r.pick(&w.cards).clone()).collect() };
    let setup = MatchSetup {
        board: None,
        format: None,
        seed,
        decks: two.iter().map(|d| decks[*d].card_ids()).collect(),
        first_player: None,
        developer_mode: false,
        seats: sitting,
        always_ask: r.chance(20),
        leaders: two.iter().map(|d| decks[*d].leader_id.clone()).collect(),
        secondary: if def.rules.deck.secondary.is_some() {
            two.iter().map(|_| extra(&mut r)).collect()
        } else {
            vec![]
        },
        background: Default::default(),
    };
    let mut g = Game::new(def.clone(), setup).map_err(|e| format!("start: {e}"))?;
    // With the bosses of this match in it.
    let def = g.def_arc();
    let mut done = 0;
    for n in 0..max {
        if g.state().status != Status::Playing {
            break;
        }
        let p = actor(g.state(), &mut r);
        let cmd = random_command(&g, p, &mut r);
        let t = std::time::Instant::now();
        g.apply(p, cmd.clone()).map_err(|e| {
            format!(
                "command {n}: Player {} was offered {cmd:?}, but it was refused: {e}",
                p + 1
            )
        })?;
        let took = t.elapsed();
        // Abilities that keep setting each other off run until the guard
        // stops them, which is many times slower without optimization.
        if took.as_secs() >= if cfg!(debug_assertions) { 30 } else { 3 } {
            return Err(format!("command {n} took {took:?}: {cmd:?}"));
        }
        let ctx = |e: String| {
            if std::env::var("SOAK_LOG").is_ok() {
                let v = g.view(Viewer::Player(p)).unwrap();
                for l in v.log.iter().rev().take(40).rev() {
                    println!("  {} | {:?}", l.text, l.event);
                }
            }
            format!("command {n} {cmd:?}: {e}")
        };
        check_state(&def, g.state()).map_err(ctx)?;
        if n % 20 == 10 && g.state().status == Status::Playing {
            check_saved_board(&g, &mut r).map_err(|e| format!("command {n}: {e}"))?;
        }
        if n % 6 == 0 && g.state().status == Status::Playing {
            for q in 0..g.state().players.len() {
                check_hidden(&def, &g, q).map_err(ctx)?;
            }
        }
        done = n + 1;
    }
    let text = serde_json::to_string(g.state()).unwrap();
    let back: MatchState = serde_json::from_str(&text).map_err(|e| format!("reading back: {e}"))?;
    if &back != g.state() {
        return Err("the saved state reads back differently".into());
    }
    let again = Game::replay(def, g.record()).map_err(|e| format!("replay: {e}"))?;
    if again.state_hash() != g.state_hash() {
        return Err("the replay ended differently".into());
    }
    Ok(done)
}

fn at_least_one(v: Value) -> Value {
    if v == json!(0) {
        json!(1)
    } else {
        v
    }
}

/// The names of the numbers these steps make.
fn results_made(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Array(list) => list.iter().for_each(|x| results_made(x, out)),
        Value::Object(o) => {
            let makes = matches!(
                o.get("do").and_then(Value::as_str),
                Some("rollDice" | "randomTable" | "repeat" | "bid" | "vote" | "secretPick")
            );
            if let (true, Some(key)) = (makes, o.get("key").and_then(Value::as_str)) {
                out.push(key.into());
            }
            o.values().for_each(|x| results_made(x, out));
        }
        _ => {}
    }
}

/// Swap uses of numbers no step makes for plain ones, so the ability is valid.
fn only_results(v: &mut Value, made: &[String]) {
    let known = |k: Option<&Value>| {
        k.and_then(Value::as_str)
            .is_some_and(|k| made.iter().any(|m| m == k))
    };
    match v {
        Value::Array(list) => list.iter_mut().for_each(|x| only_results(x, made)),
        Value::Object(o) => {
            if o.contains_key("$result") && !known(o.get("$result")) {
                *v = json!(2);
            } else if o.get("type") == Some(&json!("result")) && !known(o.get("key")) {
                *v = json!({"type": "turnOf", "owner": "self"});
            } else {
                o.values_mut().for_each(|x| only_results(x, made));
            }
        }
        _ => {}
    }
}

fn env(name: &str, or: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(or)
}

/// Run `play` for many seeds at once and report every kind of problem.
fn hunt(matches: u64, play: impl Fn(&World, u64) -> Result<usize, String> + Sync) {
    let matches = env("SOAK_MATCHES", matches);
    let first = env("SOAK_SEED", 1);
    // Says which matches start and end, to find one that never does.
    let trace = std::env::var("SOAK_TRACE").is_ok();
    let (started, seconds) = (std::time::Instant::now(), env("SOAK_SECONDS", 600));
    let w = World::new();
    let next = std::sync::atomic::AtomicU64::new(first);
    let bad = std::sync::Mutex::new(BTreeMap::<String, (u64, String, usize)>::new());
    let total = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= first + matches || started.elapsed().as_secs() > seconds {
                    break;
                }
                if trace {
                    println!("start {seed}");
                }
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| play(&w, seed)));
                if trace {
                    println!("end {seed}");
                }
                let e = match out {
                    Ok(Ok(n)) => {
                        total.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
                        continue;
                    }
                    Ok(Err(e)) => e,
                    Err(p) => format!(
                        "crash: {}",
                        p.downcast_ref::<String>()
                            .cloned()
                            .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                            .unwrap_or_default()
                    ),
                };
                // Group problems by their words, without numbers.
                let key: String = e
                    .rsplit("}: ")
                    .next()
                    .unwrap_or(&e)
                    .chars()
                    .filter(|c| !c.is_ascii_digit())
                    .take(90)
                    .collect();
                println!("[seed {seed}] {e}");
                let mut b = bad.lock().unwrap();
                b.entry(key).or_insert((seed, e, 0)).2 += 1;
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    println!(
        "{matches} matches, {} commands, {} kinds of problem",
        total.load(std::sync::atomic::Ordering::Relaxed),
        bad.len()
    );
    let report: Vec<String> = bad
        .values()
        .map(|(seed, e, n)| format!("[{n}x, seed {seed}] {e}"))
        .collect();
    assert!(report.is_empty(), "{}", report.join("\n"));
}

#[test]
fn random_matches_hold_together() {
    let max = env("SOAK_COMMANDS", 120) as usize;
    hunt(24, |w, seed| soak_match(w, seed, max));
}

/// Two computer players on the demo decks, with random rule switches and,
/// in every other match, random abilities.
fn computer_match(w: &World, seed: u64, max: usize) -> Result<usize, String> {
    let mut r = R(seed.wrapping_mul(0x2000_0003));
    let mut def = w.game(&mut r);
    if seed.is_multiple_of(2) {
        // The plain demo cards, on the changed rules.
        def.cards = w.def.cards.clone();
        def.card_abilities = w.def.card_abilities.clone();
        def.keywords = w.def.keywords.clone();
    }
    let def = Arc::new(def);
    let decks = demo::decks();
    let (players, sitting) = table(w, &def, &mut r);
    let two: Vec<usize> = (0..players as u64)
        .map(|p| (seed / 2 + p * (1 + seed / 20)) as usize % decks.len())
        .collect();
    let extra = |r: &mut R| -> Vec<String> { (0..6).map(|_| r.pick(&w.cards).clone()).collect() };
    let setup = MatchSetup {
        board: None,
        format: None,
        seed,
        decks: two.iter().map(|d| decks[*d].card_ids()).collect(),
        first_player: None,
        developer_mode: false,
        seats: sitting,
        always_ask: false,
        leaders: two.iter().map(|d| decks[*d].leader_id.clone()).collect(),
        secondary: if def.rules.deck.secondary.is_some() {
            two.iter().map(|_| extra(&mut r)).collect()
        } else {
            vec![]
        },
        background: Default::default(),
    };
    let mut g = Game::new(def.clone(), setup).map_err(|e| format!("start: {e}"))?;
    // With the bosses of this match in it.
    let def = g.def_arc();
    let decks = g.record().setup.decks.clone();
    let ais: Vec<AiPlayer> = (0..two.len())
        .map(|p| {
            let level = if r.chance(70) {
                AiLevel::Normal
            } else {
                AiLevel::Easy
            };
            AiPlayer::new(&def, p, level, &decks).hurried()
        })
        .collect();
    let (mut turn, mut in_turn) = (0, 0);
    for n in 0..max {
        let s = g.state();
        if s.status != Status::Playing {
            return Ok(n);
        }
        if s.turn != turn {
            (turn, in_turn) = (s.turn, 0);
        }
        in_turn += 1;
        // Random abilities can make endless loops worth taking (a real
        // match stops the computer then); the demo cards can't.
        if in_turn > 150 && seed % 2 == 1 {
            return Ok(n);
        }
        if in_turn > 150 {
            return Err(format!(
                "command {n}: the computer keeps acting on turn {turn}"
            ));
        }
        let ai = ais
            .iter()
            .find(|a| a.to_act(s))
            .ok_or_else(|| format!("command {n}: nobody has to act"))?;
        let t = std::time::Instant::now();
        let mv = ai
            .choose(&g)
            .ok_or_else(|| format!("command {n}: the computer has no move"))?;
        if t.elapsed().as_secs() > 60 {
            return Err(format!("command {n}: thinking took {:?}", t.elapsed()));
        }
        g.apply(ai.player, mv.command.clone()).map_err(|e| {
            if std::env::var("SOAK_LOG").is_ok() {
                let v = g.view(Viewer::Player(ai.player)).unwrap();
                for l in v.log.iter().rev().take(40).rev() {
                    println!("  {} | {:?}", l.text, l.event);
                }
            }
            format!(
                "command {n}: the computer's {:?} ({}) was refused: {e}",
                mv.command, mv.reason
            )
        })?;
        check_state(&def, g.state()).map_err(|e| format!("command {n} {:?}: {e}", mv.command))?;
    }
    if env("SOAK_UNFINISHED", 0) == 1 {
        return Err(format!("still going after {max} commands"));
    }
    Ok(max)
}

#[test]
fn computer_matches_hold_together() {
    let max = env("SOAK_COMMANDS", 60) as usize;
    hunt(4, |w, seed| computer_match(w, seed, max));
}
