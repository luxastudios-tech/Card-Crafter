// Search and filters over a card list: the packs' contents, the shop's shelf.
import { useMemo, useState } from "react";
import type { Card, SetupSnapshot } from "../api/types";
import { termFor } from "../table/terms";
import { cardRarity, cardSetId } from "./model";

/** Search and filter a card list by name, type and rarity. */
export function useCardFilter(cards: Card[], snap: SetupSnapshot | null) {
  const [search, setSearch] = useState("");
  const [typeId, setTypeId] = useState("");
  const [rarityId, setRarityId] = useState("");
  const [setId, setSetId] = useState("");
  const shown = useMemo(() => {
    const q = search.trim().toLowerCase();
    return cards.filter(
      (c) =>
        (!q || c.name.toLowerCase().includes(q)) &&
        (!typeId || c.cardTypeId === typeId) &&
        (!rarityId || (snap && cardRarity(c, snap) === rarityId)) &&
        (!setId || (snap && cardSetId(c, snap) === setId)),
    );
  }, [cards, snap, search, typeId, rarityId, setId]);
  const sets = snap?.cardSets ?? [];
  const setWord = termFor(snap?.rules.terms, "cardSet");
  const controls = (
    <div className="row wrap">
      <input type="search" aria-label="Search cards" placeholder="Search cards" value={search} onChange={(e) => setSearch(e.target.value)} />
      <select aria-label="Card type" value={typeId} onChange={(e) => setTypeId(e.target.value)}>
        <option value="">All types</option>
        {snap?.cardTypes.map((t) => (
          <option key={t.id} value={t.id}>
            {t.name}
          </option>
        ))}
      </select>
      {snap && snap.rarities.length > 0 && (
        <select aria-label="Rarity" value={rarityId} onChange={(e) => setRarityId(e.target.value)}>
          <option value="">Any rarity</option>
          {snap.rarities.map((r) => (
            <option key={r.id} value={r.id}>
              {r.name}
            </option>
          ))}
        </select>
      )}
      {sets.length > 0 && (
        <select aria-label={setWord} value={setId} onChange={(e) => setSetId(e.target.value)}>
          <option value="">Any {setWord.toLowerCase()}</option>
          {sets.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      )}
    </div>
  );
  return { shown, controls };
}
