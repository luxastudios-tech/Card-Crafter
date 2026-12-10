// Computer opponents a creator designs (AI Opponents). Mirrors
// `setup::opponents` in the core; every setting is optional and one left out
// comes from the base skill. See docs/ai-opponents.md.
import type { Condition } from "../api/types";

export type BaseSkill = "easy" | "normal";
export type WinIntent = "playToWin" | "goalsFirst" | "ignoreWin" | "avoidWin";
export type GoalTarget = "me" | "opponents" | "leader";

export interface CardFilter {
  cardIds?: string[];
  cardTypeIds?: string[];
  elementIds?: string[];
  keywordIds?: string[];
}

export type GoalKind =
  | { type: "reach"; resourceId: string; value: number }
  | { type: "keepAbove"; resourceId: string; value: number }
  | { type: "keepBelow"; resourceId: string; value: number }
  | { type: "lead"; resourceId: string; margin?: number }
  | { type: "control"; zoneId: string; count: number; cards?: CardFilter }
  | { type: "zoneAtMost"; zoneId: string; count: number }
  | { type: "condition"; condition: Condition };

export type CustomGoal = GoalKind & {
  target?: GoalTarget;
  weight?: number;
  fromRound?: number;
  toRound?: number;
};

export interface RuleGoalTweak {
  key: string;
  weight?: number;
  off?: boolean;
}

export interface Checkpoint {
  round: number;
  value: number;
  weight?: number;
}

export type IfMissed = "moveOn" | "keepTrying" | "giveUp" | "switchToWinning";
export type AfterLast = "hold" | "stop" | "switchToWinning";

export interface StagedGoal {
  resourceId: string;
  target?: GoalTarget;
  checkpoints: Checkpoint[];
  ifMissed?: IfMissed;
  afterLast?: AfterLast;
  count?: "rounds" | "ownTurns";
}

export interface Mistakes {
  on: boolean;
  rate?: number;
  size?: number;
  fewerWhenLosing?: boolean;
  neverBlunderTheGame?: boolean;
}

export interface Handicap {
  start?: Record<string, number>;
  perTurn?: Record<string, number>;
  startPools?: Record<string, number>;
  perTurnPools?: Record<string, number>;
  startCards?: number;
  cardsPerTurn?: number;
  fromRound?: number;
}

export type DeckChoice = { type: "playerChooses" } | { type: "always"; deckId: string };

export interface OpponentData {
  description?: string;
  iconAssetId?: string;
  hidden?: boolean;
  base?: BaseSkill;
  win?: WinIntent;
  avoidLosing?: boolean;
  winWeight?: number;
  ruleGoals?: RuleGoalTweak[];
  goals?: CustomGoal[];
  staged?: StagedGoal[];
  mistakes?: Mistakes;
  style?: Record<string, number>;
  thinking?: Record<string, unknown>;
  mulligan?: "never" | "whenBad" | "picky";
  handicap?: Handicap;
  deck?: DeckChoice;
  suggestedDeckId?: string;
  cards?: { favorite?: CardFilter; avoid?: CardFilter; neverPlayAvoided?: boolean };
}

/** What the screen shows beside the editor (from the core). */
export interface OpponentPreview {
  summary: string[];
  ruleGoals: { key: string; label: string }[];
  warnings: string[];
}

export const WIN_INTENTS: { id: WinIntent; label: string; help: string }[] = [
  { id: "playToWin", label: "Play to win", help: "The game's win and loss conditions are its main goals." },
  { id: "goalsFirst", label: "Play for its goals, take the win if it's there", help: "Its own goals come first, but it never passes up a move that wins on the spot." },
  { id: "ignoreWin", label: "Ignore the win", help: "It plays only for its own goals. It still defends unless \"Avoid losing\" is off." },
  { id: "avoidWin", label: "Avoid winning", help: "It never makes a move that wins the match. For tutorials, sparring partners and survival modes." },
];

export const GOAL_TYPES: { id: GoalKind["type"]; label: string }[] = [
  { id: "reach", label: "Reach a value" },
  { id: "keepAbove", label: "Keep at or above a value" },
  { id: "keepBelow", label: "Keep at or below a value" },
  { id: "lead", label: "Lead the other players" },
  { id: "control", label: "Have cards in a zone" },
  { id: "zoneAtMost", label: "Keep a zone small" },
];

export const TARGETS: { id: GoalTarget; label: string }[] = [
  { id: "me", label: "Itself" },
  { id: "opponents", label: "Its opponents" },
  { id: "leader", label: "The leading opponent" },
];

export const IF_MISSED: { id: IfMissed; label: string }[] = [
  { id: "moveOn", label: "Move on to the next checkpoint" },
  { id: "keepTrying", label: "Keep trying until it's met" },
  { id: "giveUp", label: "Give up on this goal" },
  { id: "switchToWinning", label: "Switch to playing to win" },
];

export const AFTER_LAST: { id: AfterLast; label: string }[] = [
  { id: "hold", label: "Hold the final target" },
  { id: "stop", label: "Stop caring about it" },
  { id: "switchToWinning", label: "Switch to playing to win" },
];

/** Weight choices shown as words (any number from 0 to 5 is allowed). */
export const WEIGHTS: { value: number; label: string }[] = [
  { value: 0.5, label: "Low" },
  { value: 1, label: "Normal" },
  { value: 2, label: "High" },
  { value: 4, label: "Very high" },
];

/** A new opponent's settings, starting from a built-in level. */
export function newOpponent(base: BaseSkill): OpponentData {
  return { description: "", base, win: "playToWin", avoidLosing: true, winWeight: 1, deck: { type: "playerChooses" } };
}

/** A fresh goal of a type, using the game's first resource or zone. */
export function newGoal(type: GoalKind["type"], resourceId: string, zoneId: string): CustomGoal {
  switch (type) {
    case "reach":
    case "keepAbove":
    case "keepBelow":
      return { type, resourceId, value: 0, target: "me", weight: 1 };
    case "lead":
      return { type, resourceId, margin: 0, target: "me", weight: 1 };
    case "control":
      return { type, zoneId, count: 1, target: "me", weight: 1 };
    case "zoneAtMost":
      return { type, zoneId, count: 2, target: "opponents", weight: 1 };
    default:
      return { type: "reach", resourceId, value: 0, target: "me", weight: 1 };
  }
}

/** Remove empty handicap entries before saving. */
export function tidy(d: OpponentData): OpponentData {
  const out: OpponentData = { ...d };
  if (out.handicap) {
    const h: Handicap = {};
    const clean = (m?: Record<string, number>) => {
      const e = Object.entries(m ?? {}).filter(([, n]) => Number.isFinite(n) && n !== 0);
      return e.length ? Object.fromEntries(e) : undefined;
    };
    h.start = clean(out.handicap.start);
    h.perTurn = clean(out.handicap.perTurn);
    h.startPools = clean(out.handicap.startPools);
    h.perTurnPools = clean(out.handicap.perTurnPools);
    if (out.handicap.startCards) h.startCards = out.handicap.startCards;
    if (out.handicap.cardsPerTurn) h.cardsPerTurn = out.handicap.cardsPerTurn;
    if (out.handicap.fromRound && out.handicap.fromRound > 1) h.fromRound = out.handicap.fromRound;
    const kept = Object.fromEntries(Object.entries(h).filter(([, v]) => v !== undefined)) as Handicap;
    if (Object.keys(kept).length) out.handicap = kept;
    else delete out.handicap;
  }
  if (out.ruleGoals) {
    out.ruleGoals = out.ruleGoals.filter((t) => t.off || (t.weight !== undefined && t.weight !== 1));
    if (out.ruleGoals.length === 0) delete out.ruleGoals;
  }
  if (out.deck?.type === "always") delete out.suggestedDeckId;
  if (!out.suggestedDeckId) delete out.suggestedDeckId;
  return out;
}

/** The value an opponent picker stores for a seat: "", a level, or `opp:<id>`. */
export type SeatChoice = "" | BaseSkill | `opp:${string}`;

export const opponentChoice = (id: string): SeatChoice => `opp:${id}`;
export const choiceOpponentId = (c: SeatChoice | string): string | null => (typeof c === "string" && c.startsWith("opp:") ? c.slice(4) : null);
