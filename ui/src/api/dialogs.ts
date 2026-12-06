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
    const r = await open({ multiple: false, title: "Import project", filters: [{ name: "CardForge project", extensions: ["cfproj"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveProjectArchive(defaultName: string): Promise<string | null> {
    return save({ title: "Export project", defaultPath: defaultName, filters: [{ name: "CardForge project", extensions: ["cfproj"] }] });
  },
  async pickRuleset(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Import rule set", filters: [{ name: "CardForge rule set", extensions: ["json"] }] });
    return typeof r === "string" ? r : null;
  },
  async saveRuleset(defaultName: string): Promise<string | null> {
    return save({ title: "Export rule set", defaultPath: defaultName, filters: [{ name: "CardForge rule set", extensions: ["json"] }] });
  },
};
