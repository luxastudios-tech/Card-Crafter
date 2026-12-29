//! Per-player views of a match. This is the only form in which match state
//! leaves the engine for players: cards a viewer may not see are reduced to
//! counts, log entries about them lose the card's identity, and the random
//! generator's state is never included.

use super::def::GameDef;
use super::types::*;
use crate::setup::model::{CardStateKind, Visibility, ZoneRole};
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "player", rename_all = "camelCase")]
pub enum Viewer {
    /// A player sees public zones, their own owner-only zones, and counts.
    Player(usize),
    /// Developer testing sees every card, including hands and decks.
    Developer,
    /// Someone watching (online play): public information only, never a
    /// hand, deck or face-down card, and no choice options.
    Spectator,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchView {
    pub viewer: Viewer,
    pub turn: u32,
    pub active_player: usize,
    pub first_player: usize,
    pub phase: PhaseView,
    pub status: Status,
    pub developer_mode: bool,
    pub players: Vec<PlayerView>,
    /// The teams, in games that have them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub teams: Vec<TeamView>,
    /// A whole team has its turn together.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub team_turns: bool,
    /// In a turn a whole team has together: who else could act now.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hand_over: Vec<usize>,
    /// The secret phase going on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<super::secret::SecretView>,
    pub zones: Vec<ZoneView>,
    /// Abilities waiting to resolve; the last one resolves first.
    pub stack: Vec<StackView>,
    /// A target choice the match is waiting for. Only the chooser (and the
    /// developer view) gets the options.
    pub choice: Option<ChoiceView>,
    /// Whether this game lets players respond (rules: responses).
    pub responses: bool,
    /// With responses on: the player who may respond now.
    pub priority: Option<Priority>,
    pub log: Vec<LogLine>,
    /// Accepted commands so far. A command sent with an older version was
    /// made against an out-of-date view and is refused.
    pub version: usize,
    /// Cards outside a hand that the rules let their controller try to
    /// play (a leader in its starting zone). A player's view lists only
    /// their own; the developer view lists every player's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub playable_outside_hand: Vec<InstanceId>,
    /// For a player's own view: what they may do right now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actions: Option<super::actions::Actions>,
    /// How the turn's cards are drawn, and how many the active player may
    /// still draw from their deck now (manual draw; 0 otherwise).
    pub draw: DrawView,
    /// Whether players may turn their own face-down cards face up.
    pub reveal: bool,
    /// The game's own words for card states, when it sets any.
    #[serde(skip_serializing_if = "crate::setup::model::GameTerms::is_default")]
    pub terms: crate::setup::model::GameTerms,
    /// Before the first turn: the player deciding whether to mulligan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mulligan: Option<usize>,
    /// What waits for a later moment ("at the start of your next turn").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub later: Vec<LaterView>,
    /// The match-wide states, in the order of the game rules.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<StateView>,
    /// The bosses of the match and how far their phases are.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bosses: Vec<super::boss::BossView>,
    /// The lanes or grid cards stand on (each card's `place`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardView>,
    /// Games with the combat system: what the viewer can do in it (for a
    /// developer, what the player who has to act can).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat: Option<super::actions::CombatMoves>,
    /// The attack going on (combat system).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fight: Option<FightView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardView {
    pub layout: crate::setup::board::BoardLayout,
    pub zone: String,
    pub columns: u32,
    /// Spaces per player in a lane, or the rows of a grid.
    pub rows: u32,
    /// The lanes' names; empty for a grid.
    pub names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FightView {
    /// The attacking player.
    pub player: usize,
    pub step: FightStep,
    /// The player who has to act before the attack goes on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waits_for: Option<usize>,
    pub attacks: Vec<StrikeView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StrikeView {
    pub attacker: InstanceId,
    pub target: TargetValue,
    pub blockers: Vec<InstanceId>,
    pub blocked: bool,
    /// The damage it deals.
    pub power: i64,
    /// How that goes to the blockers, as it stands.
    pub split: Vec<i64>,
}

/// A match-wide state as it is now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateView {
    pub id: String,
    pub name: String,
    /// The value it has, for a state with a list of values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// The position of the value (from 0), or the number.
    pub number: i64,
    /// "Rain" or "5".
    pub text: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// Steps of an ability that wait for a later moment.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaterView {
    pub id: u32,
    pub controller: usize,
    /// `None` when the viewer may not see the card.
    pub source: Option<InstanceId>,
    pub card_id: Option<String>,
    pub ability: String,
    /// When it happens, in words.
    pub when: String,
}

/// Something a card remembers, in words.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryView {
    pub key: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawView {
    pub mode: crate::setup::model::DrawMode,
    pub limit: u32,
    pub left: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StackView {
    pub id: u32,
    pub controller: usize,
    /// `None` when the viewer may not see the card.
    pub source: Option<InstanceId>,
    pub card_id: Option<String>,
    pub ability: String,
    pub text: String,
    pub targets: Vec<TargetView>,
    /// The entry this one responds to.
    pub responds_to: Option<u32>,
    /// Everyone has passed on it; it resolves next.
    pub answered: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetView {
    pub key: String,
    /// The cards blocking this attack, not what it is aimed at.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub block: bool,
    pub values: Vec<OptionView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceView {
    pub player: usize,
    pub prompt: String,
    pub min: u32,
    pub max: u32,
    /// Empty for viewers other than the chooser.
    pub options: Vec<OptionView>,
    /// Picking a space of the board: the space of each option.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spaces: Vec<Option<Space>>,
    /// The card whose ability asks, when the viewer may see it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<InstanceId>,
}

/// A card or player in a choice or target list. Cards the viewer may not
/// see keep their instance id (to point at them) but not their identity.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum OptionView {
    #[serde(rename_all = "camelCase")]
    Card {
        instance: InstanceId,
        card_id: Option<String>,
        name: Option<String>,
        /// The zone the card is in, so a table can show cards picked from a
        /// hidden zone (such as an opponent's hand) where they are.
        #[serde(skip_serializing_if = "Option::is_none")]
        zone: Option<ZoneRef>,
    },
    Player {
        player: usize,
    },
    /// An answer to a "you may" or "choose one" decision.
    Label {
        index: usize,
        label: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeywordView {
    pub id: String,
    pub name: String,
    pub values: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhaseView {
    pub id: String,
    pub name: String,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Amount {
    pub id: String,
    pub name: String,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamView {
    pub name: String,
    pub players: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerView {
    pub index: usize,
    pub resources: Vec<Amount>,
    pub pools: Vec<Amount>,
    pub outcome: Option<Outcome>,
    /// Its team, an index into `teams` (games with teams).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team: Option<usize>,
    /// The seat's name from the match setup, if one was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// How the seat's deck looks, if it has a look of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<crate::setup::goals::DeckStyle>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneView {
    pub zone: String,
    pub name: String,
    pub role: ZoneRole,
    pub owner: Option<usize>,
    pub visibility: Visibility,
    pub count: usize,
    /// `None` when the viewer may not see this zone's cards.
    pub cards: Option<Vec<CardView>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardView {
    pub instance: InstanceId,
    pub card_id: String,
    /// The foil or version this copy is (see `setup::versions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print: Option<String>,
    pub name: String,
    pub card_type_id: String,
    pub owner: usize,
    pub controller: usize,
    /// Current values: printed values with in-match changes applied.
    pub values: Map<String, Value>,
    /// Field keys whose value differs from the printed card.
    pub changed: Vec<String>,
    /// How each changed number was reached.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub explain: Vec<super::explain::ValueExplain>,
    /// Keywords right now, with their values.
    pub keywords: Vec<KeywordView>,
    pub counters: std::collections::BTreeMap<String, i64>,
    pub attached_to: Option<InstanceId>,
    pub token: bool,
    /// Abilities a player can activate on this card (by `Activate`).
    pub activated: Vec<ActivatedView>,
    pub tapped: bool,
    pub face_down: bool,
    /// Face down and not the viewer's: only its number and state are known
    /// (`cardId`, `name` and `cardTypeId` are empty).
    pub hidden: bool,
    /// The card is its owner's leader (games with a leader rule).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub leader: bool,
    /// Showing its back side: `cardId` is then the back side's id
    /// (`<card id>#back`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flipped: bool,
    /// A market's card that nobody has bought yet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub common: bool,
    /// The card is for sale: what it costs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<super::markets::PriceView>,
    /// The card has an other side it can flip to (or from).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub can_flip: bool,
    /// How it would be played: face up, face down or the player's choice
    /// (card type and keywords). Empty for hidden cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub play_face: Option<crate::setup::model::PlayFace>,
    /// The card's X, once it was played with one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<i64>,
    /// What the card remembers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub memory: Vec<MemoryView>,
    /// The space of the board it stands on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Space>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivatedView {
    pub id: String,
    pub name: String,
    pub once_per_turn: bool,
    pub used_this_turn: bool,
    pub speed: crate::setup::model::Speed,
    /// Can be used while the card is face down (a trap).
    pub from_face_down: bool,
    /// "Pay X": the player picks X when using it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x_cost: Option<crate::setup::ability::XCost>,
    /// It cannot be used from the zone the card is in, only from this one
    /// (`play` for any zone cards are played to).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_in: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub seq: u32,
    pub turn: u32,
    pub text: String,
    pub event: Event,
}

/// Whether `viewer` may see the cards in a zone.
pub fn can_see(def: &GameDef, zone: &ZoneState, viewer: Viewer, controller: Option<usize>) -> bool {
    let p = match viewer {
        Viewer::Developer => return true,
        Viewer::Spectator => usize::MAX,
        Viewer::Player(p) => p,
    };
    match def
        .zone(&zone.zone_id)
        .map(|z| z.visibility)
        .unwrap_or(Visibility::Hidden)
    {
        Visibility::Public => true,
        Visibility::Owner => zone
            .owner
            .or(controller)
            .is_some_and(|o| def.sees_cards_of(p, o)),
        Visibility::Hidden => false,
    }
}

fn can_see_ref(
    def: &GameDef,
    s: &MatchState,
    z: &ZoneRef,
    viewer: Viewer,
    controller: Option<usize>,
) -> bool {
    s.zones
        .iter()
        .find(|x| x.zone_id == z.zone && x.owner == z.owner)
        .is_some_and(|zone| can_see(def, zone, viewer, controller))
}

pub(crate) fn build(def: &GameDef, s: &MatchState, viewer: Viewer) -> MatchView {
    build_with(def, s, viewer, true)
}

/// The view without the log (what scripts read).
pub(crate) fn build_board(def: &GameDef, s: &MatchState, viewer: Viewer) -> MatchView {
    build_with(def, s, viewer, false)
}

fn build_with(def: &GameDef, s: &MatchState, viewer: Viewer, with_log: bool) -> MatchView {
    let phases = def.phase_ids();
    let phase_id = phases.get(s.phase).cloned().unwrap_or_default();
    let named = |m: &std::collections::BTreeMap<String, i64>,
                 names: Vec<(String, String)>|
     -> Vec<Amount> {
        names
            .into_iter()
            .map(|(id, name)| Amount {
                value: m.get(&id).copied().unwrap_or(0),
                id,
                name,
            })
            .collect()
    };
    let resource_names: Vec<(String, String)> = def
        .resources
        .iter()
        .map(|r| (r.id.clone(), r.name.clone()))
        .collect();
    MatchView {
        viewer,
        turn: s.turn,
        active_player: s.active_player,
        first_player: s.first_player,
        phase: PhaseView {
            name: def.phase_name(&phase_id),
            id: phase_id,
            index: s.phase,
        },
        status: s.status.clone(),
        developer_mode: s.developer_mode,
        teams: def
            .rules
            .teams
            .iter()
            .flat_map(|t| t.teams().into_iter().map(move |n| (t, n)))
            .map(|(t, n)| TeamView {
                name: t.name(n),
                players: (0..s.players.len())
                    .filter(|p| t.seats.get(*p) == Some(&n))
                    .collect(),
            })
            .collect(),
        team_turns: def.team_turns(),
        hand_over: if s.status == Status::Playing
            && s.turn > 0
            && super::secret::waits_for(s).is_none()
        {
            super::teams::can_take_over(def, s)
        } else {
            vec![]
        },
        secret: super::secret::view(def, s, viewer),
        players: s
            .players
            .iter()
            .map(|p| PlayerView {
                index: p.index,
                resources: named(&p.resources, resource_names.clone()),
                pools: named(&p.pools, def.pools()),
                outcome: p.outcome.clone(),
                team: def.rules.teams.as_ref().and_then(|t| {
                    let mine = t.seats.get(p.index)?;
                    t.teams().iter().position(|x| x == mine)
                }),
                name: None,
                style: None,
            })
            .collect(),
        zones: s
            .zones
            .iter()
            .map(|z| {
                let rule = def.zone(&z.zone_id);
                let visible: Vec<CardView> = z
                    .cards
                    .iter()
                    .filter_map(|id| s.instances.get(id))
                    .filter(|i| can_see(def, z, viewer, Some(i.controller)))
                    .map(|i| {
                        if i.face_down && !knows_face_down(def, viewer, Some(i.controller)) {
                            hidden_view(i)
                        } else {
                            let mut v = card_view(def, s, i);
                            v.price = super::markets::price(def, s, i);
                            v.leader = s.leaders.contains(&Some(i.id));
                            if with_log {
                                v.explain = super::explain::explain(def, s, i, &v.changed, viewer);
                            }
                            if i.copied_from.is_none() {
                                v.print = s.prints.get(&i.id).cloned();
                            }
                            v.memory = i
                                .memory
                                .iter()
                                .map(|(key, m)| MemoryView {
                                    key: key.clone(),
                                    text: super::steps::memory_words(def, m, |id| {
                                        visible(def, s, id, viewer)
                                            .then(|| s.instances.get(&id))
                                            .flatten()
                                            .map(|x| def.card_name(&x.card_id))
                                    }),
                                })
                                .collect();
                            v
                        }
                    })
                    .collect();
                let all_visible = visible.len() == z.cards.len();
                ZoneView {
                    zone: z.zone_id.clone(),
                    name: def.zone_name(&z.zone_id),
                    role: rule.map(|r| r.role).unwrap_or_default(),
                    owner: z.owner,
                    visibility: rule.map(|r| r.visibility).unwrap_or(Visibility::Hidden),
                    count: z.cards.len(),
                    // A shared owner-only zone shows each viewer their own cards.
                    cards: if all_visible || !visible.is_empty() {
                        Some(visible)
                    } else {
                        None
                    },
                }
            })
            .collect(),
        stack: s
            .stack
            .iter()
            .map(|e| {
                let seen = e.source.filter(|id| visible(def, s, *id, viewer));
                StackView {
                    id: e.id,
                    controller: e.controller,
                    source: seen,
                    card_id: seen
                        .and_then(|id| s.instances.get(&id))
                        .map(|i| i.card_id.clone()),
                    ability: e.ability.name.clone(),
                    text: e.ability.text.clone(),
                    targets: e
                        .targets
                        .iter()
                        .map(|(k, v)| TargetView {
                            key: k.clone(),
                            block: e.ability.targets.iter().any(|t| t.key == *k && t.block),
                            values: v
                                .iter()
                                .map(|t| option_view(def, s, t, viewer, false))
                                .collect(),
                        })
                        .collect(),
                    responds_to: e.responds_to,
                    answered: e.answered,
                }
            })
            .collect(),
        responses: def.rules.turn.responses.enabled,
        priority: s.priority.clone(),
        choice: s.choice.as_ref().map(|c| ChoiceView {
            player: c.player,
            prompt: c.prompt.clone(),
            min: c.min,
            max: c.max,
            spaces: if viewer == Viewer::Player(c.player) || viewer == Viewer::Developer {
                c.spaces.clone()
            } else {
                vec![]
            },
            source: s
                .building
                .as_ref()
                .and_then(|e| e.source)
                .filter(|id| s.instances.contains_key(id) && visible(def, s, *id, viewer)),
            options: if viewer == Viewer::Player(c.player) || viewer == Viewer::Developer {
                if c.labels.is_empty() {
                    c.options
                        .iter()
                        .map(|t| option_view(def, s, t, viewer, c.see))
                        .collect()
                } else {
                    c.labels
                        .iter()
                        .enumerate()
                        .map(|(index, label)| OptionView::Label {
                            index,
                            label: label.clone(),
                        })
                        .collect()
                }
            } else {
                vec![]
            },
        }),
        log: s
            .log
            .iter()
            .filter(|_| with_log)
            .map(|e| {
                let event = redact(def, s, &e.event, viewer);
                LogLine {
                    seq: e.seq,
                    turn: e.turn,
                    text: describe(def, &event),
                    event,
                }
            })
            .collect(),
        version: 0,
        playable_outside_hand: (0..s.players.len())
            .filter(|p| match viewer {
                Viewer::Developer => true,
                Viewer::Player(v) => v == *p,
                Viewer::Spectator => false,
            })
            .filter_map(|p| super::leader_playable_from_start(def, s, p))
            .collect(),
        actions: None,
        draw: DrawView {
            mode: def.rules.turn.draw_mode,
            limit: super::draw_per_turn(def, s, s.active_player),
            left: super::manual_draws_left(def, s),
        },
        reveal: def.rules.face_down.enabled && def.rules.face_down.reveal,
        terms: def.rules.terms.clone(),
        mulligan: s.mulligan.as_ref().map(|m| m.player),
        later: s
            .scheduled
            .iter()
            .map(|w| {
                let seen = w.entry.source.filter(|id| visible(def, s, *id, viewer));
                LaterView {
                    id: w.id,
                    controller: w.entry.controller,
                    source: seen,
                    card_id: seen
                        .and_then(|id| s.instances.get(&id))
                        .map(|i| i.card_id.clone()),
                    ability: w.entry.ability.name.clone(),
                    when: super::steps::later_words(def, &w.when, w.entry.controller),
                }
            })
            .collect(),
        board: def.rules.board.as_ref().map(|b| BoardView {
            layout: b.layout,
            zone: b.zone.clone(),
            columns: b.columns,
            rows: b.rows,
            names: if b.is_lanes() {
                (0..b.columns).map(|c| b.lane_name(c)).collect()
            } else {
                vec![]
            },
        }),
        combat: match viewer {
            Viewer::Player(p) => super::actions::combat_moves(def, s, Some(p)),
            Viewer::Developer => super::actions::combat_moves(def, s, None),
            _ => super::fight::system(def).map(|_| Default::default()),
        },
        fight: super::fight::view(def, s),
        bosses: super::boss::views(def, s),
        states: super::states::now(def, s)
            .map(|(d, n)| {
                let value = d.at(n);
                let words = [Some(&d.description), value.map(|v| &v.description)];
                StateView {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    value: value.map(|v| v.id.clone()),
                    number: n,
                    text: super::states::value_name(def, &d.id, n),
                    description: words
                        .into_iter()
                        .flatten()
                        .map(|w| w.trim())
                        .filter(|w| !w.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n"),
                    color: value
                        .and_then(|v| v.color.clone())
                        .or_else(|| d.color.clone()),
                }
            })
            .collect(),
    }
}

/// Whether the viewer may see a card where it is now. A face-down card is
/// seen only by its controller (and the developer view).
/// A card that is not in the match any more (a token that ceased to exist)
/// was last seen leaving play, so it keeps its name in the log.
pub(crate) fn visible(def: &GameDef, s: &MatchState, id: InstanceId, viewer: Viewer) -> bool {
    s.instances.get(&id).is_none_or(|i| {
        can_see(def, &s.zones[i.zone], viewer, Some(i.controller))
            && (!i.face_down || knows_face_down(def, viewer, Some(i.controller)))
    })
}

fn knows_face_down(def: &GameDef, viewer: Viewer, controller: Option<usize>) -> bool {
    match viewer {
        Viewer::Developer => true,
        Viewer::Player(p) => controller.is_some_and(|c| def.sees_cards_of(p, c)),
        Viewer::Spectator => false,
    }
}

fn option_view(
    def: &GameDef,
    s: &MatchState,
    t: &TargetValue,
    viewer: Viewer,
    see: bool,
) -> OptionView {
    match t {
        TargetValue::Player { player } => OptionView::Player { player: *player },
        TargetValue::Card { instance } => {
            let card = s
                .instances
                .get(instance)
                .filter(|i| {
                    visible(def, s, *instance, viewer)
                        || (see
                            && (!i.face_down || knows_face_down(def, viewer, Some(i.controller))))
                })
                .map(|i| i.card_id.clone());
            OptionView::Card {
                instance: *instance,
                name: card.as_ref().map(|c| def.card_name(c)),
                card_id: card,
                zone: s.instances.get(instance).map(|i| {
                    let z = &s.zones[i.zone];
                    ZoneRef {
                        zone: z.zone_id.clone(),
                        owner: z.owner,
                    }
                }),
            }
        }
    }
}

/// A face-down card as an opponent sees it.
fn hidden_view(i: &CardInstance) -> CardView {
    CardView {
        instance: i.id,
        card_id: String::new(),
        print: None,
        name: String::new(),
        card_type_id: String::new(),
        owner: i.owner,
        controller: i.controller,
        values: Map::new(),
        changed: vec![],
        explain: vec![],
        keywords: vec![],
        counters: i.counters.clone(),
        attached_to: i.attached_to,
        token: false,
        activated: vec![],
        tapped: i.tapped,
        face_down: true,
        hidden: true,
        leader: false,
        price: None,
        common: i.common,
        flipped: false,
        can_flip: false,
        play_face: None,
        x: None,
        memory: vec![],
        place: i.place,
    }
}

fn card_view(def: &GameDef, s: &MatchState, i: &CardInstance) -> CardView {
    let card = def.cards.get(&i.card_id);
    let printed = card.map(|c| c.values.clone()).unwrap_or_default();
    let mut keys: std::collections::BTreeSet<String> = printed.keys().cloned().collect();
    keys.extend(i.overrides.keys().cloned());
    for m in &i.modifiers {
        if let ModKind::AddValue { field, .. } | ModKind::SetValue { field, .. } = &m.kind {
            keys.insert(field.clone());
        }
    }
    let mut values = printed.clone();
    let mut changed = vec![];
    for k in keys {
        let Some(v) = super::values::value(def, i, &k) else {
            continue;
        };
        if printed.get(&k) != Some(&v) {
            changed.push(k.clone());
        }
        values.insert(k, v);
    }
    let keywords = super::values::keywords(def, i)
        .into_iter()
        .map(|(id, values)| KeywordView {
            name: def.keyword_name(&id),
            id,
            values,
        })
        .collect();
    let activated = super::values::usable_abilities(def, i)
        .into_iter()
        .filter_map(|h| match &h.ability.trigger {
            crate::setup::ability::Trigger::Activated {
                once_per_turn,
                zone,
                speed,
                from_face_down,
            } => Some(ActivatedView {
                only_in: (!super::works_in(def, s, i, zone)).then(|| match zone {
                    Some(z) => def.zone_name(z),
                    None => "play".into(),
                }),
                name: if h.ability.name.is_empty() {
                    "Activate".into()
                } else {
                    h.ability.name.clone()
                },
                once_per_turn: *once_per_turn,
                speed: *speed,
                from_face_down: *from_face_down,
                used_this_turn: i.used_this_turn.contains(&h.ability.id),
                x_cost: h.ability.cost.x.clone(),
                id: h.ability.id,
            }),
            _ => None,
        })
        .collect();
    CardView {
        instance: i.id,
        card_id: i.card_id.clone(),
        print: None,
        name: card.map(|c| c.name.clone()).unwrap_or_default(),
        card_type_id: card.map(|c| c.card_type_id.clone()).unwrap_or_default(),
        owner: i.owner,
        controller: i.controller,
        values,
        changed,
        explain: vec![],
        keywords,
        counters: i.counters.clone(),
        attached_to: i.attached_to,
        token: i.token,
        activated,
        tapped: i.tapped,
        face_down: i.face_down,
        hidden: false,
        leader: false,
        price: None,
        common: i.common,
        flipped: crate::setup::back::front_of(&i.card_id).is_some(),
        can_flip: crate::setup::back::front_of(&i.card_id).is_some()
            || def
                .cards
                .contains_key(&crate::setup::back::back_id(&i.card_id)),
        play_face: Some(super::values::play_face(def, i)),
        x: i.x,
        memory: vec![],
        place: i.place,
    }
}

/// Remove card identities the viewer may not know.
pub(crate) fn redact(def: &GameDef, s: &MatchState, e: &Event, viewer: Viewer) -> Event {
    let controller =
        |id: &Option<InstanceId>| id.and_then(|i| s.instances.get(&i)).map(|i| i.controller);
    match e {
        Event::CardMoved {
            instance,
            card_id: _,
            from,
            to,
            cause,
            face_down,
        } => {
            let c = controller(instance);
            let to_seen = can_see_ref(def, s, to, viewer, c)
                && (!face_down || knows_face_down(def, viewer, c));
            if can_see_ref(def, s, from, viewer, c) || to_seen {
                e.clone()
            } else {
                // A card that arrives face down keeps its number, so it can be pointed at.
                let keep = if *face_down && can_see_ref(def, s, to, viewer, c) {
                    *instance
                } else {
                    None
                };
                Event::CardMoved {
                    instance: keep,
                    card_id: None,
                    from: from.clone(),
                    to: to.clone(),
                    cause: *cause,
                    face_down: *face_down,
                }
            }
        }
        Event::CardPlayed {
            instance,
            player,
            to,
            face_down,
            ..
        } => {
            let c = controller(instance);
            if can_see_ref(def, s, to, viewer, c) && (!face_down || knows_face_down(def, viewer, c))
            {
                e.clone()
            } else {
                let keep = if *face_down && can_see_ref(def, s, to, viewer, c) {
                    *instance
                } else {
                    None
                };
                Event::CardPlayed {
                    instance: keep,
                    card_id: None,
                    player: *player,
                    to: to.clone(),
                    face_down: *face_down,
                }
            }
        }
        Event::CardBought { instance, .. } => {
            // Everybody saw it lie in the row, but not where it is now.
            let mut out = e.clone();
            if let Event::CardBought { instance: id, .. } = &mut out {
                *id = instance.filter(|i| visible(def, s, *i, viewer));
            }
            out
        }
        Event::CardStateChanged { instance, .. } => {
            if instance.is_none_or(|id| visible(def, s, id, viewer)) {
                e.clone()
            } else {
                let mut out = e.clone();
                if let Event::CardStateChanged { card_id, .. } = &mut out {
                    *card_id = None;
                }
                out
            }
        }
        Event::ValueChanged {
            instance,
            field,
            from,
            to,
            ..
        } => {
            if instance.is_some_and(|id| visible(def, s, id, viewer)) {
                e.clone()
            } else {
                Event::ValueChanged {
                    instance: None,
                    card_id: None,
                    field: field.clone(),
                    from: from.clone(),
                    to: to.clone(),
                }
            }
        }
        Event::Attacked {
            attacker,
            card_id,
            controller,
            target,
            target_card_id,
            target_player,
        } => {
            let a = visible(def, s, *attacker, viewer);
            let t = target.is_none_or(|id| visible(def, s, id, viewer));
            Event::Attacked {
                attacker: *attacker,
                card_id: if a { card_id.clone() } else { None },
                controller: *controller,
                target: *target,
                target_card_id: if t { target_card_id.clone() } else { None },
                target_player: *target_player,
            }
        }
        Event::Blocked {
            attacker,
            attacker_card_id,
            blocker,
            blocker_card_id,
        } => {
            let a = visible(def, s, *attacker, viewer);
            let b = visible(def, s, *blocker, viewer);
            Event::Blocked {
                attacker: *attacker,
                attacker_card_id: if a { attacker_card_id.clone() } else { None },
                blocker: *blocker,
                blocker_card_id: if b { blocker_card_id.clone() } else { None },
            }
        }
        Event::Damaged {
            source,
            source_card_id,
            instance,
            card_id,
            player,
            amount,
        } => {
            let src = source.is_none_or(|id| visible(def, s, id, viewer));
            let hit = instance.is_none_or(|id| visible(def, s, id, viewer));
            Event::Damaged {
                source: if src { *source } else { None },
                source_card_id: if src { source_card_id.clone() } else { None },
                instance: if hit { *instance } else { None },
                card_id: if hit { card_id.clone() } else { None },
                player: *player,
                amount: *amount,
            }
        }
        Event::EffectApplied {
            source,
            card_id,
            controller,
            ability,
            effect,
            targets,
        } => {
            let shown = source.is_none_or(|id| visible(def, s, id, viewer));
            Event::EffectApplied {
                source: if shown { *source } else { None },
                card_id: if shown { card_id.clone() } else { None },
                controller: *controller,
                ability: if shown {
                    ability.clone()
                } else {
                    String::new()
                },
                effect: effect.clone(),
                // Card targets only where the viewer can see the card's zone.
                targets: targets
                    .iter()
                    .filter(|t| match t {
                        TargetValue::Player { .. } => true,
                        TargetValue::Card { instance } => {
                            s.instances.get(instance).is_some_and(|i| {
                                can_see(def, &s.zones[i.zone], viewer, Some(i.controller))
                            })
                        }
                    })
                    .cloned()
                    .collect(),
            }
        }
        Event::AbilityTriggered { source, .. }
        | Event::AbilityActivated { source, .. }
        | Event::AbilityResolved { source, .. }
        | Event::AbilityFizzled { source, .. }
        | Event::CounterChanged {
            instance: source, ..
        }
        | Event::KeywordChanged {
            instance: source, ..
        }
        | Event::CardPlaced {
            instance: source, ..
        }
        | Event::CardAttached {
            instance: source, ..
        }
        | Event::CardDetached {
            instance: source, ..
        }
        | Event::TokenCreated {
            instance: source, ..
        } => {
            if source.is_none_or(|id| visible(def, s, id, viewer)) {
                return e.clone();
            }
            let mut out = e.clone();
            match &mut out {
                Event::AbilityTriggered {
                    source, card_id, ..
                }
                | Event::AbilityActivated {
                    source, card_id, ..
                }
                | Event::AbilityResolved {
                    source, card_id, ..
                }
                | Event::AbilityFizzled {
                    source, card_id, ..
                }
                | Event::CounterChanged {
                    instance: source,
                    card_id,
                    ..
                }
                | Event::KeywordChanged {
                    instance: source,
                    card_id,
                    ..
                }
                | Event::CardPlaced {
                    instance: source,
                    card_id,
                    ..
                }
                | Event::CardAttached {
                    instance: source,
                    card_id,
                    ..
                }
                | Event::CardDetached {
                    instance: source,
                    card_id,
                    ..
                }
                | Event::TokenCreated {
                    instance: source,
                    card_id,
                    ..
                } => {
                    *source = None;
                    *card_id = None;
                }
                _ => {}
            }
            out
        }
        _ => e.clone(),
    }
}

fn player(p: usize) -> String {
    format!("Player {}", p + 1)
}

fn zone_words(def: &GameDef, z: &ZoneRef) -> String {
    match z.owner {
        Some(o) => format!("{}'s {}", player(o), def.zone_name(&z.zone)),
        None => def.zone_name(&z.zone),
    }
}

/// One log line in words.
pub fn describe(def: &GameDef, e: &Event) -> String {
    let card = |id: &Option<String>| {
        id.as_deref()
            .map(|c| def.card_name(c))
            .unwrap_or_else(|| "a card".into())
    };
    match e {
        Event::MatchStarted { first_player } => {
            format!("The match starts. {} goes first.", player(*first_player))
        }
        Event::TurnStarted { player: p, turn } => format!("Turn {turn}: {}.", player(*p)),
        Event::PhaseStarted { phase, .. } => format!("{} phase.", def.phase_name(phase)),
        Event::CardMoved {
            card_id,
            from,
            to,
            cause,
            ..
        } => match cause {
            MoveCause::Draw | MoveCause::Setup if from.zone == def.deck_zone => {
                format!(
                    "{} drew {}.",
                    player(from.owner.unwrap_or(0)),
                    card(card_id)
                )
            }
            MoveCause::Play => format!("{} moved to {}.", card(card_id), zone_words(def, to)),
            MoveCause::Discard => format!(
                "{} discarded {}.",
                player(from.owner.unwrap_or(0)),
                card(card_id)
            ),
            MoveCause::StateCheck => format!(
                "{} was moved to {} by a state check.",
                card(card_id),
                zone_words(def, to)
            ),
            _ => format!(
                "{} moved from {} to {}.",
                card(card_id),
                zone_words(def, from),
                zone_words(def, to)
            ),
        },
        Event::CardPlayed {
            card_id,
            player: p,
            to,
            face_down,
            ..
        } => {
            let how = if *face_down { " face down" } else { "" };
            format!(
                "{} played {}{how} to {}.",
                player(*p),
                card(card_id),
                def.zone_name(&to.zone)
            )
        }
        Event::CardStateChanged {
            card_id,
            state: CardStateKind::Flipped,
            value,
            ..
        } => {
            // `card_id` is the side it flipped from.
            let other = card_id
                .as_deref()
                .map(|c| match crate::setup::back::front_of(c) {
                    Some(front) => front.to_string(),
                    None => crate::setup::back::back_id(c),
                });
            let side = if *value { "its back side" } else { "its front" };
            format!("{} flipped to {side}, {}.", card(card_id), card(&other))
        }
        Event::CardStateChanged {
            card_id,
            state,
            value,
            ..
        } => {
            let t = &def.rules.terms;
            let (custom, word) = match (state, value) {
                (CardStateKind::Tapped, true) => (&t.tapped, "was tapped"),
                (CardStateKind::Tapped, false) => (&t.untapped, "was untapped"),
                (CardStateKind::FaceDown, true) => (&t.face_down, "was turned face down"),
                (CardStateKind::FaceDown, false) => (&t.face_up, "was turned face up"),
                (CardStateKind::Flipped, _) => unreachable!("described above"),
            };
            if custom.trim().is_empty() {
                format!("{} {word}.", card(card_id))
            } else {
                format!("{} is now {}.", card(card_id), custom.trim())
            }
        }
        Event::ResourceChanged {
            player: p,
            resource,
            from,
            to,
        } => {
            format!(
                "{}'s {} went from {from} to {to}.",
                player(*p),
                def.resource_name(resource)
            )
        }
        Event::PoolChanged {
            player: p,
            element,
            from,
            to,
        } => {
            format!(
                "{}'s {} pool went from {from} to {to}.",
                player(*p),
                def.pool_name(element)
            )
        }
        Event::ValueChanged {
            card_id,
            field,
            from,
            to,
            ..
        } => {
            format!(
                "{}'s {field} changed from {} to {}.",
                card(card_id),
                plain(from),
                plain(to)
            )
        }
        Event::Shuffled { zone } => format!("{} was shuffled.", zone_words(def, zone)),
        Event::DrawFailed { player: p } => format!(
            "{} could not draw: the {} is empty.",
            player(*p),
            def.zone_name(&def.deck_zone)
        ),
        Event::Note { text } => text.clone(),
        Event::Passed { player: p } => format!("{} passed.", player(*p)),
        Event::TurnEnded { player: p, turn } => format!("{}'s turn {turn} ends.", player(*p)),
        Event::AbilityTriggered {
            card_id,
            controller,
            ability,
            ..
        } => {
            // An ability of a match state or a boss belongs to no card.
            let of = card_id.as_ref().map(|_| format!("{}, ", card(card_id)));
            format!(
                "{ability} triggered ({}{}).",
                of.unwrap_or_default(),
                player(*controller)
            )
        }
        Event::AbilityActivated {
            card_id,
            controller,
            ability,
            ..
        } => {
            format!(
                "{} used {} of {}.",
                player(*controller),
                ability,
                card(card_id)
            )
        }
        Event::AbilityResolved { ability, .. } => format!("{ability} resolved."),
        Event::EffectApplied {
            card_id,
            effect,
            targets,
            ..
        } => {
            let name = crate::effects::catalog::builtin(effect)
                .map(|e| e.name.to_string())
                .unwrap_or_else(|| effect.clone());
            match targets.len() {
                0 => format!("{}: {name}.", card(card_id)),
                1 => format!("{}: {name} (1 target).", card(card_id)),
                n => format!("{}: {name} ({n} targets).", card(card_id)),
            }
        }
        Event::AbilityFizzled {
            ability, reason, ..
        } => format!("{ability} did nothing: {reason}."),
        Event::Damaged {
            source,
            source_card_id,
            instance,
            card_id,
            player: p,
            amount,
        } => {
            let whom = match (instance, p) {
                (_, Some(p)) => player(*p),
                (Some(_), None) => card(card_id),
                (None, None) => "a card".into(),
            };
            match source {
                Some(_) => format!("{} dealt {amount} damage to {whom}.", card(source_card_id)),
                None => format!("{whom} was dealt {amount} damage."),
            }
        }
        Event::Attacked {
            card_id,
            target_card_id,
            target_player,
            ..
        } => {
            let at = match (target_player, target_card_id) {
                (Some(p), _) => format!(" {}", player(*p)),
                (None, Some(_)) => format!(" {}", card(target_card_id)),
                (None, None) => String::new(),
            };
            format!("{} attacks{at}.", card(card_id))
        }
        Event::Blocked {
            attacker_card_id,
            blocker_card_id,
            ..
        } => format!(
            "{} blocks {}.",
            card(blocker_card_id),
            card(attacker_card_id)
        ),
        Event::CounterChanged {
            card_id,
            name,
            from,
            to,
            ..
        } => format!(
            "{}'s {name} counters went from {from} to {to}.",
            card(card_id)
        ),
        Event::KeywordChanged {
            card_id,
            keyword,
            gained,
            ..
        } => {
            if *gained {
                format!("{} gained {}.", card(card_id), def.keyword_name(keyword))
            } else {
                format!("{} lost {}.", card(card_id), def.keyword_name(keyword))
            }
        }
        Event::CardAttached { card_id, .. } => {
            format!("{} was attached to another card.", card(card_id))
        }
        Event::CardPlaced {
            card_id, from, to, ..
        } => {
            let to = super::spaces::space_words(def, *to);
            match from {
                Some(_) => format!("{} moves to {to}.", card(card_id)),
                None => format!("{} takes {to}.", card(card_id)),
            }
        }
        Event::CardDetached { card_id, .. } => format!("{} was detached.", card(card_id)),
        Event::TokenCreated {
            card_id,
            player: p,
            to,
            ..
        } => match card_id {
            Some(_) => format!(
                "{} got a {} token in {}.",
                player(*p),
                card(card_id),
                def.zone_name(&to.zone)
            ),
            None => format!("{} got a token in {}.", player(*p), def.zone_name(&to.zone)),
        },
        Event::CardsRevealed {
            player: p,
            card_ids,
            ..
        } => {
            let names: Vec<String> = card_ids.iter().map(|c| def.card_name(c)).collect();
            if names.is_empty() {
                format!("{} revealed nothing.", player(*p))
            } else {
                format!("{} revealed {}.", player(*p), names.join(", "))
            }
        }
        Event::DiceRolled {
            player: p,
            sides,
            rolls,
            plus,
            total,
        } => {
            let shown: Vec<String> = rolls.iter().map(|r| r.to_string()).collect();
            let dice = match rolls.len() {
                1 => format!("a {sides}-sided die"),
                n => format!("{n} {sides}-sided dice"),
            };
            let shown = if shown.is_empty() {
                "nothing".into()
            } else {
                shown.join(", ")
            };
            let end = if rolls.len() == 1 && *plus == 0 {
                String::new()
            } else {
                let plus = match plus {
                    0 => String::new(),
                    n if *n > 0 => format!(" (with +{n})"),
                    n => format!(" (with {n})"),
                };
                format!("; the result is {total}{plus}")
            };
            format!("{} rolled {dice}: {shown}{end}.", player(*p))
        }
        Event::StateChanged { state, from, to } => {
            let name = super::states::name(def, state);
            let to_text = super::states::value_name(def, state, *to);
            if super::states::find(def, state).is_some_and(|d| d.is_number()) {
                format!("{name} went from {from} to {to_text}.")
            } else {
                format!("{name} is now {to_text}.")
            }
        }
        Event::BossPhase { player: p, phase } => format!(
            "{} enters {}.",
            player(*p),
            super::boss::name_of_phase(def, *p, *phase)
        ),
        Event::CardBought {
            card_id,
            player: p,
            resource,
            amount,
            ..
        } => format!(
            "{} bought {} for {amount} {}.",
            player(*p),
            card(card_id),
            def.resource_name(resource)
        ),
        Event::TableDrawn { label, .. } => format!("The random table gave \"{label}\"."),
        Event::ChoiceRequested { player: p, prompt } => {
            format!("{} must choose: {prompt}", player(*p))
        }
        Event::PlayerLost { player: p, reason } => format!("{} lost: {reason}.", player(*p)),
        Event::PlayerWon { player: p, reason } => format!("{} won: {reason}.", player(*p)),
        Event::MatchEnded { winners, .. } => match winners.as_slice() {
            [] => "The match ended with no winner.".into(),
            [w] => format!("The match is over. {} wins.", player(*w)),
            ws => format!(
                "The match is over. Winners: {}.",
                ws.iter().map(|w| player(*w)).collect::<Vec<_>>().join(", ")
            ),
        },
    }
}

fn plain(v: &Value) -> String {
    match v {
        Value::Null => "nothing".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
