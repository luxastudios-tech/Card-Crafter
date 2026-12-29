//! Publishing: a signed, read-only `.cfgame` snapshot of a project that
//! CardForge Player plays without any editor (Phase 7, milestone 4).
//!
//! The game itself travels as a complete `game` addon built by the addon
//! exporter, so it goes through the same hardened reader and the same
//! in-memory install check as any addon. Around it, [`game`] adds premade
//! decks, per-card layout adjustments, a cover, and a manifest that lists
//! every file's hash and is signed with the publisher key ([`key`]).
//!
//! [`check`] lists what blocks a publish, [`publish`] writes the file only
//! when nothing does and the written bytes read back cleanly, and
//! [`install_game`] turns a verified package into a fresh project for the
//! Player.

pub mod game;
pub mod key;
pub mod player_terms;
pub mod standalone;

use crate::addons::export::{self, ExportDetails, ExportRequest, ItemRef};
use crate::addons::install::{self, InstallOptions, RulesChoice};
use crate::addons::manifest::{AddonType, CONTENT_FORMAT};
use crate::assets::{self, detect_type, FileType};
use crate::decks::{self, DeckEntry, DeckInput, DeckKind};
use crate::engine::puzzle::PuzzleState;
use crate::engine::ENGINE_RULES_VERSION;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::extensions::Registry;
use crate::fsutil::{atomic_write, now_iso, read_json, write_json_atomic};
use crate::project::{Project, APP_VERSION};
use crate::scripting::{Sandbox, API_VERSION};
use crate::setup::cards::{self, CardInput};
use crate::setup::model::SetupKind;
use crate::setup::opponents::DeckChoice;
use crate::setup::ready;
use crate::setup::refs::State;
use crate::setup::ItemInput;
use crate::whats_new::{self, CardChanges, VersionNotes, WhatsNew};
use game::{
    Contents, DeckCard, DeckMode, DecksFile, FacesFile, GameCompatibility, GameManifest,
    PublishedDeck, Publisher, VerifiedGame,
};
use key::{KeyInfo, PublisherKey};
use serde::{Deserialize, Serialize};
use serde_json::Map;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The project's publishing settings: `<project>/publish.json`.
pub const SETTINGS_FILE: &str = "publish.json";
/// The cards as they were last published, to show what changed since.
const PUBLISHED_CARDS_FILE: &str = "published-cards.json";
const MAX_DESCRIPTION: usize = 2000;
const MAX_NAME: usize = 120;

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// What the author chooses on the Publish screen.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PublishRequest {
    /// The game id, like `author.game-name`. Only used until the first
    /// publish or addon export; after that the id is fixed.
    pub game_id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// Ids of the decks shipped as premade decks, in order.
    pub decks: Vec<String>,
    pub deck_mode: DeckMode,
    /// A project image shown in the Player's library.
    pub cover_asset_id: Option<String>,
    /// What the creator says about this version on the "What's new" page.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Players are not shown which cards an update changed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_changes: bool,
    /// A version for testers, with a Report button.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tester: bool,
}

/// Saved in the project so the next publish starts from the last one.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PublishSettings {
    pub request: PublishRequest,
    pub game_id: String,
    pub last_version: Option<String>,
    pub last_package_hash: Option<String>,
    pub last_published_at: Option<String>,
    pub last_file: Option<String>,
    /// Notes of earlier versions, newest last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<VersionNotes>,
}

fn settings_path(project: &Project) -> PathBuf {
    project.root().join(SETTINGS_FILE)
}

fn load_settings(project: &Project) -> PublishSettings {
    let p = settings_path(project);
    if p.exists() {
        read_json(&p).unwrap_or_default()
    } else {
        PublishSettings::default()
    }
}

/// The id players' computers know this game by, settled for good: codes that
/// were sold name it.
pub fn settle_game_id(project: &Project) -> CoreResult<String> {
    let mut s = load_settings(project);
    if s.game_id.is_empty() {
        s.game_id = defaults(project)?.game_id;
        project.ensure_writable()?;
        write_json_atomic(&settings_path(project), &s)?;
    }
    Ok(s.game_id)
}

/// The game this project was last published as (id and name), if it was
/// ever published. Deck files name it so the Player can match cards by key.
pub(crate) fn published_game(project: &Project) -> Option<(String, String)> {
    let s = load_settings(project);
    if s.game_id.is_empty() || s.last_version.is_none() {
        return None;
    }
    let name = if s.request.name.trim().is_empty() {
        project.manifest().name.clone()
    } else {
        s.request.name.clone()
    };
    Some((s.game_id, name))
}

/// The file written by the last publish, and its package hash.
pub(crate) fn last_published(project: &Project) -> Option<(PathBuf, String)> {
    let s = load_settings(project);
    Some((s.last_file?.into(), s.last_package_hash?))
}

pub(crate) fn last_version(project: &Project) -> Option<String> {
    load_settings(project).last_version
}

/// The Publish screen's starting point.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishDefaults {
    pub request: PublishRequest,
    /// Fixed after the first publish (or addon export), so updates replace the installed game.
    pub game_id: String,
    /// False once the id is fixed (after the first publish or addon export).
    pub game_id_editable: bool,
    pub previous_version: Option<String>,
    pub last_published_at: Option<String>,
    pub last_package_hash: Option<String>,
}

fn bump_patch(v: &str) -> String {
    match semver::Version::parse(v) {
        Ok(mut s) => {
            s.patch += 1;
            s.pre = semver::Prerelease::EMPTY;
            s.to_string()
        }
        Err(_) => "1.0.0".into(),
    }
}

pub fn defaults(project: &Project) -> CoreResult<PublishDefaults> {
    let s = load_settings(project);
    let addon = export::defaults(project)?;
    let game_id = if s.game_id.is_empty() {
        addon.request.details.id.clone()
    } else {
        s.game_id.clone()
    };
    let mut request = s.request.clone();
    request.game_id = game_id.clone();
    if request.name.trim().is_empty() {
        request.name = project.manifest().name.clone();
        request.description = project.manifest().description.clone();
    }
    request.version = match &s.last_version {
        Some(v) => bump_patch(v),
        None => "1.0.0".into(),
    };
    // Notes are about one version.
    request.notes.clear();
    // Drop decks that no longer exist.
    let existing: Vec<String> = decks::list(project.db())?
        .into_iter()
        .map(|d| d.id)
        .collect();
    request.decks.retain(|d| existing.contains(d));
    if s.last_version.is_none() && request.decks.is_empty() {
        let (start, sold) = ready::premade_decks(project)?;
        if !sold.is_empty() {
            request.decks = start.into_iter().chain(sold).collect();
            request.deck_mode = game::DeckMode::Builder;
        }
    }
    Ok(PublishDefaults {
        request,
        game_id,
        game_id_editable: s.game_id.is_empty() && !addon.exported_before,
        previous_version: s.last_version,
        last_published_at: s.last_published_at,
        last_package_hash: s.last_package_hash,
    })
}

/// How the cards differ from the last published version, by card id. `None`
/// when that is not known: never published, or by an older Homebrew.
pub fn changes_since(project: &Project) -> CoreResult<Option<CardChanges>> {
    let p = project.root().join(PUBLISHED_CARDS_FILE);
    if !p.exists() {
        return Ok(None);
    }
    let old: whats_new::Sheet = read_json(&p)?;
    Ok(Some(whats_new::compare(
        &old,
        &whats_new::sheet(project, None)?,
    )))
}

/// Everything known before publishing. Any error blocks the publish.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishCheck {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub cards: usize,
    pub decks: usize,
    pub assets: usize,
    pub effects: usize,
    pub game_id: String,
    pub has_key: bool,
}

impl PublishCheck {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

fn export_request(
    project: &Project,
    game_id: &str,
    req: &PublishRequest,
    author: &str,
) -> CoreResult<ExportRequest> {
    let conn = project.db().conn();
    let state = State::load(&conn)?;
    let named = state.rules.campaigns.setup_ids();
    let boards: std::collections::HashSet<&str> = (named.iter())
        .filter(|(_, kind, _)| *kind == SetupKind::Scenario)
        .map(|(_, _, id)| *id)
        .collect();
    let items: Vec<ItemRef> = SetupKind::ALL
        .into_iter()
        .flat_map(|k| {
            export::items_of(&state, k)
                .into_iter()
                .map(move |(id, _)| ItemRef { kind: k, id })
        })
        // Scenarios are the creator's own test boards, except for puzzles,
        // tutorials and the ones a battle starts from.
        .filter(|r| {
            r.kind != SetupKind::Scenario
                || boards.contains(r.id.as_str())
                || state
                    .scenarios
                    .iter()
                    .any(|(i, d)| i.id == r.id && (d.puzzle.is_some() || d.tutorial.is_some()))
        })
        .collect();
    let cards = state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none())
        .map(|c| c.id.clone())
        .collect();
    Ok(ExportRequest {
        details: ExportDetails {
            id: game_id.to_string(),
            name: req.name.trim().to_string(),
            version: req.version.trim().to_string(),
            kind: AddonType::Game,
            author: author.to_string(),
            description: req.description.trim().to_string(),
            license: String::new(),
            tags: vec![],
        },
        items,
        include_rules: true,
        cards,
        // A published game is complete on its own.
        copy_dependencies: true,
        for_players: true,
    })
}

/// Cards that rewards and shops of the rules give players by name.
fn given_cards(v: &serde_json::Value, out: &mut std::collections::BTreeSet<String>) {
    use serde_json::Value;
    match v {
        Value::Object(m) => {
            if m.get("type").and_then(Value::as_str) == Some("card") {
                out.extend(m.get("cardId").and_then(Value::as_str).map(String::from));
            }
            m.values().for_each(|x| given_cards(x, out));
        }
        Value::Array(l) => l.iter().for_each(|x| given_cards(x, out)),
        _ => {}
    }
}

/// The game has its own front end, and nothing on it does `action`. The
/// ready-drawn screens lead to everything the game has.
fn lacks_button(rules: &crate::setup::model::GameRules, action: &str) -> bool {
    rules.front_end.enabled
        && !rules.front_end.hub.enabled
        && !serde_json::to_string(&rules.front_end)
            .unwrap_or_default()
            .contains(&format!(r#""type":"{action}""#))
}

/// Check a publish without writing anything.
pub fn check(
    project: &Project,
    registry: &Registry,
    key: Option<&PublisherKey>,
    req: &PublishRequest,
) -> CoreResult<PublishCheck> {
    let mut c = check_game(project, registry, key, req)?;
    c.errors
        .extend(player_terms::problem(&player_terms::load(project)?));
    let state = State::load(&project.db().conn())?;
    let store = crate::purchases::load(project)?;
    c.errors.extend(crate::purchases::problem(&state, &store));
    Ok(c)
}

/// Everything but the terms for players, which a game that is only tried out
/// does without.
fn check_game(
    project: &Project,
    registry: &Registry,
    key: Option<&PublisherKey>,
    req: &PublishRequest,
) -> CoreResult<PublishCheck> {
    let d = defaults(project)?;
    let game_id = if d.game_id_editable && !req.game_id.trim().is_empty() {
        req.game_id.trim().to_string()
    } else {
        d.game_id.clone()
    };
    let mut c = PublishCheck {
        game_id: game_id.clone(),
        has_key: key.is_some(),
        ..Default::default()
    };
    if req.tester {
        c.warnings.push(
            "this is a tester version: players see a Report button, and the final game needs a higher version number".into(),
        );
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        c.errors.push(format!(
            "the game needs a name of 1 to {MAX_NAME} characters"
        ));
    }
    if req.description.chars().count() > MAX_DESCRIPTION {
        c.errors.push(format!(
            "the description is longer than {MAX_DESCRIPTION} characters"
        ));
    }
    if req.notes.chars().count() > whats_new::MAX_NOTES {
        c.errors.push(format!(
            "what's new is longer than {} characters",
            whats_new::MAX_NOTES
        ));
    }
    match semver::Version::parse(req.version.trim()) {
        Err(_) => c
            .errors
            .push(format!("\"{}\" is not a version like 1.2.0", req.version)),
        Ok(v) => {
            if let Some(prev) = d
                .previous_version
                .as_deref()
                .and_then(|p| semver::Version::parse(p).ok())
            {
                if v <= prev {
                    c.errors.push(format!(
                        "version {v} is not newer than the last published version {prev}; players only update to a newer version"
                    ));
                }
            }
        }
    }

    // The project itself.
    for p in crate::setup::check_project(project.db())? {
        c.errors.push(format!("{}: {}", p.source, p.message));
    }
    let conn = project.db().conn();
    let state = State::load(&conn)?;
    let live: Vec<_> = state
        .cards
        .iter()
        .filter(|x| x.deleted_at.is_none())
        .collect();
    c.cards = live.len();
    if live.is_empty() {
        c.errors.push("the project has no cards to publish".into());
    }
    // Cards must be drawn with their template's latest published version,
    // since that is the version a published game carries.
    for card in &live {
        let template = card.template_id.clone().or_else(|| {
            state
                .card_types
                .iter()
                .find(|(i, _)| i.id == card.card_type_id)
                .and_then(|(_, d)| d.template_id.clone())
        });
        if let (Some(t), Some(v)) = (template, card.template_version) {
            if let Some(latest) = crate::setup::templates::latest_version(&conn, &t)? {
                if latest > v {
                    c.errors.push(format!(
                        "card \"{}\" is drawn with an older version of its template (version {v}, latest {latest}); review the template update on the card first, since a published game always uses the latest version",
                        card.name
                    ));
                }
            }
        }
    }
    drop(conn);

    // Decks.
    match req.deck_mode {
        DeckMode::Premade if req.decks.is_empty() => c
            .errors
            .push("pick at least one premade deck, or let players build their own decks".into()),
        DeckMode::Builder if req.decks.is_empty() => c
            .warnings
            .push("players start with no decks and must build their own".into()),
        _ => {}
    }
    let mut seen = std::collections::HashSet::new();
    for id in &req.decks {
        if !seen.insert(id) {
            continue;
        }
        let deck = match decks::get(project.db(), id) {
            Ok(d) => d,
            Err(_) => {
                c.errors
                    .push(format!("the deck with id {id} no longer exists"));
                continue;
            }
        };
        let report = decks::check_deck(project, id)?;
        if !report.valid {
            let why: Vec<String> = report.problems.iter().map(|p| p.message.clone()).collect();
            c.errors.push(format!(
                "deck \"{}\" does not follow the deck rules: {}",
                deck.name,
                why.join("; ")
            ));
        }
        c.warnings.extend(pair_warning(project, &deck)?);
        c.decks += 1;
    }
    // Campaigns bring the decks their battles use, whatever players may pick.
    let campaigns = crate::setup::get_rules(project.db())?.campaigns;
    let all = decks::list(project.db())?;
    let known = all.iter().map(|d| d.id.as_str()).collect();
    c.errors.extend(campaigns.problems(&known));

    // Puzzles are solved in order: one nobody can solve would block the rest.
    for s in crate::engine::puzzle::statuses(project, registry)? {
        match s.state {
            PuzzleState::Solvable => {}
            PuzzleState::Unchecked => c.errors.push(format!(
                "puzzle \"{}\" has not been solved yet; open it under Scenarios and check that it can be solved",
                s.name
            )),
            PuzzleState::Broken => c.errors.push(format!(
                "puzzle \"{}\" can no longer be solved the way it was; open it under Scenarios and check it again",
                s.name
            )),
        }
    }

    if state.scenarios.iter().any(|(_, d)| d.puzzle.is_some())
        && lacks_button(&state.rules, "puzzles")
    {
        c.warnings.push(
            "your front end has no button that opens the puzzles, so players will not find them"
                .into(),
        );
    }

    for (id, name, _) in crate::engine::tutorial::tutorials(project)? {
        let c1 = crate::engine::tutorial::prepare(project, registry, &id).map(|j| j.run(false));
        let why = match c1 {
            Err(e) => e.to_string(),
            Ok(k) => match k.problem {
                None => continue,
                Some(p) => format!("step {}: {}", p.step + 1, p.why),
            },
        };
        c.warnings
            .push(format!("tutorial \"{name}\" cannot be followed ({why})"));
    }
    if state.scenarios.iter().any(|(_, d)| d.tutorial.is_some())
        && lacks_button(&state.rules, "tutorial")
    {
        c.warnings.push(
            "your front end has no button that opens the tutorial, so players can only take it the first time"
                .into(),
        );
    }
    for (used, action, what) in [
        (!state.rules.live.events.is_empty(), "events", "events"),
        (state.rules.live.login.on(), "gifts", "login gifts"),
        (
            !state.rules.live.tracks.is_empty(),
            "tracks",
            "reward tracks",
        ),
        (
            !state.rules.live.codes.is_empty() || !state.rules.live.unlock_packs.is_empty(),
            "unlocks",
            "bonus codes and Unlock Packs",
        ),
    ] {
        if used && lacks_button(&state.rules, action) {
            c.warnings.push(format!(
                "your front end has no button that opens the {what}, so players will hardly find them"
            ));
        }
    }
    let given = state.rules.given_decks();
    for id in &given {
        if !state.decks.iter().any(|d| d.id == **id) {
            c.warnings.push(
                "a reward gives a deck that was deleted, so players get nothing for it".into(),
            );
        }
    }
    if !req.decks.is_empty()
        && req.deck_mode == DeckMode::Premade
        && req.decks.iter().all(|d| given.contains(d.as_str()))
    {
        c.warnings.push(
            "every deck of the game is a reward, so new players have none to play with".into(),
        );
    }
    // Tokens and the like, which players do not collect.
    let mut given = std::collections::BTreeSet::new();
    given_cards(
        &serde_json::to_value(&state.rules).unwrap_or_default(),
        &mut given,
    );
    for card in &state.cards {
        if given.contains(&card.id) && crate::setup::cards::kept_out(&state, card) {
            c.warnings.push(format!(
                "a reward or a shop gives \"{}\", which is kept out of decks and the collection, so players will not see it",
                card.name
            ));
        }
    }
    if state.rules.table.replays && lacks_button(&state.rules, "replays") {
        c.warnings.push(
            "your front end has no button that opens the replays, so players will not find them"
                .into(),
        );
    }

    // Cover.
    if let Some(id) = &req.cover_asset_id {
        match cover_bytes(project, id) {
            Ok(_) => {}
            Err(e) => c
                .errors
                .push(format!("cover: {}", crate::addons::message(e))),
        }
    }

    // What the game addon would contain: effects that can run, assets that exist.
    // Name and version problems are reported above; check the content with
    // stand-ins so they are not listed twice.
    let mut content_req = req.clone();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        content_req.name = "Game".into();
    }
    if semver::Version::parse(req.version.trim()).is_err() {
        content_req.version = "1.0.0".into();
    }
    let ereq = export_request(
        project,
        &game_id,
        &content_req,
        key.map(|k| k.name()).unwrap_or(""),
    )?;
    let plan = export::plan(project, registry, &ereq)?;
    c.errors.extend(plan.errors.iter().cloned());
    c.warnings.extend(plan.warnings.iter().cloned());
    if !plan.dependencies.is_empty() {
        c.errors
            .push("the game still depends on another addon; it must be complete on its own".into());
    }
    c.assets = plan.assets.len();
    c.effects = plan.effects.len();
    if key.is_none() {
        c.warnings
            .push("a publisher key is made the first time you publish".into());
    }
    Ok(c)
}

fn cover_bytes(project: &Project, id: &str) -> CoreResult<(FileType, Vec<u8>)> {
    let (_, path) = assets::resolve(project, id)?;
    let len = std::fs::metadata(&path).at(&path)?.len();
    if len > 20 * 1024 * 1024 {
        return Err(refuse("the cover image is larger than 20 MB"));
    }
    let bytes = std::fs::read(&path).at(&path)?;
    match detect_type(&bytes) {
        Some(t) if t.is_image() && t != FileType::Svg => Ok((t, bytes)),
        _ => Err(refuse("the cover must be a PNG, JPEG or WebP image")),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishResult {
    pub path: PathBuf,
    pub game_id: String,
    pub version: String,
    pub package_hash: String,
    pub publisher: KeyInfo,
    pub check: PublishCheck,
}

/// The default file: `exports/<name>-<version>.cfgame` in the project.
pub fn default_path(project: &Project, req: &PublishRequest) -> PathBuf {
    let s = export::slug(&req.name);
    let name = if s.is_empty() { "game".to_string() } else { s };
    project.root().join("exports").join(format!(
        "{name}-{}.{}",
        req.version.trim(),
        game::EXTENSION
    ))
}

/// Publish the game. Nothing is written unless every check passes and the
/// signed bytes read back as a valid game; an existing file is never replaced.
pub fn publish(
    project: &mut Project,
    registry: &Registry,
    sandbox: &Sandbox,
    key: &PublisherKey,
    req: &PublishRequest,
    dest: Option<&Path>,
) -> CoreResult<PublishResult> {
    publish_with(project, registry, sandbox, key, req, dest, None)
}

/// [`publish`] a game that carries the purchases addon, which one that sells
/// for real money needs.
pub fn publish_with(
    project: &mut Project,
    registry: &Registry,
    sandbox: &Sandbox,
    key: &PublisherKey,
    req: &PublishRequest,
    dest: Option<&Path>,
    addon: Option<Vec<u8>>,
) -> CoreResult<PublishResult> {
    project.ensure_writable()?;
    build(
        project,
        registry,
        sandbox,
        key,
        req,
        dest,
        Built::For(addon),
    )
}

/// What a game is built for.
enum Built {
    /// To try it out: nothing remembers it, and it asks for nothing.
    Trial,
    /// For players, with the purchases addon if there is one.
    For(Option<Vec<u8>>),
}

/// Build the game to try it out: the same file as [`publish`] makes, and
/// nothing in the project remembers it.
pub fn publish_trial(
    project: &mut Project,
    registry: &Registry,
    sandbox: &Sandbox,
    dest: &Path,
) -> CoreResult<PublishResult> {
    let mut req = defaults(project)?.request;
    // Nobody picked the decks yet: all of them, so there is one to play.
    if req.decks.is_empty() {
        req.decks = (decks::list(project.db())?.into_iter())
            .map(|d| d.id)
            .collect();
    }
    // Everything the shop sells has to come along.
    for d in crate::setup::get_rules(project.db())?.packs.shop.decks {
        if !req.decks.contains(&d.deck_id) && decks::get(project.db(), &d.deck_id).is_ok() {
            req.decks.push(d.deck_id);
        }
    }
    let key = PublisherKey::generate("Preview")?;
    build(
        project,
        registry,
        sandbox,
        &key,
        &req,
        Some(dest),
        Built::Trial,
    )
}

fn build(
    project: &mut Project,
    registry: &Registry,
    sandbox: &Sandbox,
    key: &PublisherKey,
    req: &PublishRequest,
    dest: Option<&Path>,
    built_for: Built,
) -> CoreResult<PublishResult> {
    let (trial, addon) = match built_for {
        Built::Trial => (true, None),
        Built::For(addon) => (false, addon),
    };
    let check = if trial {
        check_game(project, registry, Some(key), req)?
    } else {
        check(project, registry, Some(key), req)?
    };
    if !check.ok() {
        return Err(refuse(format!(
            "the game was not published: {}",
            check.errors.join("; ")
        )));
    }
    let path = match dest {
        Some(p) => p.to_path_buf(),
        None => default_path(project, req),
    };
    if path.exists() {
        return Err(CoreError::AlreadyExists(format!(
            "{} already exists; choose another name or a higher version",
            path.display()
        )));
    }

    let game_id = check.game_id.clone();
    let ereq = export_request(project, &game_id, req, key.name())?;
    let built = export::build_checked(project, registry, sandbox, &ereq)?;
    let card_keys: HashMap<&str, &str> = built
        .keys
        .iter()
        .filter(|(k, _, _)| k == "card")
        .map(|(_, id, key)| (id.as_str(), key.as_str()))
        .collect();

    // Decks sold in the shop must be among the premade decks.
    {
        let rules = crate::setup::get_rules(project.db())?;
        if rules.packs.shop.enabled {
            for s in &rules.packs.shop.decks {
                // A deck deleted since it was listed is simply not sold.
                if !req.decks.contains(&s.deck_id) {
                    let Ok(name) = decks::get(project.db(), &s.deck_id).map(|d| d.name) else {
                        continue;
                    };
                    return Err(refuse(format!(
                        "the shop sells \"{name}\", but it is not one of the premade decks to publish; include it, or take it out of the shop"
                    )));
                }
            }
        }
    }

    // Premade decks, by card key.
    let mut published = vec![];
    let mut seen = std::collections::HashSet::new();
    // The campaigns' decks come too, out of the players' sight when they are
    // not among the premade ones.
    let campaigns = crate::setup::get_rules(project.db())?.campaigns;
    // A bundle whose deck was deleted is sold without it.
    let there = |d: &&str| decks::get(project.db(), d).is_ok();
    let gone: Vec<&str> = campaigns.bundled_decks().filter(|d| !there(d)).collect();
    let rules = crate::setup::get_rules(project.db())?;
    let given = rules.given_decks();
    let extra: Vec<String> = (campaigns.decks().into_iter())
        .filter(|d| !gone.contains(d))
        .chain(given.into_iter().filter(there))
        .map(String::from)
        .chain(opponent_decks(project)?)
        .collect();
    // The secondary decks they were built with come along, for the computer's
    // decks and the ones players are given.
    let mut pairs = vec![];
    for id in req.decks.iter().chain(&extra) {
        pairs.extend(decks::get(project.db(), id)?.secondary_id);
    }
    // Demo decks share ids with other demo content. The rules name such a
    // deck by that content's key once exported, so it goes by the same key
    // here.
    let file_id = |id: String| match built.keys.iter().find(|(_, i, _)| *i == id) {
        Some((_, _, key)) => key.clone(),
        None => id,
    };
    for id in req.decks.iter().chain(&extra).chain(&pairs) {
        if !seen.insert(id) {
            continue;
        }
        let deck = decks::get(project.db(), id)?;
        let mut cards = vec![];
        for e in &deck.cards {
            let k = card_keys.get(e.card_id.as_str()).ok_or_else(|| {
                refuse(format!(
                    "deck \"{}\" has a card that is not in the game",
                    deck.name
                ))
            })?;
            cards.push(DeckCard {
                card: k.to_string(),
                count: e.count,
            });
        }
        let leader = match &deck.leader_id {
            Some(l) => Some(
                card_keys
                    .get(l.as_str())
                    .ok_or_else(|| {
                        refuse(format!(
                            "the leader of deck \"{}\" is not in the game",
                            deck.name
                        ))
                    })?
                    .to_string(),
            ),
            None => None,
        };
        let prints = deck
            .prints
            .iter()
            .filter_map(|(id, p)| Some((card_keys.get(id.as_str())?.to_string(), p.clone())))
            .collect();
        published.push(PublishedDeck {
            prints,
            name: deck.name,
            description: deck.description,
            cards,
            leader,
            kind: deck.kind,
            format_id: deck.format_id,
            secondary: deck.secondary_id.map(file_id),
            id: Some(file_id(deck.id)),
            campaign: !req.decks.contains(id),
        });
    }

    // Per-card layout adjustments, which the addon format does not carry.
    let mut layouts: BTreeMap<String, Map<String, serde_json::Value>> = BTreeMap::new();
    {
        let conn = project.db().conn();
        let state = State::load(&conn)?;
        for card in state.cards.iter().filter(|c| c.deleted_at.is_none()) {
            if card.layout.is_empty() {
                continue;
            }
            if let Some(k) = card_keys.get(card.id.as_str()) {
                layouts.insert(k.to_string(), card.layout.clone());
            }
        }
    }

    let cover = match &req.cover_asset_id {
        Some(id) => Some(cover_bytes(project, id)?),
        None => None,
    };
    let published_at = now_iso();
    let mut notes = load_settings(project).notes;
    if !req.notes.trim().is_empty() {
        notes.push(VersionNotes {
            version: req.version.trim().into(),
            at: published_at.clone(),
            text: req.notes.trim().into(),
        });
        let extra = notes.len().saturating_sub(whats_new::MAX_VERSIONS);
        notes.drain(..extra);
    }
    let news = WhatsNew {
        hide_cards: req.hide_changes,
        notes: notes.clone(),
    };
    // Trying the game out never looks for updates, and asks for nothing.
    let (live, terms) = if trial {
        (None, None)
    } else {
        (
            crate::updates::address_for_publish(project)?,
            Some(player_terms::load(project)?.text),
        )
    };
    let store = if trial {
        None
    } else {
        crate::purchases::for_publish(project)?
    };
    let sells = store.is_some();
    if sells && addon.is_none() {
        return Err(refuse(
            "the game sells something for real money, so the purchases addon has to be installed and switched on (Settings, Plugins)",
        ));
    }
    let has_effects = !built.plan.effects.iter().all(|e| !e.bundled);
    let manifest = GameManifest {
        format: game::GAME_FORMAT.into(),
        format_version: game::GAME_FORMAT_VERSION,
        id: game_id.clone(),
        name: req.name.trim().into(),
        version: req.version.trim().into(),
        description: req.description.trim().into(),
        publisher: Publisher {
            name: key.name().into(),
            public_key: key.public_key(),
        },
        published_at,
        compatibility: GameCompatibility {
            min_app_version: APP_VERSION.into(),
            content_format: CONTENT_FORMAT,
            engine_rules_version: ENGINE_RULES_VERSION,
            scripting_api: has_effects.then(|| format!("^{API_VERSION}")),
            extra: Map::new(),
        },
        decks: req.deck_mode,
        tester: req.tester,
        cover: None,
        whats_new: (!news.is_empty()).then_some(news),
        live,
        terms,
        store,
        files: BTreeMap::new(),
        extra: Map::new(),
    };
    let bytes = game::write(
        Contents {
            manifest,
            addon: built.bytes,
            decks: DecksFile {
                format: game::DECKS_FORMAT.into(),
                format_version: 1,
                decks: published,
            },
            faces: FacesFile {
                format: game::FACES_FORMAT.into(),
                format_version: 1,
                layouts,
            },
            cover,
            plugin: addon.filter(|_| sells),
        },
        key,
    )?;
    // Read it back exactly as the Player will before it is written.
    let verified = game::read_bytes(&bytes)?;
    atomic_write(&path, &bytes)?;
    if trial {
        return Ok(PublishResult {
            path,
            game_id,
            version: verified.manifest.version,
            package_hash: verified.package_hash,
            publisher: key.info(),
            check,
        });
    }

    if let Err(e) = export::record_export(project, &ereq, &built.keys, &path, "game.publish") {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    let settings = PublishSettings {
        request: req.clone(),
        game_id: game_id.clone(),
        last_version: Some(verified.manifest.version.clone()),
        last_package_hash: Some(verified.package_hash.clone()),
        last_published_at: Some(verified.manifest.published_at.clone()),
        last_file: Some(path.display().to_string()),
        notes,
    };
    write_json_atomic(&settings_path(project), &settings)?;
    // Only feeds the list of changes on the Publish screen.
    let cards = whats_new::sheet(project, None)
        .and_then(|s| write_json_atomic(&project.root().join(PUBLISHED_CARDS_FILE), &s));
    if let Err(e) = cards {
        tracing::warn!(error = %e, "the published cards were not remembered");
    }
    Ok(PublishResult {
        path,
        game_id,
        version: verified.manifest.version,
        package_hash: verified.package_hash,
        publisher: key.info(),
        check,
    })
}

/// What a premade deck lacks to be played with its secondary deck.
fn pair_warning(project: &Project, deck: &decks::Deck) -> CoreResult<Option<String>> {
    let mut rules = crate::setup::get_rules(project.db())?;
    let known = rules.use_format(deck.format_id.as_deref()).is_ok();
    let Some(rule) = rules
        .deck
        .secondary
        .filter(|_| known && deck.kind.is_primary())
    else {
        return Ok(None);
    };
    let label = rule.label.trim();
    let Some(id) = &deck.secondary_id else {
        return Ok(rule.required.then(|| {
            format!(
                "deck \"{}\" has no {label} deck paired with it, and every player must bring one",
                deck.name
            )
        }));
    };
    let report = decks::check_deck(project, id)?;
    Ok(report.problems.first().map(|p| {
        format!(
            "the {label} deck of \"{}\" does not follow the deck rules: {}",
            deck.name, p.message
        )
    }))
}

/// Decks the computer opponents always play. A deleted one is left out: such
/// an opponent says so when a match starts.
fn opponent_decks(project: &Project) -> CoreResult<Vec<String>> {
    let state = State::load(&project.db().conn())?;
    Ok((state.ai_opponents.iter())
        .filter_map(|(_, d)| d.own_deck())
        .filter(|d| decks::get(project.db(), d).is_ok())
        .map(String::from)
        .collect())
}

/// Point the computer opponents at the installed copies of their decks.
fn rename_opponent_decks(project: &Project, ids: &HashMap<String, String>) -> CoreResult<()> {
    let state = State::load(&project.db().conn())?;
    for (item, mut data) in state.ai_opponents {
        let mut changed = false;
        if let DeckChoice::Always { deck_id } = &mut data.deck {
            if let Some(id) = ids.get(deck_id) {
                *deck_id = id.clone();
                changed = true;
            }
        }
        if let Some(id) = data.suggested_deck_id.as_deref().and_then(|d| ids.get(d)) {
            data.suggested_deck_id = Some(id.clone());
            changed = true;
        }
        if changed {
            let input = ItemInput {
                id: Some(item.id),
                name: item.name,
                data: serde_json::to_value(&data).map_err(|e| CoreError::Other(e.to_string()))?,
            };
            crate::setup::save_item(project, SetupKind::AiOpponent, input)?;
        }
    }
    Ok(())
}

/// A published game installed as a project, ready for the engine.
#[derive(Debug)]
pub struct InstalledGame {
    pub project: Project,
    /// Ids of the premade decks in the new project, in package order.
    pub decks: Vec<String>,
}

/// Turn a verified package into a fresh project under `parent_dir`: the
/// game content, its cards with their layout adjustments, and the premade
/// decks. Used by CardForge Player; nothing here edits the package. Every
/// computer that installs the package gives its items the same ids, so a
/// match can be played between them.
pub fn install_game(
    game: &VerifiedGame,
    parent_dir: &Path,
    sandbox: &Sandbox,
) -> CoreResult<InstalledGame> {
    let m = &game.manifest;
    let mut project = Project::create(parent_dir, &m.name, &m.description)?;
    let root = project.root().to_path_buf();
    let result = (|| -> CoreResult<Vec<String>> {
        let opts = InstallOptions {
            include_cards: true,
            rules: RulesChoice::Replace,
            names: BTreeMap::new(),
            confirmed: true,
        };
        let report = install::install_as(
            &mut project,
            &game.addon,
            sandbox,
            &opts,
            false,
            false,
            true,
        )?;
        if !report.cards_skipped.is_empty() {
            return Err(refuse(format!(
                "some cards could not be installed: {}",
                report.cards_skipped.join("; ")
            )));
        }
        let ids = install::item_ids(&project, &m.id)?;
        let card_id = |key: &str| -> CoreResult<String> {
            ids.get(&("card".to_string(), key.to_string()))
                .cloned()
                .ok_or_else(|| {
                    refuse(format!(
                        "the game names a card \"{key}\" it does not contain"
                    ))
                })
        };
        for (key, layout) in &game.faces.layouts {
            let id = card_id(key)?;
            let card = cards::get(project.db(), &id)?;
            cards::save(
                &project,
                CardInput {
                    id: Some(card.id),
                    card_type_id: card.card_type_id,
                    name: card.name,
                    values: card.values,
                    parked: None,
                    template_id: None,
                    layout: Some(layout.clone()),
                },
            )?;
        }
        let mut deck_ids = vec![];
        let mut battle_decks = vec![];
        let mut shop_ids: HashMap<String, String> = HashMap::new();
        let ids_of: Vec<String> = (game.decks.iter().enumerate())
            .map(|(n, d)| install::shared_id(&m.id, &format!("deck {n} {}", d.name)))
            .collect();
        let pair_of = |d: &PublishedDeck| {
            let n = (game.decks.iter())
                .position(|x| x.kind == DeckKind::Secondary && x.id == d.secondary)?;
            Some(ids_of[n].clone())
        };
        // Secondary decks first: a primary deck names the one it is paired with.
        let mut order: Vec<usize> = (0..game.decks.len()).collect();
        order.sort_by_key(|n| game.decks[*n].kind.is_primary());
        for n in order {
            let d = &game.decks[n];
            let mut entries = vec![];
            for c in &d.cards {
                entries.push(DeckEntry {
                    card_id: card_id(&c.card)?,
                    count: c.count,
                });
            }
            let prints = d
                .prints
                .iter()
                .filter_map(|(k, p)| Some((card_id(k).ok()?, p.clone())))
                .collect();
            let deck = decks::save(
                &project,
                DeckInput {
                    id: Some(ids_of[n].clone()),
                    prints,
                    name: d.name.clone(),
                    description: d.description.clone(),
                    cards: entries,
                    leader_id: d.leader.as_deref().map(card_id).transpose()?,
                    kind: d.kind,
                    secondary_id: d.secondary.as_ref().and_then(|_| pair_of(d)),
                    format_id: d.format_id.clone(),
                },
            )?;
            if let Some(old) = &d.id {
                let named = ids.iter().find(|((_, key), _)| key == old);
                let named = named.map_or(old, |(_, id)| id).clone();
                shop_ids.insert(named, deck.id.clone());
            }
        }
        for (d, id) in game.decks.iter().zip(&ids_of) {
            if d.campaign {
                battle_decks.push(id.clone());
            } else {
                deck_ids.push(id.clone());
            }
        }
        // The shop and the decks' looks name decks by the publisher's ids: point it at the
        // installed decks, and drop decks the game did not include.
        let mut rules = crate::setup::get_rules(project.db())?;
        if !battle_decks.is_empty()
            || !rules.packs.shop.decks.is_empty()
            || !rules.progression.deck_styles.is_empty()
            || !rules.campaigns.is_default()
            || !rules.given_decks().is_empty()
        {
            rules.campaigns.rename_decks(&shop_ids);
            rules.live.rename_decks(&shop_ids);
            rules.rename_given_decks(&shop_ids);
            rules.campaigns.battle_decks = battle_decks;
            rules.progression.deck_styles = std::mem::take(&mut rules.progression.deck_styles)
                .into_iter()
                .filter_map(|(old, style)| Some((shop_ids.get(&old)?.clone(), style)))
                .collect();
            rules
                .packs
                .shop
                .decks
                .retain_mut(|s| match shop_ids.get(&s.deck_id) {
                    Some(id) => {
                        s.deck_id = id.clone();
                        true
                    }
                    None => false,
                });
            crate::setup::save_rules(&project, &rules)?;
        }
        rename_opponent_decks(&project, &shop_ids)?;
        Ok(deck_ids)
    })();
    match result {
        Ok(decks) => Ok(InstalledGame { project, decks }),
        Err(e) => {
            drop(project);
            let _ = std::fs::remove_dir_all(&root);
            Err(e)
        }
    }
}

/// Whether `update` may replace an installed game: same game id, same
/// publisher key, and a newer version.
pub fn check_update(installed: &GameManifest, update: &GameManifest) -> CoreResult<()> {
    if installed.id != update.id {
        return Err(refuse(format!(
            "this is a different game (\"{}\", not \"{}\")",
            update.name, installed.name
        )));
    }
    if installed.publisher.public_key != update.publisher.public_key {
        return Err(refuse(format!(
            "this update is signed by a different publisher (key {}, but the installed game is from key {}); only the original publisher can update a game",
            key::fingerprint(&update.publisher.public_key),
            key::fingerprint(&installed.publisher.public_key)
        )));
    }
    let newer = match (
        semver::Version::parse(&update.version),
        semver::Version::parse(&installed.version),
    ) {
        (Ok(a), Ok(b)) => a > b,
        _ => false,
    };
    if !newer {
        return Err(refuse(format!(
            "version {} is not newer than the installed version {}",
            update.version, installed.version
        )));
    }
    Ok(())
}
