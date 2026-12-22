// Calls for the creator's own tools: card notes, saved searches, where a card
// is used, find and replace, and deck versions.
import { call } from "../api/client";
import type { Deck, DeckEntry } from "../api/types";

export interface Todo {
  text: string;
  done: boolean;
}
/** What the creator wrote about a card for themselves. Never published. */
export interface CardNotes {
  text: string;
  todos: Todo[];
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

export const studioApi = {
  cardNotes: () => call<Record<string, CardNotes>>("card_notes"),
  saveCardNotes: (id: string, notes: CardNotes) => call<CardNotes>("save_card_notes", { id, notes }),
  document: <T>(key: string) => call<T | null>("studio_document", { key }),
  saveDocument: (key: string, data: unknown) => call<void>("save_studio_document", { key, data }),
  whereUsed: (id: string) => call<UsePlace[]>("card_where_used", { id }),
  findReplace: (query: FindReplaceQuery, only: ChangeRef[] | null, commit: boolean) => call<FindReplaceReport>("find_replace_cards", { query, only, commit }),
  deckVersions: (deckId: string) => call<DeckVersion[]>("deck_versions", { deckId }),
  /** Without a version the note goes on the deck as it is now. */
  noteDeckVersion: (deckId: string, version: number | null, note: string) => call<void>("note_deck_version", { deckId, version, note }),
  restoreDeckVersion: (deckId: string, version: number) => call<Deck>("restore_deck_version", { deckId, version }),
};
