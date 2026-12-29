//! Goods sold for real money. The money never comes near Homebrew: a creator
//! sells codes wherever they like, and a receipt service of their own turns
//! a code into a receipt for one player's computer. This module is the part
//! that needs no internet: what a game says about its store, checking a
//! receipt, giving the goods, and taking them back when a sale is undone.
//!
//! Talking to the service is the work of the purchases addon
//! (`plugins/purchases`). Nothing here can make a receipt.

use crate::campaign::{Purse, StorePurse};
use crate::decks;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{now_iso, read_json, write_json_atomic};
use crate::player::{refuse, CollectionStore, Library};
use crate::progress;
use crate::project::Project;
use crate::publish::{game, key};
use crate::setup::campaigns::{Shop, ShopItem};
use crate::setup::goals::Reward;
use crate::setup::refs::State;
use crate::updates;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The addon that talks to receipt services.
pub const PLUGIN: &str = "cardforge.purchases";
pub const RECEIPT_FORMAT: &str = "homebrew.receipt";
pub const STATUS_FORMAT: &str = "homebrew.status";
/// The creator's side, kept in the project. Holds nothing secret.
pub const FILE: &str = "sales.json";
/// What codes begin with, which tells them apart from a game's bonus codes.
pub const CODE_PREFIX: &str = "HB.";
const CODE_LETTERS: usize = 16;
const ALPHABET: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const DEVICE_FILE: &str = "computer.json";

// --------------------------------------------------------------- the store

/// Where a game's receipts come from, in its signed manifest. The game takes
/// receipts signed with this key only.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct StoreAddress {
    /// The receipt service.
    pub address: String,
    /// Base64 Ed25519 public key.
    pub key: String,
    /// The web page where codes are sold; empty: none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page: String,
}

pub fn load(project: &Project) -> CoreResult<StoreAddress> {
    let p = project.root().join(FILE);
    if p.exists() {
        read_json(&p)
    } else {
        Ok(StoreAddress::default())
    }
}

/// A web page, as people paste it. Unlike a service's address it may have a
/// question part.
pub(crate) fn check_page(text: &str) -> Result<String, String> {
    let s = text.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    let s = if s.contains("://") {
        s.to_string()
    } else {
        format!("https://{s}")
    };
    let bad = |c: char| c.is_whitespace() || c.is_control() || "\"'<>\\`".contains(c);
    if s.len() > 500 || s.chars().any(bad) {
        return Err("the page where codes are sold is not a web address".into());
    }
    updates::check_address(s.split(['?', '#']).next().unwrap_or_default())
        .map_err(|e| format!("the page where codes are sold: {e}"))?;
    Ok(s)
}

fn valid_key(k: &str) -> bool {
    use base64::Engine;
    (base64::engine::general_purpose::STANDARD.decode(k)).is_ok_and(|b| b.len() == 32)
}

impl StoreAddress {
    pub fn ready(&self) -> bool {
        !self.address.is_empty() && !self.key.is_empty()
    }

    /// Tidied up, or why it cannot be used.
    pub fn checked(&self) -> Result<Self, String> {
        let address = match self.address.trim() {
            "" => String::new(),
            a => updates::check_address(a)?,
        };
        let key = self.key.trim().to_string();
        if !key.is_empty() && !valid_key(&key) {
            return Err("the store's key is damaged".into());
        }
        Ok(Self {
            address,
            key,
            page: check_page(&self.page)?,
        })
    }
}

pub fn save(project: &Project, s: &StoreAddress) -> CoreResult<StoreAddress> {
    project.ensure_writable()?;
    let s = s.checked().map_err(refuse)?;
    write_json_atomic(&project.root().join(FILE), &s)?;
    Ok(s)
}

/// Something sold for real money, by its shop and item.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Product {
    /// `<shop id>/<item id>`: what codes and receipts name.
    pub id: String,
    pub shop: String,
    pub item: ShopItem,
    /// A second computer would get it all again: currency, packs, cards.
    pub spends: bool,
    /// What is in it depends on chance, or buys something that does.
    pub chance: bool,
}

fn lasting(r: &Reward) -> bool {
    matches!(r, Reward::Look { .. } | Reward::Title { .. })
}

pub fn products(state: &State) -> Vec<Product> {
    let of = |s: &Shop| {
        (s.items.iter().filter(|i| i.paid.is_some()))
            .map(|i| Product {
                id: format!("{}/{}", s.id, i.id),
                shop: s.name.clone(),
                item: i.clone(),
                spends: !i.decks.is_empty() || !i.goods().all(lasting),
                chance: i.goods().any(|r| {
                    matches!(
                        r,
                        Reward::Packs { .. }
                            | Reward::Points { .. }
                            | Reward::Currency { .. }
                            | Reward::UnlockPack { .. }
                    )
                }),
            })
            .collect::<Vec<_>>()
    };
    state.rules.campaigns.shops.iter().flat_map(of).collect()
}

/// Why a game with goods for real money cannot be published yet.
pub fn problem(state: &State, store: &StoreAddress) -> Option<String> {
    (!products(state).is_empty() && !store.ready()).then(|| {
        "the shop sells something for real money, but the store is not set up; do that under Sales"
            .into()
    })
}

/// What goes into the manifest: nothing unless something is sold.
pub fn for_publish(project: &Project) -> CoreResult<Option<StoreAddress>> {
    let state = State::load(&project.db().conn())?;
    if products(&state).is_empty() {
        return Ok(None);
    }
    let s = load(project)?.checked().map_err(refuse)?;
    Ok(s.ready().then_some(s))
}

// ------------------------------------------------------- the creator's keys

/// What only the creator has: the store signs with `secret`, and answers
/// Homebrew because of `admin`. Kept in the app's own folder, by project,
/// never in the project, which people share.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoreKeys {
    pub key: String,
    pub secret: String,
    pub admin: String,
}

/// The file a creator keeps somewhere safe.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Backup {
    format: String,
    about: String,
    address: String,
    keys: StoreKeys,
}

const BACKUP_FORMAT: &str = "homebrew.store-backup";

/// The stores set up on this computer.
#[derive(Debug, Clone)]
pub struct StoreBook {
    dir: PathBuf,
}

impl StoreBook {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("stores"),
        }
    }

    fn path(&self, project: &str) -> CoreResult<PathBuf> {
        let ok = |c: char| c.is_ascii_alphanumeric() || c == '-';
        if project.is_empty() || project.len() > 80 || !project.chars().all(ok) {
            return Err(refuse("the project has no usable id"));
        }
        Ok(self.dir.join(format!("{project}.json")))
    }

    pub fn load(&self, project: &str) -> CoreResult<Option<StoreKeys>> {
        let p = self.path(project)?;
        p.exists().then(|| read_json(&p)).transpose()
    }

    pub fn save(&self, project: &str, k: &StoreKeys) -> CoreResult<()> {
        if !valid_key(&k.key) || k.secret.is_empty() || k.admin.is_empty() {
            return Err(refuse("the store's keys are damaged"));
        }
        let p = self.path(project)?;
        std::fs::create_dir_all(&self.dir).at(&self.dir)?;
        write_json_atomic(&p, k)
    }

    /// Write everything needed to run this store from another computer.
    pub fn back_up(&self, project: &Project, to: &Path) -> CoreResult<()> {
        let keys = (self.load(&project.manifest().id)?)
            .ok_or_else(|| refuse("this computer has no keys for this game's store"))?;
        let b = Backup {
            format: BACKUP_FORMAT.into(),
            about: "The keys of a Homebrew store. Whoever has this file can make codes for the game, so keep it to yourself.".into(),
            address: load(project)?.address,
            keys,
        };
        write_json_atomic(to, &b)
    }

    /// Bring a backup back, for this project.
    pub fn restore(&self, project: &Project, from: &Path) -> CoreResult<StoreAddress> {
        let bad = || refuse("this is not the backup of a store");
        let b: Backup = read_json(from).map_err(|_| bad())?;
        if b.format != BACKUP_FORMAT {
            return Err(bad());
        }
        let mut s = load(project)?;
        s.address = b.address;
        s.key.clone_from(&b.keys.key);
        self.save(&project.manifest().id, &b.keys)?;
        save(project, &s)
    }
}

// ---------------------------------------------------------------- the codes

/// A code as the service knows it, `HB.ABCD-EFGH-JKMN-PQRS`, however it was
/// typed. `None`: it is not one of these.
pub fn tidy_code(text: &str) -> Option<String> {
    let t: String = (text.chars())
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect();
    let rest: String = (t.strip_prefix(CODE_PREFIX)?.chars())
        .filter(|c| *c != '-')
        // Letters people mix up are not in the alphabet.
        .map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect();
    if rest.chars().count() != CODE_LETTERS || !rest.chars().all(|c| ALPHABET.contains(c)) {
        return None;
    }
    let parts: Vec<&str> = (0..CODE_LETTERS)
        .step_by(4)
        .map(|i| &rest[i..i + 4])
        .collect();
    Some(format!("{CODE_PREFIX}{}", parts.join("-")))
}

// ------------------------------------------------------------- the receipts

/// Something the store signed. The signature is over the text exactly as it
/// is, so nothing depends on how JSON is written.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Signed {
    pub content: String,
    pub signature: String,
}

impl Signed {
    fn open<T: DeserializeOwned>(&self, store_key: &str, format: &str) -> CoreResult<T> {
        if !key::verify(store_key, self.content.as_bytes(), &self.signature) {
            return Err(refuse("the answer is not from this game's store"));
        }
        #[derive(Deserialize)]
        struct Head {
            format: String,
        }
        let bad = |_| refuse("the store's answer cannot be read; look for a newer Homebrew Player");
        let head: Head = serde_json::from_str(&self.content).map_err(bad)?;
        if head.format != format {
            return Err(refuse("the store's answer is not for this question"));
        }
        serde_json::from_str(&self.content).map_err(bad)
    }
}

/// One code, used on one computer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub format: String,
    pub game: String,
    /// The sale. The same on each computer that used the code.
    pub order: String,
    /// [`Product::id`].
    pub item: String,
    pub device: String,
    pub issued: String,
}

/// The sales, of those asked about, that were undone.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub format: String,
    pub game: String,
    pub device: String,
    pub at: String,
    pub cancelled: Vec<String>,
}

// ---------------------------------------------------------- Homebrew Player

/// `purchases/<game id>.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Bought {
    list: Vec<Entry>,
    /// When the store was last asked about undone sales.
    #[serde(skip_serializing_if = "Option::is_none")]
    asked: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    receipt: Signed,
    at: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cancelled: bool,
}

/// A purchase, for the player to see.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Purchase {
    pub order: String,
    /// [`Product::id`]; the game may not have it any more.
    pub item: String,
    pub at: String,
    pub cancelled: bool,
}

/// What a code gave.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Received {
    pub item: String,
    pub rewards: Vec<Reward>,
    /// Decks that came with it.
    pub decks: Vec<Reward>,
    /// It was used on this computer before; only what was missing came back.
    pub again: bool,
}

/// What a player's game knows about its store.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreView {
    /// The host the player's computer will talk to.
    pub host: String,
    pub page: String,
    /// Who sells: the game's publisher.
    pub seller: String,
    pub bought: Vec<Purchase>,
}

#[derive(Serialize, Deserialize)]
struct Computer {
    secret: String,
}

fn product<'a>(state: &'a State, id: &str) -> Option<&'a ShopItem> {
    let (shop, item) = id.split_once('/')?;
    let s = (state.rules.campaigns.shops.iter()).find(|s| s.id == shop)?;
    s.items.iter().find(|i| i.id == item)
}

impl Library {
    fn purchases_file(&self, game: &str) -> CoreResult<PathBuf> {
        self.kept("purchases", game)
    }

    /// The store of an installed game, read from its signed file.
    pub fn store_of(&self, game: &str) -> CoreResult<Option<StoreAddress>> {
        self.get(game)?;
        let m = game::read_manifest(&self.package_path(game)?)?;
        match m.store {
            Some(s) => {
                let s = s.checked().map_err(refuse)?;
                Ok(s.ready().then_some(s))
            }
            None => Ok(None),
        }
    }

    fn need_store(&self, game: &str) -> CoreResult<StoreAddress> {
        self.store_of(game)?
            .ok_or_else(|| refuse("this game does not sell anything with codes"))
    }

    /// This computer's name in one game's store: random, and another one in
    /// every game, so that stores cannot compare notes.
    pub fn device(&self, game: &str) -> CoreResult<String> {
        let p = self.root().join(DEVICE_FILE);
        let known: Option<Computer> = p.exists().then(|| read_json(&p)).transpose()?;
        let secret = match known {
            Some(c) if c.secret.len() == 64 => c.secret,
            _ => {
                let mut b = [0u8; 32];
                getrandom::fill(&mut b)
                    .map_err(|e| CoreError::Other(format!("no random numbers: {e}")))?;
                let secret = hex::encode(b);
                write_json_atomic(
                    &p,
                    &Computer {
                        secret: secret.clone(),
                    },
                )?;
                secret
            }
        };
        let mut h = Sha256::new();
        h.update(secret.as_bytes());
        h.update(b"/");
        h.update(game.as_bytes());
        Ok(hex::encode(h.finalize())[..32].to_string())
    }

    fn load_bought(&self, game: &str) -> CoreResult<Bought> {
        let p = self.purchases_file(game)?;
        if p.exists() {
            read_json(&p)
        } else {
            Ok(Bought::default())
        }
    }

    fn save_bought(&self, game: &str, b: &Bought) -> CoreResult<()> {
        let p = self.purchases_file(game)?;
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).at(d)?;
        }
        write_json_atomic(&p, b)
    }

    /// The receipts that hold: signed by this store, for this game and this
    /// computer. Others are as if they were not there.
    fn receipts(
        &self,
        game: &str,
        store: &StoreAddress,
        b: &Bought,
    ) -> CoreResult<Vec<(Receipt, usize)>> {
        let device = self.device(game)?;
        Ok((b.list.iter().enumerate())
            .filter_map(|(n, e)| {
                let r: Receipt = e.receipt.open(&store.key, RECEIPT_FORMAT).ok()?;
                (r.game == game && r.device == device).then_some((r, n))
            })
            .collect())
    }

    pub fn store_view(&self, game: &str) -> CoreResult<Option<StoreView>> {
        let Some(store) = self.store_of(game)? else {
            return Ok(None);
        };
        let b = self.load_bought(game)?;
        let bought = (self.receipts(game, &store, &b)?.into_iter())
            .map(|(r, n)| Purchase {
                order: r.order,
                item: r.item,
                at: b.list[n].at.clone(),
                cancelled: b.list[n].cancelled,
            })
            .collect();
        Ok(Some(StoreView {
            host: updates::host_of(&store.address).into(),
            page: store.page,
            seller: self.get(game)?.publisher,
            bought,
        }))
    }

    /// Where to buy something of the open game, by [`Product::id`].
    pub fn page_for(&self, game: &str, project: &Project, item: &str) -> CoreResult<String> {
        let store = self.need_store(game)?;
        let state = State::load(&project.db().conn())?;
        let settled = {
            let mut c = self.load_collection(game)?;
            c.settle(&state.rules);
            c
        };
        if product(&state, item).is_some_and(|i| settled.item_wasted(&state, i)) {
            // Before they pay for nothing.
            return Err(refuse("you already have everything in this"));
        }
        let own = product(&state, item)
            .and_then(|i| i.paid.as_ref())
            .map(|p| p.page.trim())
            .filter(|p| !p.is_empty());
        let page = check_page(own.unwrap_or(&store.page)).map_err(refuse)?;
        if page.is_empty() {
            return Err(refuse(
                "the creator of this game did not say where codes are sold",
            ));
        }
        Ok(page)
    }

    /// What the addon needs to use a code: the store and this computer.
    pub fn store_question(&self, game: &str) -> CoreResult<(StoreAddress, String)> {
        Ok((self.need_store(game)?, self.device(game)?))
    }

    /// Change the collection and the list of purchases together or not at all.
    fn with_bought<T>(
        &self,
        game: &str,
        b: &mut Bought,
        store: &mut CollectionStore,
        f: impl FnOnce(&mut Bought, &mut CollectionStore) -> CoreResult<T>,
    ) -> CoreResult<T> {
        let before = store.clone();
        let out = f(b, store)?;
        let file = self.collection_file(game)?;
        write_json_atomic(&file, &*store)?;
        if let Err(e) = self.save_bought(game, b) {
            let _ = write_json_atomic(&file, &before);
            return Err(e);
        }
        Ok(out)
    }

    /// Take in a receipt the service made for this computer, and give what
    /// was bought. The same receipt gives things that last again, should
    /// they be missing, but never twice what can be spent.
    pub fn take_receipt(
        &self,
        game: &str,
        project: &Project,
        signed: &Signed,
    ) -> CoreResult<Received> {
        let store = self.need_store(game)?;
        let r: Receipt = signed.open(&store.key, RECEIPT_FORMAT)?;
        if r.game != game {
            return Err(refuse("this code is for another game"));
        }
        if r.device != self.device(game)? {
            return Err(refuse("this receipt is for another computer"));
        }
        let state = State::load(&project.db().conn())?;
        let item = product(&state, &r.item).cloned().ok_or_else(|| {
            refuse("this version of the game does not have what the code is for; look for an update, then try again")
        })?;
        let mut b = self.load_bought(game)?;
        let known =
            (self.receipts(game, &store, &b)?.into_iter()).find(|(x, _)| x.order == r.order);
        let again = match known {
            Some((_, n)) if b.list[n].cancelled => {
                return Err(refuse("this purchase was cancelled by its seller"))
            }
            known => known.is_some(),
        };
        let every = if item.decks.is_empty() || again {
            vec![]
        } else {
            decks::list(project.db())?
        };
        let rewards: Vec<Reward> = (item.goods())
            .filter(|x| !again || lasting(x))
            .cloned()
            .collect();
        let (_, keys) = Self::card_maps(project, game)?;
        let mut c = self.load_collection(game)?;
        self.with_bought(game, &mut b, &mut c, |b, c| {
            c.settle(&state.rules);
            let mut purse = StorePurse {
                store: c,
                keys: &keys,
            };
            purse.grant(&state, &rewards);
            if !every.is_empty() {
                purse.decks(&state, &every, &item.decks);
            }
            if !again {
                b.list.push(Entry {
                    receipt: signed.clone(),
                    at: now_iso(),
                    cancelled: false,
                });
            }
            Ok(())
        })?;
        Ok(Received {
            item: r.item,
            rewards,
            decks: (every.iter().filter(|d| item.decks.contains(&d.id)))
                .map(|d| Reward::Deck {
                    deck_id: d.id.clone(),
                    name: d.name.clone(),
                    cover_card_id: (d.leader_id.clone())
                        .or_else(|| d.cards.first().map(|e| e.card_id.clone()))
                        .unwrap_or_default(),
                })
                .collect(),
            again,
        })
    }

    /// The sales to ask the store about, if it is time: once a day.
    pub fn orders_to_ask(&self, game: &str) -> CoreResult<Vec<String>> {
        let Some(store) = self.store_of(game)? else {
            return Ok(vec![]);
        };
        let b = self.load_bought(game)?;
        let today = |t: &String| t.get(..10) == now_iso().get(..10);
        if b.asked.as_ref().is_some_and(today) {
            return Ok(vec![]);
        }
        Ok((self.receipts(game, &store, &b)?.into_iter())
            .filter(|(_, n)| !b.list[*n].cancelled)
            .map(|(r, _)| r.order)
            .collect())
    }

    /// Take in the store's answer, and take back what came from sales that
    /// were undone. Returns those purchases.
    pub fn take_status(
        &self,
        game: &str,
        project: &Project,
        signed: &Signed,
    ) -> CoreResult<Vec<Purchase>> {
        let store = self.need_store(game)?;
        let s: Status = signed.open(&store.key, STATUS_FORMAT)?;
        if s.game != game || s.device != self.device(game)? {
            return Err(refuse("the store's answer is not for this question"));
        }
        let state = State::load(&project.db().conn())?;
        let mut b = self.load_bought(game)?;
        let gone: Vec<(Receipt, usize)> = (self.receipts(game, &store, &b)?.into_iter())
            .filter(|(r, n)| s.cancelled.contains(&r.order) && !b.list[*n].cancelled)
            .collect();
        b.asked = Some(now_iso());
        if gone.is_empty() {
            self.save_bought(game, &b)?;
            return Ok(vec![]);
        }
        // Another purchase may have brought the same look.
        let left: Vec<Reward> = (self.receipts(game, &store, &b)?.iter())
            .filter(|(r, n)| !b.list[*n].cancelled && !s.cancelled.contains(&r.order))
            .filter_map(|(r, _)| product(&state, &r.item))
            .flat_map(|i| i.goods().filter(|x| lasting(x)).cloned())
            .collect();
        let every = decks::list(project.db())?;
        let (_, keys) = Self::card_maps(project, game)?;
        let mut c = self.load_collection(game)?;
        self.with_bought(game, &mut b, &mut c, |b, c| {
            c.settle(&state.rules);
            let mut out = vec![];
            for (r, n) in gone {
                b.list[n].cancelled = true;
                if let Some(i) = product(&state, &r.item) {
                    let back: Vec<Reward> =
                        i.goods().filter(|x| !left.contains(x)).cloned().collect();
                    progress::take_back(&state, c, &keys, &back);
                    for d in i
                        .decks
                        .iter()
                        .filter_map(|id| every.iter().find(|d| &d.id == id))
                    {
                        progress::take_deck_back(c, &keys, d, &every);
                    }
                }
                out.push(Purchase {
                    order: r.order,
                    item: r.item,
                    at: b.list[n].at.clone(),
                    cancelled: true,
                });
            }
            Ok(out)
        })
    }

    /// The purchases addon as it lies in a game's file, checked by hash,
    /// written to `to`. `false`: the game carries none.
    pub fn addon_of(&self, game: &str, to: &Path) -> CoreResult<bool> {
        match game::plugin_bytes(&self.package_path(game)?)? {
            Some(bytes) => {
                std::fs::write(to, bytes).at(to)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }
}
