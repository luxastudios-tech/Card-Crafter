// Calls for official plugins. Kept apart from `api` so tests can mock them.
import { Channel, invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { Ability } from "../api/types";
import type { CardTextAsk } from "./gameFacts";

export interface PluginDownload {
  id: string;
  name: string;
  description?: string;
  size: number;
  url: string;
  license?: string;
  ready: boolean;
}
export interface PluginManifest {
  id: string;
  name: string;
  version: string;
  author?: string;
  description?: string;
  access?: string[];
  hosts?: string[];
  downloads?: Omit<PluginDownload, "ready">[];
}
export interface InstalledPlugin {
  id: string;
  on: boolean;
  version: string;
  previous: string | null;
  manifest: PluginManifest | null;
  downloads: PluginDownload[];
  problem: string | null;
}
export interface PluginList {
  plugins: InstalledPlugin[];
  /** False while this Homebrew knows no official key. */
  ready: boolean;
  /** This computer has an official key and can sign plugins. */
  signer: boolean;
}
export interface PluginOffer {
  manifest: PluginManifest;
  replaces: string | null;
  problem: string | null;
}
/** A part of a card's text and what the assistant made of it. */
export interface TextPart {
  text: string;
  ability?: Ability;
  problem?: string;
  skipped?: boolean;
  notes?: string[];
}
export interface ReadingProgress {
  stage?: "loading" | "reading";
}

function channel<T>(on: (v: T) => void): Channel<T> {
  const c = new Channel<T>();
  c.onmessage = on;
  return c;
}

export const pluginApi = {
  list: () => invoke<PluginList>("list_plugins"),
  inspect: (path: string) => invoke<PluginOffer>("inspect_plugin", { path }),
  install: (path: string) => invoke<InstalledPlugin>("install_plugin", { path }),
  switch: (id: string, on: boolean) => invoke<InstalledPlugin>("switch_plugin", { id, on }),
  goBack: (id: string) => invoke<InstalledPlugin>("plugin_go_back", { id }),
  remove: (id: string) => invoke<void>("remove_plugin", { id }),
  /** From the internet, or copied from `file`. `on` gets the bytes so far. */
  download: (id: string, download: string, file: string | null, on: (bytes: number) => void) => invoke<InstalledPlugin>("plugin_download", { id, download, file, progress: channel(on) }),
  cancelDownload: (id: string, download: string) => invoke<void>("cancel_plugin_job", { name: `download:${id}:${download}` }),
  removeDownload: (id: string, download: string) => invoke<InstalledPlugin>("remove_plugin_download", { id, download }),
  cardTextReader: () => invoke<InstalledPlugin | null>("card_text_reader"),
  readCardText: (ask: CardTextAsk, job: string, on: (p: ReadingProgress) => void) => invoke<TextPart[]>("read_card_text", { ask, job, progress: channel(on) }),
  cancel: (job: string) => invoke<void>("cancel_plugin_job", { name: job }),
  sign: (path: string, out: string) => invoke<PluginManifest>("sign_plugin", { path, out }),
  savePlugin: (name: string) => save({ title: "Save the signed plugin", defaultPath: name, filters: [{ name: "Homebrew plugin", extensions: ["cfplugin"] }] }),
  async pickPlugin(): Promise<string | null> {
    const r = await open({ multiple: false, title: "Install a plugin", filters: [{ name: "Homebrew plugin", extensions: ["cfplugin"] }] });
    return typeof r === "string" ? r : null;
  },
  async pickFile(title: string): Promise<string | null> {
    const r = await open({ multiple: false, title });
    return typeof r === "string" ? r : null;
  },
};
