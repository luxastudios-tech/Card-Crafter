//! A match between one of the player's decks and a computer rival with a
//! saved deck: tournaments and campaigns.

use crate::decks::{Deck, DeckKind};
use crate::engine::ai::AiLevel;
use crate::engine::bench::BenchSetup;
use crate::engine::Seat;
use crate::error::CoreResult;
use crate::player::{refuse, Library};
use crate::project::Project;
use crate::setup::campaigns::GoesFirst;
use crate::setup::goals::DeckStyle;
use crate::setup::model::GameRules;
use crate::setup::refs::State;
use crate::setup::versions::Prints;

/// What one side brings to the table, by card id.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Side {
    pub cards: Vec<String>,
    pub leader: Option<String>,
    pub secondary: Vec<String>,
    pub style: DeckStyle,
    /// How its copies look.
    pub prints: Prints,
    pub secondary_prints: Prints,
    /// The format the deck is built for, where that has to fit the match.
    pub format: Option<Option<String>>,
}

impl Side {
    /// A saved deck; `all`: where its secondary deck is found.
    pub fn of(deck: &Deck, all: &[&Deck], style: DeckStyle) -> Side {
        let second = (deck.secondary_id.as_deref()).and_then(|id| all.iter().find(|d| d.id == id));
        Side {
            cards: deck.card_ids(),
            leader: deck.leader_id.clone(),
            secondary: second.map(|d| d.card_ids()).unwrap_or_default(),
            style,
            prints: deck.prints.clone(),
            secondary_prints: second.map(|d| d.prints.clone()).unwrap_or_default(),
            format: Some(deck.format_id.clone()),
        }
    }

    /// A premade deck, dressed as the creator chose.
    pub fn premade(state: &State, deck: &Deck, all: &[Deck]) -> Side {
        let style = (state.rules.progression.deck_styles.get(&deck.id))
            .cloned()
            .unwrap_or_default();
        Side::of(deck, &all.iter().collect::<Vec<_>>(), style)
    }
}

/// The game's rules, played as one of its formats.
fn rules_for(state: &State, format: Option<&str>) -> CoreResult<GameRules> {
    let mut rules = state.rules.clone();
    rules.use_format(format)?;
    Ok(rules)
}

/// The match in a format, the player in the first seat.
pub(crate) fn versus(
    state: &State,
    mine: Side,
    theirs: Side,
    level: AiLevel,
    player_name: &str,
    rival_name: &str,
    format: Option<String>,
) -> CoreResult<BenchSetup> {
    let deck = rules_for(state, format.as_deref())?.deck;
    let second = deck.secondary.is_some();
    let style = |s: DeckStyle| (!s.is_empty()).then_some(s);
    Ok(BenchSetup {
        decks: vec![mine.cards, theirs.cards],
        seed: None,
        first_player: None,
        developer: false,
        seats: vec![
            Seat {
                name: player_name.trim().chars().take(40).collect(),
                style: style(mine.style),
                prints: mine.prints,
                secondary_prints: if second {
                    mine.secondary_prints
                } else {
                    Prints::new()
                },
                ..Seat::default()
            },
            Seat {
                name: rival_name.to_string(),
                ai: Some(level),
                style: style(theirs.style),
                prints: theirs.prints,
                secondary_prints: if second {
                    theirs.secondary_prints
                } else {
                    Prints::new()
                },
                ..Seat::default()
            },
        ],
        always_ask: false,
        leaders: if deck.leader.is_some() {
            vec![mine.leader, theirs.leader]
        } else {
            vec![]
        },
        secondary: if second {
            vec![mine.secondary, theirs.secondary]
        } else {
            vec![]
        },
        opponents: vec![],
        scenario: None,
        keep_decks: false,
        format,
        background: Default::default(),
    })
}

/// A computer rival, as a creator set it down.
pub(crate) struct Rival<'a> {
    /// Empty: the opponent's name, or the deck's.
    pub name: &'a str,
    /// A creator-made computer opponent, by id; empty: a plain one.
    pub opponent: &'a str,
    pub easy: bool,
    pub deck: &'a str,
    /// The scenario the match starts from, by id.
    pub scenario: Option<&'a str>,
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
    // The rival's deck says which format is played.
    let format = deck.format_id.clone();
    if mine.format.as_ref().is_some_and(|f| *f != format) {
        let named = state.rules.format_name(format.as_deref());
        return Err(refuse(format!(
            "this is played with a deck for {}",
            named.unwrap_or("a format the game no longer has")
        )));
    }
    let mut setup = versus(state, mine, theirs, level, player_name, &name, format)?;
    setup.seed = Some(seed);
    setup.first_player = rival.first.map(|f| usize::from(f == GoesFirst::Opponent));
    if (state.ai_opponents.iter()).any(|(i, _)| i.id == rival.opponent) {
        setup.opponents = vec![None, Some(rival.opponent.to_string())];
    }
    setup.scenario = rival.scenario.map(Into::into);
    setup.keep_decks = rival.scenario.is_some();
    Ok(setup)
}

impl Library {
    /// Refuse a deck with problems, naming the first.
    fn playable(&self, game: &str, project: &Project, deck: &Deck) -> CoreResult<()> {
        let report = self.check_deck(game, project, &deck.id)?;
        match report.problems.first() {
            Some(p) => Err(refuse(format!("\"{}\": {}", deck.name, p.message))),
            None => Ok(()),
        }
    }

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
        self.playable(game, project, &own.deck)?;
        let all: Vec<&Deck> = mine.iter().map(|d| &d.deck).collect();
        let mut chosen = own.deck.clone();
        let rules = rules_for(state, own.deck.format_id.as_deref())?;
        let paired = (own.deck.secondary_id.as_deref()).filter(|_| rules.deck.secondary.is_some());
        if let Some(s) = secondary.or(paired) {
            let second = (all.iter())
                .find(|d| d.id == s && d.kind == DeckKind::Secondary)
                .ok_or_else(|| refuse("that second deck is no longer there"))?;
            if second.format_id != own.deck.format_id {
                return Err(refuse(format!(
                    "\"{}\" is built for another format",
                    second.name
                )));
            }
            if second.leader_id.is_some() && second.leader_id != own.deck.leader_id {
                return Err(refuse(format!(
                    "\"{}\" is built for another leader",
                    second.name
                )));
            }
            self.playable(game, project, second)?;
            chosen.secondary_id = Some(s.to_string());
        }
        let side = Side::of(&chosen, &all, own.style.clone());
        if let Some(rule) = &rules.deck.secondary {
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
