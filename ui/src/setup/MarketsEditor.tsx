// Game setup, Rules, Markets: rows of cards for sale that refill from a
// common deck, for deck-building games.
import { useState } from "react";
import type { GameRules, MarketDef, SetupSnapshot, Zone } from "../api/types";
import { numberFieldOptions, useProjectCards } from "../effects/controls";
import { Check, MoveButtons, moveItem, NumberInput } from "./controls";

const free = (base: string, used: string[]) => {
  let id = base;
  for (let n = 2; used.includes(id); n++) id = `${base}_${n}`;
  return id;
};

export function marketsSummary(rules: GameRules): string {
  const list = rules.markets ?? [];
  return list.length ? list.map((m) => m.name).join(", ") : "none";
}

const sharedZone = (id: string, name: string, visibility: Zone["visibility"]): Zone => ({ id, name, role: "other", visibility, ordered: true, shared: true, maxCards: null });

/** A new market with zones of its own for the row and the common deck. */
export function newMarket(rules: GameRules, snap: SetupSnapshot): Pick<GameRules, "zones" | "markets"> {
  const markets = rules.markets ?? [];
  const id = free("market", markets.map((m) => m.id));
  const name = id === "market" ? "Market" : `Market ${id.slice(7)}`;
  const keys = rules.zones.map((z) => z.id);
  const row = free(id, keys);
  const deck = free(`${id}_deck`, [...keys, row]);
  const market: MarketDef = { id, name, row, deck, size: 5, refill: "atOnce", resource: snap.resources[0]?.id ?? "", price: { kind: "cost" }, cards: [] };
  return { zones: [...rules.zones, sharedZone(row, name, "public"), sharedZone(deck, `${name} deck`, "hidden")], markets: [...markets, market] };
}

function MarketCards({ m, snap, disabled, onChange }: { m: MarketDef; snap: SetupSnapshot; disabled?: boolean; onChange: (cards: MarketDef["cards"]) => void }) {
  const { cards } = useProjectCards();
  const [type, setType] = useState("");
  const names = new Map(cards.map((c) => [c.id, c.name]));
  const listed = new Set(m.cards.map((c) => c.cardId));
  const left = cards.filter((c) => !listed.has(c.id)).sort((a, b) => a.name.localeCompare(b.name));
  const ofType = left.filter((c) => !type || c.cardTypeId === type);
  const total = m.cards.reduce((n, c) => n + c.count, 0);
  return (
    <div className="stack tight" role="group" aria-label={`Common deck of ${m.name}`}>
      <strong className="small">
        Common deck: {total} card{total === 1 ? "" : "s"}
      </strong>
      {m.cards.length > 0 && (
        <table className="market-cards">
          <tbody>
            {m.cards.map((c, i) => (
              <tr key={c.cardId}>
                <td>{names.get(c.cardId) ?? "a card that was deleted (left out)"}</td>
                <td>
                  <NumberInput label="Copies" value={c.count} min={1} max={100} disabled={disabled} onChange={(n) => onChange(m.cards.map((x, j) => (j === i ? { ...x, count: Math.max(1, Math.min(100, n ?? 1)) } : x)))} />
                </td>
                <td>
                  <button type="button" className="icon minus" aria-label={`Take ${names.get(c.cardId) ?? "it"} out`} title="Take it out" disabled={disabled} onClick={() => onChange(m.cards.filter((_, j) => j !== i))}>
                    −
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <div className="row wrap">
        <label>
          Card type
          <select value={type} disabled={disabled} onChange={(e) => setType(e.target.value)}>
            <option value="">Any type</option>
            {snap.cardTypes.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Add a card
          <select value="" disabled={disabled || ofType.length === 0} onChange={(e) => e.target.value && onChange([...m.cards, { cardId: e.target.value, count: 3 }])}>
            <option value="">{ofType.length ? "Pick a card" : "No more cards"}</option>
            {ofType.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        </label>
        <button type="button" disabled={disabled || ofType.length === 0} onClick={() => onChange([...m.cards, ...ofType.map((c) => ({ cardId: c.id, count: 1 }))].slice(0, 500))}>
          Add all {ofType.length}
        </button>
      </div>
      {total > 0 && total < m.size && <p className="notice notice-warning small">The common deck has fewer cards than the {m.size} for sale, so the row will never be full.</p>}
    </div>
  );
}

export function MarketsEditor({ rules, snap, onChange, disabled }: { rules: GameRules; snap: SetupSnapshot; onChange: (patch: Pick<GameRules, "markets"> & Partial<Pick<GameRules, "zones">>) => void; disabled?: boolean }) {
  const list = rules.markets ?? [];
  const set = (markets: MarketDef[]) => onChange({ markets: markets.length ? markets : undefined });
  const edit = (i: number, patch: Partial<MarketDef>) => {
    const next = { ...list[i], ...patch };
    for (const k of ["sweep", "to", "place", "perTurn", "phases"] as const) if (!next[k] || (Array.isArray(next[k]) && next[k].length === 0)) delete next[k];
    set(list.map((m, j) => (j === i ? next : m)));
  };
  const places = rules.zones.filter((z) => z.shared && z.role === "other");
  const own = rules.zones.filter((z) => !z.shared);
  const numbers = numberFieldOptions(snap);
  const discard = rules.zones.find((z) => z.role === "discard")?.name ?? "discard pile";

  return (
    <>
      <p className="muted small">
        A row of cards everybody can buy on their turn, refilled from a common deck. The cards belong to nobody until someone buys them. Use it for deck-building games: players start with small decks and buy better cards as they play.
      </p>
      {snap.resources.length === 0 && <p className="muted small">Add a resource to pay with first, in Resources.</p>}
      {list.map((m, i) => (
        <fieldset key={m.id} aria-label={`Market ${m.name}`}>
          <legend>{m.name || "Market"}</legend>
          <div className="row wrap">
            <label>
              Name
              <input value={m.name} maxLength={40} disabled={disabled} onChange={(e) => edit(i, { name: e.target.value })} />
            </label>
            <label>
              Cards for sale lie in
              <select value={m.row} disabled={disabled} onChange={(e) => edit(i, { row: e.target.value })}>
                {!places.some((z) => z.id === m.row) && <option value={m.row}>Pick a shared zone</option>}
                {places.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Common deck lies in
              <select value={m.deck} disabled={disabled} onChange={(e) => edit(i, { deck: e.target.value })}>
                {!places.some((z) => z.id === m.deck) && <option value={m.deck}>Pick a shared zone</option>}
                {places.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </label>
            <NumberInput label="Cards for sale" value={m.size} min={1} max={20} disabled={disabled} onChange={(n) => edit(i, { size: Math.max(1, Math.min(20, n ?? 1)) })} />
            <MoveButtons index={i} length={list.length} onMove={(a, b) => set(moveItem(list, a, b))} label="market" disabled={disabled} />
            <button type="button" className="danger" disabled={disabled} title="Its zones stay in the list of zones" onClick={() => set(list.filter((_, j) => j !== i))}>
              Remove market
            </button>
          </div>
          <div className="row wrap">
            <label>
              Empty places are filled
              <select value={m.refill} disabled={disabled} onChange={(e) => edit(i, { refill: e.target.value as MarketDef["refill"], sweep: undefined })}>
                <option value="atOnce">At once</option>
                <option value="turnStarts">When a turn starts</option>
              </select>
            </label>
            {m.refill === "turnStarts" && <Check label="Then replace all of them" checked={!!m.sweep} disabled={disabled} onChange={(sweep) => edit(i, { sweep })} />}
          </div>
          <div className="row wrap">
            <label>
              Paid with
              <select value={m.resource} disabled={disabled} onChange={(e) => edit(i, { resource: e.target.value })}>
                {!snap.resources.some((r) => r.id === m.resource) && <option value={m.resource}>Pick a resource</option>}
                {snap.resources.map((r) => (
                  <option key={r.id} value={r.id}>
                    {r.name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Price
              <select
                value={m.price.kind === "field" ? `field:${m.price.field}` : m.price.kind}
                disabled={disabled}
                onChange={(e) => {
                  const v = e.target.value;
                  edit(i, { price: v.startsWith("field:") ? { kind: "field", field: v.slice(6) } : v === "fixed" ? { kind: "fixed", amount: 1 } : { kind: "cost" } });
                }}
              >
                <option value="cost">The cost on the card</option>
                {numbers.map((f) => (
                  <option key={f.value} value={`field:${f.value}`}>
                    The card&apos;s {f.label}
                  </option>
                ))}
                {m.price.kind === "field" && !numbers.some((f) => m.price.kind === "field" && f.value === m.price.field) && <option value={`field:${m.price.field}`}>{m.price.field}</option>}
                <option value="fixed">The same for every card</option>
              </select>
            </label>
            {m.price.kind === "fixed" && <NumberInput label="Each card costs" value={m.price.amount} min={0} disabled={disabled} onChange={(n) => edit(i, { price: { kind: "fixed", amount: Math.max(0, n ?? 0) } })} />}
            <NumberInput label="Most bought each turn" value={m.perTurn || null} min={1} allowEmpty disabled={disabled} onChange={(n) => edit(i, { perTurn: n && n > 0 ? n : undefined })} />
          </div>
          {m.price.kind !== "fixed" && <p className="muted small">Cards without that number are free.</p>}
          <div className="row wrap">
            <label>
              Bought cards go to
              <select value={m.to ?? ""} disabled={disabled} onChange={(e) => edit(i, { to: e.target.value || undefined })}>
                <option value="">The buyer&apos;s {discard}</option>
                {own.map((z) => (
                  <option key={z.id} value={z.id}>
                    The buyer&apos;s {z.name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Place
              <select value={m.place ?? "top"} disabled={disabled} onChange={(e) => edit(i, { place: e.target.value === "top" ? undefined : (e.target.value as MarketDef["place"]) })}>
                <option value="top">On top</option>
                <option value="bottom">On the bottom</option>
                <option value="random">Somewhere at random</option>
              </select>
            </label>
            {rules.phases.length > 1 && (
              <div role="group" aria-label="Phases to buy in" className="row wrap">
                <span className="small">Buy in (none ticked: any phase)</span>
                {rules.phases.map((p) => (
                  <Check key={p.id} label={p.name} checked={(m.phases ?? []).includes(p.id)} disabled={disabled} onChange={(on) => edit(i, { phases: on ? [...(m.phases ?? []), p.id] : (m.phases ?? []).filter((x) => x !== p.id) })} />
                ))}
              </div>
            )}
          </div>
          <MarketCards m={m} snap={snap} disabled={disabled} onChange={(cards) => edit(i, { cards })} />
        </fieldset>
      ))}
      <div>
        <button type="button" disabled={disabled || snap.resources.length === 0 || list.length >= 8} onClick={() => onChange(newMarket(rules, snap))}>
          Add a market
        </button>
      </div>
    </>
  );
}
