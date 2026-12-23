// Shops for single things: a campaign's own, or one more shop for the game.
import { useState, type ReactNode } from "react";
import type { Asset, Card, SetupSnapshot } from "../api/types";
import { ScreenDesigner } from "../frontend/ScreenDesigner";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { RewardsEditor } from "../progression/RewardsEditor";
import { currencies, newId } from "../progression/goals";
import type { Reward } from "../progression/goalTypes";
import { Check, MoveButtons, NumberInput, moveItem } from "../setup/controls";
import { PriceField } from "./PriceField";
import { CardFate } from "./StopInspector";
import { ScreenStart, sampleParts } from "./ScreenStart";
import { partsOf } from "./model";
import type { CampaignRules, Shop, ShopItem } from "./types";

export interface ShopsProps {
  rules: CampaignRules;
  snap: SetupSnapshot;
  cards: Card[];
  images: Asset[];
  host: FrontHost;
  disabled?: boolean;
  open: string | null;
  onOpen: (id: string | null) => void;
  onChange: (r: CampaignRules) => void;
  /** Taking a shop away can leave a stop without one. */
  onDelete: (s: Shop) => void;
}

export const newShop = (n: number, campaign?: string): Shop => ({ id: newId(), name: `Shop ${n}`, ...(campaign ? { campaign } : {}), items: [] });

function Items({ shop, p, ownDeck, onChange }: { shop: Shop; p: ShopsProps; ownDeck: boolean; onChange: (items: ShopItem[]) => void }) {
  const items = shop.items ?? [];
  const money = currencies(p.snap.rules);
  const price = { ...(money[0]?.id ? { currency: money[0].id } : {}), amount: 10 };
  const edit = (id: string, patch: Partial<ShopItem>) => onChange(items.map((i) => (i.id === id ? { ...i, ...patch } : i)));
  const { disabled } = p;
  return (
    <div className="stack">
      <h4>For sale</h4>
      {!money.length && <p className="small danger-text">The game has no currency, so players cannot pay. Add one under Rewards, or turn the shop on under Card packs.</p>}
      <ol className="camp-lines" aria-label="For sale">
        {items.map((it, i) => (
          <li key={it.id} className="stack tight" aria-label={`Item ${i + 1}`}>
            {/* One thing at a time: the rewards editor with a single row. */}
            <RewardsEditor
              value={[it.sells]}
              snap={p.snap}
              cards={p.cards}
              disabled={disabled}
              single
              quiet={(r) => ownDeck && r.type === "card"}
              onChange={(next) => (next[0] ? edit(it.id, { sells: next[0] }) : onChange(items.filter((x) => x.id !== it.id)))}
              extra={(_, r) => r.type === "card" && <CardFate cardId={r.cardId} stays={!!it.stays} canStay={ownDeck} onStays={(on) => edit(it.id, { stays: on || undefined })} onlyCards={p.rules.onlyCards ?? []} onOnlyCards={(onlyCards) => p.onChange({ ...p.rules, onlyCards })} disabled={disabled} />}
            />
            <div className="row wrap">
              <PriceField label="Price" value={it.price} rules={p.snap.rules} disabled={disabled} onChange={(x) => edit(it.id, { price: x })} />
              <Check label="Limited" checked={it.limit !== undefined} disabled={disabled} onChange={(on) => edit(it.id, { limit: on ? 1 : undefined })} />
              {it.limit !== undefined && <NumberInput label="Times one player can buy it" value={it.limit} min={1} max={9999} disabled={disabled} onChange={(v) => edit(it.id, { limit: Math.max(1, Math.min(9999, Math.round(v ?? 1))) })} />}
              <MoveButtons index={i} length={items.length} label={`item ${i + 1}`} disabled={disabled} onMove={(a, b) => onChange(moveItem(items, a, b))} />
            </div>
          </li>
        ))}
      </ol>
      <RewardsEditor value={[]} snap={p.snap} cards={p.cards} disabled={disabled || items.length >= 60} addLabel="Sell something" onChange={(next: Reward[]) => next[0] && onChange([...items, { id: newId(), sells: next[0], price }])} />
    </div>
  );
}

export function ShopList(p: ShopsProps): ReactNode {
  const [designing, setDesigning] = useState(false);
  const { rules, disabled } = p;
  const shops = rules.shops ?? [];
  const campaigns = rules.list ?? [];
  const shop = shops.find((s) => s.id === p.open);
  const set = (patch: Partial<Shop>) => p.onChange({ ...rules, shops: shops.map((s) => (s.id === shop!.id ? { ...s, ...patch } : s)) });
  const inUse = (s: Shop) => campaigns.some((c) => c.stops?.some((x) => x.does.type === "shop" && x.does.shop === s.id));

  if (shop && designing) {
    const front = p.snap.rules.frontEnd ?? {};
    return (
      <div className="stack">
        <div className="row wrap">
          <button type="button" onClick={() => setDesigning(false)}>
            ← {shop.name}
          </button>
        </div>
        <ScreenStart type="shop" screen={shop.screen} onChange={(screen) => set({ screen })}>
          {(screen) => <ScreenDesigner screen={screen} onChange={(next) => set({ screen: next })} front={front} snap={p.snap} cards={p.cards} images={p.images} parts={partsOf("shop")} host={{ ...p.host, renderPart: sampleParts({ kind: "shop", name: shop.name, shop, host: p.host }) }} />}
        </ScreenStart>
      </div>
    );
  }
  return (
    <div className="stack">
      <p className="small muted">These shops sell single cards, packs, looks and other things, next to the pack shop under Card packs. A campaign shop is open only at that campaign&apos;s stops. Any other shop opens with a button on a front end screen.</p>
      <ul className="plain-list goal-edit-list" aria-label="Shops">
        {shops.map((s) => (
          <li key={s.id} className="stack">
            <div className="row wrap">
              <button type="button" className="link goal-open" aria-expanded={shop?.id === s.id} onClick={() => p.onOpen(shop?.id === s.id ? null : s.id)}>
                <strong>{s.name || "No name"}</strong>
              </button>
              <span className="small muted">
                {s.campaign ? `Campaign shop in ${campaigns.find((c) => c.id === s.campaign)?.name ?? "a missing campaign"}` : "For the whole game"} · {s.items?.length ?? 0} for sale
              </span>
              <span className="spacer" />
              <button type="button" className="small danger" disabled={disabled} aria-label={`Delete ${s.name}`} onClick={() => p.onDelete(s)}>
                Delete
              </button>
            </div>
            {shop?.id === s.id && (
              <div className="stack goal-editor" role="group" aria-label={`Editing ${s.name}`}>
                <div className="row wrap">
                  <label>
                    Name
                    <input value={s.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
                  </label>
                  <Check label="Campaign shop" checked={!!s.campaign} disabled={disabled || (!s.campaign && !campaigns.length) || inUse(s)} onChange={(on) => set({ campaign: on ? campaigns[0].id : undefined })} />
                  {s.campaign && (
                    <label>
                      Belongs to
                      <select value={s.campaign} disabled={disabled || inUse(s)} onChange={(e) => set({ campaign: e.target.value })}>
                        {campaigns.map((c) => (
                          <option key={c.id} value={c.id}>
                            {c.name}
                          </option>
                        ))}
                      </select>
                    </label>
                  )}
                  <button type="button" onClick={() => setDesigning(true)}>
                    Design its screen
                  </button>
                </div>
                {inUse(s) && <p className="small muted">Stops on the map lead here, so it stays with this campaign.</p>}
                <Items shop={s} p={p} ownDeck={!!campaigns.find((c) => c.id === s.campaign)?.ownDeck} onChange={(items) => set({ items })} />
              </div>
            )}
          </li>
        ))}
      </ul>
      <div>
        <button
          type="button"
          disabled={disabled || shops.length >= 60}
          onClick={() => {
            const s = newShop(shops.length + 1);
            p.onChange({ ...rules, shops: [...shops, s] });
            p.onOpen(s.id);
          }}
        >
          Add a shop
        </button>
      </div>
    </div>
  );
}
