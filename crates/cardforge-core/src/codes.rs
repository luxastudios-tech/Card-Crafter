//! What a player gets by typing in a code, and opening Unlock Packs. The
//! definitions are [`crate::setup::unlocks`].

use crate::engine::rng;
use crate::error::CoreResult;
use crate::fsutil::write_json_atomic;
use crate::player::{refuse, CollectionStore, Library};
use crate::progress::{self, Happening, ProgressView};
use crate::project::Project;
use crate::setup::campaigns::ShopItem;
use crate::setup::goals::Reward;
use crate::setup::refs::State;
use crate::setup::unlocks::UnlockPack;
use serde::Serialize;

/// Longest text taken as a code of any kind.
pub const MAX_TYPED: usize = 64;

/// What a code gave.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Redeemed {
    /// The creator's words; may be empty.
    pub message: String,
    pub rewards: Vec<Reward>,
    pub progress: ProgressView,
}

/// What was in an Unlock Pack.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unlocked {
    pub pack_id: String,
    pub rewards: Vec<Reward>,
    pub progress: ProgressView,
}

/// Codes for things that were bought, which are not bonus codes.
pub fn is_purchase_code(typed: &str) -> bool {
    let t: String = typed.chars().filter(|c| !c.is_whitespace()).collect();
    t.to_uppercase().starts_with(crate::purchases::CODE_PREFIX)
}

impl CollectionStore {
    /// Buying it alone would give the player nothing: a deck they have, or an
    /// Unlock Pack in which nothing is left for them.
    pub(crate) fn wasted_on(&self, state: &State, r: &Reward) -> bool {
        match r {
            Reward::UnlockPack { pack_id, .. } => (state.rules.live.unlock_packs.iter())
                .find(|p| &p.id == pack_id)
                .is_none_or(|p| draw(state, self, p, 0).is_empty()),
            Reward::Deck { .. } => self.already_has(state, r),
            _ => false,
        }
    }

    /// The same for a whole thing in a shop, bundled goods and decks included.
    pub(crate) fn item_wasted(&self, state: &State, i: &ShopItem) -> bool {
        let deck = |id: &String| {
            (state.decks.iter().find(|d| &d.id == id))
                .is_none_or(|d| self.bought_decks.contains(&d.name))
        };
        (i.goods()).all(|r| self.already_has(state, r) || self.wasted_on(state, r))
            && i.decks.iter().all(deck)
    }

    /// Something that is worth nothing a second time.
    fn already_has(&self, state: &State, r: &Reward) -> bool {
        match r {
            Reward::Title { title } => self.progress.titles.contains(title.trim()),
            Reward::Look { look_id } => (state.rules.progression.look(look_id))
                .is_none_or(|l| l.free || self.progress.looks.contains(look_id)),
            Reward::Deck { deck_id, .. } => (state.decks.iter())
                .find(|d| &d.id == deck_id)
                .is_none_or(|d| self.bought_decks.contains(&d.name)),
            _ => false,
        }
    }
}

/// What one pack holds: everything that is always in it, and then as many
/// draws as it has. Decks, looks and titles the player has are not drawn.
fn draw(state: &State, store: &CollectionStore, p: &UnlockPack, seed: u64) -> Vec<Reward> {
    let mut out = p.rewards.clone();
    let mut left: Vec<_> = (p.chances.iter())
        .filter(|c| !store.already_has(state, &c.reward) && !out.contains(&c.reward))
        .collect();
    let mut r = rng::seed(seed);
    for _ in 0..p.draws {
        let total: u64 = left.iter().map(|c| c.weight as u64).sum();
        if total == 0 {
            break;
        }
        let mut at = rng::below(&mut r, total);
        let i = (left.iter())
            .position(|c| {
                let hit = at < c.weight as u64;
                at = at.saturating_sub(c.weight as u64);
                hit
            })
            .unwrap_or(0);
        out.push(left.remove(i).reward.clone());
    }
    out
}

impl Library {
    /// Use a bonus code. Each works once for a player.
    pub fn redeem_code(
        &self,
        game_id: &str,
        project: &Project,
        typed: &str,
    ) -> CoreResult<Redeemed> {
        if typed.trim().is_empty() {
            return Err(refuse("type in a code first"));
        }
        if is_purchase_code(typed) {
            return Err(refuse("this game does not sell anything with codes"));
        }
        let unknown = || refuse("that code does not work here; check the spelling");
        if typed.chars().count() > MAX_TYPED {
            return Err(unknown());
        }
        let state = State::load(&project.db().conn())?;
        let code = (state.rules.live.codes.iter())
            .find(|c| !c.off && c.fits(typed))
            .ok_or_else(unknown)?;
        let mut store = self.load_collection(game_id)?;
        if store.progress.codes.contains(&code.id) {
            return Err(refuse("you have used this code already"));
        }
        if !code.dates.now() {
            return Err(refuse("this code does not work today"));
        }
        store.progress.codes.insert(code.id.clone());
        let (_, by_id) = Self::card_maps(project, game_id)?;
        progress::grant(&state, &mut store, &by_id, &code.rewards);
        progress::happened(&state, &mut store, &by_id, &Happening::Cards);
        write_json_atomic(&self.collection_file(game_id)?, &store)?;
        Ok(Redeemed {
            message: code.message.trim().to_string(),
            rewards: code.rewards.clone(),
            progress: progress::view(&state, &store),
        })
    }

    /// Open one of the Unlock Packs the player has.
    pub fn open_unlock_pack(
        &self,
        game_id: &str,
        project: &Project,
        pack_id: &str,
    ) -> CoreResult<Unlocked> {
        let state = State::load(&project.db().conn())?;
        let pack = (state.rules.live.unlock_packs.iter())
            .find(|p| p.id == pack_id)
            .ok_or_else(|| refuse("this game does not have that pack"))?;
        let mut store = self.load_collection(game_id)?;
        let have = store.progress.unlocks.get(pack_id).copied().unwrap_or(0);
        if have == 0 {
            return Err(refuse(format!("you have no \"{}\" to open", pack.name)));
        }
        let rewards = draw(&state, &store, pack, crate::packs::random_seed());
        if rewards.is_empty() {
            return Err(refuse(format!(
                "you already have everything in \"{}\", so it stays closed",
                pack.name
            )));
        }
        if have == 1 {
            store.progress.unlocks.remove(pack_id);
        } else {
            store.progress.unlocks.insert(pack_id.into(), have - 1);
        }
        let (_, by_id) = Self::card_maps(project, game_id)?;
        progress::grant(&state, &mut store, &by_id, &rewards);
        progress::happened(&state, &mut store, &by_id, &Happening::Cards);
        write_json_atomic(&self.collection_file(game_id)?, &store)?;
        Ok(Unlocked {
            pack_id: pack_id.into(),
            rewards,
            progress: progress::view(&state, &store),
        })
    }
}
