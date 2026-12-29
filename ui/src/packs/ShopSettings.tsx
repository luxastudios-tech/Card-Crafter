// The studio's pack points, shop and pack price settings. Pack points are
// earned by playing and spent on packs; the shop's currency is earned the
// same way and spent on packs that have a price and on premade decks.
import type { Asset, CardPack, Currency, Deck, PackEarning, ShopRules } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import type { GameCurrency } from "../progression/goalTypes";
import { DatesField } from "../shop/dates";
import { Check, NumberInput } from "../setup/controls";

export const NO_EARNING: PackEarning = { enabled: false, startingPacks: 0, perWin: 0, perLoss: 0, minTurns: 0 };
/** Suggested numbers when pack points are first turned on. */
export const FIRST_EARNING: PackEarning = { enabled: true, startingPacks: 3, perWin: 1, perLoss: 0, minTurns: 3 };
export const DEFAULT_CURRENCY: Currency = { name: "Coins", starting: 0, perWin: 100, perLoss: 0, perMatch: 0, minTurns: 3 };
export const NO_SHOP: ShopRules = { enabled: false, currency: DEFAULT_CURRENCY };
export const MAX_POINTS = 10000;
export const MAX_PRICE = 1000000;

/** What players see pack points called. */
const POINTS = "Pack points";
export const pointsName = (e?: PackEarning | null) => (e?.name?.trim() ? e.name.trim() : POINTS);
/** An amount with its symbol or name, such as "40 Gold" or "40 🪙". */
export function amount(n: number, name: string, icon?: string) {
  return icon ? `${n} ${icon}` : `${n} ${n === 1 && name === POINTS ? "Pack point" : name}`;
}

/** Drop settings left at their defaults so untouched rules save as before. */
export function tidyEarning(e: PackEarning | undefined): PackEarning | undefined {
  if (!e || !(e.enabled || e.startingPacks || e.perWin || e.perLoss || e.minTurns || e.perMatch || e.name || e.icon)) return undefined;
  const out: PackEarning = { ...e };
  if (!out.perMatch) delete out.perMatch;
  if (!out.name?.trim()) delete out.name;
  if (!out.icon?.trim()) delete out.icon;
  return out;
}

export function tidyShop(s: ShopRules | undefined): ShopRules | undefined {
  if (!s || (!s.enabled && !s.decks?.length && JSON.stringify(s.currency) === JSON.stringify(DEFAULT_CURRENCY))) return undefined;
  const out: ShopRules = { ...s, currency: { ...s.currency } };
  if (!out.currency.icon?.trim()) delete out.currency.icon;
  if (!out.currency.iconAssetId) delete out.currency.iconAssetId;
  if (!out.decks?.length) delete out.decks;
  return out;
}

const clamp = (v: number | null | undefined, max: number) => Math.max(0, Math.min(max, Math.round(v ?? 0)));

export function PointsSettings({ value, onChange, disabled }: { value: PackEarning; onChange: (e: PackEarning) => void; disabled?: boolean }) {
  const num = (key: "startingPacks" | "perWin" | "perLoss" | "perMatch" | "minTurns", label: string, max: number) => (
    <NumberInput label={label} value={value[key] ?? 0} min={0} max={max} disabled={disabled} onChange={(v) => onChange({ ...value, [key]: clamp(v, max) })} />
  );
  const fresh = !tidyEarning({ ...value, enabled: false });
  return (
    <div className="stack tight" role="group" aria-label="Getting packs">
      <label>
        How players get packs
        <select
          aria-label="How players get packs"
          value={value.enabled ? "earned" : "free"}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value === "earned" ? (fresh ? FIRST_EARNING : { ...value, enabled: true }) : { ...value, enabled: false })}
        >
          <option value="free">They open packs whenever they like</option>
          <option value="earned">They earn pack points by playing matches</option>
        </select>
      </label>
      {value.enabled && (
        <>
          <div className="row wrap">
            <label>
              Name of the points
              <input aria-label="Name of the points" placeholder="Pack points" maxLength={80} value={value.name ?? ""} disabled={disabled} onChange={(e) => onChange({ ...value, name: e.target.value })} />
            </label>
            <label>
              Symbol
              <input aria-label="Points symbol" placeholder="none" maxLength={4} size={5} value={value.icon ?? ""} disabled={disabled} onChange={(e) => onChange({ ...value, icon: e.target.value })} />
            </label>
          </div>
          <div className="row wrap">
            {num("startingPacks", "Points a new player gets", MAX_POINTS)}
            {num("perWin", "Points per win", MAX_POINTS)}
            {num("perLoss", "Points per loss", MAX_POINTS)}
            {num("perMatch", "Points per finished match", MAX_POINTS)}
            {num("minTurns", "Matches earn from turn", 1000)}
          </div>
          <p className="small muted">
            Each pack costs 1 point unless you set another cost on the pack, so with every pack at 1 point the points are simply packs to open. Player 1&apos;s result counts: in a hotseat match that is whoever sits as Player 1. A match pays out once, also after a restart, and a match that ends before the turn above earns nothing. &quot;Per finished match&quot; is added to the win or loss amount.
          </p>
        </>
      )}
    </div>
  );
}

/** Which currency a price is in; shown only in games with more than the shop's. */
export function PriceCurrency({ label, value, shop, others = [], onChange, disabled }: { label: string; value?: string; shop: ShopRules; others?: GameCurrency[]; onChange: (id: string | undefined) => void; disabled?: boolean }) {
  if (!others.length) return null;
  return (
    <label>
      {label}
      <select value={value ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value || undefined)}>
        <option value="">{shop.currency.name || "The shop's currency"}</option>
        {others.map((c) => (
          <option key={c.id} value={c.id}>
            {c.currency.name}
          </option>
        ))}
      </select>
    </label>
  );
}

/** The shop's currency: what it is called and how players earn it. */
export function CurrencyFields({ value, images = [], onChange, disabled }: { value: ShopRules; images?: Asset[]; onChange: (s: ShopRules) => void; disabled?: boolean }) {
  const c = value.currency;
  const setC = (patch: Partial<Currency>) => onChange({ ...value, currency: { ...c, ...patch } });
  const num = (key: "starting" | "perWin" | "perLoss" | "perMatch" | "minTurns", label: string, max: number) => (
    <NumberInput label={label} value={c[key]} min={0} max={max} disabled={disabled} onChange={(v) => setC({ [key]: clamp(v, max) })} />
  );
  return (
    <>
      <div className="row wrap">
        <label>
          Currency name
          <input aria-label="Currency name" maxLength={80} value={c.name} disabled={disabled} onChange={(e) => setC({ name: e.target.value })} />
        </label>
        <label>
          Symbol
          <input aria-label="Currency symbol" placeholder="none" maxLength={4} size={5} value={c.icon ?? ""} disabled={disabled} onChange={(e) => setC({ icon: e.target.value })} />
        </label>
        <label>
          Picture
          <ImageSelect label="Currency picture" kind="icons" value={c.iconAssetId ?? null} images={images} disabled={disabled} emptyLabel="None, the symbol shows" onChange={(id) => setC({ iconAssetId: id ?? undefined })} />
        </label>
      </div>
      <div className="row wrap">
        {num("starting", "A new player has", MAX_PRICE)}
        {num("perWin", "Per win", MAX_PRICE)}
        {num("perLoss", "Per loss", MAX_PRICE)}
        {num("perMatch", "Per finished match", MAX_PRICE)}
        {num("minTurns", "Earned from turn", 1000)}
      </div>
      {!c.name.trim() && <p className="small danger-text">The currency needs a name.</p>}
    </>
  );
}

export function ShopSettings({ value, decks, images, others, onChange, disabled }: { value: ShopRules; decks: Deck[]; /** For the currency's picture. */ images: Asset[]; /** The game's other currencies. */ others?: GameCurrency[]; onChange: (s: ShopRules) => void; disabled?: boolean }) {
  return (
    <div className="stack" role="group" aria-label="Shop">
      <Check label="Players have a shop" checked={value.enabled} disabled={disabled} onChange={(enabled) => onChange({ ...value, enabled })} />
      <p className="small muted">
        Players earn the shop&apos;s currency by playing and spend it on packs that have a price (set under each pack) and on premade decks. A deck for sale stays hidden from players until they buy it; buying it gives them the deck and its cards. Decks for sale must be among the premade decks you publish. The shop works while card packs are on.
      </p>
      {value.enabled && (
        <>
          <CurrencyFields value={value} images={images} onChange={onChange} disabled={disabled} />
          <h3>Decks for sale</h3>
          <DecksForSale value={value} decks={decks} others={others} onChange={onChange} disabled={disabled} />
        </>
      )}
    </div>
  );
}

/** Which premade decks the shop sells, and for how much. */
export function DecksForSale({ value, decks, others, onChange, disabled }: { value: ShopRules; decks: Deck[]; others?: GameCurrency[]; onChange: (s: ShopRules) => void; disabled?: boolean }) {
  const listed = value.decks ?? [];
  const priceOf = (id: string) => listed.find((d) => d.deckId === id)?.price;
  const premade = decks.filter((d) => d.kind !== "secondary");
  if (!premade.length) return <p className="muted small">This project has no decks yet. Build one in the Deck Builder to sell it here.</p>;
  return (
    <ul className="plain-list stack tight" aria-label="Decks for sale">
      {premade.map((d) => {
        const price = priceOf(d.id);
        return (
          <li key={d.id} className="row wrap">
            <Check
              label={`Sell ${d.name}`}
              checked={price !== undefined}
              disabled={disabled}
              onChange={(on) => onChange({ ...value, decks: on ? [...listed, { deckId: d.id, price: 500 }] : listed.filter((x) => x.deckId !== d.id) })}
            />
            {price !== undefined && (
              <NumberInput
                label={`Price of ${d.name}`}
                value={price}
                min={0}
                max={MAX_PRICE}
                disabled={disabled}
                onChange={(v) => onChange({ ...value, decks: listed.map((x) => (x.deckId === d.id ? { ...x, price: clamp(v, MAX_PRICE) } : x)) })}
              />
            )}
            {price !== undefined && (
              <PriceCurrency
                label={`Currency of ${d.name}`}
                value={listed.find((x) => x.deckId === d.id)?.currency}
                shop={value}
                others={others}
                disabled={disabled}
                onChange={(currency) => onChange({ ...value, decks: listed.map((x) => (x.deckId === d.id ? { deckId: x.deckId, price: x.price, ...(currency ? { currency } : {}), ...(x.dates ? { dates: x.dates } : {}) } : x)) })}
              />
            )}
            {price !== undefined && (
              <DatesField
                of={d.name}
                member={["decks", d.id]}
                canRepeat
                value={listed.find((x) => x.deckId === d.id)?.dates}
                disabled={disabled}
                onChange={(dates) =>
                  onChange({
                    ...value,
                    decks: listed.map((x) => {
                      if (x.deckId !== d.id) return x;
                      const { dates: _d, ...rest } = x;
                      return dates ? { ...rest, dates } : rest;
                    }),
                  })
                }
              />
            )}
          </li>
        );
      })}
    </ul>
  );
}

/** One pack's cost in pack points and its price in the shop. */
export function PackPrice({ pack, earning, shop, others, onChange, disabled }: { pack: CardPack; earning: PackEarning; shop: ShopRules; others?: GameCurrency[]; onChange: (p: CardPack) => void; disabled?: boolean }) {
  const points = pack.pointCost === undefined ? 1 : pack.pointCost;
  const setPoints = (v: number | null) => {
    const next = { ...pack };
    if (v === 1) delete next.pointCost;
    else next.pointCost = v;
    onChange(next);
  };
  const setPrice = (v: number | null) => {
    const next = { ...pack };
    if (v === null) {
      delete next.price;
      delete next.priceCurrency;
    }
    else next.price = v;
    // A pack with a price is not free as well, unless the creator says so.
    if (!earning.enabled && (v === null) !== (pack.price == null)) {
      if (v === null) delete next.pointCost;
      else next.pointCost = null;
    }
    onChange(next);
  };
  if (!earning.enabled && !shop.enabled) return <p className="small muted">Packs are free to open. Turn on pack points or the shop above to give packs a cost.</p>;
  return (
    <div className="row wrap" role="group" aria-label="Pack cost">
      {earning.enabled && (
        <>
          <Check label={`Can be opened with ${pointsName(earning).toLowerCase()}`} checked={points !== null} disabled={disabled} onChange={(on) => setPoints(on ? 1 : null)} />
          {points !== null && <NumberInput label={`${pointsName(earning)} per pack`} value={points} min={1} max={MAX_POINTS} disabled={disabled} onChange={(v) => setPoints(Math.max(1, clamp(v, MAX_POINTS)))} />}
        </>
      )}
      {shop.enabled && (
        <>
          <Check label={others?.length ? "Sold in the shop" : `Sold in the shop for ${shop.currency.name || "the currency"}`} checked={pack.price != null} disabled={disabled} onChange={(on) => setPrice(on ? 100 : null)} />
          {pack.price != null && (
            <PriceCurrency
              label="Paid in"
              value={pack.priceCurrency}
              shop={shop}
              others={others}
              disabled={disabled}
              onChange={(id) => {
                const next = { ...pack, priceCurrency: id };
                if (!id) delete next.priceCurrency;
                onChange(next);
              }}
            />
          )}
          {pack.price != null && <NumberInput label={others?.length ? "Price" : `Price in ${shop.currency.name || "the currency"}`} value={pack.price} min={0} max={MAX_PRICE} disabled={disabled} onChange={(v) => setPrice(clamp(v, MAX_PRICE))} />}
        </>
      )}
      {!earning.enabled && shop.enabled && pack.price != null && <Check label="Can be opened for free too" checked={points !== null} disabled={disabled} onChange={(on) => setPoints(on ? 1 : null)} />}
      {earning.enabled && points === null && !(shop.enabled && pack.price != null) && <p className="small danger-text">Players have no way to get this pack.</p>}
    </div>
  );
}
