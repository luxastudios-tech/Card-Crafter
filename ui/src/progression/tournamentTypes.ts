// Tournaments (mirrors the core's setup::tournaments and tournament).
import type { Backing } from "../hub/types";
import type { LimitedView } from "../api/types";
import type { Price, Reward } from "./goalTypes";

export type TournamentFormat = "bracket" | "roundRobin";
export type TournamentDecks = "own" | "sealed" | "draft";

export interface Prize {
  /** This place or better. */
  place: number;
  rewards: Reward[];
}

export interface TournamentRules {
  id: string;
  name: string;
  description?: string;
  imageAssetId?: string;
  format: TournamentFormat;
  /** Everyone, the player included. */
  players: number;
  decks: TournamentDecks;
  /** 1, 3 or 5 games a match. */
  bestOf: number;
  easy?: boolean;
  /** Creator-made opponents that take part. */
  opponents?: string[];
  entry?: Price;
  prizes?: Prize[];
  /** What the table looks like in its matches; missing: the game's own table. */
  tableBackground?: Backing;
}

export interface PairingView {
  /** Players by index; missing: nobody, so the other goes on. */
  sides: [number | null, number | null];
  wins: [number, number];
  games: number;
  winner?: number;
}

export interface Standing {
  entrant: number;
  place: number;
  won: number;
  lost: number;
  gamesWon: number;
  gamesLost: number;
}

export interface TournamentView {
  id: string;
  format: TournamentFormat;
  decks: TournamentDecks;
  bestOf: number;
  /** The first is the player, whose name is empty. */
  players: string[];
  rounds: PairingView[][];
  roundCount: number;
  round: number;
  /** Round robin only. */
  standings: Standing[];
  next?: { rival: number; score: [number, number]; game: number };
  place?: number;
  /** Sealed and draft: the player's cards and deck. */
  event?: LimitedView;
}

export interface TournamentsState {
  current?: TournamentView;
  /** Newest first. */
  history: { id: string; name: string; place: number; players: number; at: string }[];
}
