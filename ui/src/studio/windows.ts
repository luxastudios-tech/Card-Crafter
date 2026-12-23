// Extra windows of the studio. Every window shows the same project; a window
// that changes something tells the others, which then refresh or offer to.
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** False in tests and in a plain browser. */
const inApp = () => "__TAURI_INTERNALS__" in window;
const ownLabel = () => (inApp() ? getCurrentWindow().label : "main");
export const isSideWindow = () => ownLabel() !== "main";

/** What another window did. */
export type Change =
  /** Cards, decks, templates, setup… */
  | "data"
  /** Notes, statuses, plans and names in a history: beside the content itself. */
  | "notes"
  /** The app's settings. */
  | "settings"
  /** Another project is open, or none, or its details changed. */
  | "project"
  | { screen: string };

interface Sent {
  from: string;
  change: Change;
}

const SWITCHES = new Set(["open_project", "close_project", "create_project", "create_project_from_addon", "create_project_from_kit", "restore_backup"]);
/** Commands that leave the project itself alone, though their names read as if not. */
const ELSEWHERE = new Set(["create_backup", "create_publisher_key", "restore_publisher_key", "rename_publisher", "remove_recent", "import_project", "duplicate_project", "save_test_replay", "delete_test_replay", "add_match_note"]);
const NOTES = new Set(["save_studio_document", "save_card_notes", "set_card_status", "save_card_board", "note_card_state", "note_deck_version", "create_checkpoint", "rename_checkpoint", "delete_checkpoint"]);
const CHANGES = /^(save|create|delete|remove|rename|duplicate|import|restore|set|trash|empty|bulk|apply|add|update|install|publish_template|reorder|promote|accept|adopt|copy|keep|note|find_replace|generator_(create|undo|clear|save|delete|import))(_|$)/;

/** What a command that just worked means for the other windows. */
export function changeOf(cmd: string, args?: Record<string, unknown>): Change | null {
  if (SWITCHES.has(cmd) || cmd === "update_project") return "project";
  if (cmd === "update_settings") return "settings";
  if (NOTES.has(cmd)) return "notes";
  if (ELSEWHERE.has(cmd) || !CHANGES.test(cmd)) return null;
  // A preview of a change is not one.
  if (args?.commit === false || (args?.options as { commit?: boolean } | undefined)?.commit === false) return null;
  return "data";
}

const send = (change: Change) => void emit("homebrew-change", { from: ownLabel(), change } satisfies Sent).catch(() => undefined);

/** Tells the other windows about a command that changed something. */
export function tellOthers(cmd: string, args?: Record<string, unknown>): void {
  if (!inApp()) return;
  const change = changeOf(cmd, args);
  if (!change) return;
  send(change);
  // The extra windows belong to the project that was open.
  if (SWITCHES.has(cmd)) void invoke("close_side_windows").catch(() => undefined);
}

/** Runs `fn` when another window changed something. Returns an unsubscribe function. */
export function onOtherWindow(fn: (change: Change) => void): () => void {
  if (!inApp()) return () => undefined;
  const own = ownLabel();
  const off = listen<Sent>("homebrew-change", (e) => e.payload.from !== own && fn(e.payload.change));
  off.catch(() => undefined);
  return () => void off.then((f) => f(), () => undefined);
}

/** Opens a screen ("/cards/…") in a window of its own. */
export const openWindow = (path: string) => invoke<void>("open_window", { path });

export const nameWindow = (title: string) => void (inApp() && getCurrentWindow().setTitle(title).catch(() => undefined));

/** Says this window now shows a screen only one window can have. */
export const claimScreen = (screen: string) => inApp() && send({ screen });
