// Card tags: free words in cards' tag fields (and choice fields' values) ("Treasure", "Fish", "Raccoon").
// The game's rules can keep settings for a tag (an optional color and a
// note), matched by name ignoring case. Pure functions, no React.
import type { GameRules, SetupSnapshot, TagInfo } from "../api/types";

interface TaggedCard {
  cardTypeId: string;
  values: Record<string, unknown>;
}

const key = (name: string) => name.trim().toLowerCase();

/** Every tag of the card, in field order, without repeats: tag-list fields and choice (dropdown) fields, as the engine counts them. */
export function cardTags(card: TaggedCard, snap: Pick<SetupSnapshot, "cardTypes">): string[] {
  const ty = snap.cardTypes.find((t) => t.id === card.cardTypeId)?.data;
  const out: string[] = [];
  const seen = new Set<string>();
  for (const f of ty?.fields ?? []) {
    if (f.kind !== "tags" && f.kind !== "choice") continue;
    const v = card.values[f.id];
    const list = Array.isArray(v) ? v : typeof v === "string" ? [v] : [];
    for (const t of list) {
      if (typeof t !== "string" || !t.trim() || seen.has(key(t))) continue;
      seen.add(key(t));
      out.push(t.trim());
    }
  }
  return out;
}

/** The rules' settings for a tag, if it has any. */
export function tagInfo(rules: Pick<GameRules, "tags">, name: string): TagInfo | undefined {
  const k = key(name);
  return rules.tags?.find((t) => key(t.name) === k);
}

/** The color of the card's first tag that has one, or undefined. */
export function cardTagColor(card: TaggedCard, snap: Pick<SetupSnapshot, "cardTypes" | "rules">): string | undefined {
  for (const t of cardTags(card, snap)) {
    const c = tagInfo(snap.rules, t)?.color;
    if (c) return c;
  }
  return undefined;
}

export interface TagUse {
  name: string;
  /** Cards that have the tag. */
  cards: number;
  info?: TagInfo;
}

/** Tags the cards use, plus tags with saved settings, sorted by name. */
export function tagsInUse(cards: TaggedCard[], snap: Pick<SetupSnapshot, "cardTypes" | "rules">): TagUse[] {
  const byKey = new Map<string, TagUse>();
  for (const c of cards) {
    for (const t of cardTags(c, snap)) {
      const u = byKey.get(key(t));
      if (u) u.cards += 1;
      else byKey.set(key(t), { name: t, cards: 1 });
    }
  }
  for (const info of snap.rules.tags ?? []) {
    const u = byKey.get(key(info.name));
    if (u) u.info = info;
    else byKey.set(key(info.name), { name: info.name, cards: 0, info });
  }
  return [...byKey.values()].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base" }));
}

/** The rules' tag list with `name`'s settings changed (color undefined = no color); an entry with nothing set is dropped. */
export function withTagInfo(list: TagInfo[] | undefined, name: string, change: Partial<TagInfo>): TagInfo[] {
  const k = key(name);
  const old = list?.find((t) => key(t.name) === k);
  const next: TagInfo = { ...(old ?? { name: name.trim() }), ...change };
  // An emptied color box still means "has a color" (it is checked before saving).
  if (next.color === undefined) delete next.color;
  if (!next.description?.trim()) delete next.description;
  const rest = (list ?? []).filter((t) => key(t.name) !== k);
  return next.color !== undefined || next.description ? [...rest, next] : rest;
}
