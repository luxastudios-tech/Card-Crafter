// Picks which cards a pack holds: elements, tags, types, rarities, keywords,
// sets and cost. Used by the Card packs screen and the pack generator.
import { useMemo, useState } from "react";
import type { Card, PackFilter, SetupSnapshot } from "../api/types";
import { Check, NumberInput } from "../setup/controls";
import { tagsInUse } from "../setup/tags";
import { termFor } from "../table/terms";
import { tidyFilter } from "./filter";

type ListKey = "elementIds" | "tags" | "cardTypeIds" | "rarityIds" | "keywordIds" | "setIds";
/** Longer lists get a search box. */
const LONG = 14;

function Group({ label, items, value, onChange, disabled }: { label: string; items: { id: string; name: string }[]; value: string[]; onChange: (v: string[]) => void; disabled?: boolean }) {
  const [find, setFind] = useState("");
  // What the filter names but the game no longer has can still be taken off.
  const all = [...items, ...value.filter((v) => !items.some((x) => x.id === v)).map((id) => ({ id, name: label === "Tags" ? id : "Missing" }))];
  if (!all.length) return null;
  const q = find.trim().toLowerCase();
  const shown = q ? all.filter((x) => value.includes(x.id) || x.name.toLowerCase().includes(q)) : all;
  return (
    <div className="pack-filter-group" role="group" aria-label={label}>
      <span className="small muted">
        {label}
        {value.length > 0 && ` (${value.length})`}
      </span>
      <div className="pack-filter-items">
        {all.length > LONG && <input type="search" aria-label={`Find in ${label}`} placeholder={`Find ${label.toLowerCase()}`} value={find} onChange={(e) => setFind(e.target.value)} />}
        {shown.map((x) => (
          <Check key={x.id} label={x.name} checked={value.includes(x.id)} disabled={disabled} onChange={(on) => onChange(on ? [...value, x.id] : value.filter((v) => v !== x.id))} />
        ))}
      </div>
    </div>
  );
}

export function FilterEditor({ label, value: f, cards, snap, disabled, onChange }: { label: string; value: PackFilter; cards: Card[]; snap: SetupSnapshot; disabled?: boolean; onChange: (f: PackFilter) => void }) {
  const tags = useMemo(() => {
    const list = tagsInUse(cards, snap).map((t) => ({ id: t.name, name: t.name }));
    // A tag the filter spells in another case is the same tag.
    return list.map((t) => ({ ...t, id: f.tags?.find((x) => x.toLowerCase() === t.id.toLowerCase()) ?? t.id }));
  }, [cards, snap, f.tags]);
  const set = (patch: Partial<PackFilter>) => onChange(tidyFilter({ ...f, ...patch }));
  const group = (key: ListKey, name: string, items: { id: string; name: string }[]) => <Group label={name} items={items} value={f[key] ?? []} disabled={disabled} onChange={(v) => set({ [key]: v })} />;
  const cost = (v: number | null) => (v === null ? undefined : Math.max(0, Math.min(1000, Math.round(v))));
  const crossed = f.minCost != null && f.maxCost != null && f.minCost > f.maxCost;
  return (
    <div className="pack-filter" role="group" aria-label={label}>
      {group("elementIds", "Elements", snap.elements)}
      {!!f.elementIds?.length && <Check label="Leave out cards that also have another element" checked={!!f.onlyElements} disabled={disabled} onChange={(onlyElements) => set({ onlyElements })} />}
      {group("tags", "Tags", tags)}
      {group("cardTypeIds", "Card types", snap.cardTypes)}
      {group("rarityIds", "Rarities", snap.rarities)}
      {group("keywordIds", "Keywords", snap.keywords)}
      {group("setIds", termFor(snap.rules.terms, "cardSet"), snap.cardSets ?? [])}
      <div className="row wrap">
        <NumberInput label="Lowest cost" value={f.minCost ?? null} allowEmpty min={0} disabled={disabled} onChange={(v) => set({ minCost: cost(v) })} />
        <NumberInput label="Highest cost" value={f.maxCost ?? null} allowEmpty min={0} disabled={disabled} onChange={(v) => set({ maxCost: cost(v) })} />
      </div>
      {crossed && <p className="small danger-text">The lowest cost is above the highest, so no card fits.</p>}
    </div>
  );
}
