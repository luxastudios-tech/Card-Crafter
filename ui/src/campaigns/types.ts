// Campaigns (mirrors the core's setup::campaigns and campaign).
import type { Backing } from "../hub/types";
import type { Dates, LimitedDeckRules, LimitedView, PackOpening, Screen } from "../api/types";
import type { DailyDeals, Deal, Feature } from "../live/types";
import type { Money, Price, Reward } from "../progression/goalTypes";
import type { Run } from "../runs/types";

export interface CampaignRules {
  list?: Campaign[];
  shops?: Shop[];
  /** Cards found only in campaigns: never in packs, never crafted. */
  onlyCards?: string[];
  /** Filled in when a published game is installed. */
  battleDecks?: string[];
  runs?: Run[];
}

export interface Campaign {
  id: string;
  name: string;
  description?: string;
  imageAssetId?: string;
  /** What lies under the stops. */
  map: Screen;
  paths?: PathLook;
  stops?: Stop[];
  /** A deck that exists only in this campaign. Missing: players bring their own. */
  ownDeck?: CampaignDeck;
  /** Open only on these days. */
  dates?: Dates;
  /** What the table looks like in its matches; missing: the game's own table. */
  tableBackground?: Backing;
}

export interface CampaignDeck {
  starterDeck?: string;
  cards?: { cardId: string; count: number }[];
  rules?: LimitedDeckRules;
}

export type PathStyle = "solid" | "dashed" | "dotted" | "hidden";
export interface PathLook {
  style: PathStyle;
  color?: string;
  /** Percent of the map's height. */
  width?: number;
}

export interface After {
  stop: string;
  /** Of a choice: only when this option was taken. */
  option?: string;
}

export interface Stop {
  id: string;
  name: string;
  /** The middle, percent of the map. */
  x: number;
  y: number;
  size: number;
  iconAssetId?: string;
  color?: string;
  /** Open once one of these is done. Empty: from the start. */
  after?: After[];
  needsAll?: boolean;
  /** Not on the map until it opens. */
  secret?: boolean;
  does: StopKind;
  rewards?: StopReward[];
  /** Missing: a plain screen. */
  screen?: Screen;
}

export type StopKind =
  | ({ type: "battle" } & Battle)
  | { type: "conversation"; lines: Line[] }
  | { type: "reward"; pick?: number }
  | { type: "shop"; shop: string }
  | { type: "choice"; options: ChoiceOption[] };
export type StopType = StopKind["type"];

export interface Battle {
  opponent?: string;
  easy?: boolean;
  deck: string;
  /** A saved scenario whose board the battle starts from. */
  scenario?: string;
  playerDeck?: string;
  first?: "player" | "opponent";
  retry?: Price;
  everyWin?: Price[];
  /** What the table looks like in its matches; missing: the game's own table. */
  tableBackground?: Backing;
}

export interface Line {
  speaker?: string;
  text: string;
  portraitAssetId?: string;
  right?: boolean;
}

export interface ChoiceOption {
  id: string;
  label: string;
  text?: string;
}

export interface StopReward {
  reward: Reward;
  /** A card that stays in the campaign. */
  stays?: boolean;
}

export interface Shop {
  id: string;
  name: string;
  /** A campaign shop: open only at this campaign's shop stops. */
  campaign?: string;
  items?: ShopItem[];
  /** Missing: everything stands on one page. */
  tabs?: ShopTab[];
  /** Things next to each other; missing: as many as fit. */
  columns?: number;
  screen?: Screen;
  /** Banners at the top (the game's own shops only). */
  featured?: Feature[];
  daily?: DailyDeals;
}

export interface ShopTab {
  id: string;
  label: string;
  shows: TabShows;
}

/** An empty list of packs or decks shows all that players can get. */
export type TabShows = { type: "items" } | { type: "packs"; packs?: string[] } | { type: "decks"; decks?: string[] } | { type: "collection" };
export type TabKind = TabShows["type"];

/** A price in real money, in the currency's smallest unit. */
export interface Paid {
  amount: number;
  currency: string;
  /** Where just this is sold; missing: the store's page. */
  page?: string;
}

export interface ShopItem {
  id: string;
  sells: Reward;
  price: Price;
  /** Sold for real money, with a code, instead of for `price`. */
  paid?: Paid;
  limit?: number;
  stays?: boolean;
  /** The items tab it stands in; missing or gone: the first one. */
  tab?: string;
  /** A word on its corner, such as "New". */
  badge?: string;
  /** On sale only on these days. */
  dates?: Dates;
  /** A bundle: more of what the price buys. */
  with?: Reward[];
  /** Premade decks that come with it. */
  decks?: string[];
  /** Its own name and picture; missing: those of what it sells. */
  name?: string;
  imageAssetId?: string;
  /** When `limit` starts again; missing: never. */
  limitEvery?: "never" | "day" | "week";
}

export type CampaignPart = "conversation" | "choices" | "rewards" | "goods" | "money" | "continue" | "name";

// ---------------------------------------------------------------- playing

/** Kept by the core; the studio's test only hands it back. */
export interface Journey {
  startedAt?: string;
  done?: Record<string, number>;
  choices?: Record<string, string>;
  fight?: { stop: string; seed: string };
  lost?: string[];
  bought?: Record<string, number>;
  given?: string[];
  deck?: unknown;
  packs?: Record<string, number>;
}

export type Step =
  | { type: "finish"; stop: string; picks?: number[] }
  | { type: "choose"; stop: string; option: string }
  | { type: "buy"; stop: string; item: string }
  | { type: "deck"; cards: { cardId: string; count: number }[]; leader: string | null; auto?: boolean }
  | { type: "restart" };

export type StopState = "hidden" | "locked" | "open" | "done";
export interface StopView {
  id: string;
  state: StopState;
  payAgain?: boolean;
  chosen?: string;
  /** The format a battle is played in, unless it is the main one. */
  format?: string;
}

export interface CampaignView {
  id: string;
  started: boolean;
  finished: boolean;
  stops: StopView[];
  fighting?: string;
  /** "shop/item" -> times bought. */
  bought: Record<string, number>;
  deck?: LimitedView;
  money: Money[];
  /** Packs the campaign gave that are still closed, by pack id. */
  packs?: Record<string, number>;
}

/** Packs opened inside a campaign. */
export interface Opened {
  opening: PackOpening;
  view: CampaignView;
  /** The studio's test only. */
  journey?: Journey;
}

export interface Stepped {
  view: CampaignView;
  got: Reward[];
}

export interface Tested extends Stepped {
  journey: Journey;
}

export interface ShopView {
  bought: Record<string, number>;
  money: Money[];
  got: Reward[];
  gotDecks?: string[];
  /** Names of the decks in its bundles, by id. */
  decks?: Record<string, string>;
  /** Today's. */
  deals?: Deal[];
}
