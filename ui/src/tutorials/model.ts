// Tutorials: scenarios that lead a new player through a match step by step
// (`setup::tutorial` and `engine::tutorial` in the core).
import { call } from "../api/client";
import type { Ability, BenchView, BoardSpace, Card, SetupSnapshot, Viewer } from "../api/types";
import type { ScenarioCard, ScenarioData } from "../scenarios/model";

export type TutorialButton = "nextPhase" | "endTurn" | "pass" | "draw" | "fightOn";

export type TutorialPoint = { type: "card"; cardId: string; player: number } | { type: "zone"; zone: string; player: number } | { type: "player"; player: number } | { type: "button"; button: TutorialButton };

export type TutorialPick = { type: "card"; cardId: string; player: number } | { type: "player"; player: number } | { type: "answer"; index: number };

/** What was paid and used when a move was recorded; kept as it is. */
interface Paid {
  payment?: string[];
  poolPayment?: Record<string, number>;
}

/** A move, naming cards by card and not by their number in one match. */
export type TutorialMove =
  | ({ type: "play"; cardId: string; zone?: string; space?: BoardSpace; onto?: string; x?: number; faceDown?: boolean; materials?: string[] } & Paid)
  | ({ type: "activate"; cardId: string; ability: string; x?: number } & Paid)
  | { type: "choose"; picks?: TutorialPick[] }
  | { type: "nextPhase" }
  | { type: "endTurn" }
  | { type: "pass" }
  | { type: "draw" }
  | { type: "reveal"; cardId: string }
  | { type: "discard"; cardId: string }
  | { type: "buy"; cardId: string }
  | { type: "attack"; cardId: string; target?: TutorialPick }
  | { type: "stayBack"; cardId: string }
  | { type: "block"; cardId: string; attacker?: string; none?: boolean }
  | { type: "splitDamage"; cardId: string; amounts: number[] }
  | { type: "fightOn" }
  | { type: "handOver"; player: number };

export interface TutorialStep {
  text?: string;
  /** Missing: whatever the move uses. */
  point?: TutorialPoint;
  /** Missing: the player presses Next. */
  wait?: TutorialMove;
  /** Anything may be done until then. */
  free?: boolean;
  /** Read before the opponent goes on. */
  early?: boolean;
}

export interface ScriptedMove {
  turn: number;
  /** Missing: Player 2. */
  player?: number;
  action: TutorialMove;
}

/** What makes a scenario a tutorial. */
export interface TutorialData {
  steps?: TutorialStep[];
  script?: ScriptedMove[];
  ending?: string;
  /** Written by an export; kept as it is. */
  order?: number;
}

export type Spot = { type: "card"; instance: number } | { type: "zone"; zone: string; owner: number | null } | { type: "player"; player: number } | { type: "button"; button: TutorialButton };

/** The tutorial being played, as part of a match's view. */
export interface TutorialView {
  id: string;
  name: string;
  /** Steps done. */
  step: number;
  steps: number;
  state: "waiting" | "read" | "move" | "aside" | "stuck" | "done";
  text?: string;
  free: boolean;
  point?: Spot;
  /** Where the card goes. */
  to?: Spot;
}

export interface TutorialCheck {
  /** The first step (from 0) that does not work. */
  problem?: { step: number; why: string };
  /** Steps before which something no step is about has to be answered. */
  asides?: number[];
}

export const tutorialApi = {
  start: (id: string) => call<BenchView>("start_tutorial", { id }),
  next: (viewer: Viewer) => call<BenchView>("tutorial_next", { viewer }),
  check: (id: string) => call<TutorialCheck>("check_tutorial", { id }),
  record: (id: string, computer: boolean) => call<BenchView>("record_tutorial", { id, computer }),
  /** Make the moves on the test bench the steps; answers how many there are. */
  keepMoves: () => call<number>("keep_tutorial_moves"),
};

export const hasTutorials = (snap: Pick<SetupSnapshot, "scenarios">) => (snap.scenarios ?? []).some((s) => !!(s.data as ScenarioData).tutorial);

/** What the game table does around a tutorial: Homebrew and Homebrew Player each have one. */
export interface TutorialHost {
  start(id: string): Promise<BenchView>;
  next(viewer: Viewer): Promise<BenchView>;
  /** The last step is done: remember it, and say which tutorial comes next. */
  done?(id: string): Promise<{ next: string | null }>;
  leave(id: string): void;
  leaveLabel: string;
}

export const MOVE_LABELS: Record<TutorialMove["type"], string> = {
  play: "Play a card",
  activate: "Use an ability",
  choose: "Answer a question",
  nextPhase: "Next phase",
  endTurn: "End turn",
  pass: "Pass",
  draw: "Draw",
  reveal: "Turn a card face up",
  discard: "Discard a card",
  buy: "Buy a card",
  attack: "Attack with a card",
  stayBack: "Take a card out of the attack",
  block: "Block with a card",
  splitDamage: "Split damage among blockers",
  fightOn: "Go on with the attack",
  handOver: "Let a teammate act",
};
const FIGHT_MOVES: TutorialMove["type"][] = ["attack", "stayBack", "block", "splitDamage", "fightOn"];

/** The kinds of moves this game has, and the one picked. Splitting damage and letting a teammate act can only be recorded. */
export const moveKinds = (snap: SetupSnapshot, now?: TutorialMove["type"]) =>
  (Object.keys(MOVE_LABELS) as TutorialMove["type"][]).filter((t) => t === now || (t !== "splitDamage" && t !== "handOver" && (t !== "buy" || !!snap.rules.markets?.length) && (!FIGHT_MOVES.includes(t) || !!snap.rules.combat?.system)));

export const BUTTON_LABELS: Record<TutorialButton, string> = { nextPhase: "Next phase", endTurn: "End turn", pass: "Pass", draw: "Draw", fightOn: "Attack, or done blocking" };

/** The abilities of a card a player can use, its own and its type's. */
export function usableAbilities(card: Card | undefined, snap: SetupSnapshot): { id: string; name: string }[] {
  if (!card) return [];
  const type = snap.cardTypes.find((t) => t.id === card.cardTypeId);
  const own = (type?.data.fields ?? []).filter((f) => f.kind === "abilities").flatMap((f) => (Array.isArray(card.values[f.id]) ? (card.values[f.id] as Ability[]) : []));
  return [...own, ...(type?.data.abilities ?? [])].filter((a) => a.trigger.event === "activated").map((a, i) => ({ id: a.id, name: a.name?.trim() || `Ability ${i + 1}` }));
}

/** A move of this kind, keeping the card when both name one. */
export function moveOf(type: TutorialMove["type"], from: TutorialMove | undefined, cards: Card[], snap: SetupSnapshot): TutorialMove {
  const cardId = from && "cardId" in from ? from.cardId : (cards[0]?.id ?? "");
  switch (type) {
    case "play":
    case "reveal":
    case "discard":
    case "buy":
    case "attack":
    case "stayBack":
    case "block":
      return { type, cardId };
    case "splitDamage":
      return from?.type === type ? from : { type, cardId, amounts: [] };
    case "handOver":
      return from?.type === type ? from : { type, player: 2 };
    case "activate":
      return withCard({ type, cardId, ability: "" }, cardId, cards, snap);
    default:
      return { type };
  }
}

/** The same kind of move with another card: nothing recorded for the old one stays. */
export function withCard(m: TutorialMove, cardId: string, cards: Card[], snap: SetupSnapshot): TutorialMove {
  if (m.type === "activate") return { type: "activate", cardId, ability: usableAbilities(cards.find((c) => c.id === cardId), snap)[0]?.id ?? "" };
  if (m.type === "splitDamage") return { ...m, cardId };
  if ("cardId" in m) return { type: m.type, cardId } as TutorialMove;
  return m;
}

/** What a recorded answer picks, in words. */
export function picksText(picks: TutorialPick[], nameOf: (cardId: string) => string): string {
  if (picks.length === 0) return "nothing";
  return picks.map((p) => (p.type === "card" ? nameOf(p.cardId) : p.type === "player" ? `Player ${p.player + 1}` : `answer ${p.index + 1}`)).join(" and ");
}

/** The tutorial as it is saved: no empty settings. */
export function tidyTutorial(t: TutorialData): TutorialData {
  const steps = (t.steps ?? []).map((s) => ({
    text: s.text ?? "",
    ...(s.point ? { point: s.point } : {}),
    ...(s.wait ? { wait: s.wait } : {}),
    ...(s.free ? { free: true } : {}),
    ...(s.early && !s.wait ? { early: true } : {}),
  }));
  const script = (t.script ?? []).map((m) => ({ turn: m.turn, ...(m.player && m.player !== 1 ? { player: m.player } : {}), action: m.action }));
  return { ...(steps.length ? { steps } : {}), ...(script.length ? { script } : {}), ...(t.ending?.trim() ? { ending: t.ending } : {}), ...(t.order !== undefined ? { order: t.order } : {}) };
}

/**
 * Put two decks on the board in one fixed order: shuffled once now, and the
 * starting hand drawn from the top. Cards placed in the decks before go.
 */
export function withDecks(d: ScenarioData, decks: string[][], deckZone: string, startingHand: number, random: () => number = Math.random): ScenarioData {
  const cards: ScenarioCard[] = (d.cards ?? []).filter((c) => !(c.zone === deckZone && decks[c.player ?? 0]?.length));
  const players = [...(d.players ?? [])];
  decks.forEach((ids, player) => {
    if (!ids.length) return;
    const mixed = [...ids];
    for (let i = mixed.length - 1; i > 0; i--) {
      const j = Math.floor(random() * (i + 1));
      [mixed[i], mixed[j]] = [mixed[j], mixed[i]];
    }
    for (const cardId of mixed) {
      const last = cards[cards.length - 1];
      // Neighbours that are the same card share a row.
      if (last && last.cardId === cardId && last.player === player && last.zone === deckZone && last.key === undefined) cards[cards.length - 1] = { ...last, copies: (last.copies ?? 1) + 1 };
      else cards.push({ cardId, player, zone: deckZone });
    }
    while (players.length <= player) players.push({});
    players[player] = { ...players[player], deckId: undefined, draw: startingHand };
  });
  return { ...d, cards, players };
}
