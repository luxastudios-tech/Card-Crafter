// What the ready-drawn front end needs from the program around it. Homebrew
// Player answers with the player's own things, the Front End tab's preview
// with pretend ones, so both draw the very same screens.
import type { ReactNode } from "react";
import type { DeckInput, DeckReport, PackOpening, PackPayment, PackStatus } from "../api/types";
import type { CampaignView, ShopView } from "../campaigns/types";
import type { FinishPlan, FinishRequest } from "../decks/FinishDeckDialog";
import type { Redeemed, Unlocked } from "../live/types";
import type { PlayerDeck } from "../player/api";
import type { DeckStyle, ProgressView } from "../progression/goalTypes";
import type { TournamentsState } from "../progression/tournamentTypes";
import type { PlayerStats } from "../progression/types";
import type { StoreView } from "../sales/types";
import type { RunsView } from "../runs/types";

export interface HubData {
  decks: PlayerDeck[];
  /** Decks only the computer opponents have. */
  rivals: PlayerDeck[];
  reports: Record<string, DeckReport>;
  progress: ProgressView | null;
  packs: PackStatus | null;
  /** By shop id. */
  shops: Record<string, ShopView>;
  campaigns: CampaignView[];
  runs: RunsView | null;
  tournaments: TournamentsState | null;
  stats: PlayerStats | null;
  /** A match that is not over yet: on the table, or kept from last time. */
  match: "table" | "saved" | null;
}

/** A match to set up at the table. */
export interface HubMatch {
  mode: "hotseat" | "computer";
  /** "easy", "normal", or a creator-made opponent as `opp:<id>`. */
  computer?: string;
  decks: [string, string];
  /** Player 2's deck when only the opponent has it. */
  rival?: PlayerDeck;
  /** The secondary deck that goes with it. */
  rivalSecond?: PlayerDeck;
  /** Deal at once; else the table's own setup shows first. */
  start: boolean;
}

export interface HubDriver {
  /** Pretend: looking is all it does. */
  preview?: boolean;
  /** Players may build decks of their own. */
  canBuild: boolean;
  load: () => Promise<HubData>;
  /** The table; null: go on with the match that is there. */
  table: (match: HubMatch | null, leave: () => void) => ReactNode;
  endMatch: () => Promise<void>;
  /** Hosting and joining online with this deck; missing where there is no online play. */
  online?: (deck: PlayerDeck | undefined) => ReactNode;
  saveDeck: (input: DeckInput) => Promise<PlayerDeck>;
  /** A main deck and the second deck built with it. */
  saveDeckPair: (primary: DeckInput, secondary: DeckInput) => Promise<[PlayerDeck, PlayerDeck]>;
  deleteDeck: (id: string) => Promise<void>;
  finishDeck: (request: FinishRequest) => Promise<FinishPlan>;
  setDeckStyle: (id: string, style: DeckStyle) => Promise<unknown>;
  buyPacks: (pack: string, count: number) => Promise<unknown>;
  openPack: (pack: string, count: number, pay: PackPayment) => Promise<PackOpening>;
  buyDeck: (deck: string) => Promise<unknown>;
  buyLook: (look: string) => Promise<unknown>;
  buyItem: (shop: string, item: string, deal: boolean) => Promise<ShopView>;
  /** The shop is shown. */
  shopOpens?: () => void;
  takeGift: () => Promise<unknown>;
  redeemCode: (code: string) => Promise<Redeemed>;
  openUnlockPack: (pack: string) => Promise<Unlocked>;
  /** The game's store for real money; missing in the preview. */
  store?: () => Promise<StoreView | null>;
  /** Opens the page where something is sold, by `<shop>/<item>`. */
  openStorePage?: (item: string) => Promise<void>;
  /** Opens the web page of a pop-up, by the pop-up's id. */
  openLink: (popup: string) => Promise<void>;
}
