// A pack filled by a filter ("Fire Units tagged Dragon"): the same rules as
// the engine (setup/pack_filter.rs), and the filter in words. No React.
import type { Card, PackFilter, SetupSnapshot } from "../api/types";
import { idsOf, keywordsOf } from "../decks/filters";
import { costOf } from "../routes/DeckStats";
import { cardTags } from "../setup/tags";

const key = (tag: string) => tag.trim().toLowerCase();

/** Whether a card fits: every list that is not empty needs a match. */
export function fitsFilter(card: Card, snap: SetupSnapshot, f: PackFilter): boolean {
  if (f.exclude?.includes(card.id)) return false;
  if (f.cardTypeIds?.length && !f.cardTypeIds.includes(card.cardTypeId)) return false;
  const type = snap.cardTypes.find((t) => t.id === card.cardTypeId);
  if (!type) return false;
  const any = (have: string[], wanted: string[] | undefined) => !wanted?.length || have.some((id) => wanted.includes(id));
  const elements = idsOf(card, type, "element");
  if (!any(elements, f.elementIds)) return false;
  if (f.onlyElements && f.elementIds?.length && !elements.every((id) => f.elementIds!.includes(id))) return false;
  if (!any(idsOf(card, type, "rarity"), f.rarityIds) || !any(idsOf(card, type, "cardSet"), f.setIds)) return false;
  if (f.tags?.length && !any(cardTags(card, snap).map(key), f.tags.map(key))) return false;
  if (f.keywordIds?.length && !any(keywordsOf(card, type, snap), f.keywordIds)) return false;
  if (f.minCost != null || f.maxCost != null) {
    const { has, amounts } = costOf(card, type);
    if (!has) return false;
    const total = Object.values(amounts).reduce((a, b) => a + b, 0);
    if ((f.minCost != null && total < f.minCost) || (f.maxCost != null && total > f.maxCost)) return false;
  }
  return true;
}

/** Without empty parts, so an untouched filter saves as `{}`. */
export function tidyFilter(f: PackFilter): PackFilter {
  const out = Object.fromEntries(Object.entries(f).filter(([, v]) => (Array.isArray(v) ? v.length : v != null && v !== false))) as PackFilter;
  if (!out.elementIds) delete out.onlyElements;
  return out;
}

/** Whether the filter asks for anything (cards left out by hand aside). */
export const hasConditions = (f: PackFilter) => Object.keys(tidyFilter({ ...f, exclude: undefined })).length > 0;

const either = (words: string[]) => (words.length < 2 ? (words[0] ?? "") : `${words.slice(0, -1).join(", ")} or ${words[words.length - 1]}`);

/** "Rare Fire Unit cards tagged Dragon, cost 2 to 4"; "Every card" without conditions. */
export function filterText(f: PackFilter, snap: SetupSnapshot): string {
  if (!hasConditions(f)) return "Every card";
  const names = (ids: string[] | undefined, items: { id: string; name: string }[] | undefined) => either((ids ?? []).map((id) => items?.find((x) => x.id === id)?.name ?? "missing"));
  const words = [names(f.rarityIds, snap.rarities), `${f.onlyElements && f.elementIds?.length ? "only " : ""}${names(f.elementIds, snap.elements)}`, names(f.cardTypeIds, snap.cardTypes), "cards"].filter(Boolean).join(" ");
  const [lo, hi] = [f.minCost ?? null, f.maxCost ?? null];
  const cost = lo !== null && hi !== null ? (lo === hi ? `cost ${lo}` : `cost ${lo} to ${hi}`) : lo !== null ? `cost ${lo} or more` : hi !== null ? `cost ${hi} or less` : "";
  const text = [
    [words, f.tags?.length && `tagged ${either(f.tags)}`, f.keywordIds?.length && `with ${names(f.keywordIds, snap.keywords)}`, f.setIds?.length && `from ${names(f.setIds, snap.cardSets)}`].filter(Boolean).join(" "),
    cost,
  ]
    .filter(Boolean)
    .join(", ");
  return text[0].toUpperCase() + text.slice(1);
}
