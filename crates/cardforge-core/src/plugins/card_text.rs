//! The feature `text.toAbilities`: a plugin reads the rules text of a card
//! and says which abilities it describes. What comes back is checked like
//! anything a creator writes, and only becomes part of a card when the
//! creator says so.

use super::host::Host;
use super::manifest::Access;
use super::refuse;
use crate::effects::{validate_abilities, AbilityHome};
use crate::error::CoreResult;
use crate::setup::model::Ability;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub const FEATURE: &str = "text.toAbilities";
/// Slow computers may take a while, above all the first time.
const LIMIT: Duration = Duration::from_secs(10 * 60);
const MAX_TEXT: usize = 2000;

/// What a plugin is told. `game` is the part of the setup it needs, as the
/// editor has it (`docs/plugins.md`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ask {
    pub text: String,
    #[serde(default)]
    pub card_name: String,
    #[serde(default)]
    pub card_type: String,
    pub game: Value,
}

/// A part of the text and what became of it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ability: Option<Ability>,
    /// Why there is no ability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Nothing to do here: flavor text, or only a keyword.
    #[serde(default)]
    pub skipped: bool,
    /// What the creator should look at.
    #[serde(default)]
    pub notes: Vec<String>,
}

pub fn read(
    host: &Host,
    ask: &Ask,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Value),
) -> CoreResult<Vec<Part>> {
    if ask.text.chars().count() > MAX_TEXT {
        return Err(refuse(format!(
            "the text is longer than {MAX_TEXT} characters"
        )));
    }
    let answer = host.ask(
        FEATURE,
        &[Access::Setup, Access::Cards],
        json!(ask),
        LIMIT,
        cancel,
        progress,
    )?;
    parts(answer)
}

/// Take nothing on trust: an ability Homebrew would not save becomes a
/// problem in words.
fn parts(answer: Value) -> CoreResult<Vec<Part>> {
    let list = answer["parts"]
        .as_array()
        .ok_or_else(|| refuse("the plugin's answer made no sense"))?;
    Ok(list
        .iter()
        .map(|p| {
            let mut raw = p.clone();
            let ability = raw["ability"].take();
            let mut part: Part = serde_json::from_value(raw).unwrap_or(Part {
                text: String::new(),
                ability: None,
                problem: None,
                skipped: false,
                notes: vec![],
            });
            if !ability.is_null() {
                match checked(ability) {
                    Ok(a) => part.ability = Some(a),
                    Err(e) => {
                        part.problem = Some(format!("The assistant's ability does not work: {e}."))
                    }
                }
            }
            part
        })
        .collect())
}

fn checked(mut v: Value) -> Result<Ability, String> {
    v["id"] = json!(uuid::Uuid::new_v4().to_string());
    let a: Ability = serde_json::from_value(v).map_err(|e| e.to_string())?;
    validate_abilities(std::slice::from_ref(&a), AbilityHome::Card)?;
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_checked() {
        let good = json!({"abilityVersion": 1, "name": "", "trigger": {"event": "played", "source": {"who": "this"}},
            "steps": [{"do": "effect", "effect": "cardforge.draw", "target": "controller", "params": {"count": 1}}]});
        let mut bad = good.clone();
        bad["steps"][0]["target"] = json!("nobody");
        let list = parts(json!({"parts": [
            {"text": "Draw a card.", "ability": good, "notes": ["Look."]},
            {"text": "Draw.", "ability": bad},
            {"text": "Flip.", "problem": "No."},
        ]}))
        .unwrap();
        let a = list[0].ability.as_ref().unwrap();
        assert!(!a.id.is_empty() && list[0].problem.is_none());
        assert!(list[1].ability.is_none() && list[1].problem.is_some());
        assert_eq!(list[2].problem.as_deref(), Some("No."));
        assert!(parts(json!("hello")).is_err());
    }
}
