//! Tauri commands for shared abilities and the other rules tools.

use crate::commands::registry;
use crate::state::AppState;
use cardforge_core::engine::advice;
use cardforge_core::engine::try_ability::{self, AbilityTrial, TryAbility};
use cardforge_core::engine::tryout::{self, ScriptProblem, ScriptTrial, TryScript};
use cardforge_core::engine::{GameDef, Script};
use cardforge_core::extensions::authoring::{self, EffectDraft, Places, SaveEffect};
use cardforge_core::extensions::starters::{self, Starter};
use cardforge_core::extensions::{EffectManifest, EffectSource};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::auto_text::{self, NewText};
use cardforge_core::setup::linked::{self, SharedChange, SharedUse};
use cardforge_core::setup::model::Ability;
use cardforge_core::setup::model::Card;
use cardforge_core::setup::refs::State as SetupState;
use cardforge_core::CoreError;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

/// Create a shared ability, or change it on every card that uses it.
#[tauri::command]
pub fn save_shared_ability(state: State<'_, AppState>, ability: Ability) -> Cmd<SharedChange> {
    state.change("Save shared ability", "", |p| linked::save(p, &ability))
}

/// Stop sharing an ability; its users keep their own copies.
#[tauri::command]
pub fn delete_shared_ability(state: State<'_, AppState>, id: String) -> Cmd<SharedChange> {
    state.change("Delete shared ability", "", |p| linked::delete(p, &id))
}

/// The cards whose rules text follows their abilities.
#[tauri::command]
pub fn auto_text_cards(state: State<'_, AppState>) -> Cmd<Vec<Card>> {
    state.with_project(|p| auto_text::cards(p))
}

/// Store the texts that came out different. They are undone together with the
/// change that made them so.
#[tauri::command]
pub fn save_auto_texts(state: State<'_, AppState>, texts: Vec<NewText>) -> Cmd<usize> {
    state.with_project(|p| p.db().follow(|| auto_text::save(p, &texts)))
}

/// What is probably wrong with the game's abilities; with a draft, with the
/// card being edited.
#[tauri::command]
pub async fn check_abilities(
    state: State<'_, AppState>,
    draft: Option<advice::Draft>,
) -> Cmd<Vec<advice::Finding>> {
    let game = state.with_project(|p| SetupState::load(&p.db().conn()))?;
    Ok(advice::check(game, draft))
}

/// Run an ability of the card being edited on a pretend board.
#[tauri::command]
pub async fn try_ability(state: State<'_, AppState>, ask: TryAbility) -> Cmd<AbilityTrial> {
    let scripts = registry(&state)?;
    let game = state.with_project(|p| SetupState::load(&p.db().conn()))?;
    tauri::async_runtime::spawn_blocking(move || {
        try_ability::try_ability(game, &scripts, ask)
            .map_err(|e| CoreError::Validation(e.to_string()))
    })
    .await
    .map_err(|e| CoreError::Other(e.to_string()))?
}

#[tauri::command]
pub fn shared_ability_uses(state: State<'_, AppState>) -> Cmd<HashMap<String, Vec<SharedUse>>> {
    state.with_project(|p| linked::uses(p))
}

// -------------------------------------------------------------- Lua editor

fn places(state: &AppState) -> Places {
    Places {
        custom: state.config().custom_effects_directory.clone(),
        project: state.project().as_ref().map(|p| p.root().join("effects")),
    }
}

fn definition(state: &AppState) -> Cmd<GameDef> {
    let reg = registry(state)?;
    state.with_project(|p| {
        let setup = SetupState::load(&p.db().conn())?;
        GameDef::from_state(&setup)
            .map(|d| d.with_scripts(&reg))
            .map_err(|e| CoreError::Validation(e.to_string()))
    })
}

/// Effects to start from, with this project's fields and resources in them.
#[tauri::command]
pub fn effect_starters(state: State<'_, AppState>) -> Cmd<Vec<Starter>> {
    Ok(starters::starters(definition(&state).ok().as_ref()))
}

#[tauri::command]
pub fn open_effect(state: State<'_, AppState>, folder: PathBuf) -> Cmd<EffectDraft> {
    let sandbox = Sandbox::new(Limits::default())?;
    authoring::open(&places(&state), &registry(&state)?, &folder, &sandbox)
}

/// An earlier version's details and code. Changes nothing.
#[tauri::command]
pub fn read_earlier_effect(
    state: State<'_, AppState>,
    folder: PathBuf,
    id: String,
) -> Cmd<(Value, String)> {
    authoring::read_earlier(&places(&state), &folder, &id)
}

/// Check unsaved work.
#[tauri::command]
pub fn check_effect(manifest: Value, code: String) -> Cmd<Vec<ScriptProblem>> {
    let sandbox = Sandbox::new(Limits::default())?;
    Ok(authoring::check(
        &manifest,
        &code,
        EffectSource::Custom,
        &sandbox,
    ))
}

#[tauri::command]
pub fn save_effect(state: State<'_, AppState>, effect: SaveEffect) -> Cmd<EffectDraft> {
    let places = places(&state);
    let in_project = effect.in_project
        || effect
            .folder
            .as_ref()
            .is_some_and(|f| f.parent().map(PathBuf::from) == places.project);
    if in_project {
        state.with_project(|p| {
            if p.is_read_only() {
                return Err(CoreError::Validation(
                    "this project is open for reading only".into(),
                ));
            }
            Ok(())
        })?;
    }
    let sandbox = Sandbox::new(Limits::default())?;
    let folder = authoring::save(&places, &registry(&state)?, &effect, &sandbox)?;
    authoring::open(&places, &registry(&state)?, &folder, &sandbox)
}

/// Run unsaved work on a pretend board made from the project's cards.
#[tauri::command]
pub async fn try_effect(
    state: State<'_, AppState>,
    manifest: Value,
    code: String,
    ask: TryScript,
) -> Cmd<ScriptTrial> {
    let m: EffectManifest = serde_json::from_value(manifest)
        .map_err(|e| CoreError::Validation(format!("details: {e}")))?;
    let def = definition(&state)?;
    // Up to ten runs of a slow script: off the main thread.
    tauri::async_runtime::spawn_blocking(move || {
        tryout::try_script(def, Script::from_manifest(&m, code), &ask)
            .map_err(|e| CoreError::Validation(e.to_string()))
    })
    .await
    .map_err(|e| CoreError::Other(e.to_string()))?
}
