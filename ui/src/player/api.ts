// CardForge Player's own commands. The game table and card screens use the
// shared `api` client, whose command names the Player also implements.
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { Deck, DeckInput, PackEarning } from "../api/types";

export type DeckMode = "premade" | "builder";

export interface InstalledGame {
  id: string;
  name: string;
  version: string;
  description: string;
  publisher: string;
  publisherKey: string;
  fingerprint: string;
  packageHash: string;
  deckMode: DeckMode;
  premadeDecks: number;
  cover: string | null;
  publishedAt: string;
  installedAt: string;
}

export type InstallAction = { action: "install" } | { action: "update"; from: string } | { action: "alreadyInstalled" } | { action: "refused"; reason: string };

export interface GameManifest {
  id: string;
  name: string;
  version: string;
  description: string;
  publisher: { name: string; publicKey: string };
  publishedAt: string;
}

export interface InstallCheck {
  manifest: GameManifest;
  fingerprint: string;
  packageHash: string;
  action: InstallAction;
}

export interface PlayerInfo {
  version: string;
  dataDir: string;
  logDir: string;
  bundledGame: string | null;
}

export interface OpenedGame {
  game: InstalledGame;
  summary: { id: string; name: string };
}

export interface PlayerDeck extends Deck {
  premade: boolean;
  missingCards: number;
}

export interface PlayerDeckImport {
  deck: PlayerDeck;
  matchedByName: string[];
  unmatched: string[];
  otherSource?: string;
}

export interface CardOwnership {
  cardId: string;
  /** Copies pulled from packs. */
  pulled: number;
  /** Copies the player may use; null: as many as the deck rules allow. */
  allowed: number | null;
}

export interface PackStatus {
  enabled: boolean;
  packsOpened: number;
  cards: CardOwnership[];
  /** Earned packs waiting to be opened; null when packs are opened freely. */
  packsToOpen: number | null;
  earning: PackEarning;
}

/** What a finished match earned (games that earn packs). */
export interface MatchReward {
  packs: number;
  won: boolean;
  packsToOpen: number;
  note?: string;
}

export interface PackOpening {
  packId: string;
  cards: { cardId: string; new: boolean; pulled: number }[];
  /** The same cards, pack by pack. */
  packs: { cardId: string; new: boolean; pulled: number }[][];
  status: PackStatus;
}

const call = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);

export const playerApi = {
  info: () => call<PlayerInfo>("player_info"),
  games: () => call<InstalledGame[]>("library_games"),
  checkFile: (path: string) => call<InstallCheck>("check_game_file", { path }),
  install: (path: string) => call<InstalledGame>("install_game_file", { path }),
  remove: (id: string) => call<void>("remove_game", { id }),
  cover: (id: string) => call<string | null>("game_cover", { id }),
  open: (id: string) => call<OpenedGame>("open_game", { id }),
  current: () => call<OpenedGame | null>("current_game"),
  close: () => call<void>("close_game"),
  decks: () => call<PlayerDeck[]>("list_decks"),
  saveDeck: (input: DeckInput) => call<PlayerDeck>("save_deck", { input }),
  deleteDeck: (id: string) => call<void>("delete_deck", { id }),
  exportDeck: (id: string, destFile: string) => call<string>("export_deck", { id, destFile }),
  importDeck: (file: string) => call<PlayerDeckImport>("import_deck", { file }),
  packStatus: () => call<PackStatus>("pack_status"),
  openPack: (packId: string, count = 1) => call<PackOpening>("open_pack", { packId, count }),
  matchReward: () => call<MatchReward | null>("table_match_reward"),
};

export async function pickGameFile(): Promise<string | null> {
  const r = await open({ multiple: false, title: "Open a game", filters: [{ name: "CardForge game", extensions: ["cfgame"] }] });
  return typeof r === "string" ? r : null;
}
