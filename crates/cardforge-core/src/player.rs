//! CardForge Player's game library (Phase 7, milestone 5).
//!
//! The Player keeps its own data folder, separate from CardForge's:
//!
//! ```text
//! <player data>/
//!   games/<game id>/          one installed game
//!     installed.json          what the library shows (name, version, publisher, package hash…)
//!     game.cfgame             the verified package it was installed from
//!     cover.<ext>             the cover, if the game has one
//!     project/                the game installed as a project, which the engine plays
//!   decks/<game id>.json      players' own decks, by card key, kept across updates
//!   collections/<game id>.json  cards pulled from card packs, by card key
//!   runs/<game id>.json       the run being played and past results ([`crate::run`])
//!   campaigns/<game id>.json  how far the player is in each campaign ([`crate::campaign`])
//!   tournaments/<game id>.json  the tournament being played ([`crate::tournament`])
//!   changes/<game id>.json    what each update brought ([`crate::whats_new`])
//!   live/<game id>.json       what is known about its updates and news ([`crate::updates`])
//!   replays/<game id>/        the last matches played and the ones kept (see `replays`)
//!   profile.json              the player's name, and per game their avatar,
//!                             title and favorite card (by card or asset key)
//! ```
//!
//! Installing verifies the package (signature, hashes, format) and installs
//! it into a staging folder first; the installed game is only replaced once
//! the new one is complete. An update must come from the same publisher key
//! with a newer version ([`crate::publish::check_update`]).

use crate::addons::install;
use crate::crafting::{self, CraftAction, CraftOutcome};
use crate::decks::{self, Deck, DeckEntry, DeckInput, DeckReport};
use crate::engine::bench::Bench;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{now_iso, read_json, write_json_atomic};
use crate::limited::{self, LimitedEvent, LimitedMode, LimitedView};
use crate::packs;
pub use crate::packs::{PackOpening, PackStatus, PulledCard, MAX_OPEN_AT_ONCE};
use crate::terms::Terms;

/// Most packs bought in one go.
pub const MAX_BUY_AT_ONCE: u32 = 100;
use crate::progress::Happening;
use crate::project::{OpenOptions, Project};
use crate::publish::game::{self, DeckMode, GameManifest, VerifiedGame};
use crate::publish::{self, key};
use crate::scripting::Sandbox;
use crate::setup::goals::{DeckStyle, LookKind};
use crate::setup::refs::State;
use crate::setup::versions::{self, Prints};
use crate::stats::{MatchFacts, PlayerStats};
use crate::updates::{self, LiveView, PlayerLive, Release, SeenNews, UpdateOffer};
use crate::whats_new::{self, VersionChanges};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const INSTALLED_FILE: &str = "installed.json";
const PACKAGE_FILE: &str = "game.cfgame";
const PROJECT_DIR: &str = "project";
const MAX_DECKS: usize = 500;
const MAX_DECK_NAME: usize = 80;
const MAX_PROFILE_NAME: usize = 40;
const PROFILE_FILE: &str = "profile.json";

pub(crate) fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// One installed game, as the library lists it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledGame {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub publisher: String,
    pub publisher_key: String,
    pub fingerprint: String,
    pub package_hash: String,
    pub deck_mode: DeckMode,
    pub premade_decks: usize,
    /// A version for testers: players can write reports to the creator.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tester: bool,
    /// Where the game looks for updates and news, if its creator set it up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_address: Option<String>,
    /// File name of the cover inside the game's folder.
    pub cover: Option<String>,
    pub published_at: String,
    pub installed_at: String,
}

/// What opening a `.cfgame` would do, before anything changes.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "action")]
pub enum InstallAction {
    /// Not in the library yet.
    Install,
    /// A newer version from the same publisher.
    Update { from: String },
    /// This exact package is already installed.
    AlreadyInstalled,
    /// Refused, with the reason (another publisher, an older version…).
    Refused { reason: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallCheck {
    pub manifest: GameManifest,
    pub fingerprint: String,
    pub package_hash: String,
    pub action: InstallAction,
}

/// A player's deck on disk: cards by their key in the game, so it survives updates.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct StoredDeck {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    cards: Vec<game::DeckCard>,
    /// The deck's leader, by card key (games with a leader rule).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    leader: Option<String>,
    #[serde(default, skip_serializing_if = "decks::DeckKind::is_primary")]
    kind: decks::DeckKind,
    /// Primary decks: the player's secondary deck built together with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    secondary: Option<String>,
    /// The game's format the deck is built for; none: the main one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    format_id: Option<String>,
    /// Which copies are foils or other versions, for the cards the player
    /// chose it for: card key -> print -> copies (see `setup::versions`).
    /// Cards not listed are chosen automatically.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    prints: Prints,
    /// Older decks: one foil shown for every copy, by card key.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    foils: std::collections::BTreeMap<String, String>,
    /// Box, sleeves, card back and playmat, by look id.
    #[serde(default, skip_serializing_if = "DeckStyle::is_empty")]
    style: DeckStyle,
    created_at: String,
    updated_at: String,
}

impl StoredDeck {
    /// Copies of a card in the deck, the leader included.
    fn copies(&self, key: &str) -> u32 {
        let n: u32 = self
            .cards
            .iter()
            .filter(|c| c.card == key)
            .map(|c| c.count)
            .sum();
        n + u32::from(self.leader.as_deref() == Some(key))
    }

    /// The player's choice for a card, if they made one.
    fn chosen(&self, key: &str) -> Option<BTreeMap<String, u32>> {
        self.prints.get(key).cloned().or_else(|| {
            let foil = self.foils.get(key)?;
            Some(BTreeMap::from([(foil.clone(), u32::MAX)]))
        })
    }
}

/// The foils and versions a player can use for up to `copies` copies of a
/// card, and whether they were earned. In a game with packs those are the
/// ones they own; without packs every version of a card is free to use.
fn usable_prints(
    state: &State,
    card_id: &str,
    owned: Option<&BTreeMap<String, u32>>,
    copies: u32,
) -> (BTreeMap<String, u32>, bool) {
    let Some(card) = state.cards.iter().find(|c| c.id == card_id) else {
        return Default::default();
    };
    let packs = &state.rules.packs;
    if !packs.enabled {
        return (
            versions::of_values(&card.values)
                .iter()
                .filter_map(|v| Some((versions::print_key(Some(&v.id), None)?, copies)))
                .collect(),
            false,
        );
    }
    let mut out = owned.cloned().unwrap_or_default();
    out.retain(|p, _| versions::print_exists(card, &packs.foils, p));
    (out, true)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeckStore {
    #[serde(default)]
    decks: Vec<StoredDeck>,
    /// How the player dressed premade decks, by deck name.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    premade_styles: std::collections::BTreeMap<String, DeckStyle>,
}

impl DeckStore {
    pub(crate) fn set_style(&mut self, deck: &PlayerDeck, style: &DeckStyle) {
        if deck.premade {
            self.premade_styles
                .insert(deck.deck.name.clone(), style.clone());
        } else if let Some(d) = self.decks.iter_mut().find(|d| d.id == deck.deck.id) {
            d.style = style.clone();
        }
    }
}

/// Give a premade deck and everything in it; what each card was before.
pub(crate) fn own_deck_cards(
    state: &State,
    store: &mut CollectionStore,
    by_id: &HashMap<String, String>,
    deck: &Deck,
) -> Vec<packs::PulledCard> {
    let mut cards = vec![];
    let mut entries = deck.cards.clone();
    if let Some(l) = &deck.leader_id {
        if !entries.iter().any(|e| &e.card_id == l) {
            entries.push(DeckEntry {
                card_id: l.clone(),
                count: 1,
            });
        }
    }
    for e in &entries {
        let Some(key) = by_id.get(&e.card_id) else {
            continue;
        };
        let before = store.cards.get(key).copied().unwrap_or(0);
        let now = before.saturating_add(e.count);
        store.cards.insert(key.clone(), now);
        // The deck's foils and versions come with it.
        if let Some(p) = deck.prints.get(&e.card_id) {
            let mine = store.foils.entry(key.clone()).or_default();
            for (print, n) in versions::cap(p, e.count) {
                let have = mine.entry(print).or_insert(0);
                *have = have.saturating_add(n);
            }
        }
        cards.push(packs::PulledCard {
            card_id: e.card_id.clone(),
            foil: None,
            version: None,
            new: before == 0 && !packs::everyone_has(&state.rules, &e.card_id),
            pulled: now,
        });
    }
    if !store.bought_decks.contains(&deck.name) {
        store.bought_decks.push(deck.name.clone());
    }
    cards
}

/// Cards a player has pulled from packs, by card key, so they survive updates.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CollectionStore {
    #[serde(default)]
    pub(crate) cards: std::collections::BTreeMap<String, u32>,
    /// Foils and other versions (counted in `cards` too), by card key then
    /// print (see `setup::versions`; a foil of the main card is its kind id).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) foils: std::collections::BTreeMap<String, std::collections::BTreeMap<String, u32>>,
    #[serde(default)]
    pub(crate) packs_opened: u64,
    /// Earned packs not opened yet (games that earn packs). Missing until
    /// the player first sees the Packs screen, when the starting packs are given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) packs_to_open: Option<u64>,
    /// Matches that already earned packs, by match seed (the newest last),
    /// so a match pays out once even after a restart or resume.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) rewarded: Vec<RewardRecord>,
    /// Money in the shop's currency. Missing until the player first sees
    /// the shop or the Packs screen, when the starting amount is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) currency: Option<u64>,
    /// Shop decks bought, by deck name (installed deck ids change with
    /// each install).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) bought_decks: Vec<String>,
    /// Pack id -> guarantee id -> packs opened since it last came true.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) guarantees: std::collections::BTreeMap<String, packs::PackCounters>,
    /// The crafting material.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub(crate) dust: u64,
    /// Other currencies, looks, titles, achievements and quests.
    #[serde(
        default,
        skip_serializing_if = "crate::progress::ProgressStore::is_empty"
    )]
    pub(crate) progress: crate::progress::ProgressStore,
}

fn is_zero_u64(n: &u64) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RewardRecord {
    key: String,
    packs: u32,
    won: bool,
    #[serde(default)]
    currency: u32,
}

/// What players see pack points called.
fn points_name(e: &crate::setup::model::PackEarning) -> String {
    if e.name.trim().is_empty() {
        "pack points".to_string()
    } else {
        e.name.clone()
    }
}

/// How many match rewards are remembered.
const MAX_REWARDED: usize = 200;

/// What a finished match earned (games that earn packs).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchReward {
    /// Pack points earned (0 when the game does not earn pack points).
    pub packs: u32,
    /// Player 1 won.
    pub won: bool,
    /// Pack points the player has now, this reward included.
    pub packs_to_open: u64,
    /// Why nothing was earned, when nothing was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The shop's currency earned (games with a shop).
    #[serde(skip_serializing_if = "is_zero")]
    pub currency: u32,
    /// The player's money now, this reward included; `None` without a shop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency_total: Option<u64>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// What buying a shop deck gave the player.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeckPurchase {
    pub deck_id: String,
    /// The deck's cards, each once, with how many copies the player has now.
    pub cards: Vec<packs::PulledCard>,
    pub status: PackStatus,
}

/// How a pack is paid for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackPayment {
    /// Pack points (free when the game does not earn pack points).
    #[default]
    Points,
    /// The pack's price, in its currency.
    Currency,
    /// A pack the player was given as a reward.
    Granted,
}

/// A deck the player can pick: premade decks are read-only.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDeck {
    #[serde(flatten)]
    pub deck: Deck,
    pub premade: bool,
    /// Cards of the deck that are no longer in this version of the game.
    pub missing_cards: u32,
    /// Cards whose foils and versions the player chose themselves (card
    /// ids); for the others `prints` was chosen automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chosen_prints: Vec<String>,
    /// Its box, sleeves, card back and playmat: the player's choice, or the
    /// creator's for a premade deck.
    #[serde(skip_serializing_if = "DeckStyle::is_empty")]
    pub style: DeckStyle,
}

/// What importing a deck file into the Player did.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDeckImport {
    pub deck: PlayerDeck,
    pub matched_by_name: Vec<String>,
    pub unmatched: Vec<String>,
    /// The file was made for another game (its name).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_source: Option<String>,
}

/// The player's profile as saved: one name for every game, and per game
/// what they picked from that game's choices, by stable key so a game
/// update keeps it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileStore {
    #[serde(default)]
    name: String,
    #[serde(default)]
    games: std::collections::BTreeMap<String, GameProfileStore>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameProfileStore {
    /// `asset:<path>` or a card key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    avatar: Option<String>,
    /// The id of the outline look around it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    /// A card key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    favorite_card: Option<String>,
}

/// The player's profile in one game, by ids of the installed game. A pick
/// that is no longer offered (an update removed it) reads as none.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerProfile {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_card_id: Option<String>,
    /// The outline around the avatar: a look the player has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favorite_card_id: Option<String>,
}

fn offers_outline(rules: &crate::setup::model::GameRules, id: &str) -> bool {
    (rules.progression.look(id)).is_some_and(|l| l.kind == LookKind::Outline)
}

/// Check a profile against what a game offers. `owned`: card ids the player
/// may use (None: every card). Errors are plain sentences.
pub fn check_profile(
    p: &PlayerProfile,
    rules: &crate::setup::model::GameRules,
    card_exists: &dyn Fn(&str) -> bool,
    owned: Option<&std::collections::HashSet<String>>,
) -> Result<PlayerProfile, String> {
    let o = &rules.front_end.profile;
    let name = p.name.trim().to_string();
    if name.chars().count() > MAX_PROFILE_NAME {
        return Err(format!(
            "a name can be at most {MAX_PROFILE_NAME} characters"
        ));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err("a name cannot contain control characters".into());
    }
    if p.avatar_asset_id.is_some() && p.avatar_card_id.is_some() {
        return Err("pick one avatar: an image or a card".into());
    }
    if let Some(a) = &p.avatar_asset_id {
        if !o.avatar_asset_ids.contains(a) {
            return Err("this game does not offer that avatar".into());
        }
    }
    let usable = |c: &str| card_exists(c) && owned.is_none_or(|s| s.contains(c));
    if let Some(c) = &p.avatar_card_id {
        if !o.card_avatars {
            return Err("this game does not let a card be your avatar".into());
        }
        if !usable(c) {
            return Err("you can only pick a card you have as your avatar".into());
        }
    }
    if let Some(id) = &p.outline_id {
        if !offers_outline(rules, id) {
            return Err("you do not have that outline".into());
        }
    }
    if let Some(t) = &p.title {
        if !o.titles.iter().any(|x| x.trim() == t) {
            return Err("this game does not offer that title".into());
        }
    }
    if let Some(c) = &p.favorite_card_id {
        if !o.favorite_card {
            return Err("this game has no favorite card".into());
        }
        if !usable(c) {
            return Err("you can only pick a card you have as your favorite".into());
        }
    }
    Ok(PlayerProfile { name, ..p.clone() })
}

/// The puzzles a player solved in a game, by their published keys, so they
/// stay solved when the game is updated.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PuzzleStore {
    solved: std::collections::BTreeSet<String>,
}

/// A puzzle as the Player lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerPuzzle {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    pub solved: bool,
    /// The player has reached it.
    pub open: bool,
}

/// What a player did with a game's tutorials, by their published keys.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct TutorialStore {
    /// The game asked once whether the player wants to learn it.
    offered: bool,
    done: std::collections::BTreeSet<String>,
}

/// The game's tutorials as the Player lists them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerTutorials {
    /// The player was not asked yet.
    pub offer: bool,
    pub tutorials: Vec<PlayerTutorial>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerTutorial {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    pub done: bool,
}

/// The Player's data folder.
#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
}

/// Folder names for game ids: they are already `a-z 0-9 . - _`.
fn folder_name(id: &str) -> CoreResult<String> {
    if id.is_empty()
        || id.len() > 120
        || !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
        || id.starts_with('.')
    {
        return Err(refuse(format!("\"{id}\" is not a valid game id")));
    }
    Ok(id.to_string())
}

impl Library {
    pub fn new(data_dir: &Path) -> Self {
        Library {
            root: data_dir.to_path_buf(),
        }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// `<folder>/<game id>.json`, for what is kept about a game.
    pub(crate) fn kept(&self, folder: &str, id: &str) -> CoreResult<PathBuf> {
        Ok((self.root.join(folder)).join(format!("{}.json", folder_name(id)?)))
    }

    fn games_dir(&self) -> PathBuf {
        self.root.join("games")
    }

    fn game_dir(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self.games_dir().join(folder_name(id)?))
    }

    fn decks_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("decks")
            .join(format!("{}.json", folder_name(id)?)))
    }

    fn limited_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("limited")
            .join(format!("{}.json", folder_name(id)?)))
    }

    fn puzzles_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("puzzles")
            .join(format!("{}.json", folder_name(id)?)))
    }

    fn tutorials_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("tutorials")
            .join(format!("{}.json", folder_name(id)?)))
    }

    /// Where the replays of a game's matches are kept.
    pub(crate) fn replays_dir(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self.root.join("replays").join(folder_name(id)?))
    }

    pub(crate) fn collection_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("collections")
            .join(format!("{}.json", folder_name(id)?)))
    }

    pub(crate) fn changes_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("changes")
            .join(format!("{}.json", folder_name(id)?)))
    }

    pub(crate) fn campaigns_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("campaigns")
            .join(format!("{}.json", folder_name(id)?)))
    }

    pub(crate) fn runs_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("runs")
            .join(format!("{}.json", folder_name(id)?)))
    }

    pub(crate) fn tournaments_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("tournaments")
            .join(format!("{}.json", folder_name(id)?)))
    }

    /// Every installed game, by name. Broken folders are skipped.
    pub fn list(&self) -> CoreResult<Vec<InstalledGame>> {
        let dir = self.games_dir();
        if !dir.exists() {
            return Ok(vec![]);
        }
        let mut out = vec![];
        for e in std::fs::read_dir(&dir).at(&dir)? {
            let e = e.at(&dir)?;
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let p = e.path().join(INSTALLED_FILE);
            match read_json::<InstalledGame>(&p) {
                Ok(g) if e.path().join(PROJECT_DIR).exists() => out.push(g),
                Ok(_) => tracing::warn!(game = %name, "installed game has no project; skipped"),
                Err(err) => {
                    tracing::warn!(game = %name, %err, "installed game unreadable; skipped")
                }
            }
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        Ok(out)
    }

    pub fn get(&self, id: &str) -> CoreResult<InstalledGame> {
        let p = self.game_dir(id)?.join(INSTALLED_FILE);
        if !p.exists() {
            return Err(CoreError::NotFound(format!("game {id}")));
        }
        read_json(&p)
    }

    /// The game's own `.cfgame`, as it was installed.
    pub fn package_path(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self.game_dir(id)?.join(PACKAGE_FILE))
    }

    /// The terms the game's creator wrote, read from the signed file.
    pub fn terms(&self, id: &str) -> CoreResult<Option<Terms>> {
        self.get(id)?;
        let m = game::read_manifest(&self.package_path(id)?)?;
        Ok(Terms::of_game(&m))
    }

    /// Path of the game's cover image, if it has one.
    pub fn cover_path(&self, id: &str) -> CoreResult<Option<PathBuf>> {
        let g = self.get(id)?;
        g.cover
            .map(|c| self.game_dir(id).map(|d| d.join(c)))
            .transpose()
    }

    fn action(&self, g: &VerifiedGame) -> InstallAction {
        match self.get(&g.manifest.id) {
            Err(_) => InstallAction::Install,
            Ok(installed) if installed.package_hash == g.package_hash => {
                InstallAction::AlreadyInstalled
            }
            Ok(installed) => {
                let current = GameManifest {
                    id: installed.id.clone(),
                    name: installed.name.clone(),
                    version: installed.version.clone(),
                    publisher: game::Publisher {
                        name: installed.publisher.clone(),
                        public_key: installed.publisher_key.clone(),
                    },
                    ..g.manifest.clone()
                };
                match publish::check_update(&current, &g.manifest) {
                    Ok(()) => InstallAction::Update {
                        from: installed.version,
                    },
                    Err(e) => InstallAction::Refused {
                        reason: crate::addons::message(e),
                    },
                }
            }
        }
    }

    /// Check a `.cfgame` and say what installing it would do. Changes nothing.
    pub fn check(&self, path: &Path) -> CoreResult<InstallCheck> {
        let g = game::read(path)?;
        Ok(InstallCheck {
            fingerprint: key::fingerprint(&g.manifest.publisher.public_key),
            package_hash: g.package_hash.clone(),
            action: self.action(&g),
            manifest: g.manifest,
        })
    }

    /// Install or update a game from a `.cfgame`. The installed version stays
    /// untouched until the new one is completely installed.
    pub fn install(&self, path: &Path, sandbox: &Sandbox) -> CoreResult<InstalledGame> {
        let bytes = std::fs::read(path).at(path)?;
        self.install_bytes(&bytes, &game::read_bytes(&bytes)?, sandbox)
    }

    fn install_bytes(
        &self,
        bytes: &[u8],
        g: &VerifiedGame,
        sandbox: &Sandbox,
    ) -> CoreResult<InstalledGame> {
        match self.action(g) {
            InstallAction::Refused { reason } => Err(refuse(reason)),
            InstallAction::AlreadyInstalled => self.get(&g.manifest.id),
            InstallAction::Install | InstallAction::Update { .. } => {
                self.put_in_library(g, bytes, sandbox)
            }
        }
    }

    /// Give a game installed by an older Player the ids every computer
    /// gives it now, which a match between two computers needs. The game is
    /// installed again from its own file, and a match saved on its table is
    /// kept. Returns whether anything had to be done. The game must not be
    /// open.
    pub fn share_ids(&self, id: &str, sandbox: &Sandbox) -> CoreResult<bool> {
        let project = self.open(id)?;
        let old = install::item_ids(&project, id)?;
        let is_shared = |((kind, key), item): (&(String, String), &String)| {
            kind != "card" || *item == install::shared_id(id, key)
        };
        if old.iter().all(is_shared) {
            return Ok(false);
        }
        let table = Bench::saved_path(&project);
        let saved: Option<serde_json::Value> = read_json(&table).ok();
        drop(project);
        let file = self.game_dir(id)?.join(PACKAGE_FILE);
        let bytes = std::fs::read(&file).at(&file)?;
        let g = game::read_bytes(&bytes)?;
        if g.package_hash != self.get(id)?.package_hash {
            return Err(refuse(
                "the installed game's file was changed; install the game again",
            ));
        }
        self.put_in_library(&g, &bytes, sandbox)?;
        if let Some(mut record) = saved {
            let project = self.open(id)?;
            let new = install::item_ids(&project, id)?;
            let ids: HashMap<&String, &String> = old
                .iter()
                .filter_map(|(key, was)| Some((was, new.get(key)?)))
                .collect();
            crate::feedback::rename_ids(&mut record, &|was| {
                ids.get(&was.to_string()).map(|s| s.to_string())
            });
            let table = Bench::saved_path(&project);
            if let Some(dir) = table.parent() {
                std::fs::create_dir_all(dir).at(dir)?;
            }
            write_json_atomic(&table, &record)?;
        }
        Ok(true)
    }

    fn put_in_library(
        &self,
        g: &VerifiedGame,
        bytes: &[u8],
        sandbox: &Sandbox,
    ) -> CoreResult<InstalledGame> {
        let id = folder_name(&g.manifest.id)?;
        let games = self.games_dir();
        std::fs::create_dir_all(&games).at(&games)?;
        let staging = games.join(format!(".staging-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir(&staging).at(&staging)?;
        let result = (|| -> CoreResult<InstalledGame> {
            // The project folder is named by the game; move it to `project/`.
            let installed = publish::install_game(g, &staging.join("tmp"), sandbox)?;
            let built = installed.project.root().to_path_buf();
            drop(installed);
            std::fs::rename(&built, staging.join(PROJECT_DIR)).at(&built)?;
            let _ = std::fs::remove_dir_all(staging.join("tmp"));
            std::fs::write(staging.join(PACKAGE_FILE), bytes).at(&staging)?;
            let cover = match &g.cover {
                Some((t, b)) => {
                    let name = format!("cover.{}", t.extension());
                    std::fs::write(staging.join(&name), b).at(&staging)?;
                    Some(name)
                }
                None => None,
            };
            let m = &g.manifest;
            let info = InstalledGame {
                id: m.id.clone(),
                name: m.name.clone(),
                version: m.version.clone(),
                description: m.description.clone(),
                publisher: m.publisher.name.clone(),
                publisher_key: m.publisher.public_key.clone(),
                fingerprint: key::fingerprint(&m.publisher.public_key),
                package_hash: g.package_hash.clone(),
                deck_mode: m.decks,
                premade_decks: g.decks.iter().filter(|d| !d.campaign).count(),
                tester: m.tester,
                live_address: (m.live.as_ref())
                    .and_then(|l| crate::updates::check_address(&l.address).ok()),
                cover,
                published_at: m.published_at.clone(),
                installed_at: now_iso(),
            };
            write_json_atomic(&staging.join(INSTALLED_FILE), &info)?;
            Ok(info)
        })();
        let info = match result {
            Ok(i) => i,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(e);
            }
        };
        // What the update brings. Not worth failing an update over.
        let target = games.join(&id);
        let news = self.update_news(g, &target.join(PROJECT_DIR), &staging.join(PROJECT_DIR));
        // Swap: the old version is moved aside, then removed.
        let old = games.join(format!(".old-{}", uuid::Uuid::new_v4().simple()));
        if target.exists() {
            std::fs::rename(&target, &old).at(&target)?;
        }
        if let Err(e) = std::fs::rename(&staging, &target) {
            if old.exists() {
                let _ = std::fs::rename(&old, &target);
            }
            let _ = std::fs::remove_dir_all(&staging);
            return Err(CoreError::io(&target, e));
        }
        let _ = std::fs::remove_dir_all(&old);
        if let Some(v) = news {
            if let Err(e) = self.record_changes(&g.manifest.id, v) {
                tracing::warn!(error = %e, "what's new was not saved");
            }
        }
        Ok(info)
    }

    /// What replacing the installed game (if any) with `g` changes for its
    /// player.
    fn update_news(&self, g: &VerifiedGame, old: &Path, new: &Path) -> Option<VersionChanges> {
        let id = &g.manifest.id;
        let from = self.get(id).ok()?.version;
        let sheets = whats_new::installed_sheet(old, id)
            .and_then(|a| Ok((a, whats_new::installed_sheet(new, id)?)));
        if let Err(e) = &sheets {
            tracing::warn!(error = %e, "the two versions could not be compared");
        }
        whats_new::update_changes(
            &from,
            &g.manifest.version,
            g.manifest.whats_new.as_ref(),
            sheets.as_ref().ok().map(|(a, b)| (a, b)),
        )
    }

    // ------------------------------------------------------ live updates

    fn live_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("live")
            .join(format!("{}.json", folder_name(id)?)))
    }

    fn load_live(&self, g: &InstalledGame) -> CoreResult<PlayerLive> {
        let p = self.live_file(&g.id)?;
        let fresh = PlayerLive {
            publisher_key: g.publisher_key.clone(),
            ..PlayerLive::default()
        };
        if !p.exists() {
            return Ok(fresh);
        }
        // Nothing here is worth keeping a game from opening.
        let s: PlayerLive = read_json(&p).unwrap_or_else(|e| {
            tracing::warn!(id = %g.id, error = %e, "what was known about updates is unreadable");
            fresh.clone()
        });
        Ok(if s.publisher_key == g.publisher_key {
            s
        } else {
            fresh
        })
    }

    fn save_live(&self, id: &str, s: &PlayerLive) -> CoreResult<()> {
        let p = self.live_file(id)?;
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).at(d)?;
        }
        write_json_atomic(&p, s)
    }

    fn live_game(&self, id: &str) -> CoreResult<(InstalledGame, String)> {
        let g = self.get(id)?;
        let address = (g.live_address.clone())
            .ok_or_else(|| refuse("this game has no live updates; ask its creator"))?;
        Ok((g, address))
    }

    /// What is known about the game's updates, without looking online.
    /// `None`: its creator did not set them up.
    pub fn live(&self, id: &str) -> CoreResult<Option<LiveView>> {
        let g = self.get(id)?;
        let Some(address) = &g.live_address else {
            return Ok(None);
        };
        let s = self.load_live(&g)?;
        let table = self.game_dir(id)?.join(PROJECT_DIR).join("matches");
        let f = s.file.as_ref();
        let checks = f.map(|f| f.checks.clone()).unwrap_or_default();
        let update = (f.map(|f| &f.release))
            .filter(|r| updates::is_newer(&r.version, &g.version))
            .map(|r| UpdateOffer {
                version: r.version.clone(),
                notes: r.notes.clone(),
                size: r.size,
                needs_newer_player: !updates::can_play(&r.min_app_version),
                unfinished_match: table.join("table.json").exists(),
            });
        let news = (f.into_iter().flat_map(|f| &f.news))
            .map(|n| SeenNews {
                unread: !s.read.contains(&n.id),
                item: n.clone(),
            })
            .collect();
        Ok(Some(LiveView {
            host: updates::host_of(address).into(),
            allowed: s.allowed,
            checked_at: s.checked_at,
            update,
            news,
            checks,
            switched: false,
        }))
    }

    /// Whether the creator wants the address looked at again before an
    /// online match or when a shop opens.
    pub fn live_checks_again(&self, id: &str) -> CoreResult<bool> {
        Ok((self.live(id)?).is_some_and(|l| l.allowed == Some(true) && l.checks.again))
    }

    /// Whether this copy may begin an online match, by what is known now:
    /// its file is the one its publisher signed, and it is new enough.
    pub fn live_ready_for_match(&self, id: &str) -> CoreResult<()> {
        let g = self.get(id)?;
        let Some(live) = self.live(id)?.filter(|l| l.allowed == Some(true)) else {
            return Ok(());
        };
        if live.checks.again {
            let whole = game::read(&self.game_dir(id)?.join(PACKAGE_FILE))
                .is_ok_and(|v| v.package_hash == g.package_hash);
            if !whole {
                return Err(refuse(
                    "this copy of the game was changed or is damaged; install it again before you play online",
                ));
            }
        }
        match live.update.filter(|_| live.checks.newest_only) {
            Some(u) => Err(refuse(format!(
                "version {} is out, and online matches need it; update the game first",
                u.version
            ))),
            None => Ok(()),
        }
    }

    /// The player's answer to whether this game may look online.
    pub fn live_allow(&self, id: &str, on: bool) -> CoreResult<()> {
        let (g, _) = self.live_game(id)?;
        let mut s = self.load_live(&g)?;
        s.allowed = Some(on);
        self.save_live(id, &s)
    }

    /// The address to look at. Refused unless the player agreed.
    pub fn live_address(&self, id: &str) -> CoreResult<String> {
        let (g, address) = self.live_game(id)?;
        if self.load_live(&g)?.allowed != Some(true) {
            return Err(refuse("this game may not look online"));
        }
        Ok(address)
    }

    /// Take in a downloaded live file. One that was not signed by the
    /// game's publisher, or is older than the last one, changes nothing.
    pub fn live_found(&self, id: &str, bytes: &[u8]) -> CoreResult<()> {
        let (g, _) = self.live_game(id)?;
        let f = updates::open_live_file(bytes, id, &g.publisher_key)?;
        let mut s = self.load_live(&g)?;
        if s.file.as_ref().is_some_and(|o| f.sequence < o.sequence) {
            return Err(refuse(
                "the update file at the game's web address is older than the last one",
            ));
        }
        // A file without news may only mean that updates are off for now.
        if !f.news.is_empty() {
            s.read.retain(|r| f.news.iter().any(|n| n.id == *r));
        }
        s.checked_at = Some(now_iso());
        s.file = Some(f);
        self.save_live(id, &s)
    }

    /// The player has seen the news.
    pub fn live_news_read(&self, id: &str) -> CoreResult<()> {
        let (g, _) = self.live_game(id)?;
        let mut s = self.load_live(&g)?;
        s.read = (s.file.iter().flat_map(|f| &f.news))
            .map(|n| n.id.clone())
            .collect();
        self.save_live(id, &s)
    }

    /// The newer version to download.
    pub fn live_release(&self, id: &str) -> CoreResult<Release> {
        let (g, _) = self.live_game(id)?;
        let r = (self.load_live(&g)?.file.map(|f| f.release))
            .filter(|r| updates::is_newer(&r.version, &g.version))
            .ok_or_else(|| refuse("this is already the newest version"))?;
        if !updates::can_play(&r.min_app_version) {
            return Err(refuse(format!(
                "version {} needs a newer Homebrew Player",
                r.version
            )));
        }
        Ok(r)
    }

    /// Install a downloaded update, with every check a file opened by hand
    /// gets. The game must not be open.
    pub fn live_install(
        &self,
        id: &str,
        release: &Release,
        bytes: &[u8],
        sandbox: &Sandbox,
    ) -> CoreResult<InstalledGame> {
        let v = updates::check_release(release, bytes)?;
        if v.manifest.id != id {
            return Err(refuse("the downloaded game is a different game"));
        }
        self.install_bytes(bytes, &v, sandbox)
    }

    /// Bring the game's events and shop items to where its creator last
    /// switched them, or back once the player no longer wants that. Returns
    /// whether anything changed.
    pub fn live_apply(&self, id: &str, project: &Project) -> CoreResult<bool> {
        let g = self.get(id)?;
        let s = self.load_live(&g)?;
        let on = g.live_address.is_some() && s.allowed == Some(true);
        let switches = (s.file.filter(|_| on))
            .map(|f| f.switches)
            .unwrap_or_default();
        let kept = self.game_dir(id)?.join(updates::RULES_FILE);
        updates::switch_rules(project, &kept, &switches)
    }

    /// Remove an installed game. The player's own decks for it are kept, so
    /// installing it again brings them back.
    pub fn remove(&self, id: &str) -> CoreResult<()> {
        let dir = self.game_dir(id)?;
        if !dir.exists() {
            return Err(CoreError::NotFound(format!("game {id}")));
        }
        let trash = self
            .games_dir()
            .join(format!(".old-{}", uuid::Uuid::new_v4().simple()));
        std::fs::rename(&dir, &trash).at(&dir)?;
        let _ = std::fs::remove_dir_all(&trash);
        Ok(())
    }

    /// Open an installed game's project for play.
    pub fn open(&self, id: &str) -> CoreResult<Project> {
        let root = self.game_dir(id)?.join(PROJECT_DIR);
        if !root.exists() {
            return Err(CoreError::NotFound(format!("game {id}")));
        }
        Project::open(
            &root,
            OpenOptions {
                backup_on_open: false,
                keep_backups: 0,
            },
        )
    }

    // -------------------------------------------------------------- decks

    pub(crate) fn load_decks(&self, id: &str) -> CoreResult<DeckStore> {
        let p = self.decks_file(id)?;
        if !p.exists() {
            return Ok(DeckStore::default());
        }
        read_json(&p)
    }

    pub(crate) fn save_decks(&self, id: &str, store: &DeckStore) -> CoreResult<()> {
        write_json_atomic(&self.decks_file(id)?, store)
    }

    /// Card key -> card id in the installed game, and back.
    pub(crate) fn card_maps(
        project: &Project,
        game_id: &str,
    ) -> CoreResult<(HashMap<String, String>, HashMap<String, String>)> {
        let ids = install::item_ids(project, game_id)?;
        let mut by_key = HashMap::new();
        let mut by_id = HashMap::new();
        for ((kind, key), id) in ids {
            if kind == "card" {
                by_id.insert(id.clone(), key.clone());
                by_key.insert(key, id);
            }
        }
        Ok((by_key, by_id))
    }

    // ------------------------------------------------------------ profile

    fn load_profile(&self) -> CoreResult<ProfileStore> {
        let p = self.root.join(PROFILE_FILE);
        if !p.exists() {
            return Ok(ProfileStore::default());
        }
        // A damaged profile is not worth refusing the game over.
        Ok(read_json(&p).unwrap_or_default())
    }

    /// Item keys and ids of one kind in an installed game.
    pub(crate) fn key_maps(
        project: &Project,
        game_id: &str,
        kind: &str,
    ) -> CoreResult<(HashMap<String, String>, HashMap<String, String>)> {
        let mut by_key = HashMap::new();
        let mut by_id = HashMap::new();
        for ((k, key), id) in install::item_ids(project, game_id)? {
            if k == kind {
                by_id.insert(id.clone(), key.clone());
                by_key.insert(key, id);
            }
        }
        Ok((by_key, by_id))
    }

    /// The player's profile in a game. Picks the game no longer offers
    /// (after an update) are left out.
    pub fn profile(&self, game_id: &str, project: &Project) -> CoreResult<PlayerProfile> {
        let store = self.load_profile()?;
        let g = store.games.get(game_id).cloned().unwrap_or_default();
        let (cards, _) = Self::key_maps(project, game_id, "card")?;
        let (assets, _) = Self::key_maps(project, game_id, "asset")?;
        let state = State::load(&project.db().conn())?;
        let rules = self.offered(game_id, &state)?;
        let o = &rules.front_end.profile;
        let mut out = PlayerProfile {
            name: store.name,
            ..Default::default()
        };
        if let Some(a) = &g.avatar {
            if let Some(id) = assets.get(a).filter(|id| o.avatar_asset_ids.contains(id)) {
                out.avatar_asset_id = Some(id.clone());
            } else if let Some(id) = cards.get(a).filter(|_| o.card_avatars) {
                out.avatar_card_id = Some(id.clone());
            }
        }
        out.outline_id = g.outline.filter(|id| offers_outline(&rules, id));
        out.title = g.title.filter(|t| o.titles.iter().any(|x| x.trim() == t));
        out.favorite_card_id = g
            .favorite_card
            .and_then(|k| cards.get(&k).cloned())
            .filter(|_| o.favorite_card);
        Ok(out)
    }

    /// Save the player's profile: the name for every game, the rest for this one.
    pub fn save_profile(
        &self,
        game_id: &str,
        project: &Project,
        input: &PlayerProfile,
    ) -> CoreResult<PlayerProfile> {
        let state = State::load(&project.db().conn())?;
        let (_, card_keys) = Self::key_maps(project, game_id, "card")?;
        let (_, asset_keys) = Self::key_maps(project, game_id, "asset")?;
        let owned: Option<std::collections::HashSet<String>> =
            if packs::cards_can_be_locked(&state.rules) {
                let pulled = self.pulled(game_id, project)?;
                Some(
                    packs::ownership(&state, &pulled, &Default::default())
                        .into_iter()
                        .filter(|c| c.allowed != Some(0))
                        .map(|c| c.card_id)
                        .collect(),
                )
            } else {
                None
            };
        let p = check_profile(
            input,
            &self.offered(game_id, &state)?,
            &|c| card_keys.contains_key(c),
            owned.as_ref(),
        )
        .map_err(refuse)?;
        let mut store = self.load_profile()?;
        store.name = p.name.clone();
        let g = store.games.entry(game_id.to_string()).or_default();
        g.avatar = p
            .avatar_asset_id
            .as_ref()
            .and_then(|a| asset_keys.get(a).cloned())
            .or_else(|| {
                p.avatar_card_id
                    .as_ref()
                    .and_then(|c| card_keys.get(c).cloned())
            });
        g.outline = p.outline_id.clone();
        g.title = p.title.clone();
        g.favorite_card = p
            .favorite_card_id
            .as_ref()
            .and_then(|c| card_keys.get(c).cloned());
        write_json_atomic(&self.root.join(PROFILE_FILE), &store)?;
        self.profile(game_id, project)
    }

    // -------------------------------------------------------------- packs

    /// Everything the player did in a game, gone (see [`crate::preview`]).
    pub(crate) fn forget_player(&self, id: &str) -> CoreResult<()> {
        for f in [
            self.collection_file(id)?,
            self.decks_file(id)?,
            self.stats_file(id)?,
            self.limited_file(id)?,
            self.puzzles_file(id)?,
            self.tutorials_file(id)?,
            self.campaigns_file(id)?,
            self.runs_file(id)?,
            self.tournaments_file(id)?,
        ] {
            if f.exists() {
                std::fs::remove_file(&f).at(&f)?;
            }
        }
        Ok(())
    }

    pub(crate) fn load_collection(&self, id: &str) -> CoreResult<CollectionStore> {
        let p = self.collection_file(id)?;
        if !p.exists() {
            return Ok(CollectionStore::default());
        }
        read_json(&p)
    }

    /// Copies pulled, by card id in the installed game.
    pub fn pulled(&self, game_id: &str, project: &Project) -> CoreResult<HashMap<String, u32>> {
        let (by_key, _) = Self::card_maps(project, game_id)?;
        Ok(self
            .load_collection(game_id)?
            .cards
            .into_iter()
            .filter_map(|(k, n)| by_key.get(&k).map(|id| (id.clone(), n)))
            .collect())
    }

    /// Foils and other versions owned, by card id in the installed game.
    pub fn foils(&self, game_id: &str, project: &Project) -> CoreResult<packs::FoilCopies> {
        let (by_key, _) = Self::card_maps(project, game_id)?;
        Ok(self
            .load_collection(game_id)?
            .foils
            .into_iter()
            .filter_map(|(k, n)| by_key.get(&k).map(|id| (id.clone(), n)))
            .collect())
    }

    pub fn pack_status(&self, game_id: &str, project: &Project) -> CoreResult<PackStatus> {
        let state = State::load(&project.db().conn())?;
        let owned = self.holdings(game_id, project)?;
        let mut store = self.load_collection(game_id)?;
        let rules = &state.rules.packs;
        let earning = rules.enabled && rules.earning.enabled;
        let shop = rules.enabled && rules.shop.enabled;
        let before = store.clone();
        store.settle(&state.rules);
        let mut changed = store != before;
        if earning && store.packs_to_open.is_none() {
            // A new player (or a game that just started earning packs).
            store.packs_to_open = Some(rules.earning.starting_packs as u64);
            changed = true;
        }
        if shop && store.currency.is_none() {
            store.currency = Some(rules.shop.currency.starting as u64);
            changed = true;
        }
        if changed {
            write_json_atomic(&self.collection_file(game_id)?, &store)?;
        }
        let mut bought_decks = vec![];
        let mut shop_decks = vec![];
        if shop {
            let all = decks::list(project.db())?;
            bought_decks = all
                .iter()
                .filter(|d| store.bought_decks.contains(&d.name))
                .map(|d| d.id.clone())
                .collect();
            for item in &rules.shop.decks {
                let Some(d) = all.iter().find(|d| d.id == item.deck_id) else {
                    continue;
                };
                shop_decks.push(packs::ShopDeckView {
                    deck_id: d.id.clone(),
                    name: d.name.clone(),
                    description: d.description.clone(),
                    price: item.price,
                    currency: item.currency.clone(),
                    card_count: d.cards.iter().map(|e| e.count).sum(),
                    cover_card_id: d
                        .leader_id
                        .clone()
                        .or_else(|| d.cards.first().map(|e| e.card_id.clone())),
                    card_ids: d.cards.iter().map(|e| e.card_id.clone()).collect(),
                    bought: store.bought_decks.contains(&d.name),
                    dates: item.dates.clone(),
                });
            }
        }
        Ok(PackStatus {
            some_locked: packs::cards_can_be_locked(&state.rules),
            enabled: rules.enabled,
            packs_opened: store.packs_opened,
            cards: packs::ownership(&state, &owned.cards, &owned.foils),
            packs_to_open: if earning { store.packs_to_open } else { None },
            earning: rules.earning.clone(),
            currency: if shop { store.currency } else { None },
            bought_decks,
            shop_decks,
            guarantees: if rules.enabled {
                packs::guarantee_status(&state, &owned)
            } else {
                vec![]
            },
            crafting: crafting::status(&state, &owned),
            money: store.money(&state.rules),
            granted: store.progress.packs.clone(),
        })
    }

    /// Everything packs and crafting change, by card id in the installed game.
    fn holdings(&self, game_id: &str, project: &Project) -> CoreResult<packs::Holdings> {
        let store = self.load_collection(game_id)?;
        Ok(packs::Holdings {
            cards: self.pulled(game_id, project)?,
            foils: self.foils(game_id, project)?,
            guarantees: store.guarantees,
            dust: store.dust,
        })
    }

    /// Write holdings back. Cards that are not in this version of the game
    /// keep what the player had of them.
    fn store_holdings(
        store: &mut CollectionStore,
        by_id: &HashMap<String, String>,
        owned: &packs::Holdings,
    ) {
        for (id, key) in by_id {
            match owned.cards.get(id).copied().unwrap_or(0) {
                0 => store.cards.remove(key),
                n => store.cards.insert(key.clone(), n),
            };
            match owned.foils.get(id).filter(|f| !f.is_empty()) {
                None => store.foils.remove(key),
                Some(f) => store.foils.insert(key.clone(), f.clone()),
            };
        }
        store.guarantees = owned.guarantees.clone();
        store.dust = owned.dust;
    }

    /// Break cards down or make one (games with crafting).
    pub fn craft(
        &self,
        game_id: &str,
        project: &Project,
        action: &CraftAction,
    ) -> CoreResult<CraftOutcome> {
        let state = State::load(&project.db().conn())?;
        let mut owned = self.holdings(game_id, project)?;
        let (gained, spent) = action.run(&state, &mut owned)?;
        let (_, by_id) = Self::card_maps(project, game_id)?;
        let mut store = self.load_collection(game_id)?;
        Self::store_holdings(&mut store, &by_id, &owned);
        let made = u32::from(matches!(action, CraftAction::Make { .. }));
        crate::progress::happened(&state, &mut store, &by_id, &Happening::Crafted(made));
        write_json_atomic(&self.collection_file(game_id)?, &store)?;
        // A deck cannot go on showing a foil the player no longer has.
        let mut decks = self.load_decks(game_id)?;
        let mut changed = false;
        for d in &mut decks.decks {
            let before = d.foils.len();
            d.foils.retain(|card, kind| {
                store
                    .foils
                    .get(card)
                    .and_then(|f| f.get(kind))
                    .is_some_and(|n| *n > 0)
            });
            changed |= d.foils.len() != before;
        }
        if changed {
            self.save_decks(game_id, &decks)?;
        }
        Ok(CraftOutcome {
            gained,
            spent,
            status: self.pack_status(game_id, project)?,
            collection: None,
        })
    }

    /// Buy a premade deck from the shop: the player pays its price, gets
    /// the deck, and owns its cards (in "copies" games, the deck's copies
    /// are added to theirs).
    pub fn buy_deck(
        &self,
        game_id: &str,
        project: &Project,
        deck_id: &str,
    ) -> CoreResult<DeckPurchase> {
        let state = State::load(&project.db().conn())?;
        let shop = &state.rules.packs.shop;
        if !shop.enabled || !state.rules.packs.enabled {
            return Err(refuse("this game has no shop"));
        }
        let Some(item) = shop.decks.iter().find(|d| d.deck_id == deck_id) else {
            return Err(refuse("that deck is not for sale"));
        };
        let deck = decks::get(project.db(), deck_id)?;
        let mut store = self.load_collection(game_id)?;
        if store.bought_decks.contains(&deck.name) {
            return Err(refuse(format!("you already have \"{}\"", deck.name)));
        }
        if !item.dates.now() {
            return Err(refuse(format!("\"{}\" is not on sale today", deck.name)));
        }
        store.pay(
            &state.rules,
            &item.currency,
            item.price as u64,
            &format!("\"{}\"", deck.name),
        )?;
        let (_, by_id) = Self::card_maps(project, game_id)?;
        let deck = decks::with_pair(&deck, &decks::list(project.db())?);
        let cards = own_deck_cards(&state, &mut store, &by_id, &deck);
        crate::progress::happened(&state, &mut store, &by_id, &Happening::Cards);
        write_json_atomic(&self.collection_file(game_id)?, &store)?;
        Ok(DeckPurchase {
            deck_id: deck_id.to_string(),
            cards,
            status: self.pack_status(game_id, project)?,
        })
    }

    // --------------------------------------------------------- statistics

    fn stats_file(&self, id: &str) -> CoreResult<PathBuf> {
        Ok(self
            .root
            .join("stats")
            .join(format!("{}.json", folder_name(id)?)))
    }

    fn load_stats(&self, id: &str) -> CoreResult<PlayerStats> {
        let p = self.stats_file(id)?;
        if !p.exists() {
            return Ok(PlayerStats::default());
        }
        read_json(&p)
    }

    /// The player's record in a game, with cards by id. Cards this version
    /// of the game no longer has are left out.
    pub fn stats(&self, game_id: &str, project: &Project) -> CoreResult<PlayerStats> {
        let (by_key, _) = Self::card_maps(project, game_id)?;
        let mut s = self.load_stats(game_id)?;
        s.cards = s
            .cards
            .into_iter()
            .filter_map(|(k, v)| by_key.get(&k).map(|id| (id.clone(), v)))
            .collect();
        s.counted.clear();
        Ok(s)
    }

    /// Forget the player's record in a game. The match that just ended does
    /// not come back into it.
    pub fn clear_stats(&self, game_id: &str) -> CoreResult<()> {
        let counted = self.load_stats(game_id)?.counted;
        write_json_atomic(
            &self.stats_file(game_id)?,
            &PlayerStats {
                counted,
                ..Default::default()
            },
        )
    }

    /// The deck a match was played with, as (key, name): the player's own
    /// decks by id, premade ones by name, since installed ids change.
    fn deck_of(
        &self,
        game_id: &str,
        project: &Project,
        f: &MatchFacts,
    ) -> CoreResult<(String, String)> {
        for d in self.decks(game_id, project)? {
            let mut cards: std::collections::BTreeMap<&str, u32> = Default::default();
            for e in &d.deck.cards {
                *cards.entry(e.card_id.as_str()).or_default() += e.count;
            }
            let same = cards.len() == f.deck.len()
                && cards.iter().all(|(id, n)| f.deck.get(*id) == Some(n))
                && (f.leader.is_none() || f.leader == d.deck.leader_id);
            if same {
                let key = if d.premade {
                    format!("premade:{}", d.deck.name)
                } else {
                    d.deck.id.clone()
                };
                return Ok((key, d.deck.name));
            }
        }
        if let Some(ev) = self.load_event(game_id, project)? {
            let mut cards: std::collections::BTreeMap<&str, u32> = Default::default();
            for e in &ev.deck {
                *cards.entry(e.card_id.as_str()).or_default() += e.count;
            }
            if cards.len() == f.deck.len() && cards.iter().all(|(id, n)| f.deck.get(*id) == Some(n))
            {
                return Ok(("limited".into(), "Sealed and draft decks".into()));
            }
        }
        Ok(("other".into(), "Other decks".into()))
    }

    /// Everything a finished match changes for the player: its reward and
    /// the player's record. Safe to call after every command and again
    /// after a restart; a match counts once.
    pub fn match_ended(
        &self,
        game_id: &str,
        project: &Project,
        game: &crate::engine::Game,
    ) -> CoreResult<Option<MatchReward>> {
        // Puzzles and tutorials can be played again and again; they count
        // for nothing.
        if crate::engine::puzzle::is_puzzle(game.record())
            || crate::engine::tutorial::is_tutorial(game.record())
        {
            return Ok(None);
        }
        if let Some(f) = crate::stats::facts(game) {
            // A damaged record must not cost the player their reward.
            if let Err(e) = self.count_match(game_id, project, &f) {
                tracing::warn!("could not add the match to the player's record: {e}");
            }
            if let Err(e) = self.progress_match(game_id, project, &f) {
                tracing::warn!("could not count the match for the player's goals: {e}");
            }
            if let Err(e) = self.campaign_match(game_id, project, &f) {
                tracing::warn!("could not count the match for the campaign: {e}");
            }
            if let Err(e) = self.run_match(game_id, project, game) {
                tracing::warn!("could not count the match for the run: {e}");
            }
            if let Err(e) = self.tournament_match(game_id, project, &f) {
                tracing::warn!("could not count the match for the tournament: {e}");
            }
        }
        self.reward_match(game_id, project, game)
    }

    fn count_match(&self, game_id: &str, project: &Project, f: &MatchFacts) -> CoreResult<()> {
        let mut s = self.load_stats(game_id)?;
        if s.has_counted(&f.key) {
            return Ok(());
        }
        let (key, name) = self.deck_of(game_id, project, f)?;
        let (_, by_id) = Self::card_maps(project, game_id)?;
        s.count(f, (&key, &name), &now_iso(), &|id| by_id.get(id).cloned());
        write_json_atomic(&self.stats_file(game_id)?, &s)
    }

    /// Give a finished match its packs (games that earn packs). Safe to call
    /// again: a match pays out once, by its seed, and an unfinished match or
    /// a game that does not earn packs gives `None`. Player 1 is the player
    /// whose result counts.
    pub fn reward_match(
        &self,
        game_id: &str,
        project: &Project,
        game: &crate::engine::Game,
    ) -> CoreResult<Option<MatchReward>> {
        use crate::engine::Status;
        let Status::Finished { winners, .. } = &game.state().status else {
            return Ok(None);
        };
        // Puzzles and tutorials can be played again and again; they earn
        // nothing.
        if crate::engine::puzzle::is_puzzle(game.record())
            || crate::engine::tutorial::is_tutorial(game.record())
        {
            return Ok(None);
        }
        let rules = State::load(&project.db().conn())?.rules.packs;
        let earning = rules.enabled && rules.earning.enabled;
        let shop = rules.enabled && rules.shop.enabled;
        if !earning && !shop {
            return Ok(None);
        }
        let e = &rules.earning;
        let c = &rules.shop.currency;
        let key = game.record().setup.seed.to_string();
        let mut store = self.load_collection(game_id)?;
        let start = store.packs_to_open.unwrap_or(e.starting_packs as u64);
        let money = store.currency.unwrap_or(c.starting as u64);
        if let Some(r) = store.rewarded.iter().find(|r| r.key == key) {
            return Ok(Some(MatchReward {
                packs: r.packs,
                won: r.won,
                packs_to_open: if earning { start } else { 0 },
                note: None,
                currency: r.currency,
                currency_total: shop.then_some(money),
            }));
        }
        let won = winners.contains(&0);
        let turns = game.state().turn;
        let mut note = None;
        let packs = if !earning {
            0
        } else if turns < e.min_turns {
            note = Some(format!(
                "Matches earn {} from turn {} on; this one ended on turn {turns}.",
                if e.name.is_empty() { "packs" } else { &e.name },
                e.min_turns
            ));
            0
        } else {
            (if won { e.per_win } else { e.per_loss }).saturating_add(e.per_match)
        };
        let currency = if !shop {
            0
        } else if turns < c.min_turns {
            if note.is_none() {
                note = Some(format!(
                    "Matches earn {} from turn {} on; this one ended on turn {turns}.",
                    c.name, c.min_turns
                ));
            }
            0
        } else {
            (if won { c.per_win } else { c.per_loss }).saturating_add(c.per_match)
        };
        let total = start.saturating_add(packs as u64);
        if earning {
            store.packs_to_open = Some(total);
        }
        let money = money.saturating_add(currency as u64);
        if shop {
            store.currency = Some(money);
        }
        store.rewarded.push(RewardRecord {
            key,
            packs,
            won,
            currency,
        });
        if store.rewarded.len() > MAX_REWARDED {
            let extra = store.rewarded.len() - MAX_REWARDED;
            store.rewarded.drain(..extra);
        }
        write_json_atomic(&self.collection_file(game_id)?, &store)?;
        Ok(Some(MatchReward {
            packs,
            won,
            packs_to_open: if earning { total } else { 0 },
            note,
            currency,
            currency_total: shop.then_some(money),
        }))
    }

    /// Buy `count` packs with the shop's currency and keep them closed; they
    /// wait with the packs from rewards until the player opens them.
    pub fn buy_packs(
        &self,
        game_id: &str,
        project: &Project,
        pack_id: &str,
        count: u32,
    ) -> CoreResult<PackStatus> {
        let state = State::load(&project.db().conn())?;
        let rules = &state.rules.packs;
        if !rules.shop.enabled || !rules.enabled {
            return Err(refuse("this game has no shop"));
        }
        if !(1..=MAX_BUY_AT_ONCE).contains(&count) {
            return Err(refuse(format!(
                "buy 1 to {MAX_BUY_AT_ONCE} packs at a time"
            )));
        }
        let pack = (rules.packs.iter())
            .find(|p| p.id == pack_id)
            .ok_or_else(|| CoreError::NotFound(format!("pack {pack_id}")))?;
        let Some(each) = pack.price.filter(|_| !pack.campaign_only) else {
            return Err(refuse(format!("\"{}\" is not sold in the shop", pack.name)));
        };
        if !pack.dates.now() {
            return Err(refuse(format!("\"{}\" cannot be had today", pack.name)));
        }
        let mut store = self.load_collection(game_id)?;
        let cost = each as u64 * count as u64;
        store.pay(&state.rules, &pack.price_currency, cost, "this")?;
        *store.progress.packs.entry(pack_id.to_string()).or_insert(0) += count;
        write_json_atomic(&self.collection_file(game_id)?, &store)?;
        self.pack_status(game_id, project)
    }

    /// Open one pack and add its cards to the player's collection.
    pub fn open_pack(
        &self,
        game_id: &str,
        project: &Project,
        pack_id: &str,
    ) -> CoreResult<PackOpening> {
        self.open_packs(game_id, project, pack_id, 1)
    }

    /// Open `count` packs of the same kind at once (1 to [`MAX_OPEN_AT_ONCE`]).
    pub fn open_packs(
        &self,
        game_id: &str,
        project: &Project,
        pack_id: &str,
        count: u32,
    ) -> CoreResult<PackOpening> {
        self.open_packs_paying(game_id, project, pack_id, count, PackPayment::Points)
    }

    /// Open `count` packs, paid with pack points or the shop's currency.
    pub fn open_packs_paying(
        &self,
        game_id: &str,
        project: &Project,
        pack_id: &str,
        count: u32,
        pay: PackPayment,
    ) -> CoreResult<PackOpening> {
        let state = State::load(&project.db().conn())?;
        let rules = &state.rules.packs;
        let earning = rules.enabled && rules.earning.enabled;
        let pack = rules
            .packs
            .iter()
            .find(|p| p.id == pack_id)
            .ok_or_else(|| CoreError::NotFound(format!("pack {pack_id}")))?;
        if pack.campaign_only && pay != PackPayment::Granted {
            return Err(refuse(format!(
                "\"{}\" is only found in campaigns",
                pack.name
            )));
        }
        if !pack.dates.now() && pay != PackPayment::Granted {
            return Err(refuse(format!("\"{}\" cannot be had today", pack.name)));
        }
        // What this opening costs: (pack points, currency).
        let (points, money) = match pay {
            PackPayment::Points if earning => {
                let Some(each) = pack.point_cost else {
                    return Err(refuse(format!(
                        "\"{}\" cannot be opened with {}; buy it in the shop",
                        pack.name,
                        points_name(&rules.earning)
                    )));
                };
                let need = each as u64 * count as u64;
                let have = self
                    .load_collection(game_id)?
                    .packs_to_open
                    .unwrap_or(rules.earning.starting_packs as u64);
                if have < need {
                    return Err(refuse(if each == 1 && rules.earning.name.is_empty() {
                        match have {
                            0 => "you have no packs to open; play matches to earn more".to_string(),
                            1 => "you have only 1 pack to open".to_string(),
                            n => format!("you have only {n} packs to open"),
                        }
                    } else {
                        format!(
                            "this costs {need} {}; you have {have}",
                            points_name(&rules.earning)
                        )
                    }));
                }
                (need, 0)
            }
            // Without pack points packs open freely, except those only sold.
            PackPayment::Points
                if pack.point_cost.is_none() && pack.price.is_some() && rules.shop.enabled =>
            {
                return Err(refuse(format!("\"{}\" is sold in the shop", pack.name)));
            }
            PackPayment::Points => (0, 0),
            PackPayment::Currency => {
                if !rules.shop.enabled || !rules.enabled {
                    return Err(refuse("this game has no shop"));
                }
                let Some(each) = pack.price else {
                    return Err(refuse(format!("\"{}\" is not sold in the shop", pack.name)));
                };
                (0, each as u64 * count as u64)
            }
            PackPayment::Granted => (0, 0),
        };
        // Refused before anything is pulled, and paid on what is saved below.
        let settle = |store: &mut CollectionStore| -> CoreResult<()> {
            if pay == PackPayment::Granted {
                store.take_granted(pack_id, count)?;
            }
            if pay == PackPayment::Currency {
                store.pay(&state.rules, &pack.price_currency, money, "this")?;
            }
            Ok(())
        };
        settle(&mut self.load_collection(game_id)?)?;
        let (_, by_id) = Self::card_maps(project, game_id)?;
        let mut owned = self.holdings(game_id, project)?;
        let opened = packs::open_into(&state, pack_id, count, &mut owned)?;
        let mut store = self.load_collection(game_id)?;
        Self::store_holdings(&mut store, &by_id, &owned);
        let cards = opened.iter().flatten().cloned().collect();
        store.packs_opened += count as u64;
        if points > 0 {
            let have = store
                .packs_to_open
                .unwrap_or(state.rules.packs.earning.starting_packs as u64);
            store.packs_to_open = Some(have - points);
        }
        settle(&mut store)?;
        crate::progress::happened(&state, &mut store, &by_id, &Happening::Opened(count));
        write_json_atomic(&self.collection_file(game_id)?, &store)?;
        Ok(PackOpening {
            pack_id: pack_id.to_string(),
            cards,
            packs: opened,
            status: self.pack_status(game_id, project)?,
        })
    }

    // ---------------------------------------------------------- tutorials

    fn tutorial_store(&self, game_id: &str) -> CoreResult<TutorialStore> {
        let p = self.tutorials_file(game_id)?;
        if !p.exists() {
            return Ok(TutorialStore::default());
        }
        // A broken file only means being asked again.
        Ok(read_json(&p).unwrap_or_default())
    }

    /// The game's tutorials in order, and whether to offer them now.
    pub fn tutorials(&self, game_id: &str, project: &Project) -> CoreResult<PlayerTutorials> {
        let mut list = crate::engine::tutorial::tutorials(project)?;
        if list.is_empty() {
            return Ok(PlayerTutorials {
                offer: false,
                tutorials: vec![],
            });
        }
        list.sort_by_key(|(_, _, d)| d.tutorial.as_ref().and_then(|t| t.order));
        let store = self.tutorial_store(game_id)?;
        let (_, by_id) = Self::key_maps(project, game_id, "scenario")?;
        Ok(PlayerTutorials {
            offer: !store.offered,
            tutorials: list
                .into_iter()
                .map(|(id, name, d)| PlayerTutorial {
                    done: by_id.get(&id).is_some_and(|k| store.done.contains(k)),
                    id,
                    name,
                    text: d.description,
                })
                .collect(),
        })
    }

    /// The player was asked about the tutorial, whatever they answered.
    pub fn tutorial_offered(&self, game_id: &str) -> CoreResult<()> {
        let mut store = self.tutorial_store(game_id)?;
        if !store.offered {
            store.offered = true;
            write_json_atomic(&self.tutorials_file(game_id)?, &store)?;
        }
        Ok(())
    }

    /// The match of a tutorial.
    pub fn tutorial_setup(
        &self,
        project: &Project,
        id: &str,
        player_name: &str,
    ) -> CoreResult<crate::engine::bench::BenchSetup> {
        let name: String = player_name.trim().chars().take(40).collect();
        crate::engine::tutorial::setup(project, id, &name)
    }

    /// Remember the tutorial on the table as done, once its last step is.
    /// Safe to call again.
    pub fn tutorial_done(
        &self,
        game_id: &str,
        project: &Project,
        bench: &crate::engine::bench::Bench,
    ) -> CoreResult<bool> {
        let Some(id) = bench.finished_tutorial() else {
            return Ok(false);
        };
        let (_, by_id) = Self::key_maps(project, game_id, "scenario")?;
        let Some(key) = by_id.get(&id) else {
            return Ok(false);
        };
        let mut store = self.tutorial_store(game_id)?;
        if store.done.insert(key.clone()) {
            store.offered = true;
            write_json_atomic(&self.tutorials_file(game_id)?, &store)?;
        }
        Ok(true)
    }

    // ------------------------------------------------------------ puzzles

    fn solved_puzzles(&self, game_id: &str) -> CoreResult<PuzzleStore> {
        let p = self.puzzles_file(game_id)?;
        if !p.exists() {
            return Ok(PuzzleStore::default());
        }
        read_json(&p)
    }

    /// The game's puzzles in order, and how far the player is. A puzzle
    /// opens once the one before it is solved; solved ones stay open.
    pub fn puzzles(&self, game_id: &str, project: &Project) -> CoreResult<Vec<PlayerPuzzle>> {
        let mut list = crate::engine::puzzle::puzzles(project)?;
        if list.is_empty() {
            return Ok(vec![]);
        }
        list.sort_by_key(|(_, _, d)| d.puzzle.as_ref().and_then(|p| p.order));
        let store = self.solved_puzzles(game_id)?;
        let (_, by_id) = Self::key_maps(project, game_id, "scenario")?;
        let mut before = true;
        Ok(list
            .into_iter()
            .map(|(id, name, d)| {
                let solved = by_id.get(&id).is_some_and(|k| store.solved.contains(k));
                let open = solved || before;
                before = solved;
                PlayerPuzzle {
                    id,
                    name,
                    text: d.description,
                    solved,
                    open,
                }
            })
            .collect())
    }

    /// The match of a puzzle the player has reached.
    pub fn puzzle_setup(
        &self,
        game_id: &str,
        project: &Project,
        id: &str,
        player_name: &str,
    ) -> CoreResult<crate::engine::bench::BenchSetup> {
        if !self
            .puzzles(game_id, project)?
            .iter()
            .any(|p| p.id == id && p.open)
        {
            return Err(refuse("solve the puzzles before this one first"));
        }
        let name: String = player_name.trim().chars().take(40).collect();
        crate::engine::puzzle::setup(project, id, &name)
    }

    /// Remember the puzzle on the table as solved, if it is. Safe to call
    /// again.
    pub fn puzzle_solved(
        &self,
        game_id: &str,
        project: &Project,
        game: &crate::engine::Game,
    ) -> CoreResult<bool> {
        use crate::engine::puzzle::{view, Attempt};
        let Some(v) = view(game).filter(|v| v.state == Attempt::Solved) else {
            return Ok(false);
        };
        let (_, by_id) = Self::key_maps(project, game_id, "scenario")?;
        let Some(key) = by_id.get(&v.id) else {
            return Ok(false);
        };
        let mut store = self.solved_puzzles(game_id)?;
        if store.solved.insert(key.clone()) {
            write_json_atomic(&self.puzzles_file(game_id)?, &store)?;
        }
        Ok(true)
    }

    // ------------------------------------------------------ sealed and draft

    /// The player's current sealed or draft event, by card id.
    fn load_event(&self, game_id: &str, project: &Project) -> CoreResult<Option<LimitedEvent>> {
        let p = self.limited_file(game_id)?;
        if !p.exists() {
            return Ok(None);
        }
        let mut ev: LimitedEvent = read_json(&p)?;
        let (by_key, _) = Self::card_maps(project, game_id)?;
        limited::rekey(&mut ev, &by_key);
        Ok(Some(ev))
    }

    fn store_event(&self, game_id: &str, project: &Project, ev: &LimitedEvent) -> CoreResult<()> {
        let (_, by_id) = Self::card_maps(project, game_id)?;
        let mut stored = ev.clone();
        limited::rekey(&mut stored, &by_id);
        write_json_atomic(&self.limited_file(game_id)?, &stored)
    }

    fn event_or_refuse(&self, game_id: &str, project: &Project) -> CoreResult<LimitedEvent> {
        self.load_event(game_id, project)?
            .ok_or_else(|| refuse("start a sealed or draft event first"))
    }

    /// The current event as the player sees it, if there is one.
    pub fn limited_event(
        &self,
        game_id: &str,
        project: &Project,
    ) -> CoreResult<Option<LimitedView>> {
        let state = State::load(&project.db().conn())?;
        Ok(self
            .load_event(game_id, project)?
            .map(|ev| limited::view(&state, &ev)))
    }

    /// Start a new event (it replaces the current one).
    pub fn limited_start(
        &self,
        game_id: &str,
        project: &Project,
        mode: LimitedMode,
    ) -> CoreResult<LimitedView> {
        let state = State::load(&project.db().conn())?;
        let ev = limited::start(&state, mode, packs::random_seed())?;
        self.store_event(game_id, project, &ev)?;
        Ok(limited::view(&state, &ev))
    }

    /// Take a card from the pack in front of the player (a draft).
    pub fn limited_pick(
        &self,
        game_id: &str,
        project: &Project,
        card_id: &str,
    ) -> CoreResult<LimitedView> {
        let state = State::load(&project.db().conn())?;
        let mut ev = self.event_or_refuse(game_id, project)?;
        limited::pick(&state, &mut ev, card_id)?;
        self.store_event(game_id, project, &ev)?;
        Ok(limited::view(&state, &ev))
    }

    /// Keep the deck the player is building; `auto`: build one for them.
    pub fn limited_save_deck(
        &self,
        game_id: &str,
        project: &Project,
        cards: Vec<DeckEntry>,
        leader_id: Option<String>,
        auto: bool,
    ) -> CoreResult<LimitedView> {
        let state = State::load(&project.db().conn())?;
        let mut ev = self.event_or_refuse(game_id, project)?;
        let (cards, leader_id) = if auto {
            if !ev.ready() {
                return Err(refuse("finish the draft before building a deck"));
            }
            limited::auto_deck(&state, &ev.pool)
        } else {
            (cards, leader_id)
        };
        limited::set_deck(&state, &mut ev, cards, leader_id)?;
        self.store_event(game_id, project, &ev)?;
        Ok(limited::view(&state, &ev))
    }

    /// End the current event; its cards are gone with it.
    pub fn limited_end(&self, game_id: &str) -> CoreResult<()> {
        let p = self.limited_file(game_id)?;
        if p.exists() {
            std::fs::remove_file(&p).at(&p)?;
        }
        Ok(())
    }

    /// A match of the event's deck against one of its rivals.
    pub fn limited_match_setup(
        &self,
        game_id: &str,
        project: &Project,
        rival: usize,
        level: crate::engine::ai::AiLevel,
        player_name: &str,
    ) -> CoreResult<crate::engine::bench::BenchSetup> {
        let state = State::load(&project.db().conn())?;
        let ev = self.event_or_refuse(game_id, project)?;
        limited::match_setup(&state, &ev, rival, level, player_name)
    }

    /// Refuse decks that use cards the player has not unlocked (games with
    /// card packs). `decks`: card ids per player, one entry per copy.
    pub fn check_match_decks(
        &self,
        game_id: &str,
        project: &Project,
        decks: &[Vec<String>],
        leaders: &[Option<String>],
    ) -> CoreResult<()> {
        let state = State::load(&project.db().conn())?;
        if !packs::cards_can_be_locked(&state.rules) {
            return Ok(());
        }
        let pulled = self.pulled(game_id, project)?;
        for (i, d) in decks.iter().enumerate() {
            let mut counts: HashMap<&str, u32> = HashMap::new();
            for id in d {
                *counts.entry(id.as_str()).or_default() += 1;
            }
            let entries: Vec<DeckEntry> = counts
                .into_iter()
                .map(|(card_id, count)| DeckEntry {
                    card_id: card_id.to_string(),
                    count,
                })
                .collect();
            let leader = leaders.get(i).cloned().flatten();
            if let Some(p) = packs::deck_problems(&state, &entries, leader.as_deref(), &pulled)
                .into_iter()
                .next()
            {
                return Err(refuse(format!("player {}'s deck: {}", i + 1, p.message)));
            }
        }
        Ok(())
    }

    /// The decks the computer opponents bring themselves and the player does
    /// not have: to show who plays what, never to play or copy.
    pub fn rival_decks(&self, game_id: &str, project: &Project) -> CoreResult<Vec<PlayerDeck>> {
        let have = self.decks(game_id, project)?;
        let state = State::load(&project.db().conn())?;
        let mut out: Vec<PlayerDeck> = vec![];
        for id in (state.ai_opponents.iter()).filter_map(|(_, d)| d.own_deck()) {
            if have.iter().chain(&out).any(|d| d.deck.id == id) {
                continue;
            }
            let Ok(deck) = decks::get(project.db(), id) else {
                continue;
            };
            // Its secondary deck too, where the player does not have it.
            let pair = (deck.secondary_id.as_deref())
                .filter(|s| !have.iter().chain(&out).any(|d| d.deck.id == *s))
                .and_then(|s| decks::get(project.db(), s).ok());
            out.extend(pair.map(|deck| PlayerDeck {
                style: DeckStyle::default(),
                deck,
                premade: true,
                missing_cards: 0,
                chosen_prints: vec![],
            }));
            out.push(PlayerDeck {
                style: (state.rules.progression.deck_styles.get(&deck.id).cloned())
                    .unwrap_or_default(),
                deck,
                premade: true,
                missing_cards: 0,
                chosen_prints: vec![],
            });
        }
        Ok(out)
    }

    /// Premade decks first, then the player's own, by name. Decks the shop
    /// sells are left out until the player buys them.
    pub fn decks(&self, game_id: &str, project: &Project) -> CoreResult<Vec<PlayerDeck>> {
        let state = State::load(&project.db().conn())?;
        let packs = &state.rules.packs;
        let looks = &state.rules.progression;
        let battle_decks = &state.rules.campaigns.battle_decks;
        let stored = self.load_decks(game_id)?;
        let mut shop = packs.shop.clone();
        shop.enabled &= packs.enabled;
        let bundled: std::collections::HashSet<&str> =
            state.rules.campaigns.bundled_decks().collect();
        let bought = if shop.enabled || !bundled.is_empty() || !state.decks.is_empty() {
            self.load_collection(game_id)?.bought_decks
        } else {
            vec![]
        };
        let for_sale = |d: &Deck| {
            shop.enabled
                && shop.decks.iter().any(|s| s.deck_id == d.id)
                && !bought.contains(&d.name)
        };
        // A deck only bundles give is there once one was bought.
        // One that is a reward, too.
        let rewards = state.rules.given_decks();
        let locked = |d: &Deck| rewards.contains(d.id.as_str()) && !bought.contains(&d.name);
        let there = |d: &Deck| {
            if rewards.contains(d.id.as_str()) {
                return !locked(d);
            }
            let given = bundled.contains(d.id.as_str()) && bought.contains(&d.name);
            (given || !battle_decks.contains(&d.id)) && !for_sale(d)
        };
        let all = decks::list(project.db())?;
        let mut out: Vec<PlayerDeck> = (all.iter())
            .filter(|d| {
                // A secondary deck comes with the deck it is paired with.
                let mut mains = (all.iter())
                    .filter(|m| m.secondary_id.as_ref() == Some(&d.id))
                    .peekable();
                if mains.peek().is_none() {
                    return there(d);
                }
                let mains: Vec<&Deck> = mains.collect();
                mains.iter().any(|m| there(m))
                    || there(d) && !mains.iter().all(|m| for_sale(m) || locked(m))
            })
            .cloned()
            .map(|deck| PlayerDeck {
                style: stored
                    .premade_styles
                    .get(&deck.name)
                    .or_else(|| looks.deck_styles.get(&deck.id))
                    .cloned()
                    .unwrap_or_default(),
                deck,
                premade: true,
                missing_cards: 0,
                chosen_prints: vec![],
            })
            .collect();
        if self.get(game_id)?.deck_mode == DeckMode::Builder {
            let (by_key, _) = Self::card_maps(project, game_id)?;
            let mine = self.foils(game_id, project)?;
            let seconds: std::collections::HashSet<String> = (stored.decks.iter())
                .filter(|d| d.kind == decks::DeckKind::Secondary)
                .map(|d| d.id.clone())
                .collect();
            let mut own: Vec<PlayerDeck> = stored
                .decks
                .into_iter()
                .map(|d| {
                    let mut prints = Prints::new();
                    let mut chosen_prints = vec![];
                    let keys: std::collections::BTreeSet<&String> =
                        d.cards.iter().map(|c| &c.card).chain(&d.leader).collect();
                    for key in keys {
                        let Some(id) = by_key.get(key) else { continue };
                        let copies = d.copies(key);
                        let chosen = d.chosen(key);
                        let (usable, earned) = usable_prints(&state, id, mine.get(id), copies);
                        if chosen.is_some() {
                            chosen_prints.push(id.clone());
                        } else if !earned {
                            continue;
                        }
                        let p = versions::owned_prints(copies, &usable, chosen.as_ref());
                        if !p.is_empty() {
                            prints.insert(id.clone(), p);
                        }
                    }
                    let mut missing = 0;
                    let cards = d
                        .cards
                        .iter()
                        .filter_map(|c| match by_key.get(&c.card) {
                            Some(id) => Some(DeckEntry {
                                card_id: id.clone(),
                                count: c.count,
                            }),
                            None => {
                                missing += c.count;
                                None
                            }
                        })
                        .collect();
                    let leader_id = d.leader.as_ref().and_then(|k| {
                        let id = by_key.get(k).cloned();
                        if id.is_none() {
                            missing += 1;
                        }
                        id
                    });
                    PlayerDeck {
                        deck: Deck {
                            id: d.id,
                            name: d.name,
                            description: d.description,
                            is_demo: false,
                            cards,
                            leader_id,
                            kind: d.kind,
                            secondary_id: d.secondary.filter(|s| seconds.contains(s)),
                            prints,
                            format_id: d.format_id,
                            created_at: d.created_at,
                            updated_at: d.updated_at,
                        },
                        premade: false,
                        missing_cards: missing,
                        style: d.style,
                        chosen_prints,
                    }
                })
                .collect();
            own.sort_by_key(|a| a.deck.name.to_lowercase());
            out.extend(own);
        }
        // Looks an update took out of the game are simply not worn.
        for d in &mut out {
            d.style
                .retain(|kind, id| looks.look(id).is_some_and(|l| l.kind == kind));
        }
        Ok(out)
    }

    fn require_builder(&self, game_id: &str) -> CoreResult<()> {
        if self.get(game_id)?.deck_mode != DeckMode::Builder {
            return Err(refuse(
                "this game only uses its premade decks; its publisher did not allow building decks",
            ));
        }
        Ok(())
    }

    /// Save one of the player's decks (a new one without an id). Premade
    /// decks cannot be changed.
    pub fn save_deck(
        &self,
        game_id: &str,
        project: &Project,
        input: DeckInput,
    ) -> CoreResult<PlayerDeck> {
        self.require_builder(game_id)?;
        let mut store = self.load_decks(game_id)?;
        let id = Self::put_deck(&mut store, game_id, project, input)?;
        self.save_decks(game_id, &store)?;
        self.deck(game_id, project, &id)
    }

    /// Save one of the player's primary decks and the secondary deck built
    /// together with it, in one step (see `decks::save_pair`).
    pub fn save_deck_pair(
        &self,
        game_id: &str,
        project: &Project,
        primary: DeckInput,
        secondary: DeckInput,
    ) -> CoreResult<(PlayerDeck, PlayerDeck)> {
        self.require_builder(game_id)?;
        let mut store = self.load_decks(game_id)?;
        let second = Self::put_deck(
            &mut store,
            game_id,
            project,
            DeckInput {
                kind: decks::DeckKind::Secondary,
                leader_id: primary.leader_id.clone(),
                format_id: primary.format_id.clone(),
                secondary_id: None,
                ..secondary
            },
        )?;
        let first = Self::put_deck(
            &mut store,
            game_id,
            project,
            DeckInput {
                kind: decks::DeckKind::Primary,
                secondary_id: Some(second.clone()),
                ..primary
            },
        )?;
        self.save_decks(game_id, &store)?;
        Ok((
            self.deck(game_id, project, &first)?,
            self.deck(game_id, project, &second)?,
        ))
    }

    fn deck(&self, game_id: &str, project: &Project, id: &str) -> CoreResult<PlayerDeck> {
        self.decks(game_id, project)?
            .into_iter()
            .find(|d| d.deck.id == id)
            .ok_or_else(|| CoreError::NotFound(format!("deck {id}")))
    }

    /// Put a deck in the player's store; returns its id.
    fn put_deck(
        store: &mut DeckStore,
        game_id: &str,
        project: &Project,
        input: DeckInput,
    ) -> CoreResult<String> {
        let name = input.name.trim();
        if name.is_empty() || name.chars().count() > MAX_DECK_NAME {
            return Err(refuse(format!(
                "a deck name must be 1 to {MAX_DECK_NAME} characters"
            )));
        }
        let (_, by_id) = Self::card_maps(project, game_id)?;
        let mut cards = vec![];
        for e in &input.cards {
            let key = by_id
                .get(&e.card_id)
                .ok_or_else(|| refuse("the deck has a card that is not in this game"))?;
            if e.count == 0 || e.count > 999 {
                return Err(refuse("a card count must be 1 to 999"));
            }
            cards.push(game::DeckCard {
                card: key.clone(),
                count: e.count,
            });
        }
        let leader = match &input.leader_id {
            Some(id) => Some(
                by_id
                    .get(id)
                    .cloned()
                    .ok_or_else(|| refuse("the deck's leader is not in this game"))?,
            ),
            None => None,
        };
        let secondary = input.secondary_id.clone().filter(|s| !s.is_empty());
        if let Some(s) = &secondary {
            let there =
                (store.decks.iter()).any(|d| d.id == *s && d.kind == decks::DeckKind::Secondary);
            if !there || !input.kind.is_primary() {
                return Err(refuse(
                    "a deck can only be paired with a secondary deck of your own",
                ));
            }
        }
        let now = now_iso();
        Ok(match &input.id {
            Some(id) => {
                let d = store
                    .decks
                    .iter_mut()
                    .find(|d| &d.id == id)
                    .ok_or_else(|| {
                        refuse("premade decks cannot be changed; duplicate one to make your own")
                    })?;
                d.name = name.to_string();
                d.description = input.description.trim().to_string();
                d.cards = cards;
                d.leader = leader;
                // A card taken out of the deck takes its choices along.
                let mut foils = std::mem::take(&mut d.foils);
                foils.retain(|k, _| d.copies(k) > 0);
                d.foils = foils;
                let mut prints = std::mem::take(&mut d.prints);
                prints.retain(|k, _| d.copies(k) > 0);
                d.prints = prints;
                d.kind = input.kind;
                d.secondary = secondary;
                d.format_id = input.format_id.clone();
                d.updated_at = now;
                id.clone()
            }
            None => {
                if store.decks.len() >= MAX_DECKS {
                    return Err(refuse(format!("at most {MAX_DECKS} decks per game")));
                }
                let id = uuid::Uuid::new_v4().to_string();
                store.decks.push(StoredDeck {
                    id: id.clone(),
                    name: name.to_string(),
                    description: input.description.trim().to_string(),
                    cards,
                    leader,
                    kind: input.kind,
                    secondary,
                    format_id: input.format_id.clone(),
                    foils: Default::default(),
                    style: DeckStyle::default(),
                    prints: input
                        .prints
                        .iter()
                        .filter_map(|(id, p)| Some((by_id.get(id)?.clone(), p.clone())))
                        .collect(),
                    created_at: now.clone(),
                    updated_at: now,
                });
                id
            }
        })
    }

    /// Choose how the copies of one card look in one of the player's decks:
    /// how many of them are which foil or version (the rest are plain).
    /// `None` goes back to choosing automatically, which shows every special
    /// copy the player owns.
    pub fn set_deck_prints(
        &self,
        game_id: &str,
        project: &Project,
        deck_id: &str,
        card_id: &str,
        prints: Option<&BTreeMap<String, u32>>,
    ) -> CoreResult<PlayerDeck> {
        let (_, by_id) = Self::card_maps(project, game_id)?;
        let state = State::load(&project.db().conn())?;
        let mine = self.foils(game_id, project)?;
        let mut store = self.load_decks(game_id)?;
        let d = store
            .decks
            .iter_mut()
            .find(|d| d.id == deck_id)
            .ok_or_else(|| {
                refuse("premade decks look the way they were made; duplicate one to make your own")
            })?;
        let key = by_id
            .get(card_id)
            .ok_or_else(|| refuse("the deck has a card that is not in this game"))?;
        let copies = d.copies(key);
        if copies == 0 {
            return Err(refuse(
                "a foil or version was chosen for a card that is not in the deck",
            ));
        }
        d.foils.remove(key);
        match prints {
            None => {
                d.prints.remove(key);
            }
            Some(p) => {
                let (owned, _) = usable_prints(&state, card_id, mine.get(card_id), copies);
                let mut chosen = p.clone();
                chosen.retain(|_, n| *n > 0);
                if chosen
                    .iter()
                    .any(|(k, n)| *n > owned.get(k).copied().unwrap_or(0))
                {
                    return Err(refuse(
                        "you do not own that many copies of that foil or version",
                    ));
                }
                if chosen.values().map(|n| *n as u64).sum::<u64>() > copies as u64 {
                    return Err(refuse("the deck has fewer copies of that card"));
                }
                d.prints.insert(key.clone(), chosen);
            }
        }
        d.updated_at = now_iso();
        self.save_decks(game_id, &store)?;
        self.decks(game_id, project)?
            .into_iter()
            .find(|x| x.deck.id == deck_id)
            .ok_or_else(|| CoreError::NotFound(format!("deck {deck_id}")))
    }

    pub fn delete_deck(&self, game_id: &str, deck_id: &str) -> CoreResult<()> {
        let mut store = self.load_decks(game_id)?;
        let before = store.decks.len();
        store.decks.retain(|d| d.id != deck_id);
        if store.decks.len() == before {
            return Err(refuse("premade decks cannot be deleted"));
        }
        // Decks paired with it no longer are.
        for d in &mut store.decks {
            d.secondary.take_if(|s| s == deck_id);
        }
        self.save_decks(game_id, &store)
    }

    /// Any deck (premade or the player's) as a deck file. Cards carry their
    /// key in the game, so the file imports into this game after updates,
    /// and into the CardForge project the game was published from.
    pub fn export_deck(
        &self,
        game_id: &str,
        project: &Project,
        deck_id: &str,
    ) -> CoreResult<decks::DeckFile> {
        let deck = self
            .decks(game_id, project)?
            .into_iter()
            .find(|d| d.deck.id == deck_id)
            .ok_or_else(|| CoreError::NotFound(format!("deck {deck_id}")))?;
        let (_, key_of) = Self::card_maps(project, game_id)?;
        let state = State::load(&project.db().conn())?;
        let name_of = |id: &str| {
            state
                .cards
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.name.clone())
                .unwrap_or_default()
        };
        let game = decks::DeckFileSource {
            id: game_id.to_string(),
            name: self.get(game_id)?.name,
        };
        Ok(decks::deck_file(
            &deck.deck,
            Some(game),
            None,
            name_of,
            |id| key_of.get(id).cloned(),
            &state.rules,
        ))
    }

    /// Import a deck file as one of the player's decks (games that allow
    /// building decks). Cards are found by key, then by id, then by name.
    pub fn import_deck(
        &self,
        game_id: &str,
        project: &Project,
        file: &decks::DeckFile,
    ) -> CoreResult<PlayerDeckImport> {
        self.require_builder(game_id)?;
        decks::check_file(file)?;
        let (by_key, _) = Self::card_maps(project, game_id)?;
        let state = State::load(&project.db().conn())?;
        let live: Vec<&crate::setup::model::Card> = state
            .cards
            .iter()
            .filter(|c| c.deleted_at.is_none())
            .collect();
        let m = decks::match_entries(file, &live, |k| by_key.get(k).cloned(), 999);
        let other_source = match &file.game {
            Some(g) if g.id == game_id => None,
            Some(g) => Some(if g.name.is_empty() {
                g.id.clone()
            } else {
                g.name.clone()
            }),
            None => file.project.as_ref().map(|p| p.name.clone()),
        };
        let wanted: String = file.name.trim().chars().take(MAX_DECK_NAME).collect();
        let wanted = if wanted.is_empty() {
            "Imported deck".to_string()
        } else {
            wanted
        };
        let taken: Vec<String> = self
            .decks(game_id, project)?
            .into_iter()
            .map(|d| d.deck.name.to_lowercase())
            .collect();
        let mut name = wanted.clone();
        let mut n = 1;
        while taken.contains(&name.to_lowercase()) {
            let suffix = if n == 1 {
                " (copy)".to_string()
            } else {
                format!(" (copy {n})")
            };
            let room = MAX_DECK_NAME.saturating_sub(suffix.chars().count());
            name = format!("{}{suffix}", wanted.chars().take(room).collect::<String>());
            n += 1;
        }
        let deck = self.save_deck(
            game_id,
            project,
            DeckInput {
                id: None,
                name,
                description: file
                    .description
                    .chars()
                    .take(decks::MAX_DESCRIPTION)
                    .collect(),
                cards: m.cards,
                leader_id: m.leader_id,
                kind: file.kind,
                secondary_id: None,
                prints: m.prints,
                format_id: file.format_in(&state.rules),
            },
        )?;
        Ok(PlayerDeckImport {
            deck,
            matched_by_name: m.matched_by_name,
            unmatched: m.unmatched,
            other_source,
        })
    }

    /// Suggest cards that finish a deck, from the cards the player may use.
    pub fn finish_deck(
        &self,
        game_id: &str,
        project: &Project,
        req: &decks::finish::FinishRequest,
    ) -> CoreResult<decks::finish::FinishPlan> {
        let all = self.decks(game_id, project)?;
        let state = State::load(&project.db().conn())?;
        let limits = if state.rules.packs.enabled {
            let pulled = self.pulled(game_id, project)?;
            let mut limits: HashMap<String, u32> =
                packs::ownership(&state, &pulled, &Default::default())
                    .into_iter()
                    .filter_map(|o| Some((o.card_id, o.allowed?)))
                    .collect();
            // The leader is one of the copies the player has.
            if let Some(n) = req
                .leader_id
                .as_ref()
                .filter(|_| state.rules.deck.leader.is_some())
                .and_then(|l| limits.get_mut(l))
            {
                *n = n.saturating_sub(1);
            }
            Some(limits)
        } else {
            None
        };
        let examples = req.examples(all.iter().map(|d| &d.deck));
        decks::finish::finish(state, req, &examples, limits.as_ref())
    }

    /// Check any deck (premade or the player's) against the game's deck rules.
    pub fn check_deck(
        &self,
        game_id: &str,
        project: &Project,
        deck_id: &str,
    ) -> CoreResult<DeckReport> {
        let deck = self
            .decks(game_id, project)?
            .into_iter()
            .find(|d| d.deck.id == deck_id)
            .ok_or_else(|| CoreError::NotFound(format!("deck {deck_id}")))?;
        self.check_cards(
            game_id,
            project,
            &deck.deck.cards,
            deck.deck.leader_id.as_deref(),
            deck.deck.kind,
            deck.deck.format_id.as_deref(),
        )
    }

    /// Check a deck that is being built.
    pub fn check_cards(
        &self,
        game_id: &str,
        project: &Project,
        cards: &[DeckEntry],
        leader: Option<&str>,
        kind: decks::DeckKind,
        format: Option<&str>,
    ) -> CoreResult<DeckReport> {
        let state = State::load(&project.db().conn())?;
        // Unlocked cards are the same in every format.
        let mut locked = vec![];
        if packs::cards_can_be_locked(&state.rules) {
            let pulled = self.pulled(game_id, project)?;
            locked = packs::deck_problems(&state, cards, leader, &pulled);
        }
        let mut report = decks::check_in_format(state, cards, leader, kind, format);
        if !locked.is_empty() {
            report.problems.extend(locked);
            report.valid = false;
        }
        Ok(report)
    }
}

/// A standalone export ships one game next to the Player: the first
/// `.cfgame` in the program's folder, if any.
pub fn bundled_game(exe_dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(exe_dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case(game::EXTENSION))
        })
        .collect();
    found.sort();
    found.into_iter().next()
}
