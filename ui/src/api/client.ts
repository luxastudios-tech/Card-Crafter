// The only module that talks to the Rust side. Components import `api`,
// which makes the whole UI testable with a mocked client.

import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  AppInfo,
  Asset,
  AssetKind,
  BackupEntry,
  CoreError,
  EffectRegistry,
  ImportResult,
  ListedProject,
  ProjectSummary,
  ProjectView,
  RevealTarget,
  ScanReport,
  SettingsPatch,
  ValidationReport,
} from "./types";

export function isCoreError(e: unknown): e is CoreError {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

export function errorMessage(e: unknown): string {
  if (isCoreError(e)) return e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}

const call = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);

export const api = {
  getAppInfo: () => call<AppInfo>("get_app_info"),
  getConfig: () => call<AppConfig>("get_config"),
  updateSettings: (patch: SettingsPatch) => call<AppConfig>("update_settings", { patch }),

  listProjects: () => call<ListedProject[]>("list_projects"),
  createProject: (name: string, description: string) => call<ProjectView>("create_project", { name, description }),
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

  discoverEffects: () => call<EffectRegistry>("discover_effects"),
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
