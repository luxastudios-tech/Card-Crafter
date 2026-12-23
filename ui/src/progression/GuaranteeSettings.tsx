// The studio's "Guaranteed pulls" for one pack: promise rarities in every
// pack, or within a number of packs.
import type { CardPack, SetupSnapshot } from "../api/types";
import { Check, NumberInput } from "../setup/controls";
import { MAX_GUARANTEES, MAX_GUARANTEE_PACKS, guaranteeText, newGuarantee } from "./model";
import type { PullGuarantee } from "./types";

const clamp = (v: number | null, min: number, max: number) => Math.max(min, Math.min(max, Math.round(v ?? min)));

export function GuaranteeSettings({ pack, snap, onChange, disabled, inPack }: { pack: CardPack; snap: SetupSnapshot; onChange: (p: CardPack) => void; disabled?: boolean; /** Rarities the pack has cards of. */ inPack: Set<string> }) {
  const list = pack.guarantees ?? [];
  const set = (next: PullGuarantee[]) => {
    const p: CardPack = { ...pack, guarantees: next };
    if (!next.length) delete p.guarantees;
    onChange(p);
  };
  const edit = (i: number, patch: Partial<PullGuarantee>) => set(list.map((g, j) => (j === i ? { ...g, ...patch } : g)));
  if (!snap.rarities.length) return <p className="small muted">Guarantees promise rarities. This game has none yet: add them under Game setup, Rarities.</p>;
  return (
    <div className="stack" role="group" aria-label="Guaranteed pulls">
      <p className="small muted">
        Promise a rarity in every pack, or within a number of packs. A rarity with a weight of 0 then comes only through its guarantee. Players see each promise under the pack, and packs opened count toward it until it comes true.
      </p>
      {list.map((g, i) => {
        const missing = !g.rarityIds.some((r) => inPack.has(r));
        return (
          <fieldset key={g.id} className="stack tight" aria-label={`Guarantee ${i + 1}`}>
            <div className="row wrap" role="group" aria-label={`Guarantee ${i + 1} rarities`}>
              {snap.rarities.map((r) => (
                <Check key={r.id} label={r.name} checked={g.rarityIds.includes(r.id)} disabled={disabled} onChange={(on) => edit(i, { rarityIds: on ? [...g.rarityIds, r.id] : g.rarityIds.filter((x) => x !== r.id) })} />
              ))}
            </div>
            <div className="row wrap">
              <NumberInput label="Cards promised" value={g.count} min={1} max={pack.cardsPerPack} disabled={disabled} onChange={(v) => edit(i, { count: clamp(v, 1, pack.cardsPerPack) })} />
              <NumberInput label="Within this many packs (1: every pack)" value={g.every} min={1} max={MAX_GUARANTEE_PACKS} disabled={disabled} onChange={(v) => edit(i, { every: clamp(v, 1, MAX_GUARANTEE_PACKS) })} />
              <button type="button" className="danger" disabled={disabled} onClick={() => set(list.filter((_, j) => j !== i))}>
                Remove guarantee {i + 1}
              </button>
            </div>
            {!g.rarityIds.length ? (
              <p className="small danger-text">Choose at least one rarity.</p>
            ) : (
              <p className="small muted">{guaranteeText(g, snap.rarities)}.</p>
            )}
            {g.rarityIds.length > 0 && missing && <p className="small danger-text">This pack has no cards of that rarity, so the promise cannot be kept.</p>}
            {g.count > pack.cardsPerPack && <p className="small danger-text">The pack holds only {pack.cardsPerPack} cards.</p>}
          </fieldset>
        );
      })}
      <button type="button" disabled={disabled || list.length >= MAX_GUARANTEES} onClick={() => set([...list, newGuarantee(pack, snap.rarities)])}>
        Add a guarantee
      </button>
    </div>
  );
}
