// The player's collection: every card of the game, the ones they have shown
// normally and the rest the way the creator chose (greyed, as a card back,
// or not at all). Used by the Collection screen and the Collection block.
import { useMemo, useState } from "react";
import type { Card, CardOwnership, CollectionOptions, SetupSnapshot } from "../api/types";
import { notFoundYet } from "../campaigns/model";
import { CardFace } from "../render/CardFace";
import { BinderView } from "../packs/BinderView";
import { livePrints, printLook, printName } from "../render/versions";
import { elementIds } from "../render/resolve";
import { cardRarity } from "../packs/model";
import { collectionEntries, completion } from "./model";
import { keptOut } from "../cards/keptOut";

export function CollectionView({
  snap,
  cards,
  ownership,
  options,
  compact = false,
}: {
  snap: SetupSnapshot;
  cards: Map<string, Card>;
  ownership: CardOwnership[] | null;
  options?: CollectionOptions;
  compact?: boolean;
}) {
  const locked = options?.locked ?? "greyed";
  const showCounts = options?.showCounts ?? true;
  const showCompletion = options?.showCompletion ?? true;
  const size = options?.cardSize ?? 180;
  const [q, setQ] = useState("");
  const [type, setType] = useState("");
  const [element, setElement] = useState("");
  const [rarity, setRarity] = useState("");
  const [ownedOnly, setOwnedOnly] = useState(false);
  const binder = options?.binder;
  const [asList, setAsList] = useState(false);
  const [zoom, setZoom] = useState<{ card: Card; print: string | null } | null>(null);
  const foils = snap.rules.packs?.foils ?? [];
  const special = zoom ? livePrints(zoom.card, ownership?.find((o) => o.cardId === zoom.card.id)?.foils, foils) : [];

  const all = useMemo(() => {
    const secret = notFoundYet(snap.rules, ownership);
    return [...cards.values()].filter((c) => !c.deletedAt && !keptOut(c, snap) && !secret.has(c.id)).sort((a, b) => a.name.localeCompare(b.name));
  }, [cards, snap, ownership]);
  const entries = useMemo(() => collectionEntries(all.map((c) => c.id), ownership), [all, ownership]);
  const owned = new Map(entries.map((e) => [e.cardId, e]));
  const pct = completion(entries);
  const have = entries.filter((e) => e.owned).length;

  const shown = all.filter((c) => {
    const e = owned.get(c.id)!;
    if (!e.owned && (locked === "hidden" || ownedOnly)) return false;
    if (q && !c.name.toLowerCase().includes(q.trim().toLowerCase())) return false;
    if (type && c.cardTypeId !== type) return false;
    if (element && !elementIds(c, snap).includes(element)) return false;
    if (rarity && cardRarity(c, snap) !== rarity) return false;
    return true;
  });

  return (
    <div className={`front-collection stack${compact ? " compact" : ""}`}>
      {binder && (
        <div className="segmented" role="group" aria-label="Show the collection as">
          <button type="button" aria-pressed={!asList} onClick={() => setAsList(false)}>
            Binders
          </button>
          <button type="button" aria-pressed={asList} onClick={() => setAsList(true)}>
            All cards
          </button>
        </div>
      )}
      {binder && !asList ? (
        <BinderView snap={snap} cards={all} ownership={ownership} options={binder} showCounts={showCounts} onOpen={(card, print) => setZoom({ card, print })} />
      ) : (
        <>
          <div className="row wrap front-collection-tools">
            <input aria-label="Search the collection" placeholder="Search" value={q} onChange={(e) => setQ(e.target.value)} />
            {snap.cardTypes.length > 1 && (
              <select aria-label="Card type" value={type} onChange={(e) => setType(e.target.value)}>
                <option value="">Every type</option>
                {snap.cardTypes.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
              </select>
            )}
            {snap.elements.length > 0 && (
              <select aria-label="Element" value={element} onChange={(e) => setElement(e.target.value)}>
                <option value="">Every element</option>
                {snap.elements.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
              </select>
            )}
            {snap.rarities.length > 0 && (
              <select aria-label="Rarity" value={rarity} onChange={(e) => setRarity(e.target.value)}>
                <option value="">Every rarity</option>
                {snap.rarities.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
              </select>
            )}
            {ownership && locked !== "hidden" && (
              <label className="check">
                <input type="checkbox" checked={ownedOnly} onChange={(e) => setOwnedOnly(e.target.checked)} />
                Only cards I have
              </label>
            )}
            {showCompletion && ownership && (
              <span className="front-completion" aria-label="Collection completion">
                {have} of {entries.length} cards · {pct}%
                <span className="front-completion-bar" aria-hidden>
                  <span style={{ width: `${pct}%` }} />
                </span>
              </span>
            )}
          </div>
          {shown.length === 0 ? (
            <p className="muted">{all.length === 0 ? "This game has no cards yet." : "No cards match."}</p>
          ) : (
            <ul className="front-collection-grid" aria-label="Cards" style={{ ["--coll-h" as string]: `${size}px` }}>
              {shown.map((c) => {
                const e = owned.get(c.id)!;
                const silhouette = !e.owned && locked === "silhouette";
                return (
                  <li key={c.id} className={`front-collection-card${e.owned ? "" : " locked"}${silhouette ? " silhouette" : ""}`}>
                    <button type="button" aria-label={`${c.name}${e.owned ? "" : " (locked)"}`} onClick={() => !silhouette && setZoom({ card: c, print: null })} disabled={silhouette}>
                      {silhouette ? <span className="front-silhouette" aria-hidden /> : <CardFace card={c} snap={snap} />}
                    </button>
                    <span className="small front-collection-name">
                      {c.name}
                      {showCounts && ownership && e.owned && e.copies !== null && <span className="badge">×{e.copies}</span>}
                    </span>
                  </li>
                );
              })}
            </ul>
          )}
        </>
      )}
      {zoom && (
        <div className="front-zoom" role="dialog" aria-label={zoom.card.name} onClick={() => setZoom(null)}>
          <div className="front-zoom-card">
            <CardFace {...printLook(zoom.card, zoom.print, foils)} snap={snap} live />
          </div>
          {special.length > 0 && (
            <div className="segmented" role="group" aria-label="Show as" onClick={(e) => e.stopPropagation()}>
              <button type="button" aria-pressed={!zoom.print} onClick={() => setZoom({ ...zoom, print: null })}>
                Normal
              </button>
              {special.map(([k]) => (
                <button key={k} type="button" aria-pressed={zoom.print === k} onClick={() => setZoom({ ...zoom, print: k })}>
                  {printName(zoom.card, k, foils)}
                </button>
              ))}
            </div>
          )}
          <button type="button" onClick={() => setZoom(null)}>
            Close
          </button>
        </div>
      )}
    </div>
  );
}
