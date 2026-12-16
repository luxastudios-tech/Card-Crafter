//! Sound effects and music: which sound plays when something happens in a
//! match or in the front end, and the music behind the menus and the match.
//! Stored in the game rules as `sound`. Presentation only: sounds never
//! change what happens in a match.
//!
//! The events are the engine's own (a card played, an attack, damage), not
//! anything one game defines, so every game can use them. Sounds are project
//! assets of kind `sounds`, named by id like every other asset.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Something that can play a sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SoundEvent {
    /// A match begins.
    MatchStart,
    /// A player's turn begins.
    TurnStart,
    /// Cards are drawn (once per draw, however many cards).
    Draw,
    /// A card is played.
    Play,
    /// An ability is used or triggers.
    Ability,
    /// A card attacks.
    Attack,
    /// A card blocks an attack.
    Block,
    /// A card or a player takes damage.
    Damage,
    /// A card leaves play for a zone that is not a play zone.
    Destroyed,
    /// A card is discarded from a hand.
    Discard,
    /// A deck or other zone is shuffled.
    Shuffle,
    /// A token is created.
    Token,
    /// The match ends and the player at the device won (or, when testing
    /// both sides, anyone won).
    Win,
    /// The match ends and the player at the device lost.
    Lose,
    /// A card pack is opened.
    PackOpen,
    /// A front end button is pressed.
    Button,
}

/// One sound: an audio asset and how loud it plays.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SoundCue {
    pub asset_id: String,
    /// 0 to 100 percent of the player's own volume setting.
    #[serde(default = "full", skip_serializing_if = "is_full")]
    pub volume: u32,
}

fn full() -> u32 {
    100
}

fn is_full(v: &u32) -> bool {
    *v == 100
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SoundRules {
    /// The sound for each event. Events with none are silent.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<SoundEvent, SoundCue>,
    /// Loops behind the front end's screens (CardForge Player).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub menu_music: Option<SoundCue>,
    /// Loops during a match.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battle_music: Option<SoundCue>,
}

impl SoundRules {
    pub fn is_default(&self) -> bool {
        *self == SoundRules::default()
    }

    /// Every asset the sounds use, with what it is used for.
    pub fn assets(&self) -> Vec<(String, &str)> {
        let mut out: Vec<(String, &str)> = self
            .events
            .iter()
            .map(|(e, c)| {
                (
                    format!("sound \"{}\"", event_label(*e)),
                    c.asset_id.as_str(),
                )
            })
            .collect();
        if let Some(c) = &self.menu_music {
            out.push(("menu music".into(), c.asset_id.as_str()));
        }
        if let Some(c) = &self.battle_music {
            out.push(("battle music".into(), c.asset_id.as_str()));
        }
        out
    }
}

/// How an event is named in messages.
pub fn event_label(e: SoundEvent) -> &'static str {
    match e {
        SoundEvent::MatchStart => "match starts",
        SoundEvent::TurnStart => "turn starts",
        SoundEvent::Draw => "cards drawn",
        SoundEvent::Play => "card played",
        SoundEvent::Ability => "ability used",
        SoundEvent::Attack => "attack",
        SoundEvent::Block => "block",
        SoundEvent::Damage => "damage",
        SoundEvent::Destroyed => "card destroyed",
        SoundEvent::Discard => "card discarded",
        SoundEvent::Shuffle => "shuffle",
        SoundEvent::Token => "token created",
        SoundEvent::Win => "match won",
        SoundEvent::Lose => "match lost",
        SoundEvent::PackOpen => "pack opened",
        SoundEvent::Button => "button pressed",
    }
}

/// Check volumes and that every sound names an asset.
pub fn validate(s: &SoundRules) -> Result<(), String> {
    let cues = s
        .events
        .iter()
        .map(|(e, c)| (format!("the \"{}\" sound", event_label(*e)), c))
        .chain(
            s.menu_music
                .iter()
                .map(|c| ("the menu music".to_string(), c)),
        )
        .chain(
            s.battle_music
                .iter()
                .map(|c| ("the battle music".to_string(), c)),
        );
    for (what, c) in cues {
        if c.asset_id.trim().is_empty() {
            return Err(format!("{what} needs a sound file"));
        }
        if c.volume > 100 {
            return Err(format!("{what} volume must be 0 to 100%"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_events_by_name() {
        let s: SoundRules = serde_json::from_value(serde_json::json!({
            "events": { "play": { "assetId": "a1" }, "damage": { "assetId": "a2", "volume": 40 } },
            "battleMusic": { "assetId": "m1", "volume": 70 }
        }))
        .unwrap();
        assert_eq!(s.events[&SoundEvent::Play].volume, 100);
        assert_eq!(s.events[&SoundEvent::Damage].volume, 40);
        assert!(validate(&s).is_ok());
        let back = serde_json::to_value(&s).unwrap();
        assert_eq!(
            back["events"]["play"],
            serde_json::json!({ "assetId": "a1" })
        );
        assert_eq!(s.assets().len(), 3);
    }

    #[test]
    fn refuses_unknown_events_and_loud_volumes() {
        assert!(serde_json::from_value::<SoundRules>(serde_json::json!({
            "events": { "explode": { "assetId": "a1" } }
        }))
        .is_err());
        let mut s = SoundRules {
            menu_music: Some(SoundCue {
                asset_id: "m".into(),
                volume: 101,
            }),
            ..Default::default()
        };
        assert!(validate(&s).unwrap_err().contains("menu music"));
        s.menu_music = Some(SoundCue {
            asset_id: " ".into(),
            volume: 50,
        });
        assert!(validate(&s).unwrap_err().contains("needs a sound file"));
    }
}
