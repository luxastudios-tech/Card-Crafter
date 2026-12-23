//! Movement in the game's front end: screen transitions, moving backgrounds,
//! animated blocks and buttons, sprite sheets and built-in scenery. Pure
//! presentation data, part of `rules.frontEnd`; every part is optional, and
//! nothing moves for players who turn animations off.

use serde::{Deserialize, Serialize};

/// Particles drawn over one background.
pub const MAX_PARTICLES: u32 = 200;
/// Copies of one image a scatter may draw.
pub const MAX_COPIES: u32 = 100;
/// Columns or rows of a sprite sheet.
pub const MAX_SHEET_SIDE: u32 = 32;

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// A plain enum of named choices, the first being "none".
macro_rules! choices {
    ($(#[$m:meta])* $name:ident { $first:ident, $($(#[$d:meta])* $rest:ident),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum $name { #[default] $first, $($(#[$d])* $rest),+ }
    };
}

choices!(
    /// How one screen gives way to the next. Going back plays it in reverse.
    TransitionKind {
        None,
        Fade,
        Slide,
        SlideUp,
        Zoom,
        Wipe,
    }
);
choices!(
    /// How a background picture moves.
    BackdropMotion {
        None,
        /// Slowly closer and back.
        Zoom,
        /// Slowly from side to side.
        Pan,
        /// Slowly up and down.
        Rise,
        /// Runs by without end, right to left.
        ScrollLeft,
        /// Runs by without end, left to right.
        ScrollRight,
    }
);
choices!(
    /// How a block appears when its screen opens.
    EnterKind {
        None,
        Fade,
        FromLeft,
        FromRight,
        FromTop,
        FromBottom,
        Zoom,
        Pop,
        Flip,
    }
);
choices!(
    /// How a block keeps moving.
    LoopKind {
        None,
        /// Tilts to and fro around its anchor, like grass in the wind.
        Sway,
        Float,
        Drift,
        Pulse,
        Spin,
        Flicker,
        Shake,
    }
);
choices!(
    /// What a button does while it is pointed at.
    HoverMotion {
        None,
        Grow,
        Lift,
        Glow,
        Wiggle,
        Pulse,
        Shine,
    }
);
choices!(
    /// What a button does when it is pressed.
    PressMotion {
        None,
        Shrink,
        Sink,
        Bounce,
        Flash,
    }
);

/// The point a looping block moves around.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Anchor {
    #[default]
    Center,
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Transition {
    pub kind: TransitionKind,
    /// 50 to 3000.
    pub ms: u32,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            kind: TransitionKind::None,
            ms: 350,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParticleKind {
    Snow,
    Rain,
    Embers,
    Leaves,
    Petals,
    Fireflies,
    Bubbles,
    Stars,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Particles {
    pub kind: ParticleKind,
    /// 1 to 200.
    #[serde(default = "particle_count")]
    pub count: u32,
    /// Size and speed against the usual, in percent (10 to 500).
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub size: u32,
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub speed: u32,
    /// Missing: the kind's own color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A picture drawn instead of the kind's own shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
}

/// Movement behind a screen's blocks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Backdrop {
    #[serde(skip_serializing_if = "is_default")]
    pub motion: BackdropMotion,
    /// Seconds for one round, 2 to 300.
    pub seconds: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub particles: Option<Particles>,
}

impl Default for Backdrop {
    fn default() -> Self {
        Self {
            motion: BackdropMotion::None,
            seconds: 40.0,
            particles: None,
        }
    }
}

impl Backdrop {
    pub fn asset(&self) -> Option<&str> {
        self.particles.as_ref()?.asset_id.as_deref()
    }
}

/// How a block appears and keeps moving.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct BlockMotion {
    #[serde(skip_serializing_if = "is_default")]
    pub enter: EnterKind,
    /// Milliseconds the block waits before it appears, 0 to 20000.
    #[serde(skip_serializing_if = "is_default")]
    pub enter_delay: u32,
    /// Milliseconds the entrance takes, 50 to 10000.
    #[serde(skip_serializing_if = "is_enter_ms")]
    pub enter_ms: u32,
    #[serde(rename = "loop", skip_serializing_if = "is_default")]
    pub repeat: LoopKind,
    /// Seconds for one round, 0.1 to 120.
    #[serde(skip_serializing_if = "is_loop_seconds")]
    pub loop_seconds: f64,
    /// How far it moves, against the usual, in percent (1 to 1000).
    #[serde(skip_serializing_if = "is_hundred")]
    pub loop_amount: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
}

impl Default for BlockMotion {
    fn default() -> Self {
        Self {
            enter: EnterKind::None,
            enter_delay: 0,
            enter_ms: 500,
            repeat: LoopKind::None,
            loop_seconds: 4.0,
            loop_amount: 100,
            anchor: None,
        }
    }
}

/// An image that holds the frames of an animation in a grid, read left to
/// right and top to bottom.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpriteSheet {
    pub columns: u32,
    #[serde(default = "one")]
    pub rows: u32,
    /// Frames used; missing: every cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<u32>,
    /// Frames a second, 0.5 to 60.
    #[serde(default = "twelve")]
    pub fps: f64,
}

/// Copies of an image spread over its box, each moving at its own moment.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scatter {
    /// 2 to 100.
    pub count: u32,
    /// Width of one copy, percent of the box (1 to 100).
    #[serde(default = "copy_width")]
    pub width: f64,
    /// How much sizes differ, percent (0 to 90).
    #[serde(default)]
    pub vary: u32,
    /// Spread over the whole box instead of along its bottom edge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub anywhere: bool,
    /// Turn about half of the copies around.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirror: bool,
}

/// Animated scenery Homebrew draws itself, so no picture is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SceneryKind {
    Grass,
    Trees,
    Clouds,
    Water,
    Fire,
    Fog,
}

fn one() -> u32 {
    1
}
fn twelve() -> f64 {
    12.0
}
fn copy_width() -> f64 {
    12.0
}
fn hundred() -> u32 {
    100
}
fn particle_count() -> u32 {
    40
}
pub(crate) fn is_hundred(v: &u32) -> bool {
    *v == 100
}
fn is_enter_ms(v: &u32) -> bool {
    *v == 500
}
fn is_loop_seconds(v: &f64) -> bool {
    *v == 4.0
}

// ---------------------------------------------------------------- checks

type Checked = Result<(), String>;

fn within(v: f64, lo: f64, hi: f64, what: &str) -> Checked {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{what} must be {lo} to {hi}"))
    }
}

pub fn check_transition(t: &Transition, what: &str) -> Checked {
    within(
        t.ms as f64,
        50.0,
        3000.0,
        &format!("{what}: the time a screen change takes (milliseconds)"),
    )
}

pub fn check_backdrop(b: &Backdrop, what: &str, color: &dyn Fn(&str, &str) -> Checked) -> Checked {
    within(
        b.seconds,
        2.0,
        300.0,
        &format!("{what}: seconds for one round"),
    )?;
    if let Some(p) = &b.particles {
        within(
            p.count as f64,
            1.0,
            MAX_PARTICLES as f64,
            &format!("{what}: particles"),
        )?;
        within(
            p.size as f64,
            10.0,
            500.0,
            &format!("{what}: particle size"),
        )?;
        within(
            p.speed as f64,
            10.0,
            500.0,
            &format!("{what}: particle speed"),
        )?;
        if let Some(c) = &p.color {
            color(c, &format!("{what}: particle color"))?;
        }
    }
    Ok(())
}

pub fn check_block_motion(m: &BlockMotion, what: &str) -> Checked {
    within(
        m.enter_delay as f64,
        0.0,
        20000.0,
        &format!("{what}: wait before it appears"),
    )?;
    within(
        m.enter_ms as f64,
        50.0,
        10000.0,
        &format!("{what}: entrance time"),
    )?;
    within(
        m.loop_seconds,
        0.1,
        120.0,
        &format!("{what}: seconds for one round"),
    )?;
    within(
        m.loop_amount as f64,
        1.0,
        1000.0,
        &format!("{what}: how far it moves"),
    )
}

pub fn check_sheet(s: &SpriteSheet, what: &str) -> Checked {
    let side = MAX_SHEET_SIDE as f64;
    within(s.columns as f64, 1.0, side, &format!("{what}: columns"))?;
    within(s.rows as f64, 1.0, side, &format!("{what}: rows"))?;
    if let Some(n) = s.frames {
        within(
            n as f64,
            1.0,
            (s.columns * s.rows) as f64,
            &format!("{what}: frames"),
        )?;
    }
    within(s.fps, 0.5, 60.0, &format!("{what}: frames a second"))
}

pub fn check_scatter(s: &Scatter, what: &str) -> Checked {
    within(
        s.count as f64,
        2.0,
        MAX_COPIES as f64,
        &format!("{what}: copies"),
    )?;
    within(s.width, 1.0, 100.0, &format!("{what}: width of a copy"))?;
    within(
        s.vary as f64,
        0.0,
        90.0,
        &format!("{what}: size difference"),
    )
}
