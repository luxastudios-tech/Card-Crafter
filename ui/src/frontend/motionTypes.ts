// Movement in the front end (mirrors the core's setup::motion).

export type TransitionKind = "none" | "fade" | "slide" | "slideUp" | "zoom" | "wipe";

export interface Transition {
  kind: TransitionKind;
  /** 50 to 3000. */
  ms: number;
}

export type BackdropMotion = "none" | "zoom" | "pan" | "rise" | "scrollLeft" | "scrollRight";
export type ParticleKind = "snow" | "rain" | "embers" | "leaves" | "petals" | "fireflies" | "bubbles" | "stars";

export interface Particles {
  kind: ParticleKind;
  /** 1 to 200. */
  count: number;
  /** Percent of the usual, 10 to 500. */
  size?: number;
  speed?: number;
  color?: string;
  /** A picture drawn instead of the kind's own shape. */
  assetId?: string;
}

export interface Backdrop {
  motion?: BackdropMotion;
  /** For one round, 2 to 300. */
  seconds: number;
  particles?: Particles;
}

export type EnterKind = "none" | "fade" | "fromLeft" | "fromRight" | "fromTop" | "fromBottom" | "zoom" | "pop" | "flip";
export type LoopKind = "none" | "sway" | "float" | "drift" | "pulse" | "spin" | "flicker" | "shake";
export type Anchor = "center" | "top" | "bottom" | "left" | "right";

export interface BlockMotion {
  enter?: EnterKind;
  /** Milliseconds. */
  enterDelay?: number;
  /** Milliseconds; missing: 500. */
  enterMs?: number;
  loop?: LoopKind;
  /** Missing: 4. */
  loopSeconds?: number;
  /** Percent of the usual; missing: 100. */
  loopAmount?: number;
  /** Missing: the bottom for a sway, else the center. */
  anchor?: Anchor;
}

export interface SpriteSheet {
  columns: number;
  rows: number;
  /** Missing: every cell. */
  frames?: number;
  fps: number;
}

export interface Scatter {
  /** 2 to 100. */
  count: number;
  /** Width of one copy, percent of the box. */
  width: number;
  /** How much sizes differ, percent. */
  vary: number;
  anywhere?: boolean;
  mirror?: boolean;
}

export type SceneryKind = "grass" | "trees" | "clouds" | "water" | "fire" | "fog";
export type HoverMotion = "none" | "grow" | "lift" | "glow" | "wiggle" | "pulse" | "shine";
export type PressMotion = "none" | "shrink" | "sink" | "bounce" | "flash";
