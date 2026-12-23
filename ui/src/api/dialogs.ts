// Native file dialogs (Tauri dialog plugin). Kept separate so tests can mock them.
import { open, save } from "@tauri-apps/plugin-dialog";

export const dialogs = {
  async pickFolder(title: string, defaultPath?: string): Promise<string | null> {
    const r = await open({ directory: true, multiple: false, title, defaultPath });
    return typeof r === "string" ? r : null;
  },
  async pickFiles(title: string, extensions: string[]): Promise<string[]> {
    const r = await open({ multiple: true, title, filters: [{ name: "Supported files", extensions }] });
    if (!r) return [];
    return Array.isArray(r) ? r : [r];
  },
  async pickProjectArchive(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Import project", filters: [{ name: "Homebrew project", extensions: ["cfproj"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveProjectArchive(defaultName: string): Promise<string | null> {
    return save({ title: "Export project", defaultPath: defaultName, filters: [{ name: "Homebrew project", extensions: ["cfproj"] }] });
  },
  async pickCardFile(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Import cards", filters: [{ name: "Card files and spreadsheets", extensions: ["json", "csv", "tsv", "txt", "xlsx", "xlsm"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveCardFile(defaultName: string, format: "json" | "csv"): Promise<string | null> {
    const filters = format === "csv" ? [{ name: "CSV spreadsheet", extensions: ["csv"] }] : [{ name: "Homebrew cards", extensions: ["json"] }];
    return save({ title: "Export cards", defaultPath: defaultName, filters });
  },
  async savePng(defaultName: string): Promise<string | null> {
    return save({ title: "Save card image", defaultPath: defaultName, filters: [{ name: "PNG image", extensions: ["png"] }] });
  },
  async pickDeckFile(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Import deck", filters: [{ name: "Homebrew deck", extensions: ["cfdeck", "json"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveDeckFile(defaultName: string): Promise<string | null> {
    return save({ title: "Export deck", defaultPath: defaultName, filters: [{ name: "Homebrew deck", extensions: ["cfdeck"] }] });
  },
  async pickReports(): Promise<string[]> {
    const r = await open({ multiple: true, title: "Add tester reports", filters: [{ name: "Homebrew tester report", extensions: ["cfreport"] }] });
    if (!r) return [];
    return Array.isArray(r) ? r : [r];
  },
  async saveReport(defaultName: string): Promise<string | null> {
    return save({ title: "Save report", defaultPath: defaultName, filters: [{ name: "Homebrew tester report", extensions: ["cfreport"] }] });
  },
  async pickReplay(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Open a shared replay", filters: [{ name: "Homebrew replay", extensions: ["cfreplay"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveReplay(defaultName: string): Promise<string | null> {
    return save({ title: "Share replay", defaultPath: defaultName, filters: [{ name: "Homebrew replay", extensions: ["cfreplay"] }] });
  },
  async pickRecipe(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Import recipe", filters: [{ name: "Homebrew recipe", extensions: ["cfrecipe", "json"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveRecipe(defaultName: string): Promise<string | null> {
    return save({ title: "Export recipe", defaultPath: defaultName, filters: [{ name: "Homebrew recipe", extensions: ["cfrecipe"] }] });
  },
  async pickRuleset(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Import rule set", filters: [{ name: "Homebrew rule set", extensions: ["json"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveRuleset(defaultName: string): Promise<string | null> {
    return save({ title: "Export rule set", defaultPath: defaultName, filters: [{ name: "Homebrew rule set", extensions: ["json"] }] });
  },
  async pickAddon(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Choose an addon", filters: [{ name: "Homebrew addon", extensions: ["cfaddon"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveAddon(defaultName: string): Promise<string | null> {
    return save({ title: "Export addon", defaultPath: defaultName, filters: [{ name: "Homebrew addon", extensions: ["cfaddon"] }] });
  },
  async saveGame(defaultName: string): Promise<string | null> {
    return save({ title: "Publish game", defaultPath: defaultName, filters: [{ name: "Homebrew game", extensions: ["cfgame"] }] });
  },
  async pickGame(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Pick a published game", filters: [{ name: "Homebrew game", extensions: ["cfgame"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveStandalone(defaultName: string): Promise<string | null> {
    return save({ title: "Save standalone game", defaultPath: defaultName, filters: [{ name: "Zip archive", extensions: ["zip"] }] });
  },
  async saveKeyBackup(defaultName: string): Promise<string | null> {
    return save({ title: "Back up publisher key", defaultPath: defaultName, filters: [{ name: "Homebrew publisher key", extensions: ["cfkey"] }] });
  },
  async pickKeyBackup(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Restore publisher key", filters: [{ name: "Homebrew publisher key", extensions: ["cfkey"] }] });
    return typeof r === "string" ? r : null;
  },
};
