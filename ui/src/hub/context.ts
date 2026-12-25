// What every screen of the ready-drawn front end can use.
import { createContext, useContext } from "react";
import type { Card, FrontAction, FrontEnd, PlayerProfile, SetupSnapshot } from "../api/types";
import type { HubData, HubDriver, HubMatch } from "./driver";
import type { Good } from "./goods";
import type { HubTab } from "./types";

/** The height of the header, in the design's pixels. */
export const HUB_HEAD = 92;

/** Where in a tab to begin. */
export interface HubPlace {
  /** The part of the tab: a shelf of the shop, a pack, an event … */
  at?: string;
  /** A deck to begin with. */
  deck?: string;
}

export interface Hub {
  front: FrontEnd;
  snap: SetupSnapshot;
  cards: Map<string, Card>;
  gameName: string;
  gameKey: string;
  data: HubData;
  driver: HubDriver;
  profile: PlayerProfile | null;
  saveProfile: (p: PlayerProfile) => Promise<void>;
  goods: Good[];
  /** The place of a card among the game's rarities, the last one highest. */
  rank: (c: Card) => number;
  tabs: HubTab[];
  go: (tab: HubTab, place?: HubPlace) => void;
  /** Any action a creator can put on a button. */
  run: (a: FrontAction) => void;
  /** A page of its own, even where a tab shows the same thing. */
  open: (a: FrontAction, at?: string) => void;
  /** Which one the open page was asked for: a tournament. */
  pageAt?: string;
  /** From a page to the tab it was opened from. */
  back: () => void;
  /** The whole window in the design's pixels, and how much they are scaled. */
  stage: { width: number; height: number; scale: number };
  play: (m: HubMatch | null) => void;
  say: (text: string) => void;
  /** Asks first, then buys. */
  buy: (g: Good, count?: number) => void;
  /** Does something for the player, says what went wrong, and shows what changed. False: it did not work. */
  act: (f: () => Promise<unknown>, done?: string) => Promise<boolean>;
  busy: boolean;
  zoom: (c: Card | null) => void;
}

export const HubContext = createContext<Hub | null>(null);
export function useHub(): Hub {
  const h = useContext(HubContext);
  if (!h) throw new Error("outside the front end");
  return h;
}
