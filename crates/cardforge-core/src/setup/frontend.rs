//! The game's front end: the screens a player sees around the match in
//! CardForge Player (home screen, menus, collection, profile, settings) and
//! their look. Stored in the rules as `rules.frontEnd`, beside
//! `rules.table`; presentation only, so the engine never reads it.
//!
//! Positions are percent of a 16:9 screen, like the table designer.

use super::hub::{Hub, Popups};
use super::loading::Loading;
use super::model::{BackgroundFit, LayerShape, TableBox, TableLayout};
use super::motion::is_hundred;
use super::motion::{
    check_backdrop, check_block_motion, check_scatter, check_sheet, check_transition, Backdrop,
    BlockMotion, HoverMotion, PressMotion, Scatter, SceneryKind, SpriteSheet, Transition,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Screens a front end may hold.
pub const MAX_SCREENS: usize = 40;
/// Blocks on one screen.
pub const MAX_BLOCKS: usize = 200;
/// Items in one menu.
pub const MAX_MENU_ITEMS: usize = 20;
/// Extra table looks.
pub const MAX_TABLE_LOOKS: usize = 12;
/// Avatars the creator offers.
pub const MAX_AVATARS: usize = 60;
/// Titles a player can pick.
pub const MAX_TITLES: usize = 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct FrontEnd {
    /// CardForge Player shows these screens. Off: its plain built-in screens.
    pub enabled: bool,
    #[serde(skip_serializing_if = "FrontTheme::is_default")]
    pub theme: FrontTheme,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<Screen>,
    /// The screen the game opens on. Empty: the first screen.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub start_screen: String,
    /// A menu bar shown on screens that turn it on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub menu: Option<MenuBar>,
    #[serde(skip_serializing_if = "CollectionOptions::is_default")]
    pub collection: CollectionOptions,
    #[serde(skip_serializing_if = "ProfileOptions::is_default")]
    pub profile: ProfileOptions,
    #[serde(skip_serializing_if = "SettingsOptions::is_default")]
    pub settings: SettingsOptions,
    /// More table designs; `rules.table` is the default look.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub table_looks: Vec<TableLook>,
    /// How screens change. Missing: at once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
    /// The ready-drawn screens, used instead of `screens` while on.
    #[serde(skip_serializing_if = "Hub::is_default")]
    pub hub: Hub,
    /// Banners that take turns on the ready-drawn Home screen.
    #[serde(skip_serializing_if = "Popups::is_default")]
    pub popups: Popups,
    /// The creator's own design of the daily gifts page. Missing: Homebrew
    /// draws it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gifts: Option<Screen>,
    /// What shows while the game connects to its creator's web address.
    #[serde(skip_serializing_if = "Loading::is_default")]
    pub loading: Loading,
}

impl FrontEnd {
    pub fn is_default(&self) -> bool {
        *self == FrontEnd::default()
    }

    /// Every designed screen: the creator's own and the daily gifts page.
    pub fn drawn(&self) -> impl Iterator<Item = &Screen> {
        self.screens.iter().chain(&self.gifts)
    }

    pub fn drawn_mut(&mut self) -> impl Iterator<Item = &mut Screen> {
        self.screens.iter_mut().chain(&mut self.gifts)
    }

    /// Every asset the front end uses, with what it is used for.
    pub fn assets(&self) -> Vec<(String, &str)> {
        let mut out: Vec<(String, &str)> = vec![];
        let t = &self.theme;
        for (what, a) in [
            (
                "binder cover",
                self.collection
                    .binder
                    .as_ref()
                    .map_or(&None, |b| &b.cover_asset_id),
            ),
            ("front end background", &t.background_asset_id),
            ("front end logo", &t.logo_asset_id),
            ("front end font", &t.font_asset_id),
            ("front end heading font", &t.heading_font_asset_id),
            ("front end button image", &t.button.image_asset_id),
            (
                "front end button image (pointed at)",
                &t.button.hover_asset_id,
            ),
            (
                "front end button image (pressed)",
                &t.button.pressed_asset_id,
            ),
        ] {
            if let Some(a) = a {
                out.push((what.to_string(), a.as_str()));
            }
        }
        if let Some(a) = t.backdrop.as_ref().and_then(Backdrop::asset) {
            out.push(("front end particles".to_string(), a));
        }
        for s in self.drawn() {
            out.extend(s.assets());
        }
        for a in &self.profile.avatar_asset_ids {
            out.push(("profile avatar".to_string(), a.as_str()));
        }
        for l in &self.table_looks {
            for (what, a) in l.table.assets() {
                out.push((format!("table look \"{}\": {what}", l.name), a));
            }
        }
        out.extend(self.hub.assets());
        out.extend(self.popups.assets());
        out.extend(self.loading.assets());
        out
    }

    /// Card ids the front end shows (card showcases, favorite card choices are the player's).
    pub fn cards(&self) -> Vec<(String, &str)> {
        let mut out = vec![];
        for s in self.drawn() {
            for b in &s.blocks {
                if let BlockKind::Cards { card_ids, .. } = &b.kind {
                    for c in card_ids {
                        out.push((format!("screen \"{}\" card showcase", s.name), c.as_str()));
                    }
                }
            }
        }
        out.extend(self.popups.cards());
        out
    }

    /// Creator-made computer opponents that play buttons name.
    pub fn opponents(&self) -> Vec<&str> {
        self.actions()
            .into_iter()
            .filter_map(|a| match a {
                Action::Play { opponent, .. } if !opponent.is_empty() => Some(opponent.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Every button action: on screens, in the menu bar and on pop-ups.
    pub fn actions(&self) -> Vec<&Action> {
        let mut out = vec![];
        for s in self.drawn() {
            for b in &s.blocks {
                match &b.kind {
                    BlockKind::Button { action, .. } => out.push(action),
                    BlockKind::Menu { items, .. } => out.extend(items.iter().map(|i| &i.action)),
                    _ => {}
                }
            }
        }
        if let Some(m) = &self.menu {
            out.extend(m.items.iter().map(|i| &i.action));
        }
        out.extend(self.popups.list.iter().filter_map(|p| p.go.as_ref()));
        out
    }

    pub fn actions_mut(&mut self) -> Vec<&mut Action> {
        let mut out = vec![];
        let drawn = self.screens.iter_mut().chain(&mut self.gifts);
        for b in drawn.flat_map(|s| &mut s.blocks) {
            match &mut b.kind {
                BlockKind::Button { action, .. } => out.push(action),
                BlockKind::Menu { items, .. } => {
                    out.extend(items.iter_mut().map(|i| &mut i.action))
                }
                _ => {}
            }
        }
        if let Some(m) = &mut self.menu {
            out.extend(m.items.iter_mut().map(|i| &mut i.action));
        }
        out.extend(self.popups.list.iter_mut().filter_map(|p| p.go.as_mut()));
        out
    }

    /// The screen the game opens on.
    pub fn start(&self) -> Option<&Screen> {
        self.screens
            .iter()
            .find(|s| s.id == self.start_screen)
            .or(self.screens.first())
    }
}

/// The front end's look. Unset fields use CardForge Player's own look.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct FrontTheme {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_asset_id: Option<String>,
    #[serde(skip_serializing_if = "is_cover")]
    pub background_fit: BackgroundFit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    /// Highlights, links, selected items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent_color: Option<String>,
    /// Panels behind the built-in screens (decks, collection, profile).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_border_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_asset_id: Option<String>,
    /// Font for titles and headings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_font_asset_id: Option<String>,
    /// Fonts of the game's style, used instead of the ones above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_heading_font: Option<String>,
    /// The game's logo (the Title block shows it when set).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo_asset_id: Option<String>,
    #[serde(skip_serializing_if = "ButtonStyle::is_default")]
    pub button: ButtonStyle,
    /// Movement behind every screen that has none of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<Backdrop>,
}

impl FrontTheme {
    pub fn is_default(&self) -> bool {
        *self == FrontTheme::default()
    }
}

/// How buttons look. On a block, set fields replace the theme's.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ButtonStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
    /// Color while the pointer is on the button.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_color: Option<String>,
    /// Corner rounding, percent of the screen's height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// Text size, percent of the screen's height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<f64>,
    /// An image drawn as the button (stretched to its box).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressed_asset_id: Option<String>,
    /// Movement while pointed at and when pressed. On a block, missing: the
    /// theme's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_motion: Option<HoverMotion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub press_motion: Option<PressMotion>,
}

impl ButtonStyle {
    pub fn is_default(&self) -> bool {
        *self == ButtonStyle::default()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Screen {
    /// Unique within the front end; buttons name screens by it.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_asset_id: Option<String>,
    #[serde(skip_serializing_if = "is_cover")]
    pub background_fit: BackgroundFit,
    /// A picture Homebrew brings, by name; an image of the game goes first.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scene: String,
    /// Show the menu bar on this screen.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub show_menu: bool,
    /// Drawn in list order (later ones on top).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    /// Movement behind the blocks. Missing: the theme's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<Backdrop>,
    /// How this screen opens. Missing: the front end's way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
}

impl Screen {
    /// Every asset the screen uses, with what it is used for.
    pub fn assets(&self) -> Vec<(String, &str)> {
        let mut out: Vec<(String, &str)> = vec![];
        if let Some(a) = &self.background_asset_id {
            out.push((format!("screen \"{}\" background", self.name), a.as_str()));
        }
        if let Some(a) = self.backdrop.as_ref().and_then(Backdrop::asset) {
            out.push((format!("screen \"{}\" particles", self.name), a));
        }
        for b in &self.blocks {
            match &b.kind {
                BlockKind::Image { asset_id, .. } => {
                    out.push((format!("screen \"{}\" image", self.name), asset_id.as_str()))
                }
                BlockKind::Button { style, .. }
                | BlockKind::Menu { style, .. }
                | BlockKind::Campaign { style, .. }
                | BlockKind::Gifts { style, .. } => {
                    for a in [
                        &style.image_asset_id,
                        &style.hover_asset_id,
                        &style.pressed_asset_id,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        out.push((format!("screen \"{}\" button image", self.name), a.as_str()));
                    }
                    if let BlockKind::Gifts { days, .. } = &b.kind {
                        if let Some(a) = &days.image_asset_id {
                            out.push((format!("screen \"{}\" day picture", self.name), a));
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// Something placed on a screen.
// No deny_unknown_fields here: serde does not support it with `flatten`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    /// Unique within its screen.
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(flatten)]
    pub kind: BlockKind,
    #[serde(rename = "box")]
    pub area: TableBox,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub opacity: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<BlockMotion>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextAlign {
    #[default]
    Center,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MenuDirection {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BlockKind {
    #[serde(rename_all = "camelCase")]
    Image {
        asset_id: String,
        #[serde(default, skip_serializing_if = "is_cover")]
        fit: BackgroundFit,
        /// The image holds the frames of an animation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sheet: Option<SpriteSheet>,
        /// Draw many copies, such as blades of grass.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scatter: Option<Scatter>,
    },
    /// Animated scenery drawn by CardForge.
    #[serde(rename_all = "camelCase")]
    Scenery {
        scene: SceneryKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        /// The far or lower part.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color2: Option<String>,
        /// How much of it, and how fast it moves, in percent (10 to 300).
        #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
        amount: u32,
        #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
        speed: u32,
    },
    /// Text, with CardForge's card text formatting.
    #[serde(rename_all = "camelCase")]
    Text {
        text: String,
        /// Percent of the screen's height.
        #[serde(default = "text_size")]
        size: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        bold: bool,
        #[serde(default, skip_serializing_if = "is_center")]
        align: TextAlign,
        /// Use the theme's heading font.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        heading: bool,
    },
    /// A rectangle or ellipse; a panel behind other blocks.
    #[serde(rename_all = "camelCase")]
    Shape {
        #[serde(default)]
        shape: LayerShape,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        border: Option<String>,
        /// Corner rounding, percent of the screen's height.
        #[serde(default, skip_serializing_if = "is_zero")]
        radius: f64,
    },
    #[serde(rename_all = "camelCase")]
    Button {
        label: String,
        action: Action,
        #[serde(default, skip_serializing_if = "ButtonStyle::is_default")]
        style: ButtonStyle,
    },
    /// Buttons in a column or row.
    #[serde(rename_all = "camelCase")]
    Menu {
        items: Vec<MenuItem>,
        #[serde(default, skip_serializing_if = "is_vertical")]
        direction: MenuDirection,
        /// Space between items, percent of the screen's height.
        #[serde(default = "menu_gap")]
        gap: f64,
        #[serde(default, skip_serializing_if = "ButtonStyle::is_default")]
        style: ButtonStyle,
    },
    /// The game's logo, or its name in the heading font.
    #[serde(rename_all = "camelCase")]
    Title {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    /// Cards drawn with the card renderer.
    #[serde(rename_all = "camelCase")]
    Cards {
        card_ids: Vec<String>,
        /// Tilt the cards like a hand.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fan: bool,
    },
    /// The player's name and avatar; opens the profile.
    #[serde(rename_all = "camelCase")]
    Profile {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    /// The player's collection, right on the screen.
    #[serde(rename_all = "camelCase")]
    Collection {},
    /// What a campaign's stop shows here: its conversation, rewards, goods.
    #[serde(rename_all = "camelCase")]
    Campaign {
        part: CampaignPart,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        /// Text size, percent of the screen's height.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<f64>,
        /// The Continue button's words; empty: the usual ones.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
        #[serde(default, skip_serializing_if = "ButtonStyle::is_default")]
        style: ButtonStyle,
    },
    /// A living part of the daily gifts page.
    #[serde(rename_all = "camelCase")]
    Gifts {
        part: GiftPart,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        /// Text size, percent of the screen's height.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<f64>,
        /// The button's words, or each day's heading with `#` for its number;
        /// empty: the usual ones.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
        #[serde(default, skip_serializing_if = "ButtonStyle::is_default")]
        style: ButtonStyle,
        /// How the days look (`part: days`).
        #[serde(default, skip_serializing_if = "GiftDays::is_default")]
        days: GiftDays,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GiftPart {
    /// The page's heading.
    Name,
    /// The calendar: a box for each day.
    Days,
    /// Today's or tomorrow's gift in words.
    Note,
    /// The button that takes today's gift.
    Take,
}

/// The boxes of the gift calendar. Unset colors follow the theme.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct GiftDays {
    /// Side by side. Missing: 7.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    /// Space between them, percent of the screen's height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
    /// The day whose gift can be taken now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready_fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready_border: Option<String>,
    /// A picture in every box, behind the gift.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    /// Only the pictures of the gifts, without their names.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_words: bool,
}

impl GiftDays {
    fn is_default(&self) -> bool {
        *self == GiftDays::default()
    }
}

/// The living parts of a campaign's screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CampaignPart {
    /// Who is speaking, what they say, and the way on.
    Conversation,
    /// The buttons of a choice.
    Choices,
    /// What the stop gives.
    Rewards,
    /// What the shop sells.
    Goods,
    /// The player's money.
    Money,
    /// Finish the stop: start the battle, take the rewards, leave the shop.
    Continue,
    /// The stop's name.
    Name,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MenuItem {
    pub label: String,
    pub action: Action,
}

/// What a button does. A fixed list CardForge Player understands, so a
/// button can never do something unknown.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// Open another screen of the front end.
    #[serde(rename_all = "camelCase")]
    Screen {
        screen_id: String,
    },
    /// The screen shown before this one.
    Back,
    /// The match setup: `mode` picks who plays the other side.
    #[serde(rename_all = "camelCase")]
    Play {
        #[serde(default, skip_serializing_if = "is_choose")]
        mode: PlayMode,
        /// `computer`: a creator-made opponent's id. Empty: the built-in Normal.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        opponent: String,
    },
    Decks,
    /// The game's card packs; `packs`: only these.
    #[serde(rename_all = "camelCase")]
    Packs {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        packs: Vec<String>,
    },
    /// Sealed and draft events (games that have them).
    Limited,
    /// The game's puzzles (games that have them).
    Puzzles,
    /// The game's tutorials (games that have them).
    Tutorial,
    /// The player's last matches, to watch again (games that keep them).
    Replays,
    Collection,
    Profile,
    /// The player's record: wins, losses, decks and favorite cards.
    Stats,
    /// Achievements and quests.
    Goals,
    /// The events that are on, or come soon.
    Events,
    /// The calendar of login gifts.
    Gifts,
    /// The reward tracks.
    Tracks,
    /// Where codes are typed in and Unlock Packs are opened.
    Unlocks,
    /// Looks the player has and can get, and their decks' looks.
    Looks,
    /// Tournaments against computer rivals.
    Tournaments,
    /// The game's campaigns; `campaign`: straight to one of them.
    #[serde(rename_all = "camelCase")]
    Campaign {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        campaign: String,
    },
    /// The game's runs; `run`: straight to one of them.
    #[serde(rename_all = "camelCase")]
    Run {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        run: String,
    },
    /// A shop for single things that is not a campaign's
    /// (`rules.campaigns.shops`).
    #[serde(rename_all = "camelCase")]
    Shop {
        #[serde(default)]
        shop: String,
    },
    /// What the latest versions added and changed.
    WhatsNew,
    Settings,
    /// Who made the game's pictures, sounds and fonts.
    Credits,
    /// Close CardForge Player.
    Quit,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayMode {
    /// The player chooses on the match screen.
    #[default]
    Choose,
    /// Two players on one device.
    Hotseat,
    /// Against the computer.
    Computer,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MenuPosition {
    #[default]
    Top,
    Bottom,
    Left,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct MenuBar {
    pub items: Vec<MenuItem>,
    #[serde(skip_serializing_if = "is_top")]
    pub position: MenuPosition,
    /// Also on the built-in screens (decks, collection, profile, settings).
    pub on_built_in: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LockedLook {
    /// Shown faded and grey.
    #[default]
    Greyed,
    /// Only the card back and its name.
    Silhouette,
    /// Not shown at all.
    Hidden,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CollectionOptions {
    #[serde(skip_serializing_if = "is_greyed")]
    pub locked: LockedLook,
    pub show_counts: bool,
    pub show_completion: bool,
    /// Card height in the collection, in pixels (80 to 400).
    pub card_size: f64,
    /// Binders to flip through, one for each set. Missing: only the grid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binder: Option<Binder>,
}

/// How the binders look and what lies on their pages.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Binder {
    /// Pockets on a page (1 to 5 each way).
    pub columns: u32,
    pub rows: u32,
    #[serde(skip_serializing_if = "BinderOrder::is_name")]
    pub order: BinderOrder,
    /// Every version of a card (full art, promo) has a pocket of its own.
    pub versions: bool,
    /// Empty pockets name the card that is missing.
    pub names: bool,
    /// Missing: each set's own color.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_color: Option<String>,
}

impl Default for Binder {
    fn default() -> Self {
        Self {
            columns: 3,
            rows: 3,
            order: BinderOrder::Name,
            versions: true,
            names: true,
            cover_color: None,
            cover_asset_id: None,
            page_color: None,
        }
    }
}

/// How cards are sorted in a binder; the same place goes by name.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BinderOrder {
    #[default]
    Name,
    Rarity,
    CardType,
    Element,
}

impl BinderOrder {
    fn is_name(&self) -> bool {
        *self == BinderOrder::Name
    }
}

impl Default for CollectionOptions {
    fn default() -> Self {
        Self {
            locked: LockedLook::Greyed,
            show_counts: true,
            show_completion: true,
            card_size: 180.0,
            binder: None,
        }
    }
}

impl CollectionOptions {
    pub fn is_default(&self) -> bool {
        *self == CollectionOptions::default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ProfileOptions {
    /// Players have a profile (name and avatar).
    pub enabled: bool,
    /// Avatars a player can pick.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub avatar_asset_ids: Vec<String>,
    /// A card the player owns can be their avatar.
    pub card_avatars: bool,
    /// Titles a player can show under their name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub titles: Vec<String>,
    /// A favorite card shown on the profile.
    pub favorite_card: bool,
}

impl Default for ProfileOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            avatar_asset_ids: vec![],
            card_avatars: true,
            titles: vec![],
            favorite_card: false,
        }
    }
}

impl ProfileOptions {
    pub fn is_default(&self) -> bool {
        *self == ProfileOptions::default()
    }
}

/// Which settings players get on the Settings screen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SettingsOptions {
    pub animations: bool,
    pub hover_zoom: bool,
    /// Players pick one of the table looks.
    pub table_look: bool,
}

impl Default for SettingsOptions {
    fn default() -> Self {
        Self {
            animations: true,
            hover_zoom: true,
            table_look: true,
        }
    }
}

impl SettingsOptions {
    pub fn is_default(&self) -> bool {
        *self == SettingsOptions::default()
    }
}

/// Another design of the game table a player can pick.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TableLook {
    /// Unique among the looks; `default` is the main table.
    pub id: String,
    pub name: String,
    pub table: TableLayout,
}

fn hundred() -> u32 {
    100
}
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
fn one() -> f64 {
    1.0
}
fn is_one(v: &f64) -> bool {
    *v == 1.0
}
fn text_size() -> f64 {
    5.0
}
fn menu_gap() -> f64 {
    2.0
}
fn is_cover(f: &BackgroundFit) -> bool {
    *f == BackgroundFit::Cover
}
fn is_center(a: &TextAlign) -> bool {
    *a == TextAlign::Center
}
fn is_vertical(d: &MenuDirection) -> bool {
    *d == MenuDirection::Vertical
}
fn is_choose(m: &PlayMode) -> bool {
    *m == PlayMode::Choose
}
fn is_top(p: &MenuPosition) -> bool {
    *p == MenuPosition::Top
}
fn is_greyed(l: &LockedLook) -> bool {
    *l == LockedLook::Greyed
}

// ---------------------------------------------------------------- checks

/// Structural checks. `check_table` validates a table look the same way as
/// `rules.table`. Errors are plain sentences.
pub fn validate(
    f: &FrontEnd,
    color: &dyn Fn(&str, &str) -> Result<(), String>,
    check_table: &dyn Fn(&TableLayout, &str) -> Result<(), String>,
) -> Result<(), String> {
    let text = |s: &str, max: usize, what: &str| -> Result<(), String> {
        if s.chars().count() > max {
            Err(format!("{what} can be at most {max} characters"))
        } else if s.chars().any(|c| c.is_control() && c != '\n') {
            Err(format!("{what} cannot contain control characters"))
        } else {
            Ok(())
        }
    };
    let opt_color = |c: &Option<String>, what: &str| -> Result<(), String> {
        match c {
            Some(c) => color(c, what),
            None => Ok(()),
        }
    };
    let font = |f: &Option<String>, what: &str| -> Result<(), String> {
        if let Some(f) = f {
            text(f, 60, what)?;
            if f.chars()
                .any(|c| matches!(c, ';' | '{' | '}' | '"' | '\\' | '<' | '>'))
            {
                return Err(format!("{what}: use only the font's name"));
            }
        }
        Ok(())
    };
    let size = |v: f64, lo: f64, hi: f64, what: &str| -> Result<(), String> {
        if v.is_finite() && (lo..=hi).contains(&v) {
            Ok(())
        } else {
            Err(format!("{what} must be {lo} to {hi}"))
        }
    };
    let area = |b: &TableBox, what: &str| -> Result<(), String> {
        let ok = [b.x, b.y, b.w, b.h].iter().all(|v| v.is_finite())
            && (-50.0..=150.0).contains(&b.x)
            && (-50.0..=150.0).contains(&b.y)
            && b.w > 0.0
            && b.h > 0.0
            && b.w <= 200.0
            && b.h <= 200.0;
        if ok {
            Ok(())
        } else {
            Err(format!(
                "{what}: the box is outside the screen or has no size"
            ))
        }
    };
    let style = |s: &ButtonStyle, what: &str| -> Result<(), String> {
        for (c, w) in [
            (&s.color, "button color"),
            (&s.text_color, "button text color"),
            (&s.border_color, "button outline color"),
            (&s.hover_color, "button color when pointed at"),
        ] {
            opt_color(c, &format!("{what} {w}"))?;
        }
        if let Some(r) = s.radius {
            size(r, 0.0, 50.0, &format!("{what}: corner rounding"))?;
        }
        if let Some(t) = s.text_size {
            size(t, 0.5, 30.0, &format!("{what}: text size"))?;
        }
        Ok(())
    };

    let t = &f.theme;
    for (c, what) in [
        (&t.background_color, "front end background color"),
        (&t.text_color, "front end text color"),
        (&t.accent_color, "front end highlight color"),
        (&t.panel_color, "front end panel color"),
        (&t.panel_border_color, "front end panel outline color"),
    ] {
        opt_color(c, what)?;
    }
    font(&t.font_family, "front end font")?;
    style(&t.button, "theme")?;
    if let Some(b) = &t.backdrop {
        check_backdrop(b, "front end background", color)?;
    }
    if let Some(tr) = &f.transition {
        check_transition(tr, "front end")?;
    }

    if f.screens.len() > MAX_SCREENS {
        return Err(format!(
            "a front end can have at most {MAX_SCREENS} screens"
        ));
    }
    if f.enabled && f.screens.is_empty() && !f.hub.enabled {
        return Err("the front end is turned on but has no screens; add a home screen".into());
    }
    let mut ids = HashSet::new();
    for s in &f.screens {
        if s.id.is_empty() || s.id.len() > 40 || !ids.insert(s.id.as_str()) {
            return Err(format!(
                "screen \"{}\" needs a unique id of 1 to 40 characters",
                s.name
            ));
        }
        let n = s.name.trim();
        if n.is_empty() {
            return Err("every screen needs a name".into());
        }
        text(n, 60, "a screen's name")?;
    }
    if !f.start_screen.is_empty() && !ids.contains(f.start_screen.as_str()) {
        return Err("the start screen no longer exists; pick another".into());
    }
    let action = |a: &Action, what: &str| -> Result<(), String> {
        match a {
            Action::Screen { screen_id } if !ids.contains(screen_id.as_str()) => {
                Err(format!("{what} opens a screen that no longer exists"))
            }
            Action::Play { opponent, .. } if opponent.len() > 100 => {
                Err(format!("{what} names an opponent that is not valid"))
            }
            Action::Packs { packs } if packs.len() > super::validate::MAX_PACKS => {
                Err(format!("{what} opens too many kinds of packs"))
            }
            _ => Ok(()),
        }
    };
    for p in &f.popups.list {
        if let Some(a) = &p.go {
            action(a, &format!("pop-up \"{}\"", p.title.trim()))?;
        }
    }
    f.hub.check()?;
    f.popups.check()?;
    f.loading.check(color)?;
    let items = |items: &[MenuItem], what: &str| -> Result<(), String> {
        if items.len() > MAX_MENU_ITEMS {
            return Err(format!("{what} can have at most {MAX_MENU_ITEMS} items"));
        }
        for i in items {
            let l = i.label.trim();
            if l.is_empty() {
                return Err(format!("{what}: every item needs a label"));
            }
            text(l, 60, &format!("{what} item label"))?;
            action(&i.action, &format!("{what} item \"{l}\""))?;
        }
        Ok(())
    };
    if let Some(g) = &f.gifts {
        let takes = |b: &Block| {
            let take = GiftPart::Take;
            !b.hidden && matches!(&b.kind, BlockKind::Gifts { part, .. } if *part == take)
        };
        if !g.blocks.iter().any(takes) {
            return Err(
                "the daily gifts page needs its Take button, or players cannot take a gift".into(),
            );
        }
    }
    for s in f.drawn() {
        super::hub::check_scene(&s.scene, &format!("screen \"{}\" background", s.name))?;
        opt_color(
            &s.background_color,
            &format!("screen \"{}\" background color", s.name),
        )?;
        if s.blocks.len() > MAX_BLOCKS {
            return Err(format!(
                "screen \"{}\" can have at most {MAX_BLOCKS} blocks",
                s.name
            ));
        }
        if let Some(b) = &s.backdrop {
            check_backdrop(b, &format!("screen \"{}\" background", s.name), color)?;
        }
        if let Some(tr) = &s.transition {
            check_transition(tr, &format!("screen \"{}\"", s.name))?;
        }
        let mut bids = HashSet::new();
        for b in &s.blocks {
            let what = format!(
                "screen \"{}\", block \"{}\"",
                s.name,
                if b.name.is_empty() { &b.id } else { &b.name }
            );
            if b.id.is_empty() || b.id.len() > 40 || !bids.insert(b.id.as_str()) {
                return Err(format!("{what}: needs a unique id of 1 to 40 characters"));
            }
            text(&b.name, 60, &format!("{what} name"))?;
            area(&b.area, &what)?;
            size(b.opacity, 0.0, 1.0, &format!("{what}: opacity"))?;
            size(b.rotation, -360.0, 360.0, &format!("{what}: rotation"))?;
            if let Some(m) = &b.motion {
                check_block_motion(m, &what)?;
            }
            match &b.kind {
                BlockKind::Image {
                    asset_id,
                    sheet,
                    scatter,
                    ..
                } => {
                    if asset_id.is_empty() {
                        return Err(format!("{what}: choose an image"));
                    }
                    if let Some(s) = sheet {
                        check_sheet(s, &what)?;
                    }
                    if let Some(s) = scatter {
                        check_scatter(s, &what)?;
                    }
                }
                BlockKind::Scenery {
                    color: c,
                    color2,
                    amount,
                    speed,
                    ..
                } => {
                    opt_color(c, &format!("{what} color"))?;
                    opt_color(color2, &format!("{what} second color"))?;
                    size(*amount as f64, 10.0, 300.0, &format!("{what}: amount"))?;
                    size(*speed as f64, 10.0, 300.0, &format!("{what}: speed"))?;
                }
                BlockKind::Text {
                    text: t,
                    size: sz,
                    color: c,
                    ..
                } => {
                    text(t, 2000, &format!("{what} text"))?;
                    size(*sz, 0.5, 50.0, &format!("{what}: text size"))?;
                    opt_color(c, &format!("{what} color"))?;
                }
                BlockKind::Shape {
                    fill,
                    border,
                    radius,
                    ..
                } => {
                    opt_color(fill, &format!("{what} fill"))?;
                    opt_color(border, &format!("{what} outline"))?;
                    size(*radius, 0.0, 50.0, &format!("{what}: corner rounding"))?;
                }
                BlockKind::Button {
                    label,
                    action: a,
                    style: st,
                } => {
                    let l = label.trim();
                    if l.is_empty() {
                        return Err(format!("{what}: the button needs a label"));
                    }
                    text(l, 60, &format!("{what} label"))?;
                    action(a, &what)?;
                    style(st, &what)?;
                }
                BlockKind::Menu {
                    items: it,
                    gap,
                    style: st,
                    ..
                } => {
                    if it.is_empty() {
                        return Err(format!("{what}: the menu needs at least one item"));
                    }
                    items(it, &what)?;
                    size(*gap, 0.0, 20.0, &format!("{what}: space between items"))?;
                    style(st, &what)?;
                }
                BlockKind::Title { color: c } | BlockKind::Profile { color: c } => {
                    opt_color(c, &format!("{what} color"))?;
                }
                BlockKind::Cards { card_ids, .. } => {
                    if card_ids.len() > 20 {
                        return Err(format!("{what}: a showcase can show at most 20 cards"));
                    }
                }
                BlockKind::Collection {} => {}
                BlockKind::Campaign {
                    color: c,
                    size: sz,
                    label,
                    style: st,
                    ..
                } => {
                    opt_color(c, &format!("{what} color"))?;
                    if let Some(sz) = sz {
                        size(*sz, 0.5, 50.0, &format!("{what}: text size"))?;
                    }
                    text(label, 60, &format!("{what} label"))?;
                    style(st, &what)?;
                }
                BlockKind::Gifts {
                    color: c,
                    size: sz,
                    label,
                    style: st,
                    days,
                    ..
                } => {
                    if let Some(sz) = sz {
                        size(*sz, 0.5, 50.0, &format!("{what}: text size"))?;
                    }
                    text(label, 60, &format!("{what} label"))?;
                    style(st, &what)?;
                    if days.columns.is_some_and(|n| !(1..=14).contains(&n)) {
                        return Err(format!("{what}: 1 to 14 days side by side"));
                    }
                    for (c, part) in [
                        (c, "color"),
                        (&days.fill, "box color"),
                        (&days.border, "outline"),
                        (&days.ready_fill, "today's box color"),
                        (&days.ready_border, "today's outline"),
                    ] {
                        opt_color(c, &format!("{what} {part}"))?;
                    }
                    size(
                        days.gap.unwrap_or(0.0),
                        0.0,
                        20.0,
                        &format!("{what}: space between days"),
                    )?;
                    size(
                        days.radius.unwrap_or(0.0),
                        0.0,
                        50.0,
                        &format!("{what}: corner rounding"),
                    )?;
                }
            }
        }
    }
    if let Some(m) = &f.menu {
        items(&m.items, "the menu bar")?;
        opt_color(&m.color, "menu bar color")?;
    }
    size(
        f.collection.card_size,
        80.0,
        400.0,
        "collection card height",
    )?;
    if let Some(b) = &f.collection.binder {
        if !(1..=5).contains(&b.columns) || !(1..=5).contains(&b.rows) {
            return Err("a binder page has 1 to 5 pockets each way".into());
        }
        opt_color(&b.cover_color, "binder cover color")?;
        opt_color(&b.page_color, "binder page color")?;
    }
    let p = &f.profile;
    if p.avatar_asset_ids.len() > MAX_AVATARS {
        return Err(format!("a game can offer at most {MAX_AVATARS} avatars"));
    }
    if p.titles.len() > MAX_TITLES {
        return Err(format!("a game can offer at most {MAX_TITLES} titles"));
    }
    let mut seen = HashSet::new();
    for t in &p.titles {
        let t = t.trim();
        if t.is_empty() {
            return Err("a profile title is empty".into());
        }
        text(t, 40, "a profile title")?;
        if !seen.insert(t.to_lowercase()) {
            return Err(format!("the profile title \"{t}\" is listed twice"));
        }
    }
    if f.table_looks.len() > MAX_TABLE_LOOKS {
        return Err(format!(
            "a game can have at most {MAX_TABLE_LOOKS} extra table looks"
        ));
    }
    let mut lids = HashSet::new();
    for l in &f.table_looks {
        if l.id.is_empty() || l.id.len() > 40 || l.id == "default" || !lids.insert(l.id.as_str()) {
            return Err(format!("table look \"{}\" needs a unique id", l.name));
        }
        let n = l.name.trim();
        if n.is_empty() {
            return Err("every table look needs a name".into());
        }
        text(n, 60, "a table look's name")?;
        check_table(&l.table, &format!("table look \"{n}\""))?;
    }
    Ok(())
}
