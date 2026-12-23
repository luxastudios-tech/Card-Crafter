// Words, defaults and tidying for tournaments. No React here.
import type { GameRules } from "../api/types";
import type { TournamentDecks, TournamentFormat, TournamentRules } from "./tournamentTypes";

export const MIN_PLAYERS = 3;
export const maxPlayers = (d: TournamentDecks) => (d === "draft" ? 8 : 16);

export const FORMATS: { format: TournamentFormat; label: string; about: string }[] = [
  { format: "bracket", label: "Bracket", about: "Lose a match and you are out. The last one left wins." },
  { format: "roundRobin", label: "Round robin", about: "Everyone plays everyone. The most matches won wins." },
];
export const DECKS: { decks: TournamentDecks; label: string; about: string }[] = [
  { decks: "own", label: "Players' own decks", about: "The player brings one of their decks to each match. Rivals bring the game's premade decks." },
  { decks: "sealed", label: "Sealed", about: "Everyone opens packs for the tournament and builds a deck from them." },
  { decks: "draft", label: "Draft", about: "Everyone drafts cards at one table and builds a deck from them." },
];

export const newTournament = (n: number): TournamentRules => ({ id: crypto.randomUUID(), name: `Tournament ${n}`, format: "bracket", players: 8, decks: "own", bestOf: 1 });

/** 1st, 2nd, 11th. */
export function ordinal(n: number): string {
  const end = n % 100 >= 11 && n % 100 <= 13 ? "th" : (["th", "st", "nd", "rd"][n % 10] ?? "th");
  return `${n}${end}`;
}

/** "Bracket, 8 players, best of 3, sealed". */
export function tournamentText(t: Pick<TournamentRules, "format" | "players" | "bestOf" | "decks">): string {
  const format = FORMATS.find((f) => f.format === t.format)!.label;
  const decks = { own: "bring your own deck", sealed: "sealed", draft: "draft" }[t.decks];
  return `${format}, ${t.players} players, ${t.bestOf === 1 ? "one game a match" : `best of ${t.bestOf}`}, ${decks}`;
}

/** "Final", "Semifinals", "Round 2". */
export function roundName(format: TournamentFormat, round: number, count: number): string {
  const left = count - round;
  if (format === "bracket" && left <= 3) return ["Final", "Semifinals", "Quarterfinals"][left - 1];
  return `Round ${round + 1}`;
}

/** Why players could not enter; null when it works. */
export function tournamentProblem(rules: GameRules, t: TournamentRules, premadeDecks: number): string | null {
  const l = rules.packs?.limited;
  if (!t.name.trim()) return "It needs a name.";
  if (t.decks === "sealed" && !l?.sealed?.packs?.length) return "Choose the packs of a sealed event first: Card packs, Sealed and draft. Sealed events themselves can stay off.";
  if (t.decks === "draft" && !l?.draft?.rounds?.length) return "Choose the packs of a draft first: Card packs, Sealed and draft. Drafts themselves can stay off.";
  if (t.decks === "own" && premadeDecks === 0) return "Rivals play the premade decks you publish, and this project has no decks yet.";
  const places = (t.prizes ?? []).map((p) => p.place);
  if (new Set(places).size < places.length) return "Two prizes are for the same place.";
  if (places.some((p) => p > t.players)) return `There are only ${t.players} places.`;
  return null;
}

export function tidyTournament(t: TournamentRules): TournamentRules {
  const out: TournamentRules = { ...t, name: t.name.trim(), description: t.description?.trim() };
  if (!out.description) delete out.description;
  if (!out.imageAssetId) delete out.imageAssetId;
  if (!out.easy) delete out.easy;
  if (!out.opponents?.length) delete out.opponents;
  if (!out.entry?.amount) delete out.entry;
  else if (!out.entry.currency) out.entry = { amount: out.entry.amount };
  if (!out.prizes?.length) delete out.prizes;
  return out;
}
