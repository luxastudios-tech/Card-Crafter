//! What makes a scenario a tutorial: the steps the player is led through
//! and what the opponents do meanwhile. Moves name cards by card, not by
//! their number in one match, so they can be written by hand and still fit
//! after the board changes. `crate::engine::tutorial` plays them.

use crate::engine::Space;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAX_STEPS: usize = 400;
const MAX_SCRIPT: usize = 2_000;
const MAX_TEXT: usize = 1_000;
const MAX_PLAYERS: usize = 8;

/// The tutorial part of a scenario. Player 1 is the one who learns.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TutorialData {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<TutorialStep>,
    /// What the opponents do. When nothing is left for a turn, they play
    /// normally.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub script: Vec<ScriptedMove>,
    /// Said after the last step.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ending: String,
    /// Written by an export: the tutorial's place among the others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TutorialStep {
    pub text: String,
    /// What the message points at; none: whatever the move uses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<TutorialPoint>,
    /// The move that ends the step; none: the player presses Next.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<TutorialMove>,
    /// The player may do anything until then, not only what is asked.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub free: bool,
    /// A message to read before the opponent goes on, instead of when the
    /// player has to act again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub early: bool,
}

/// One move of an opponent, in the turn it belongs to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScriptedMove {
    pub turn: u32,
    #[serde(default = "second", skip_serializing_if = "is_second")]
    pub player: usize,
    pub action: TutorialMove,
}

fn second() -> usize {
    1
}

fn is_second(p: &usize) -> bool {
    *p == 1
}

fn no(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TutorialMove {
    Play {
        card_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        zone: Option<String>,
        /// The space of the board it goes to. Missing: any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        space: Option<Space>,
        /// The card it goes on top of.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        onto: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<i64>,
        #[serde(default, skip_serializing_if = "no")]
        face_down: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        payment: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pool_payment: BTreeMap<String, i64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        materials: Vec<String>,
    },
    Activate {
        card_id: String,
        ability: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<i64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        payment: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pool_payment: BTreeMap<String, i64>,
    },
    /// Answer a question. Without picks, any answer will do.
    Choose {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        picks: Option<Vec<TutorialPick>>,
    },
    NextPhase,
    EndTurn,
    Pass,
    Draw,
    Reveal {
        card_id: String,
    },
    Discard {
        card_id: String,
    },
    /// Buy a card for sale in a market.
    Buy {
        card_id: String,
    },
    /// Combat system: attack with a card. Without a target, any will do.
    Attack {
        card_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<TutorialPick>,
    },
    /// Combat system: the card stays out of the attack after all.
    StayBack {
        card_id: String,
    },
    /// Combat system: block an attacking card (without one, any). `none`:
    /// the card does not block after all.
    Block {
        card_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attacker: Option<String>,
        #[serde(default, skip_serializing_if = "no")]
        none: bool,
    },
    SplitDamage {
        card_id: String,
        amounts: Vec<i64>,
    },
    /// Combat system: attack with what was picked, or done blocking.
    FightOn,
    /// Teams that share a turn: let a teammate act.
    HandOver {
        player: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TutorialPick {
    /// A card, and who controls it.
    Card {
        card_id: String,
        player: usize,
    },
    Player {
        player: usize,
    },
    /// The answer with this place in the list ("you may", "choose one").
    Answer {
        index: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TutorialPoint {
    Card {
        card_id: String,
        player: usize,
    },
    Zone {
        zone: String,
        player: usize,
    },
    /// A player's name and amounts.
    Player {
        player: usize,
    },
    Button {
        button: TutorialButton,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TutorialButton {
    NextPhase,
    EndTurn,
    Pass,
    Draw,
    /// The button that sends the attack or ends blocking.
    FightOn,
}

impl TutorialData {
    pub fn moves(&self) -> impl Iterator<Item = &TutorialMove> {
        self.steps
            .iter()
            .filter_map(|s| s.wait.as_ref())
            .chain(self.script.iter().map(|s| &s.action))
    }

    /// Zones the steps name.
    pub fn zones(&self) -> Vec<&String> {
        let pointed = self.steps.iter().filter_map(|s| match &s.point {
            Some(TutorialPoint::Zone { zone, .. }) => Some(zone),
            _ => None,
        });
        self.moves()
            .filter_map(|m| match m {
                TutorialMove::Play { zone, .. } => zone.as_ref(),
                _ => None,
            })
            .chain(pointed)
            .collect()
    }
}

/// Check the parts that do not depend on the project.
pub fn validate(t: &TutorialData) -> Result<(), String> {
    if t.steps.len() > MAX_STEPS {
        return Err(format!("a tutorial can have at most {MAX_STEPS} steps"));
    }
    if t.script.len() > MAX_SCRIPT {
        return Err(format!(
            "the opponent's script can have at most {MAX_SCRIPT} moves"
        ));
    }
    let long = |s: &str| s.chars().count() > MAX_TEXT;
    if long(&t.ending) || t.steps.iter().any(|s| long(&s.text)) {
        return Err(format!("a message can be at most {MAX_TEXT} characters"));
    }
    if t.script
        .iter()
        .any(|m| m.player == 0 || m.player >= MAX_PLAYERS)
    {
        return Err("the script is for the opponents of Player 1".into());
    }
    Ok(())
}
