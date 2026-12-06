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
