// Calls for the creator's own tools: card notes, saved searches, where a card
// is used, find and replace, and deck versions.
import { call } from "../api/client";
import type { Card, CardImportReport, CardQuery, Deck, DeckEntry, FieldKind } from "../api/types";
import type { FinishPlan, FinishRequest } from "../decks/FinishDeckDialog";

export interface Todo {
  text: string;
  done: boolean;
}
/** What the creator wrote about a card for themselves. Never published. */
export interface CardNotes {
  text: string;
  todos: Todo[];
  /** The card's column on the status board. Moved with `setCardStatus`; saving notes leaves it alone. */
  status?: string;
}
/** A step cards go through while they are made. */
export interface BoardColumn {
  id: string;
  name: string;
}

export interface UsePlace {
  kind: "deck" | "card" | "setup" | "pack" | "rules";
  id?: string;
  name: string;
  /** How it is used ("3 copies", "leader"); for setup items, what kind of item it is. */
  detail: string;
}

export interface FindReplaceQuery {
  find: string;
  replace: string;
  matchCase: boolean;
  wholeWords: boolean;
  /** Look in card names too. */
  names: boolean;
  /** Only these cards; empty: every card. */
  ids: string[];
}
export interface ChangeRef {
  cardId: string;
  place: string;
}
export interface TextChange extends ChangeRef {
  cardName: string;
  label: string;
  before: string;
  after: string;
}
export interface FindReplaceReport {
  changes: TextChange[];
  cards: number;
  problems: string[];
}

export interface DeckVersion {
  id: number;
  note: string;
  createdAt: string;
  name: string;
  description: string;
  cards: DeckEntry[];
  leaderId: string | null;
}

/** A card as it was after an earlier save. */
export interface CardState {
  id: number;
  note: string;
  savedAt: string;
  card: Card;
}

export interface SheetPreview {
  /** Names of the workbook's sheets; one empty name for a text file. */
  sheets: string[];
  sheet: number;
  /** Row the headings are in, counted from 1. */
  headerRow: number;
  headers: string[];
  /** The first rows below the headings. */
  sample: string[][];
  rows: number;
}
export type ExistingCard = "keep" | "update" | "add";
export interface SheetImport {
  sheet: number;
  headerRow: number;
  /** target: "name", "type", "id" or "field:<key>". */
  columns: { column: number; target: string }[];
  cardTypeId: string | null;
  existing: ExistingCard;
  commit: boolean;
}

/** Something that needs attention, and why. */
export interface Trouble {
  id: string;
  name: string;
  problems: string[];
}
export interface ProjectHealth {
  /** Cards that would not save as they are. */
  cards: Trouble[];
  decks: Trouble[];
  missingFiles: string[];
}

/** A moment of the card library the creator gave a name. */
export interface Checkpoint {
  id: number;
  name: string;
  createdAt: string;
  cards: number;
}
export interface CheckpointComparison {
  changed: { before: Card; now: Card }[];
  /** `inTrash` false: deleted for good. */
  gone: { before: Card; inTrash: boolean }[];
  added: Card[];
  unchanged: number;
}

export interface GridColumn {
  /** A field's id, or "$name". */
  id: string;
  label: string;
  kind: FieldKind | null;
  required: boolean;
  /** False for abilities, artwork and X rules: those open the card editor. */
  editable: boolean;
  options: string[];
  /** Several entries fit, with ";" between them. */
  many: boolean;
}
export interface GridRow {
  id: string;
  cells: Record<string, string>;
  /** Asset ids of picture columns. */
  images: Record<string, string>;
}
export interface CardGrid {
  columns: GridColumn[];
  rows: GridRow[];
}
/** Changed cells by card and column. `was`: what the cell said then. */
export type GridEdits = Record<string, Record<string, { was: string; text: string }>>;
export interface CellProblem {
  id: string;
  column: string | null;
  message: string;
}

export const studioApi = {
  grid: (typeId: string, query: CardQuery) => call<CardGrid>("card_grid", { typeId, query }),
  /** Checks the cells; with `commit`, saves the cards without a problem. */
  saveGrid: (edits: GridEdits, commit: boolean) => call<{ problems: CellProblem[]; fine: string[] }>("save_card_grid", { edits: Object.entries(edits).map(([id, cells]) => ({ id, cells })), commit }),
  checkpoints: () => call<Checkpoint[]>("checkpoints"),
  createCheckpoint: (name: string) => call<Checkpoint>("create_checkpoint", { name }),
  renameCheckpoint: (id: number, name: string) => call<void>("rename_checkpoint", { id, name }),
  deleteCheckpoint: (id: number, confirmed: boolean) => call<void>("delete_checkpoint", { id, confirmed }),
  compareCheckpoint: (id: number) => call<CheckpointComparison>("compare_checkpoint", { id }),
  restoreCheckpointCards: (id: number, cards: string[]) => call<{ restored: string[]; failed: Trouble[] }>("restore_checkpoint_cards", { id, cards }),
  health: () => call<ProjectHealth>("project_health"),
  finishDeck: (request: FinishRequest) => call<FinishPlan>("finish_deck", { request }),
  cardNotes: () => call<Record<string, CardNotes>>("card_notes"),
  saveCardNotes: (id: string, notes: CardNotes) => call<CardNotes>("save_card_notes", { id, notes }),
  document: <T>(key: string) => call<T | null>("studio_document", { key }),
  saveDocument: (key: string, data: unknown) => call<void>("save_studio_document", { key, data }),
  whereUsed: (id: string) => call<UsePlace[]>("card_where_used", { id }),
  findReplace: (query: FindReplaceQuery, only: ChangeRef[] | null, commit: boolean) => call<FindReplaceReport>("find_replace_cards", { query, only, commit }),
  readSheet: (file: string, sheet: number, headerRow: number | null) => call<SheetPreview>("read_card_sheet", { file, sheet, headerRow }),
  importSheet: (file: string, options: SheetImport, confirmed: boolean) => call<CardImportReport>("import_card_sheet", { file, options, confirmed }),
  board: () => call<BoardColumn[]>("card_board"),
  saveBoard: (columns: BoardColumn[]) => call<BoardColumn[]>("save_card_board", { columns }),
  /** `null` takes the cards off the board. */
  setCardStatus: (ids: string[], status: string | null) => call<void>("set_card_status", { ids, status }),
  /** Newest first; the card as it is now is not in the list. */
  cardHistory: (id: string) => call<CardState[]>("card_history", { id }),
  noteCardState: (id: string, entry: number, note: string) => call<void>("note_card_state", { id, entry, note }),
  restoreCardState: (id: string, entry: number) => call<Card>("restore_card_state", { id, entry }),
  deckVersions: (deckId: string) => call<DeckVersion[]>("deck_versions", { deckId }),
  /** Without a version the note goes on the deck as it is now. */
  noteDeckVersion: (deckId: string, version: number | null, note: string) => call<void>("note_deck_version", { deckId, version, note }),
  restoreDeckVersion: (deckId: string, version: number) => call<Deck>("restore_deck_version", { deckId, version }),
};
