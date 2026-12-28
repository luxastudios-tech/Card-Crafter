// The Packs screen a player sees: the game's card packs to open, and the
// player's collection (which cards are unlocked, and how many copies).
// Homebrew Player shows it with the player's real collection; the studio's
// pack test shows it with a pretend one, so both look and work the same.
import { playEvent } from "../audio/player";
import { useMemo, useState } from "react";
import { openingScene } from "./scene";
import { assetUrl, errorMessage } from "../api/client";
import type { Card, CardPack, DeckPurchase, PackOpening, PackPayment, PackStatus, SetupSnapshot, ShopDeckView } from "../api/types";
import { notFoundYet } from "../campaigns/model";
import { ConfirmDialog, Section } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { livePrints, printLook, printName, splitPrint, versionsOf } from "../render/versions";
import { BinderView } from "./BinderView";
import { PackArt } from "./PackArt";
import { OpeningPack } from "./OpeningPack";
import { packRules } from "./model";
import { isOn, timeLeft } from "../shop/dates";
import { packsToday, payments, shopPacks } from "./pay";
import { PackCarousel } from "./PackCarousel";
import { DeckOpener, type DeckCardView } from "./DeckOpener";
import { amount } from "./ShopSettings";
import { CraftPanel } from "../progression/CraftPanel";
import { guaranteeText, sparesWorth } from "../progression/model";
import type { CraftAction, CraftOutcome } from "../progression/types";
import { keptOut } from "../cards/keptOut";

export interface PacksScreenProps {
  snap: SetupSnapshot;
  cards: Card[];
  status: PackStatus;
  /** Open `count` packs, paid with pack points (or free) or the shop's currency; the caller keeps the new status. */
  openPacks: (packId: string, count: number, pay?: PackPayment) => Promise<PackOpening>;
  /** Buy a shop deck (games with a shop); the caller keeps the new status. */
  buyDeck?: (deckId: string) => Promise<DeckPurchase>;
  /** Make cards and break spare copies down (games with crafting); the caller keeps the new status. */
  craft?: (action: CraftAction) => Promise<CraftOutcome>;
  collectionTitle?: string;
  /** Show only these packs, for a button that opens certain ones. */
  only?: string[];
  /** Opened to craft: only the collection, without packs and decks to buy. */
  craftOnly?: boolean;
}

export function PacksScreen({ snap, cards: every, status, openPacks, buyDeck, craft, collectionTitle = "Your collection", only, craftOnly }: PacksScreenProps) {
  const [opening, setOpening] = useState<{ pack: CardPack; count: number; pay: PackPayment } | null>(null);
  const [carousel, setCarousel] = useState(false);
  const [deckOpening, setDeckOpening] = useState<{ deck: ShopDeckView; cards: DeckCardView[] } | null>(null);
  const [buying, setBuying] = useState(false);
  const [buyError, setBuyError] = useState<string | null>(null);
  /** How many of each pack to open at once, by pack id. */
  const [qty, setQty] = useState<Record<string, number>>({});
  const [round, setRound] = useState(0);
  const [preview, setPreview] = useState<string | null>(null);
  const [filter, setFilter] = useState<"all" | "unlocked" | "locked" | "foils" | "versions" | "craft">("all");
  const binder = snap.rules.frontEnd?.collection?.binder;
  const [asBinder, setAsBinder] = useState(!!binder && !craftOnly);
  const [previewPrint, setPreviewPrint] = useState<string | null>(null);
  const [breaking, setBreaking] = useState(false);
  const [craftNote, setCraftNote] = useState<{ bad: boolean; text: string } | null>(null);

  const byId = useMemo(() => new Map(every.map((c) => [c.id, c])), [every]);
  const cards = useMemo(() => {
    const secret = notFoundYet(snap.rules, status.cards);
    return every.filter((c) => !secret.has(c.id) && !keptOut(c, snap));
  }, [every, snap, status]);
  const own = useMemo(() => new Map(status.cards.map((c) => [c.cardId, c])), [status]);

  const rules = packRules(snap);
  const packs = packsToday(shopPacks(rules, only), status);
  const decksToday = (status.shopDecks ?? []).filter((d) => d.bought || isOn(d.dates));
  const unlocked = (id: string) => {
    const o = own.get(id);
    return !o || o.allowed === null || o.allowed > 0;
  };
  const foilKinds = rules.foils ?? [];
  /** The foils and other versions the player owns of a card. */
  const printsOf = (id: string) => livePrints(byId.get(id), own.get(id)?.foils, foilKinds);
  const hasFoil = (id: string, kind?: string) => printsOf(id).some(([k]) => (kind ? splitPrint(k).foil === kind : splitPrint(k).foil !== null));
  const hasVersion = (id: string) => printsOf(id).some(([k]) => splitPrint(k).version !== null);
  const anyVersions = cards.some((c) => versionsOf(c.values).length > 0);
  const total = cards.length;
  const have = cards.filter((c) => unlocked(c.id)).length;
  const crafting = craft && status.crafting ? status.crafting : null;
  const dustText = (n: number) => (crafting ? amount(n, crafting.name, crafting.icon) : String(n));
  const craftable = new Map(crafting?.cards.map((o) => [o.cardId, o]) ?? []);
  const canMake = (id: string) => {
    const o = craftable.get(id);
    return !!crafting && !!o?.makeable && o.costs !== null && o.costs <= crafting.dust;
  };
  const spares = crafting ? sparesWorth(crafting, !!rules.crafting?.anyCopy) : null;
  const shown = cards.filter((c) => (filter === "craft" ? canMake(c.id) : filter === "foils" ? hasFoil(c.id) : filter === "versions" ? hasVersion(c.id) : filter === "all" || (filter === "unlocked") === unlocked(c.id)));
  /** Different cards owned in each foil kind. */
  const foilCounts = foilKinds.map((f) => ({ kind: f, cards: cards.filter((c) => hasFoil(c.id, f.id)).length }));
  const imageUrl = (p: CardPack) => (p.look.imageAssetId ? assetUrl(p.look.imageAssetId) : null);
  const copies = rules.collection === "copies";
  const { left, earn, pts, plainPacks, pointText, shop, money, moneyText, free, granted, pointCost, mostWithPoints, mostWithMoney, most } = payments(rules, status);
  const rate = (n: number) => (plainPacks ? String(n) : pointText(n));
  const earnText = earn ? [earn.perWin > 0 && `${rate(earn.perWin)} per win`, earn.perLoss > 0 && `${rate(earn.perLoss)} per loss`, (earn.perMatch ?? 0) > 0 && `${rate(earn.perMatch!)} per finished match`].filter(Boolean).join(", ") : "";
  const howMany = (p: CardPack) => Math.max(1, Math.min(qty[p.id] ?? 1, Math.max(1, most(p))));
  const canOpen = (p: CardPack) => most(p) > 0;
  const start = (p: CardPack, pay: PackPayment) => {
    setOpening({ pack: p, count: howMany(p), pay });
    setRound((r) => r + 1);
  };
  /** The open and buy buttons for one pack. */
  const packButtons = (p: CardPack) => {
    const n = howMany(p);
    const c = pointCost(p);
    const withPoints = free(p) || (left !== null && c !== null && mostWithPoints(p) >= n);
    const forPoints = free(p) || (left !== null && c !== null && isOn(p.dates));
    return (
      <>
        <label className="pack-qty">
          <span className="small">Packs</span>
          <select aria-label={`How many ${p.name} packs`} value={n} disabled={most(p) < 1} onChange={(e) => setQty({ ...qty, [p.id]: Number(e.target.value) })}>
            {Array.from({ length: Math.max(1, most(p)) }, (_, i) => (
              <option key={i + 1} value={i + 1}>
                {i + 1}
              </option>
            ))}
          </select>
        </label>
        {forPoints && (
          <button type="button" className="primary" aria-label={`Open ${p.name}`} disabled={!withPoints} onClick={() => start(p, "points")}>
            {n > 1 ? `Open ${n} packs` : "Open pack"}
            {left !== null && !plainPacks && c !== null ? ` (${amount(c * n, pts, earn?.icon)})` : ""}
          </button>
        )}
        {shop && p.price != null && isOn(p.dates) && (
          <button type="button" aria-label={`Buy ${p.name}`} disabled={mostWithMoney(p) < n} onClick={() => start(p, "currency")}>
            Buy for {moneyText(p.price * n, p.priceCurrency)}
          </button>
        )}
        {granted(p) > 0 && (
          <button type="button" className="primary" aria-label={`Open ${p.name} from rewards`} disabled={granted(p) < n} onClick={() => start(p, "granted")}>
            Open {n > 1 ? `${n} ` : ""}from rewards ({status.granted![p.id]} left)
          </button>
        )}
      </>
    );
  };
  const breakSpares = async () => {
    setBreaking(false);
    setCraftNote(null);
    try {
      const r = await craft!({ type: "allSpares" });
      setCraftNote({ bad: false, text: `You got ${dustText(r.gained)}.` });
    } catch (e) {
      setCraftNote({ bad: true, text: errorMessage(e) });
    }
  };
  /** What a pack promises, and how soon it comes true. */
  const promises = (p: CardPack) =>
    (p.guarantees?.length ?? 0) > 0 && (
      <ul className="pack-promises small" aria-label={`${p.name} guarantees`}>
        {p.guarantees!.map((g) => (
          <li key={g.id}>
            {guaranteeText(
              g,
              snap.rarities,
              status.guarantees?.find((s) => s.packId === p.id && s.guaranteeId === g.id),
            )}
          </li>
        ))}
      </ul>
    );
  const balances = (left !== null || shop || (status.money?.length ?? 0) > 0) && (
    <div className="row wrap balances" aria-label="Your balances">
      {left !== null && (
        <span className="badge balance">
          {plainPacks ? "Packs to open" : pts}: <strong>{left}</strong>
          {!plainPacks && earn?.icon ? ` ${earn.icon}` : ""}
        </span>
      )}
      {shop && (
        <span className="badge balance">
          {shop.currency.name}: <strong>{money()}</strong>
          {shop.currency.icon ? ` ${shop.currency.icon}` : ""}
        </span>
      )}
      {status.money?.filter((m) => !m.closed).map((m) => (
        <span key={m.id} className="badge balance">
          {m.name}: <strong>{m.amount}</strong>
          {m.icon ? ` ${m.icon}` : ""}
        </span>
      ))}
    </div>
  );
  const buy = async (d: ShopDeckView) => {
    if (!buyDeck || buying) return;
    setBuying(true);
    setBuyError(null);
    try {
      const r = await buyDeck(d.deckId);
      playEvent(snap.rules.sound, "packOpen");
      setDeckOpening({ deck: d, cards: r.cards.map((c) => ({ cardId: c.cardId, isNew: c.new })) });
    } catch (e) {
      setBuyError(errorMessage(e));
    } finally {
      setBuying(false);
    }
  };

  return (
    <div className="stack" aria-label="Packs">
      {!craftOnly && <Section
        title="Open packs"
        actions={
          packs.length > 0 ? (
            <button type="button" className="primary" onClick={() => setCarousel(true)}>
              Spin through packs
            </button>
          ) : undefined
        }
      >
        {balances}
        {left !== null && packs.length > 0 && (
          <p className={left > 0 ? "" : "muted"} aria-label="Earned packs">
            {plainPacks ? (
              left > 0 ? (
                <>
                  You have <strong>{left}</strong> pack{left === 1 ? "" : "s"} to open.
                </>
              ) : (
                "You have no packs to open."
              )
            ) : (
              <>
                You have <strong>{amount(left, pts, earn?.icon)}</strong>.
              </>
            )}
            {earnText ? ` Play matches to earn more (${earnText}${earn && earn.minTurns > 1 ? `, from turn ${earn.minTurns}` : ""}).` : ""}
          </p>
        )}
        {packs.length === 0 ? (
          <p className="muted">This game has no packs to open yet.</p>
        ) : (
          <ul className="plain-list pack-grid" aria-label="Packs to open">
            {packs.map((p) => (
              <li key={p.id}>
                <PackArt look={p.look} name={p.name} imageUrl={imageUrl(p)} width={180} />
                {p.description && <p className="small muted">{p.description}</p>}
                <span className="small muted">
                  {p.cardsPerPack} card{p.cardsPerPack === 1 ? "" : "s"} per pack
                </span>
                {timeLeft(p.dates) && isOn(p.dates) && <span className="badge">{timeLeft(p.dates)}</span>}
                {promises(p)}
                <div className="row wrap pack-qty">{packButtons(p)}</div>
              </li>
            ))}
          </ul>
        )}
      </Section>}

      {!craftOnly && shop && decksToday.length > 0 && (
        <Section title="Shop">
          {balances}
          {buyError && <p className="small danger-text">{buyError}</p>}
          <ul className="plain-list shop-grid" aria-label="Decks for sale">
            {decksToday.map((d) => {
              const cover = d.coverCardId ? byId.get(d.coverCardId) : undefined;
              return (
                <li key={d.deckId} className="shop-item">
                  <div className="shop-deck-box">{cover ? <CardFace card={cover} snap={snap} width="100%" /> : <span className="muted">{d.name}</span>}</div>
                  <strong>{d.name}</strong>
                  {d.description && <p className="small muted">{d.description}</p>}
                  <span className="small muted">{d.cardCount} cards</span>
                  {!d.bought && timeLeft(d.dates) && <span className="badge">{timeLeft(d.dates)}</span>}
                  {d.bought ? (
                    <span className="badge good">Owned</span>
                  ) : (
                    <button type="button" className="primary" aria-label={`Buy ${d.name}`} disabled={!buyDeck || buying || money(d.currency) < d.price} onClick={() => void buy(d)}>
                      Buy for {moneyText(d.price, d.currency)}
                    </button>
                  )}
                </li>
              );
            })}
          </ul>
        </Section>
      )}

      <Section
        title={collectionTitle}
        actions={
          <div className="segmented" role="group" aria-label="Show cards">
            {binder && (
              <button type="button" aria-pressed={asBinder} onClick={() => setAsBinder(true)}>
                Binders
              </button>
            )}
            {(["all", "unlocked", "locked", ...(foilKinds.length ? (["foils"] as const) : []), ...(anyVersions ? (["versions"] as const) : []), ...(crafting ? (["craft"] as const) : [])] as const).map((f) => (
              <button key={f} type="button" aria-pressed={!(binder && asBinder) && filter === f} onClick={() => (setFilter(f), setAsBinder(false))}>
                {f === "all" ? "All" : f === "unlocked" ? "Unlocked" : f === "locked" ? "Locked" : f === "foils" ? "Foils" : f === "versions" ? "Versions" : "Can make"}
              </button>
            ))}
          </div>
        }
      >
        <p className="small muted" aria-label="Collection summary">
          {have} of {total} cards unlocked · {status.packsOpened} pack{status.packsOpened === 1 ? "" : "s"} opened
          {copies ? " · each pulled card is one copy for your decks" : ""}
        </p>
        <div className="collection-progress" aria-label="Collection completion">
          <progress max={Math.max(1, total)} value={have} aria-label={`${total ? Math.round((have / total) * 100) : 0}% complete`} />
          <span className="small">{total ? Math.round((have / total) * 100) : 0}% complete</span>
          {foilCounts.map((f) => (
            <span key={f.kind.id} className="badge foil-badge" title={`Different cards you own as ${f.kind.name}`}>
              {f.kind.name}: {f.cards} of {total}
            </span>
          ))}
        </div>
        {crafting && (
          <div className="row wrap" role="group" aria-label="Crafting">
            <span className="badge balance">
              {crafting.name}: <strong>{crafting.dust}</strong>
              {crafting.icon ? ` ${crafting.icon}` : ""}
            </span>
            <button type="button" disabled={spares !== null && spares.gives === 0} onClick={() => setBreaking(true)}>
              Break down all spares{spares && spares.gives > 0 ? ` for ${dustText(spares.gives)}` : ""}
            </button>
            <span className="small muted">Click a card to make it or to break copies down.</span>
            {craftNote && (
              <span className={craftNote.bad ? "small danger-text" : "small"} role="status">
                {craftNote.text}
              </span>
            )}
          </div>
        )}
        {binder && asBinder ? (
          <BinderView
            snap={snap}
            cards={cards}
            ownership={status.cards}
            options={binder}
            onOpen={(c, print) => {
              setPreview(c.id);
              setPreviewPrint(print || null);
            }}
          />
        ) : (
          <>
            {filter === "craft" && shown.length === 0 && <p className="muted">There is no card you can make with what you have.</p>}
            <ul className="plain-list collection-grid" aria-label="Collection">
              {shown.map((c) => {
                const o = own.get(c.id);
                const open = unlocked(c.id);
                return (
                  <li key={c.id} className="collection-cell">
                    <button
                      type="button"
                      className="link"
                      style={{ width: "100%" }}
                      aria-label={`${c.name}${open ? "" : " (locked)"}`}
                      onClick={() => {
                        setPreview(c.id);
                        setPreviewPrint(null);
                      }}
                    >
                      <CardFace card={c} snap={snap} width="100%" className={open ? "" : "locked"} />
                    </button>
                    {!open && <span className="badge">Locked</span>}
                    {open && copies && o && o.allowed !== null && <span className="badge good">× {o.allowed}</span>}
                    {printsOf(c.id).map(([k, n]) => (
                      <span key={k} className="badge foil-badge">
                        {printName(c, k, foilKinds)}
                        {n > 1 ? ` × ${n}` : ""}
                      </span>
                    ))}
                  </li>
                );
              })}
            </ul>
          </>
        )}
      </Section>

      {preview && byId.get(preview) && (
        <div className="pack-overlay" onMouseDown={(e) => e.target === e.currentTarget && setPreview(null)}>
          <CardFace {...printLook(byId.get(preview)!, previewPrint, foilKinds)} snap={snap} width={300} live />
          {!unlocked(preview) && <p className="muted">Locked: open packs{crafting && craftable.get(preview)?.makeable ? " or make it" : ""} to get this card.</p>}
          {printsOf(preview).length > 0 && (
            <div className="segmented" role="group" aria-label="Show as">
              <button type="button" aria-pressed={!previewPrint} onClick={() => setPreviewPrint(null)}>
                Normal
              </button>
              {printsOf(preview).map(([k]) => (
                <button key={k} type="button" aria-pressed={previewPrint === k} onClick={() => setPreviewPrint(k)}>
                  {printName(byId.get(preview)!, k, foilKinds)}
                </button>
              ))}
            </div>
          )}
          {crafting && <CraftPanel key={preview} card={byId.get(preview)!} craft={crafting} foils={foilKinds} run={craft!} />}
          <button type="button" onClick={() => setPreview(null)}>
            Close
          </button>
        </div>
      )}

      {breaking && (
        <ConfirmDialog
          title="Break down all spares"
          message={
            spares
              ? `Break down ${spares.copies} spare cop${spares.copies === 1 ? "y" : "ies"} for ${dustText(spares.gives)}? You keep every copy your decks can use. Foils are not broken down.`
              : `Break down every copy your decks cannot use? Foils are not broken down.`
          }
          confirmLabel="Break down"
          onCancel={() => setBreaking(false)}
          onConfirm={() => void breakSpares()}
        />
      )}

      {carousel && <PackCarousel style={openingScene(snap)} packs={packs} imageUrl={imageUrl} canOpen={canOpen} actions={packButtons} balances={balances} onClose={() => setCarousel(false)} />}

      {opening && (
        <OpeningPack
          key={round}
          pack={opening.pack}
          count={opening.count}
          snap={snap}
          cards={byId}
          open={() => openPacks(opening.pack.id, opening.count, opening.pay)}
          onDone={() => setOpening(null)}
          again={(opening.pay === "granted" ? granted(opening.pack) : opening.pay === "currency" ? mostWithMoney(opening.pack) : mostWithPoints(opening.pack)) >= opening.count}
        />
      )}

      {deckOpening && (
        <DeckOpener
          style={openingScene(snap)}
          name={deckOpening.deck.name}
          cover={deckOpening.deck.coverCardId && byId.get(deckOpening.deck.coverCardId) ? <CardFace card={byId.get(deckOpening.deck.coverCardId)!} snap={snap} width={150} /> : <span>{deckOpening.deck.name}</span>}
          cards={deckOpening.cards}
          renderCard={(id) => (byId.get(id) ? <CardFace card={byId.get(id)!} snap={snap} width="100%" live /> : null)}
          onDone={() => setDeckOpening(null)}
        />
      )}
    </div>
  );
}
