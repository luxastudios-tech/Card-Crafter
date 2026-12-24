// The list of shops and the one being built: a campaign's own, or shops for
// the whole game. The Shop page and the Campaigns screen both show it.
import { useState, type ReactNode } from "react";
import type { Asset, Card, Deck, PackRules, SetupSnapshot } from "../api/types";
import { ScreenDesigner } from "../frontend/ScreenDesigner";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { newId } from "../progression/goals";
import { Check } from "../setup/controls";
import { ShopWorkbench } from "../shop/ShopWorkbench";
import { canSell, forCampaign, readyShop, tabProblem } from "../shop/model";
import { ScreenStart, sampleParts } from "./ScreenStart";
import { partsOf } from "./model";
import type { CampaignRules, Shop } from "./types";

export interface ShopsProps {
  rules: CampaignRules;
  /** The game with the unsaved changes. */
  snap: SetupSnapshot;
  cards: Card[];
  decks: Deck[];
  images: Asset[];
  host: FrontHost;
  disabled?: boolean;
  open: string | null;
  onOpen: (id: string | null) => void;
  onChange: (r: CampaignRules) => void;
  /** Taking a shop away can leave a stop without one. */
  onDelete: (s: Shop) => void;
  /** Packs and decks get their prices here too (the Shop page). */
  onPacks?: (p: PackRules) => void;
  /** More about the open shop. */
  about?: (s: Shop) => ReactNode;
}

export const newShop = (n: number, campaign?: string): Shop => ({ id: newId(), name: `Shop ${n}`, ...(campaign ? { campaign } : {}), items: [] });

export function ShopList(p: ShopsProps): ReactNode {
  const [designing, setDesigning] = useState(false);
  const { rules, disabled } = p;
  const shops = rules.shops ?? [];
  const campaigns = rules.list ?? [];
  const shop = shops.find((s) => s.id === p.open);
  const change = (next: Shop) => p.onChange({ ...rules, shops: shops.map((s) => (s.id === next.id ? next : s)) });
  const set = (patch: Partial<Shop>) => change({ ...shop!, ...patch });
  const inUse = (s: Shop) => campaigns.some((c) => c.stops?.some((x) => x.does.type === "shop" && x.does.shop === s.id));
  const add = (s: Shop) => {
    p.onChange({ ...rules, shops: [...shops, s] });
    p.onOpen(s.id);
  };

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
          {(screen) => <ScreenDesigner screen={screen} onChange={(next) => set({ screen: next })} front={front} snap={p.snap} cards={p.cards} images={p.images} parts={partsOf("shop")} host={{ ...p.host, renderPart: sampleParts({ kind: "shop", name: shop.name, shop, host: p.host, decks: p.decks }) }} />}
        </ScreenStart>
      </div>
    );
  }
  if (!shops.length)
    return (
      <div className="panel stack shop-start">
        <h3>Open your first shop</h3>
        <p>The ready-made shop has a tab for card packs, one for single cards and one for decks. Players scroll through each tab. Rename the tabs, move them, or add your own at any time.{p.onPacks && !canSell(p.snap.rules) ? " It turns on card packs and a currency to pay with." : ""}</p>
        <div className="row wrap">
          <button type="button" className="primary" disabled={disabled} onClick={() => add(readyShop())}>
            Make a shop with tabs
          </button>
          <button type="button" disabled={disabled} onClick={() => add(newShop(1))}>
            Start with an empty shop
          </button>
        </div>
      </div>
    );
  const todo = (s: Shop) => (s.tabs?.length ? s.tabs.filter((t) => tabProblem(s, t, p.snap.rules)).length : 0);
  const count = (s: Shop) => (s.tabs?.length ? `${s.tabs.length} tab${s.tabs.length === 1 ? "" : "s"}` : `${s.items?.length ?? 0} for sale`);
  return (
    <div className="stack">
      <div className="row wrap">
        <ul className="plain-list row wrap shop-list" aria-label="Shops">
          {shops.map((s) => (
            <li key={s.id}>
              <button type="button" aria-expanded={shop?.id === s.id} aria-label={s.name || "No name"} onClick={() => p.onOpen(shop?.id === s.id ? null : s.id)}>
                <strong>{s.name || "No name"}</strong>
                <small>
                  {s.campaign ? `Campaign shop in ${campaigns.find((c) => c.id === s.campaign)?.name ?? "a missing campaign"}` : "For the whole game"} · {count(s)}
                  {todo(s) ? `, ${todo(s)} empty` : ""}
                </small>
              </button>
            </li>
          ))}
        </ul>
        <button type="button" disabled={disabled || shops.length >= 60} onClick={() => add(newShop(shops.length + 1))}>
          Add a shop
        </button>
        <button type="button" disabled={disabled || shops.length >= 60} onClick={() => add(readyShop(`Shop ${shops.length + 1}`))}>
          Add a shop with tabs
        </button>
      </div>
      {!shop && <p className="muted">Pick a shop to build it. A campaign shop is open only at that campaign&apos;s stops. Any other shop opens with a button on a front end screen.</p>}
      {shop && (
        <div className="stack goal-editor" role="group" aria-label={`Editing ${shop.name}`}>
          <div className="row wrap">
            <label>
              Name
              <input value={shop.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
            </label>
            <label>
              Side by side
              <select value={shop.columns ?? ""} disabled={disabled} onChange={(e) => set({ columns: e.target.value ? Number(e.target.value) : undefined })}>
                <option value="">As many as fit</option>
                {[2, 3, 4, 5, 6, 7, 8].map((n) => (
                  <option key={n} value={n}>
                    {n}
                  </option>
                ))}
              </select>
            </label>
            <Check label="Campaign shop" checked={!!shop.campaign} disabled={disabled || (!shop.campaign && !campaigns.length) || inUse(shop)} onChange={(on) => change(forCampaign(shop, on ? campaigns[0].id : undefined))} />
            {shop.campaign && (
              <label>
                Belongs to
                <select value={shop.campaign} disabled={disabled || inUse(shop)} onChange={(e) => set({ campaign: e.target.value })}>
                  {campaigns.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
              </label>
            )}
            <span className="spacer" />
            <button type="button" onClick={() => setDesigning(true)}>
              Design its screen
            </button>
            <button type="button" className="danger" disabled={disabled} aria-label={`Delete ${shop.name}`} onClick={() => p.onDelete(shop)}>
              Delete
            </button>
          </div>
          {inUse(shop) && <p className="small muted">Stops on the map lead here, so it stays with this campaign.</p>}
          {p.about?.(shop)}
          <ShopWorkbench key={shop.id} shop={shop} snap={p.snap} cards={p.cards} decks={p.decks} images={p.images} host={p.host} disabled={disabled} onChange={change} onlyCards={rules.onlyCards ?? []} onOnlyCards={(onlyCards) => p.onChange({ ...rules, onlyCards })} onPacks={p.onPacks} />
        </div>
      )}
    </div>
  );
}
