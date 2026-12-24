// Put many cards on a shop's shelf at once: search, click the ones to sell,
// give them one price.
import { useMemo, useState } from "react";
import type { Card, SetupSnapshot } from "../api/types";
import { PriceField } from "../campaigns/PriceField";
import type { ShopItem } from "../campaigns/types";
import { Modal } from "../components/ui";
import { useCardFilter } from "../packs/useCardFilter";
import { currencies, newId } from "../progression/goals";
import type { Price } from "../progression/goalTypes";
import { CardFace } from "../render/CardFace";
import { Check, NumberInput } from "../setup/controls";

const PAGE = 60;

export function CardShelf({ snap, cards, sold, room, tab, onAdd, onClose }: { snap: SetupSnapshot; cards: Card[]; /** Cards this shop sells already. */ sold: Set<string>; /** How many more things fit. */ room: number; tab?: string; onAdd: (items: ShopItem[]) => void; onClose: () => void }) {
  const money = currencies(snap.rules);
  const [picked, setPicked] = useState<string[]>([]);
  const [price, setPrice] = useState<Price>({ ...(money[0]?.id ? { currency: money[0].id } : {}), amount: 50 });
  const [once, setOnce] = useState<number | null>(null);
  const [pages, setPages] = useState(1);
  const { shown, controls } = useCardFilter(cards, snap);
  const on = useMemo(() => new Set(picked), [picked]);
  const flip = (id: string) => setPicked(on.has(id) ? picked.filter((x) => x !== id) : [...picked, id]);
  const add = () => {
    onAdd(picked.slice(0, room).map((cardId) => ({ id: newId(), sells: { type: "card", cardId, count: 1 }, price, ...(once ? { limit: once } : {}), ...(tab ? { tab } : {}) })));
    onClose();
  };
  return (
    <Modal title="Add cards to the shop" onClose={onClose}>
      <div className="shelf stack">
        {controls}
        <div className="row wrap">
          <button type="button" className="small" onClick={() => setPicked([...new Set([...picked, ...shown.map((c) => c.id)])])}>
            Pick all {shown.length} shown
          </button>
          <button type="button" className="small" disabled={!picked.length} onClick={() => setPicked([])}>
            Pick none
          </button>
        </div>
        <ul className="plain-list shelf-grid" aria-label="Cards to sell">
          {shown.slice(0, pages * PAGE).map((c) => (
            <li key={c.id}>
              <button type="button" className="shelf-card" aria-pressed={on.has(c.id)} aria-label={c.name} onClick={() => flip(c.id)}>
                <CardFace card={c} snap={snap} width="100%" />
                {on.has(c.id) && <span className="shelf-tick" aria-hidden>✓</span>}
              </button>
              <small>{sold.has(c.id) ? "Sold here already" : c.name}</small>
            </li>
          ))}
        </ul>
        {shown.length > pages * PAGE && (
          <button type="button" onClick={() => setPages(pages + 1)}>
            Show more cards
          </button>
        )}
        {!shown.length && <p className="muted">No card fits.</p>}
        <div className="row wrap shelf-foot">
          <PriceField label="Price of each" value={price} rules={snap.rules} onChange={setPrice} />
          <Check label="Limited" checked={once !== null} onChange={(v) => setOnce(v ? 1 : null)} />
          {once !== null && <NumberInput label="Times each can be bought" value={once} min={1} max={9999} onChange={(v) => setOnce(Math.max(1, Math.min(9999, Math.round(v ?? 1))))} />}
          <span className="spacer" />
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="primary" disabled={!picked.length} onClick={add}>
            Add {picked.length || ""} card{picked.length === 1 ? "" : "s"}
          </button>
        </div>
        {picked.length > room && <p className="small danger-text">The shop has room for {room} more, so only the first {room} are added.</p>}
      </div>
    </Modal>
  );
}
