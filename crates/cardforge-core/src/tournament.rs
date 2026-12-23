//! Running a tournament: the player against computer rivals, in a bracket
//! or a round robin ([`crate::setup::tournaments`] says what a game offers).
//!
//! Only the player's matches are played. When theirs is over, the rivals'
//! matches of the round are decided by chance, weighted by how well each
//! plays. A game of the player's always uses the same seed until it is
//! finished, so leaving a match does not deal a better hand.

use crate::decks::{self, Deck, DeckEntry, DeckKind};
use crate::engine::ai::AiLevel;
use crate::engine::bench::BenchSetup;
use crate::engine::{rng, Seat};
use crate::error::{CoreResult, IoContext};
use crate::fsutil::{now_iso, read_json, write_json_atomic};
use crate::limited::{self, LimitedEvent, LimitedMode, LimitedView};
use crate::packs;
use crate::player::{refuse, Library};
use crate::progress::{self, News, NewsKind};
use crate::project::Project;
use crate::setup::goals::Reward;
use crate::setup::refs::State;
use crate::setup::tournaments::{TournamentDecks, TournamentFormat, TournamentRules};
use crate::stats::{MatchFacts, Outcome};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Finished tournaments remembered.
const MAX_HISTORY: usize = 50;

/// Someone at the tournament; the first is the player.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Entrant {
    pub name: String,
    /// A creator-made opponent, by setup key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opponent: Option<String>,
    /// The premade deck it brings, by name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub deck: String,
    /// How often it wins against others: 1 easy, 2 normal.
    pub strength: u32,
}

/// A match of a round: entrants, or `None` for nobody (the other goes on).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pairing {
    pub sides: [Option<usize>; 2],
    pub wins: [u32; 2],
    /// Games finished, draws included.
    pub games: u32,
}

impl Pairing {
    fn new(a: Option<usize>, b: Option<usize>) -> Self {
        Pairing {
            sides: [a, b],
            ..Default::default()
        }
    }

    /// The winner's entrant index, once there is one.
    pub fn winner(&self, best_of: u32) -> Option<usize> {
        match self.sides {
            [Some(a), None] => Some(a),
            [None, Some(b)] => Some(b),
            [Some(a), Some(b)] => {
                let need = best_of / 2 + 1;
                match self.wins {
                    [x, _] if x >= need => Some(a),
                    [_, y] if y >= need => Some(b),
                    _ => None,
                }
            }
            [None, None] => None,
        }
    }

    fn has(&self, who: usize) -> bool {
        self.sides.contains(&Some(who))
    }
}

/// A tournament being played, by card key once stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tournament {
    pub id: String,
    pub seed: u64,
    pub started_at: String,
    /// Copied when it started: an update does not change a running one.
    pub format: TournamentFormat,
    pub decks: TournamentDecks,
    pub best_of: u32,
    pub entrants: Vec<Entrant>,
    /// Every round of a round robin; the rounds reached of a bracket.
    pub rounds: Vec<Vec<Pairing>>,
    /// The round being played.
    pub round: usize,
    /// The player's cards of a sealed or draft tournament.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<LimitedEvent>,
    /// The player's place, once it is over for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<u32>,
}

/// A tournament the player finished.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PastTournament {
    pub id: String,
    pub name: String,
    pub place: u32,
    pub players: u32,
    pub at: String,
}

/// `tournaments/<game id>.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct TournamentStore {
    #[serde(skip_serializing_if = "Option::is_none")]
    current: Option<Tournament>,
    /// Newest last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    history: Vec<PastTournament>,
}

fn sub_seed(seed: u64, a: u64, b: u64, c: u64) -> u64 {
    rng::seed(
        seed ^ (a + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (b + 1).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ (c + 1).wrapping_mul(0x1656_67B1_9E37_79F9),
    )
}

fn shuffle<T>(v: &mut [T], r: &mut u64) {
    for i in (1..v.len()).rev() {
        v.swap(i, rng::below(r, i as u64 + 1) as usize);
    }
}

/// The first round of a bracket. The player always plays in it: rounds
/// without an opponent go to rivals.
fn bracket(players: usize, r: &mut u64) -> Vec<Pairing> {
    let pairs = players.next_power_of_two() / 2;
    let mut rivals: Vec<usize> = (1..players).collect();
    shuffle(&mut rivals, r);
    // One entrant for each pair, then second ones for as many as there are.
    let mut rest = rivals.split_off(pairs - 1);
    let mut first = vec![0];
    first.append(&mut rivals);
    let mut out: Vec<Pairing> = first
        .into_iter()
        .map(|a| Pairing::new(Some(a), rest.pop()))
        .collect();
    shuffle(&mut out, r);
    out
}

/// Every round of a round robin: each meets each once (the circle method).
fn round_robin(players: usize) -> Vec<Vec<Pairing>> {
    let mut ring: Vec<Option<usize>> = (0..players).map(Some).collect();
    if players % 2 == 1 {
        ring.push(None);
    }
    let n = ring.len();
    let mut out = vec![];
    for _ in 1..n {
        out.push(
            (0..n / 2)
                .map(|i| Pairing::new(ring[i], ring[n - 1 - i]))
                .collect(),
        );
        ring[1..].rotate_right(1);
    }
    out
}

/// How everyone stands in a round robin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub entrant: usize,
    pub place: u32,
    pub won: u32,
    pub lost: u32,
    pub games_won: u32,
    pub games_lost: u32,
}

impl Tournament {
    fn new(rules: &TournamentRules, entrants: Vec<Entrant>, seed: u64) -> Self {
        let mut r = sub_seed(seed, 0, 0, 0);
        let rounds = match rules.format {
            TournamentFormat::Bracket => vec![bracket(entrants.len(), &mut r)],
            TournamentFormat::RoundRobin => round_robin(entrants.len()),
        };
        let mut t = Tournament {
            id: rules.id.clone(),
            seed,
            started_at: now_iso(),
            format: rules.format,
            decks: rules.decks,
            best_of: rules.best_of,
            entrants,
            rounds,
            round: 0,
            event: None,
            place: None,
        };
        t.advance();
        t
    }

    /// The player's match of this round, if they still have one to play.
    pub fn next_match(&self) -> Option<&Pairing> {
        if self.place.is_some() {
            return None;
        }
        self.rounds
            .get(self.round)?
            .iter()
            .find(|p| p.has(0) && p.winner(self.best_of).is_none())
    }

    /// The seed of the player's next game.
    pub fn game_seed(&self) -> Option<u64> {
        let p = self.next_match()?;
        Some(sub_seed(self.seed, 1, self.round as u64, p.games as u64))
    }

    /// Count a finished game of the player's. `None`: it was not one of
    /// this tournament's.
    fn finished(&mut self, key: &str, outcome: Outcome) -> bool {
        if self.game_seed().map(|s| s.to_string()).as_deref() != Some(key) {
            return false;
        }
        let best_of = self.best_of;
        let Some(p) = (self.rounds.get_mut(self.round)).and_then(|r| {
            r.iter_mut()
                .find(|p| p.has(0) && p.winner(best_of).is_none())
        }) else {
            return false;
        };
        p.games += 1;
        let mine = usize::from(p.sides[1] == Some(0));
        match outcome {
            Outcome::Won => p.wins[mine] += 1,
            Outcome::Lost => p.wins[1 - mine] += 1,
            // A drawn game is played again.
            Outcome::Drawn => {}
        }
        self.advance();
        true
    }

    /// Decide the rivals' matches of this round.
    fn play_rivals(&mut self) {
        let (seed, round, best_of) = (self.seed, self.round as u64, self.best_of);
        let entrants = &self.entrants;
        for (i, p) in self.rounds[self.round].iter_mut().enumerate() {
            let [Some(a), Some(b)] = p.sides else {
                continue;
            };
            let mut r = sub_seed(seed, 2, round, i as u64);
            let (x, y) = (
                entrants[a].strength.max(1) as u64,
                entrants[b].strength.max(1) as u64,
            );
            while p.winner(best_of).is_none() {
                p.wins[usize::from(rng::below(&mut r, x + y) >= x)] += 1;
                p.games += 1;
            }
        }
    }

    /// Move on while the player has nothing to play: finish rounds, draw
    /// the next ones, and settle the player's place.
    fn advance(&mut self) {
        while self.place.is_none() && self.next_match().is_none() {
            self.play_rivals();
            let winners: Vec<Option<usize>> = self.rounds[self.round]
                .iter()
                .map(|p| p.winner(self.best_of))
                .collect();
            match self.format {
                TournamentFormat::Bracket => {
                    if winners.len() == 1 {
                        self.place = Some(if winners[0] == Some(0) { 1 } else { 2 });
                    } else {
                        self.next_bracket_round(&winners);
                        if !winners.contains(&Some(0)) {
                            // Out: everyone still in it did better.
                            self.place = Some(winners.len() as u32 + 1);
                            self.play_out();
                        }
                    }
                }
                TournamentFormat::RoundRobin => {
                    if self.round + 1 == self.rounds.len() {
                        self.place = self
                            .standings()
                            .iter()
                            .find(|s| s.entrant == 0)
                            .map(|s| s.place);
                    } else {
                        self.round += 1;
                    }
                }
            }
        }
    }

    fn next_bracket_round(&mut self, winners: &[Option<usize>]) {
        self.rounds.push(
            winners
                .chunks(2)
                .map(|w| Pairing::new(w[0], w.get(1).copied().flatten()))
                .collect(),
        );
        self.round += 1;
    }

    /// The rest of a bracket the player is out of.
    fn play_out(&mut self) {
        loop {
            self.play_rivals();
            let winners: Vec<_> = self.rounds[self.round]
                .iter()
                .map(|p| p.winner(self.best_of))
                .collect();
            if winners.len() == 1 {
                break;
            }
            self.next_bracket_round(&winners);
        }
    }

    /// The table of a round robin: matches won, then games won over games
    /// lost, then the match between two who are still level.
    pub fn standings(&self) -> Vec<Standing> {
        let mut v: Vec<Standing> = (0..self.entrants.len())
            .map(|entrant| Standing {
                entrant,
                ..Default::default()
            })
            .collect();
        let mut beat: HashMap<(usize, usize), bool> = HashMap::new();
        for p in self.rounds.iter().flatten() {
            let [Some(a), Some(b)] = p.sides else {
                continue;
            };
            for (me, i) in [(a, 0), (b, 1)] {
                v[me].games_won += p.wins[i];
                v[me].games_lost += p.wins[1 - i];
            }
            if let Some(w) = p.winner(self.best_of) {
                let l = if w == a { b } else { a };
                v[w].won += 1;
                v[l].lost += 1;
                beat.insert((w, l), true);
            }
        }
        let score = |s: &Standing| (s.won, s.games_won as i64 - s.games_lost as i64);
        // Three level with each other in a circle have no head to head, so
        // that only counts between exactly two.
        let mut level: HashMap<(u32, i64), u32> = HashMap::new();
        for s in &v {
            *level.entry(score(s)).or_default() += 1;
        }
        let lot = |e: usize| sub_seed(self.seed, 3, e as u64, 0);
        v.sort_by(|a, b| {
            score(b)
                .cmp(&score(a))
                .then_with(|| {
                    if level.get(&score(a)) != Some(&2) {
                        return std::cmp::Ordering::Equal;
                    }
                    beat.contains_key(&(b.entrant, a.entrant))
                        .cmp(&beat.contains_key(&(a.entrant, b.entrant)))
                })
                .then_with(|| lot(a.entrant).cmp(&lot(b.entrant)))
        });
        for (i, s) in v.iter_mut().enumerate() {
            s.place = i as u32 + 1;
        }
        v
    }
}

/// Everyone who takes part. Creator-made opponents come first, then rivals
/// with the game's premade decks, dealt out in a random order.
fn entrants(
    state: &State,
    rules: &TournamentRules,
    decks: &[String],
    seed: u64,
    keys: &HashMap<String, String>,
) -> Vec<Entrant> {
    let mut r = sub_seed(seed, 4, 0, 0);
    let mut chosen: Vec<_> = rules
        .opponents
        .iter()
        .filter_map(|id| state.ai_opponents.iter().find(|(i, _)| &i.id == id))
        .collect();
    shuffle(&mut chosen, &mut r);
    let mut order: Vec<&String> = decks.iter().collect();
    shuffle(&mut order, &mut r);
    let mut out = vec![Entrant::default()];
    let mut unnamed = 0;
    for i in 0..rules.players as usize - 1 {
        let deck = match order.len() {
            0 => String::new(),
            n => order[i % n].clone(),
        };
        out.push(match chosen.get(i) {
            Some((item, data)) => Entrant {
                name: item.name.clone(),
                opponent: keys.get(&item.id).cloned(),
                deck,
                strength: strength(data.base.into()),
            },
            None => {
                unnamed += 1;
                Entrant {
                    name: format!("Rival {unnamed}"),
                    opponent: None,
                    deck,
                    strength: strength(level(rules.easy)),
                }
            }
        });
    }
    out
}

fn level(easy: bool) -> AiLevel {
    if easy {
        AiLevel::Easy
    } else {
        AiLevel::Normal
    }
}

fn strength(l: AiLevel) -> u32 {
    match l {
        AiLevel::Easy => 1,
        AiLevel::Normal => 2,
    }
}

// ------------------------------------------------------- what a screen gets

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingView {
    #[serde(flatten)]
    pub pairing: Pairing,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner: Option<usize>,
}

/// The match the player has to play next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NextMatch {
    pub rival: usize,
    /// Games won so far, the player's first.
    pub score: [u32; 2],
    /// 1-based.
    pub game: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TournamentView {
    pub id: String,
    pub format: TournamentFormat,
    pub decks: TournamentDecks,
    pub best_of: u32,
    /// The first is the player, whose name is empty.
    pub players: Vec<String>,
    pub rounds: Vec<Vec<PairingView>>,
    /// Rounds the whole tournament has.
    pub round_count: usize,
    pub round: usize,
    /// Round robin only.
    pub standings: Vec<Standing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<NextMatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<u32>,
    /// Sealed and draft: the player's cards and deck.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<LimitedView>,
}

fn view(state: &State, t: &Tournament) -> TournamentView {
    TournamentView {
        id: t.id.clone(),
        format: t.format,
        decks: t.decks,
        best_of: t.best_of,
        players: t.entrants.iter().map(|e| e.name.clone()).collect(),
        rounds: (t.rounds.iter())
            .map(|r| {
                r.iter()
                    .map(|p| PairingView {
                        pairing: p.clone(),
                        winner: p.winner(t.best_of),
                    })
                    .collect()
            })
            .collect(),
        round_count: match t.format {
            TournamentFormat::Bracket => {
                t.entrants.len().next_power_of_two().trailing_zeros() as usize
            }
            TournamentFormat::RoundRobin => t.rounds.len(),
        },
        round: t.round,
        standings: match t.format {
            TournamentFormat::Bracket => vec![],
            TournamentFormat::RoundRobin => t.standings(),
        },
        next: t.next_match().and_then(|p| {
            let mine = usize::from(p.sides[1] == Some(0));
            Some(NextMatch {
                rival: p.sides[1 - mine]?,
                score: [p.wins[mine], p.wins[1 - mine]],
                game: p.games + 1,
            })
        }),
        place: t.place,
        event: t.event.as_ref().map(|e| limited::view(state, e)),
    }
}

/// The Tournaments page.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TournamentsView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<TournamentView>,
    /// Newest first.
    pub history: Vec<PastTournament>,
}

/// "1st", "2nd", "11th".
pub fn ordinal(n: u32) -> String {
    let end = match (n % 10, n % 100) {
        (1, x) if x != 11 => "st",
        (2, x) if x != 12 => "nd",
        (3, x) if x != 13 => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

impl Library {
    fn load_tournaments(&self, game: &str, project: &Project) -> CoreResult<TournamentStore> {
        let p = self.tournaments_file(game)?;
        if !p.exists() {
            return Ok(TournamentStore::default());
        }
        let mut s: TournamentStore = read_json(&p)?;
        if let Some(ev) = s.current.as_mut().and_then(|t| t.event.as_mut()) {
            let (by_key, _) = Self::card_maps(project, game)?;
            limited::rekey(ev, &by_key);
        }
        Ok(s)
    }

    fn save_tournaments(
        &self,
        game: &str,
        project: &Project,
        s: &TournamentStore,
    ) -> CoreResult<()> {
        let mut s = s.clone();
        if let Some(ev) = s.current.as_mut().and_then(|t| t.event.as_mut()) {
            let (_, by_id) = Self::card_maps(project, game)?;
            limited::rekey(ev, &by_id);
        }
        let p = self.tournaments_file(game)?;
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).at(dir)?;
        }
        write_json_atomic(&p, &s)
    }

    pub fn tournaments(&self, game: &str, project: &Project) -> CoreResult<TournamentsView> {
        let state = State::load(&project.db().conn())?;
        let s = self.load_tournaments(game, project)?;
        Ok(TournamentsView {
            current: s.current.as_ref().map(|t| view(&state, t)),
            history: s.history.into_iter().rev().collect(),
        })
    }

    /// Enter a tournament and pay its entry fee. One at a time.
    pub fn tournament_start(
        &self,
        game: &str,
        project: &Project,
        id: &str,
    ) -> CoreResult<TournamentsView> {
        self.tournament_start_seeded(game, project, id, packs::random_seed())
    }

    /// [`Library::tournament_start`] with a chosen seed (for tests).
    pub fn tournament_start_seeded(
        &self,
        game: &str,
        project: &Project,
        id: &str,
        seed: u64,
    ) -> CoreResult<TournamentsView> {
        let state = State::load(&project.db().conn())?;
        let mut s = self.load_tournaments(game, project)?;
        if s.current.as_ref().is_some_and(|t| t.place.is_none()) {
            return Err(refuse("finish or leave the tournament you are in first"));
        }
        let rules = (state.rules.progression.tournaments.iter())
            .find(|t| t.id == id)
            .ok_or_else(|| refuse("this game does not have that tournament"))?;
        let premade: Vec<String> = decks::list(project.db())?
            .into_iter()
            .filter(|d| d.kind == DeckKind::Primary)
            .map(|d| d.name)
            .collect();
        if rules.decks == TournamentDecks::Own && premade.is_empty() {
            return Err(refuse(
                "this game has no premade decks for the rivals to play",
            ));
        }
        let (_, keys) = Self::key_maps(project, game, "aiOpponent")?;
        let people = entrants(&state, rules, &premade, seed, &keys);
        let mode = match rules.decks {
            TournamentDecks::Own => None,
            TournamentDecks::Sealed => Some(LimitedMode::Sealed),
            TournamentDecks::Draft => Some(LimitedMode::Draft),
        };
        let mut t = Tournament::new(rules, people, seed);
        if let Some(mode) = mode {
            let mut ev =
                limited::start_with(&state, mode, sub_seed(seed, 5, 0, 0), t.entrants.len() - 1)?;
            for (r, e) in ev.rivals.iter_mut().zip(&t.entrants[1..]) {
                r.name = e.name.clone();
            }
            t.event = Some(ev);
        }
        if let Some(fee) = rules.entry.as_ref().filter(|p| p.amount > 0) {
            let mut store = self.load_collection(game)?;
            store.pay(
                &state.rules,
                &fee.currency,
                fee.amount as u64,
                &format!("\"{}\"", rules.name),
            )?;
            // The tournament first: a fee without one would be lost.
            s.current = Some(t);
            self.save_tournaments(game, project, &s)?;
            write_json_atomic(&self.collection_file(game)?, &store)?;
        } else {
            s.current = Some(t);
            self.save_tournaments(game, project, &s)?;
        }
        self.tournaments(game, project)
    }

    fn with_event(
        &self,
        game: &str,
        project: &Project,
        f: impl FnOnce(&State, &mut LimitedEvent) -> CoreResult<()>,
    ) -> CoreResult<TournamentsView> {
        let state = State::load(&project.db().conn())?;
        let mut s = self.load_tournaments(game, project)?;
        let ev = (s.current.as_mut())
            .and_then(|t| t.event.as_mut())
            .ok_or_else(|| refuse("this tournament has no cards of its own"))?;
        f(&state, ev)?;
        self.save_tournaments(game, project, &s)?;
        self.tournaments(game, project)
    }

    /// Draft tournaments: take a card.
    pub fn tournament_pick(
        &self,
        game: &str,
        project: &Project,
        card: &str,
    ) -> CoreResult<TournamentsView> {
        self.with_event(game, project, |state, ev| limited::pick(state, ev, card))
    }

    /// Sealed and draft tournaments: keep the deck; `auto` builds one.
    pub fn tournament_save_deck(
        &self,
        game: &str,
        project: &Project,
        cards: Vec<DeckEntry>,
        leader: Option<String>,
        auto: bool,
    ) -> CoreResult<TournamentsView> {
        self.with_event(game, project, |state, ev| {
            let (cards, leader) = if auto && ev.ready() {
                limited::auto_deck(state, &ev.pool)
            } else {
                (cards, leader)
            };
            limited::set_deck(state, ev, cards, leader)
        })
    }

    /// Give up the tournament being played, or clear a finished one.
    pub fn tournament_leave(&self, game: &str, project: &Project) -> CoreResult<TournamentsView> {
        let mut s = self.load_tournaments(game, project)?;
        s.current = None;
        self.save_tournaments(game, project, &s)?;
        self.tournaments(game, project)
    }

    /// The player's next game. `deck`: the deck they bring, by id (not for
    /// sealed and draft); `secondary` likewise in games with secondary decks.
    pub fn tournament_match_setup(
        &self,
        game: &str,
        project: &Project,
        deck: Option<&str>,
        secondary: Option<&str>,
        player_name: &str,
    ) -> CoreResult<BenchSetup> {
        let state = State::load(&project.db().conn())?;
        let s = self.load_tournaments(game, project)?;
        let t = s
            .current
            .as_ref()
            .ok_or_else(|| refuse("enter a tournament first"))?;
        let p = t
            .next_match()
            .ok_or_else(|| refuse("this tournament is over"))?;
        let mine = usize::from(p.sides[1] == Some(0));
        let rival = p.sides[1 - mine].ok_or_else(|| refuse("there is no rival to play"))?;
        let e = &t.entrants[rival];
        let easy = (state.rules.progression.tournaments.iter())
            .find(|r| r.id == t.id)
            .is_some_and(|r| r.easy);
        let mut setup = match &t.event {
            Some(ev) => limited::match_setup(&state, ev, rival - 1, level(easy), player_name)?,
            None => {
                let deck = deck.ok_or_else(|| refuse("choose the deck you play"))?;
                self.deck_match(
                    game,
                    project,
                    &state,
                    deck,
                    secondary,
                    e,
                    level(easy),
                    player_name,
                )?
            }
        };
        setup.seed = t.game_seed();
        if let Some(key) = &e.opponent {
            // One an update removed leaves an ordinary rival behind.
            let (ids, _) = Self::key_maps(project, game, "aiOpponent")?;
            if let Some(id) = ids.get(key) {
                setup.opponents = vec![None, Some(id.clone())];
            }
        }
        Ok(setup)
    }

    /// A match of one of the player's decks against a premade one.
    #[allow(clippy::too_many_arguments)]
    fn deck_match(
        &self,
        game: &str,
        project: &Project,
        state: &State,
        deck: &str,
        secondary: Option<&str>,
        rival: &Entrant,
        level: AiLevel,
        player_name: &str,
    ) -> CoreResult<BenchSetup> {
        let mine = self.decks(game, project)?;
        let find = |id: &str| {
            mine.iter()
                .find(|d| d.deck.id == id)
                .ok_or_else(|| refuse("that deck is no longer there"))
        };
        let own = find(deck)?;
        let report = self.check_deck(game, project, deck)?;
        if let Some(p) = report.problems.first() {
            return Err(refuse(format!("\"{}\": {}", own.deck.name, p.message)));
        }
        let premade = decks::list(project.db())?;
        let theirs = premade
            .iter()
            .find(|d| d.name == rival.deck)
            // An update can take a deck away in the middle of a tournament.
            .or_else(|| premade.iter().find(|d| d.kind == DeckKind::Primary))
            .ok_or_else(|| refuse("this game has no premade decks for the rivals to play"))?;
        let cards = |id: Option<&str>, from: &[&Deck]| -> Vec<String> {
            id.and_then(|id| from.iter().find(|d| d.id == id))
                .map(|d| d.card_ids())
                .unwrap_or_default()
        };
        let secondary = if let Some(rule) = &state.rules.deck.secondary {
            let own_decks: Vec<&Deck> = mine.iter().map(|d| &d.deck).collect();
            let premade: Vec<&Deck> = premade.iter().collect();
            let my_second = cards(secondary.or(own.deck.secondary_id.as_deref()), &own_decks);
            if rule.required && my_second.is_empty() {
                return Err(refuse(format!(
                    "choose the {} deck that goes with it",
                    if rule.label.is_empty() {
                        "secondary"
                    } else {
                        &rule.label
                    }
                )));
            }
            vec![my_second, cards(theirs.secondary_id.as_deref(), &premade)]
        } else {
            vec![]
        };
        let style = |s: crate::setup::goals::DeckStyle| (!s.is_empty()).then_some(s);
        let setup = BenchSetup {
            decks: vec![own.deck.card_ids(), theirs.card_ids()],
            seed: None,
            first_player: None,
            developer: false,
            seats: vec![
                Seat {
                    name: player_name.trim().chars().take(40).collect(),
                    style: style(own.style.clone()),
                    ..Seat::default()
                },
                Seat {
                    name: rival.name.clone(),
                    ai: Some(level),
                    style: (state.rules.progression.deck_styles.get(&theirs.id).cloned())
                        .and_then(style),
                    ..Seat::default()
                },
            ],
            always_ask: false,
            leaders: if state.rules.deck.leader.is_some() {
                vec![own.deck.leader_id.clone(), theirs.leader_id.clone()]
            } else {
                vec![]
            },
            secondary,
            opponents: vec![],
        };
        self.check_match_decks(game, project, &setup.decks[..1], &setup.leaders)?;
        Ok(setup)
    }

    /// Count a finished match if it was the tournament's next game, and give
    /// the prize when the tournament ends with it.
    pub(crate) fn tournament_match(
        &self,
        game: &str,
        project: &Project,
        f: &MatchFacts,
    ) -> CoreResult<()> {
        if !self.tournaments_file(game)?.exists() {
            return Ok(());
        }
        let mut s = self.load_tournaments(game, project)?;
        let Some(t) = s.current.as_mut() else {
            return Ok(());
        };
        if !t.finished(&f.key, f.outcome) {
            return Ok(());
        }
        let Some(place) = t.place else {
            return self.save_tournaments(game, project, &s);
        };
        let state = State::load(&project.db().conn())?;
        let rules = (state.rules.progression.tournaments.iter()).find(|r| r.id == t.id);
        let name = rules.map(|r| r.name.clone()).unwrap_or_default();
        let rewards: Vec<Reward> = rules
            .and_then(|r| r.prize(place))
            .map(|p| p.rewards.clone())
            .unwrap_or_default();
        s.history.push(PastTournament {
            id: t.id.clone(),
            name: name.clone(),
            place,
            players: t.entrants.len() as u32,
            at: now_iso(),
        });
        let extra = s.history.len().saturating_sub(MAX_HISTORY);
        s.history.drain(..extra);
        // The result first: a match counts once, so a prize is never given
        // twice.
        self.save_tournaments(game, project, &s)?;
        let mut store = self.load_collection(game)?;
        let (_, by_id) = Self::card_maps(project, game)?;
        progress::grant(&state, &mut store, &by_id, &rewards);
        progress::tell(
            &mut store,
            News {
                kind: NewsKind::Tournament,
                name: format!("{name}: {} place", ordinal(place)),
                rewards,
            },
        );
        progress::happened(&state, &mut store, &by_id, &progress::Happening::Cards);
        write_json_atomic(&self.collection_file(game)?, &store)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people(n: usize) -> Vec<Entrant> {
        (0..n)
            .map(|i| Entrant {
                name: i.to_string(),
                strength: 1 + (i % 2) as u32,
                ..Default::default()
            })
            .collect()
    }

    fn rules(format: TournamentFormat, best_of: u32) -> TournamentRules {
        TournamentRules {
            id: "t".into(),
            format,
            best_of,
            ..Default::default()
        }
    }

    /// Play a tournament with the player's games decided by `f`.
    fn play(t: &mut Tournament, mut f: impl FnMut(u32) -> Outcome) -> u32 {
        let mut n = 0;
        while let Some(seed) = t.game_seed() {
            assert!(
                !t.finished("1", Outcome::Won),
                "another match does not count"
            );
            assert!(t.finished(&seed.to_string(), f(n)));
            assert!(
                !t.finished(&seed.to_string(), Outcome::Won),
                "a game counts once"
            );
            n += 1;
            assert!(n < 500);
        }
        n
    }

    #[test]
    fn a_bracket_of_any_size_ends_with_one_winner() {
        for players in 3..=16usize {
            for seed in 0..20 {
                let depth = players.next_power_of_two().trailing_zeros();
                let mut t =
                    Tournament::new(&rules(TournamentFormat::Bracket, 1), people(players), seed);
                assert!(
                    t.next_match().is_some(),
                    "the player plays in the first round"
                );
                assert_eq!(play(&mut t, |_| Outcome::Won), depth);
                assert_eq!(t.place, Some(1));
                assert_eq!(t.rounds.len(), depth as usize);
                let mut met: Vec<usize> =
                    t.rounds[0].iter().flat_map(|p| p.sides).flatten().collect();
                met.sort();
                assert_eq!(met, (0..players).collect::<Vec<_>>());

                let mut t =
                    Tournament::new(&rules(TournamentFormat::Bracket, 1), people(players), seed);
                assert_eq!(play(&mut t, |_| Outcome::Lost), 1);
                assert_eq!(t.place, Some(players.next_power_of_two() as u32 / 2 + 1));
                assert_eq!(t.rounds.len(), depth as usize, "the rest is played out");
                assert!(t.rounds.last().unwrap()[0]
                    .winner(1)
                    .is_some_and(|w| w != 0));
            }
        }
    }

    #[test]
    fn a_match_can_take_several_games_and_draws_are_replayed() {
        let mut t = Tournament::new(&rules(TournamentFormat::Bracket, 3), people(4), 7);
        let games = [
            Outcome::Lost,
            Outcome::Drawn,
            Outcome::Won,
            Outcome::Won,
            Outcome::Lost,
            Outcome::Lost,
        ];
        assert_eq!(play(&mut t, |i| games[i as usize]), 6);
        assert_eq!(t.place, Some(2));
    }

    #[test]
    fn everyone_meets_everyone_once_in_a_round_robin() {
        for players in 3..=16usize {
            let mut t =
                Tournament::new(&rules(TournamentFormat::RoundRobin, 1), people(players), 3);
            assert_eq!(play(&mut t, |_| Outcome::Won), players as u32 - 1);
            assert_eq!(t.place, Some(1));
            let mut met: Vec<(usize, usize)> = (t.rounds.iter().flatten())
                .filter_map(|p| Some((p.sides[0]?, p.sides[1]?)))
                .map(|(a, b)| (a.min(b), a.max(b)))
                .collect();
            met.sort();
            met.dedup();
            assert_eq!(met.len(), players * (players - 1) / 2);
            let table = t.standings();
            assert_eq!(table.len(), players);
            assert!(table
                .iter()
                .all(|s| (s.won + s.lost) as usize == players - 1));
            assert!(table
                .windows(2)
                .all(|w| w[0].won >= w[1].won && w[0].place < w[1].place));

            let mut t =
                Tournament::new(&rules(TournamentFormat::RoundRobin, 1), people(players), 3);
            play(&mut t, |_| Outcome::Lost);
            assert_eq!(t.place, Some(players as u32));
        }
    }

    #[test]
    fn a_better_place_gets_the_better_prize() {
        let prize = |place| crate::setup::tournaments::Prize {
            place,
            rewards: vec![],
        };
        let r = TournamentRules {
            prizes: vec![prize(4), prize(1), prize(2)],
            ..Default::default()
        };
        let got: Vec<_> = (1..=5).map(|n| r.prize(n).map(|p| p.place)).collect();
        assert_eq!(got, [Some(1), Some(2), Some(4), Some(4), None]);
        assert_eq!(
            [1, 2, 3, 4, 11, 12, 21].map(ordinal),
            ["1st", "2nd", "3rd", "4th", "11th", "12th", "21st"]
        );
    }
}
