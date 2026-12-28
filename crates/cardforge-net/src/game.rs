//! A game as this computer has it, ready for online matches.

use crate::protocol::{DeckSubmission, Face, GameTag};
use cardforge_core::decks::{self, DeckEntry, DeckKind};
use cardforge_core::engine::bench::game_def;
use cardforge_core::engine::{GameDef, ENGINE_RULES_VERSION, MAX_DECK_CARDS};
use cardforge_core::error::CoreResult;
use cardforge_core::extensions::Registry;
use cardforge_core::player::InstalledGame;
use cardforge_core::project::Project;
use cardforge_core::setup::goals::LookKind;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::versions::{print_exists, Prints};
use std::collections::BTreeMap;
use std::sync::Arc;

/// One way to play the game: its rules for the engine and for decks.
pub struct Format {
    pub def: Arc<GameDef>,
    state: State,
}

pub struct OnlineGame {
    pub tag: GameTag,
    main: Format,
    formats: BTreeMap<String, Format>,
}

impl OnlineGame {
    /// `project` is the installed game's (see `Library::open`).
    pub fn load(
        project: &Project,
        registry: &Registry,
        installed: &InstalledGame,
    ) -> CoreResult<OnlineGame> {
        let format = |id: Option<&str>| -> CoreResult<Format> {
            let mut state = State::load(&project.db().conn())?;
            state.rules.use_format(id)?;
            Ok(Format {
                def: game_def(project, registry, id)?,
                state,
            })
        };
        let main = format(None)?;
        let formats = main
            .state
            .rules
            .formats
            .iter()
            .map(|f| Ok((f.id.clone(), format(Some(&f.id))?)))
            .collect::<CoreResult<_>>()?;
        Ok(OnlineGame {
            tag: GameTag {
                id: installed.id.clone(),
                name: installed.name.clone(),
                version: installed.version.clone(),
                package_hash: installed.package_hash.clone(),
                fingerprint: main.def.fingerprint(),
                engine: ENGINE_RULES_VERSION,
            },
            main,
            formats,
        })
    }

    pub fn format(&self, id: Option<&str>) -> Option<&Format> {
        match id {
            None => Some(&self.main),
            Some(id) => self.formats.get(id),
        }
    }

    /// `face` with only what this game has. Whether the player earned it is
    /// not known here, as with the looks of a deck.
    pub fn face(&self, face: Face) -> Face {
        let state = &self.main.state;
        let looks = &state.rules.progression.looks;
        let offered = &state.rules.front_end.profile;
        let picture = |id: &String| {
            offered.avatar_asset_ids.contains(id)
                || (looks.iter())
                    .any(|l| l.kind == LookKind::Avatar && l.asset_id.as_ref() == Some(id))
        };
        let card = |id: &String| offered.card_avatars && self.main.has_card(id);
        let outline =
            |id: &String| (looks.iter()).any(|l| l.kind == LookKind::Outline && l.id == *id);
        let avatar_asset_id = face.avatar_asset_id.filter(picture);
        Face {
            avatar_card_id: (face.avatar_card_id)
                .filter(|id| avatar_asset_id.is_none() && card(id)),
            avatar_asset_id,
            outline_id: face.outline_id.filter(outline),
        }
    }

    /// Why a computer with `other` cannot join a match of this game.
    pub fn mismatch(&self, other: &GameTag, name: &str) -> Option<String> {
        let mine = &self.tag;
        if other.id != mine.id {
            return Some(format!(
                "this match is of {}, and {name} opened {}",
                mine.name, other.name
            ));
        }
        if other.version != mine.version {
            return Some(format!(
                "the host has version {} of {}, and {name} has version {}; both need the same version",
                mine.version, mine.name, other.version
            ));
        }
        if other.package_hash != mine.package_hash {
            return Some(format!(
                "the two copies of {} are not the same file, although both say version {}; send your copy to each other",
                mine.name, mine.version
            ));
        }
        if other.engine != mine.engine {
            return Some(
                "the two copies of Homebrew Player are different versions; update both".into(),
            );
        }
        (other.fingerprint != mine.fingerprint).then(|| {
            format!(
                "one of the two copies of {} was changed after it was installed; remove the game and install it again",
                mine.name
            )
        })
    }
}

impl Format {
    fn has_card(&self, id: &str) -> bool {
        let cards = &self.state.cards;
        cards.iter().any(|c| c.id == id && c.deleted_at.is_none())
    }

    /// Check a deck against the game's rules for decks. The same check runs
    /// on the player's own computer, the host's, and after the match.
    pub fn check_deck(&self, deck: &DeckSubmission) -> Result<(), String> {
        let rules = &self.state.rules;
        if deck.cards.len() > MAX_DECK_CARDS || deck.secondary.len() > MAX_DECK_CARDS {
            return Err(format!("a deck can have at most {MAX_DECK_CARDS} cards"));
        }
        let all = deck.cards.iter().chain(&deck.secondary);
        if !all.chain(&deck.leader).all(|id| self.has_card(id)) {
            return Err("the deck has a card that is not in the game".into());
        }
        if deck.leader.is_some() && rules.deck.leader.is_none() {
            return Err("decks have no leader in this game".into());
        }
        let leader = deck.leader.as_deref();
        let check = |cards: &[String], kind: DeckKind| {
            let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
            for id in cards {
                *counts.entry(id).or_default() += 1;
            }
            let entries: Vec<DeckEntry> = counts
                .into_iter()
                .map(|(id, count)| DeckEntry {
                    card_id: id.to_string(),
                    count,
                })
                .collect();
            let report = decks::check_kind(&self.state, &entries, leader, kind);
            if report.valid {
                return Ok(());
            }
            Err(report
                .problems
                .first()
                .map(|p| p.message.clone())
                .unwrap_or_else(|| "the deck breaks the game's rules".into()))
        };
        check(&deck.cards, DeckKind::Primary)?;
        match &rules.deck.secondary {
            Some(rule) => check(&deck.secondary, DeckKind::Secondary)
                .map_err(|why| format!("{}: {why}", rule.label.trim()))?,
            None if !deck.secondary.is_empty() => {
                return Err("decks have no second part in this game".into())
            }
            None => {}
        }
        // Only looks, but the other players' screens draw them.
        let prints_exist = |prints: &Prints| {
            prints.iter().all(|(id, list)| {
                let card = self.state.cards.iter().find(|c| &c.id == id);
                card.is_some_and(|c| list.keys().all(|p| print_exists(c, &rules.packs.foils, p)))
            })
        };
        if !prints_exist(&deck.prints) || !prints_exist(&deck.secondary_prints) {
            return Err("the deck has a version of a card that is not in the game".into());
        }
        let looks = &rules.progression.looks;
        let mut slots = deck.style.slots().into_iter();
        if !slots
            .all(|(kind, id)| id.is_empty() || looks.iter().any(|l| l.id == id && l.kind == kind))
        {
            return Err("the deck has a look that is not in the game".into());
        }
        Ok(())
    }
}
