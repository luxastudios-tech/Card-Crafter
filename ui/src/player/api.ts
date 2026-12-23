// Homebrew Player's own commands. The game table and card screens use the
// shared `api` client, whose command names the Player also implements.
import type { RunStep, RunsView } from "../runs/types";
import type { CampaignView, ShopView, Step, Stepped } from "../campaigns/types";
import type { TournamentsState } from "../progression/tournamentTypes";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { AiLevel, BenchView, Deck, DeckEntry, DeckInput, DeckPurchase, LimitedMode, LimitedView, PackOpening, PackPayment, PackStatus, PlayerProfile } from "../api/types";
import type { DeckStyle, News, ProgressView } from "../progression/goalTypes";
import type { ChangesView, CraftAction, CraftOutcome, PlayerStats } from "../progression/types";

export type { CardOwnership, PackOpening, PackStatus } from "../api/types";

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
  /** The foil shown for each card: card id -> foil kind id (own decks only). */
  foils?: Record<string, string>;
  /** Its box, sleeves, card back and playmat. */
  style?: DeckStyle;
}

export interface PlayerDeckImport {
  deck: PlayerDeck;
  matchedByName: string[];
  unmatched: string[];
  otherSource?: string;
}

/** What a finished match earned (games that earn pack points or have a shop). */
export interface MatchReward {
  /** Pack points earned. */
  packs: number;
  won: boolean;
  /** Pack points the player has now. */
  packsToOpen: number;
  note?: string;
  /** The shop's currency earned. */
  currency?: number;
  /** Money the player has now; missing without a shop. */
  currencyTotal?: number | null;
}

const call = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);

export const playerApi = {
  limitedEvent: () => call<LimitedView | null>("limited_event"),
  limitedStart: (mode: LimitedMode) => call<LimitedView>("limited_start", { mode }),
  limitedPick: (cardId: string) => call<LimitedView>("limited_pick", { cardId }),
  limitedSaveDeck: (cards: DeckEntry[], leaderId: string | null, auto: boolean) => call<LimitedView>("limited_save_deck", { cards, leaderId, auto }),
  limitedEnd: () => call<void>("limited_end"),
  startLimitedMatch: (rival: number, level: AiLevel, playerName: string) => call<BenchView>("start_limited_match", { rival, level, playerName }),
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
  setDeckFoils: (id: string, foils: Record<string, string>) => call<PlayerDeck>("set_deck_foils", { id, foils }),
  deleteDeck: (id: string) => call<void>("delete_deck", { id }),
  exportDeck: (id: string, destFile: string) => call<string>("export_deck", { id, destFile }),
  importDeck: (file: string) => call<PlayerDeckImport>("import_deck", { file }),
  packStatus: () => call<PackStatus>("pack_status"),
  openPack: (packId: string, count = 1, pay: PackPayment = "points") => call<PackOpening>("open_pack", { packId, count, pay }),
  buyDeck: (deckId: string) => call<DeckPurchase>("buy_deck", { deckId }),
  craft: (action: CraftAction) => call<CraftOutcome>("craft", { action }),
  stats: () => call<PlayerStats>("player_stats"),
  progress: () => call<ProgressView>("player_progress"),
  takeNews: () => call<News[]>("take_progress_news"),
  buyLook: (lookId: string) => call<ProgressView>("buy_look", { lookId }),
  setDeckStyle: (id: string, style: DeckStyle) => call<PlayerDeck>("set_deck_style", { id, style }),
  changes: () => call<ChangesView>("game_changes"),
  changesSeen: () => call<void>("game_changes_seen"),
  tournaments: () => call<TournamentsState>("tournaments"),
  tournamentStart: (id: string) => call<TournamentsState>("tournament_start", { id }),
  tournamentPick: (cardId: string) => call<TournamentsState>("tournament_pick", { cardId }),
  tournamentSaveDeck: (cards: DeckEntry[], leaderId: string | null, auto: boolean) => call<TournamentsState>("tournament_save_deck", { cards, leaderId, auto }),
  tournamentLeave: () => call<TournamentsState>("tournament_leave"),
  startTournamentMatch: (deckId: string | null, secondaryId: string | null, playerName: string) => call<BenchView>("start_tournament_match", { deckId, secondaryId, playerName }),
  runs: () => call<RunsView>("runs"),
  runStep: (id: string, step: RunStep) => call<RunsView>("run_step", { id, step }),
  startRunMatch: (playerName: string) => call<BenchView>("start_run_match", { playerName }),
  campaigns: () => call<CampaignView[]>("campaigns"),
  campaignStep: (id: string, step: Step) => call<Stepped>("campaign_step", { id, step }),
  startCampaignMatch: (id: string, stop: string, deckId: string | null, secondaryId: string | null, playerName: string) => call<BenchView>("start_campaign_match", { id, stop, deckId, secondaryId, playerName }),
  /** `item`: buy it; null: only look. */
  singleShop: (shop: string, item: string | null) => call<ShopView>("single_shop", { shop, item }),
  clearStats: () => call<void>("clear_player_stats"),
  matchReward: () => call<MatchReward | null>("table_match_reward"),
  profile: () => call<PlayerProfile>("get_profile"),
  saveProfile: (profile: PlayerProfile) => call<PlayerProfile>("save_profile", { profile }),
  quit: () => call<void>("quit_player"),
};

export async function pickGameFile(): Promise<string | null> {
  const r = await open({ multiple: false, title: "Open a game", filters: [{ name: "Homebrew game", extensions: ["cfgame"] }] });
  return typeof r === "string" ? r : null;
}
