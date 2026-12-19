// The game's own words for card states (rules: terms), for labels on the
// table and the test bench.
import type { GameTerms } from "../api/types";

const DEFAULTS: Required<GameTerms> = { tapped: "Tapped", untapped: "Untapped", faceDown: "Face down", faceUp: "Face up", cardSet: "Set", colorless: "Colorless" };

/** The word a game uses for a card state. */
export function termFor(terms: GameTerms | undefined, key: keyof GameTerms): string {
  return terms?.[key]?.trim() || DEFAULTS[key];
}

/** What the game calls a set of cards, in the plural ("Sets", "Expansions"). */
export function setsWord(terms: GameTerms | undefined): string {
  const w = termFor(terms, "cardSet");
  return /s$/i.test(w) ? w : `${w}s`;
}

/** The same word in lower case unless the game set its own (kept as written). */
export function termLower(terms: GameTerms | undefined, key: keyof GameTerms): string {
  return terms?.[key]?.trim() || DEFAULTS[key].toLowerCase();
}
