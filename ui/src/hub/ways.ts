// Small answers the screens of the ready-drawn front end share: who can be
// played against, what a deck is made of, the way through a campaign, the
// step of a reward track. No React here, so it is easy to test.
import { cardTags } from "../setup/tags";
import type { Card, DeckEntry, SetupItem, SetupSnapshot } from "../api/types";
import { assetUrl } from "../api/client";
import type { Campaign, CampaignView, Stop, StopState } from "../campaigns/types";
import type { Track } from "../live/types";
import { opponentChoice, type OpponentData } from "../opponents/model";
import { elementIds, imageAsset, templateForCard } from "../render/resolve";
import { opponentDeck } from "../table/computer";

/** The painting on a card, without its frame. */
export function cardPicture(card: Card | undefined, snap: SetupSnapshot): string | null {
  if (!card) return null;
  for (const c of templateForCard(card, snap)?.data.components ?? []) {
    const id = c.imageField ? imageAsset(c, card) : null;
    if (id && id !== c.imageAssetId) return assetUrl(id);
  }
  return null;
}

/** The card a deck is known by: its leader, or its best one with a painting. */
export function deckFace(deck: { cards: DeckEntry[]; leaderId?: string | null }, cards: Map<string, Card>, snap: SetupSnapshot, rank: (c: Card) => number): Card | undefined {
  const own = [deck.leaderId ?? "", ...deck.cards.map((e) => e.cardId)].flatMap((id) => cards.get(id) ?? []);
  if (deck.leaderId && own[0]?.id === deck.leaderId && cardPicture(own[0], snap)) return own[0];
  return [...own].sort((a, b) => Number(!!cardPicture(b, snap)) - Number(!!cardPicture(a, snap)) || rank(b) - rank(a))[0];
}

/** The elements of a deck, the most used first. */
export function deckElements(deck: { cards: DeckEntry[] }, cards: Map<string, Card>, snap: SetupSnapshot) {
  const n = new Map<string, number>();
  for (const e of deck.cards) for (const id of cards.has(e.cardId) ? elementIds(cards.get(e.cardId)!, snap) : []) n.set(id, (n.get(id) ?? 0) + e.count);
  return [...n].sort((a, b) => b[1] - a[1]).flatMap(([id]) => snap.elements.find((x) => x.id === id) ?? []);
}

export const deckSize = (d: { cards: DeckEntry[] }) => d.cards.reduce((n, e) => n + e.count, 0);

export interface Foe {
  /** What the table calls it. */
  id: string;
  name: string;
  line: string;
  pictureAssetId?: string;
  /** The deck it always brings; missing: the player picks one for it. */
  deck?: string;
  /** Filled in to begin with. */
  suggested?: string;
}

/** Who a player can meet: the two built-in levels, and the creator's opponents marked for free play. */
export function foesOf(snap: SetupSnapshot, decks: { id: string }[]): Foe[] {
  const there = (id: string | null | undefined) => (id && decks.some((d) => d.id === id) ? id : undefined);
  const own = (snap.aiOpponents as SetupItem<OpponentData>[])
    .filter((o) => o.data.freeplay)
    .map((o): Foe => {
      const always = o.data.deck?.type === "always";
      return { id: opponentChoice(o.id), name: o.name, line: o.data.description?.trim() || (o.data.base === "easy" ? "Easy" : "Normal"), pictureAssetId: o.data.iconAssetId, ...(always && there(opponentDeck(o)) ? { deck: there(opponentDeck(o)) } : { suggested: there(opponentDeck(o)) }) };
    });
  return [...own, { id: "easy", name: "Easy", line: "The computer, taking it slow" }, { id: "normal", name: "Normal", line: "The computer at its best" }];
}

export interface Step {
  stop: Stop;
  state: StopState;
}
/** Up to `n` stops of the way, around the one to do next. */
export function wayOf(c: Campaign, view: CampaignView | undefined, n = 7): { steps: Step[]; next: Stop | null; done: number; all: number } {
  const state = new Map(view?.stops.map((s) => [s.id, s.state]));
  const seen = (c.stops ?? []).map((stop, i): Step => ({ stop, state: state.get(stop.id) ?? (i ? "locked" : "open") })).filter((s) => s.state !== "hidden");
  const at = seen.findIndex((s) => s.state === "open");
  const from = Math.max(0, Math.min((at < 0 ? seen.length : at) - 3, seen.length - n));
  return { steps: seen.slice(from, from + n), next: at < 0 ? null : seen[at].stop, done: seen.filter((s) => s.state === "done").length, all: seen.length };
}

/** Where a player stands on a reward track. `level`: prizes reached. */
export function onTrack(t: Track, points: number) {
  const steps = [...(t.steps ?? [])].sort((a, b) => a.points - b.points);
  const next = steps.find((s) => s.points > points);
  const from = [...steps].reverse().find((s) => s.points <= points)?.points ?? 0;
  const part = next ? (points - from) / (next.points - from) : 1;
  return { steps, next, level: steps.filter((s) => s.points <= points).length, part, need: next ? next.points : from };
}

/** Whether a card may lead a deck of this game, as the deck rules read it. */
export function mayLead(card: Card, snap: SetupSnapshot, rarities: string[]): boolean {
  const e = snap.rules.deck.leader?.eligible;
  if (!snap.rules.deck.leader) return false;
  if (e?.cardTypeIds?.length && !e.cardTypeIds.includes(card.cardTypeId)) return false;
  if (e?.rarityIds?.length && !e.rarityIds.some((r) => rarities.includes(r))) return false;
  if (!e?.tags?.length) return true;
  // The words of one-line texts count as tags: "Legendary" as a supertype.
  const texts = (snap.cardTypes.find((t) => t.id === card.cardTypeId)?.data.fields ?? []).flatMap((f) => {
    const v = f.kind === "text" ? card.values[f.id] : undefined;
    return typeof v === "string" ? [v.trim(), ...v.split(/[\s,]+/)] : [];
  });
  const all = new Set([...cardTags(card, snap), ...texts].map((t) => t.toLowerCase()));
  return e.tags.every((t) => all.has(t.trim().toLowerCase()));
}
