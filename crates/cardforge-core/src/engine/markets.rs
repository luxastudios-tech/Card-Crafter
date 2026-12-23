//! Markets during a match: common decks, rows of cards for sale, buying.

use super::types::*;
use super::{rng, values, EngineError, GameDef, MoveCause, Runner};
use crate::setup::markets::{MarketDef, Place, Price, Refill};
use crate::setup::model::Speed;
use serde::Serialize;
use std::collections::HashMap;

/// What a card for sale costs, for views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceView {
    pub market: String,
    pub resource: String,
    pub amount: i64,
}

/// The market whose row a zone is.
fn selling<'a>(def: &'a GameDef, zone_id: &str) -> Option<&'a MarketDef> {
    def.rules.markets.iter().find(|m| m.row == zone_id)
}

/// Whether a zone is a market's row or common deck.
pub(crate) fn is_market_zone(def: &GameDef, zone_id: &str) -> bool {
    def.rules
        .markets
        .iter()
        .any(|m| m.row == zone_id || m.deck == zone_id)
}

fn price_in(def: &GameDef, m: &MarketDef, inst: &CardInstance) -> i64 {
    let n = match &m.price {
        Price::Fixed { amount } => *amount,
        Price::Field { field } => values::number_value(def, inst, field).unwrap_or(0),
        Price::Cost => def
            .cards
            .get(&inst.card_id)
            .map(|c| def.cost_of(c, &m.resource, 0))
            .unwrap_or(0),
    };
    n.max(0)
}

/// The price of a card, when it is for sale.
pub(crate) fn price(def: &GameDef, s: &MatchState, inst: &CardInstance) -> Option<PriceView> {
    let m = selling(def, &s.zones.get(inst.zone)?.zone_id)?;
    Some(PriceView {
        market: m.name.clone(),
        resource: m.resource.clone(),
        amount: price_in(def, m, inst),
    })
}

/// The cards for sale, in the order of the rows.
pub(crate) fn for_sale(def: &GameDef, s: &MatchState) -> Vec<InstanceId> {
    if def.rules.markets.is_empty() {
        return vec![];
    }
    s.zones
        .iter()
        .filter(|z| selling(def, &z.zone_id).is_some())
        .flat_map(|z| z.cards.iter().copied())
        .collect()
}

/// What having each card sold in a market is worth to the computer: a bit
/// more than the price paid for it, and more the dearer it is.
pub(crate) fn worth(def: &GameDef, resource_weight: &HashMap<String, f64>) -> HashMap<String, f64> {
    let mut out = HashMap::new();
    for m in &def.rules.markets {
        let each = resource_weight.get(&m.resource).copied().unwrap_or(0.0);
        for c in &m.cards {
            if !def.cards.contains_key(&c.card_id) {
                continue;
            }
            let i = CardInstance::new(0, c.card_id.clone(), 0, 0);
            let price = price_in(def, m, &i) as f64;
            let worth = if price > 0.0 {
                price * each + 0.2 + 0.12 * price.min(20.0)
            } else {
                0.0
            };
            let have: &mut f64 = out.entry(c.card_id.clone()).or_insert(worth);
            *have = have.max(worth);
        }
    }
    out
}

fn bought_key(m: &MarketDef) -> String {
    format!("turn:market:{}", m.id)
}

impl Runner<'_> {
    /// Make the common decks and lay out the first rows of these markets.
    pub(crate) fn open_markets(&mut self, which: impl Fn(&MarketDef) -> bool) {
        for m in self.def.rules.markets.iter().filter(|m| which(m)) {
            let Some(zone) = self.zone_index(&m.deck, None) else {
                continue;
            };
            let mut cards: Vec<&String> = m
                .cards
                .iter()
                .filter(|c| self.def.cards.contains_key(&c.card_id))
                .flat_map(|c| (0..c.count).map(|_| &c.card_id))
                .collect();
            rng::shuffle(&mut self.s.rng, &mut cards);
            for card_id in cards {
                let id = self.s.next_instance;
                self.s.next_instance += 1;
                self.s.instances.insert(
                    id,
                    CardInstance {
                        common: true,
                        ..CardInstance::new(id, card_id.clone(), 0, zone)
                    },
                );
                self.s.zones[zone].cards.push(id);
            }
            self.fill_row(m, MoveCause::Setup);
        }
    }

    fn fill_row(&mut self, m: &MarketDef, cause: MoveCause) -> bool {
        let (Some(deck), Some(row)) = (
            self.zone_index(&m.deck, None),
            self.zone_index(&m.row, None),
        ) else {
            return false;
        };
        let mut moved = false;
        while self.s.zones[row].cards.len() < m.size as usize {
            let Some(&next) = self.s.zones[deck].cards.first() else {
                break;
            };
            self.move_card(next, row, Position::Bottom, cause);
            // An "instead" effect may have sent it somewhere else.
            if self.s.zones[deck].cards.first() == Some(&next) {
                break;
            }
            moved = true;
        }
        moved
    }

    /// Fill the rows that refill as soon as a card leaves them.
    pub(crate) fn refill_markets(&mut self) {
        for m in &self.def.rules.markets {
            if m.refill == Refill::AtOnce {
                self.fill_row(m, MoveCause::Effect);
            }
        }
    }

    /// Rows that change when a turn starts.
    pub(crate) fn turn_markets(&mut self) {
        for m in &self.def.rules.markets {
            if m.refill != Refill::TurnStarts || self.s.turn <= 1 {
                continue;
            }
            if m.sweep {
                let (Some(deck), Some(row)) = (
                    self.zone_index(&m.deck, None),
                    self.zone_index(&m.row, None),
                ) else {
                    continue;
                };
                for id in self.s.zones[row].cards.clone() {
                    self.move_card(id, deck, Position::Bottom, MoveCause::Effect);
                }
            }
            self.fill_row(m, MoveCause::Effect);
        }
    }

    pub(crate) fn buy(&mut self, player: usize, id: InstanceId) -> Result<(), EngineError> {
        self.check_timing(player, Speed::Normal)?;
        let bad = |why: String| Err(EngineError::Invalid(why));
        let inst = self.instance(id)?.clone();
        let Some(m) = selling(self.def, &self.s.zones[inst.zone].zone_id) else {
            return bad("this card is not for sale".into());
        };
        // In developer mode either side may act; the card still goes to
        // the player who buys it.
        let phase = self.def.phase_ids().get(self.s.phase).cloned();
        if !m.phases.is_empty() && !phase.is_some_and(|p| m.phases.contains(&p)) {
            let names: Vec<String> = m.phases.iter().map(|p| self.def.phase_name(p)).collect();
            return bad(format!(
                "cards can only be bought here in the {} phase",
                names.join(" or ")
            ));
        }
        let key = bought_key(m);
        let bought = self.s.players[player].uses.get(&key).copied().unwrap_or(0);
        if m.per_turn > 0 && bought >= m.per_turn {
            return bad(format!(
                "you can buy at most {} card{} here each turn",
                m.per_turn,
                if m.per_turn == 1 { "" } else { "s" }
            ));
        }
        let price = price_in(self.def, m, &inst);
        let name = self.def.resource_name(&m.resource);
        let have = self.s.players[player]
            .resources
            .get(&m.resource)
            .copied()
            .unwrap_or(0);
        if have < price {
            return bad(format!("it costs {price} {name} and you have {have}"));
        }
        let to = if m.to.is_empty() {
            self.discard_zone(player)?
        } else {
            self.player_zone(&m.to, player)?
        };
        if price > 0 {
            self.set_resource(player, &m.resource, have - price);
        }
        *self.s.players[player].uses.entry(key).or_insert(0) += 1;
        self.emit(Event::CardBought {
            instance: Some(id),
            card_id: Some(inst.card_id.clone()),
            player,
            market: m.name.clone(),
            resource: m.resource.clone(),
            amount: price,
        });
        let place = match m.place {
            Place::Top => Position::Top,
            Place::Bottom => Position::Bottom,
            Place::Random => Position::Random,
        };
        self.move_card(id, to, place, MoveCause::Effect);
        Ok(())
    }
}
