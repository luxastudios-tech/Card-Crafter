//! Commands of CardForge Player. Library commands are the Player's own; the
//! game table, cards, setup and decks use the same names and shapes as
//! CardForge's, so the shared table and deck screens work unchanged.

use crate::state::{OpenGame, PlayerState};
use cardforge_core::agreements::Agreement;
use cardforge_core::decks::{DeckEntry, DeckInput, DeckReport};
use cardforge_core::engine::ai::AiLevel;
use cardforge_core::engine::bench::{Bench, BenchSetup, BenchView};
use cardforge_core::engine::theater::TheaterInfo;
use cardforge_core::engine::{Command, Viewer};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::feedback;
use cardforge_core::limited::{LimitedMode, LimitedView};
use cardforge_core::player::{
    InstallCheck, InstalledGame, MatchReward, PackOpening, PackStatus, PlayerDeck,
    PlayerDeckImport, PlayerProfile, PlayerPuzzle, PlayerTutorials,
};
use cardforge_core::project::Project;
use cardforge_core::replays::{KeptReplay, ReplaySource};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::{self, cards, SetupSnapshot};
use cardforge_core::terms::Terms;
use cardforge_core::{assets, CoreError, CoreResult};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{Manager, State};

pub(crate) type Cmd<T> = Result<T, CoreError>;

pub(crate) fn sandbox() -> CoreResult<Sandbox> {
    Sandbox::new(Limits::default())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerInfo {
    version: &'static str,
    data_dir: PathBuf,
    log_dir: PathBuf,
    /// A standalone export's own game, if this copy of the Player carries one.
    bundled_game: Option<PathBuf>,
    /// Opened by Homebrew to try a game.
    preview: Option<crate::preview::Preview>,
}

#[tauri::command]
pub fn player_info(state: State<'_, PlayerState>) -> PlayerInfo {
    PlayerInfo {
        version: env!("CARGO_PKG_VERSION"),
        data_dir: state.data_dir.clone(),
        log_dir: state.log_dir.clone(),
        bundled_game: state
            .exe_dir
            .as_deref()
            .and_then(cardforge_core::player::bundled_game),
        preview: crate::preview::info(),
    }
}

#[tauri::command]
pub fn log_frontend_error(message: String, stack: Option<String>) {
    // The page decides what it sends; keep one report from flooding the log.
    let message = cardforge_core::fsutil::clip(&message, 2_000);
    let stack = cardforge_core::fsutil::clip(&stack.unwrap_or_default(), 8_000);
    tracing::error!(%message, stack, "frontend error");
}

// -------------------------------------------------------------------- terms

/// A text to agree to, and whether that was done.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TermsView {
    #[serde(flatten)]
    terms: Terms,
    text_sha256: String,
    agreement: Option<Agreement>,
    /// The record of agreements is not as the Player wrote it.
    record_changed: bool,
}

/// Our terms, or those of a game (`None` when its creator wrote none).
fn terms(state: &PlayerState, game: Option<&str>) -> CoreResult<Option<Terms>> {
    match game {
        None => Ok(Some(Terms::player())),
        Some(id) => state.library.terms(id),
    }
}

#[tauri::command]
pub fn terms_of_use(state: State<'_, PlayerState>, game: Option<String>) -> Cmd<Option<TermsView>> {
    Ok(terms(&state, game.as_deref())?.map(|terms| TermsView {
        text_sha256: terms.text_sha256(),
        agreement: state.agreements.current(&terms),
        record_changed: state.agreements.changed(),
        terms,
    }))
}

#[tauri::command]
pub fn agree_to_terms(
    state: State<'_, PlayerState>,
    game: Option<String>,
    text_sha256: String,
) -> Cmd<Agreement> {
    let t = terms(&state, game.as_deref())?
        .ok_or_else(|| CoreError::Validation("this game has no terms of its own".into()))?;
    let version = env!("CARGO_PKG_VERSION");
    let a = state.agreements.agree(&t, &text_sha256, version)?;
    tracing::info!(document = %a.document, version = %a.version, "terms agreed to");
    Ok(a)
}

// ------------------------------------------------------------------ library

#[tauri::command]
pub fn library_games(state: State<'_, PlayerState>) -> Cmd<Vec<InstalledGame>> {
    state.library.list()
}

/// What installing this file would do; changes nothing.
#[tauri::command]
pub fn check_game_file(state: State<'_, PlayerState>, path: PathBuf) -> Cmd<InstallCheck> {
    state.library.check(&path)
}

#[tauri::command]
pub fn install_game_file(state: State<'_, PlayerState>, path: PathBuf) -> Cmd<InstalledGame> {
    state.require_terms()?;
    // An update replaces the game's folder, so the game must not be open.
    let id = cardforge_core::publish::game::read(&path)?.manifest.id;
    close_if_open(&state, &id);
    let g = state.library.install(&path, &sandbox()?)?;
    tracing::info!(id = %g.id, version = %g.version, "game installed");
    Ok(g)
}

#[tauri::command]
pub fn remove_game(state: State<'_, PlayerState>, id: String) -> Cmd<()> {
    close_if_open(&state, &id);
    state.library.remove(&id)
}

pub(crate) fn close_if_open(state: &PlayerState, id: &str) {
    let mut g = state.game();
    if g.as_ref().is_some_and(|g| g.id == id) {
        *state.table() = None;
        *state.theater() = None;
        *g = None;
    }
}

/// The cover as a data URL (or none).
#[tauri::command]
pub fn game_cover(state: State<'_, PlayerState>, id: String) -> Cmd<Option<String>> {
    let Some(p) = state.library.cover_path(&id)? else {
        return Ok(None);
    };
    let bytes = std::fs::read(&p).map_err(|e| CoreError::io(&p, e))?;
    let mime = match p.extension().and_then(|x| x.to_str()) {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    use base64::Engine;
    Ok(Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedGame {
    game: InstalledGame,
    /// Matches the shape the shared screens read (`summary.id`).
    summary: Summary,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    id: String,
    name: String,
}

fn opened(state: &PlayerState) -> Cmd<Option<OpenedGame>> {
    let g = state.game();
    let Some(g) = g.as_ref() else { return Ok(None) };
    let game = state.library.get(&g.id)?;
    Ok(Some(OpenedGame {
        summary: Summary {
            id: g.project.summary().id,
            name: game.name.clone(),
        },
        game,
    }))
}

#[tauri::command]
pub fn open_game(
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
    id: String,
) -> Cmd<OpenedGame> {
    state.require_terms()?;
    state.require_game_terms(&id)?;
    {
        let mut g = state.game();
        if g.as_ref().map(|g| g.id.as_str()) != Some(id.as_str()) {
            *state.table() = None;
            *state.theater() = None;
            *g = None;
            // Games installed long ago have ids of their own; online play
            // needs the ones every computer has. Playing alone does not.
            match state.library.share_ids(&id, &sandbox()?) {
                Ok(true) => tracing::info!(%id, "the game's ids are now the shared ones"),
                Ok(false) => {}
                Err(e) => tracing::warn!(%id, error = %e, "the game keeps ids of its own"),
            }
            let project = state.library.open(&id)?;
            *g = Some(OpenGame { id, project });
        }
    }
    let o = opened(&state)?.ok_or_else(|| CoreError::NotFound("game".into()))?;
    crate::updates::apply(&state, &o.game.id);
    tracing::info!(id = %o.game.id, version = %o.game.version, "game opened");
    // The window carries the game's name, which matters most for a standalone export.
    let _ = window.set_title(&o.game.name);
    Ok(o)
}

#[tauri::command]
pub fn current_game(state: State<'_, PlayerState>) -> Cmd<Option<OpenedGame>> {
    opened(&state)
}

#[tauri::command]
pub fn close_game(window: tauri::WebviewWindow, state: State<'_, PlayerState>) {
    crate::online::leave_soon(window.app_handle());
    *state.table() = None;
    *state.theater() = None;
    *state.game() = None;
    let _ = window.set_title("Homebrew Player");
}

// ---------------------------------------------------- the open game's data

#[tauri::command]
pub fn get_setup(state: State<'_, PlayerState>) -> Cmd<SetupSnapshot> {
    state.with_game(|_, p| setup::snapshot(p.db()))
}

/// Opens a pop-up's web page in the player's own browser. The page names the
/// pop-up, never an address, so only what the game was published with opens.
#[tauri::command]
pub fn open_popup_link(
    app: tauri::AppHandle,
    state: State<'_, PlayerState>,
    popup: String,
) -> Cmd<()> {
    use tauri_plugin_opener::OpenerExt;
    let rules = state.with_game(|_, p| setup::get_rules(p.db()))?;
    let link = (rules.front_end.popups.link_of(&popup)).map_err(CoreError::Other)?;
    (app.opener().open_url(link, None::<&str>))
        .map_err(|e| CoreError::Other(format!("could not open the web page: {e}")))
}

#[tauri::command]
pub fn list_cards(
    state: State<'_, PlayerState>,
    query: cards::CardQuery,
) -> Cmd<Vec<setup::model::Card>> {
    state.with_game(|_, p| cards::list(p.db(), &query))
}

#[tauri::command]
pub fn list_assets(state: State<'_, PlayerState>) -> Cmd<Vec<assets::Asset>> {
    state.with_game(|_, p| assets::list(p))
}

#[tauri::command]
pub fn asset_data_url(state: State<'_, PlayerState>, id: String) -> Cmd<String> {
    state.with_game(|_, p| cardforge_core::images::asset_data_url(p, &id))
}

#[tauri::command]
pub fn write_png(
    dest_file: PathBuf,
    data: String,
    overwrite: bool,
    dpi: Option<u32>,
) -> Cmd<PathBuf> {
    cardforge_core::images::write_png_at(&dest_file, &data, overwrite, dpi)?;
    Ok(dest_file)
}

#[tauri::command]
pub fn export_deck(state: State<'_, PlayerState>, id: String, dest_file: PathBuf) -> Cmd<PathBuf> {
    let file = state.with_game(|game, p| state.library.export_deck(game, p, &id))?;
    cardforge_core::decks::write_file(&file, &dest_file)?;
    Ok(dest_file)
}

#[tauri::command]
pub fn import_deck(state: State<'_, PlayerState>, file: PathBuf) -> Cmd<PlayerDeckImport> {
    let f = cardforge_core::decks::read_file(&file)?;
    state.with_game(|game, p| state.library.import_deck(game, p, &f))
}

#[tauri::command]
pub fn list_decks(state: State<'_, PlayerState>) -> Cmd<Vec<PlayerDeck>> {
    state.with_game(|id, p| state.library.decks(id, p))
}

/// Decks only the computer opponents have.
#[tauri::command]
pub fn rival_decks(state: State<'_, PlayerState>) -> Cmd<Vec<PlayerDeck>> {
    state.with_game(|id, p| state.library.rival_decks(id, p))
}

#[tauri::command]
pub fn check_deck(state: State<'_, PlayerState>, id: String) -> Cmd<DeckReport> {
    state.with_game(|game, p| state.library.check_deck(game, p, &id))
}

/// Suggest cards that finish a deck, from the cards the player may use.
#[tauri::command]
pub fn finish_deck(
    state: State<'_, PlayerState>,
    request: cardforge_core::decks::finish::FinishRequest,
) -> Cmd<cardforge_core::decks::finish::FinishPlan> {
    state.with_game(|game, p| state.library.finish_deck(game, p, &request))
}

#[tauri::command]
pub fn save_deck(state: State<'_, PlayerState>, input: DeckInput) -> Cmd<PlayerDeck> {
    state.with_game(|game, p| state.library.save_deck(game, p, input))
}

/// Save a main deck and the secondary deck built together with it.
#[tauri::command]
pub fn save_deck_pair(
    state: State<'_, PlayerState>,
    primary: DeckInput,
    secondary: DeckInput,
) -> Cmd<(PlayerDeck, PlayerDeck)> {
    state.with_game(|game, p| state.library.save_deck_pair(game, p, primary, secondary))
}

/// Check a deck that is being built.
#[tauri::command]
pub fn check_deck_cards(
    state: State<'_, PlayerState>,
    cards: Vec<DeckEntry>,
    leader_id: Option<String>,
    kind: Option<cardforge_core::decks::DeckKind>,
    format_id: Option<String>,
) -> Cmd<DeckReport> {
    state.with_game(|game, p| {
        state.library.check_cards(
            game,
            p,
            &cards,
            leader_id.as_deref(),
            kind.unwrap_or_default(),
            format_id.as_deref(),
        )
    })
}

#[tauri::command]
pub fn set_deck_prints(
    state: State<'_, PlayerState>,
    id: String,
    card_id: String,
    prints: Option<std::collections::BTreeMap<String, u32>>,
) -> Cmd<PlayerDeck> {
    state.with_game(|game, p| {
        state
            .library
            .set_deck_prints(game, p, &id, &card_id, prints.as_ref())
    })
}

#[tauri::command]
pub fn delete_deck(state: State<'_, PlayerState>, id: String) -> Cmd<()> {
    state.with_game(|game, _| state.library.delete_deck(game, &id))
}

// ------------------------------------------------------------- card packs

#[tauri::command]
pub fn pack_status(state: State<'_, PlayerState>) -> Cmd<PackStatus> {
    state.with_game(|game, p| state.library.pack_status(game, p))
}

/// Buy packs to open later.
#[tauri::command]
pub fn buy_packs(state: State<'_, PlayerState>, pack_id: String, count: u32) -> Cmd<PackStatus> {
    state.with_game(|game, p| state.library.buy_packs(game, p, &pack_id, count))
}

#[tauri::command]
pub fn open_pack(
    state: State<'_, PlayerState>,
    pack_id: String,
    count: Option<u32>,
    pay: Option<cardforge_core::player::PackPayment>,
) -> Cmd<PackOpening> {
    state.with_game(|game, p| {
        state.library.open_packs_paying(
            game,
            p,
            &pack_id,
            count.unwrap_or(1),
            pay.unwrap_or_default(),
        )
    })
}

/// Buy a premade deck from the game's shop.
#[tauri::command]
pub fn buy_deck(
    state: State<'_, PlayerState>,
    deck_id: String,
) -> Cmd<cardforge_core::player::DeckPurchase> {
    state.with_game(|game, p| state.library.buy_deck(game, p, &deck_id))
}

// ------------------------------------------------------- sealed and draft

#[tauri::command]
pub fn limited_event(state: State<'_, PlayerState>) -> Cmd<Option<LimitedView>> {
    state.with_game(|game, p| state.library.limited_event(game, p))
}

#[tauri::command]
pub fn limited_start(state: State<'_, PlayerState>, mode: LimitedMode) -> Cmd<LimitedView> {
    state.with_game(|game, p| state.library.limited_start(game, p, mode))
}

#[tauri::command]
pub fn limited_pick(state: State<'_, PlayerState>, card_id: String) -> Cmd<LimitedView> {
    state.with_game(|game, p| state.library.limited_pick(game, p, &card_id))
}

#[tauri::command]
pub fn limited_save_deck(
    state: State<'_, PlayerState>,
    cards: Vec<DeckEntry>,
    leader_id: Option<String>,
    auto: bool,
) -> Cmd<LimitedView> {
    state.with_game(|game, p| {
        state
            .library
            .limited_save_deck(game, p, cards, leader_id, auto)
    })
}

#[tauri::command]
pub fn limited_end(state: State<'_, PlayerState>) -> Cmd<()> {
    state.with_game(|game, _| state.library.limited_end(game))
}

/// Play the event's deck against one of its rivals. The decks come from the
/// stored event, so the screen cannot bring other cards.
#[tauri::command]
pub fn start_limited_match(
    state: State<'_, PlayerState>,
    rival: usize,
    level: AiLevel,
    player_name: String,
) -> Cmd<BenchView> {
    let setup = state.with_game(|game, p| {
        state
            .library
            .limited_match_setup(game, p, rival, level, &player_name)
    })?;
    start_table(&state, setup)
}

/// Deal a match an event or a tournament set up, or go on with it.
pub(crate) fn start_table(state: &PlayerState, setup: BenchSetup) -> Cmd<BenchView> {
    let reg = registry(state)?;
    let table = state.with_game(|_, p| {
        let t = Bench::start_or_go_on(p, &reg, setup)?;
        save_table(&t, p);
        Ok(t)
    })?;
    let view = table.view(Viewer::Player(0), None)?;
    *state.table() = Some(table);
    Ok(view)
}

// ---------------------------------------------------------------- puzzles

/// The game's puzzles in order, and how far the player is.
#[tauri::command]
pub fn player_puzzles(state: State<'_, PlayerState>) -> Cmd<Vec<PlayerPuzzle>> {
    state.with_game(|game, p| state.library.puzzles(game, p))
}

/// Start a puzzle the player has reached (again).
#[tauri::command]
pub fn start_puzzle(
    state: State<'_, PlayerState>,
    id: String,
    player_name: String,
) -> Cmd<BenchView> {
    let setup =
        state.with_game(|game, p| state.library.puzzle_setup(game, p, &id, &player_name))?;
    let reg = registry(&state)?;
    let table = state.with_game(|_, p| {
        let t = Bench::start_or_go_on(p, &reg, setup)?;
        save_table(&t, p);
        Ok(t)
    })?;
    let view = table.view(Viewer::Player(table.game().state().active_player), None)?;
    *state.table() = Some(table);
    Ok(view)
}

/// Remember the puzzle on the table as solved, once it is.
#[tauri::command]
pub fn puzzle_solved(state: State<'_, PlayerState>) -> Cmd<bool> {
    with_table(&state, |b, p, game| {
        state.library.puzzle_solved(game, p, b.game())
    })
}

// -------------------------------------------------------------- tutorials

/// The game's tutorials, and whether to offer them now.
#[tauri::command]
pub fn player_tutorials(state: State<'_, PlayerState>) -> Cmd<PlayerTutorials> {
    state.with_game(|game, p| state.library.tutorials(game, p))
}

/// The player was asked about the tutorial.
#[tauri::command]
pub fn tutorial_offered(state: State<'_, PlayerState>) -> Cmd<()> {
    state.with_game(|game, _| state.library.tutorial_offered(game))
}

/// Start a tutorial (again).
#[tauri::command]
pub fn start_tutorial(
    state: State<'_, PlayerState>,
    id: String,
    player_name: String,
) -> Cmd<BenchView> {
    let setup = state.with_game(|_, p| state.library.tutorial_setup(p, &id, &player_name))?;
    let reg = registry(&state)?;
    let table = state.with_game(|_, p| {
        let t = Bench::start_or_go_on(p, &reg, setup)?;
        save_table(&t, p);
        Ok(t)
    })?;
    let view = table.view(Viewer::Player(0), None)?;
    *state.table() = Some(table);
    Ok(view)
}

/// Go on after a message of the tutorial.
#[tauri::command]
pub fn tutorial_next(state: State<'_, PlayerState>, viewer: Viewer) -> Cmd<BenchView> {
    with_table(&state, |b, _, _| {
        b.tutorial_next();
        b.view(viewer, None)
    })
}

/// Remember the tutorial on the table as done, once it is.
#[tauri::command]
pub fn tutorial_done(state: State<'_, PlayerState>) -> Cmd<bool> {
    with_table(&state, |b, p, game| state.library.tutorial_done(game, p, b))
}

// ---------------------------------------------------------------- profile

#[tauri::command]
pub fn get_profile(state: State<'_, PlayerState>) -> Cmd<PlayerProfile> {
    state.with_game(|game, p| state.library.profile(game, p))
}

#[tauri::command]
pub fn save_profile(state: State<'_, PlayerState>, profile: PlayerProfile) -> Cmd<PlayerProfile> {
    state.with_game(|game, p| state.library.save_profile(game, p, &profile))
}

/// Close CardForge Player (a front end's Quit button).
#[tauri::command]
pub fn quit_player(app: tauri::AppHandle) {
    app.exit(0);
}

// ---------------------------------------------------------- the game table

pub(crate) fn registry(state: &PlayerState) -> Cmd<Registry> {
    let mut sources = vec![(EffectSource::Official, state.official_effects.clone())];
    if let Some(g) = state.game().as_ref() {
        sources.push((EffectSource::Project, g.project.root().join("effects")));
    }
    Ok(extensions::discover(&sources, &sandbox()?))
}

fn with_table<T>(
    state: &PlayerState,
    f: impl FnOnce(&mut Bench, &mut Project, &str) -> CoreResult<T>,
) -> CoreResult<T> {
    state.with_game(|game, p| {
        let mut guard = state.table();
        match guard.as_mut() {
            Some(b) if b.project_id == p.summary().id => f(b, p, game),
            _ => Err(CoreError::NotFound(
                "no match is running; start one first".into(),
            )),
        }
    })
}

fn save_table(t: &Bench, p: &Project) {
    if let Err(e) = t.save_record(p) {
        tracing::warn!("could not save the match: {e}");
    }
}

/// A finished match joins the player's replays (games that keep them).
fn keep_replay(state: &PlayerState, game: &str, p: &Project, b: &Bench) {
    if let Err(e) = state.library.keep_replay(game, p, b) {
        tracing::warn!("could not keep the replay: {e}");
    }
}

/// Start a match. The Player never runs developer matches.
#[tauri::command]
pub fn start_table_match(
    state: State<'_, PlayerState>,
    mut setup: BenchSetup,
    viewer: Viewer,
) -> Cmd<BenchView> {
    setup.developer = false;
    // Games with card packs: only cards the player has unlocked. An opponent
    // with a deck of its own plays that one, whatever was sent for it.
    state.with_game(|game, p| {
        let own = cardforge_core::setup::opponents::with_own_decks(p, &setup.opponents)?;
        for (i, _) in own.iter().enumerate().filter(|(_, own)| **own) {
            if let Some(d) = setup.decks.get_mut(i) {
                d.clear();
            }
            if let Some(l) = setup.leaders.get_mut(i) {
                *l = None;
            }
        }
        state
            .library
            .check_match_decks(game, p, &setup.decks, &setup.leaders)?;
        (state.library).check_match_decks(game, p, &setup.secondary, &[])
    })?;
    let reg = registry(&state)?;
    let table = state.with_game(|_, p| {
        let t = Bench::start(p, &reg, setup)?;
        save_table(&t, p);
        Ok(t)
    })?;
    let view = table.view(player_only(viewer), None)?;
    *state.table() = Some(table);
    Ok(view)
}

/// Players see only their own side; there is no "see everything" here.
fn player_only(v: Viewer) -> Viewer {
    match v {
        Viewer::Player(_) | Viewer::Spectator => v,
        _ => Viewer::Player(0),
    }
}

#[tauri::command]
pub fn saved_table_match(state: State<'_, PlayerState>) -> Cmd<Option<usize>> {
    state.with_game(|_, p| Ok(Bench::saved(p)))
}

#[tauri::command]
pub fn resume_table_match(state: State<'_, PlayerState>, viewer: Viewer) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let table = state.with_game(|_, p| Bench::resume(p, &reg))?;
    let view = table.view(player_only(viewer), None)?;
    *state.table() = Some(table);
    Ok(view)
}

#[tauri::command]
pub fn discard_saved_table_match(state: State<'_, PlayerState>) -> Cmd<()> {
    state.with_game(|_, p| {
        Bench::clear_saved(p);
        Ok(())
    })
}

#[tauri::command]
pub fn table_match_view(state: State<'_, PlayerState>, viewer: Viewer) -> Cmd<Option<BenchView>> {
    match with_table(&state, |b, _, _| b.view(player_only(viewer), None)) {
        Ok(v) => Ok(Some(v)),
        Err(CoreError::NotFound(_)) => Ok(None),
        Err(CoreError::Validation(m)) if m == "no game is open" => Ok(None),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub fn table_match_command(
    state: State<'_, PlayerState>,
    player: usize,
    command: Command,
    viewer: Viewer,
    version: Option<usize>,
) -> Cmd<BenchView> {
    with_table(&state, |b, p, game| {
        let v = b.apply_at(player, command, player_only(viewer), version)?;
        if v.error.is_none() {
            save_table(b, p);
            // Games that earn packs: a finished match pays out here, in the
            // core, whatever the screen does next.
            if let Err(e) = state.library.match_ended(game, p, b.game()) {
                tracing::warn!("could not give the match's packs: {e}");
            }
            keep_replay(&state, game, p, b);
        }
        Ok(v)
    })
}

/// Let the computer make its next move (when a computer seat has to act).
#[tauri::command]
pub async fn table_ai_step(state: State<'_, PlayerState>, viewer: Viewer) -> Cmd<BenchView> {
    let viewer = player_only(viewer);
    let job = with_table(&state, |b, _, _| Ok(b.ai_job()))?;
    let Some(job) = job else {
        return with_table(&state, |b, _, _| b.view(viewer, None));
    };
    let decision = tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| CoreError::Other(format!("the computer player stopped: {e}")))?;
    with_table(&state, |b, p, game| {
        let v = b.ai_apply(decision, viewer)?;
        save_table(b, p);
        // The computer's move can end the match too.
        if let Err(e) = state.library.match_ended(game, p, b.game()) {
            tracing::warn!("could not give the match's packs: {e}");
        }
        keep_replay(&state, game, p, b);
        Ok(v)
    })
}

/// Ask the computer for a suggested move, in games whose creator allows it.
#[tauri::command]
pub async fn coach_match(
    state: State<'_, PlayerState>,
    player: usize,
) -> Cmd<Option<cardforge_core::engine::coach::CoachTip>> {
    let job = with_table(&state, |b, _, _| {
        if !b.game().def().rules.table.coach {
            return Err(CoreError::Validation("this game has no coach".into()));
        }
        Ok(b.coach_job(player))
    })?;
    let Some(job) = job else {
        return Ok(None);
    };
    let decision = tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| CoreError::Other(format!("the coach stopped: {e}")))?;
    with_table(&state, |b, _, _| b.coach_tip(decision).map(Some))
}

/// What happened in the match, once it is over.
#[tauri::command]
pub async fn match_recap(
    state: State<'_, PlayerState>,
) -> Cmd<cardforge_core::engine::recap::Recap> {
    let job = with_table(&state, |b, _, _| b.recap_job())?;
    tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| CoreError::Other(format!("the recap stopped: {e}")))?
}

/// Write a report for the creator, in a tester version: the note, and the
/// match being played when there is one. Returns the file written.
#[tauri::command]
pub fn write_tester_report(
    state: State<'_, PlayerState>,
    tester: String,
    note: String,
    with_match: bool,
    dest: PathBuf,
) -> Cmd<PathBuf> {
    state.with_game(|id, p| {
        let game = state.library.get(id)?;
        if !game.tester {
            return Err(CoreError::Validation(
                "this is not a tester version of the game".into(),
            ));
        }
        let guard = state.table();
        let bench = guard
            .as_ref()
            .filter(|b| with_match && b.project_id == p.summary().id);
        feedback::write_report(
            p,
            feedback::ReportedGame {
                id: &game.id,
                name: &game.name,
                version: &game.version,
            },
            bench,
            &tester,
            &note,
            &dest,
        )
    })
}

/// What the current match earned, once it is finished (games that earn packs).
#[tauri::command]
pub fn table_match_reward(state: State<'_, PlayerState>) -> Cmd<Option<MatchReward>> {
    match with_table(&state, |b, p, game| {
        state.library.match_ended(game, p, b.game())
    }) {
        Err(CoreError::NotFound(_)) => Ok(None),
        other => other,
    }
}

#[tauri::command]
pub fn restart_table_match(state: State<'_, PlayerState>, viewer: Viewer) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    with_table(&state, |b, p, _| {
        b.restart(p, &reg)?;
        save_table(b, p);
        b.view(player_only(viewer), None)
    })
}

#[tauri::command]
pub fn end_table_match(state: State<'_, PlayerState>) {
    let _ = state.with_game(|_, p| {
        Bench::clear_saved(p);
        Ok(())
    });
    *state.table() = None;
}

// ---------------------------------------------------------------- replays

/// The matches kept to watch again, newest first.
#[tauri::command]
pub fn player_replays(state: State<'_, PlayerState>) -> Cmd<Vec<KeptReplay>> {
    state.with_game(|game, _| state.library.replays(game))
}

#[tauri::command]
pub fn favorite_replay(state: State<'_, PlayerState>, file: String, favorite: bool) -> Cmd<()> {
    state.with_game(|game, _| state.library.favorite_replay(game, &file, favorite))
}

#[tauri::command]
pub fn delete_replay(state: State<'_, PlayerState>, file: String) -> Cmd<()> {
    state.with_game(|game, _| state.library.delete_replay(game, &file))
}

/// Write a replay for someone else. Returns the file written.
#[tauri::command]
pub fn share_replay(state: State<'_, PlayerState>, file: String, dest: PathBuf) -> Cmd<PathBuf> {
    state.with_game(|game, _| state.library.share_replay(game, &file, &dest))
}

/// Set up a replay for watching. The match on the table stays as it is.
#[tauri::command]
pub fn open_theater(state: State<'_, PlayerState>, source: ReplaySource) -> Cmd<TheaterInfo> {
    let reg = registry(&state)?;
    let theater = state.with_game(|game, p| state.library.watch_replay(game, p, &reg, &source))?;
    let info = theater.info().clone();
    *state.theater() = Some(theater);
    Ok(info)
}

/// The board of the replay being watched after `step` moves. The match is
/// over, so every hand may be seen.
#[tauri::command]
pub fn theater_view(state: State<'_, PlayerState>, step: usize, viewer: Viewer) -> Cmd<BenchView> {
    state
        .theater()
        .as_mut()
        .ok_or_else(|| CoreError::NotFound("no replay is open".into()))?
        .view(step, viewer)
}

#[tauri::command]
pub fn close_theater(state: State<'_, PlayerState>) {
    *state.theater() = None;
}
