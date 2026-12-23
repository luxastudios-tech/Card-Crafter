//! The coach: a player asks the computer for a suggested move and a short
//! reason. It thinks as a computer player in that player's seat, so it
//! knows only what the player could know, and it never acts by itself.

use super::ai::AiPlayer;
use super::bench::{AiDecision, AiJob, Bench};
use super::view::{visible, Viewer};
use super::*;
use crate::error::{CoreError, CoreResult};

/// A suggested move.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoachTip {
    pub player: usize,
    /// The match's version it was worked out for; the command is only
    /// good on that version.
    pub version: usize,
    pub command: Command,
    /// The move in words: "Play Ember Scout".
    pub text: String,
    /// Why, in words: "to push the opponent's Health down".
    pub reason: String,
    /// Cards to point at.
    pub cards: Vec<InstanceId>,
}

/// The computer explains itself to its opponent ("one of your cards");
/// the coach speaks to the player whose move it is.
fn for_player(reason: &str) -> String {
    let words: Vec<&str> = reason
        .split(' ')
        .map(|w| match w {
            "your" => "the opponent's",
            "its" => "your",
            "it" => "you",
            "keeps" => "keep",
            "puts" => "put",
            "wants" => "want",
            w => w,
        })
        .collect();
    words.join(" ")
}

impl Bench {
    /// The coach's thinking for `player`, to run outside any lock. `None`
    /// when it is not that player's move, or a computer plays the seat.
    pub fn coach_job(&self, player: usize) -> Option<AiJob> {
        let record = self.game().record();
        if record
            .setup
            .seats
            .get(player)
            .is_some_and(|s| s.ai.is_some() || s.opponent.is_some())
        {
            return None;
        }
        let ai = AiPlayer::coach(self.game().def(), player, &record.setup.cards_by_player());
        ai.to_act(self.game().state())
            .then(|| AiJob::for_player(ai, self.game()))
    }

    /// Put the coach's decision in words. Fails when the match moved on, or
    /// when the move would be refused.
    pub fn coach_tip(&self, d: AiDecision) -> CoreResult<CoachTip> {
        let game = self.game();
        let (player, version, command, reason) = d.into_parts();
        if version != game.record().commands.len() {
            return Err(CoreError::Validation(
                "the match moved on; ask again".into(),
            ));
        }
        let def = game.def();
        let s = game.state();
        if !actions::works(def, s, player, &command) {
            return Err(CoreError::Validation(
                "the coach found no move to suggest".into(),
            ));
        }
        let viewer = Viewer::Player(player);
        let see = s.choice.as_ref().is_some_and(|c| c.see);
        let name = |id: InstanceId| match s.instances.get(&id) {
            Some(i) if see || visible(def, s, id, viewer) => def.card_name(&i.card_id),
            _ => "a face-down card".to_string(),
        };
        let mut cards = vec![];
        let text = match &command {
            Command::PlayCard {
                instance,
                onto,
                payment,
                materials,
                face_down,
                x,
                space,
                ..
            } => {
                cards.push(*instance);
                cards.extend(onto.iter().chain(payment).chain(materials));
                let placing = secret::picks(s, player);
                let mut t = if placing {
                    format!("Place {} face down", name(*instance))
                } else {
                    format!("Play {}", name(*instance))
                };
                if let Some(x) = x {
                    t += &format!(" with X = {x}");
                }
                if let Some(o) = onto {
                    t += &format!(" on {}", name(*o));
                }
                if let Some(to) = space {
                    t += &format!(" on {}", spaces::space_words(def, *to));
                }
                if *face_down && !placing {
                    t += " face down";
                }
                if !payment.is_empty() {
                    let paid: Vec<String> = payment.iter().map(|i| name(*i)).collect();
                    t += &format!(", paying with {}", paid.join(", "));
                }
                t
            }
            Command::Activate {
                instance,
                ability,
                x,
                ..
            } => {
                cards.push(*instance);
                let ability = s
                    .instances
                    .get(instance)
                    .and_then(|i| {
                        values::usable_abilities(def, i)
                            .into_iter()
                            .find(|h| &h.ability.id == ability)
                    })
                    .map(|h| h.ability.name)
                    .filter(|n| !n.is_empty());
                let mut t = match ability {
                    Some(a) => format!("Use {}: {a}", name(*instance)),
                    None => format!("Use {}", name(*instance)),
                };
                if let Some(x) = x {
                    t += &format!(" with X = {x}");
                }
                t
            }
            Command::Choose { options } => {
                let picked: Vec<String> = match &s.choice {
                    Some(c) if !c.labels.is_empty() => options
                        .iter()
                        .filter_map(|i| c.labels.get(*i).cloned())
                        .collect(),
                    Some(c) => options
                        .iter()
                        .filter_map(|i| c.options.get(*i))
                        .map(|t| match t {
                            TargetValue::Card { instance } => {
                                cards.push(*instance);
                                name(*instance)
                            }
                            TargetValue::Player { player: p } if *p == player => "yourself".into(),
                            TargetValue::Player { player: p } => self.seat_name(*p),
                        })
                        .collect(),
                    None => vec![],
                };
                if picked.is_empty() {
                    "Choose nothing".into()
                } else {
                    format!("Choose {}", picked.join(", "))
                }
            }
            Command::Discard { instance } => {
                cards.push(*instance);
                format!("Discard {}", name(*instance))
            }
            Command::Reveal { instance } => {
                cards.push(*instance);
                format!("Reveal {}", name(*instance))
            }
            Command::Buy { instance } => {
                cards.push(*instance);
                format!("Buy {}", name(*instance))
            }
            Command::Attack { instance, target } => {
                cards.push(*instance);
                match target {
                    Some(TargetValue::Card { instance: at }) => {
                        cards.push(*at);
                        format!("Attack {} with {}", name(*at), name(*instance))
                    }
                    Some(TargetValue::Player { player: p }) => {
                        format!("Attack {} with {}", self.seat_name(*p), name(*instance))
                    }
                    None => format!("Keep {} out of the attack", name(*instance)),
                }
            }
            Command::Block { instance, attacker } => {
                cards.push(*instance);
                match attacker {
                    Some(at) => {
                        cards.push(*at);
                        format!("Block {} with {}", name(*at), name(*instance))
                    }
                    None => format!("Don't block with {}", name(*instance)),
                }
            }
            Command::SplitDamage { attacker, .. } => {
                cards.push(*attacker);
                format!("Split the damage of {}", name(*attacker))
            }
            Command::FightOn => match s.fight.as_ref().map(|f| f.step) {
                Some(FightStep::Attackers) => "Attack with the cards picked so far".into(),
                Some(FightStep::Blockers) => "Go on without more blocks".into(),
                _ => "Go on with the attack".into(),
            },
            Command::TakeBack { instance } => {
                cards.push(*instance);
                format!("Take {} back", name(*instance))
            }
            Command::HandOver { player: p } => format!("Let {} act", self.seat_name(*p)),
            Command::Pass if secret::picks(s, player) => "Place no more cards".into(),
            Command::Pass => "Pass".into(),
            Command::NextPhase => "Go to the next phase".into(),
            Command::EndTurn => "End your turn".into(),
            Command::DrawCard => "Draw a card".into(),
            _ => "Act".into(),
        };
        Ok(CoachTip {
            player,
            version,
            text,
            // The computer keeps quiet about what it places in secret.
            reason: if !secret::picks(s, player) {
                for_player(&reason)
            } else if command == Command::Pass {
                "nothing else is worth placing".into()
            } else {
                "it looks best once all cards are shown".into()
            },
            command,
            cards,
        })
    }

    fn seat_name(&self, p: usize) -> String {
        self.game()
            .record()
            .setup
            .seats
            .get(p)
            .map(|s| s.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Player {}", p + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::for_player;

    #[test]
    fn reasons_speak_to_the_player() {
        assert_eq!(
            for_player("to push your Health down"),
            "to push the opponent's Health down"
        );
        assert_eq!(
            for_player("to remove one of your cards"),
            "to remove one of the opponent's cards"
        );
        assert_eq!(
            for_player("keeping its other cards for later"),
            "keeping your other cards for later"
        );
        assert_eq!(
            for_player("keeps a card it always wants to start with"),
            "keep a card you always want to start with"
        );
    }
}
