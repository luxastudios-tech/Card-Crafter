// Computer opponents a creator designs (AI Opponents). Mirrors
// `setup::opponents` in the core; every setting is optional and one left out
// comes from the base skill. See docs/ai-opponents.md.
import type { Ability, Condition } from "../api/types";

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

export interface PlayStyle {
  aggression?: number;
  caution?: number;
  cardHoarding?: number;
  lifeValue?: number;
  boardValue?: number;
  pressure?: number;
  risk?: number;
  focus?: number;
}

export interface Thinking {
  lookAhead?: number;
  movesCompared?: number;
  reply?: "off" | "simple" | "full";
  timeLimitSecs?: number;
}

export interface OpeningHand {
  keepCards?: string[];
  freeMin?: number;
  freeMax?: number;
}

export interface Responses {
  uses?: "never" | "whenGood" | "worthwhile";
  holdBack?: number;
}

export type Pace = "fast" | "normal" | "slow" | "custom";
export interface Pacing {
  pace?: Pace;
  pauseMs?: number;
}

export type TalkWho = "me" | "opponent" | "anyone";
export type TalkTrigger =
  | { type: "matchStarts" }
  | { type: "turnStarts" }
  | { type: "wins" }
  | { type: "loses" }
  | { type: "cardPlayed"; whose?: TalkWho; cards?: CardFilter }
  | { type: "cardDestroyed"; whose?: TalkWho; cards?: CardFilter }
  | { type: "cardMoved"; zoneId: string; whose?: TalkWho; cards?: CardFilter }
  | { type: "statCrosses"; resourceId: string; whose?: TalkWho; value: number; below?: boolean };

export interface TalkRule {
  when: TalkTrigger;
  lines: string[];
  chance?: number;
  cooldownTurns?: number;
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
  style?: PlayStyle;
  thinking?: Thinking;
  mulligan?: "never" | "whenBad" | "picky";
  handicap?: Handicap;
  deck?: DeckChoice;
  suggestedDeckId?: string;
  /** Players can pick it on the ready-drawn Play screen. */
  freeplay?: boolean;
  cards?: { favorite?: CardFilter; avoid?: CardFilter; neverPlayAvoided?: boolean };
  opening?: OpeningHand;
  responses?: Responses;
  pacing?: Pacing;
  talk?: TalkRule[];
  boss?: BossData;
}

/** What makes it a boss (`setup::boss` in the core). */
export interface BossData {
  resource: string;
  amount?: number;
  perPlayer?: { amount?: number; startCards?: number; cardsPerTurn?: number };
  /** How several players who fight it take turns. Missing: as the game's teams do, else together. */
  turns?: "together" | "alternate";
  abilities?: Ability[];
  phases?: BossPhase[];
}
export type PhaseAt = { kind: "percent"; percent: number } | { kind: "amount"; amount: number };
export interface BossPhase {
  id: string;
  name: string;
  at: PhaseAt;
  line?: string;
  style?: PlayStyle;
  draw?: number;
  summon?: { cardId: string; count: number; zone?: string }[];
  abilities?: Ability[];
}

/** Play style sliders: range, and the words at each end. Left alone, the base skill decides. */
export const STYLE_SLIDERS: { key: keyof PlayStyle; label: string; min: number; max: number; low: string; high: string; help: string }[] = [
  { key: "aggression", label: "Aggression", min: 0, max: 2, low: "Holds back and builds", high: "Attacks and races", help: "How eagerly it attacks and trades." },
  { key: "caution", label: "Caution", min: 0, max: 1, low: "Ignores tricks", high: "Plays around them", help: "How much it plays around sweepers and tricks it can't see." },
  { key: "cardHoarding", label: "Card hoarding", min: 0, max: 2, low: "Empties its hand", high: "Keeps cards", help: "How much it values keeping cards in hand." },
  { key: "lifeValue", label: "Life value", min: 0, max: 2, low: "Careless", high: "Protects it", help: "How much its own standing on the game's goals (such as its Health) matters." },
  { key: "boardValue", label: "Board value", min: 0, max: 2, low: "Low", high: "High", help: "How much it values strength on the table." },
  { key: "pressure", label: "Pressure", min: 0, max: 1, low: "Steady", high: "Pushes hard", help: "How much it pushes when the opponent is close to losing." },
  { key: "risk", label: "Risk appetite", min: -1, max: 1, low: "Plays safe", high: "Loves gambles", help: "Whether it likes coin flips and random draws, or prefers safe plays with the same average." },
  { key: "focus", label: "Focus (3+ players)", min: 0, max: 1, low: "Spreads attention", high: "Goes after the leader", help: "With three or more players: who it goes after." },
];

export const TALK_TRIGGERS: { id: TalkTrigger["type"]; label: string }[] = [
  { id: "matchStarts", label: "The match starts" },
  { id: "turnStarts", label: "Its turn starts" },
  { id: "wins", label: "It wins" },
  { id: "loses", label: "It loses" },
  { id: "cardPlayed", label: "A card is played" },
  { id: "cardDestroyed", label: "A card is destroyed" },
  { id: "cardMoved", label: "A card moves to a zone" },
  { id: "statCrosses", label: "A stat goes past a value" },
];

export const TALK_WHO: { id: TalkWho; label: string }[] = [
  { id: "anyone", label: "Anyone's" },
  { id: "me", label: "Its own" },
  { id: "opponent", label: "Its opponent's" },
];

/** A fresh talk trigger of a type. */
export function newTrigger(type: TalkTrigger["type"], resourceId: string, zoneId: string): TalkTrigger {
  switch (type) {
    case "cardPlayed":
    case "cardDestroyed":
      return { type, whose: "anyone" };
    case "cardMoved":
      return { type, zoneId, whose: "anyone" };
    case "statCrosses":
      return { type, resourceId, whose: "me", value: 0, below: true };
    default:
      return { type };
  }
}

/** Drop empty settings: an empty filter means "any card". */
const emptyFilter = (f?: CardFilter) => !f || ![f.cardIds, f.cardTypeIds, f.elementIds, f.keywordIds].some((x) => x && x.length);

/** Quick check: a few fast background matches (`engine::quick`). */
export interface QuickCheckSetup {
  opponentId: string;
  opponentDeckId?: string;
  /** "easy", "normal" or "opp:<id>". */
  against: string;
  againstDeckId: string;
  games?: number;
  seed?: number;
}
export interface GoalStat {
  label: string;
  met: number;
}
export interface QuickCheckReport {
  name: string;
  against: string;
  games: number;
  wins: number;
  losses: number;
  draws: number;
  unfinished: number;
  averageRounds: number;
  goals: GoalStat[];
  checkpoints: GoalStat[];
  problems: string[];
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
  const prune = <T extends object>(o: T | undefined): T | undefined => {
    if (!o) return undefined;
    const kept = Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined && v !== null && v !== "" && !(Array.isArray(v) && v.length === 0)));
    return Object.keys(kept).length ? (kept as T) : undefined;
  };
  for (const k of ["style", "thinking", "opening", "responses", "pacing"] as const) {
    const v = prune(out[k] as object | undefined);
    if (v) (out as Record<string, unknown>)[k] = v;
    else delete out[k];
  }
  if (out.cards) {
    const c = { ...out.cards };
    if (emptyFilter(c.favorite)) delete c.favorite;
    if (emptyFilter(c.avoid)) delete c.avoid;
    if (!c.neverPlayAvoided) delete c.neverPlayAvoided;
    if (Object.keys(c).length) out.cards = c;
    else delete out.cards;
  }
  if (out.talk) {
    out.talk = out.talk
      .map((r) => {
        const when = { ...r.when } as TalkTrigger & { cards?: CardFilter };
        if ("cards" in when && emptyFilter(when.cards)) delete when.cards;
        return { ...r, when, lines: r.lines.map((l) => l.trim()).filter(Boolean) };
      })
      .filter((r) => r.lines.length > 0);
    if (out.talk.length === 0) delete out.talk;
  }
  if (out.boss) {
    const b = { ...out.boss };
    b.perPlayer = prune(Object.fromEntries(Object.entries(b.perPlayer ?? {}).filter(([, n]) => n)));
    b.phases = b.phases?.map((p) => {
      const line = p.line?.trim();
      return { ...prune({ ...p, line, draw: p.draw || undefined, style: prune(p.style), summon: p.summon?.filter((c) => c.cardId) })!, id: p.id, name: p.name.trim(), at: p.at };
    });
    out.boss = { ...prune(b), resource: b.resource };
  }
  if (out.deck?.type === "always") delete out.suggestedDeckId;
  if (!out.suggestedDeckId) delete out.suggestedDeckId;
  if (!out.freeplay) delete out.freeplay;
  return out;
}

/** The value an opponent picker stores for a seat: "", a level, or `opp:<id>`. */
export type SeatChoice = "" | BaseSkill | `opp:${string}`;

export const opponentChoice = (id: string): SeatChoice => `opp:${id}`;
export const choiceOpponentId = (c: SeatChoice | string): string | null => (typeof c === "string" && c.startsWith("opp:") ? c.slice(4) : null);
