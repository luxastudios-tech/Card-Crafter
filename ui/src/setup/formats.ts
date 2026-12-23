// Formats: other ways to play the game (a quick mode, a leader mode), each
// with its own version of some rules. Mirrors GameRules::use_format in the
// core: a part a format leaves out follows the game's rules.
import type { Deck, GameFormat, GameRules, SetupSnapshot } from "../api/types";

export type FormatPart = "setup" | "turn" | "winConditions" | "deck";
export const FORMAT_PARTS: FormatPart[] = ["setup", "turn", "winConditions", "deck"];

export const mainFormatName = (rules: GameRules) => rules.mainFormat?.trim() || "Standard";

/** A format's name for players; an id the game no longer has gives a plain word for that. */
export function formatName(rules: GameRules, id: string | null | undefined): string {
  if (!id) return mainFormatName(rules);
  return rules.formats?.find((f) => f.id === id)?.name.trim() || "a format the game no longer has";
}

/** The game's rules as a format plays them (the main format for no id or an unknown one). */
export function rulesFor(rules: GameRules, id: string | null | undefined): GameRules {
  const f = id ? rules.formats?.find((x) => x.id === id) : undefined;
  if (!f) return rules;
  return {
    ...rules,
    ...(f.setup ? { setup: f.setup } : {}),
    ...(f.turn ? { turn: f.turn } : {}),
    ...(f.winConditions ? { winConditions: f.winConditions } : {}),
    ...(f.deck ? { deck: f.deck } : {}),
  };
}

/** The project's setup with a format's rules in place of the main ones. */
export function snapFor(snap: SetupSnapshot, id: string | null | undefined): SetupSnapshot {
  const rules = rulesFor(snap.rules, id);
  return rules === snap.rules ? snap : { ...snap, rules };
}

export const hasFormats = (rules: GameRules) => (rules.formats?.length ?? 0) > 0;

/** An id to play or build for: the given one while the game has it, else the main format (""). */
export const liveFormat = (rules: GameRules, id: string | null | undefined): string => (id && rules.formats?.some((f) => f.id === id) ? id : "");

/** The decks built for a format ("" is the main one). A game without formats uses every deck. */
export function decksFor<T extends Pick<Deck, "formatId">>(rules: GameRules, decks: T[], id: string): T[] {
  return hasFormats(rules) ? decks.filter((d) => (d.formatId ?? "") === id) : decks;
}

/** A new format's key: never one another game's format could have by chance, since deck files find formats by it. */
export function newFormatId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(6));
  return `f_${[...bytes].map((b) => b.toString(16).padStart(2, "0")).join("")}`;
}

/** The first free name of the form "Format 2". */
export function newFormatName(rules: GameRules): string {
  const used = new Set([mainFormatName(rules), ...(rules.formats ?? []).map((f) => f.name.trim())].map((n) => n.toLowerCase()));
  for (let n = 2; ; n++) if (!used.has(`format ${n}`)) return `Format ${n}`;
}

/** Change rules seen through a format: parts it sets itself go to the format, and nothing else changes. */
export function setThroughFormat(base: GameRules, id: string, next: GameRules): GameRules {
  const seen = rulesFor(base, id);
  return {
    ...base,
    formats: (base.formats ?? []).map((f) => {
      if (f.id !== id) return f;
      const out: GameFormat = { ...f };
      for (const p of FORMAT_PARTS) if (f[p] && next[p] !== seen[p]) Object.assign(out, { [p]: next[p] });
      return out;
    }),
  };
}
