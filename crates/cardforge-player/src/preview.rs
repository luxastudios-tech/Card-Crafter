//! The Player opened from Homebrew to try a game ("Try as a player"): the
//! day and what the player owns can be changed. Every command refuses in a
//! Player that was opened any other way.

use crate::state::PlayerState;
use cardforge_core::preview::{Persona, Start, START_VAR};
use cardforge_core::setup::dates::{day_text, parse_day, pretend, today};
use cardforge_core::CoreError;
use serde::Serialize;
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

/// How Homebrew asked for this preview; none in a normal Player.
fn start() -> Option<Start> {
    serde_json::from_str(&std::env::var(START_VAR).ok()?).ok()
}

/// Called before anything looks at the clock.
pub fn begin() {
    if let Some(day) = start().and_then(|s| parse_day(&s.day)) {
        pretend(Some(day));
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    persona: Persona,
    day: String,
    /// Days between the real today and `day`.
    ahead: i64,
}

fn now(persona: Persona) -> Preview {
    let day = today();
    Preview {
        persona,
        day: day_text(day),
        ahead: pretend(Some(day)),
    }
}

/// Part of what the Player tells its screens at the start.
pub fn info() -> Option<Preview> {
    start().map(|s| now(s.persona))
}

/// Go to a day (empty: the real one), or become another player.
#[tauri::command]
pub fn preview_set(
    state: State<'_, PlayerState>,
    day: Option<String>,
    persona: Option<Persona>,
) -> Cmd<Preview> {
    let began = start().ok_or_else(|| CoreError::Validation("this is not a preview".into()))?;
    if let Some(day) = &day {
        let start = Start {
            day: day.clone(),
            ..Default::default()
        };
        start.check()?;
        pretend(parse_day(day));
    }
    // A match belongs to the player who was.
    *state.table() = None;
    *state.theater() = None;
    if let Some(p) = persona {
        state.with_game(|game, project| state.library.become_player(game, project, p))?;
    }
    Ok(now(persona.unwrap_or(began.persona)))
}
