// Live updates, as the core writes them (crates/cardforge-core/src/updates.rs).
export interface NewsItem {
  id: string;
  at: string;
  title: string;
  text?: string;
}
export type Switch = { state: "off" } | { state: "on"; from?: string; until?: string };
export interface Switches {
  events?: Record<string, Switch>;
  /** By "shop id/item id". */
  items?: Record<string, Switch>;
  packs?: Record<string, Switch>;
  /** Decks for sale, by id in the project. */
  decks?: Record<string, Switch>;
  /** Looks with a price of their own: only off. */
  looks?: Record<string, Switch>;
}
export interface Checks {
  /** "Connecting to server" when the game opens. */
  atStart: boolean;
  /** Before online matches and when a shop opens. */
  again: boolean;
  /** Online matches need the newest version. */
  newestOnly: boolean;
}

export interface LiveSettings {
  enabled: boolean;
  address: string;
  news: NewsItem[];
  switches: Switches;
  checks: Checks;
  sequence: number;
  madeAt: string | null;
  madeOf: string;
}
export interface LiveScreen {
  settings: LiveSettings;
  /** The version published last. */
  version: string | null;
  /** Why no files can be made yet. */
  blocked: string | null;
  upToDate: boolean;
  folder: string | null;
  /** The folder of the creator's site on this computer, which gets the files too. */
  siteFolder?: string | null;
}
export interface MadeFolder {
  folder: string;
  version: string;
  files: number;
  size: number;
}
export interface TestedAddress {
  version: string;
  size: number;
}

/** What a player sees of an installed game's updates. */
export interface LiveView {
  host: string;
  /** null: the player was not asked yet. */
  allowed: boolean | null;
  checkedAt: string | null;
  update: { version: string; notes: string; size: number; needsNewerPlayer: boolean; unfinishedMatch: boolean } | null;
  news: (NewsItem & { unread: boolean })[];
  /** The look just now switched something the open game may still show. */
  switched?: boolean;
  checks: Checks;
}
