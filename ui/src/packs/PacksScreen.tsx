// The Packs screen a player sees: the game's card packs to open, and the
// player's collection (which cards are unlocked, and how many copies).
// CardForge Player shows it with the player's real collection; the studio's
// pack test shows it with a pretend one, so both look and work the same.
import { playEvent } from "../audio/player";
import { useMemo, useState } from "react";
import { assetUrl } from "../api/client";
import type { Card, CardPack, PackOpening, PackStatus, SetupSnapshot } from "../api/types";
import { Section } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { PackArt } from "./PackArt";
import { PackOpener } from "./PackOpener";
import { MAX_OPEN_AT_ONCE, packRules, rarityLook } from "./model";

export interface PacksScreenProps {
  snap: SetupSnapshot;
  cards: Card[];
  status: PackStatus;
  /** Open `count` packs; the caller keeps the new status. */
  openPacks: (packId: string, count: number) => Promise<PackOpening>;
  collectionTitle?: string;
}

export function PacksScreen({ snap, cards, status, openPacks, collectionTitle = "Your collection" }: PacksScreenProps) {
  const [opening, setOpening] = useState<{ pack: CardPack; count: number } | null>(null);
  /** How many of each pack to open at once, by pack id. */
  const [qty, setQty] = useState<Record<string, number>>({});
  const [round, setRound] = useState(0);
  const [preview, setPreview] = useState<string | null>(null);
  const [filter, setFilter] = useState<"all" | "unlocked" | "locked" | "foils">("all");
  const [previewFoil, setPreviewFoil] = useState<string | null>(null);

  const byId = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const own = useMemo(() => new Map(status.cards.map((c) => [c.cardId, c])), [status]);

  const rules = packRules(snap);
  const packs = rules.packs ?? [];
  const unlocked = (id: string) => {
    const o = own.get(id);
    return !o || o.allowed === null || o.allowed > 0;
  };
  const foilKinds = rules.foils ?? [];
  const foilById = new Map(foilKinds.map((f) => [f.id, f]));
  const foilsOf = (id: string) => Object.entries(own.get(id)?.foils ?? {}).filter(([k, n]) => n > 0 && foilById.has(k));
  const total = cards.length;
  const have = cards.filter((c) => unlocked(c.id)).length;
  const shown = cards.filter((c) => (filter === "foils" ? foilsOf(c.id).length > 0 : filter === "all" || (filter === "unlocked") === unlocked(c.id)));
  /** Different cards owned in each foil kind. */
  const foilCounts = foilKinds.map((f) => ({ kind: f, cards: cards.filter((c) => (own.get(c.id)?.foils?.[f.id] ?? 0) > 0).length }));
  const imageUrl = (p: CardPack) => (p.look.imageAssetId ? assetUrl(p.look.imageAssetId) : null);
  const copies = rules.collection === "copies";
  /** Earned packs waiting to be opened; null when packs are opened freely. */
  const left = status.packsToOpen ?? null;
  const most = left === null ? MAX_OPEN_AT_ONCE : Math.min(MAX_OPEN_AT_ONCE, left);
  const howMany = (id: string) => Math.max(1, Math.min(qty[id] ?? 1, most));
  const earn = status.earning;
  const earnText = earn ? [earn.perWin > 0 && `${earn.perWin} per win`, earn.perLoss > 0 && `${earn.perLoss} per loss`].filter(Boolean).join(", ") : "";

  return (
    <div className="stack" aria-label="Packs">
      <Section title="Open packs">
        {left !== null && packs.length > 0 && (
          <p className={left > 0 ? "" : "muted"} aria-label="Earned packs">
            {left > 0 ? (
              <>
                You have <strong>{left}</strong> pack{left === 1 ? "" : "s"} to open.
              </>
            ) : (
              "You have no packs to open."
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
                <div className="row pack-qty">
                  <label className="pack-qty">
                    <span className="small">Packs</span>
                    <select aria-label={`How many ${p.name} packs`} value={howMany(p.id)} disabled={most < 1} onChange={(e) => setQty({ ...qty, [p.id]: Number(e.target.value) })}>
                      {Array.from({ length: Math.max(1, most) }, (_, i) => (
                        <option key={i + 1} value={i + 1}>
                          {i + 1}
                        </option>
                      ))}
                    </select>
                  </label>
                  <button
                    type="button"
                    className="primary"
                    aria-label={`Open ${p.name}`}
                    disabled={most < 1}
                    onClick={() => {
                      setOpening({ pack: p, count: howMany(p.id) });
                      setRound((r) => r + 1);
                    }}
                  >
                    {howMany(p.id) > 1 ? `Open ${howMany(p.id)} packs` : "Open pack"}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </Section>

      <Section
        title={collectionTitle}
        actions={
          <div className="segmented" role="group" aria-label="Show cards">
            {(foilKinds.length ? (["all", "unlocked", "locked", "foils"] as const) : (["all", "unlocked", "locked"] as const)).map((f) => (
              <button key={f} type="button" aria-pressed={filter === f} onClick={() => setFilter(f)}>
                {f === "all" ? "All" : f === "unlocked" ? "Unlocked" : f === "locked" ? "Locked" : "Foils"}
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
                    setPreviewFoil(null);
                  }}
                >
                  <CardFace card={c} snap={snap} width="100%" className={open ? "" : "locked"} />
                </button>
                {!open && <span className="badge">Locked</span>}
                {open && copies && o && o.allowed !== null && <span className="badge good">× {o.allowed}</span>}
                {foilsOf(c.id).map(([k, n]) => (
                  <span key={k} className="badge foil-badge">
                    {foilById.get(k)!.name}
                    {n > 1 ? ` × ${n}` : ""}
                  </span>
                ))}
              </li>
            );
          })}
        </ul>
      </Section>

      {preview && byId.get(preview) && (
        <div className="pack-overlay" onMouseDown={(e) => e.target === e.currentTarget && setPreview(null)}>
          <CardFace card={byId.get(preview)!} snap={snap} width={300} foil={previewFoil ? foilById.get(previewFoil) : null} />
          {!unlocked(preview) && <p className="muted">Locked: open packs to get this card.</p>}
          {foilsOf(preview).length > 0 && (
            <div className="segmented" role="group" aria-label="Show as">
              <button type="button" aria-pressed={!previewFoil} onClick={() => setPreviewFoil(null)}>
                Normal
              </button>
              {foilsOf(preview).map(([k]) => (
                <button key={k} type="button" aria-pressed={previewFoil === k} onClick={() => setPreviewFoil(k)}>
                  {foilById.get(k)!.name}
                </button>
              ))}
            </div>
          )}
          <button type="button" onClick={() => setPreview(null)}>
            Close
          </button>
        </div>
      )}

      {opening && (
        <div className="pack-overlay" role="dialog" aria-label={`Opening ${opening.pack.name}`}>
          <h2>
            {opening.pack.name}
            {opening.count > 1 ? ` × ${opening.count}` : ""}
          </h2>
          <PackOpener
            onTear={() => playEvent(snap.rules.sound, "packOpen")}
            key={round}
            pack={opening.pack}
            count={opening.count}
            imageUrl={imageUrl(opening.pack)}
            open={async () => {
              const o = await openPacks(opening.pack.id, opening.count);
              return o.packs.map((cs) => cs.map((c) => ({ cardId: c.cardId, isNew: c.new, foil: c.foil ? (foilById.get(c.foil) ?? null) : null })));
            }}
            rarityOf={(id) => rarityLook(opening.pack, byId.get(id), snap)}
            renderCard={(id, foil) => (byId.get(id) ? <CardFace card={byId.get(id)!} snap={snap} width="100%" foil={foil} /> : null)}
            onDone={() => setOpening(null)}
            onAgain={left === null || left >= opening.count ? () => setRound((r) => r + 1) : undefined}
          />
        </div>
      )}
    </div>
  );
}
