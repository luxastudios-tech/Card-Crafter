import { call } from "../api/client";
import type { ProjectView } from "../api/types";

/** The ready-made parts of a game, as the core names them (setup/ready.rs). */
export type Part = "packs" | "rewards" | "shop" | "campaign" | "modes" | "events" | "frontEnd";

/** A place in the game whose deck or card is gone. */
export interface Spot {
  part: Part;
  place: string;
  needs: "deck" | "card";
}

export interface ReadyStatus {
  missing: Part[];
  /** The game was not asked yet whether it wants the parts. */
  offer: boolean;
  spots: Spot[];
  /** Card packs are there but turned off, so a shop has nothing to sell. */
  packsOff: boolean;
  cards: number;
  decks: number;
}

export interface ReadyAdded {
  parts: Part[];
  /** Added, but the game's own front end has no button for them. */
  noButton: Part[];
}

export const readyApi = {
  status: () => call<ReadyStatus>("ready_status"),
  add: (parts: Part[]) => call<ReadyAdded>("ready_add", { parts }),
  dismiss: () => call<void>("ready_dismiss"),
  fill: () => call<Spot[]>("ready_fill"),
  create: (name: string, description: string) => call<ProjectView>("create_demo_game", { name, description }),
  firstGame: () => call<boolean>("first_launch_game"),
};

export const PARTS: { id: Part; name: string; about: string; path: string }[] = [
  { id: "frontEnd", name: "Front end", about: "A home screen, a menu and a look for your game.", path: "/front-end" },
  { id: "packs", name: "Card packs", about: "A booster, a premium pack and one only campaigns give. Players start with your first two decks and unlock the other cards.", path: "/packs" },
  { id: "shop", name: "Shop", about: "Tabs for packs, cards, decks and looks, with daily deals.", path: "/shop" },
  { id: "rewards", name: "Rewards", about: "Achievements, daily and weekly quests, sleeves, deck boxes and playmats.", path: "/rewards" },
  { id: "campaign", name: "Campaign", about: "A map of twelve stops with fights, a fork, a market and a final boss.", path: "/campaigns" },
  { id: "modes", name: "Runs and tournaments", about: "Five fights in a row with a growing deck, and a cup for eight players.", path: "/campaigns" },
  { id: "events", name: "Events and gifts", about: "A winter fair, daily gifts and a path of prizes.", path: "/rewards" },
];

export const partName = (id: Part) => PARTS.find((p) => p.id === id)?.name ?? id;

const CHOICE = "cardforge.readyMade";

/** The last choice in the New project dialog; on until someone turns it off. */
export const readyChoice = {
  get: () => {
    try {
      return localStorage.getItem(CHOICE) !== "off";
    } catch {
      return true;
    }
  },
  set: (on: boolean) => {
    try {
      localStorage.setItem(CHOICE, on ? "on" : "off");
    } catch {
      // Only a convenience.
    }
  },
};
