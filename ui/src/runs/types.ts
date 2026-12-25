// Runs (mirrors the core's setup::runs and run).
import type { Backing } from "../hub/types";
import type { Screen } from "../api/types";
import type { Handicap } from "../opponents/model";
import type { DeckStyle, Money, Reward } from "../progression/goalTypes";

export interface Run {
  id: string;
  name: string;
  description?: string;
  imageAssetId?: string;
  /** What lies behind the run's own panels. */
  screen?: Screen;
  /** Decks to start with; the player picks one. */
  starters?: string[];
  /** Wins it takes to finish. */
  fights: number;
  foes?: Foe[];
  first?: "player" | "opponent";
  cards?: OfferCard[];
  /** How many cards to choose from after a win. */
  cardOffers: number;
  upgrades?: Upgrade[];
  upgradeOffers: number;
  /** Missing: yes. */
  canRemove?: boolean;
  minCards: number;
  carry?: Carry;
  prizes?: RunPrize[];
  /** What the table looks like in its matches; missing: the game's own table. */
  tableBackground?: Backing;
}

export interface Foe {
  name?: string;
  opponent?: string;
  easy?: boolean;
  deck: string;
  /** A saved scenario whose board the fight starts from. */
  scenario?: string;
  /** The fights it can turn up in, counted from 1. */
  from?: number;
  to?: number;
  boss?: boolean;
}

export interface OfferCard {
  cardId: string;
  weight?: number;
  /** Only after this many wins. */
  from?: number;
}

export interface Upgrade {
  id: string;
  name: string;
  text?: string;
  iconAssetId?: string;
  /** A card whose abilities work all match long without being played. */
  cardId?: string;
  bonus?: Handicap;
  weight?: number;
  limit?: number;
  from?: number;
}

export interface Carry {
  resource: string;
  /** Percent of what is missing. */
  afterWin: number;
  restEvery: number;
  rest: number;
}

export interface RunPrize {
  wins: number;
  rewards: Reward[];
}

// ---------------------------------------------------------------- playing

export interface CardCount {
  cardId: string;
  count: number;
}

export interface Offer {
  cards: string[];
  upgrades: string[];
  healed?: number;
  rested?: boolean;
}

/** Kept by the core; the studio's test only hands it back. */
export interface Current {
  run: string;
  wins: number;
  fight?: string;
  style?: DeckStyle;
}

export interface RunResult {
  run: string;
  name: string;
  wins: number;
  fights: number;
  at: string;
}

export type RunStep =
  | { type: "start"; starter: number }
  | { type: "takeCard"; cardId: string }
  | { type: "takeUpgrade"; upgrade: string }
  | { type: "removeCard"; cardId: string }
  | { type: "skip" }
  | { type: "giveUp" };

export interface CurrentView {
  run: string;
  wins: number;
  deck: CardCount[];
  leader: string | null;
  upgrades: string[];
  /** `left` is missing before the first win: all of it. */
  kept: { resource: string; left: number | null; full: number } | null;
  foe: string;
  boss: boolean;
  offer: Offer | null;
  canRemove: boolean;
  fighting: boolean;
}

export interface RunState {
  current: CurrentView | null;
  ended: RunResult | null;
  got: Reward[];
}

export interface TestedRun extends RunState {
  run: Current | null;
}

export interface RunsView extends RunState {
  results: RunResult[];
  /** Run id -> most fights won. */
  best: Record<string, number>;
  money: Money[];
  /** The decks runs start with. */
  starters: { id: string; name: string; description?: string; cards: CardCount[] }[];
}
