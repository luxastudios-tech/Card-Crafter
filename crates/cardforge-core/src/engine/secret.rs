//! The secret phase of a turn. Everyone still playing picks cards to play at
//! the same time; the picks stay in their hands and nobody else learns more
//! than how many there are. Once everyone is ready the cards are shown and
//! played one after another, each with its costs, targets and responses.

use super::types::*;
use super::{def::GameDef, values, view::Viewer, EngineError, Runner};
use crate::setup::secret::SecretPhase;
use serde::{Deserialize, Serialize};

/// A secret phase going on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SecretTurn {
    /// Players who are still picking.
    pub picking: Vec<usize>,
    /// Cards placed and not played yet, in the order they were placed, and
    /// once they are shown in the order they are played.
    pub placed: Vec<Placed>,
    /// Everyone is ready and the cards are being played.
    pub shown: bool,
    /// The player whose card is being played right now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playing: Option<usize>,
}

/// A card placed face down, and how it will be played.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placed {
    pub player: usize,
    /// The "play card" command it stands for.
    pub play: Command,
}

impl Placed {
    pub fn card(&self) -> Option<InstanceId> {
        match &self.play {
            Command::PlayCard { instance, .. } => Some(*instance),
            _ => None,
        }
    }
}

/// What a viewer sees of a secret phase.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretView {
    /// Players who are still picking.
    pub picking: Vec<usize>,
    /// How many cards each player has placed.
    pub placed: Vec<usize>,
    /// The placed cards this viewer may know.
    pub cards: Vec<InstanceId>,
    /// Most cards a player may place (0: any number).
    pub most: u32,
    pub shown: bool,
}

/// The settings of the phase the match is in, when it is a secret phase.
pub(crate) fn phase<'a>(def: &'a GameDef, s: &MatchState) -> Option<&'a SecretPhase> {
    def.rules.phases.get(s.phase)?.secret.as_ref()
}

/// Whether this player is picking cards now.
pub(crate) fn picks(s: &MatchState, player: usize) -> bool {
    s.choice.is_none()
        && s.priority.is_none()
        && s.secret
            .as_ref()
            .is_some_and(|x| x.picking.contains(&player))
}

/// Whether one of the player's placed cards goes to this space of the board.
pub(crate) fn has_taken(s: &MatchState, player: usize, at: &Space) -> bool {
    s.secret.iter().flat_map(|x| &x.placed).any(|c| {
        c.player == player
            && matches!(&c.play, Command::PlayCard { space: Some(x), .. } if x == at)
    })
}

/// The first player the secret phase waits for.
pub(crate) fn waits_for(s: &MatchState) -> Option<usize> {
    let p = *s.secret.as_ref()?.picking.first()?;
    picks(s, p).then_some(p)
}

pub(crate) fn view(def: &GameDef, s: &MatchState, viewer: Viewer) -> Option<SecretView> {
    let x = s.secret.as_ref()?;
    let knows = |p: usize| match viewer {
        Viewer::Developer => true,
        Viewer::Player(v) => def.sees_cards_of(v, p),
        _ => false,
    };
    Some(SecretView {
        picking: x.picking.clone(),
        placed: (0..s.players.len())
            .map(|p| x.placed.iter().filter(|c| c.player == p).count())
            .collect(),
        cards: x
            .placed
            .iter()
            .filter(|c| knows(c.player))
            .filter_map(Placed::card)
            .collect(),
        most: phase(def, s).map_or(1, |p| p.cards),
        shown: x.shown,
    })
}

impl Runner<'_> {
    /// Begin or drop a secret phase, for the phase that just started.
    pub(crate) fn start_secret(&mut self) {
        self.s.secret = None;
        if phase(self.def, &self.s).is_none() {
            return;
        }
        let picking = self.living_from_active();
        self.s.secret = Some(SecretTurn {
            picking,
            ..Default::default()
        });
        self.note("Everyone places cards face down.");
    }

    fn living_from_active(&self) -> Vec<usize> {
        let n = self.s.players.len();
        (0..n)
            .map(|k| (self.s.active_player + k) % n)
            .filter(|p| self.s.players[*p].outcome.is_none())
            .collect()
    }

    /// While players pick, only picking (and giving up) is possible. After
    /// that, cards only come from what was placed.
    pub(crate) fn check_secret(&self, player: usize, command: &Command) -> Result<(), EngineError> {
        if self.s.choice.is_some() || self.s.priority.is_some() || command.is_developer() {
            return Ok(());
        }
        let Some(x) = &self.s.secret else {
            if matches!(command, Command::PlayCard { .. }) && phase(self.def, &self.s).is_some() {
                return Err(EngineError::Invalid(
                    "in this phase cards are only played by placing them face down".into(),
                ));
            }
            return Ok(());
        };
        let allowed = match command {
            Command::Concede => true,
            Command::PlayCard { .. }
            | Command::TakeBack { .. }
            | Command::Pass
            | Command::TimeOut => x.picking.contains(&player),
            _ => false,
        };
        if x.picking.is_empty() || allowed {
            return Ok(());
        }
        let who: Vec<String> = x
            .picking
            .iter()
            .map(|p| format!("Player {}", p + 1))
            .collect();
        Err(EngineError::Invalid(format!(
            "waiting for {} to place cards face down",
            who.join(" and ")
        )))
    }

    fn picking(&self, player: usize) -> Result<&SecretTurn, EngineError> {
        self.s
            .secret
            .as_ref()
            .filter(|x| x.picking.contains(&player))
            .ok_or_else(|| {
                EngineError::Invalid("you are not placing cards face down right now".into())
            })
    }

    /// Place a card face down, to be played once everyone is ready. It must
    /// be playable now, after the player's other placed cards.
    pub(crate) fn place_secretly(
        &mut self,
        player: usize,
        play: &Command,
    ) -> Result<(), EngineError> {
        let Command::PlayCard { instance, .. } = play else {
            return Err(EngineError::Invalid("only cards can be placed".into()));
        };
        let x = self.picking(player)?;
        let mine: Vec<Command> = x
            .placed
            .iter()
            .filter(|c| c.player == player)
            .map(|c| c.play.clone())
            .collect();
        if x.placed.iter().any(|c| c.card() == Some(*instance)) {
            return Err(EngineError::Invalid(
                "this card is already placed face down".into(),
            ));
        }
        let most = phase(self.def, &self.s).map_or(1, |p| p.cards) as usize;
        if most > 0 && mine.len() >= most {
            return Err(EngineError::Invalid(format!(
                "you can place {most} card{} this phase",
                if most == 1 { "" } else { "s" }
            )));
        }
        let mut trial = Runner::new(self.def, self.s.trial_copy());
        trial.s.secret = Some(SecretTurn {
            shown: true,
            playing: Some(player),
            ..Default::default()
        });
        for c in &mine {
            trial.command(player, c)?;
        }
        trial.command(player, play)?;
        let mut play = play.clone();
        // On a board: the space it would get now, so the player's other
        // cards keep clear of it.
        if let Command::PlayCard {
            instance, space, ..
        } = &mut play
        {
            *space = space.or(trial.s.instances.get(instance).and_then(|i| i.place));
        }
        if let Some(x) = self.s.secret.as_mut() {
            x.placed.push(Placed {
                player,
                play,
            });
        }
        self.note(format!("Player {} places a card face down.", player + 1));
        Ok(())
    }

    pub(crate) fn take_back(
        &mut self,
        player: usize,
        instance: InstanceId,
    ) -> Result<(), EngineError> {
        let x = self.picking(player)?;
        if !x
            .placed
            .iter()
            .any(|c| c.player == player && c.card() == Some(instance))
        {
            return Err(EngineError::Invalid("this card is not placed".into()));
        }
        if let Some(x) = self.s.secret.as_mut() {
            x.placed.retain(|c| c.card() != Some(instance));
        }
        self.note(format!("Player {} takes a card back.", player + 1));
        Ok(())
    }

    /// The player is done placing cards.
    pub(crate) fn done_placing(&mut self, player: usize) -> Result<(), EngineError> {
        self.picking(player)?;
        if let Some(x) = self.s.secret.as_mut() {
            x.picking.retain(|p| *p != player);
        }
        self.note(format!("Player {} is ready.", player + 1));
        Ok(())
    }

    /// Go on with a secret phase when nothing else is waiting. Returns
    /// whether something happened, so everything has to be looked at again.
    pub(crate) fn go_on_secretly(&mut self) -> bool {
        let Some(mut x) = self.s.secret.take() else {
            return false;
        };
        let players = &self.s.players;
        x.placed.retain(|c| players[c.player].outcome.is_none());
        let picking = std::mem::take(&mut x.picking);
        x.picking = picking
            .into_iter()
            // Somebody with no cards has nothing to place.
            .filter(|p| self.s.players[*p].outcome.is_none())
            .filter(|p| !self.playable_sources(*p).is_empty())
            .collect();
        x.playing = None;
        if !x.picking.is_empty() {
            self.s.secret = Some(x);
            return false;
        }
        if !x.shown {
            x.shown = true;
            x.placed = self.in_playing_order(x.placed);
            self.show_placed(&x.placed);
        }
        if x.placed.is_empty() {
            return true;
        }
        let next = x.placed.remove(0);
        x.playing = Some(next.player);
        self.s.secret = Some(x);
        let before = (self.s.clone(), self.events.len());
        if let Err(e) = self.command(next.player, &next.play) {
            (self.s, _) = (before.0, self.events.truncate(before.1));
            let name = next
                .card()
                .and_then(|c| self.s.instances.get(&c))
                .map(|i| self.def.card_name(&i.card_id))
                .unwrap_or_default();
            self.note(format!(
                "Player {} cannot play {name}: {e}.",
                next.player + 1
            ));
        }
        if let Some(x) = self.s.secret.as_mut() {
            x.playing = None;
        }
        true
    }

    fn show_placed(&mut self, placed: &[Placed]) {
        if placed.is_empty() {
            self.note("Nobody placed a card.");
            return;
        }
        for p in self.living_from_active() {
            let names: Vec<String> = placed
                .iter()
                .filter(|c| c.player == p)
                .filter_map(|c| self.s.instances.get(&c.card()?))
                .map(|i| self.def.card_name(&i.card_id))
                .collect();
            self.note(format!(
                "Player {} shows {}.",
                p + 1,
                if names.is_empty() {
                    "no card".into()
                } else {
                    names.join(", ")
                }
            ));
        }
    }

    /// One card from each player in turn, or by a number on the cards.
    fn in_playing_order(&self, placed: Vec<Placed>) -> Vec<Placed> {
        let seats = self.living_from_active();
        let mut by_player: Vec<std::collections::VecDeque<Placed>> = seats
            .iter()
            .map(|p| placed.iter().filter(|c| c.player == *p).cloned().collect())
            .collect();
        let by_number = phase(self.def, &self.s).filter(|p| !p.order.is_empty());
        let mut out = vec![];
        if by_number.is_some() {
            out = by_player.drain(..).flatten().collect();
        }
        while by_player.iter().any(|q| !q.is_empty()) {
            out.extend(by_player.iter_mut().filter_map(|q| q.pop_front()));
        }
        let Some(p) = by_number else {
            return out;
        };
        // Stable, so equal cards stay in turn order. Cards without the
        // number go last.
        out.sort_by_key(|c| {
            let n = c
                .card()
                .and_then(|i| self.s.instances.get(&i))
                .and_then(|i| values::number_value(self.def, i, &p.order));
            match n {
                Some(n) if p.lowest => (0, n),
                Some(n) => (0, n.saturating_neg()),
                None => (1, 0),
            }
        });
        out
    }
}
