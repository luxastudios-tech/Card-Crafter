//! The ready-made game: a front end, card packs, a shop, a campaign, rewards
//! and more ways to play, set up around whatever cards and decks a project
//! has. A new demo game comes with all of it; any other game can add the
//! parts it lacks. A part is only ever added where the game has nothing, so
//! nothing a creator made is replaced.
//!
//! Decks and cards are named by id and may go away. Their places stay, as
//! [`Spot`]s: they work again when the same deck or card comes back (the demo
//! keeps its ids), or [`fill`] puts the game's other decks and cards there.

use super::campaigns::{
    After, Banner, Battle, Campaign, CampaignRules, ChoiceOption, DailyDeals, DailyPick, Feature,
    LimitEvery, Line, PathLook, PathStyle, Shop, ShopItem, ShopTab, Stop, StopKind, StopReward,
    TabShows,
};
use super::frontend::{Action, BlockKind, FrontEnd, Screen, TableLook};
use super::goals::{Price, Reward};
use super::hub::Backing;
use super::model::{Card, CardPack, GameRules, PackImageFit, SetupKind, ShopDeck, TableMode};
use super::refs::State;
use super::runs::{Foe, OfferCard, Run, RunPrize, Upgrade};
use super::{demo, save_item_tx, studio, ItemInput};
use crate::assets::{self, AssetKind, ImportOptions, ImportOutcome};
use crate::decks::{self, Deck};
use crate::error::{CoreError, CoreResult};
use crate::packs;
use crate::project::Project;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Raised when parts are added that older projects should hear about: each
/// project is offered a version once.
pub const VERSION: u32 = 1;
/// Where a project remembers which offer it has answered.
const ANSWERED: &str = "ready_game";
/// Fewer cards than this in a deck limit are not "as many as you like".
const MANY_COPIES: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Packs,
    Rewards,
    Shop,
    Campaign,
    /// A run and a tournament.
    Modes,
    /// An event, login gifts and a reward track.
    Events,
    /// Last: its menus have a button for each of the others.
    FrontEnd,
}

impl Part {
    /// In the order they are added.
    pub const ALL: [Part; 7] = [
        Part::Packs,
        Part::Rewards,
        Part::Shop,
        Part::Campaign,
        Part::Modes,
        Part::Events,
        Part::FrontEnd,
    ];

    /// The game has something here already.
    fn there(self, r: &GameRules) -> bool {
        match self {
            Part::Packs => r.packs.enabled || !r.packs.packs.is_empty(),
            Part::Rewards => {
                let p = &r.progression;
                !(p.achievements.is_empty()
                    && p.looks.is_empty()
                    && p.quests.daily.is_empty()
                    && p.quests.weekly.is_empty())
            }
            Part::Shop => r.packs.shop.enabled || main_shop(r).is_some(),
            Part::Campaign => !r.campaigns.list.is_empty(),
            Part::Modes => !r.campaigns.runs.is_empty() || !r.progression.tournaments.is_empty(),
            Part::Events => !r.live.is_default(),
            Part::FrontEnd => {
                let f = &r.front_end;
                f.enabled || f.hub.enabled || !f.screens.is_empty()
            }
        }
    }
}

/// The game's shop: not one inside a campaign or of an event.
fn main_shop(r: &GameRules) -> Option<&Shop> {
    (r.campaigns.shops.iter())
        .find(|s| s.campaign.is_none() && !r.live.events.iter().any(|e| e.shops.contains(&s.id)))
}

/// A place whose deck or card is gone or was never chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    pub part: Part,
    /// For people: `campaign "The Long Road", stop "River"`.
    pub place: String,
    /// "deck" or "card".
    pub needs: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Parts the game does not have, in the order they are added.
    pub missing: Vec<Part>,
    /// Offer them now: a game from before they existed that was not asked yet.
    pub offer: bool,
    pub spots: Vec<Spot>,
    /// The game has card packs, turned off: a shop has nothing to sell.
    pub packs_off: bool,
    pub cards: usize,
    pub decks: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub parts: Vec<Part>,
    /// Added parts the game's own front end has no button for.
    pub no_button: Vec<Part>,
}

// ------------------------------------------------------------- what there is

/// A project's cards and decks, sorted for use.
struct Game {
    /// What the creator called it.
    name: String,
    state: State,
    /// Primary decks: first the ones players start with.
    decks: Vec<Deck>,
    /// Every card players may own, the rarest kinds first.
    cards: Vec<String>,
    /// Cards players have to find: not in a starter deck, not a basic one
    /// every deck may hold many of.
    find: Vec<String>,
    /// Rarity ids from the most common to the rarest.
    rarities: Vec<String>,
    is_demo: bool,
}

/// The demo's decks in the order they are met: two to start with, the plain
/// ones, and the two with several elements as bosses. Others follow.
fn deck_place(d: &Deck) -> usize {
    const ORDER: [&str; 10] = ["01", "02", "03", "04", "08", "09", "10", "05", "06", "07"];
    d.id.strip_prefix("cf0de00c-0000-4000-8000-0000000000")
        .and_then(|n| ORDER.iter().position(|x| *x == n))
        .unwrap_or(ORDER.len())
}

impl Game {
    fn load(project: &Project) -> CoreResult<Game> {
        let state = State::load(&project.db().conn())?;
        let mut all: Vec<Deck> = decks::list(project.db())?
            .into_iter()
            .filter(|d| d.kind.is_primary())
            .collect();
        // A deck players could not play is no deck to begin with.
        let mut broken = HashSet::new();
        for d in &all {
            if !decks::check_deck(project, &d.id)?.valid {
                broken.insert(d.id.clone());
            }
        }
        all.sort_by_key(|d| (broken.contains(&d.id), deck_place(d)));
        Ok(Game::new(project.manifest().name.clone(), state, all))
    }

    fn new(name: String, state: State, decks: Vec<Deck>) -> Game {
        let live: Vec<&Card> = (state.cards.iter())
            .filter(|c| c.deleted_at.is_none())
            .collect();
        let mut count: HashMap<String, usize> = HashMap::new();
        let mut rarity: HashMap<&str, String> = HashMap::new();
        for c in &live {
            if let Some(r) = decks::card_rarities(&state, c).into_iter().next() {
                *count.entry(r.clone()).or_default() += 1;
                rarity.insert(&c.id, r);
            }
        }
        // Rarities have no rank of their own: fewer cards means rarer.
        let mut rarities: Vec<String> = (state.rarities.iter())
            .map(|(i, _)| i.id.clone())
            .filter(|r| count.contains_key(r))
            .collect();
        rarities.sort_by_key(|r| std::cmp::Reverse(count[r]));
        let rank = |id: &str| {
            (rarity.get(id)).map_or(0, |r| rarities.iter().position(|x| x == r).unwrap_or(0))
        };

        let in_decks: HashSet<&str> = (decks.iter())
            .flat_map(|d| {
                d.cards
                    .iter()
                    .map(|e| e.card_id.as_str())
                    .chain(d.leader_id.as_deref())
            })
            .collect();
        // Cards only other cards bring into play, such as tokens, are not
        // something to own.
        let texts: Vec<(&str, String)> = (live.iter())
            .map(|c| (c.id.as_str(), json!(c.values).to_string()))
            .collect();
        let made = |id: &str| {
            !in_decks.contains(id) && texts.iter().any(|(own, t)| *own != id && t.contains(id))
        };
        let usual = state.rules.deck.max_copies;
        let basic = |c: &Card| {
            usual.is_some_and(|m| {
                decks::copy_limit(&state, c).is_none_or(|n| n >= MANY_COPIES && n > m)
            })
        };
        let mut own: Vec<&Card> = live.iter().copied().filter(|c| !made(&c.id)).collect();
        // Next to each other, cards of different decks: a shop or a showcase
        // shows some of everything.
        let mut met: HashMap<(usize, Option<usize>), usize> = HashMap::new();
        let place: HashMap<&str, (usize, Option<usize>)> = (own.iter())
            .map(|c| {
                let deck = (decks.iter()).position(|d| d.cards.iter().any(|e| e.card_id == c.id));
                let n = met.entry((rank(&c.id), deck)).or_default();
                *n += 1;
                (c.id.as_str(), (*n, deck))
            })
            .collect();
        own.sort_by_key(|c| {
            (
                basic(c),
                std::cmp::Reverse(rank(&c.id)),
                place[c.id.as_str()],
            )
        });
        let start: HashSet<&str> = (decks.iter().take(STARTERS))
            .flat_map(|d| {
                d.cards
                    .iter()
                    .map(|e| e.card_id.as_str())
                    .chain(d.leader_id.as_deref())
            })
            .collect();
        let find = (own.iter())
            .filter(|c| !basic(c) && !start.contains(c.id.as_str()))
            .map(|c| c.id.clone())
            .collect();
        let cards = own.iter().map(|c| c.id.clone()).collect();
        let is_demo = decks.iter().any(|d| d.is_demo) || live.iter().any(|c| c.is_demo);
        Game {
            name,
            cards,
            find,
            rarities,
            is_demo,
            decks,
            state,
        }
    }

    /// The demo's own painting, or for other games plain scenery.
    fn scene(&self, demo: &'static str, plain: &'static str) -> &'static str {
        if self.is_demo {
            demo
        } else {
            plain
        }
    }

    /// 0 for the most common rarity, and for cards without one.
    fn rank(&self, id: &str) -> usize {
        (self.state.cards.iter())
            .find(|c| c.id == id)
            .and_then(|c| decks::card_rarities(&self.state, c).into_iter().next())
            .and_then(|r| self.rarities.iter().position(|x| *x == r))
            .unwrap_or(0)
    }

    fn starters(&self) -> &[Deck] {
        &self.decks[..self.decks.len().min(STARTERS)]
    }

    /// Decks to fight against: not the ones players start with, if there are
    /// others.
    fn rivals(&self) -> &[Deck] {
        if self.decks.len() > STARTERS {
            &self.decks[STARTERS..]
        } else {
            &self.decks
        }
    }

    /// The deck of the nth fight; bosses take the last ones.
    fn rival(&self, n: usize, boss: bool) -> String {
        let all = self.rivals();
        if all.is_empty() {
            return String::new();
        }
        let plain = if all.len() > 3 {
            all.len() - 2
        } else {
            all.len()
        };
        let at = match boss {
            true if all.len() > 3 => plain + n % 2,
            true => all.len() - 1,
            false => n % plain,
        };
        all[at].id.clone()
    }

    /// Cards for shops, prizes and offers: some of each rarity, the ones
    /// players have to find first.
    fn wares(&self, n: usize) -> Vec<String> {
        let from = if self.find.is_empty() {
            &self.cards
        } else {
            &self.find
        };
        let mut by: BTreeMap<std::cmp::Reverse<usize>, Vec<&String>> = BTreeMap::new();
        for id in from {
            by.entry(std::cmp::Reverse(self.rank(id)))
                .or_default()
                .push(id);
        }
        let mut out = vec![];
        for i in 0..from.len() {
            for list in by.values() {
                if let Some(id) = list.get(i) {
                    out.push((*id).clone());
                }
            }
            if out.len() >= n {
                break;
            }
        }
        out.truncate(n);
        out
    }
}

/// Decks a new player has from the start.
const STARTERS: usize = 2;

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn made<T: serde::de::DeserializeOwned>(v: Value) -> CoreResult<T> {
    serde_json::from_value(v).map_err(|e| CoreError::Other(format!("ready-made game: {e}")))
}

/// Money of this game to pay prizes and prices in.
fn money(r: &GameRules) -> Option<String> {
    match r.progression.currencies.iter().find(|c| !c.expires) {
        Some(c) => Some(c.id.clone()),
        None => (r.packs.enabled && r.packs.shop.enabled).then(String::new),
    }
}

fn some_money(r: &GameRules, amount: u32) -> Option<Reward> {
    money(r).map(|currency| Reward::Currency { currency, amount })
}

/// A pack to give away; `campaign`: one that campaigns alone give, if any.
fn some_packs(r: &GameRules, campaign: bool, count: u32) -> Option<Reward> {
    let packs = &r.packs.packs;
    let own = packs.iter().find(|p| campaign && p.campaign_only);
    let pack = own.or_else(|| packs.iter().find(|p| !p.campaign_only))?;
    r.packs.enabled.then(|| Reward::Packs {
        pack_id: pack.id.clone(),
        count,
    })
}

fn for_sale(sells: Reward, currency: &str, amount: u32) -> CoreResult<ShopItem> {
    made(
        json!({ "id": new_id(), "sells": sells, "price": { "currency": currency, "amount": amount } }),
    )
}

fn a_card(card_id: String, count: u32) -> Reward {
    Reward::Card { card_id, count }
}

fn title(t: &str) -> Reward {
    Reward::Title { title: t.into() }
}

// ------------------------------------------------------------------ pictures

macro_rules! pictures {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../../../art/", $name, ".webp")))),*]
    };
}

/// Pictures the ready-made parts use. They are copied into the project when
/// a part needs them, so they can be changed like the creator's own.
const PICTURES: &[(&str, &[u8])] = pictures![
    "icons/coin",
    "icons/gem",
    "icons/flake",
    "scenes/arcane",
    "scenes/dawn",
    "scenes/ember",
    "scenes/forest",
    "scenes/frost",
    "scenes/gloom",
    "demo/avatars/aurelia",
    "demo/avatars/golem",
    "demo/avatars/malzeth",
    "demo/avatars/morvane",
    "demo/avatars/nerissa",
    "demo/avatars/pyra",
    "demo/avatars/solara",
    "demo/avatars/velira",
    "demo/avatars/warden",
    "demo/avatars/zephyra",
    "demo/figures/malzeth",
    "demo/figures/nerissa",
    "demo/figures/velira",
    "demo/packs/explorer",
    "demo/packs/premium",
    "demo/packs/solara",
    "demo/portraits/aurelia",
    "demo/portraits/golem",
    "demo/portraits/malzeth",
    "demo/portraits/nerissa",
    "demo/portraits/warden",
    "demo/events/cup",
    "demo/events/fair",
    "demo/events/gauntlet",
    "demo/sleeves/crimson",
    "demo/sleeves/dawn",
    "demo/sleeves/ember",
    "demo/sleeves/golden",
    "demo/sleeves/grove",
    "demo/sleeves/plain",
    "demo/sleeves/tide",
];

struct Pictures<'a>(&'a Project);

impl Pictures<'_> {
    /// The project's copy of a picture; one that is there already is used.
    fn get(&self, name: &str) -> CoreResult<String> {
        let (_, bytes) = (PICTURES.iter().find(|(n, _)| *n == name))
            .ok_or_else(|| CoreError::Other(format!("ready-made game: no picture {name}")))?;
        let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
        let kind = match folder {
            "icons" => AssetKind::Icons,
            "scenes" => AssetKind::Backgrounds,
            _ => AssetKind::Artwork,
        };
        // "avatars" becomes "malzeth-avatar.webp": the names sort by who.
        let what = folder
            .strip_prefix("demo/")
            .map(|f| f.trim_end_matches('s'));
        let file = match what {
            Some(what) => format!("{file}-{what}.webp"),
            None => format!("{file}.webp"),
        };
        let done = assets::import_bytes(self.0, &file, bytes, kind, ImportOptions::default())?;
        Ok(match done {
            ImportOutcome::Imported { asset } => asset.id,
            ImportOutcome::Duplicate { existing } => existing.id,
        })
    }
}

// ----------------------------------------------------------------- the parts

fn add_packs(r: &mut GameRules, g: &Game, pictures: &Pictures) -> CoreResult<()> {
    let pool = if g.find.is_empty() { &g.cards } else { &g.find };
    let last = g.rarities.len().saturating_sub(1);
    let weights = |list: &[u32]| -> BTreeMap<String, u32> {
        (g.rarities.iter().enumerate())
            .map(|(i, id)| (id.clone(), list[i.min(list.len() - 1)]))
            .collect()
    };
    let top: Vec<String> = g
        .rarities
        .get(last)
        .filter(|_| last > 0)
        .cloned()
        .into_iter()
        .collect();
    let better: Vec<String> = g.rarities.iter().skip(1).cloned().collect();
    let promise = |rarities: &Vec<String>, every: u32| match rarities.is_empty() {
        true => json!([]),
        false => json!([{ "id": "promise", "rarityIds": rarities, "count": 1, "every": every }]),
    };
    let foil = new_id();
    let pack = |v: Value| made::<CardPack>(v);
    let mut list = vec![
        pack(json!({
            "id": new_id(), "name": "Booster pack", "description": "Five cards, and every tenth pack has one of the rarest.",
            "cards": pool, "rarityWeights": weights(&[30, 12, 4, 2]), "noDuplicates": true, "foilChance": 6.0,
            "price": 100, "guarantees": promise(&top, 10),
            "look": { "color": "#26408b", "color2": "#0f8b8d", "tagline": "5 cards", "foil": true, "specialRarities": top },
        }))?,
        pack(json!({
            "id": new_id(), "name": "Premium pack", "description": "Better odds, and always something uncommon. Only in the shop.",
            "cards": pool, "rarityWeights": weights(&[10, 12, 8, 6]), "noDuplicates": true, "foilChance": 20.0,
            "pointCost": null, "price": 250, "guarantees": promise(&better, 1),
            "look": { "color": "#7a1f3d", "color2": "#f0b429", "tagline": "Premium", "foil": true, "specialRarities": top },
        }))?,
        pack(json!({
            "id": new_id(), "name": "Explorer's pack", "description": "Found on the road, never in the shop.",
            "cards": pool, "cardsPerPack": 3, "rarityWeights": weights(&[14, 12, 8, 6]), "noDuplicates": true, "foilChance": 15.0,
            "campaignOnly": true,
            "look": { "color": "#2f5c38", "color2": "#b6803c", "tagline": "Campaign only", "foil": true, "specialRarities": top },
        }))?,
    ];
    if g.is_demo {
        list[0].name = "Dawnstorm Rising".into();
        for (p, name) in list.iter_mut().zip(["solara", "premium", "explorer"]) {
            p.look.image_asset_id = Some(pictures.get(&format!("demo/packs/{name}"))?);
            p.look.image_fit = PackImageFit::Whole;
        }
    }
    let p = &mut r.packs;
    p.enabled = true;
    p.locked_cards = g.find.clone();
    p.packs = list;
    p.earning = made(json!({ "enabled": true, "startingPacks": 3, "perWin": 1, "minTurns": 3 }))?;
    if p.foils.is_empty() {
        p.foils = made(
            json!([{ "id": foil, "name": "Holo", "area": "full", "weight": 1, "look": { "pattern": "holo" } }]),
        )?;
    }
    if p.crafting.is_default() {
        let worth = [(5, 40), (20, 100), (100, 400), (200, 800)];
        let rarities: serde_json::Map<String, Value> = (g.rarities.iter().enumerate())
            .map(|(i, id)| {
                let (gives, costs) = worth[i.min(worth.len() - 1)];
                (id.clone(), json!({ "gives": gives, "costs": costs }))
            })
            .collect();
        p.crafting =
            made(json!({ "enabled": true, "name": "Dust", "icon": "✦", "rarities": rarities }))?;
    }
    Ok(())
}

fn add_rewards(r: &mut GameRules, g: &Game, pictures: &Pictures) -> CoreResult<()> {
    add_gems(r, pictures)?;
    let coin = money(r).unwrap_or_default();
    let ids: Vec<String> = (0..13).map(|_| new_id()).collect();
    let priced = |amount: u32| json!({ "currency": coin, "amount": amount });
    let mut looks = json!([
        { "name": "Plain box", "kind": "deckBox", "color": "#7f5539", "free": true },
        { "name": "Midnight box", "kind": "deckBox", "color": "#26305e", "price": priced(40) },
        { "name": "Ember sleeves", "kind": "sleeve", "color": "#e8590c", "price": priced(25) },
        { "name": "Tide sleeves", "kind": "sleeve", "color": "#1098ad", "price": priced(25) },
        { "name": "Grove sleeves", "kind": "sleeve", "color": "#2f9e44", "price": priced(25) },
        { "name": "Golden sleeves", "kind": "sleeve", "color": "#f0b429", "description": "For winning ten matches." },
        { "name": "Forest playmat", "kind": "playmat", "color": "#1f3b28", "assetId": pictures.get("scenes/forest")?, "price": priced(60) },
        { "name": "Champion's playmat", "kind": "playmat", "color": "#5f3dc4", "assetId": pictures.get("scenes/arcane")?, "description": "For finishing the campaign's last fight or winning a tournament." },
        { "name": "Bronze ring", "kind": "outline", "color": "#a86a35", "outline": { "color2": "#f3c892", "width": 7 }, "free": true },
        { "name": "Tide pearls", "kind": "outline", "color": "#1c86b8", "outline": { "shape": "beads", "color2": "#d8f4ff", "width": 9 }, "price": priced(30) },
        { "name": "Royal gems", "kind": "outline", "color": "#d9a441", "outline": { "shape": "gems", "color2": "#8f3fe0", "width": 8 }, "price": priced(45) },
        { "name": "Ring of fire", "kind": "outline", "color": "#d9360b", "outline": { "shape": "flames", "color2": "#ffc93c", "width": 11, "glow": true, "motion": "pulse" }, "price": priced(60) },
        { "name": "Victor's laurel", "kind": "outline", "color": "#c98f1f", "outline": { "shape": "laurel", "color2": "#ffe9a8", "width": 10 }, "description": "For winning three matches in a row." },
    ]);
    for (l, id) in looks.as_array_mut().into_iter().flatten().zip(&ids) {
        l["id"] = json!(id);
        if l["kind"] == "sleeve" {
            let name = l["name"].as_str().unwrap_or_default().to_lowercase();
            let name = name.trim_end_matches(" sleeves");
            l["assetId"] = json!(pictures.get(&format!("demo/sleeves/{name}"))?);
        }
    }
    if g.is_demo && r.table.card_back_asset_id.is_none() {
        r.table.card_back_asset_id = Some(pictures.get("demo/sleeves/plain")?);
    }
    if g.is_demo && r.table.theme.background_asset_id.is_none() {
        r.table.theme.background_asset_id = Some(pictures.get("scenes/dawn")?);
    }
    if g.is_demo && r.progression.looks.is_empty() {
        let mut more = vec![
            json!({ "name": "Dawnstorm sleeves", "kind": "sleeve", "color": "#c98a3a", "assetId": pictures.get("demo/sleeves/dawn")?, "price": priced(60) }),
            json!({ "name": "Crimson sleeves", "kind": "sleeve", "color": "#6b1f2a", "assetId": pictures.get("demo/sleeves/crimson")?, "free": true }),
        ];
        for (name, file, price) in [
            ("Moss Golem", "golem", 0),
            ("Nereus", "nerissa", 0),
            ("Aurelius", "aurelia", 0),
            ("Zephyr", "zephyra", 0),
            ("Solaron", "solara", 40),
            ("Malzeth", "malzeth", 40),
            ("Velor", "velira", 30),
            ("Pyros", "pyra", 30),
            ("Morvane", "morvane", 30),
            ("The Warden", "warden", 30),
        ] {
            let mut look = json!({ "name": name, "kind": "avatar", "color": "#26405a", "assetId": pictures.get(&format!("demo/avatars/{file}"))? });
            match price {
                0 => look["free"] = json!(true),
                n => look["price"] = priced(n),
            }
            more.push(look);
        }
        for l in &mut more {
            l["id"] = json!(new_id());
        }
        looks
            .as_array_mut()
            .into_iter()
            .for_each(|x| x.append(&mut more));
    }
    let gold = Reward::Look {
        look_id: ids[5].clone(),
    };
    let pay = |r: &GameRules, n: u32| some_money(r, n);
    let pack = |r: &GameRules, n: u32| some_packs(r, false, n).or_else(|| some_money(r, 10 * n));
    let list = |x: Vec<Option<Reward>>| x.into_iter().flatten().collect::<Vec<_>>();
    if r.progression.looks.is_empty() {
        r.progression.looks = made(looks)?;
    }
    let gold = r.progression.look(&ids[5]).map(|_| gold);
    let laurel = (r.progression.look(&ids[12])).map(|l| Reward::Look {
        look_id: l.id.clone(),
    });
    if r.progression.achievements.is_empty() {
        let mut all = vec![
            json!({ "name": "First steps", "description": "Finish a match.", "kind": "play", "rewards": list(vec![pay(r, 10), Some(title("Newcomer"))]) }),
            json!({ "name": "First victory", "description": "Win a match.", "kind": "win", "rewards": list(vec![pack(r, 1)]) }),
            json!({ "name": "On a roll", "description": "Win three matches in a row.", "kind": "streak", "count": 3, "rewards": list(vec![pay(r, 30), laurel]) }),
            json!({ "name": "Veteran", "description": "Win ten matches.", "kind": "win", "count": 10, "rewards": list(vec![gold, Some(title("Veteran"))]) }),
            json!({ "name": "Quick work", "description": "Win before round 12.", "kind": "win", "maxTurns": 24, "secret": true, "rewards": list(vec![Some(title("Lightning")) ]) }),
        ];
        if r.packs.enabled {
            all.push(json!({ "name": "Pack rat", "description": "Open ten packs.", "kind": "openPacks", "count": 10, "rewards": list(vec![pay(r, 25)]) }));
            let n = (g.cards.len() / 2).max(1);
            all.push(json!({ "name": "Collector", "description": format!("Own {n} different cards."), "kind": "collect", "count": n, "rewards": list(vec![pack(r, 3), Some(title("Collector"))]) }));
        }
        for a in &mut all {
            a["id"] = json!(new_id());
        }
        r.progression.achievements = made(json!(all))?;
    }
    if r.progression.quests.is_default() {
        let mut daily = json!([
            { "name": "A match a day", "kind": "play", "rewards": list(vec![pay(r, 5)]) },
            { "name": "Win one", "kind": "win", "rewards": list(vec![pay(r, 10)]) },
            { "name": "Busy hands", "description": "Play 15 cards.", "kind": "playCards", "count": 15, "rewards": list(vec![pay(r, 8)]) },
            { "name": "Win two", "kind": "win", "count": 2, "rewards": list(vec![pack(r, 1)]) },
        ]);
        let mut weekly = json!([
            { "name": "Five wins", "kind": "win", "count": 5, "rewards": list(vec![pack(r, 2)]) },
            { "name": "Regular", "description": "Finish ten matches.", "kind": "play", "count": 10, "rewards": list(vec![pay(r, 40)]) },
        ]);
        for q in [&mut daily, &mut weekly] {
            for x in q.as_array_mut().into_iter().flatten() {
                x["id"] = json!(new_id());
            }
        }
        r.progression.quests = made(
            json!({ "enabled": true, "perDay": 2, "perWeek": 1, "daily": daily, "weekly": weekly }),
        )?;
    }
    Ok(())
}

fn add_shop(r: &mut GameRules, g: &Game, pictures: &Pictures) -> CoreResult<()> {
    // Only packs come with a currency of the shop's own.
    if r.packs.enabled && !r.packs.shop.enabled {
        let sold: Vec<ShopDeck> = if g.decks.len() > STARTERS {
            (g.rivals().iter().take(20))
                .map(|d| ShopDeck {
                    deck_id: d.id.clone(),
                    price: 600,
                    ..Default::default()
                })
                .collect()
        } else {
            vec![]
        };
        let shop = &mut r.packs.shop;
        shop.enabled = true;
        shop.currency = made(
            json!({ "name": "Coins", "icon": "🪙", "iconAssetId": pictures.get("icons/coin")?, "starting": 300, "perWin": 100, "perLoss": 30, "minTurns": 3 }),
        )?;
        if shop.decks.is_empty() {
            shop.decks = sold;
        }
    }
    let selling = r.packs.enabled && r.packs.shop.enabled;
    let coin = if selling {
        Some(String::new())
    } else {
        money(r)
    };
    let tab = |label: &str, shows: TabShows| ShopTab {
        id: new_id(),
        label: label.into(),
        shows,
    };
    let mut tabs = vec![];
    if selling {
        tabs.push(tab("Card packs", TabShows::Packs { packs: vec![] }));
    }
    let cards = tab("Cards", TabShows::Items);
    let looks = tab("Looks", TabShows::Items);
    let mut items: Vec<ShopItem> = vec![];
    let mut deals: Vec<DailyPick> = vec![];
    let mut featured = vec![];
    if let Some(coin) = &coin {
        for id in g.wares(8) {
            let price = [50, 120, 300, 500][g.rank(&id).min(3)];
            let mut item = for_sale(a_card(id, 1), coin, price)?;
            item.tab = cards.id.clone();
            deals.push(DailyPick {
                item: item.id.clone(),
                off: 25,
                only: false,
            });
            items.push(item);
        }
        if let Some(packs) = some_packs(r, false, 3).filter(|_| selling) {
            let mut item = for_sale(packs, coin, 220)?;
            item.name = "Starter bundle".into();
            item.badge = "Best value".into();
            item.limit = Some(1);
            item.tab = cards.id.clone();
            item.with = g.wares(1).into_iter().map(|id| a_card(id, 1)).collect();
            featured.push(Feature {
                id: new_id(),
                banner: Banner {
                    title: "Starter bundle".into(),
                    text: "Three booster packs and a rare find, once for every player.".into(),
                    color: "#5b2a86".into(),
                    ..Default::default()
                },
                item: item.id.clone(),
                ..Default::default()
            });
            items.insert(0, item);
        }
    }
    for l in &r.progression.looks {
        if let Some(p) = &l.price {
            let sells = Reward::Look {
                look_id: l.id.clone(),
            };
            let mut item = for_sale(sells, &p.currency, p.amount)?;
            item.tab = looks.id.clone();
            items.push(item);
        }
    }
    tabs.push(cards);
    if selling {
        tabs.push(tab("Decks", TabShows::Decks { decks: vec![] }));
    }
    if items.iter().any(|i| i.tab == looks.id) {
        tabs.push(looks);
    }
    r.campaigns.shops.push(Shop {
        id: new_id(),
        name: "Shop".into(),
        columns: Some(4),
        tabs,
        items,
        featured,
        daily: (!deals.is_empty()).then_some(DailyDeals {
            slots: 3,
            picks: deals,
            ..Default::default()
        }),
        ..Default::default()
    });
    Ok(())
}

/// What the campaign says; the demo's tells of its own people.
struct Story {
    name: &'static str,
    about: &'static str,
    welcome: [(&'static str, &'static str); 3],
    news: [(&'static str, &'static str); 2],
    guard: &'static str,
    boss: &'static str,
}

const DEMO_STORY: Story = Story {
    name: "The Veiled Crown",
    about: "The Bone King's lich has taken the crown of the realms. Cross the river or the hills, win over the crusade at the gate, and take it back.",
    welcome: [
        ("Old sailor", "So you are the one they sent. The **crown** is gone, and the realms are at each other's throats."),
        ("Old sailor", "Malzeth has it, the Veiled Lich. Everyone between here and there will want to see what you can do first."),
        ("Old sailor", "Win, and they let you pass. Lose, and you try again. That is all there is to it."),
    ],
    news: [
        ("Solaron", "Well fought. The Crusade will hold the gate behind you."),
        ("Solaron", "The lich is beyond the pass. Look around on the way: travelers left more than bones up there."),
    ],
    guard: "Solaron's gate",
    boss: "Malzeth, the Veiled Lich",
};

const PLAIN_STORY: Story = Story {
    name: "The Long Road",
    about: "Fight your way along the road, pick your path, and meet the champion at its end.",
    welcome: [
        (
            "",
            "Welcome! A long road lies ahead, and not everyone on it is friendly.",
        ),
        (
            "",
            "Win a fight and the way goes on. Lose, and you can try again.",
        ),
        ("", "Good luck. The champion is waiting at the end."),
    ],
    news: [
        ("", "You beat the gatekeeper! Few have come this far."),
        ("", "The champion has heard of you. Be ready."),
    ],
    guard: "Gatekeeper",
    boss: "The champion",
};

fn add_campaign(r: &mut GameRules, g: &Game, pictures: &Pictures) -> CoreResult<()> {
    let story = if g.is_demo { &DEMO_STORY } else { &PLAIN_STORY };
    let id = new_id();
    let lines = |list: &[(&str, &str)]| StopKind::Conversation {
        lines: (list.iter())
            .map(|(speaker, text)| Line {
                speaker: speaker.to_string(),
                text: text.to_string(),
                ..Default::default()
            })
            .collect(),
    };
    let ids: HashMap<&str, String> = [
        "welcome", "first", "fork", "river", "hills", "chest", "market", "guard", "news", "pass",
        "secret", "boss",
    ]
    .map(|k| (k, new_id()))
    .into();
    let (water, land) = (new_id(), new_id());
    let after = |keys: &[&str]| -> Vec<After> {
        keys.iter()
            .map(|k| After {
                stop: ids[k].clone(),
                option: None,
            })
            .collect()
    };
    let way = |option: &String| {
        vec![After {
            stop: ids["fork"].clone(),
            option: Some(option.clone()),
        }]
    };
    let gives = |list: Vec<Option<Reward>>| -> Vec<StopReward> {
        (list.into_iter().flatten())
            .map(|reward| StopReward {
                reward,
                stays: false,
            })
            .collect()
    };
    let win = |n: u32| {
        (money(r).into_iter())
            .map(|currency| Price {
                currency,
                amount: n,
            })
            .collect::<Vec<_>>()
    };
    let fight = |n: usize, boss: bool| {
        let who = &g.state.ai_opponents;
        // The demo has one opponent made for a first lesson.
        let teacher = who
            .iter()
            .find(|(i, _)| i.is_demo && i.name == "Tutorial Bot");
        StopKind::Battle {
            battle: Battle {
                deck: g.rival(n, boss),
                easy: n == 0 && !boss,
                opponent: match (n, boss) {
                    (0, false) => teacher.map(|(i, _)| i.id.clone()).unwrap_or_default(),
                    _ => String::new(),
                },
                every_win: win(if boss { 15 } else { 5 }),
                ..Default::default()
            },
        }
    };
    let shop = new_id();
    let mut items: Vec<ShopItem> = vec![];
    if let Some(currency) = money(r) {
        let mut goods = vec![];
        if let Some(p) = some_packs(r, true, 1) {
            goods.push((p, 20, 3));
        }
        for id in g.wares(12).into_iter().skip(8) {
            goods.push((a_card(id, 1), 25, 1));
        }
        for (sells, amount, limit) in goods {
            let mut item = for_sale(sells, &currency, amount)?;
            item.limit = Some(limit);
            items.push(item);
        }
    }
    let has_shop = !items.is_empty();
    let card = g.wares(1).pop();
    let some_card = |count| card.clone().map(|card_id| Reward::Card { card_id, count });
    let stop = |key: &str,
                name: &str,
                (x, y): (f64, f64),
                wait: Vec<After>,
                does: StopKind,
                rewards: Vec<StopReward>| Stop {
        id: ids[key].clone(),
        name: name.into(),
        x,
        y,
        after: wait,
        does,
        rewards,
        ..Default::default()
    };
    let chest = some_packs(r, true, 2)
        .or_else(|| some_money(r, 30))
        .or(some_card(1))
        .unwrap_or(title("Traveler"));
    let mut stops = vec![
        stop(
            "welcome",
            "The road begins",
            (8.0, 74.0),
            vec![],
            lines(&story.welcome),
            gives(vec![some_money(r, 10)]),
        ),
        stop(
            "first",
            "First fight",
            (19.0, 58.0),
            after(&["welcome"]),
            fight(0, false),
            gives(vec![some_money(r, 10)]),
        ),
        stop(
            "fork",
            "The fork",
            (30.0, 72.0),
            after(&["first"]),
            StopKind::Choice {
                options: vec![
                    ChoiceOption {
                        id: water.clone(),
                        label: "Follow the river".into(),
                        text: "Slower, but there is a market on the way.".into(),
                    },
                    ChoiceOption {
                        id: land.clone(),
                        label: "Over the hills".into(),
                        text: "Shorter, and somebody hid something up there.".into(),
                    },
                ],
            },
            vec![],
        ),
        stop(
            "river",
            "The river",
            (43.0, 86.0),
            way(&water),
            fight(1, false),
            gives(vec![some_money(r, 15)]),
        ),
        stop(
            "hills",
            "The hills",
            (42.0, 52.0),
            way(&land),
            fight(2, false),
            gives(vec![some_money(r, 15)]),
        ),
        stop(
            "chest",
            "Old chest",
            (54.0, 38.0),
            after(&["hills"]),
            StopKind::Reward { pick: None },
            gives(vec![Some(chest.clone())]),
        ),
        stop(
            "guard",
            story.guard,
            (66.0, 64.0),
            after(&["river", "hills"]),
            fight(0, true),
            gives(vec![some_money(r, 40), some_packs(r, true, 1)]),
        ),
        stop(
            "news",
            "Beyond the gate",
            (78.0, 78.0),
            after(&["guard"]),
            lines(&story.news),
            vec![],
        ),
        stop(
            "pass",
            "Mountain pass",
            (90.0, 60.0),
            after(&["news"]),
            fight(3, false),
            gives(vec![some_money(r, 20)]),
        ),
        stop(
            "secret",
            "Hidden cache",
            (94.0, 36.0),
            after(&["pass"]),
            StopKind::Reward { pick: None },
            gives(vec![some_card(2).or(Some(chest))]),
        ),
        stop(
            "boss",
            story.boss,
            (78.0, 26.0),
            after(&["pass"]),
            fight(1, true),
            gives(vec![
                some_money(r, 100),
                some_packs(r, true, 3),
                Some(title("Champion")),
                r.progression
                    .looks
                    .iter()
                    .find(|l| l.name == "Champion's playmat")
                    .map(|l| Reward::Look {
                        look_id: l.id.clone(),
                    }),
            ]),
        ),
    ];
    if has_shop {
        stops.push(stop(
            "market",
            "River market",
            (56.0, 88.0),
            after(&["river"]),
            StopKind::Shop { shop: shop.clone() },
            vec![],
        ));
    }
    for s in &mut stops {
        s.size = 9.0;
        s.secret = s.id == ids["secret"];
        if s.id == ids["guard"] || s.id == ids["boss"] {
            s.size = 12.5;
            s.color = Some("#a33327".into());
        }
    }
    let map: Screen = made(json!({
        "id": "map", "name": "Map", "backgroundColor": "#0f2a26",
        "backgroundAssetId": pictures.get("scenes/gloom")?,
        "backdrop": { "seconds": 40, "particles": { "kind": "fireflies", "count": 24 } }, "blocks": [],
    }))?;
    let c: &mut CampaignRules = &mut r.campaigns;
    c.list.push(Campaign {
        id: id.clone(),
        name: story.name.into(),
        description: story.about.into(),
        image_asset_id: Some(pictures.get("scenes/gloom")?),
        map,
        paths: PathLook {
            style: PathStyle::Dashed,
            ..Default::default()
        },
        stops,
        table_background: Backing {
            scene: "gloom".into(),
            image_asset_id: None,
        },
        ..Default::default()
    });
    if has_shop {
        c.shops.push(Shop {
            id: shop,
            name: "River market".into(),
            campaign: Some(id),
            items,
            ..Default::default()
        });
    }
    Ok(())
}

fn add_modes(r: &mut GameRules, g: &Game, pictures: &Pictures) -> CoreResult<()> {
    let night: Screen = made(json!({
        "id": "run", "name": "Run", "backgroundColor": "#0d1330",
        "backgroundAssetId": pictures.get("scenes/ember")?,
        "backdrop": { "seconds": 40, "particles": { "kind": "embers", "count": 30 } }, "blocks": [],
    }))?;
    let prize = |wins: u32, amount: u32, packs: u32| {
        let more = (packs > 0).then(|| some_packs(r, false, packs)).flatten();
        let mut rewards: Vec<Reward> = some_money(r, amount).into_iter().chain(more).collect();
        if rewards.is_empty() {
            rewards.push(title("Contender"));
        }
        RunPrize { wins, rewards }
    };
    let foe = |n: usize, from: u32, to: Option<u32>| Foe {
        deck: g.rival(n, false),
        easy: from == 1,
        from: Some(from),
        to,
        ..Default::default()
    };
    if r.campaigns.runs.is_empty() {
        let run = Run {
            id: new_id(),
            name: "The Gauntlet".into(),
            table_background: Backing {
                scene: "ember".into(),
                image_asset_id: None,
            },
            description: "Five fights in a row with a deck that grows after every win. Lose once and it is over.".into(),
            screen: Some(night),
            image_asset_id: Some(pictures.get(g.scene("demo/events/gauntlet", "scenes/ember"))?),
            starters: match g.starters() {
                [] => vec![String::new()],
                list => list.iter().map(|d| d.id.clone()).collect(),
            },
            fights: 5,
            foes: vec![
                foe(0, 1, Some(2)),
                foe(1, 1, Some(2)),
                foe(2, 3, Some(4)),
                foe(3, 3, Some(4)),
                Foe {
                    name: "The Warden".into(),
                    deck: g.rival(1, true),
                    boss: true,
                    from: Some(5),
                    ..Default::default()
                },
            ],
            cards: (g.wares(40).into_iter())
                .map(|card_id| OfferCard {
                    card_id,
                    weight: 1,
                    from: None,
                })
                .collect(),
            upgrades: vec![made::<Upgrade>(json!({
                "id": new_id(), "name": "Quick start", "text": "Begin every fight with one more card.", "bonus": { "startCards": 1 }, "limit": 2,
            }))?],
            prizes: vec![prize(1, 5, 0), prize(3, 20, 0), prize(5, 50, 2)],
            ..Default::default()
        };
        r.campaigns.runs.push(run);
    }
    if r.progression.tournaments.is_empty() {
        let first: Vec<Reward> = (some_money(r, 60).into_iter())
            .chain(some_packs(r, false, 2))
            .chain([title("Cup winner")])
            .collect();
        r.progression.tournaments = made(json!([{
            "id": new_id(), "name": "Open Cup", "tableBackground": { "scene": "morning" }, "description": "Eight players, three rounds. Bring your best deck.",
            "imageAssetId": pictures.get(g.scene("demo/events/cup", "scenes/dawn"))?,
            "players": 8, "bestOf": 1,
            "prizes": [{ "place": 1, "rewards": first }, { "place": 4, "rewards": [title("Contender")] }],
        }]))?;
    }
    Ok(())
}

/// A currency for prizes, if the game has none of its own yet.
fn add_gems(r: &mut GameRules, pictures: &Pictures) -> CoreResult<()> {
    if r.progression.currencies.iter().all(|c| c.expires) {
        let picture = pictures.get("icons/gem")?;
        r.progression.currencies.push(made(
            json!({ "id": new_id(), "currency": { "name": "Gems", "icon": "◆", "iconAssetId": picture, "starting": 20, "perWin": 5, "perLoss": 1 } }),
        )?);
    }
    Ok(())
}

/// A fair that comes back every winter, a week of login gifts and a path of
/// prizes for playing.
fn add_events(r: &mut GameRules, g: &Game, pictures: &Pictures) -> CoreResult<()> {
    add_gems(r, pictures)?;
    let gems = money(r).unwrap_or_default();
    let list = |x: Vec<Option<Reward>>| x.into_iter().flatten().collect::<Vec<_>>();
    let pay = |r: &GameRules, n: u32| some_money(r, n);
    let pack = |r: &GameRules, n: u32| some_packs(r, false, n).or_else(|| some_money(r, 10 * n));

    let (flakes, shop) = (new_id(), new_id());
    r.progression.currencies.push(made(json!({
        "id": flakes, "currency": { "name": "Snowflakes", "icon": "❄", "iconAssetId": pictures.get("icons/flake")?, "starting": 10, "perWin": 10, "perLoss": 3 },
    }))?);
    let mut items = vec![];
    if let Some(p) = some_packs(r, false, 1) {
        let mut item = for_sale(p, &flakes, 30)?;
        item.limit = Some(2);
        item.limit_every = LimitEvery::Day;
        items.push(item);
    }
    for id in g.wares(3) {
        let mut item = for_sale(a_card(id, 1), &flakes, 40)?;
        item.limit = Some(1);
        items.push(item);
    }
    items.push(for_sale(title("Snow Champion"), &flakes, 80)?);
    let ids: Vec<String> = items.iter().map(|i| format!("{shop}/{}", i.id)).collect();
    r.campaigns.shops.push(Shop {
        id: shop.clone(),
        name: "Midwinter stall".into(),
        items,
        ..Default::default()
    });
    let snow = |amount: u32| json!({ "type": "currency", "currency": flakes, "amount": amount });
    let step = |points: u32, rewards: Vec<Option<Reward>>| json!({ "id": new_id(), "points": points, "rewards": list(rewards) });
    let day = |rewards: Vec<Option<Reward>>| json!({ "rewards": list(rewards) });
    let card = |n: usize| g.wares(n + 1).into_iter().nth(n).map(|id| a_card(id, 1));
    r.live = made(json!({
        "events": [{
            "id": new_id(), "name": "Midwinter Fair", "tableBackground": { "scene": "frost" }, "description": "Win Snowflakes and spend them at the stall before the fair packs up.",
            "dates": { "from": "2026-12-15", "until": "2027-01-10", "yearly": true }, "announce": 7,
            "banner": { "title": "Midwinter Fair", "text": "Snowflakes for every match, and a stall to spend them at.", "color": "#1c5d99", "imageAssetId": pictures.get(g.scene("demo/events/fair", "scenes/frost"))? },
            "shops": [shop], "currencies": [flakes], "items": ids,
            "leftover": { "type": "convert", "into": { "to": gems, "per": 10, "gives": 1 } },
            "quests": [
                { "id": new_id(), "name": "Warm up", "description": "Finish three matches.", "kind": "play", "count": 3, "rewards": [snow(20)] },
                { "id": new_id(), "name": "Snowed in", "description": "Win five matches.", "kind": "win", "count": 5, "rewards": [snow(50)] },
            ],
        }],
        "login": { "enabled": true, "name": "Daily gifts", "again": true, "days": [
            day(vec![pay(r, 5)]), day(vec![pay(r, 5)]), day(vec![pack(r, 1)]), day(vec![pay(r, 10)]),
            day(vec![pay(r, 10)]), day(vec![card(3).or(pay(r, 15))]), day(vec![pack(r, 2), pay(r, 20)]),
        ] },
        "tracks": [{
            "id": new_id(), "name": "Path of cards", "description": "Every match and every quest takes you further.",
            "perWin": 10, "perLoss": 4, "perQuest": 15, "minTurns": 3,
            "steps": [
                step(10, vec![pay(r, 10)]), step(30, vec![pack(r, 1)]), step(60, vec![pay(r, 20)]), step(100, vec![card(4).or(pay(r, 20))]),
                step(150, vec![pack(r, 2)]), step(210, vec![pay(r, 40)]), step(280, vec![pack(r, 3)]), step(360, vec![Some(title("Pathfinder")), pay(r, 60)]),
            ],
        }],
    }))?;
    Ok(())
}

/// The ready-drawn screens, and pop-ups about what the game has. The other
/// templates are in the Front End tab.
/// The small line over the banner of a game that has nothing to announce yet.
const WELCOME: &str = "Welcome to";

/// Banners for Home from what the game has: its first pack or simply its own
/// cards, the lesson, and the campaign.
fn add_popups(r: &mut GameRules, g: &Game, pictures: &Pictures) -> CoreResult<()> {
    let tutorial = (g.state.scenarios.iter()).any(|(_, d)| d.tutorial.is_some());
    let campaign = r.campaigns.list.first();
    let first_pack = (r.packs.packs.iter()).find(|p| r.packs.enabled && !p.campaign_only);
    let to_packs = main_shop(r).map_or(
        json!({ "type": "packs" }),
        |s| json!({ "type": "shop", "shop": s.id }),
    );
    let mut popups = vec![];
    if let Some(p) = first_pack {
        let mut popup = json!({
            "id": new_id(), "kind": "set", "label": "New cards", "title": p.name, "button": "See the packs",
            "text": "Open a few packs and see what you find.",
            "go": to_packs, "background": { "scene": "dawn" }, "cards": g.wares(5), "pack": p.id,
        });
        if g.is_demo {
            popup["label"] = json!("New set");
            popup["text"] = json!(
                "Solaron rides against the Veiled Lich. The first packs are in the shop now."
            );
            popup["cards"] = json!(demo_cards(&[
                "Solaron, Dawnstorm Herald",
                "Malzeth, the Veiled Lich",
                "Ember Crag",
                "Tidepool Grotto",
                "Windswept Peak",
            ])?);
        }
        popups.push(popup);
    } else if !g.is_demo {
        // Without cards of its own the banner shows the game's best ones.
        let title: String = g.name.trim().chars().take(40).collect();
        popups.push(json!({
            "id": new_id(), "kind": "custom", "label": WELCOME, "title": title, "button": "Build a deck",
            "text": "Look through the cards, put a deck together, and play your first match.",
            "go": { "type": "decks" }, "cards": g.wares(5),
        }));
    }
    if tutorial {
        let mut popup = json!({
            "id": new_id(), "kind": "custom", "label": "New here?", "title": "Learn to play", "button": "Start the lesson",
            "text": "A short first match shows you the cards, the lands that pay for them, and how to win.",
            "go": { "type": "tutorial" }, "background": { "scene": "arcane" }, "shows": "nothing",
        });
        if g.is_demo {
            popup["shows"] = json!("picture");
            popup["pictureAssetId"] = json!(pictures.get("demo/figures/velira")?);
        }
        popups.push(popup);
    }
    if let Some(c) = campaign {
        let title: String = c.name.chars().take(40).collect();
        let mut popup = json!({
            "id": new_id(), "kind": "campaign", "label": "Campaign", "title": title, "button": "Start the road",
            "text": "Fight your way along the road, pick your path, and meet the champion at its end.",
            "go": { "type": "campaign" }, "background": { "scene": "gloom" }, "shows": "nothing",
        });
        if g.is_demo {
            popup["text"] = json!("The crown is gone and the realms are at each other's throats. Malzeth has it. Go and take it back.");
            popup["shows"] = json!("picture");
            popup["pictureAssetId"] = json!(pictures.get("demo/figures/malzeth")?);
        }
        popups.push(popup);
    }

    r.front_end.popups = made(json!({ "list": popups }))?;
    Ok(())
}

fn add_front_end(r: &mut GameRules, g: &Game, pictures: &Pictures) -> CoreResult<()> {
    if r.front_end.popups.is_default() {
        add_popups(r, g, pictures)?;
    }
    // Looks, options and table designs the creator set already stay.
    let mut out: FrontEnd = std::mem::take(&mut r.front_end);
    out.enabled = true;
    out.hub.enabled = true;
    // The demo's paintings are made for the first look of these screens.
    if !g.is_demo && out.hub.is_first_look() {
        out.hub.style = super::hub::AUTO_STYLE.into();
    }
    // The match looks like the rest; a table the creator placed zone by zone stays.
    if r.table.mode == TableMode::Auto {
        r.table.mode = TableMode::Realms;
    }
    for l in &mut out.table_looks {
        if l.table.mode == TableMode::Auto {
            l.table.mode = TableMode::Realms;
        }
    }
    if out.collection.is_default() {
        out.collection.binder = Some(Default::default());
    }
    if out.profile.is_default() {
        out.profile.titles = vec!["Beginner".into(), "Duelist".into()];
        out.profile.favorite_card = true;
    }
    if g.is_demo && out.table_looks.is_empty() {
        let price = money(r).map(|currency| Price {
            currency,
            amount: 60,
        });
        for (name, scene) in [
            ("Old forest", "forest"),
            ("Ember fields", "ember"),
            ("Arcane night", "arcane"),
        ] {
            let mut table = r.table.clone();
            table.theme.background_asset_id = Some(pictures.get(&format!("scenes/{scene}"))?);
            out.table_looks.push(TableLook {
                id: scene.into(),
                name: name.into(),
                table,
            });
            r.progression.looks.push(made(json!({
                "id": new_id(), "name": name, "kind": "table", "color": "#26405a", "tableLookId": scene,
                "assetId": pictures.get(&format!("scenes/{scene}"))?,
                "free": scene == "forest" || price.is_none(),
                "price": price.as_ref().filter(|_| scene != "forest"),
            }))?);
        }
    }
    r.front_end = out;
    Ok(())
}

/// Ids of the demo's cards, by name.
fn demo_cards(list: &[&str]) -> CoreResult<Vec<String>> {
    let names = demo::card_names();
    (list.iter())
        .map(|name| {
            (names.iter())
                .find(|(_, n)| n == name)
                .map(|(id, _)| id.clone())
                .ok_or_else(|| CoreError::Other(format!("the demo has no card {name}")))
        })
        .collect()
}

/// Faces for the demo's opponents, and three more who bring a deck of their
/// own. Demo content, so they go away with it.
fn add_opponents(project: &Project) -> CoreResult<()> {
    let pictures = Pictures(project);
    let state = State::load(&project.db().conn())?;
    let mut all: Vec<ItemInput> = vec![];
    for (name, picture) in [("Fire Devotee", "warden"), ("Tutorial Bot", "golem")] {
        if let Some((i, d)) = (state.ai_opponents.iter()).find(|(i, _)| i.is_demo && i.name == name)
        {
            let mut data = json!(d);
            data["iconAssetId"] = json!(pictures.get(&format!("demo/portraits/{picture}"))?);
            all.push(ItemInput {
                id: Some(i.id.clone()),
                name: name.into(),
                data,
            });
        }
    }
    let decks = decks::list(project.db())?;
    for (name, picture, deck, about) in [
        (
            "Aurelius",
            "aurelia",
            "Dawnstorm Crusade",
            "Fast Units that strike first and protect each other.",
        ),
        (
            "Nereus",
            "nerissa",
            "Water demo deck",
            "Draws cards and slows you down.",
        ),
        (
            "Malzeth",
            "malzeth",
            "Veilborn Covenant",
            "Raises Skeletons and outlasts you.",
        ),
    ] {
        if let Some(d) = decks.iter().find(|d| d.is_demo && d.name == deck) {
            all.push(ItemInput {
                id: None,
                name: name.into(),
                data: json!({
                    "description": about, "freeplay": true,
                    "iconAssetId": pictures.get(&format!("demo/portraits/{picture}"))?,
                    "deck": { "type": "always", "deckId": d.id },
                }),
            });
        }
    }
    project.db().with_transaction(|tx| {
        for input in all {
            save_item_tx(tx, SetupKind::AiOpponent, input, true)?;
        }
        Ok(())
    })
}

/// A few steps with the demo's own cards. Marked as demo content, so it goes
/// away with the cards it is about.
fn add_tutorial(project: &Project) -> CoreResult<()> {
    let ids = demo_cards(&["Ember Crag", "Searing Bolt", "Mossy Hollow"])?;
    let (crag, bolt, hollow) = (&ids[0], &ids[1], &ids[2]);
    let card = |id: &str, player: u32, zone: &str, copies: u32| json!({ "cardId": id, "player": player, "zone": zone, "copies": copies });
    let data = json!({
        "description": "Lands, a first spell and ending your turn.",
        "turn": 1, "activePlayer": 0, "phase": "main",
        "cards": [
            card(crag, 0, "hand", 1), card(bolt, 0, "hand", 1), card(hollow, 1, "hand", 1),
            card(crag, 0, "deck", 10), card(hollow, 1, "deck", 10),
        ],
        "tutorial": {
            "steps": [
                { "text": "Welcome! These are the cards in your hand.", "point": { "type": "zone", "zone": "hand", "player": 0 } },
                { "text": "Lands pay for everything else. Play Ember Crag.", "wait": { "type": "play", "cardId": crag } },
                { "text": "You can play one land a turn. Now end your turn.", "wait": { "type": "endTurn" } },
                { "text": "Your rival played a land too, and it is your turn again. Tap your land for Fire and cast Searing Bolt whenever you like." }
            ],
            "script": [
                { "turn": 2, "action": { "type": "play", "cardId": hollow } },
                { "turn": 2, "action": { "type": "endTurn" } }
            ],
            "ending": "You know the basics. Finish this match, or start your own."
        },
    });
    let input = ItemInput {
        id: None,
        name: "How to play".into(),
        data,
    };
    project.db().with_transaction(|tx| {
        save_item_tx(tx, SetupKind::Scenario, input, true)?;
        Ok(())
    })
}

// ---------------------------------------------------------------- the module

/// What the game has, lacks and has empty spots in.
pub fn status(project: &Project) -> CoreResult<Status> {
    let g = Game::load(project)?;
    let missing: Vec<Part> = (Part::ALL.into_iter())
        .filter(|p| !p.there(&g.state.rules))
        .collect();
    let answered = studio::document(project.db(), ANSWERED)?
        .and_then(|v| v["version"].as_u64())
        .unwrap_or(0);
    Ok(Status {
        offer: answered < VERSION as u64
            && !missing.is_empty()
            && !g.cards.is_empty()
            && !project.is_read_only(),
        missing,
        spots: spots(&g),
        packs_off: packs_off(&g.state.rules),
        cards: g.cards.len(),
        decks: g.decks.len(),
    })
}

/// The project was asked, or does not need asking; it will not be offered
/// this version again.
pub fn settle(project: &Project) -> CoreResult<()> {
    studio::save_document(project, ANSWERED, &json!({ "version": VERSION }))
}

fn packs_off(r: &GameRules) -> bool {
    Part::Packs.there(r) && !r.packs.enabled
}

/// Add the parts asked for. One the game has already is left alone. A shop
/// comes with card packs, and is left out while the game has them turned
/// off: every player owns every card then.
pub fn add(project: &Project, parts: &[Part]) -> CoreResult<Added> {
    let mut g = Game::load(project)?;
    let mut rules = g.state.rules.clone();
    // Realms has a place for everything; designed screens need a button.
    let own_front = Part::FrontEnd.there(&rules) && !rules.front_end.hub.enabled;
    let mut added = Added::default();
    let pictures = Pictures(project);
    for p in Part::ALL {
        let asked = parts.contains(&p)
            || (p == Part::Packs && parts.contains(&Part::Shop) && !Part::Shop.there(&rules));
        if !asked || p.there(&rules) || (p == Part::Shop && packs_off(&rules)) {
            continue;
        }
        match p {
            Part::Packs => add_packs(&mut rules, &g, &pictures),
            Part::Rewards => add_rewards(&mut rules, &g, &pictures),
            Part::Shop => add_shop(&mut rules, &g, &pictures),
            Part::Campaign => add_campaign(&mut rules, &g, &pictures),
            Part::Modes => add_modes(&mut rules, &g, &pictures),
            Part::Events => add_events(&mut rules, &g, &pictures),
            Part::FrontEnd => add_front_end(&mut rules, &g, &pictures),
        }?;
        added.parts.push(p);
        if own_front {
            added.no_button.push(p);
        }
    }
    // The screens came first, and nobody has changed their one banner: it makes
    // room for what there is to show now.
    if !added.parts.is_empty()
        && !added.parts.contains(&Part::FrontEnd)
        && rules.front_end.hub.enabled
        && only_welcome(&rules, &g)
    {
        add_popups(&mut rules, &g, &pictures)?;
    }
    if !added.parts.is_empty() {
        super::save_rules(project, &rules)?;
    }
    g.state.rules = rules;
    Ok(added)
}

/// The banners are still the ones a game without any parts begins with.
fn only_welcome(r: &GameRules, g: &Game) -> bool {
    match &r.front_end.popups.list[..] {
        [p] => p.label == WELCOME && p.title == g.name.trim() && p.button == "Build a deck",
        _ => false,
    }
}

/// Finished screens for a new game: with `whole`, every part; else the front
/// end alone, for whatever the creator makes.
pub fn dress(project: &Project, whole: bool) -> CoreResult<()> {
    let parts: &[Part] = if whole { &Part::ALL } else { &[Part::FrontEnd] };
    add(project, parts).map(|_| ())
}

/// The demo game: the demo content with every part set up around it.
pub fn demo_game(project: &Project) -> CoreResult<()> {
    demo::add(project)?;
    decks::add_demo(project)?;
    add_tutorial(project)?;
    add_opponents(project)?;
    add(project, &Part::ALL)?;
    // Still the demo's rules: removing the demo takes them back, except for
    // the parts.
    project.db().with_transaction(|tx| {
        tx.execute("UPDATE game_rules SET is_demo = 1", [])?;
        Ok(())
    })
}

/// `rules` with the ready-made parts of `from`.
fn with_parts(mut rules: GameRules, from: GameRules) -> GameRules {
    rules.packs = from.packs;
    rules.progression = from.progression;
    rules.campaigns = from.campaigns;
    rules.live = from.live;
    rules.front_end = from.front_end;
    rules
}

/// What stays of the demo's rules when the demo goes: the parts, if the game
/// has any, for the creator's own cards and decks.
pub(crate) fn after_demo(rules: GameRules) -> Option<GameRules> {
    let left = with_parts(GameRules::default(), rules);
    (left != GameRules::default()).then_some(left)
}

/// The rules are nothing but the finished screens an empty new project starts
/// with, untouched. Such a project still has no rules to play by.
fn only_screens(r: &GameRules) -> bool {
    let f = &r.front_end;
    let fresh = f.hub.enabled
        && f.hub.style == super::hub::AUTO_STYLE
        && f.hub.backgrounds.is_empty()
        && f.hub.hidden.is_empty()
        && f.screens.is_empty()
        && f.theme == Default::default()
        && matches!(&f.popups.list[..], [p] if p.label == WELCOME);
    fresh && without_screens(r.clone()) == GameRules::default()
}

fn without_screens(mut r: GameRules) -> GameRules {
    r.front_end = FrontEnd::default();
    if r.table.mode == TableMode::Realms {
        r.table.mode = TableMode::Auto;
    }
    r
}

/// The project's rules, if it has any to play by.
pub(crate) fn rules_to_play(conn: &rusqlite::Connection) -> CoreResult<Option<GameRules>> {
    Ok(super::load_rules_row(conn)?.filter(|r| !only_screens(r)))
}

/// Rules that come into a project in place of none keep its screens, unless
/// they bring a front end of their own.
pub(crate) fn keep_screens(conn: &rusqlite::Connection, new: &mut GameRules) -> CoreResult<()> {
    if let Some(own) = super::load_rules_row(conn)?.filter(only_screens) {
        if new.front_end == FrontEnd::default() {
            new.front_end = own.front_end;
            if new.table.mode == TableMode::Auto {
                new.table.mode = own.table.mode;
            }
        }
    }
    Ok(())
}

/// Add the demo content with `add`. If the game's rules are nothing but
/// parts, left by an earlier demo, the demo's rules come back around them.
pub(crate) fn with_demo_rules<T>(
    project: &Project,
    add: impl FnOnce() -> CoreResult<T>,
) -> CoreResult<T> {
    let own = super::get_rules(project.db())?;
    let none = GameRules::default();
    let only_parts = own != none && without_screens(with_parts(own.clone(), none.clone())) == none;
    let mut demo = demo::demo_file()?.rules;
    if let Some(d) = demo.as_mut().filter(|d| d.table.mode == TableMode::Auto) {
        d.table.mode = own.table.mode;
    }
    let (true, Some(demo)) = (only_parts, demo) else {
        return add();
    };
    let save = |rules: &GameRules, demo: bool| {
        (project.db()).with_transaction(|tx| super::save_rules_tx(tx, rules, demo).map(|_| ()))
    };
    // The demo's cards need its zones and phases, and its other rules need
    // the cards.
    let places = GameRules {
        zones: demo.zones.clone(),
        phases: demo.phases.clone(),
        ..none
    };
    save(&with_parts(places, own.clone()), false)?;
    let done = add();
    match &done {
        Ok(_) => save(&with_parts(demo, own), true)?,
        Err(_) => save(&own, false)?,
    }
    done
}

// --------------------------------------------------------------- empty spots

/// Visits every place that names a deck or a card. The visitor may change
/// the id; for a list, an empty one takes the entry away.
trait Visit {
    fn deck(&mut self, part: Part, place: &str, id: &mut String);
    fn card(&mut self, part: Part, place: &str, id: &mut String);
}

fn visit(r: &mut GameRules, v: &mut impl Visit) {
    fn reward(v: &mut impl Visit, part: Part, place: &str, x: &mut Reward) {
        if let Reward::Card { card_id, .. } = x {
            v.card(part, place, card_id);
        }
        if let Reward::Deck { deck_id, .. } = x {
            v.deck(part, place, deck_id);
        }
    }
    for c in &mut r.campaigns.list {
        let what = format!("campaign \"{}\"", c.name);
        if let Some(d) = c.own_deck.as_mut().filter(|d| !d.starter_deck.is_empty()) {
            v.deck(
                Part::Campaign,
                &format!("{what}, starting deck"),
                &mut d.starter_deck,
            );
        }
        for s in &mut c.stops {
            let place = format!("{what}, stop \"{}\"", s.name);
            if let StopKind::Battle { battle } = &mut s.does {
                v.deck(Part::Campaign, &place, &mut battle.deck);
                if let Some(d) = &mut battle.player_deck {
                    v.deck(Part::Campaign, &format!("{place}, the player's deck"), d);
                }
            }
            for x in &mut s.rewards {
                reward(v, Part::Campaign, &place, &mut x.reward);
            }
        }
    }
    let stalls: HashSet<String> = (r.live.events.iter())
        .flat_map(|e| e.shops.clone())
        .collect();
    for s in &mut r.campaigns.shops {
        let part = match s.campaign {
            Some(_) => Part::Campaign,
            None if stalls.contains(&s.id) => Part::Events,
            None => Part::Shop,
        };
        let place = format!("shop \"{}\"", s.name);
        for i in &mut s.items {
            for x in std::iter::once(&mut i.sells).chain(&mut i.with) {
                reward(v, part, &place, x);
            }
            for d in &mut i.decks {
                v.deck(part, &place, d);
            }
        }
    }
    for run in &mut r.campaigns.runs {
        let what = format!("run \"{}\"", run.name);
        if run.starters.is_empty() {
            run.starters.push(String::new());
        }
        for d in &mut run.starters {
            v.deck(Part::Modes, &format!("{what}, starting deck"), d);
        }
        for (n, f) in run.foes.iter_mut().enumerate() {
            let who = match f.name.trim() {
                "" => format!("opponent {}", n + 1),
                name => name.to_string(),
            };
            v.deck(Part::Modes, &format!("{what}, {who}"), &mut f.deck);
        }
        for x in run.prizes.iter_mut().flat_map(|p| &mut p.rewards) {
            reward(v, Part::Modes, &what, x);
        }
    }
    let p = &mut r.progression;
    for g in (p.achievements.iter_mut())
        .chain(&mut p.quests.daily)
        .chain(&mut p.quests.weekly)
    {
        let place = format!("goal \"{}\"", g.name);
        for x in &mut g.rewards {
            reward(v, Part::Rewards, &place, x);
        }
    }
    for t in &mut p.tournaments {
        let place = format!("tournament \"{}\"", t.name);
        for x in t.prizes.iter_mut().flat_map(|p| &mut p.rewards) {
            reward(v, Part::Modes, &place, x);
        }
    }
    for e in &mut r.live.events {
        let place = format!("event \"{}\"", e.name);
        for x in e.quests.iter_mut().flat_map(|q| &mut q.rewards) {
            reward(v, Part::Events, &place, x);
        }
    }
    for x in r.live.login.days.iter_mut().flat_map(|d| &mut d.rewards) {
        reward(v, Part::Events, "login gifts", x);
    }
    for t in &mut r.live.tracks {
        let place = format!("reward track \"{}\"", t.name);
        for x in t.steps.iter_mut().flat_map(|s| &mut s.rewards) {
            reward(v, Part::Events, &place, x);
        }
    }
    for c in &mut r.live.codes {
        let place = format!("bonus code \"{}\"", c.code);
        for x in &mut c.rewards {
            reward(v, Part::Events, &place, x);
        }
    }
    for p in &mut r.live.unlock_packs {
        let place = format!("Unlock Pack \"{}\"", p.name);
        for x in (p.rewards.iter_mut()).chain(p.chances.iter_mut().map(|c| &mut c.reward)) {
            reward(v, Part::Events, &place, x);
        }
    }
    for d in &mut r.packs.shop.decks {
        v.deck(Part::Shop, "decks for sale", &mut d.deck_id);
    }
    for s in r.front_end.drawn_mut() {
        let place = format!("screen \"{}\"", s.name);
        for b in &mut s.blocks {
            if let BlockKind::Cards { card_ids, .. } = &mut b.kind {
                for id in card_ids {
                    v.card(Part::FrontEnd, &place, id);
                }
            }
        }
    }
    for p in &mut r.front_end.popups.list {
        let place = format!("pop-up \"{}\"", p.title);
        for id in p.cards.iter_mut().filter(|c| !c.is_empty()) {
            v.card(Part::FrontEnd, &place, id);
        }
    }
}

struct Look<'a> {
    decks: HashSet<&'a str>,
    cards: HashSet<&'a str>,
    out: Vec<Spot>,
}

impl Look<'_> {
    fn note(&mut self, part: Part, place: &str, needs: &'static str) {
        let place = place.to_string();
        self.out.push(Spot { part, place, needs });
    }
}

impl Visit for Look<'_> {
    fn deck(&mut self, part: Part, place: &str, id: &mut String) {
        if !self.decks.contains(id.as_str()) {
            self.note(part, place, "deck");
        }
    }
    fn card(&mut self, part: Part, place: &str, id: &mut String) {
        if !self.cards.contains(id.as_str()) {
            self.note(part, place, "card");
        }
    }
}

fn live(state: &State) -> impl Iterator<Item = &str> {
    (state.cards.iter())
        .filter(|c| c.deleted_at.is_none())
        .map(|c| c.id.as_str())
}

fn spots(g: &Game) -> Vec<Spot> {
    let mut look = Look {
        decks: g.decks.iter().map(|d| d.id.as_str()).collect(),
        cards: live(&g.state).collect(),
        out: vec![],
    };
    visit(&mut g.state.rules.clone(), &mut look);
    if g.state.rules.packs.enabled {
        for p in &g.state.rules.packs.packs {
            if packs::odds(&g.state, p).is_empty() {
                look.note(Part::Packs, &format!("pack \"{}\"", p.name), "card");
            }
        }
    }
    let mut seen = HashSet::new();
    look.out.retain(|s| seen.insert((s.place.clone(), s.needs)));
    look.out
}

/// Puts a deck or card of the game where one is gone; the same one wherever
/// the same one was.
struct Fill {
    decks: HashSet<String>,
    cards: HashSet<String>,
    new_decks: Vec<String>,
    new_cards: Vec<String>,
    deck_for: HashMap<String, String>,
    card_for: HashMap<String, String>,
    next_deck: usize,
    next_card: usize,
}

fn pick(new: &[String], next: &mut usize) -> Option<String> {
    let id = new.get(*next % new.len().max(1))?.clone();
    *next += 1;
    Some(id)
}

impl Visit for Fill {
    fn deck(&mut self, _: Part, _: &str, id: &mut String) {
        if self.decks.contains(id) {
            return;
        }
        let known = self
            .deck_for
            .get(id.as_str())
            .filter(|_| !id.is_empty())
            .cloned();
        if let Some(new) = known.or_else(|| pick(&self.new_decks, &mut self.next_deck)) {
            self.deck_for
                .insert(std::mem::replace(id, new.clone()), new);
        }
    }
    fn card(&mut self, _: Part, _: &str, id: &mut String) {
        if self.cards.contains(id) {
            return;
        }
        let known = self.card_for.get(id.as_str()).cloned();
        if let Some(new) = known.or_else(|| pick(&self.new_cards, &mut self.next_card)) {
            self.card_for
                .insert(std::mem::replace(id, new.clone()), new);
        }
    }
}

/// Fill the empty spots with the decks and cards the game has. Returns how
/// many are left: without a deck, places for decks stay empty.
pub fn fill(project: &Project) -> CoreResult<Vec<Spot>> {
    let g = Game::load(project)?;
    let mut r = g.state.rules.clone();
    let mut f = Fill {
        decks: g.decks.iter().map(|d| d.id.clone()).collect(),
        cards: live(&g.state).map(String::from).collect(),
        new_decks: g.decks.iter().map(|d| d.id.clone()).collect(),
        new_cards: g.wares(usize::MAX),
        deck_for: HashMap::new(),
        card_for: HashMap::new(),
        next_deck: 0,
        next_card: 0,
    };
    visit(&mut r, &mut f);
    // Nothing is listed twice, and players do not buy a deck they start with
    // while there are others.
    let mut seen = HashSet::new();
    r.packs
        .shop
        .decks
        .retain(|d| seen.insert(d.deck_id.clone()));
    for run in &mut r.campaigns.runs {
        let mut seen = HashSet::new();
        run.starters.retain(|d| seen.insert(d.clone()));
        let gone = |c: &OfferCard| !f.cards.contains(&c.card_id);
        if !run.cards.is_empty() && run.cards.iter().all(gone) {
            run.cards = (g.wares(40).into_iter())
                .map(|card_id| OfferCard {
                    card_id,
                    weight: 1,
                    from: None,
                })
                .collect();
        }
    }
    for s in r.front_end.drawn_mut() {
        for b in &mut s.blocks {
            if let BlockKind::Cards { card_ids, .. } = &mut b.kind {
                let mut seen = HashSet::new();
                card_ids.retain(|c| seen.insert(c.clone()));
            }
        }
    }
    let empty: HashSet<String> = (g.state.rules.packs.packs.iter())
        .filter(|p| packs::odds(&g.state, p).is_empty())
        .map(|p| p.id.clone())
        .collect();
    if !empty.is_empty() && !g.cards.is_empty() {
        let pool = if g.find.is_empty() { &g.cards } else { &g.find };
        for p in r.packs.packs.iter_mut().filter(|p| empty.contains(&p.id)) {
            p.cards = pool.clone();
            p.set_id = None;
            p.filter = None;
        }
        if r.packs.locked_cards.iter().all(|c| !f.cards.contains(c)) {
            r.packs.locked_cards = g.find.clone();
        }
    }
    if r != g.state.rules {
        super::save_rules(project, &r)?;
    }
    Ok(spots(&Game::load(project)?))
}

/// A computer opponent is going away: whoever named it plays as a plain one,
/// and tournaments do without.
pub(crate) fn forget_opponent(r: &mut GameRules, id: &str) {
    let clear = |opponent: &mut String| {
        if opponent == id {
            opponent.clear();
        }
    };
    for s in r.campaigns.list.iter_mut().flat_map(|c| &mut c.stops) {
        if let StopKind::Battle { battle } = &mut s.does {
            clear(&mut battle.opponent);
        }
    }
    for f in r.campaigns.runs.iter_mut().flat_map(|x| &mut x.foes) {
        clear(&mut f.opponent);
    }
    for t in &mut r.progression.tournaments {
        t.opponents.retain(|o| o != id);
    }
    for a in r.front_end.actions_mut() {
        if let Action::Play { opponent, .. } = a {
            clear(opponent);
        }
    }
}

/// Decks a game with a deck shop comes with: the ones players have from the
/// start, and the ones for sale. The shop cannot sell a deck that is not in
/// the published game.
pub(crate) fn premade_decks(project: &Project) -> CoreResult<(Vec<String>, Vec<String>)> {
    let g = Game::load(project)?;
    let sold: Vec<String> = (g.state.rules.packs.shop.decks.iter())
        .map(|d| d.deck_id.clone())
        .filter(|id| g.decks.iter().any(|d| d.id == *id))
        .collect();
    let start = (g.starters().iter().map(|d| d.id.clone()))
        .filter(|id| !sold.contains(id))
        .collect();
    Ok((start, sold))
}
