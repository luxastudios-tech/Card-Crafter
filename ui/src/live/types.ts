// Events, login gifts, reward tracks, banners and daily deals (mirrors the
// core's setup::live, setup::campaigns, live and deals).
import type { Backing } from "../hub/types";
import type { Dates, PackLook } from "../api/types";
import type { Exchange, Goal, GoalView, ProgressView, Reward } from "../progression/goalTypes";

export interface LiveRules {
  events?: LiveEvent[];
  login?: LoginRules;
  tracks?: Track[];
  codes?: BonusCode[];
  unlockPacks?: UnlockPack[];
}

/** A word that gives something, once for each player. */
export interface BonusCode {
  id: string;
  /** Capitals, spaces and dashes make no difference. */
  code?: string;
  /** In a published game, in place of `code`. */
  digest?: string;
  /** Shown to the player who used it. */
  message?: string;
  dates?: Dates;
  /** Switched off for now. */
  off?: boolean;
  rewards?: Reward[];
}

/** A pack of rewards: what is always in it, and what may be. */
export interface UnlockPack {
  id: string;
  name: string;
  description?: string;
  look: PackLook;
  rewards?: Reward[];
  /** How many of `chances` come on top, each at most once a pack. */
  draws?: number;
  chances?: Chance[];
}
export interface Chance {
  /** How likely it is, next to the others. */
  weight: number;
  reward: Reward;
}

/** What the player got. */
export interface Redeemed {
  message: string;
  rewards: Reward[];
  progress: ProgressView;
}
export interface Unlocked {
  packId: string;
  rewards: Reward[];
  progress: ProgressView;
}

/** What it lists gets its days whenever the rules are saved. */
export interface LiveEvent {
  id: string;
  name: string;
  description?: string;
  dates: Dates;
  /** Players are told so many days ahead. */
  announce?: number;
  banner: Banner;
  /** Shops with the banner. */
  shops?: string[];
  currencies?: string[];
  /** Missing: what is left is gone. */
  leftover?: Leftover;
  /** `shop id/item id`. */
  items?: string[];
  packs?: string[];
  decks?: string[];
  campaigns?: string[];
  tracks?: string[];
  quests?: Goal[];
  /** What the table looks like in its matches; missing: the game's own table. */
  tableBackground?: Backing;
}

export type Leftover = { type: "expire" } | { type: "keep" } | { type: "convert"; into: Exchange };

export interface Banner {
  title?: string;
  text?: string;
  imageAssetId?: string;
  /** Missing: the theme's highlight. */
  color?: string;
}

/** A banner at the top of one shop. */
export interface Feature {
  id: string;
  banner: Banner;
  dates?: Dates;
  /** One of the shop's items, or the tab a click opens. */
  item?: string;
  tab?: string;
}

export interface DailyDeals {
  title?: string;
  /** How many a day. */
  slots: number;
  picks?: DailyPick[];
}
export interface DailyPick {
  item: string;
  /** Percent. */
  off: number;
  /** Sold only as a deal. */
  only?: boolean;
}
export interface Deal {
  item: string;
  off: number;
  price: number;
  taken: boolean;
}

export interface LoginRules {
  enabled: boolean;
  name?: string;
  days?: { rewards?: Reward[] }[];
  again?: boolean;
  /** Missing a day goes back to the first gift. */
  inARow?: boolean;
}

/** The living parts of a daily gifts page the creator designed. */
export type GiftPart = "name" | "days" | "note" | "take";
/** The boxes of its calendar. Unset colors follow the theme. */
export interface GiftDays {
  /** Side by side, 1 to 14; missing: 7. */
  columns?: number;
  /** Percent of the screen's height, like `radius`. */
  gap?: number;
  radius?: number;
  fill?: string;
  border?: string;
  /** The day whose gift can be taken now. */
  readyFill?: string;
  readyBorder?: string;
  /** Behind the gift in every box. */
  imageAssetId?: string;
  /** Only the pictures of the gifts. */
  noWords?: boolean;
}

export interface Track {
  id: string;
  name: string;
  description?: string;
  /** A season. */
  dates?: Dates;
  perWin: number;
  perLoss: number;
  perMatch: number;
  perQuest: number;
  minTurns: number;
  steps?: TrackStep[];
}
export interface TrackStep {
  id: string;
  points: number;
  rewards?: Reward[];
}

// ------------------------------------------------------------- the player's

export interface LiveView {
  /** On, or announced. `dates`: this time's. */
  events: { id: string; on: boolean; dates: Dates; quests: GoalView[] }[];
  tracks: { id: string; dates: Dates; points: number; given: string[] }[];
  login?: { taken: number; ready: boolean };
}
