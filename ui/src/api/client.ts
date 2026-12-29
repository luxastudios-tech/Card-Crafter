// The only module that talks to the Rust side. Components import `api`,
// which makes the whole UI testable with a mocked client.

import type { LiveScreen, LiveSettings, MadeFolder, TestedAddress } from "../updates/types";
import type { Current, RunStep, TestedRun } from "../runs/types";
import type { Journey, Opened, Step, Tested } from "../campaigns/types";
import { invoke } from "@tauri-apps/api/core";
import type { ProgressView } from "../progression/goalTypes";
import type { CardChanges, CraftAction, CraftOutcome } from "../progression/types";
import { tellOthers } from "../studio/windows";
import type {
  GenBatch,
  GenCreateReport,
  GeneratedCard,
  GeneratedNotes,
  GenPreview,
  GenSlot,
  Recipe,
  RecipeImport,
  RecipeItem,
  AiLevel,
  LimitedMode,
  LimitedTest,
  DemoUpdateCheck,
  AddonLibrary,
  PublishCheck,
  PublishRequest,
  PublishResult,
  StandaloneInfo,
  StandaloneResult,
  PublishScreen,
  PublisherKeyInfo,
  AddonProjectView,
  AddonReport,
  ExportDefaults,
  ExportPlan,
  ExportRequest,
  ExportResult,
  InstallOptions,
  InstallPlan,
  InstallReport,
  InstalledAddon,
  RemovalReport,
  UpdateOptions,
  UpdatePlan,
  UpdateReport,
  Deck,
  DeckEntry,
  DeckKind,
  DeckImport,
  DeckInput,
  DeckReport,
  AppConfig,
  AppInfo,
  PlayerTermsView,
  TermsAgreement,
  TermsView,
  Asset,
  AssetKind,
  BackupEntry,
  BenchSetup,
  BenchView,
  ReplaySummary,
  BulkEdit,
  BulkReport,
  TrashImpact,
  Card,
  CardFileFormat,
  CardImportOptions,
  CardImportReport,
  CardInput,
  CardPage,
  CardQuery,
  CoreError,
  DeleteReport,
  DemoPromoteReport,
  DemoRemovalReport,
  GameRules,
  EffectRegistry,
  EffectReport,
  LibraryEffect,
  ImportResult,
  ListedProject,
  ProjectSummary,
  ProjectView,
  RevealTarget,
  RulesetImportOptions,
  RulesetImportReport,
  RulesetPreview,
  ScanReport,
  SettingsPatch,
  SetupItem,
  SetupKind,
  SetupSnapshot,
  TemplateVersion,
  UpdatePreview,
  Usage,
  ValidationReport,
  VersionSummary,
  MatchCommand,
  Viewer,
  PackOpening,
  PackStatus,
  TestCollection,
} from "./types";
import type { OpponentPreview, QuickCheckReport, QuickCheckSetup } from "../opponents/model";

export function isCoreError(e: unknown): e is CoreError {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

export function errorMessage(e: unknown): string {
  if (isCoreError(e)) return e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}

// Commands after which the project's card list may differ: card edits, and
// anything that opens, replaces or adds content to a project.
const CHANGES_CARDS = new Set([
  "save_card",
  "duplicate_cards",
  "bulk_edit_cards",
  "trash_cards",
  "restore_cards",
  "remove_cards_from_decks",
  "delete_cards_forever",
  "empty_card_trash",
  "import_cards",
  "apply_artwork",
  "set_card_images",
  "find_replace_cards",
  "save_card_grid",
  "undo_change",
  "restore_card_state",
  "restore_checkpoint_cards",
  "import_card_sheet",
  "apply_template_version",
  "create_project",
  "create_project_from_addon",
  "create_project_from_kit",
  "open_project",
  "close_project",
  "restore_backup",
  "add_demo_content",
  "remove_demo_content",
  "update_demo_content",
  "import_ruleset",
  "install_addon",
  "update_addon",
  "remove_addon",
]);

const cardListeners = new Set<() => void>();
/** Runs `fn` whenever the project's cards may have changed. Returns an unsubscribe function. */
export function onCardsChanged(fn: () => void): () => void {
  cardListeners.add(fn);
  return () => {
    cardListeners.delete(fn);
  };
}
/** Tells every card list to read the cards again. */
export function cardsChanged(): void {
  for (const fn of [...cardListeners]) fn();
}

// Commands that leave the cards alone but can change how a match plays out.
const CHANGES_RULES = new Set([
  "save_setup_item",
  "delete_setup_item",
  "reorder_setup_items",
  "save_rules",
  "keep_tutorial_moves",
  "promote_demo_content",
  "generator_create",
  "generator_undo_batch",
  "accept_effect_versions",
  "copy_effect_into_project",
  "create_variation",
  "follow_template",
  "update_variations",
]);

const gameListeners = new Set<() => void>();
/** Runs `fn` whenever the cards, setup or rules may have changed. Returns an unsubscribe function. */
export function onGameChanged(fn: () => void): () => void {
  gameListeners.add(fn);
  return () => {
    gameListeners.delete(fn);
  };
}

/** Tells everything that follows the game to look again. */
export function gameChanged(): void {
  for (const fn of [...gameListeners]) fn();
}

/** Runs one command of the Rust side. Feature modules (such as `looks.ts`) build their own calls on it. */
export const call = async <T>(cmd: string, args?: Record<string, unknown>): Promise<T> => {
  const result = await invoke<T>(cmd, args);
  if (CHANGES_CARDS.has(cmd)) cardsChanged();
  if (CHANGES_CARDS.has(cmd) || CHANGES_RULES.has(cmd)) gameChanged();
  tellOthers(cmd, args);
  return result;
};

export const api = {
  getAppInfo: () => call<AppInfo>("get_app_info"),
  termsOfUse: () => call<TermsView>("terms_of_use"),
  agreeToTerms: (textSha256: string) => call<TermsAgreement>("agree_to_terms", { textSha256 }),
  quitApp: () => call<void>("quit_app"),
  getConfig: () => call<AppConfig>("get_config"),
  updateSettings: (patch: SettingsPatch) => call<AppConfig>("update_settings", { patch }),

  listProjects: () => call<ListedProject[]>("list_projects"),
  createProject: (name: string, description: string, includeDemo = false) =>
    call<ProjectView>("create_project", { name, description, includeDemo }),
  createProjectFromAddon: (name: string, description: string, path: string, options: InstallOptions) =>
    call<AddonProjectView>("create_project_from_addon", { name, description, path, options }),
  openProject: (path: string) => call<ProjectView>("open_project", { path }),
  closeProject: () => call<void>("close_project"),
  currentProject: () => call<ProjectView | null>("current_project"),
  updateProject: (name?: string, description?: string) => call<ProjectView>("update_project", { name, description }),
  duplicateProject: (path: string, newName: string) => call<ProjectSummary>("duplicate_project", { path, newName }),
  validateProject: (path: string) => call<ValidationReport>("validate_project", { path }),
  removeRecent: (id: string) => call<AppConfig>("remove_recent", { id }),

  listAssets: () => call<Asset[]>("list_assets"),
  importAssets: (paths: string[], kind: AssetKind, onConflict: "rename" | "cancel", allowDuplicate: boolean) =>
    call<ImportResult[]>("import_assets", { paths, kind, onConflict, allowDuplicate }),
  removeAsset: (id: string, confirmed: boolean) => call<string>("remove_asset", { id, confirmed }),
  scanAssets: (deep: boolean) => call<ScanReport>("scan_assets", { deep }),
  adoptAsset: (relativePath: string) => call<Asset>("adopt_asset", { relativePath }),

  listBackups: () => call<BackupEntry[]>("list_backups"),
  createBackup: () => call<string>("create_backup"),
  restoreBackup: (backupPath: string, confirmed: boolean) =>
    call<ProjectView>("restore_backup", { backupPath, confirmed }),
  exportProject: (destFile: string) => call<string>("export_project", { destFile }),
  importProject: (archive: string) => call<ProjectSummary>("import_project", { archive }),

  getSetup: () => call<SetupSnapshot>("get_setup"),
  previewAiOpponent: (name: string, data: unknown) => call<OpponentPreview>("preview_ai_opponent", { name, data }),
  quickCheckAiOpponent: (setup: QuickCheckSetup) => call<QuickCheckReport>("quick_check_ai_opponent", { setup }),
  saveSetupItem: (kind: SetupKind, item: { id: string | null; name: string; data: unknown }) =>
    call<SetupItem>("save_setup_item", { kind, item }),
  setupItemUsages: (kind: SetupKind, id: string) => call<Usage[]>("setup_item_usages", { kind, id }),
  deleteSetupItem: (kind: SetupKind, id: string, confirmed: boolean) =>
    call<DeleteReport>("delete_setup_item", { kind, id, confirmed }),
  reorderSetupItems: (kind: SetupKind, ids: string[]) => call<void>("reorder_setup_items", { kind, ids }),
  saveRules: (rules: GameRules) => call<GameRules>("save_rules", { rules }),
  addDemoContent: () => call<RulesetImportReport>("add_demo_content"),
  removeDemoContent: (confirmed: boolean) => call<DemoRemovalReport>("remove_demo_content", { confirmed }),
  promoteDemoContent: (confirmed: boolean) => call<DemoPromoteReport>("promote_demo_content", { confirmed }),
  demoUpdateCheck: () => call<DemoUpdateCheck>("demo_update_check"),
  planDemoUpdate: () => call<UpdatePlan>("plan_demo_update"),
  previewDemoUpdate: (options: UpdateOptions) => call<UpdateReport>("preview_demo_update", { options }),
  updateDemoContent: (options: UpdateOptions) => call<UpdateReport>("update_demo_content", { options }),
  exportRuleset: (destFile: string) => call<string>("export_ruleset", { destFile }),
  previewRuleset: (file: string) => call<RulesetPreview>("preview_ruleset", { file }),
  importRuleset: (file: string, options: RulesetImportOptions, confirmed: boolean) =>
    call<RulesetImportReport>("import_ruleset", { file, options, confirmed }),
  listDecks: () => call<Deck[]>("list_decks"),
  getDeck: (id: string) => call<Deck>("get_deck", { id }),
  saveDeck: (input: DeckInput) => call<Deck>("save_deck", { input }),
  /** Save a main deck and the secondary deck built together with it; returns both. */
  saveDeckPair: (primary: DeckInput, secondary: DeckInput) => call<[Deck, Deck]>("save_deck_pair", { primary, secondary }),
  renameDeck: (id: string, name: string) => call<Deck>("rename_deck", { id, name }),
  duplicateDeck: (id: string) => call<Deck>("duplicate_deck", { id }),
  deleteDeck: (id: string, confirmed: boolean) => call<void>("delete_deck", { id, confirmed }),
  checkDeck: (id: string) => call<DeckReport>("check_deck", { id }),
  checkDeckCards: (cards: DeckEntry[], leaderId?: string | null, kind?: DeckKind, formatId?: string | null) => call<DeckReport>("check_deck_cards", { cards, leaderId: leaderId ?? null, kind: kind ?? null, formatId: formatId ?? null }),
  testPackStatus: (collection: TestCollection) => call<PackStatus>("test_pack_status", { collection }),
  testOpenPacks: (collection: TestCollection, packId: string, count: number) => call<PackOpening>("test_open_packs", { collection, packId, count }),
  previewAsPlayer: (start: { persona: "new" | "rich"; day: string }) => call<void>("preview_as_player", { start }),
  sampleProgress: () => call<ProgressView>("sample_progress"),
  testCampaign: (id: string, journey: Journey, step: Step | null) => call<Tested>("test_campaign", { id, journey, step }),
  testCampaignOpen: (id: string, journey: Journey, pack: string, count: number) => call<Opened>("test_campaign_open", { id, journey, pack, count }),
  testCampaignBattle: (id: string, journey: Journey, stop: string, deckId: string | null) => call<{ journey: Journey; table: BenchView }>("test_campaign_battle", { id, journey, stop, deckId }),
  testRun: (id: string, run: Current | null, step: RunStep | null, wins = 0) => call<TestedRun>("test_run", { id, run, step, wins }),
  testRunFight: (id: string, run: Current) => call<{ run: Current; table: BenchView }>("test_run_fight", { id, run }),
  testRunWin: (id: string, run: Current) => call<TestedRun>("test_run_win", { id, run }),
  testRunFought: (id: string, run: Current) => call<TestedRun>("test_run_fought", { id, run }),
  testCampaignFought: (id: string, journey: Journey) => call<Tested>("test_campaign_fought", { id, journey }),
  changesSincePublish: () => call<CardChanges | null>("changes_since_publish"),
  testCraft: (collection: TestCollection, action: CraftAction) => call<CraftOutcome>("test_craft", { collection, action }),
  testLimitedStart: (mode: LimitedMode) => call<LimitedTest>("test_limited_start", { mode, seed: null }),
  testLimitedView: (event: unknown) => call<LimitedTest>("test_limited_view", { event }),
  testLimitedPick: (event: unknown, cardId: string) => call<LimitedTest>("test_limited_pick", { event, cardId }),
  testLimitedSaveDeck: (event: unknown, cards: DeckEntry[], leaderId: string | null, auto: boolean) => call<LimitedTest>("test_limited_save_deck", { event, cards, leaderId, auto }),
  startLimitedTestMatch: (event: unknown, rival: number, level: AiLevel, playerName: string) => call<BenchView>("start_limited_test_match", { event, rival, level, playerName }),
  exportDeck: (id: string, destFile: string) => call<string>("export_deck", { id, destFile }),
  importDeck: (file: string) => call<DeckImport>("import_deck", { file }),
  listCards: (query: { search?: string; cardTypeId?: string }) => call<Card[]>("list_cards", { query }),
  queryCards: (query: CardQuery) => call<CardPage>("query_cards", { query }),
  getCard: (id: string) => call<Card>("get_card", { id }),
  saveCard: (card: CardInput) => call<Card>("save_card", { card }),
  duplicateCards: (ids: string[]) => call<Card[]>("duplicate_cards", { ids }),
  bulkEditCards: (ids: string[], edit: BulkEdit) => call<BulkReport>("bulk_edit_cards", { ids, edit }),
  trashCards: (ids: string[]) => call<number>("trash_cards", { ids }),
  cardTrashImpact: (ids: string[]) => call<TrashImpact>("card_trash_impact", { ids }),
  removeCardsFromDecks: (ids: string[]) => call<number>("remove_cards_from_decks", { ids }),
  restoreCards: (ids: string[]) => call<number>("restore_cards", { ids }),
  deleteCardsForever: (ids: string[], confirmed: boolean) => call<number>("delete_cards_forever", { ids, confirmed }),
  emptyCardTrash: (confirmed: boolean) => call<number>("empty_card_trash", { confirmed }),
  exportCards: (query: CardQuery, format: CardFileFormat, destFile: string) => call<number>("export_cards", { query, format, destFile }),
  importCards: (file: string, options: CardImportOptions, confirmed: boolean) =>
    call<CardImportReport>("import_cards", { file, options, confirmed }),

  generatorDefaultRecipe: () => call<Recipe>("generator_default_recipe"),
  generatorPreview: (recipe: Recipe, seed: number | null) => call<GenPreview>("generator_preview", { recipe, seed }),
  generatorReroll: (recipe: Recipe, slot: GenSlot, seed: number, taken: string[]) => call<GeneratedCard>("generator_reroll", { recipe, slot, seed, taken }),
  generatorCreate: (recipeName: string, seed: number, cards: GeneratedCard[]) => call<GenCreateReport>("generator_create", { recipeName, seed, cards }),
  generatorBatches: () => call<GenBatch[]>("generator_batches"),
  generatorUndoBatch: (batchId: string, includeEdited: boolean) => call<number>("generator_undo_batch", { batchId, includeEdited }),
  generatorCardNotes: (id: string) => call<GeneratedNotes | null>("generator_card_notes", { id }),
  generatorClearNeedsAbility: (ids: string[]) => call<number>("generator_clear_needs_ability", { ids }),
  generatorRecipes: () => call<RecipeItem[]>("generator_recipes"),
  generatorSaveRecipe: (id: string | null, recipe: Recipe) => call<RecipeItem>("generator_save_recipe", { id, recipe }),
  generatorDeleteRecipe: (id: string) => call<void>("generator_delete_recipe", { id }),
  generatorExportRecipe: (recipe: Recipe, destFile: string) => call<void>("generator_export_recipe", { recipe, destFile }),
  generatorImportRecipe: (file: string) => call<RecipeImport>("generator_import_recipe", { file }),

  publishTemplate: (id: string, note: string) => call<number>("publish_template", { id, note }),
  templateVersions: (id: string) => call<VersionSummary[]>("template_versions", { id }),
  getTemplateVersion: (id: string, version: number) => call<TemplateVersion>("get_template_version", { id, version }),
  templateUpdatePreview: (id: string, version: number) => call<UpdatePreview>("template_update_preview", { id, version }),
  applyTemplateVersion: (id: string, version: number, cardIds: string[] | null) =>
    call<number>("apply_template_version", { id, version, cardIds }),
  restoreTemplateVersion: (id: string, version: number) => call<SetupItem>("restore_template_version", { id, version }),
  assetDataUrl: (id: string) => call<string>("asset_data_url", { id }),
  /** `dpi`: the print resolution recorded in the file (print sheets). */
  writePng: (destFile: string, data: string, overwrite: boolean, dpi?: number) => call<string>("write_png", { destFile, data, overwrite, dpi: dpi ?? null }),

  discoverEffects: () => call<EffectRegistry>("discover_effects"),
  effectLibrary: () => call<LibraryEffect[]>("effect_library"),
  customEffectReport: () => call<EffectReport>("custom_effect_report"),
  acceptEffectVersions: (ids: string[]) => call<EffectReport>("accept_effect_versions", { ids }),
  copyEffectIntoProject: (folder: string) => call<string>("copy_effect_into_project", { folder }),
  startTestMatch: (setup: BenchSetup, viewer: Viewer) => call<BenchView>("start_test_match", { setup, viewer }),
  testMatchView: (viewer: Viewer) => call<BenchView | null>("test_match_view", { viewer }),
  testMatchCommand: (player: number, command: MatchCommand, viewer: Viewer) => call<BenchView>("test_match_command", { player, command, viewer }),
  testMatchAiStep: (viewer: Viewer) => call<BenchView>("test_match_ai_step", { viewer }),
  restartTestMatch: (viewer: Viewer) => call<BenchView>("restart_test_match", { viewer }),
  endTestMatch: () => call<void>("end_test_match"),
  testMatchUndo: (steps: number, viewer: Viewer) => call<BenchView>("test_match_undo", { steps, viewer }),
  testMatchRedo: (viewer: Viewer) => call<BenchView>("test_match_redo", { viewer }),
  testMatchViewAt: (step: number, viewer: Viewer) => call<BenchView>("test_match_view_at", { step, viewer }),
  saveTestReplay: (name: string) => call<string>("save_test_replay", { name }),
  listTestReplays: () => call<ReplaySummary[]>("list_test_replays"),
  deleteTestReplay: (file: string) => call<void>("delete_test_replay", { file }),
  openTestReplay: (file: string, viewer: Viewer) => call<BenchView>("open_test_replay", { file, viewer }),
  startTableMatch: (setup: BenchSetup, viewer: Viewer) => call<BenchView>("start_table_match", { setup, viewer }),
  tableMatchView: (viewer: Viewer) => call<BenchView | null>("table_match_view", { viewer }),
  tableMatchCommand: (player: number, command: MatchCommand, viewer: Viewer, version?: number) => call<BenchView>("table_match_command", { player, command, viewer, version: version ?? null }),
  tableAiStep: (viewer: Viewer) => call<BenchView>("table_ai_step", { viewer }),
  savedTableMatch: () => call<number | null>("saved_table_match"),
  resumeTableMatch: (viewer: Viewer) => call<BenchView>("resume_table_match", { viewer }),
  discardSavedTableMatch: () => call<void>("discard_saved_table_match"),
  restartTableMatch: (viewer: Viewer) => call<BenchView>("restart_table_match", { viewer }),
  endTableMatch: () => call<void>("end_table_match"),
  addDemoDecks: () => call<number>("add_demo_decks"),
  inspectAddon: (path: string) => call<AddonReport>("inspect_addon", { path }),
  planAddonInstall: (path: string) => call<InstallPlan>("plan_addon_install", { path }),
  previewAddonInstall: (path: string, options: InstallOptions) => call<InstallReport>("preview_addon_install", { path, options }),
  installAddon: (path: string, options: InstallOptions) => call<InstallReport>("install_addon", { path, options }),
  addonExportDefaults: () => call<ExportDefaults>("addon_export_defaults"),
  planAddonExport: (request: ExportRequest) => call<ExportPlan>("plan_addon_export", { request }),
  exportAddon: (request: ExportRequest, destFile: string | null) => call<ExportResult>("export_addon", { request, destFile }),
  playerTerms: () => call<PlayerTermsView>("player_terms"),
  savePlayerTerms: (text: string) => call<PlayerTermsView>("save_player_terms", { text }),
  samplePlayerTerms: (filled: { game: string; name: string; contact: string; law: string }) => call<string>("sample_player_terms", { filled }),
  publishDefaults: () => call<PublishScreen>("publish_defaults"),
  checkPublish: (request: PublishRequest) => call<PublishCheck>("check_publish", { request }),
  createPublisherKey: (name: string) => call<PublisherKeyInfo>("create_publisher_key", { name }),
  renamePublisher: (name: string) => call<PublisherKeyInfo>("rename_publisher", { name }),
  backupPublisherKey: (destFile: string) => call<PublisherKeyInfo>("backup_publisher_key", { destFile }),
  restorePublisherKey: (file: string) => call<PublisherKeyInfo>("restore_publisher_key", { file }),
  publishGame: (request: PublishRequest, destFile: string | null) => call<PublishResult>("publish_game", { request, destFile }),
  liveScreen: () => call<LiveScreen>("live_screen"),
  saveLiveSettings: (settings: LiveSettings) => call<LiveScreen>("save_live_settings", { settings }),
  setLiveSite: (folder: string | null) => call<LiveScreen>("set_live_site", { folder }),
  makeLiveStarter: () => call<LiveScreen>("make_live_starter"),
  makeLiveFiles: () => call<MadeFolder>("make_live_files"),
  openLiveFolder: () => call<void>("open_live_folder"),
  testLiveAddress: () => call<TestedAddress>("test_live_address"),
  standaloneInfo: () => call<StandaloneInfo>("standalone_info"),
  standaloneZipName: (gameFile: string) => call<string>("standalone_zip_name", { gameFile }),
  exportStandalone: (gameFile: string, destFile: string) => call<StandaloneResult>("export_standalone", { gameFile, destFile }),
  installedAddons: () => call<InstalledAddon[]>("installed_addons"),
  addonLibrary: () => call<AddonLibrary>("addon_library"),
  planAddonUpdate: (path: string) => call<UpdatePlan>("plan_addon_update", { path }),
  previewAddonUpdate: (path: string, options: UpdateOptions) => call<UpdateReport>("preview_addon_update", { path, options }),
  updateAddon: (path: string, options: UpdateOptions) => call<UpdateReport>("update_addon", { path, options }),
  addonRemovalPreview: (addonId: string) => call<RemovalReport>("addon_removal_preview", { addonId }),
  removeAddon: (addonId: string, confirmed: boolean) => call<RemovalReport>("remove_addon", { addonId, confirmed }),
  reveal: (target: RevealTarget) => call<void>("reveal", { target }),
  logFrontendError: (message: string, stack?: string) => call<void>("log_frontend_error", { message, stack }),
};

export type Api = typeof api;

/** URL that serves an asset of the open project through the cfasset protocol. */
export function assetUrl(id: string): string {
  // Windows/Android serve custom protocols as http://<scheme>.localhost/
  const isWindows = typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent);
  return isWindows ? `http://cfasset.localhost/${id}` : `cfasset://localhost/${id}`;
}
