// What the assistant is told about the open game: names and ids, and only
// what reading a card's text needs.
import type { SetupSnapshot } from "../api/types";
import { healthField } from "../effects/abilityLibrary";
import type { Option } from "../effects/controls";
import { lifeResource } from "../setup/commonKeywords";

interface Named {
  id: string;
  name: string;
}
export interface GameFacts {
  cardTypes: (Named & { fights: boolean; leaves: boolean })[];
  elements: Named[];
  resources: Named[];
  keywords: Named[];
  stats: Named[];
  health: string | null;
  life: string | null;
  hand: string | null;
  discard: string | null;
  discardName: string | null;
  play: string | null;
  playName: string | null;
  deck: string | null;
  cards: Named[];
}
export interface CardTextAsk {
  text: string;
  cardName: string;
  cardType: string;
  game: GameFacts;
}

const named = (list: Named[]): Named[] => list.map(({ id, name }) => ({ id, name }));

/** `cards`: the project's cards; only the ones the text names are sent. */
export function gameFacts(snap: SetupSnapshot, cards: Option[], text: string): GameFacts {
  const health = healthField(snap) || null;
  const zone = (role: string) => snap.rules.zones.find((z) => z.role === role);
  const stats: Named[] = [];
  for (const t of snap.cardTypes) for (const f of t.data.fields) if (f.kind === "number" && !stats.some((s) => s.id === f.id)) stats.push({ id: f.id, name: f.label });
  const low = text.toLowerCase();
  return {
    cardTypes: snap.cardTypes.map((t) => ({ id: t.id, name: t.name, fights: t.data.fields.some((f) => f.id === health), leaves: !!t.data.afterPlay })),
    elements: named(snap.elements),
    resources: named(snap.resources),
    keywords: named(snap.keywords),
    stats,
    health,
    life: lifeResource(snap),
    hand: zone("hand")?.id ?? null,
    discard: zone("discard")?.id ?? null,
    discardName: zone("discard")?.name ?? null,
    play: zone("play")?.id ?? null,
    playName: zone("play")?.name ?? null,
    deck: zone("deck")?.id ?? null,
    cards: cards
      .filter((c) => c.label.length > 2 && low.includes(c.label.toLowerCase()))
      .slice(0, 20)
      .map((c) => ({ id: c.value, name: c.label })),
  };
}
