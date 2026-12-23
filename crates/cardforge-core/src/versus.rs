//! A match between one of the player's decks and a computer rival with a
//! saved deck: tournaments and campaigns.

use crate::decks::Deck;
use crate::engine::ai::AiLevel;
use crate::engine::bench::BenchSetup;
use crate::engine::Seat;
use crate::error::CoreResult;
use crate::player::{refuse, Library};
use crate::project::Project;
use crate::setup::goals::DeckStyle;
use crate::setup::refs::State;

/// What one side brings to the table, by card id.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Side {
    pub cards: Vec<String>,
    pub leader: Option<String>,
    pub secondary: Vec<String>,
    pub style: DeckStyle,
}

impl Side {
    /// A saved deck; `all`: where its secondary deck is found.
    pub fn of(state: &State, deck: &Deck, all: &[&Deck], style: DeckStyle) -> Side {
        let second = deck.secondary_id.as_deref();
        Side {
            cards: deck.card_ids(),
            leader: deck.leader_id.clone(),
            secondary: (all.iter())
                .find(|d| state.rules.deck.secondary.is_some() && Some(d.id.as_str()) == second)
                .map(|d| d.card_ids())
                .unwrap_or_default(),
            style,
        }
    }

    /// A premade deck, dressed as the creator chose.
    pub fn premade(state: &State, deck: &Deck, all: &[Deck]) -> Side {
        let style = (state.rules.progression.deck_styles.get(&deck.id))
            .cloned()
            .unwrap_or_default();
        Side::of(state, deck, &all.iter().collect::<Vec<_>>(), style)
    }
}

/// The match, the player in the first seat.
pub(crate) fn versus(
    state: &State,
    mine: Side,
    theirs: Side,
    level: AiLevel,
    player_name: &str,
    rival_name: &str,
) -> BenchSetup {
    let deck = &state.rules.deck;
    let style = |s: DeckStyle| (!s.is_empty()).then_some(s);
    BenchSetup {
        decks: vec![mine.cards, theirs.cards],
        seed: None,
        first_player: None,
        developer: false,
        seats: vec![
            Seat {
                name: player_name.trim().chars().take(40).collect(),
                style: style(mine.style),
                ..Seat::default()
            },
            Seat {
                name: rival_name.to_string(),
                ai: Some(level),
                style: style(theirs.style),
                ..Seat::default()
            },
        ],
        always_ask: false,
        leaders: if deck.leader.is_some() {
            vec![mine.leader, theirs.leader]
        } else {
            vec![]
        },
        secondary: if deck.secondary.is_some() {
            vec![mine.secondary, theirs.secondary]
        } else {
            vec![]
        },
        opponents: vec![],
    }
}

impl Library {
    /// One of the player's decks, checked for a match. `secondary`: another
    /// secondary deck than the one it was built with.
    pub(crate) fn own_side(
        &self,
        game: &str,
        project: &Project,
        state: &State,
        deck: &str,
        secondary: Option<&str>,
    ) -> CoreResult<Side> {
        let mine = self.decks(game, project)?;
        let own = (mine.iter())
            .find(|d| d.deck.id == deck)
            .ok_or_else(|| refuse("that deck is no longer there"))?;
        let report = self.check_deck(game, project, deck)?;
        if let Some(p) = report.problems.first() {
            return Err(refuse(format!("\"{}\": {}", own.deck.name, p.message)));
        }
        let all: Vec<&Deck> = mine.iter().map(|d| &d.deck).collect();
        let mut chosen = own.deck.clone();
        if let Some(s) = secondary {
            chosen.secondary_id = Some(s.to_string());
        }
        let side = Side::of(state, &chosen, &all, own.style.clone());
        if let Some(rule) = &state.rules.deck.secondary {
            if rule.required && side.secondary.is_empty() {
                return Err(refuse(format!(
                    "choose the {} deck that goes with it",
                    if rule.label.is_empty() {
                        "secondary"
                    } else {
                        &rule.label
                    }
                )));
            }
        }
        let leaders = [side.leader.clone()];
        self.check_match_decks(game, project, std::slice::from_ref(&side.cards), &leaders)?;
        Ok(side)
    }
}
