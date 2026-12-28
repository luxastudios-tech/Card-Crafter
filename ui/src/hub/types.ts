// The ready-drawn front end ("Realms") and its pop-ups. Mirrors `setup::hub`
// in the core. See docs/front-end.md.
import type { FrontAction } from "../api/types";
import type { Dates } from "../api/types";

export type HubTab = "home" | "play" | "shop" | "decks" | "packs" | "events" | "profile";

/** A picture behind something: the creator's own, or one Homebrew brings. */
export interface Backing {
  scene?: string;
  imageAssetId?: string | null;
}

export interface Hub {
  enabled?: boolean;
  /** One of `HUB_STYLES`; missing: the first look of these screens. */
  style?: string;
  backgrounds?: Partial<Record<HubTab, Backing>>;
  /** Tabs players do not see. */
  hidden?: HubTab[];
}

export type PopupKind = "set" | "video" | "campaign" | "event" | "custom";
export type PopupShows = "cards" | "picture" | "nothing";

export interface Popup {
  id: string;
  off?: boolean;
  kind: PopupKind;
  /** The small line above the title. */
  label?: string;
  title: string;
  text?: string;
  /** The button's words; missing: no button. */
  button?: string;
  go?: FrontAction | null;
  /** A web page the button opens instead (https). */
  link?: string;
  dates?: Dates;
  background?: Backing;
  shows: PopupShows;
  /** Five places; "" leaves one free. */
  cards?: string[];
  pack?: string;
  pictureAssetId?: string | null;
}

export interface Popups {
  /** Missing: the usual 7. */
  seconds?: number;
  list?: Popup[];
}
