// Types mirroring the Rust core's serialized structures (camelCase).

export interface CoreError {
  code: string;
  message: string;
}

export type Theme = "system" | "light" | "dark";

export interface RecentProject {
  id: string;
  path: string;
  name: string;
  openedAt: string;
}

export interface AppConfig {
  configVersion: number;
  projectsDirectory: string;
  customEffectsDirectory: string;
  recentProjects: RecentProject[];
  ui: { theme: Theme; window: { width: number; height: number; maximized: boolean } };
  backups: { onOpen: boolean; keep: number };
}

export interface ConfigNotice {
  kind: "created_defaults" | "restored_from_backup" | "invalid_file_quarantined" | "field_reset";
  message: string;
}

export interface AppInfo {
  version: string;
  scriptingApiVersion: string;
  databaseSchemaVersion: number;
  projectFormatVersion: number;
  configPath: string;
  logDir: string;
  officialEffectsDir: string;
  startupNotices: ConfigNotice[];
}

export interface ProjectSummary {
  id: string;
  name: string;
  description: string;
  path: string;
  modifiedAt: string;
}

export interface ListedProject {
  path: string;
  summary: ProjectSummary | null;
  error: string | null;
}

export interface ProjectOpenReport {
  database: { fromVersion: number; toVersion: number; applied: string[]; preMigrationBackup: string | null };
  recreatedDirs: string[];
  manifestRestoredFromBackup: boolean;
  readOnlyReason: string | null;
  backup: string | null;
  warnings: string[];
}

export interface ProjectView {
  summary: ProjectSummary;
  readOnly: boolean;
  openReport: ProjectOpenReport;
  schemaVersion: number;
  createdAt: string;
  formatVersion: number;
}

export interface Finding {
  severity: "error" | "warning";
  message: string;
}

export interface ValidationReport {
  path: string;
  ok: boolean;
  summary: ProjectSummary | null;
  findings: Finding[];
}

export type AssetKind = "artwork" | "icons" | "backgrounds" | "fonts" | "other";
export const ASSET_KINDS: AssetKind[] = ["artwork", "icons", "backgrounds", "fonts", "other"];

export interface Asset {
  id: string;
  kind: AssetKind;
  relativePath: string;
  originalFilename: string;
  sha256: string;
  sizeBytes: number;
  mime: string;
  importedAt: string;
}

export type ImportOutcome = { status: "imported"; asset: Asset } | { status: "duplicate"; existing: Asset };

export interface ImportResult {
  source: string;
  outcome: ImportOutcome | null;
  error: CoreError | null;
}

export interface ScanReport {
  missing: Asset[];
  changed: Asset[];
  untracked: string[];
}

export interface BackupEntry {
  name: string;
  path: string;
  kind: string;
}

export type EffectStatus = "valid" | "incompatible" | "invalid";
export type EffectSource = "official" | "project" | "custom";

export interface DiscoveredEffect {
  source: EffectSource;
  folder: string;
  id: string | null;
  name: string | null;
  version: string | null;
  status: EffectStatus;
  errors: string[];
  active: boolean;
}

export interface EffectRegistry {
  effects: DiscoveredEffect[];
  conflicts: { id: string; folders: string[]; chosen: string; reason: string }[];
}

export interface SettingsPatch {
  projectsDirectory?: string;
  customEffectsDirectory?: string;
  theme?: Theme;
  backupOnOpen?: boolean;
  backupsKeep?: number;
}

export type RevealTarget = "project" | "projectsDirectory" | "customEffects" | "logs" | "config";

// ---------------------------------------------------------------- game setup
// Mirrors crates/cardforge-core/src/setup/model.rs.

export type SetupKind = "cardType" | "element" | "resource" | "keyword" | "requirement" | "rarity";

export interface SetupItem<D = unknown> {
  id: string;
  kind: SetupKind;
  name: string;
  sortOrder: number;
  isDemo: boolean;
  data: D;
  createdAt: string;
  updatedAt: string;
}

export type FieldKind =
  | "text"
  | "longText"
  | "number"
  | "boolean"
  | "choice"
  | "tags"
  | "image"
  | "element"
  | "keywords"
  | "rarity"
  | "cost"
  | "requirements";

export interface FieldDef {
  id: string;
  label: string;
  kind: FieldKind;
  required?: boolean;
  default?: unknown;
  help?: string;
  options?: string[];
  multiple?: boolean;
  min?: number | null;
  max?: number | null;
}

export interface CardTypeData {
  description: string;
  color: string | null;
  fields: FieldDef[];
  requirementIds: string[];
  restrictions: { maxCopiesPerDeck: number | null; playZones: string[] };
}

export interface ElementData {
  description: string;
  color: string;
  iconAssetId: string | null;
  relations: Record<string, string>;
}

export interface ResourceData {
  description: string;
  color: string;
  iconAssetId: string | null;
  startingValue: number;
  minValue: number;
  maxValue: number | null;
  generation: { perTurn: number; phase: string; resetEachTurn: boolean };
}

export type KeywordKind = "passive" | "triggered" | "activated";
export interface KeywordData {
  description: string;
  reminderText: string;
  kind: KeywordKind;
  behavior: null;
}

export type Owner = "self" | "opponent" | "any";
export type Comparison = "atLeast" | "atMost" | "exactly";
export type Condition =
  | { type: "all"; conditions: Condition[] }
  | { type: "any"; conditions: Condition[] }
  | { type: "not"; condition: Condition }
  | { type: "resourceCost"; resourceId: string; amount: number | null }
  | { type: "resourceAtLeast"; resourceId: string; amount: number }
  | {
      type: "cardCount";
      zone: string;
      owner: Owner;
      cardTypeId: string | null;
      elementId: string | null;
      comparison: Comparison;
      count: number;
    }
  | { type: "custom"; description: string; effectId: string | null };

export interface RequirementData {
  description: string;
  condition: Condition;
}

export interface RarityData {
  color: string;
}

export type ZoneRole = "deck" | "hand" | "play" | "discard" | "other";
export type Visibility = "public" | "owner" | "hidden";
export interface Zone {
  id: string;
  name: string;
  role: ZoneRole;
  visibility: Visibility;
  ordered: boolean;
  shared: boolean;
  maxCards: number | null;
}
export interface Phase {
  id: string;
  name: string;
  description: string;
}
export type WinCondition =
  | { type: "resourceAtOrBelow"; resourceId: string; value: number }
  | { type: "resourceAtOrAbove"; resourceId: string; value: number }
  | { type: "emptyZoneDraw"; zone: string }
  | { type: "custom"; description: string };

export interface GameRules {
  players: number;
  zones: Zone[];
  phases: Phase[];
  setup: { startingHand: number; firstPlayer: "random" | "choose"; firstTurnDraw: boolean };
  turn: { drawPerTurn: number; maxHandSize: number | null };
  winConditions: WinCondition[];
  deck: { minSize: number; maxSize: number | null; maxCopies: number | null; maxCopiesByRarity: Record<string, number> };
}

export interface Problem {
  source: string;
  message: string;
}

export interface SetupSnapshot {
  cardTypes: SetupItem<CardTypeData>[];
  elements: SetupItem<ElementData>[];
  resources: SetupItem<ResourceData>[];
  keywords: SetupItem<KeywordData>[];
  requirements: SetupItem<RequirementData>[];
  rarities: SetupItem<RarityData>[];
  rules: GameRules;
  rulesConfigured: boolean;
  cardCount: number;
  trashCount: number;
  problems: Problem[];
}

export interface Usage {
  sourceKind: string;
  sourceId: string;
  sourceName: string;
  detail: string;
  blocking: boolean;
}

export interface DeleteReport {
  deleted: string;
  cleaned: string[];
}

export interface RulesetImportReport {
  added: string[];
  replaced: string[];
  keptExisting: string[];
  rules: string;
  cardsAdded: number;
  cardsSkipped: string[];
  warnings: string[];
}

export interface DemoRemovalReport {
  removed: string[];
  kept: string[];
  rulesRemoved: boolean;
}

export interface RulesetPreview {
  name: string;
  exportedWith: string;
  itemCount: number;
  hasRules: boolean;
}

export interface RulesetImportOptions {
  replaceExisting: boolean;
  includeRules: boolean;
  replaceRules: boolean;
}

export interface ParkedValue {
  label: string;
  value: unknown;
  fromTypeId: string;
  fromTypeName: string;
  parkedAt: string;
}

export interface Card {
  id: string;
  cardTypeId: string;
  name: string;
  isDemo: boolean;
  values: Record<string, unknown>;
  parked: Record<string, ParkedValue>;
  deletedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface CardInput {
  id: string | null;
  cardTypeId: string;
  name: string;
  values: Record<string, unknown>;
  parked?: Record<string, ParkedValue> | null;
}

export type FilterOp = "equals" | "contains" | "atLeast" | "atMost" | "isEmpty" | "notEmpty";
export interface FieldFilter {
  field: string;
  op: FilterOp;
  value?: unknown;
}

export interface CardQuery {
  search?: string;
  cardTypeIds?: string[];
  elementIds?: string[];
  rarityIds?: string[];
  keywordIds?: string[];
  fieldFilters?: FieldFilter[];
  ids?: string[];
  sort?: { by: string; descending: boolean };
  trashed?: boolean;
  offset?: number;
  limit?: number;
}

export interface CardPage {
  cards: Card[];
  total: number;
}

export type BulkOp = "set" | "clear" | "add" | "remove";
export interface BulkEdit {
  field: string;
  op: BulkOp;
  value?: unknown;
}
export interface BulkReport {
  updated: number;
  skipped: string[];
}

export type ConflictPolicy = "skip" | "replace" | "copy";
export interface CardImportOptions {
  onConflict: ConflictPolicy;
  commit: boolean;
}
export interface CardImportReport {
  format: "json" | "csv";
  total: number;
  added: number;
  replaced: number;
  skipped: string[];
  problems: { row: number; name: string; message: string }[];
  warnings: string[];
  committed: boolean;
}
export type CardFileFormat = "json" | "csv";
