// Building one shop by sight: the shop as players see it on one side, what
// stands in the picked tab on the other. The Shop page also sets what packs
// and decks cost; inside a campaign those prices are only shown.
import { DatesField } from "./dates";
import { useEffect, useMemo, useRef, useState } from "react";
import { Link } from "react-router-dom";
import type { Asset, Card, CardPack, Deck, PackRules, SetupSnapshot } from "../api/types";
import { PriceField } from "../campaigns/PriceField";
import { SingleShop } from "../campaigns/SingleShop";
import { CardFate } from "../campaigns/StopInspector";
import { Prize } from "../campaigns/StopScreen";
import type { Shop, ShopItem, ShopTab, TabKind } from "../campaigns/types";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { DecksForSale, NO_EARNING, NO_SHOP, PackPrice } from "../packs/ShopSettings";
import { RewardsEditor } from "../progression/RewardsEditor";
import { currencies, newId, priceText } from "../progression/goals";
import type { Reward } from "../progression/goalTypes";
import { Check, MoveButtons, NumberInput, moveItem } from "../setup/controls";
import { itemName } from "../live/model";
import { sampleDeals } from "./Deals";
import { BundleFields, ShopExtras } from "./Extras";
import { firstPaid, PaidDetails, PaidField } from "../sales/PaidField";
import { CardShelf } from "./CardShelf";
import { MAX_BADGE, MAX_ITEMS, MAX_TABS, TAB_KINDS, canSell, itemsOf, newTab, readyShop, sampleStatus, tabKind, tabProblem, withoutTab } from "./model";

export interface WorkbenchProps {
  shop: Shop;
  /** The game with the unsaved changes. */
  snap: SetupSnapshot;
  cards: Card[];
  decks: Deck[];
  images: Asset[];
  host: FrontHost;
  disabled?: boolean;
  onChange: (s: Shop) => void;
  onlyCards: string[];
  onOnlyCards: (ids: string[]) => void;
  /** The Shop page: packs and decks get their prices here too. */
  onPacks?: (p: PackRules) => void;
}

export function ShopWorkbench(p: WorkbenchProps) {
  const { shop, snap, cards, decks, host, disabled, onChange } = p;
  const rules = snap.rules;
  const [at, setAt] = useState<string | null>(null);
  /** The thing being changed: an item, a pack or a deck. */
  const [sel, setSel] = useState<string | null>(null);
  const [shelf, setShelf] = useState(false);
  const side = useRef<HTMLDivElement>(null);
  const tabs = shop.tabs ?? [];
  const tab = tabs.find((t) => t.id === at) ?? tabs[0];
  const items = shop.items ?? [];
  const here = itemsOf(shop, tab);
  const ownDeck = !!rules.campaigns?.list?.find((c) => c.id === shop.campaign)?.ownDeck;
  const status = useMemo(() => (rules.packs?.enabled ? sampleStatus(snap, decks) : null), [snap, rules, decks]);
  const money = useMemo(() => {
    const most = Math.max(500, ...items.map((i) => i.price.amount));
    return currencies(rules).map((c) => ({ id: c.id, name: c.name, icon: c.icon ?? "", amount: most }));
  }, [items, rules]);
  useEffect(() => {
    if (sel) side.current?.querySelector(`[data-row="${sel}"]`)?.scrollIntoView?.({ block: "nearest", behavior: "smooth" });
  }, [sel]);

  const deckNames = useMemo(() => Object.fromEntries(decks.map((d) => [d.id, d.name])), [decks]);

  const setTab = (t: ShopTab) => onChange({ ...shop, tabs: tabs.map((x) => (x.id === t.id ? t : x)) });
  const addTab = (kind: TabKind) => {
    const t = newTab(kind);
    onChange({ ...shop, tabs: [...tabs, t] });
    setAt(t.id);
  };
  const editItem = (id: string, patch: Partial<ShopItem>) => onChange({ ...shop, items: items.map((i) => (i.id === id ? { ...i, ...patch } : i)) });
  const place = tab?.shows.type === "items" ? { tab: tab.id } : {};
  const addItems = (more: ShopItem[]) => onChange({ ...shop, items: [...items, ...more].slice(0, MAX_ITEMS) });
  const firstPrice = { ...(currencies(rules)[0]?.id ? { currency: currencies(rules)[0].id } : {}), amount: 10 };
  const sold = new Set(items.flatMap((i) => (i.sells.type === "card" ? [i.sells.cardId] : [])));
  const kinds = TAB_KINDS.filter((k) => !shop.campaign || k.kind === "items");
  const shelfOpen = !tabs.length || tab?.shows.type === "items";

  return (
    <div className="shop-studio">
      <div className="stack tight shop-preview">
        <SingleShop
          shop={shop}
          bought={{}}
          money={money}
          status={status}
          deals={sampleDeals(shop)}
          decks={deckNames}
          front={rules.frontEnd ?? {}}
          host={host}
          tab={tab?.id}
          onTab={(id) => {
            setAt(id);
            setSel(null);
          }}
          onPick={(w) => setSel("pack" in w ? w.pack : w.deck)}
          onBuy={(i) => setSel(i.id)}
          onBack={() => undefined}
        />
        <p className="small muted">This is what players see. Click a tab to fill it, and the button under anything to change it.</p>
      </div>
      <div className="panel stack shop-side" ref={side}>
        {!shop.campaign && <ShopExtras shop={shop} snap={snap} cards={cards} images={p.images} disabled={disabled} onChange={onChange} />}
        <div className="row wrap shop-tabs" role="group" aria-label="Tabs of the shop">
          {tabs.map((t) => (
            <button
              key={t.id}
              type="button"
              aria-pressed={t.id === tab?.id}
              onClick={() => {
                setAt(t.id);
                setSel(null);
              }}
            >
              {t.label || "No name"}
              {tabProblem(shop, t, rules) && <span className="shop-dot" title={tabProblem(shop, t, rules)!} />}
            </button>
          ))}
          {tabs.length > 0 ? (
            <select aria-label="Add a tab" value="" disabled={disabled || tabs.length >= MAX_TABS} onChange={(e) => e.target.value && addTab(e.target.value as TabKind)}>
              <option value="">+ Tab</option>
              {kinds.map((k) => (
                <option key={k.kind} value={k.kind}>
                  {k.label}: {k.about.toLowerCase()}
                </option>
              ))}
            </select>
          ) : (
            <button type="button" disabled={disabled} onClick={() => onChange({ ...shop, columns: shop.columns ?? 4, tabs: shop.campaign ? [newTab("items"), newTab("items", "More")] : readyShop().tabs })}>
              Split into tabs
            </button>
          )}
        </div>

        {tab && (
          <div className="stack tight" role="group" aria-label={`Tab ${tab.label}`}>
            <div className="row wrap">
              <label>
                Tab name
                <input value={tab.label} maxLength={40} disabled={disabled} onChange={(e) => setTab({ ...tab, label: e.target.value })} />
              </label>
              <span className="move-buttons">
                <button type="button" className="icon" aria-label={`Move the tab ${tab.label} left`} disabled={disabled || tabs[0] === tab} onClick={() => onChange({ ...shop, tabs: moveItem(tabs, tabs.indexOf(tab), tabs.indexOf(tab) - 1) })}>
                  ←
                </button>
                <button type="button" className="icon" aria-label={`Move the tab ${tab.label} right`} disabled={disabled || tabs[tabs.length - 1] === tab} onClick={() => onChange({ ...shop, tabs: moveItem(tabs, tabs.indexOf(tab), tabs.indexOf(tab) + 1) })}>
                  →
                </button>
              </span>
              <button type="button" className="danger" disabled={disabled} onClick={() => onChange(withoutTab(shop, tab.id))}>
                Remove the tab
              </button>
            </div>
            <p className="small muted">{tabKind(tab.shows.type).about}</p>
          </div>
        )}

        {tab?.shows.type === "packs" && <PacksTab {...p} tab={tab} setTab={setTab} sel={sel} />}
        {tab?.shows.type === "decks" && <DecksTab {...p} tab={tab} setTab={setTab} />}
        {shelfOpen && (
          <>
            {!currencies(rules).length && items.some((i) => !i.paid) && <p className="small danger-text">The game has no currency, so players cannot pay. {p.onPacks ? "Turn it on above, or add one under Rewards." : "Add one under Rewards, or turn the shop on under Shop."}</p>}
            <div className="row wrap">
              <button type="button" className="primary" disabled={disabled || !cards.length || items.length >= MAX_ITEMS} onClick={() => setShelf(true)}>
                Add cards
              </button>
              <RewardsEditor
                campaign={!!p.shop.campaign}
                value={[]}
                snap={snap}
                cards={cards}
                disabled={disabled || items.length >= MAX_ITEMS}
                addLabel="Sell something"
                onChange={(next: Reward[]) => {
                  if (!next[0]) return;
                  const i: ShopItem = { id: newId(), sells: next[0], price: firstPrice, ...place };
                  addItems([i]);
                  setSel(i.id);
                }}
              />
            </div>
            {!here.length && <p className="muted">This shelf is empty. Add cards, or anything else the game can give.</p>}
            <ol className="camp-lines shop-items" aria-label="For sale">
              {here.map((it, n) => (
                <Row
                  key={it.id}
                  item={it}
                  n={n}
                  open={sel === it.id || (sel === null && here.length === 1)}
                  onOpen={(on) => setSel(on ? it.id : "")}
                  onEdit={(patch) => editItem(it.id, patch)}
                  onRemove={() => onChange({ ...shop, items: items.filter((x) => x.id !== it.id) })}
                  onMove={(a, b) => onChange({ ...shop, items: moveItem(items, items.indexOf(here[a]), items.indexOf(here[b])) })}
                  count={here.length}
                  tabs={tabs.filter((t) => t.shows.type === "items")}
                  ownDeck={ownDeck}
                  p={p}
                />
              ))}
            </ol>
          </>
        )}
      </div>
      {shelf && <CardShelf snap={snap} cards={cards} sold={sold} room={MAX_ITEMS - items.length} tab={place.tab} onAdd={addItems} onClose={() => setShelf(false)} />}
    </div>
  );
}

interface RowProps {
  item: ShopItem;
  n: number;
  count: number;
  open: boolean;
  onOpen: (on: boolean) => void;
  onEdit: (patch: Partial<ShopItem>) => void;
  onRemove: () => void;
  onMove: (from: number, to: number) => void;
  tabs: ShopTab[];
  ownDeck: boolean;
  p: WorkbenchProps;
}

/** One thing for sale: its price at hand, the rest behind Details. */
function Row({ item: it, n, count, open, onOpen, onEdit, onRemove, onMove, tabs, ownDeck, p }: RowProps) {
  const { snap, cards, host, disabled } = p;
  const name = itemName(snap.rules, it, (id) => host.cards.get(id)?.name);
  return (
    <li className="stack tight" aria-label={`Item ${n + 1}`} data-row={it.id}>
      <div className="row shop-row">
        <button type="button" className="shop-thumb" aria-expanded={open} aria-label={`Details of ${name}`} onClick={() => onOpen(!open)}>
          <Prize reward={it.sells} snap={snap} cards={host.cards} />
        </button>
        <span className="spacer" />
        {it.paid ? <PaidField label="Price" value={it.paid} disabled={disabled} onChange={(paid) => onEdit({ paid })} /> : <PriceField label="Price" value={it.price} rules={snap.rules} disabled={disabled} onChange={(price) => onEdit({ price })} />}
        <MoveButtons index={n} length={count} label={`item ${n + 1}`} disabled={disabled} onMove={onMove} />
        <button type="button" className="icon danger" aria-label={`Take ${name} out of the shop`} disabled={disabled} onClick={onRemove}>
          ×
        </button>
      </div>
      {open && (
        <div className="stack tight shop-details">
          <RewardsEditor
              campaign={!!p.shop.campaign}
            value={[it.sells]}
            snap={snap}
            cards={cards}
            disabled={disabled}
            single
            quiet={(r) => ownDeck && r.type === "card"}
            onChange={(next) => (next[0] ? onEdit({ sells: next[0] }) : onRemove())}
            extra={(_, r) => r.type === "card" && <CardFate cardId={r.cardId} stays={!!it.stays} canStay={ownDeck} onStays={(on) => onEdit({ stays: on || undefined })} onlyCards={p.onlyCards} onOnlyCards={p.onOnlyCards} disabled={disabled} />}
          />
          {!p.shop.campaign && (
            <>
              <Check label="Sell for real money" checked={!!it.paid} disabled={disabled} onChange={(on) => onEdit(on ? { paid: firstPaid(), limit: undefined, limitEvery: undefined } : { paid: undefined })} />
              {it.paid && <PaidDetails value={it.paid} disabled={disabled} onChange={(paid) => onEdit({ paid })} />}
            </>
          )}
          <div className="row wrap">
            {!it.paid && <Check label="Limited" checked={it.limit !== undefined} disabled={disabled} onChange={(on) => onEdit({ limit: on ? 1 : undefined })} />}
            {it.limit !== undefined && <NumberInput label="Times one player can buy it" value={it.limit} min={1} max={9999} disabled={disabled} onChange={(v) => onEdit({ limit: Math.max(1, Math.min(9999, Math.round(v ?? 1))) })} />}
            {it.limit !== undefined && !p.shop.campaign && (
              <label>
                Counted
                <select value={it.limitEvery ?? "never"} disabled={disabled} onChange={(e) => onEdit({ limitEvery: e.target.value === "never" ? undefined : (e.target.value as "day") })}>
                  <option value="never">Once and for all</option>
                  <option value="day">Anew every day</option>
                  <option value="week">Anew every week</option>
                </select>
              </label>
            )}
            <label>
              Badge
              <input value={it.badge ?? ""} maxLength={MAX_BADGE} size={10} placeholder="New, Sale…" disabled={disabled} onChange={(e) => onEdit({ badge: e.target.value || undefined })} />
            </label>
            {tabs.length > 1 && (
              <label>
                Tab
                <select value={tabs.some((t) => t.id === it.tab) ? it.tab : tabs[0].id} disabled={disabled} onChange={(e) => onEdit({ tab: e.target.value })}>
                  {tabs.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.label}
                    </option>
                  ))}
                </select>
              </label>
            )}
          </div>
          <BundleFields item={it} snap={snap} cards={cards} decks={p.decks} images={p.images} campaign={!!p.shop.campaign} disabled={disabled} onEdit={onEdit} />
          <DatesField of={name} member={["items", `${p.shop.id}/${it.id}`]} canRepeat value={it.dates} disabled={disabled} onChange={(dates) => onEdit({ dates })} />
        </div>
      )}
    </li>
  );
}

interface TabProps extends WorkbenchProps {
  tab: ShopTab;
  setTab: (t: ShopTab) => void;
}

/** Everything there is, or a hand-picked list. */
function Subset({ what, all, picked, disabled, onChange }: { what: string; all: { id: string; name: string }[]; picked: string[] | undefined; disabled?: boolean; onChange: (ids: string[] | undefined) => void }) {
  if (all.length < 2 && !picked?.length) return null;
  return (
    <div className="stack tight" role="group" aria-label={`${what} on this tab`}>
      <Check label={`Show every ${what.toLowerCase().replace(/s$/, "")} there is, also new ones`} checked={!picked?.length} disabled={disabled} onChange={(on) => onChange(on ? undefined : all.map((x) => x.id))} />
      {!!picked?.length && (
        <div className="row wrap">
          {all.map((x) => (
            <Check key={x.id} label={x.name} checked={picked.includes(x.id)} disabled={disabled || (picked.length === 1 && picked[0] === x.id)} onChange={(on) => onChange(on ? [...picked, x.id] : picked.filter((y) => y !== x.id))} />
          ))}
        </div>
      )}
    </div>
  );
}

function PacksTab({ snap, tab, setTab, sel, onPacks, disabled }: TabProps & { sel: string | null }) {
  const packs = snap.rules.packs ?? { enabled: false };
  const all = packs.packs ?? [];
  const open = all.filter((p) => !p.campaignOnly);
  const picked = tab.shows.type === "packs" ? tab.shows.packs : undefined;
  const shown = picked?.length ? open.filter((p) => picked.includes(p.id)) : open;
  const set = (p: CardPack) => onPacks!({ ...packs, packs: all.map((x) => (x.id === p.id ? p : x)) });
  return (
    <div className="stack">
      <Subset what="Packs" all={open} picked={picked} disabled={disabled} onChange={(ids) => setTab({ ...tab, shows: { type: "packs", ...(ids ? { packs: ids } : {}) } })} />
      <ul className="plain-list stack tight" aria-label="Packs and prices">
        {shown.map((p) => (
          <li key={p.id} data-row={p.id} className={`stack tight shop-pack${sel === p.id ? " picked" : ""}`}>
            <strong>
              <span className="pack-swatch" style={{ "--pack-c1": p.look.color, "--pack-c2": p.look.color2 } as React.CSSProperties} /> {p.name}
            </strong>
            {onPacks && packs.enabled ? (
              <>
                <PackPrice pack={p} earning={packs.earning ?? NO_EARNING} shop={packs.shop ?? NO_SHOP} others={snap.rules.progression?.currencies} disabled={disabled} onChange={set} />
                <DatesField
                  of={p.name}
                  member={["packs", p.id]}
                  canRepeat
                  value={p.dates}
                  disabled={disabled}
                  onChange={(dates) => {
                    const { dates: _d, ...rest } = p;
                    set(dates ? { ...rest, dates } : rest);
                  }}
                />
              </>
            ) : (
              <span className="small muted">{p.price != null ? priceText(snap.rules, { currency: p.priceCurrency, amount: p.price }) : "No price"}</span>
            )}
          </li>
        ))}
      </ul>
      {!open.length && <p className="muted">The game has no packs for this tab yet.</p>}
      {all.length > open.length && <p className="small muted">{all.length - open.length === 1 ? "1 pack is" : `${all.length - open.length} packs are`} only for campaigns and not shown here.</p>}
      <p className="small">
        <Link to="/packs">{open.length ? "Design the packs and what is in them" : "Make the first pack"}</Link>
        {!onPacks && (
          <>
            {" · "}
            <Link to="/shop">Set prices on the Shop page</Link>
          </>
        )}
      </p>
    </div>
  );
}

function DecksTab({ snap, decks, tab, setTab, onPacks, disabled }: TabProps) {
  const packs = snap.rules.packs ?? { enabled: false };
  const shop = packs.shop ?? NO_SHOP;
  const picked = tab.shows.type === "decks" ? tab.shows.decks : undefined;
  const sale = (shop.decks ?? []).map((d) => ({ id: d.deckId, name: decks.find((x) => x.id === d.deckId)?.name ?? "A missing deck" }));
  return (
    <div className="stack">
      <Subset what="Decks" all={sale} picked={picked} disabled={disabled} onChange={(ids) => setTab({ ...tab, shows: { type: "decks", ...(ids ? { decks: ids } : {}) } })} />
      {onPacks && canSell(snap.rules) ? (
        <>
          <DecksForSale value={shop} decks={decks} others={snap.rules.progression?.currencies} disabled={disabled} onChange={(s) => onPacks({ ...packs, shop: s })} />
          <p className="small muted">A deck for sale stays hidden from players until they buy it. Publish the decks you sell with the game.</p>
        </>
      ) : (
        <p className="small muted">{sale.length ? sale.map((d) => d.name).join(", ") : "No deck is for sale yet."}</p>
      )}
      <p className="small">
        <Link to="/decks">Build decks</Link>
        {!onPacks && (
          <>
            {" · "}
            <Link to="/shop">Choose decks and prices on the Shop page</Link>
          </>
        )}
      </p>
    </div>
  );
}
