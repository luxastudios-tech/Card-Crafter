// More currencies, looks, achievements and quests (mirrors the core's
// setup::goals and progress).
import type { Currency, Dates } from "../api/types";
import type { LiveView } from "../live/types";
import type { TournamentRules } from "./tournamentTypes";

export interface GameCurrency {
  id: string;
  currency: Currency;
  /** An event's currency: the days on which matches pay it. */
  dates?: Dates;
  /** What is left is gone after the last day. */
  expires?: boolean;
  /** Or turns into this. */
  converts?: Exchange;
}

/** Every full `per` of a currency becomes `gives` of `to` (missing: the shop's). */
export interface Exchange {
  to?: string;
  per: number;
  gives: number;
}

/** `currency`: a GameCurrency id; missing or empty: the shop's. */
export interface Price {
  currency?: string;
  amount: number;
}

export type Reward =
  | { type: "currency"; currency?: string; amount: number }
  | { type: "points"; amount: number }
  | { type: "packs"; packId: string; count: number }
  | { type: "card"; cardId: string; count: number }
  | { type: "title"; title: string }
  | { type: "look"; lookId: string }
  /** `name` and `coverCardId` are written down whenever the rules are saved. */
  | { type: "deck"; deckId: string; name?: string; coverCardId?: string }
  | { type: "unlockPack"; packId: string; count: number };

export type LookKind = "avatar" | "outline" | "deckBox" | "sleeve" | "cardBack" | "playmat" | "table";

export type OutlineShape = "metal" | "solid" | "double" | "beads" | "rope" | "rays" | "flames" | "laurel" | "gems";

/** How an outline is drawn. Sizes are percent of the avatar's width. */
export interface Outline {
  shape: OutlineShape;
  color2: string;
  width: number;
  /** With a picture: how large it is drawn over the avatar. */
  scale: number;
  glow: boolean;
  motion: "none" | "spin" | "pulse";
}

export interface Look {
  id: string;
  name: string;
  description?: string;
  kind: LookKind;
  assetId?: string;
  /** The box's or the outline's color, or the sleeve's edge. */
  color: string;
  /** `outline`: how it is drawn; what is missing is standard. */
  outline?: Partial<Outline>;
  /** `table`: the table design it unlocks. */
  tableLookId?: string;
  /** Everyone has it from the start. */
  free?: boolean;
  /** Players can buy it; missing: only rewards give it. */
  price?: Price;
}

/** How a deck looks at the table, by look id. */
export interface DeckStyle {
  box?: string;
  sleeve?: string;
  back?: string;
  mat?: string;
}

export type GoalKind = "win" | "play" | "streak" | "playCards" | "damage" | "openPacks" | "collect" | "craft";

export interface CardPick {
  elementIds?: string[];
  cardTypeIds?: string[];
  rarityIds?: string[];
  setIds?: string[];
  cardIds?: string[];
}

export interface Goal {
  id: string;
  name: string;
  description?: string;
  iconAssetId?: string;
  kind: GoalKind;
  /** 0 (collect only): every card that fits. */
  count: number;
  cards?: CardPick;
  deck?: CardPick;
  opponentId?: string;
  computerOnly?: boolean;
  maxTurns?: number;
  oneMatch?: boolean;
  rewards?: Reward[];
  secret?: boolean;
}

export interface QuestRules {
  enabled: boolean;
  perDay: number;
  perWeek: number;
  daily?: Goal[];
  weekly?: Goal[];
}

export interface ProgressionRules {
  currencies?: GameCurrency[];
  looks?: Look[];
  /** Premade decks' looks, by deck id. */
  deckStyles?: Record<string, DeckStyle>;
  achievements?: Goal[];
  quests?: QuestRules;
  tournaments?: TournamentRules[];
}

export interface Money {
  id: string;
  name: string;
  icon: string;
  amount: number;
  /** The last day of its event. */
  until?: string;
  /** Its event is not on and the player has none. */
  closed?: boolean;
}

export interface GoalView {
  id: string;
  n: number;
  target: number;
  done?: string;
}

export interface ProgressView {
  money: Money[];
  looks: string[];
  titles: string[];
  packs: Record<string, number>;
  /** Unlock Packs waiting to be opened, by id. */
  unlocks?: Record<string, number>;
  achievements: GoalView[];
  daily: GoalView[];
  weekly: GoalView[];
  /** Games with events, login gifts or reward tracks. */
  live?: LiveView;
}

export interface News {
  kind: "match" | "achievement" | "quest" | "tournament" | "campaign" | "run" | "event" | "track" | "gift" | "leftover";
  name: string;
  rewards: Reward[];
}
