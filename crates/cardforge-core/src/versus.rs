//! A match between one of the player's decks and a computer rival with a
//! saved deck: tournaments and campaigns.

use crate::decks::Deck;
use crate::engine::ai::AiLevel;
use crate::engine::bench::BenchSetup;
use crate::engine::Seat;
use crate::error::CoreResult;
use crate::player::{refuse, Library};
use crate::project::Project;
use crate::setup::campaigns::GoesFirst;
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

/// A computer rival, as a creator set it down.
pub(crate) struct Rival<'a> {
    /// Empty: the opponent's name, or the deck's.
    pub name: &'a str,
    /// A creator-made computer opponent, by id; empty: a plain one.
    pub opponent: &'a str,
    pub easy: bool,
    pub deck: &'a str,
    pub first: Option<GoesFirst>,
}

impl Rival<'_> {
    pub fn shown(&self, state: &State, all: &[Deck]) -> String {
        let opponent = || {
            (state.ai_opponents.iter())
                .find(|(i, _)| i.id == self.opponent)
                .map(|(i, _)| i.name.clone())
        };
        let deck = || {
            (all.iter())
                .find(|d| d.id == self.deck)
                .map(|d| d.name.clone())
        };
        (Some(self.name.trim().to_string()).filter(|n| !n.is_empty()))
            .or_else(opponent)
            .or_else(deck)
            .unwrap_or_default()
    }
}

/// The match against such a rival.
pub(crate) fn against(
    state: &State,
    mine: Side,
    rival: &Rival,
    all: &[Deck],
    player_name: &str,
    seed: u64,
) -> CoreResult<BenchSetup> {
    let deck = (all.iter())
        .find(|d| d.id == rival.deck)
        .ok_or_else(|| refuse("the opponent's deck is not in the game"))?;
    let level = if rival.easy {
        AiLevel::Easy
    } else {
        AiLevel::Normal
    };
    let theirs = Side::premade(state, deck, all);
    let name = rival.shown(state, all);
    let mut setup = versus(state, mine, theirs, level, player_name, &name);
    setup.seed = Some(seed);
    setup.first_player = rival.first.map(|f| usize::from(f == GoesFirst::Opponent));
    if (state.ai_opponents.iter()).any(|(i, _)| i.id == rival.opponent) {
        setup.opponents = vec![None, Some(rival.opponent.to_string())];
    }
    Ok(setup)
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
