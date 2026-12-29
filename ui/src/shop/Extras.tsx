// The creator's side of what makes a shop worth a visit: banners at the
// top, daily deals, and items that are bundles.
import type { Asset, Card, Deck, SetupSnapshot } from "../api/types";
import type { Shop, ShopItem } from "../campaigns/types";
import { ImageSelect } from "../components/ImageSelect";
import { BannerEditor } from "../live/BannerEditor";
import { MAX_BUNDLE_DECKS, MAX_FEATURED, MAX_SLOTS, bannersOf, itemName } from "../live/model";
import type { DailyDeals, DailyPick, Feature } from "../live/types";
import { RewardsEditor } from "../progression/RewardsEditor";
import { newId, priceText } from "../progression/goals";
import { Check, MoveButtons, NumberInput, moveItem } from "../setup/controls";
import { DatesField } from "./dates";

interface Props {
  shop: Shop;
  snap: SetupSnapshot;
  cards: Card[];
  images: Asset[];
  disabled?: boolean;
  onChange: (s: Shop) => void;
}
const whole = (v: number | null, min: number, max: number) => Math.max(min, Math.min(max, Math.round(v ?? min)));

export function ShopExtras(p: Props) {
  const { shop, snap } = p;
  const featured = shop.featured ?? [];
  const fromEvents = bannersOf(snap.rules, shop).filter((b) => b.event).length;
  const picks = shop.daily?.picks?.length ?? 0;
  return (
    <div className="shop-extras">
      <details>
        <summary>
          Banners at the top: <strong>{featured.length ? featured.length : "none"}</strong>
          {fromEvents > 0 && ` and ${fromEvents} from events`}
        </summary>
        <Banners {...p} />
      </details>
      <details>
        <summary>
          Daily deals: <strong>{shop.daily ? `${shop.daily.slots} a day from ${picks} thing${picks === 1 ? "" : "s"}` : "off"}</strong>
        </summary>
        <Daily {...p} />
      </details>
    </div>
  );
}

function Banners({ shop, snap, cards, images, disabled, onChange }: Props) {
  const list = shop.featured ?? [];
  const items = shop.items ?? [];
  const tabs = shop.tabs ?? [];
  const set = (f: Feature) => onChange({ ...shop, featured: list.map((x) => (x.id === f.id ? f : x)) });
  const card = (id: string) => cards.find((c) => c.id === id)?.name;
  return (
    <div className="stack tight shop-extra">
      <p className="small muted">A large banner above everything, with a countdown while it has a last day. Several take turns. An event can put its own banner here too.</p>
      <ol className="plain-list stack tight" aria-label="Banners">
        {list.map((f, i) => (
          <li key={f.id} className="shop-pack stack tight" aria-label={`Banner ${i + 1}`}>
            <BannerEditor value={f.banner} images={images} disabled={disabled} onChange={(banner) => set({ ...f, banner })} />
            <label>
              Its button
              <select
                value={f.item ? `item:${f.item}` : f.tab ? `tab:${f.tab}` : ""}
                disabled={disabled}
                onChange={(e) => {
                  const { item: _i, tab: _t, ...rest } = f;
                  const [kind, ...id] = e.target.value.split(":");
                  set({ ...rest, ...(kind === "item" ? { item: id.join(":") } : kind === "tab" ? { tab: id.join(":") } : {}) });
                }}
              >
                <option value="">No button</option>
                {items.map((x) => (
                  <option key={x.id} value={`item:${x.id}`}>
                    Buys {itemName(snap.rules, x, card)}
                  </option>
                ))}
                {tabs.map((t) => (
                  <option key={t.id} value={`tab:${t.id}`}>
                    Opens the tab {t.label}
                  </option>
                ))}
              </select>
            </label>
            <DatesField of={`banner ${i + 1}`} value={f.dates} disabled={disabled} canRepeat onChange={(dates) => set({ ...f, dates })} />
            <div className="row">
              <MoveButtons index={i} length={list.length} label={`banner ${i + 1}`} disabled={disabled} onMove={(a, b) => onChange({ ...shop, featured: moveItem(list, a, b) })} />
              <button type="button" className="small danger" disabled={disabled} aria-label={`Remove banner ${i + 1}`} onClick={() => onChange({ ...shop, featured: list.filter((x) => x.id !== f.id) })}>
                Remove
              </button>
            </div>
          </li>
        ))}
      </ol>
      <div>
        <button type="button" disabled={disabled || list.length >= MAX_FEATURED} onClick={() => onChange({ ...shop, featured: [...list, { id: newId(), banner: { title: "New in the shop" }, ...(items[0] ? { item: items[0].id } : {}) }] })}>
          Add a banner
        </button>
      </div>
    </div>
  );
}

function Daily({ shop, snap, cards, disabled, onChange }: Props) {
  const d = shop.daily;
  const items = shop.items ?? [];
  const card = (id: string) => cards.find((c) => c.id === id)?.name;
  const set = (patch: Partial<DailyDeals>) => onChange({ ...shop, daily: { ...d!, ...patch } });
  const picks = d?.picks ?? [];
  const pick = (id: string) => picks.find((p) => p.item === id);
  const edit = (id: string, patch: Partial<DailyPick>) => set({ picks: picks.map((p) => (p.item === id ? { ...p, ...patch } : p)) });
  return (
    <div className="stack tight shop-extra">
      <Check label="Offer a few things cheaper every day" checked={!!d} disabled={disabled} onChange={(on) => onChange({ ...shop, daily: on ? { slots: 3, picks: items.filter((i) => !i.paid).slice(0, 20).map((i) => ({ item: i.id, off: 25 })) } : undefined })} />
      {d && (
        <>
          <div className="row wrap">
            <label>
              Heading
              <input value={d.title ?? ""} maxLength={60} placeholder="Today's deals" disabled={disabled} onChange={(e) => set({ title: e.target.value || undefined })} />
            </label>
            <NumberInput label="Deals a day" value={d.slots} min={1} max={MAX_SLOTS} disabled={disabled} onChange={(v) => set({ slots: whole(v, 1, MAX_SLOTS) })} />
          </div>
          <p className="small muted">Each day the shop picks from the things you choose here. Every one gets its turn before any comes back, and a player can take each deal once a day.</p>
          <ul className="plain-list stack tight" aria-label="Things that can be a deal">
            {items.filter((i) => !i.paid).map((i) => {
              const p = pick(i.id);
              const name = itemName(snap.rules, i, card);
              return (
                <li key={i.id} className="row wrap deal-pick">
                  <Check label={`${name}, ${i.price.amount ? priceText(snap.rules, i.price) : "free"}`} checked={!!p} disabled={disabled} onChange={(on) => set({ picks: on ? [...picks, { item: i.id, off: 25 }] : picks.filter((x) => x.item !== i.id) })} />
                  {p && (
                    <>
                      <NumberInput label="Percent off" name={`Percent off ${name}`} value={p.off} min={0} max={100} disabled={disabled} onChange={(v) => edit(i.id, { off: whole(v, 0, 100) })} />
                      <Check label="Only as a deal" checked={!!p.only} disabled={disabled} onChange={(only) => edit(i.id, { only: only || undefined })} />
                    </>
                  )}
                </li>
              );
            })}
          </ul>
          {!items.length && <p className="muted">Put something in the shop first: single cards, packs, looks or bundles.</p>}
          {picks.length > 0 && picks.length <= d.slots && <p className="small muted">With {picks.length} thing{picks.length === 1 ? "" : "s"} for {d.slots} places, the deals are the same every day. Choose more to see them change.</p>}
        </>
      )}
    </div>
  );
}

/** What else the price of one item buys, and how it is called. */
export function BundleFields({ item: i, snap, cards, decks, images, disabled, campaign, onEdit }: { item: ShopItem; snap: SetupSnapshot; cards: Card[]; decks: Deck[]; images: Asset[]; disabled?: boolean; campaign: boolean; onEdit: (patch: Partial<ShopItem>) => void }) {
  const mine = i.decks ?? [];
  const premade = decks.filter((d) => d.kind !== "secondary");
  return (
    <details open={!!(i.with?.length || mine.length || i.name || i.imageAssetId) || undefined}>
      <summary>Bundle, name and picture</summary>
      <div className="stack tight shop-extra">
        <div className="row wrap">
          <label>
            Own name
            <input value={i.name ?? ""} maxLength={60} placeholder="As what it sells" disabled={disabled} onChange={(e) => onEdit({ name: e.target.value || undefined })} />
          </label>
          <label>
            Own picture
            <ImageSelect label="Own picture" kind="artwork" value={i.imageAssetId ?? null} images={images} disabled={disabled} onChange={(id) => onEdit({ imageAssetId: id ?? undefined })} />
          </label>
        </div>
        <span className="small muted">Everything below comes with it for the same price.</span>
        <RewardsEditor value={i.with} snap={snap} cards={cards} campaign={campaign} disabled={disabled} addLabel="Add to the bundle" onChange={(w) => onEdit({ with: w.length ? w : undefined })} />
        {!campaign && premade.length > 0 && (
          <div className="row wrap" role="group" aria-label="Decks in the bundle">
            {premade.map((d) => (
              <Check key={d.id} label={`Deck: ${d.name}`} checked={mine.includes(d.id)} disabled={disabled || (!mine.includes(d.id) && mine.length >= MAX_BUNDLE_DECKS)} onChange={(on) => onEdit({ decks: on ? [...mine, d.id] : mine.filter((x) => x !== d.id) })} />
            ))}
          </div>
        )}
      </div>
    </details>
  );
}

