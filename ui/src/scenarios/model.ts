// Scenarios: boards a creator sets up by hand and starts matches from
// (`setup::scenario` in the core).
import { call } from "../api/client";
import type { BoardSpace, Card, SetupItem, SetupSnapshot, Zone } from "../api/types";
import type { PuzzleData } from "../puzzles/model";
import { tidyTutorial, type TutorialData } from "../tutorials/model";
import type { MatchPlace } from "../table/matchTools";

export interface ScenarioPlayer {
  /** Resource id -> amount; the others keep their starting amount. */
  resources?: Record<string, number>;
  /** Element id -> amount in the player's pool. */
  pools?: Record<string, number>;
  /** A saved deck, shuffled under the cards placed in the deck zone. */
  deckId?: string;
  /** Cards drawn from the deck on top of the placed hand. */
  draw?: number;
  /** Kept from a saved board; the editor does not change them. */
  playsThisTurn?: Record<string, number>;
  uses?: Record<string, number>;
  costChanges?: unknown[];
  replacements?: unknown[];
  turnDraws?: number;
}

export interface ScenarioCard {
  cardId: string;
  /** The player whose zone it is in (for a shared zone: its owner). */
  player?: number;
  zone: string;
  copies?: number;
  /** Names the card inside the scenario, so others can attach to it. */
  key?: number;
  attachedTo?: number;
  owner?: number;
  controller?: number;
  leader?: boolean;
  tapped?: boolean;
  faceDown?: boolean;
  counters?: Record<string, number>;
  /** Values that replace the printed ones. */
  values?: Record<string, unknown>;
  x?: number;
  token?: boolean;
  /** Kept from a saved board. */
  changes?: unknown[];
  used?: string[];
  copiedFrom?: string;
  controlBase?: number;
  fromSecondary?: boolean;
  /** A market's card that belongs to nobody. */
  common?: boolean;
  memory?: Record<string, unknown>;
  /** The space of the board it stands on. Missing: the first free one. */
  place?: BoardSpace;
  /** It came into play this turn, so with the combat system it can't attack yet. */
  justArrived?: boolean;
}

export interface ScenarioData {
  description?: string;
  turn: number;
  activePlayer: number;
  /** Missing: the turn begins as usual. */
  phase?: string;
  players?: ScenarioPlayer[];
  /** Within a zone, the first one is on top. */
  cards?: ScenarioCard[];
  scratch?: Record<string, unknown>;
  /** Match-wide states: the position of the value, or the number. The others start as the rules say. */
  states?: Record<string, number>;
  /** Players solve this board by winning before the turn ends. */
  puzzle?: PuzzleData;
  /** Leads new players through a match step by step. */
  tutorial?: TutorialData;
}

export type Scenario = SetupItem<ScenarioData>;

export const newScenario = (snap: SetupSnapshot): ScenarioData => ({
  turn: 1,
  activePlayer: 0,
  ...(snap.rules.phases.length > 0 ? { phase: mainPhase(snap) } : {}),
  players: [],
  cards: [],
});

/** The phase a new scenario starts in: the first one a turn does not begin with. */
function mainPhase(snap: SetupSnapshot): string {
  const p = snap.rules.phases;
  return (p.find((x) => /main|play|action/i.test(`${x.id} ${x.name}`)) ?? p[Math.min(1, p.length - 1)]).id;
}

export const scenarioApi = {
  /** Save the running match's board as a new scenario. `step`: the step being looked back at. */
  fromMatch: (place: MatchPlace, name: string, step: number | null) => call<Scenario>("save_match_as_scenario", { place, name, step }),
};

export function uniqueName(base: string, taken: string[]): string {
  const lower = taken.map((t) => t.toLowerCase());
  let name = base.slice(0, 60);
  for (let n = 2; lower.includes(name.toLowerCase()); n++) name = `${base.slice(0, 55)} ${n}`;
  return name;
}

export const playerOf = (d: ScenarioData, p: number): ScenarioPlayer => d.players?.[p] ?? {};

export function setPlayer(d: ScenarioData, p: number, patch: Partial<ScenarioPlayer>): ScenarioData {
  const players = [...(d.players ?? [])];
  while (players.length <= p) players.push({});
  players[p] = { ...players[p], ...patch };
  return { ...d, players };
}

/** One zone of the board: a player's own, or a shared one (`player` null). */
export interface Place {
  zone: Zone;
  player: number | null;
}

export function places(snap: SetupSnapshot): Place[] {
  const order: Record<string, number> = { play: 0, hand: 1, deck: 2, discard: 3, other: 4 };
  const zones = [...snap.rules.zones].sort((a, b) => (order[a.role] ?? 5) - (order[b.role] ?? 5));
  const own = zones.filter((z) => !z.shared);
  return [
    ...Array.from({ length: snap.rules.players }, (_, player) => own.map((zone) => ({ zone, player }))).flat(),
    ...zones.filter((z) => z.shared).map((zone) => ({ zone, player: null })),
  ];
}

/** Indexes into `cards` of the cards shown in a place, in order. Attached cards show with the card they are on. */
export function cardsAt(d: ScenarioData, at: Place): number[] {
  const cards = d.cards ?? [];
  const root = (c: ScenarioCard): ScenarioCard => {
    let r = c;
    for (let n = 0; r.attachedTo !== undefined && n < cards.length; n++) r = cards.find((x) => x.key === r.attachedTo) ?? { ...r, attachedTo: undefined };
    return r;
  };
  return cards.flatMap((c, i) => {
    const r = root(c);
    return r.zone === at.zone.id && (at.player === null || (r.player ?? 0) === at.player) ? [i] : [];
  });
}

export const countAt = (d: ScenarioData, at: Place) => cardsAt(d, at).reduce((n, i) => n + (d.cards![i].copies ?? 1), 0);

const plain = (c: ScenarioCard) => Object.keys(c).every((k) => ["cardId", "player", "zone", "copies"].includes(k));

/** Put a card on the bottom of a place; one more copy when it is already last there. */
export function addCard(d: ScenarioData, cardId: string, zone: string, player: number): ScenarioData {
  const cards = [...(d.cards ?? [])];
  const same = cards.reduce((at, c, i) => (c.zone === zone && (c.player ?? 0) === player ? i : at), -1);
  if (same >= 0 && cards[same].cardId === cardId && plain(cards[same])) {
    cards[same] = { ...cards[same], copies: (cards[same].copies ?? 1) + 1 };
  } else {
    cards.push({ cardId, player, zone });
  }
  return { ...d, cards };
}

export function setCard(d: ScenarioData, i: number, patch: Partial<ScenarioCard>): ScenarioData {
  return { ...d, cards: (d.cards ?? []).map((c, n) => (n === i ? { ...c, ...patch } : c)) };
}

/** Take a placed card off the board; cards attached to it stay, on their own. */
export function removeCard(d: ScenarioData, i: number): ScenarioData {
  const gone = d.cards?.[i];
  if (!gone) return d;
  return {
    ...d,
    cards: (d.cards ?? [])
      .filter((_, n) => n !== i)
      .map((c) => (gone.key !== undefined && c.attachedTo === gone.key ? { ...c, attachedTo: gone.attachedTo, zone: gone.zone, player: gone.player } : c)),
  };
}

/** Move a card one place up or down among the cards of its zone. */
export function shiftCard(d: ScenarioData, i: number, by: -1 | 1, at: Place): { data: ScenarioData; index: number } {
  const here = cardsAt(d, at);
  const other = here[here.indexOf(i) + by];
  if (other === undefined) return { data: d, index: i };
  const cards = [...(d.cards ?? [])];
  [cards[i], cards[other]] = [cards[other], cards[i]];
  return { data: { ...d, cards }, index: other };
}

/** Cards that `i` can be attached to: single cards that are not on it already. */
export function hostsFor(d: ScenarioData, i: number): number[] {
  const cards = d.cards ?? [];
  const under = (n: number): boolean => {
    let c: ScenarioCard | undefined = cards[n];
    for (let k = 0; c && k <= cards.length; k++) {
      if (c === cards[i]) return true;
      const on: number | undefined = c.attachedTo;
      c = on === undefined ? undefined : cards.find((x) => x.key === on);
    }
    return false;
  };
  return cards.flatMap((c, n) => ((c.copies ?? 1) === 1 && !under(n) ? [n] : []));
}

export function attach(d: ScenarioData, i: number, host: number | null): ScenarioData {
  if (host === null) return setCard(d, i, { attachedTo: undefined });
  const cards = d.cards ?? [];
  const key = cards[host].key ?? 1 + Math.max(0, ...cards.map((c) => c.key ?? 0));
  return setCard(setCard(d, host, { key }), i, { attachedTo: key, zone: cards[host].zone, player: cards[host].player });
}

export const hasAttached = (d: ScenarioData, c: ScenarioCard) => c.key !== undefined && (d.cards ?? []).some((x) => x.attachedTo === c.key);

/** Something a saved board brought along names this card. */
const namedByChanges = (d: ScenarioData) => (d.cards ?? []).some((c) => (c.changes?.length ?? 0) > 0 || !!c.memory) || (d.players ?? []).some((p) => (p.costChanges?.length ?? 0) + (p.replacements?.length ?? 0) > 0);

/** The document as it is saved: no empty settings, no names nothing uses. */
export function tidy(d: ScenarioData): ScenarioData {
  const keep = namedByChanges(d);
  const clean = <T extends object>(o: T): T =>
    Object.fromEntries(
      Object.entries(o).filter(([k, v]) => {
        if (v === undefined || v === null || v === false || v === "") return false;
        if (k === "copies") return v !== 1;
        if (Array.isArray(v)) return v.length > 0;
        if (typeof v === "object") return Object.keys(v).length > 0;
        return true;
      }),
    ) as T;
  const players = (d.players ?? []).map((p) => {
    const c = clean(p);
    if (!c.draw) delete c.draw;
    if (!c.turnDraws) delete c.turnDraws;
    return c;
  });
  while (players.length > 0 && Object.keys(players[players.length - 1]).length === 0) players.pop();
  const cards = (d.cards ?? []).map((c) => {
    const out = clean(c);
    out.player = c.player ?? 0;
    if (out.key !== undefined && !keep && !hasAttached(d, c)) delete out.key;
    return out;
  });
  const { players: _p, cards: _c, puzzle, tutorial, ...rest } = d;
  return { ...clean(rest), ...(puzzle ? { puzzle: clean(puzzle) } : {}), ...(tutorial ? { tutorial: tidyTutorial(tutorial) } : {}), turn: d.turn, activePlayer: d.activePlayer, ...(players.length ? { players } : {}), ...(cards.length ? { cards } : {}) };
}

/** Whether a player's deck comes from the scenario, so none is picked at the start. */
export function bringsDeck(d: ScenarioData, player: number, snap: SetupSnapshot): boolean {
  if (playerOf(d, player).deckId) return true;
  const deck = snap.rules.zones.find((z) => z.role === "deck")?.id;
  return (d.cards ?? []).some((c) => (c.player ?? 0) === player && c.zone === deck);
}

/** Placed cards that are no longer in the game. */
export function missingCards(d: ScenarioData, cards: Map<string, Card>): number {
  return (d.cards ?? []).filter((c) => !cards.has(c.cardId.replace(/#back$/, ""))).length;
}

/** "Turn 5, Player 1's Main phase": where a scenario starts. */
export function whenText(d: ScenarioData, snap: SetupSnapshot): string {
  const phase = snap.rules.phases.find((p) => p.id === d.phase)?.name;
  return `Turn ${d.turn}, ${phase ? `Player ${d.activePlayer + 1}'s ${phase} phase` : `the start of Player ${d.activePlayer + 1}'s turn`}`;
}
