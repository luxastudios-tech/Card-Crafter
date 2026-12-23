// A deck as plain text, one card per line ("3 Ember Scout"), the way decks
// are shared in messages and forums: writing it and reading it back.
import type { Card, DeckEntry, SetupSnapshot } from "../api/types";

/** The deck as text: the leader first, then the cards by card type. */
export function deckToText(deck: { cards: DeckEntry[]; leaderId?: string | null }, cards: Map<string, Card>, snap: SetupSnapshot, leaderLabel = "Leader"): string {
  const out: string[] = [];
  const leader = deck.leaderId ? cards.get(deck.leaderId) : undefined;
  if (leader) out.push(`${leaderLabel}: ${leader.name}`, "");
  for (const t of snap.cardTypes) {
    const list = deck.cards.filter((e) => e.count > 0 && cards.get(e.cardId)?.cardTypeId === t.id);
    if (!list.length) continue;
    out.push(`# ${t.name} (${list.reduce((n, e) => n + e.count, 0)})`);
    for (const e of list) out.push(`${e.count} ${cards.get(e.cardId)!.name}`);
    out.push("");
  }
  return out.join("\n").trimEnd();
}

export interface ReadDeck {
  cards: DeckEntry[];
  /** Undefined when the text names no leader. */
  leaderId?: string;
  /** Lines that name no card of the game, as typed. */
  unknown: string[];
  /** Names that several cards have; the first one was taken. */
  unsure: string[];
}

const norm = (s: string) => s.normalize("NFKC").toLowerCase().replace(/[\u2018\u2019\u02bc]/g, "'").replace(/[\u201c\u201d]/g, '"').replace(/[\u2013\u2014]/g, "-").replace(/\s+/g, " ").trim();

/**
 * Read a pasted list. Understood: "3 Ember Scout", "3x Ember Scout",
 * "Ember Scout x3" and "Ember Scout" (one copy), with "-" or "*" in front.
 * Blank lines, "#" and "//" lines and headings ("Units (12):") are skipped.
 * "Leader: Name" (or the game's own word) sets the leader. A card whose own
 * name starts with a number or ends like "x3" is found by its full name first.
 */
export function readDeckText(text: string, all: Card[], leaderLabel = "Leader"): ReadDeck {
  const byName = new Map<string, Card[]>();
  for (const c of all) {
    const k = norm(c.name);
    byName.set(k, [...(byName.get(k) ?? []), c]);
  }
  const counts = new Map<string, number>();
  const out: ReadDeck = { cards: [], unknown: [], unsure: [] };
  const find = (name: string): Card | undefined => {
    const hits = byName.get(norm(name));
    if (hits && hits.length > 1 && !out.unsure.includes(hits[0].name)) out.unsure.push(hits[0].name);
    return hits?.[0];
  };
  const leaderWords = ["leader", "commander", norm(leaderLabel)];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim().replace(/^[-*•]\s+/, "");
    if (!line || line.startsWith("#") || line.startsWith("//")) continue;
    const colon = line.indexOf(":");
    if (colon > 0 && leaderWords.includes(norm(line.slice(0, colon))) && !byName.has(norm(line))) {
      const name = line.slice(colon + 1).trim().replace(/^1\s*[x×]?\s+/i, "");
      if (!name) continue;
      const c = find(name);
      if (c) out.leaderId = c.id;
      else out.unknown.push(line);
      continue;
    }
    let card = byName.has(norm(line)) ? find(line) : undefined;
    let count = 1;
    if (!card) {
      const front = /^(\d{1,3})\s*[x×]?\s+(.+)$/i.exec(line) ?? /^(\d{1,3})[x×](.+)$/i.exec(line);
      const back = /^(.+?)\s*(?:[x×]\s*(\d{1,3})|\((\d{1,3})\))$/i.exec(line);
      if (front && byName.has(norm(front[2]))) {
        card = find(front[2]);
        count = Number(front[1]);
      } else if (back && byName.has(norm(back[1]))) {
        card = find(back[1]);
        count = Number(back[2] ?? back[3]);
      } else if (!front && /:$|^[^\d].*\(\d+\)$/.test(line)) {
        // A heading such as "Units:" or "Units (12)".
        continue;
      }
    }
    if (!card) out.unknown.push(line);
    else if (count > 0) counts.set(card.id, Math.min(99, (counts.get(card.id) ?? 0) + count));
  }
  out.cards = [...counts].map(([cardId, count]) => ({ cardId, count }));
  return out;
}
