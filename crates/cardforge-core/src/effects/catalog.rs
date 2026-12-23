//! The official built-in effects. Each one is described the same way a
//! custom effect's manifest describes it (id, name, description, version,
//! parameters, targets), so the editor and the engine treat them alike.
//! The engine implements them in `engine::effects`.

use serde::Serialize;
use serde_json::{json, Value};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamKind {
    Integer,
    Boolean,
    Text,
    Choice,
    /// A card field key.
    Field,
    Zone,
    Resource,
    /// An element id, or "any" where the effect allows it.
    Element,
    Keyword,
    /// A card from the project.
    Card,
    CardType,
    Duration,
    /// Values for a keyword's parameters (an object).
    KeywordValues,
    /// A target key or reference name ("this", "trigger", ...).
    TargetRef,
    /// A phase key from the game rules.
    Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Targets {
    Cards,
    Players,
    CardsOrPlayers,
    /// Acts on the match itself (such as "go to phase").
    None,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamInfo {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: ParamKind,
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub version: &'static str,
    pub params: Vec<ParamInfo>,
    pub targets: Targets,
    /// Creates a lasting change on a card, so ongoing abilities may use it.
    pub modifier: bool,
    pub official: bool,
}

impl EffectInfo {
    pub fn param(&self, key: &str) -> Option<&ParamInfo> {
        self.params.iter().find(|p| p.key == key)
    }

    /// What a step acts on when it names no target.
    pub fn default_target(&self) -> &'static str {
        match self.targets {
            Targets::Players => super::super::setup::model::REF_CONTROLLER,
            _ => super::super::setup::model::REF_THIS,
        }
    }
}

fn p(key: &'static str, label: &'static str, kind: ParamKind) -> ParamInfo {
    ParamInfo {
        key,
        label,
        kind,
        required: false,
        default: None,
        min: None,
        options: vec![],
    }
}

trait ParamExt {
    fn req(self) -> Self;
    fn def(self, v: Value) -> Self;
    fn min(self, m: i64) -> Self;
    fn opts(self, o: &[&'static str]) -> Self;
}

impl ParamExt for ParamInfo {
    fn req(mut self) -> Self {
        self.required = true;
        self
    }
    fn def(mut self, v: Value) -> Self {
        self.default = Some(v);
        self
    }
    fn min(mut self, m: i64) -> Self {
        self.min = Some(m);
        self
    }
    fn opts(mut self, o: &[&'static str]) -> Self {
        self.options = o.to_vec();
        self
    }
}

fn e(
    id: &'static str,
    name: &'static str,
    description: &'static str,
    targets: Targets,
    modifier: bool,
    params: Vec<ParamInfo>,
) -> EffectInfo {
    EffectInfo {
        id,
        name,
        description,
        version: "1.0.0",
        params,
        targets,
        modifier,
        official: true,
    }
}

use ParamKind::*;

fn build() -> Vec<EffectInfo> {
    let duration = || p("duration", "Duration", Duration).def(json!({"type": "permanent"}));
    vec![
        e("cardforge.damage", "Deal damage", "Lowers a number field of target cards, or a resource of target players. Dealt by: the card the damage comes from (default: this card), such as the defender striking back in combat; it decides \"deals damage\" triggers, element strengths and protection. Damage past lethal can hit the card's controller instead of being lost (trample), and later steps can use it as \"the excess damage\".", Targets::CardsOrPlayers, false, vec![
            p("amount", "Amount", Integer).req().min(0),
            p("field", "Card field", Field),
            p("resource", "Player resource", Resource),
            p("dealtBy", "Dealt by (empty: this card)", TargetRef),
            p("excessToController", "Damage past lethal hits its controller (uses the player resource)", Boolean).def(json!(false)),
        ]),
        e("cardforge.heal", "Heal", "Raises a number field of target cards, or a resource of target players. With a cap, a card is not raised above its printed value.", Targets::CardsOrPlayers, false, vec![
            p("amount", "Amount", Integer).req().min(0),
            p("field", "Card field", Field),
            p("resource", "Player resource", Resource),
            p("cap", "Not above the printed value", Boolean).def(json!(true)),
        ]),
        e("cardforge.modify-value", "Modify a value", "Adds to (or, with a negative amount, subtracts from) a number field of target cards for a duration.", Targets::Cards, true, vec![
            p("field", "Field", Field).req(),
            p("amount", "Amount", Integer).req(),
            duration(),
        ]),
        e("cardforge.set-value", "Set a value", "Sets a number field of target cards for a duration.", Targets::Cards, true, vec![
            p("field", "Field", Field).req(),
            p("value", "Value", Integer).req(),
            duration(),
        ]),
        e("cardforge.modify-cost", "Change a cost", "Makes target cards cost less or more to play: one resource, one element, every element (\"all\"), or (when neither is set) every resource cost. Aimed at players, it changes what the next cards they play cost (\"the next card you play costs 2 less Earth\"): Cards sets how many cards it is used up by (0: every card until the duration ends), and Card type limits it to one type.", Targets::CardsOrPlayers, true, vec![
            p("amount", "Amount", Integer).req().min(0),
            p("mode", "Cheaper or more expensive", Choice).def(json!("reduce")).opts(&["reduce", "increase"]),
            p("resource", "Resource", Resource),
            p("element", "Element", Element).opts(&["all"]),
            p("cardType", "Only cards of this type (for players)", CardType),
            p("uses", "Cards it applies to (for players; 0: all)", Integer).def(json!(1)).min(0),
            duration(),
        ]),
        e("cardforge.draw", "Draw cards", "Target players draw cards.", Targets::Players, false, vec![
            p("count", "Cards", Integer).def(json!(1)).min(0),
        ]),
        e("cardforge.discard", "Discard", "Moves target cards to their owner's discard zone, or makes target players discard at random from their hand.", Targets::CardsOrPlayers, false, vec![
            p("count", "Cards (for players)", Integer).def(json!(1)).min(0),
        ]),
        e("cardforge.move", "Move cards", "Moves target cards to a zone. With \"you choose the order\", the ability's controller puts several cards in order (top to bottom) as they go, such as putting looked-at cards back on top in any order.", Targets::Cards, false, vec![
            p("to", "To zone", Zone).req(),
            p("position", "Position", Choice).def(json!("top")).opts(&["top", "bottom", "random"]),
            p("side", "Whose zone", Choice).def(json!("owner")).opts(&["owner", "controller", "you"]),
            p("order", "Order", Choice).def(json!("asIs")).opts(&["asIs", "chooser"]),
        ]),
        e("cardforge.destroy", "Destroy", "Moves target cards to their owner's discard zone.", Targets::Cards, false, vec![]),
        e("cardforge.sacrifice", "Sacrifice", "The controller moves target cards they control to a zone (default: discard).", Targets::Cards, false, vec![
            p("to", "To zone", Zone),
        ]),
        e("cardforge.attach", "Attach", "Attaches target cards to another card; they move with it.", Targets::Cards, false, vec![
            p("onto", "Onto", TargetRef).req(),
        ]),
        e("cardforge.detach", "Detach", "Detaches target cards and moves them to a zone (default: discard).", Targets::Cards, false, vec![
            p("to", "To zone", Zone),
        ]),
        e("cardforge.summon", "Summon", "Puts target cards into a play zone without playing them, optionally checking and paying their summoning requirements.", Targets::Cards, false, vec![
            p("to", "To zone", Zone),
            p("checkRequirements", "Check summoning requirements", Boolean).def(json!(false)),
        ]),
        e("cardforge.play-card", "Play a card", "Plays target cards from wherever they are (such as a card taken from an opponent's hand), as if the chosen player played them: \"when played\" abilities trigger for that player, who controls the card afterwards. By default the card is played for free; with \"Pay its costs\" on, that player must meet its summoning requirements and pay its costs, or it is not played.", Targets::Cards, false, vec![
            p("playedBy", "Played by", Choice).def(json!("you")).opts(&["you", "opponent", "owner"]),
            p("to", "To zone", Zone),
            p("payCosts", "Pay its costs", Boolean).def(json!(false)),
        ]),
        e("cardforge.create-token", "Create a token", "Creates copies of a card from the project for target players (not from a deck).", Targets::Players, false, vec![
            p("card", "Card", Card).req(),
            p("zone", "Zone", Zone),
            p("count", "Copies", Integer).def(json!(1)).min(1),
        ]),
        e("cardforge.add-keyword", "Give a keyword", "Gives target cards a keyword, with its values, for a duration.", Targets::Cards, true, vec![
            p("keyword", "Keyword", Keyword).req(),
            p("values", "Keyword values", KeywordValues),
            duration(),
        ]),
        e("cardforge.remove-keyword", "Remove a keyword", "Removes a keyword from target cards for a duration.", Targets::Cards, true, vec![
            p("keyword", "Keyword", Keyword).req(),
            duration(),
        ]),
        e("cardforge.modify-resource", "Change a resource", "Adds to, subtracts from or sets a resource of target players.", Targets::Players, false, vec![
            p("resource", "Resource", Resource).req(),
            p("amount", "Amount", Integer).req(),
            p("mode", "How", Choice).def(json!("add")).opts(&["add", "subtract", "set"]),
        ]),
        e("cardforge.modify-pool", "Change an element pool", "Adds to, subtracts from or sets an element pool of target players.", Targets::Players, false, vec![
            p("element", "Element", Element).req(),
            p("amount", "Amount", Integer).req(),
            p("mode", "How", Choice).def(json!("add")).opts(&["add", "subtract", "set"]),
        ]),
        e("cardforge.shuffle", "Shuffle", "Shuffles a zone of target players.", Targets::Players, false, vec![
            p("zone", "Zone", Zone).req(),
        ]),
        e("cardforge.go-to-phase", "Go to a phase", "Once everything waiting to resolve has resolved, the current turn moves forward to a later phase, skipping the phases between (their \"phase starts\" abilities do not trigger). With no phase, the turn ends.", Targets::None, false, vec![
            p("phase", "Phase (empty: end the turn)", Phase),
        ]),
        e("cardforge.negate", "Negate", "Cancels the ability this one responds to (the one that was waiting under it), so it does nothing. Optionally only an opponent's ability or one from a card type, and optionally moves its card to a zone, such as the discard pile. Needs responses to be on in the game rules.", Targets::None, false, vec![
            p("whose", "Whose ability", Choice).def(json!("opponent")).opts(&["opponent", "any"]),
            p("cardType", "Only from this card type", CardType),
            p("moveTo", "Then move its card to", Zone),
        ]),
        e("cardforge.tap", "Tap or untap", "Taps target cards (turns them sideways) or untaps them.", Targets::Cards, false, vec![
            p("mode", "How", Choice).def(json!("tap")).opts(&["tap", "untap"]),
        ]),
        e("cardforge.turn-face", "Turn face down or up", "Turns target cards face down (only their controller sees them, and their abilities stop working) or face up.", Targets::Cards, false, vec![
            p("side", "Side", Choice).def(json!("down")).opts(&["down", "up"]),
        ]),
        e("cardforge.flip", "Flip a card", "Turns double-sided target cards over: to their other side, to their back side or to their front. While flipped, a card is its back side (name, values, keywords and abilities), keeping its damage, counters and state. Cards whose back side is only more information, and single-sided cards, are left as they are.", Targets::Cards, false, vec![
            p("side", "To", Choice).def(json!("other")).opts(&["other", "back", "front"]),
        ]),
        e("cardforge.become-copy", "Become a copy", "Target cards become copies of another card (a card named by a target, or a card from the project): they have its name, values, keywords and abilities, keeping their damage, counters and state. They turn back when they change zone.", Targets::Cards, false, vec![
            p("of", "Copy of (a target)", TargetRef),
            p("card", "Or a card from the project", Card),
        ]),
        e("cardforge.copy-ability", "Copy an ability", "Puts a copy of the ability this one responds to (the one waiting under it) on the stack, controlled by you, with the same targets and choices. Needs responses to be on in the game rules.", Targets::None, false, vec![]),
        e("cardforge.replace", "Instead", "Changes what happens to target cards when they would be destroyed (go from play to a discard zone), leave play, or be discarded from the hand: they go to another zone instead (their owner's), or, with no zone, stay in play with their damage removed and tapped. Once: used up after it happens one time.", Targets::Cards, true, vec![
            p("when", "When it would be", Choice).def(json!("destroyed")).opts(&["destroyed", "leavesPlay", "discarded"]),
            p("instead", "Instead go to (empty: stay in play)", Zone),
            p("once", "Only once", Boolean).def(json!(false)),
            duration(),
        ]),
        e("cardforge.replace-player", "Instead (player-wide)", "Changes what happens for target players, for a duration (or always, in an ongoing ability): when they would draw a card, the top card of their deck goes to another zone instead (empty: they draw nothing); or when a card they own would go to a discard zone from anywhere, it goes to another zone instead. Once: used up after it happens one time.", Targets::Players, true, vec![
            p("when", "When", Choice).def(json!("draw")).opts(&["draw", "toDiscard"]),
            p("instead", "Instead go to", Zone),
            p("once", "Only once", Boolean).def(json!(false)),
            duration(),
        ]),
        e("cardforge.playable", "Can be played from here", "Lets target cards' controller play them from the zone they are in (such as the discard pile), following the usual rules for playing cards, for a duration. In an ongoing ability that works in that zone, the card is always playable from there. Optionally, once played, the card goes to another zone after its \"when played\" abilities resolve (such as a banished zone) instead of where its card type sends it.", Targets::Cards, true, vec![
            p("afterPlay", "Then move it to", Zone),
            duration(),
        ]),
        e("cardforge.mill", "Move top cards", "Moves the top cards of a zone of target players (default: their deck) to another zone (default: their discard zone), one at a time, such as milling.", Targets::Players, false, vec![
            p("count", "Cards", Integer).def(json!(1)).min(0),
            p("from", "From zone (default: deck)", Zone),
            p("to", "To zone (default: discard)", Zone),
        ]),
        e("cardforge.reveal", "Reveal", "Shows target cards to every player: the log names them, even cards in a hand or a deck. They stay where they are.", Targets::Cards, false, vec![]),
        e("cardforge.protect", "Protect", "Protects target cards for a duration: they can't be targeted (chosen by a player or at random; attacking and blocking are not targeting unless the combat rules say so), can't be destroyed (by \"destroy\" or by state checks, which always respect it whatever \"Against\" says; sacrificing and moving still work), or take less damage. Damage protection lowers each hit by the amount (0: all of it), or as a shield prevents the next amount of damage and is then used up.", Targets::Cards, true, vec![
            p("protection", "Protection", Choice).def(json!("untargetable")).opts(&["untargetable", "indestructible", "preventDamage"]),
            p("from", "Against", Choice).def(json!("opponents")).opts(&["opponents", "anyone"]),
            p("amount", "Damage prevented (0: all)", Integer).def(json!(0)).min(0),
            p("shield", "Used up once it has prevented that much", Boolean).def(json!(false)),
            p("statLethal", "Can't be destroyed: stat changes (not damage) that bring it to lethal still destroy it", Boolean).def(json!(false)),
            duration(),
        ]),
        e("cardforge.gain-control", "Gain control", "You (or your opponent) control target cards for a duration, or for good. A card in play moves to the same zone on its new controller's side without leaving play, and goes back when the duration ends. A card that leaves play goes back to its owner.", Targets::Cards, true, vec![
            p("to", "Who gets control", Choice).def(json!("controller")).opts(&["controller", "opponent"]),
            duration(),
        ]),
        e("cardforge.restrict", "Can't attack or block", "Target cards can't attack (use their attack abilities), can't be chosen to block, or can't be blocked (optionally except by cards with a keyword, as Flying works), for a duration.", Targets::Cards, true, vec![
            p("what", "They can't", Choice).def(json!("attack")).opts(&["attack", "block", "beBlocked"]),
            p("unlessKeyword", "Can't be blocked: except by cards with this keyword (none: by nothing)", Keyword),
            duration(),
        ]),
        e("cardforge.combat-trait", "Fights differently", "Target cards deal combat damage first, or first and again with the others, can attack on the turn they arrive, or stay untapped when they attack, for a duration. For games that use the combat system.", Targets::Cards, true, vec![
            p("trait", "They", Choice).def(json!("firstStrike")).opts(&["firstStrike", "doubleStrike", "attacksAtOnce", "staysUntapped"]),
            duration(),
        ]),
        e("cardforge.trample", "Excess damage goes through", "While it lasts, damage target cards deal past lethal to a card also hits that card's controller (lowering this resource), as trample does. Damage to a card counts as lethal at the value the game's state checks destroy it at (0 by default).", Targets::Cards, true, vec![
            p("resource", "Resource the excess lowers", Resource).req(),
            duration(),
        ]),
        e("cardforge.extra-turn", "Extra turn", "Target players take an extra turn after this one (several extra turns are taken in the order they were given).", Targets::Players, false, vec![
            p("count", "Turns", Integer).def(json!(1)).min(1),
        ]),
        e("cardforge.extra-phase", "Extra phase", "After the current phase, the turn has an extra copy of a phase (such as a second combat), then goes on from where it was.", Targets::None, false, vec![
            p("phase", "Phase", Phase).req(),
            p("count", "Times", Integer).def(json!(1)).min(1),
        ]),
        e("cardforge.counter", "Counters", "Adds (or, with a negative amount, removes) named counters on target cards.", Targets::Cards, false, vec![
            p("name", "Counter name", Text).req(),
            p("amount", "Amount", Integer).req(),
        ]),
    ]
}

/// Every built-in effect, in display order.
pub fn builtins() -> &'static [EffectInfo] {
    static CATALOG: OnceLock<Vec<EffectInfo>> = OnceLock::new();
    CATALOG.get_or_init(build)
}

pub fn builtin(id: &str) -> Option<&'static EffectInfo> {
    builtins().iter().find(|e| e.id == id)
}
