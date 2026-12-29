// Homebrew Player's own commands. The game table and card screens use the
// shared `api` client, whose command names the Player also implements.
import type { RunStep, RunsView } from "../runs/types";
import type { CampaignView, Opened, ShopView, Step, Stepped } from "../campaigns/types";
import type { Redeemed, Unlocked } from "../live/types";
import type { TournamentsState } from "../progression/tournamentTypes";
import type { Purchase, StoreView } from "../sales/types";
import type { LiveView } from "../updates/types";
import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { DeckStyle, News, ProgressView } from "../progression/goalTypes";
import type { ChangesView, CraftAction, CraftOutcome, PlayerStats } from "../progression/types";
import type { AiLevel, BenchView, Deck, DeckEntry, DeckInput, PrintCounts, DeckPurchase, LimitedMode, LimitedView, PackOpening, PackPayment, PackStatus, PlayerProfile, TermsAgreement, TermsView, Viewer } from "../api/types";
import type { FinishPlan, FinishRequest } from "../decks/FinishDeckDialog";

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
  /** A version for testers: reports can be written to the creator. */
  tester?: boolean;
  /** Where the game looks for updates, if its creator set that up. */
  liveAddress?: string;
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
  /** Homebrew opened this Player to try a game. */
  preview?: PreviewInfo | null;
}

export interface OpenedGame {
  game: InstalledGame;
  summary: { id: string; name: string };
}

export interface PlayerDeck extends Deck {
  premade: boolean;
  missingCards: number;
  /** Its box, sleeves, card back and playmat. */
  style?: DeckStyle;
  /** Cards whose foils and versions the player chose; the others were chosen automatically (own decks only). */
  chosenPrints?: string[];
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

/** The game's tutorials; `offer`: the player was not asked yet. */
export interface PlayerTutorialList {
  offer: boolean;
  tutorials: PlayerTutorial[];
}

export interface PlayerTutorial {
  id: string;
  name: string;
  text?: string;
  done: boolean;
}

/** A puzzle of the game, and how far the player is. */
export interface PlayerPuzzle {
  id: string;
  name: string;
  text?: string;
  solved: boolean;
  /** The player has reached it. */
  open: boolean;
}

/** A match kept to watch again. */
export interface KeptReplay {
  file: string;
  gameVersion: string;
  playedAt: string;
  /** Empty where nobody typed a name. */
  players: string[];
  winners: number[];
  turns: number;
  /** Stays until the player deletes it. */
  favorite: boolean;
}

export type Persona = "new" | "rich";
export interface PreviewInfo {
  persona: Persona;
  day: string;
  /** Days between the real today and `day`. */
  ahead: number;
}

const call = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);

export const playerApi = {
  live: (id: string) => call<LiveView | null>("live_status", { id }),
  liveAllow: (id: string, on: boolean) => call<LiveView | null>("live_allow", { id, on }),
  liveCheck: (id: string, force: boolean) => call<LiveView | null>("live_check", { id, force }),
  /** A shop is shown; true: the creator switched something, so draw it again. */
  liveShopOpens: () => call<boolean>("live_shop_opens"),
  liveNewsRead: (id: string) => call<void>("live_news_read", { id }),
  /** `got` hears how many bytes have arrived. The game has to be opened again afterwards. */
  liveUpdate: (id: string, got: (bytes: number) => void) => {
    const progress = new Channel<number>();
    progress.onmessage = got;
    return call<InstalledGame>("live_update", { id, progress });
  },
  limitedEvent: () => call<LimitedView | null>("limited_event"),
  limitedStart: (mode: LimitedMode) => call<LimitedView>("limited_start", { mode }),
  limitedPick: (cardId: string) => call<LimitedView>("limited_pick", { cardId }),
  limitedSaveDeck: (cards: DeckEntry[], leaderId: string | null, auto: boolean) => call<LimitedView>("limited_save_deck", { cards, leaderId, auto }),
  limitedEnd: () => call<void>("limited_end"),
  startLimitedMatch: (rival: number, level: AiLevel, playerName: string) => call<BenchView>("start_limited_match", { rival, level, playerName }),
  tutorials: () => call<PlayerTutorialList>("player_tutorials"),
  tutorialOffered: () => call<void>("tutorial_offered"),
  startTutorial: (id: string, playerName: string) => call<BenchView>("start_tutorial", { id, playerName }),
  tutorialNext: (viewer: Viewer) => call<BenchView>("tutorial_next", { viewer }),
  /** Remember the tutorial on the table as done, once it is. */
  tutorialDone: () => call<boolean>("tutorial_done"),
  puzzles: () => call<PlayerPuzzle[]>("player_puzzles"),
  startPuzzle: (id: string, playerName: string) => call<BenchView>("start_puzzle", { id, playerName }),
  /** Remember the puzzle on the table as solved, once it is. */
  puzzleSolved: () => call<boolean>("puzzle_solved"),
  replays: () => call<KeptReplay[]>("player_replays"),
  favoriteReplay: (file: string, favorite: boolean) => call<void>("favorite_replay", { file, favorite }),
  deleteReplay: (file: string) => call<void>("delete_replay", { file }),
  /** Returns the file written. */
  shareReplay: (file: string, dest: string) => call<string>("share_replay", { file, dest }),
  info: () => call<PlayerInfo>("player_info"),
  /** Our terms, or those of a game; null when its creator wrote none. */
  terms: (game?: string) => call<TermsView | null>("terms_of_use", { game: game ?? null }),
  agreeToTerms: (textSha256: string, game?: string) => call<TermsAgreement>("agree_to_terms", { textSha256, game: game ?? null }),
  games: () => call<InstalledGame[]>("library_games"),
  checkFile: (path: string) => call<InstallCheck>("check_game_file", { path }),
  install: (path: string) => call<InstalledGame>("install_game_file", { path }),
  remove: (id: string) => call<void>("remove_game", { id }),
  cover: (id: string) => call<string | null>("game_cover", { id }),
  open: (id: string) => call<OpenedGame>("open_game", { id }),
  current: () => call<OpenedGame | null>("current_game"),
  close: () => call<void>("close_game"),
  decks: () => call<PlayerDeck[]>("list_decks"),
  /** Suggest cards that finish a deck, from the cards the player may use. */
  finishDeck: (request: FinishRequest) => call<FinishPlan>("finish_deck", { request }),
  saveDeck: (input: DeckInput) => call<PlayerDeck>("save_deck", { input }),
  /** A main deck and the secondary deck built together with it. */
  saveDeckPair: (primary: DeckInput, secondary: DeckInput) => call<[PlayerDeck, PlayerDeck]>("save_deck_pair", { primary, secondary }),
  /** Choose which copies of a card are which print; null: automatically. */
  setDeckPrints: (id: string, cardId: string, prints: PrintCounts | null) => call<PlayerDeck>("set_deck_prints", { id, cardId, prints }),
  deleteDeck: (id: string) => call<void>("delete_deck", { id }),
  /** `withMatch`: add a replay of the match being played. Returns the file written. */
  writeReport: (tester: string, note: string, withMatch: boolean, dest: string) => call<string>("write_tester_report", { tester, note, withMatch, dest }),
  exportDeck: (id: string, destFile: string) => call<string>("export_deck", { id, destFile }),
  importDeck: (file: string) => call<PlayerDeckImport>("import_deck", { file }),
  packStatus: () => call<PackStatus>("pack_status"),
  openPack: (packId: string, count = 1, pay: PackPayment = "points") => call<PackOpening>("open_pack", { packId, count, pay }),
  /** Kept closed until the player opens them. */
  /** Decks only the computer opponents have. */
  rivalDecks: () => call<PlayerDeck[]>("rival_decks"),
  buyPacks: (packId: string, count: number) => call<PackStatus>("buy_packs", { packId, count }),
  /** The web page of a pop-up on Home, in the player's own browser. */
  openPopupLink: (popup: string) => call<void>("open_popup_link", { popup }),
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
  campaignOpen: (id: string, pack: string, count: number) => call<Opened>("campaign_open", { id, pack, count }),
  startCampaignMatch: (id: string, stop: string, deckId: string | null, secondaryId: string | null, playerName: string) => call<BenchView>("start_campaign_match", { id, stop, deckId, secondaryId, playerName }),
  /** `item`: buy it; null: only look. */
  singleShop: (shop: string, item: string | null, deal = false) => call<ShopView>("single_shop", { shop, item, deal }),
  takeGift: () => call<ProgressView>("take_gift"),
  redeemCode: (code: string) => call<Redeemed>("redeem_code", { code }),
  /** The open game's store for real money; null: it has none. */
  store: () => call<StoreView | null>("store_view"),
  openStorePage: (item: string) => call<void>("open_store_page", { item }),
  /** Purchases that were undone since yesterday, whose goods are gone now. */
  askAboutPurchases: () => call<Purchase[]>("ask_about_purchases"),
  openUnlockPack: (packId: string) => call<Unlocked>("open_unlock_pack", { packId }),
  previewSet: (change: { day?: string; persona?: Persona }) => call<PreviewInfo>("preview_set", change),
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
