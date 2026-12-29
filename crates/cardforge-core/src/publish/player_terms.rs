//! The terms a creator writes for the players of a game. They are kept in the
//! project (`player-terms.json`), travel in the signed `game.json`, and
//! Homebrew Player asks for agreement before the game opens.

use crate::error::{CoreError, CoreResult};
use crate::fsutil::{read_json, write_json_atomic};
use crate::project::Project;
use serde::{Deserialize, Serialize};

pub const FILE: &str = "player-terms.json";
/// Characters; far more than any terms need.
pub const MAX_TEXT: usize = 60_000;

/// What the sample leaves for the creator to fill in.
const BLANKS: [&str; 3] = [
    "[YOUR NAME OR COMPANY]",
    "[YOUR EMAIL ADDRESS]",
    "[YOUR STATE OR COUNTRY]",
];
const SAMPLE: &str = include_str!("player_terms_sample.txt");

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerTerms {
    pub text: String,
}

/// What goes into the sample.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SampleFor {
    pub game: String,
    pub name: String,
    pub contact: String,
    pub law: String,
}

pub fn load(project: &Project) -> CoreResult<PlayerTerms> {
    let p = project.root().join(FILE);
    if p.exists() {
        read_json(&p)
    } else {
        Ok(PlayerTerms::default())
    }
}

pub fn save(project: &Project, text: &str) -> CoreResult<PlayerTerms> {
    project.ensure_writable()?;
    let text = crate::terms::plain(text).trim().to_string();
    check_text(&text).map_err(CoreError::Validation)?;
    let t = PlayerTerms { text };
    write_json_atomic(&project.root().join(FILE), &t)?;
    Ok(t)
}

/// What no terms may be, in a project or in a published game.
pub(crate) fn check_text(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_TEXT {
        return Err(format!(
            "the terms for players are longer than {MAX_TEXT} characters"
        ));
    }
    if (text.chars()).any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
        return Err("the terms for players contain characters that cannot be shown".into());
    }
    Ok(())
}

/// Why a game cannot be published with these terms.
pub fn problem(t: &PlayerTerms) -> Option<String> {
    if t.text.trim().is_empty() {
        return Some(
            "the game has no terms for its players yet; write them under Player terms".into(),
        );
    }
    let left: Vec<&str> = (BLANKS.into_iter())
        .filter(|b| t.text.contains(b))
        .collect();
    (!left.is_empty()).then(|| {
        format!(
            "your terms for players still say {}; fill that in under Player terms",
            left.join(" and ")
        )
    })
}

/// Sample terms to start from.
pub fn sample(f: &SampleFor) -> String {
    let or = |v: &str, blank: &str| match v.split_whitespace().collect::<Vec<_>>().join(" ") {
        s if s.is_empty() => blank.to_string(),
        s => s,
    };
    crate::terms::plain(SAMPLE)
        .trim()
        .replace("{game}", &or(&f.game, "this game"))
        .replace("{name}", &or(&f.name, BLANKS[0]))
        .replace("{contact}", &or(&f.contact, BLANKS[1]))
        .replace("{law}", &or(&f.law, BLANKS[2]))
}
