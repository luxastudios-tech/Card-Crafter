// What players of a published game collect and earn (mirrors the core's
// setup::progression, crafting and stats).
import type { PackStatus, TestCollection } from "../api/types";

/** A promise a pack keeps: so many cards of these rarities, in every pack or in one of every so many. */
export interface PullGuarantee {
  id: string;
  rarityIds: string[];
  /** Cards of those rarities, 1 or more. */
  count: number;
  /** 1: every pack. More: at least one pack in every so many. */
  every: number;
}

export interface GuaranteeStatus {
  packId: string;
  guaranteeId: string;
  since: number;
  /** It comes true within this many more packs. */
  within: number;
}

/** Missing: the card cannot be broken down, or cannot be made. */
export interface CraftValue {
  gives?: number;
  costs?: number;
}

export interface CraftRules {
  enabled: boolean;
  /** What the material is called. */
  name: string;
  icon?: string;
  /** Copies a player still needs can be broken down too. */
  anyCopy?: boolean;
  /** What a foil copy gives, in percent of a normal one. */
  foilPercent: number;
  rarities?: Record<string, CraftValue>;
  /** Cards without a rarity, and rarities not listed. */
  other: CraftValue;
}

export interface CraftOption {
  cardId: string;
  gives: number | null;
  foilGives: number | null;
  costs: number | null;
  /** Normal copies that can be broken down now. */
  spare: number;
  spareFoils?: Record<string, number>;
  makeable: boolean;
}

export interface CraftStatus {
  name: string;
  icon?: string;
  dust: number;
  cards: CraftOption[];
}

export type CraftAction = { type: "breakDown"; items: { cardId: string; foil?: string; count: number }[] } | { type: "allSpares" } | { type: "make"; cardId: string };

export interface CraftOutcome {
  gained: number;
  spent: number;
  status: PackStatus;
  /** Pack test only: the pretend collection afterwards. */
  collection?: TestCollection;
}

export type Outcome = "won" | "lost" | "drawn";

export interface Tally {
  won: number;
  lost: number;
  drawn: number;
}

export interface CardUse {
  played: number;
  matches: number;
  won: number;
}

export interface PlayerStats {
  total: Tally;
  first: Tally;
  second: Tally;
  streak: number;
  bestStreak: number;
  turns: number;
  damage: number;
  decks: Record<string, Tally & { name: string }>;
  opponents: Record<string, Tally & { name: string }>;
  /** By card id. */
  cards: Record<string, CardUse>;
  /** The newest first. */
  recent: { at: string; outcome: Outcome; deck: string; opponent: string; turns: number }[];
}

/** The creator's words about one version. */
export interface VersionNotes {
  version: string;
  at: string;
  text: string;
}

export interface FactChange {
  label: string;
  /** As players read them; both empty when words cannot show it. */
  before: string;
  after: string;
  abilitiesBefore?: unknown;
  abilitiesAfter?: unknown;
}

export interface CardChange {
  card: string;
  changes: FactChange[];
}

/** How a game's cards differ between two versions, by card id. */
export interface CardChanges {
  added?: string[];
  changed?: CardChange[];
  /** Names: the cards are gone. */
  removed?: string[];
}

/** One update a player installed. */
export interface VersionChanges {
  version: string;
  from: string;
  at: string;
  notes?: VersionNotes[];
  cards: CardChanges;
}

export interface ChangesView {
  /** Newest first. */
  versions: VersionChanges[];
  /** The newest was not looked at yet. */
  unseen: boolean;
}
