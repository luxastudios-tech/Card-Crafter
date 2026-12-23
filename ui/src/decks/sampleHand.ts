// Sample hands: deal opening hands from a deck with the game's own numbers
// (hand size, mulligans, cards drawn each turn) and work out how likely a
// card is to turn up. Nothing is played; for that there is the test bench.
import { CARD_LEADER_KEY, type Card, type DeckEntry, type GameRules, type LeaderStats } from "../api/types";

export interface DealRules {
  /** Opening hand before any mulligan. */
  hand: number;
  drawPerTurn: number;
  /** The first player draws on turn 1. */
  firstTurnDraw: boolean;
  /** Extra opening cards for a player who goes second. */
  laterCards: number;
  mulligans: number;
  fewerEachTime: number;
  freeFirst: boolean;
  /** Mulligans draw a full hand, then one card per mulligan goes to the bottom. */
  bottom: boolean;
  /** Cards set aside from the top of the deck before the first turn. */
  setAside: number;
}

/** The game's numbers, with the leader's own where it has some. */
export function dealRules(rules: Pick<GameRules, "setup" | "turn" | "deck">, leader?: Card): DealRules {
  const ls = rules.deck.leader?.leaderStats ? (leader?.values[CARD_LEADER_KEY] as LeaderStats | undefined) : undefined;
  const m = rules.setup.mulligan;
  return {
    hand: ls?.startingHand ?? rules.setup.startingHand,
    drawPerTurn: ls?.drawPerTurn ?? rules.turn.drawPerTurn,
    firstTurnDraw: rules.setup.firstTurnDraw,
    laterCards: rules.setup.laterPlayerCards ?? 0,
    mulligans: m?.max ?? 0,
    fewerEachTime: m?.fewerEachTime ?? 0,
    freeFirst: !!m?.freeFirst,
    bottom: m?.style === "bottom",
    setAside: (rules.setup.openingDeals ?? []).reduce((n, d) => n + d.count, 0),
  };
}

/** The deck as one card id per copy, with the leader's own starting cards. */
export function deckPile(entries: DeckEntry[], leader?: Card, leaderStats = false): string[] {
  const pile = entries.flatMap((e) => Array<string>(Math.max(0, e.count)).fill(e.cardId));
  const ls = leaderStats ? (leader?.values[CARD_LEADER_KEY] as LeaderStats | undefined) : undefined;
  for (const s of ls?.startingCards ?? []) pile.push(...Array<string>(Math.max(0, s.count)).fill(s.cardId));
  return pile;
}

export function shuffled<T>(list: T[], random: () => number = Math.random): T[] {
  const out = [...list];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

export function openingHandSize(r: DealRules, first: boolean, mulligans: number): number {
  const counted = r.freeFirst ? Math.max(0, mulligans - 1) : mulligans;
  return Math.max(0, r.hand + (first ? 0 : r.laterCards) - counted * r.fewerEachTime);
}

export interface Sample {
  first: boolean;
  /** Cards in the order they are drawn. */
  hand: string[];
  deck: string[];
  mulligans: number;
  /** Cards still to put on the bottom before the hand is kept. */
  toBottom: number;
  kept: boolean;
  /** This player's turns taken so far. */
  turn: number;
  /** How many of the hand's cards came with the opening hand. */
  opening: number;
}

export function deal(pile: string[], r: DealRules, first: boolean, mulligans = 0, random: () => number = Math.random): Sample {
  const deck = shuffled(pile, random);
  const hand = deck.splice(0, openingHandSize(r, first, mulligans));
  return { first, hand, deck, mulligans, toBottom: 0, kept: false, turn: 0, opening: hand.length };
}

/** Keep the hand; with bottom-style mulligans cards still have to go to the bottom. */
export function keep(s: Sample, r: DealRules): Sample {
  const toBottom = r.bottom ? Math.min(s.mulligans, s.hand.length) : 0;
  return toBottom > 0 ? { ...s, toBottom } : settle(s, r);
}

export function putOnBottom(s: Sample, index: number, r: DealRules): Sample {
  const next = { ...s, hand: s.hand.filter((_, i) => i !== index), deck: [...s.deck, s.hand[index]], toBottom: s.toBottom - 1 };
  return next.toBottom > 0 ? next : settle(next, r);
}

function settle(s: Sample, r: DealRules): Sample {
  return { ...s, kept: true, toBottom: 0, opening: s.hand.length, deck: s.deck.slice(r.setAside) };
}

/** Take a turn: draw the turn's cards. */
export function nextTurn(s: Sample, r: DealRules): Sample {
  const n = s.turn === 0 && s.first && !r.firstTurnDraw ? 0 : r.drawPerTurn;
  return { ...s, turn: s.turn + 1, hand: [...s.hand, ...s.deck.slice(0, n)], deck: s.deck.slice(n) };
}

/** Cards seen by the end of a turn's draw (turn 0: the opening hand). */
export function seenBy(turn: number, first: boolean, r: DealRules): number {
  const skipped = first && !r.firstTurnDraw ? 1 : 0;
  return openingHandSize(r, first, 0) + Math.max(0, turn - skipped) * r.drawPerTurn;
}

/** Chance of at least one of `copies` cards among `seen` cards of a deck of `size`. */
export function chanceOf(size: number, copies: number, seen: number): number {
  if (copies <= 0 || seen <= 0 || size <= 0) return 0;
  if (seen >= size || copies > size - seen) return 1;
  let none = 1;
  for (let i = 0; i < seen; i++) none *= (size - copies - i) / (size - i);
  return 1 - none;
}
