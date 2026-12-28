//! The screen a game shows while it connects to its creator's web address
//! (see `crate::updates`): `rules.frontEnd.loading`. Presentation only.
//! Everything is optional; what is not set follows the front end's theme.

use super::model::BackgroundFit;
use super::motion::{check_backdrop, Backdrop};
use serde::{Deserialize, Serialize};

/// Tips that take turns.
pub const MAX_TIPS: usize = 30;
const MAX_TIP: usize = 200;
const MAX_TEXT: usize = 80;

/// What moves while the game connects.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum LoadingSign {
    #[default]
    Bar,
    Ring,
    Dots,
    None,
}

/// Where the name, the text and the sign stand.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum LoadingPlace {
    #[default]
    Center,
    Bottom,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Loading {
    /// Instead of "Connecting to server…".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_asset_id: Option<String>,
    #[serde(skip_serializing_if = "is_cover")]
    pub background_fit: BackgroundFit,
    /// A picture Homebrew brings, by name; an image of the game goes first.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scene: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo_asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    /// The color of what moves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent_color: Option<String>,
    #[serde(skip_serializing_if = "is_usual")]
    pub sign: LoadingSign,
    #[serde(skip_serializing_if = "is_usual")]
    pub place: LoadingPlace,
    /// Short lines shown one after another.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tips: Vec<String>,
    /// Movement in the background. Missing: the theme's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<Backdrop>,
}

fn is_cover(f: &BackgroundFit) -> bool {
    *f == BackgroundFit::Cover
}

fn is_usual<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

impl Loading {
    pub fn is_default(&self) -> bool {
        *self == Loading::default()
    }

    /// Every asset the screen uses, with what it is used for.
    pub fn assets(&self) -> Vec<(String, &str)> {
        [
            ("loading screen background", &self.background_asset_id),
            ("loading screen logo", &self.logo_asset_id),
        ]
        .into_iter()
        .filter_map(|(what, a)| Some((what.to_string(), a.as_deref()?)))
        .chain(
            (self.backdrop.as_ref().and_then(Backdrop::asset))
                .map(|a| ("loading screen particles".to_string(), a)),
        )
        .collect()
    }

    pub fn check(&self, color: &dyn Fn(&str, &str) -> Result<(), String>) -> Result<(), String> {
        let text = |s: &str, max: usize, what: &str| {
            if s.chars().count() > max || s.chars().any(char::is_control) {
                Err(format!(
                    "{what} must be one line of at most {max} characters"
                ))
            } else {
                Ok(())
            }
        };
        text(&self.text, MAX_TEXT, "the loading screen's text")?;
        super::hub::check_scene(&self.scene, "loading screen background")?;
        for (c, what) in [
            (&self.background_color, "loading screen background color"),
            (&self.text_color, "loading screen text color"),
            (&self.accent_color, "loading screen highlight color"),
        ] {
            if let Some(c) = c {
                color(c, what)?;
            }
        }
        if self.tips.len() > MAX_TIPS {
            return Err(format!(
                "the loading screen can have at most {MAX_TIPS} tips"
            ));
        }
        for t in &self.tips {
            if t.trim().is_empty() {
                return Err("a tip on the loading screen is empty".into());
            }
            text(t, MAX_TIP, "a tip on the loading screen")?;
        }
        if let Some(b) = &self.backdrop {
            check_backdrop(b, "loading screen", color)?;
        }
        Ok(())
    }
}
