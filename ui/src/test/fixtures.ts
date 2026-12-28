import type { AppConfig, AppInfo, ProjectView } from "../api/types";

export const info: AppInfo = {
  version: "0.1.0",
  scriptingApiVersion: "1.0.0",
  databaseSchemaVersion: 1,
  projectFormatVersion: 1,
  configPath: "C:/Users/me/AppData/Roaming/com.cardforge.app/config.json",
  logDir: "C:/Users/me/AppData/Roaming/com.cardforge.app/logs",
  officialEffectsDir: "C:/Program Files/CardForge/builtin/effects",
  startupNotices: [],
  termsAccepted: true,
};

export const config: AppConfig = {
  configVersion: 1,
  projectsDirectory: "C:/Users/me/Documents/CardForge/Projects",
  customEffectsDirectory: "C:/Users/me/Documents/CardForge/CustomEffects",
  addonLibraryDirectory: "C:/Users/me/Documents/CardForge/Addons",
  framesDirectory: "C:/Users/me/Documents/CardForge/Frames",
  recentProjects: [{ id: "p1", path: "C:/Projects/Alpha", name: "Alpha", openedAt: "2026-12-01T10:00:00Z" }],
  ui: { theme: "system", window: { width: 1280, height: 800, maximized: false } },
  backups: { onOpen: true, keep: 10 },
};

export const projectView: ProjectView = {
  summary: { id: "p1", name: "Alpha", description: "First game", path: "C:/Projects/Alpha", modifiedAt: "2026-12-01T10:00:00Z" },
  readOnly: false,
  openReport: {
    database: { fromVersion: 1, toVersion: 1, applied: [], preMigrationBackup: null },
    recreatedDirs: [],
    manifestRestoredFromBackup: false,
    readOnlyReason: null,
    backup: null,
    warnings: [],
  },
  schemaVersion: 1,
  createdAt: "2026-12-01T09:00:00Z",
  formatVersion: 1,
};
