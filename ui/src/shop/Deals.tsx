// What stands above a shop's shelves: its banners and today's deals.
import { useEffect, useState } from "react";
import { FrontButton } from "../frontend/ScreenRenderer";
import { BannerStrip } from "../live/Banner";
import { bannersOf, itemName } from "../live/model";
import type { Deal } from "../live/types";
import { currencies, priceText } from "../progression/goals";
import { timeUntil } from "../progression/GoalsView";
import { ItemArt } from "../campaigns/StopScreen";
import type { Shop, ShopItem } from "../campaigns/types";
import { clock, isOn } from "./dates";
import type { StorefrontProps } from "./Storefront";

/** The day's deals for the studio, where no player's day decides: the first ones. */
export function sampleDeals(shop: Shop): Deal[] {
  const picks = (shop.daily?.picks ?? []).flatMap((p) => (shop.items ?? []).filter((i) => i.id === p.item && !i.paid).map((i) => ({ p, i })));
  return picks.slice(0, shop.daily?.slots ?? 0).map(({ p, i }) => ({ item: i.id, off: p.off, price: Math.round((i.price.amount * (100 - p.off)) / 100), taken: false }));
}

const tomorrow = () => {
  const d = clock();
  d.setHours(24, 0, 0, 0);
  return d;
};

export function ShopTop(p: StorefrontProps & { onTab: (id: string) => void }) {
  const { shop, snap, cards, money, busy, onBuy, block } = p;
  const rules = snap.rules;
  const card = (id: string) => cards.get(id)?.name;
  const deals = (p.deals ?? []).flatMap((d) => (shop.items ?? []).filter((i) => i.id === d.item).map((item) => ({ d, item })));
  const banners = bannersOf(rules, shop);
  const [, tick] = useState(0);
  useEffect(() => {
    if (!deals.length) return;
    const t = setInterval(() => tick((n) => n + 1), 60000);
    return () => clearInterval(t);
  }, [deals.length]);
  if (!deals.length && !banners.length) return null;
  const has = (currency: string | undefined, amount: number) => money === null || (money.find((m) => m.id === (currency ?? ""))?.amount ?? 0) >= amount;
  /** How often a player may still buy it. */
  const left = (item: ShopItem) => (item.limit === undefined ? 1 : item.limit - (p.bought[`${shop.id}/${item.id}`] ?? 0));
  /** On a shelf today: some things are sold on certain days, or only as a deal. */
  const sold = (item: ShopItem) => isOn(item.dates) && !shop.daily?.picks?.some((x) => x.only && x.item === item.id);
  const known = new Set(currencies(rules).map((c) => c.id));
  return (
    <div className="store-top">
      <BannerStrip
        banners={banners}
        action={(b) => {
          const item = shop.items?.find((i) => i.id === b.item);
          const tab = shop.tabs?.find((t) => t.id === b.tab);
          if (item) {
            if (!sold(item)) return null;
            const price = item.price.amount ? priceText(rules, item.price) : "Free";
            return <FrontButton label={left(item) > 0 ? price : "Yours"} style={block?.style} disabled={busy || left(item) <= 0 || !known.has(item.price.currency ?? "") || !has(item.price.currency, item.price.amount)} onClick={() => onBuy(item)} name={`Buy ${itemName(rules, item, card)} for ${price}`} />;
          }
          return tab ? <FrontButton label={tab.label} style={block?.style} onClick={() => p.onTab(tab.id)} /> : null;
        }}
      />
      {deals.length > 0 && (
        <section className="store-deals" aria-label={shop.daily?.title || "Today's deals"}>
          <div className="store-deals-head">
            <strong className="heading">{shop.daily?.title || "Today's deals"}</strong>
            <span>New ones in {timeUntil(tomorrow(), clock())}</span>
          </div>
          <ul className="camp-goods" style={{ gridTemplateColumns: `repeat(${Math.max(3, Math.min(5, deals.length))}, minmax(0, 1fr))` }}>
            {deals.map(({ d, item }) => {
              const name = itemName(rules, item, card);
              const now = d.price ? priceText(rules, { ...item.price, amount: d.price }) : "Free";
              const gone = d.taken || left(item) <= 0;
              return (
                <li key={d.item} className={gone ? "sold-out" : undefined}>
                  {d.off > 0 && <span className="store-badge">−{d.off}%</span>}
                  <ItemArt item={item} snap={snap} cards={cards} decks={p.decks} />
                  {d.off > 0 && (
                    <small>
                      <s>{priceText(rules, item.price)}</s>
                    </small>
                  )}
                  <FrontButton label={d.taken ? "Taken" : gone ? "Sold out" : now} style={block?.style} disabled={busy || gone || !has(item.price.currency, d.price)} onClick={() => onBuy(item, true)} name={d.taken ? `${name} taken today` : gone ? `${name} sold out` : `Buy ${name} for ${now} today`} />
                </li>
              );
            })}
          </ul>
        </section>
      )}
    </div>
  );
}
