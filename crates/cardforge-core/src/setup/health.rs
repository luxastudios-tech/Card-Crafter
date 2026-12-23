//! What needs attention in a project: cards that would not save as they are,
//! decks that break their rules and artwork files that are gone. Only reads.

use super::cards;
use super::refs::State;
use crate::error::CoreResult;
use crate::project::Project;
use crate::{assets, decks};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trouble {
    pub id: String,
    pub name: String,
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    /// Cards that no longer fit the game setup, such as one without a value
    /// for a field that became required.
    pub cards: Vec<Trouble>,
    pub decks: Vec<Trouble>,
    /// Files of the project's assets that are not on disk any more.
    pub missing_files: Vec<String>,
}

pub fn check(project: &Project) -> CoreResult<Health> {
    let state = State::load(&project.db().conn())?;
    let mut health = Health::default();
    for c in state.cards.iter().filter(|c| c.deleted_at.is_none()) {
        let problems = match state.card_type(&c.card_type_id) {
            Some(ty) => cards::check_values(&state, ty, &c.values, false)
                .err()
                .unwrap_or_default(),
            None => vec!["its card type no longer exists".into()],
        };
        if !problems.is_empty() {
            health.cards.push(Trouble {
                id: c.id.clone(),
                name: c.name.clone(),
                problems,
            });
        }
    }
    for d in decks::list(project.db())? {
        let report = decks::check_deck(project, &d.id)?;
        if !report.valid {
            health.decks.push(Trouble {
                id: d.id,
                name: d.name,
                problems: report.problems.into_iter().map(|p| p.message).collect(),
            });
        }
    }
    health.missing_files = assets::scan(project, false)?
        .missing
        .into_iter()
        .map(|a| a.relative_path)
        .collect();
    Ok(health)
}
