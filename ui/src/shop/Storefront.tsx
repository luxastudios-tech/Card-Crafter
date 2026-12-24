// A shop's goods with their tabs: card packs, single things, decks, and the
// player's own cards. It scrolls inside the box the creator gave it, and
// looks the same in the studio's preview as in Homebrew Player.
import { useState } from "react";
import { createPortal } from "react-dom";
import { assetUrl, errorMessage } from "../api/client";
import type { CardPack, DeckPurchase, PackOpening, PackPayment, PackStatus, ShopDeckView } from "../api/types";
import { playEvent } from "../audio/player";
import { Goods, TimeTag, type GoodsProps } from "../campaigns/StopScreen";
import type { ShopTab } from "../campaigns/types";
import { CollectionView } from "../frontend/CollectionView";
import { FrontButton } from "../frontend/ScreenRenderer";
import { DeckOpener, type DeckCardView } from "../packs/DeckOpener";
import { OpeningPack } from "../packs/OpeningPack";
import { PackArt } from "../packs/PackArt";
import { openingScene } from "../packs/scene";
import { packsToday, payments, shopPacks } from "../packs/pay";
import { packRules } from "../packs/model";
import { amount } from "../packs/ShopSettings";
import { CardFace } from "../render/CardFace";
import type { Deal } from "../live/types";
import { ShopTop } from "./Deals";
import { isOn } from "./dates";
import { bannersOf } from "../live/model";
import { itemsOf } from "./model";

export interface StorefrontProps extends GoodsProps {
  /** The player's packs, money and cards; null for games without card packs. */
  status: PackStatus | null;
  openPacks?: (packId: string, count: number, pay: PackPayment) => Promise<PackOpening>;
  buyDeck?: (deckId: string) => Promise<DeckPurchase>;
  /** The studio's builder keeps the tab on show, and picks what is clicked. */
  tab?: string;
  onTab?: (id: string) => void;
  onPick?: (what: { pack: string } | { deck: string }) => void;
  /** Today's deals. */
  deals?: Deal[];
}

export function Storefront(p: StorefrontProps) {
  const { shop, snap, cards, status } = p;
  const [own, setOwn] = useState<string | null>(null);
  const tabs = shop.tabs ?? [];
  const at = tabs.find((t) => t.id === (p.tab ?? own)) ?? tabs[0];
  const goods = { ...p, everyDay: !!p.onPick };
  const open = (id: string) => {
    setOwn(id);
    p.onTab?.(id);
  };
  const top = (p.deals?.length ?? 0) > 0 || bannersOf(snap.rules, shop).length > 0;
  if (!at && !top) return <Goods {...goods} />;
  if (!at)
    return (
      <div className="store with-top">
        <ShopTop {...p} onTab={open} />
        <Goods {...goods} />
      </div>
    );
  return (
    <div className={`store${top ? " with-top" : ""}`}>
      {top && <ShopTop {...p} onTab={open} />}
      <div className="store-tabs" role="tablist" aria-label={`${shop.name}: tabs`}>
        {tabs.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            aria-selected={t.id === at.id}
            className="store-tab"
            onClick={() => open(t.id)}
          >
            {t.label}
          </button>
        ))}
      </div>
      <div className="store-page" role="tabpanel" aria-label={at.label} key={at.id}>
        {at.shows.type === "items" ? (
          <Goods {...goods} items={itemsOf(shop, at)} />
        ) : at.shows.type === "collection" ? (
          <CollectionView snap={snap} cards={cards} ownership={status?.cards ?? null} options={snap.rules.frontEnd?.collection} compact />
        ) : status ? (
          at.shows.type === "packs" ? (
            <Packs {...p} status={status} only={at.shows.packs} />
          ) : (
            <Decks {...p} status={status} tab={undefined} shows={at} />
          )
        ) : (
          <p className="camp-empty">Nothing is for sale here.</p>
        )}
      </div>
    </div>
  );
}

const columns = (n: number | undefined) => (n ? { gridTemplateColumns: `repeat(${n}, minmax(0, 1fr))` } : undefined);

function Packs({ shop, snap, cards, status, only, openPacks, onPick, busy, block }: StorefrontProps & { status: PackStatus; only?: string[] }) {
  const [qty, setQty] = useState<Record<string, number>>({});
  const [opening, setOpening] = useState<{ pack: CardPack; count: number; pay: PackPayment } | null>(null);
  const rules = packRules(snap);
  const pay = payments(rules, status);
  const packs = onPick ? shopPacks(rules, only) : packsToday(shopPacks(rules, only), status);
  if (!packs.length) return <p className="camp-empty">No packs are for sale here.</p>;
  const start = (pack: CardPack, count: number, how: PackPayment) => (onPick ? onPick({ pack: pack.id }) : setOpening({ pack, count, pay: how }));
  return (
    <>
      <ul className="camp-goods" aria-label="Packs" style={columns(shop.columns)}>
        {packs.map((p) => {
          const most = pay.most(p);
          const n = Math.max(1, Math.min(qty[p.id] ?? 1, Math.max(1, most)));
          const points = pay.pointCost(p);
          const free = pay.free(p);
          const on = !!onPick || isOn(p.dates);
          const forPoints = on && pay.left !== null && points !== null;
          const forMoney = on && pay.shop && p.price != null;
          return (
            <li key={p.id} className={isOn(p.dates) ? undefined : "sold-out"}>
              <TimeTag dates={p.dates} everyDay={!!onPick} />
              <span className="camp-prize">
                <PackArt look={p.look} name={p.name} imageUrl={p.look.imageAssetId ? assetUrl(p.look.imageAssetId) : null} style={{ width: "17cqh", fontSize: "1.9cqh" }} />
                <span>
                  {p.name}
                  <small>
                    {p.cardsPerPack} card{p.cardsPerPack === 1 ? "" : "s"}
                  </small>
                </span>
              </span>
              {most > 1 && (
                <label className="store-qty">
                  How many
                  <select aria-label={`How many ${p.name} packs`} value={n} onChange={(e) => setQty({ ...qty, [p.id]: Number(e.target.value) })}>
                    {Array.from({ length: most }, (_, i) => (
                      <option key={i}>{i + 1}</option>
                    ))}
                  </select>
                </label>
              )}
              {pay.granted(p) > 0 && <FrontButton label={`Open yours (${status.granted![p.id]})`} style={block?.style} disabled={busy || pay.granted(p) < n} onClick={() => start(p, n, "granted")} name={`Open ${p.name} from rewards`} />}
              {forMoney && <FrontButton label={p.price ? pay.moneyText(p.price * n, p.priceCurrency) : "Free"} style={block?.style} disabled={busy || pay.mostWithMoney(p) < n} onClick={() => start(p, n, "currency")} name={`Buy ${p.name}`} />}
              {forPoints && <FrontButton label={pay.plainPacks ? "Open" : amount(points * n, pay.pts, pay.earn?.icon)} style={block?.style} disabled={busy || pay.mostWithPoints(p) < n} onClick={() => start(p, n, "points")} name={`Open ${p.name}`} />}
              {free && <FrontButton label="Open" style={block?.style} disabled={busy} onClick={() => start(p, n, "points")} name={`Open ${p.name}`} />}
              {!free && !forPoints && !forMoney && !pay.granted(p) && <small>Not for sale</small>}
            </li>
          );
        })}
      </ul>
      {opening &&
        openPacks &&
        createPortal(
          <OpeningPack
            pack={opening.pack}
            count={opening.count}
            snap={snap}
            cards={cards}
            open={() => openPacks(opening.pack.id, opening.count, opening.pay)}
            onDone={() => setOpening(null)}
            again={(opening.pay === "granted" ? pay.granted(opening.pack) : opening.pay === "currency" ? pay.mostWithMoney(opening.pack) : pay.mostWithPoints(opening.pack)) >= opening.count}
          />,
          document.body,
        )}
    </>
  );
}

function Decks({ shop, snap, cards, status, shows, buyDeck, onPick, busy, block }: StorefrontProps & { status: PackStatus; shows: ShopTab }) {
  const [opened, setOpened] = useState<{ deck: ShopDeckView; cards: DeckCardView[] } | null>(null);
  const [buying, setBuying] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const only = shows.shows.type === "decks" ? shows.shows.decks : undefined;
  const pay = payments(packRules(snap), status);
  const all = (status.shopDecks ?? []).filter((d) => onPick || d.bought || isOn(d.dates));
  const decks = only?.length ? only.flatMap((id) => all.filter((d) => d.deckId === id)) : all;
  const buy = async (d: ShopDeckView) => {
    if (onPick) return onPick({ deck: d.deckId });
    if (!buyDeck) return;
    setBuying(true);
    setError(null);
    try {
      const r = await buyDeck(d.deckId);
      playEvent(snap.rules.sound, "packOpen");
      setOpened({ deck: d, cards: r.cards.map((c) => ({ cardId: c.cardId, isNew: c.new })) });
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBuying(false);
    }
  };
  const face = (id: string | null, width: number | string) => (id && cards.get(id) ? <CardFace card={cards.get(id)!} snap={snap} width={width} /> : null);
  if (!decks.length) return <p className="camp-empty">No decks are for sale here.</p>;
  return (
    <>
      {error && <p className="camp-empty">{error}</p>}
      <ul className="camp-goods" aria-label="Decks" style={columns(shop.columns)}>
        {decks.map((d) => {
          const price = d.price ? pay.moneyText(d.price, d.currency) : "Free";
          return (
            <li key={d.deckId} className={d.bought || !isOn(d.dates) ? "sold-out" : undefined}>
              {!d.bought && <TimeTag dates={d.dates} everyDay={!!onPick} />}
              <span className="camp-prize">
                <span className="camp-prize-art card store-deck">{face(d.coverCardId, "100%") ?? <span className="store-deck-blank">{d.name}</span>}</span>
                <span>
                  {d.name}
                  <small>{d.cardCount} cards</small>
                </span>
              </span>
              <FrontButton label={d.bought ? "Yours" : price} style={block?.style} disabled={busy || buying || d.bought || pay.money(d.currency) < d.price} onClick={() => void buy(d)} name={d.bought ? `${d.name} is yours` : `Buy ${d.name} for ${price}`} />
            </li>
          );
        })}
      </ul>
      {opened &&
        createPortal(
          <DeckOpener style={openingScene(snap)} name={opened.deck.name} cover={face(opened.deck.coverCardId, 150) ?? <span>{opened.deck.name}</span>} cards={opened.cards} renderCard={(id) => face(id, "100%")} onDone={() => setOpened(null)} />,
          document.body,
        )}
    </>
  );
}
