// The Player's Packs screen: the game's card packs to open, and the
// player's collection (which cards are unlocked, and how many copies).
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, assetUrl, errorMessage } from "../api/client";
import type { Card, CardPack, SetupSnapshot } from "../api/types";
import { Notice, Section } from "../components/ui";
import { PackArt } from "../packs/PackArt";
import { PackOpener } from "../packs/PackOpener";
import { MAX_OPEN_AT_ONCE, packRules, rarityLook } from "../packs/model";
import { CardFace } from "../render/CardFace";
import { playerApi, type PackStatus } from "./api";

export function PlayerPacks() {
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [status, setStatus] = useState<PackStatus | null>(null);
  const [opening, setOpening] = useState<{ pack: CardPack; count: number } | null>(null);
  /** How many of each pack to open at once, by pack id. */
  const [qty, setQty] = useState<Record<string, number>>({});
  const [round, setRound] = useState(0);
  const [preview, setPreview] = useState<string | null>(null);
  const [filter, setFilter] = useState<"all" | "unlocked" | "locked">("all");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, c, st] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.packStatus()]);
      setSnap(s);
      setCards(c);
      setStatus(st);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  const byId = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const own = useMemo(() => new Map((status?.cards ?? []).map((c) => [c.cardId, c])), [status]);

  if (!snap || !status) return <p className="muted">{error ?? "Loading…"}</p>;
  const rules = packRules(snap);
  const packs = rules.packs ?? [];
  const unlocked = (id: string) => {
    const o = own.get(id);
    return !o || o.allowed === null || o.allowed > 0;
  };
  const total = cards.length;
  const have = cards.filter((c) => unlocked(c.id)).length;
  const shown = cards.filter((c) => filter === "all" || (filter === "unlocked") === unlocked(c.id));
  const imageUrl = (p: CardPack) => (p.look.imageAssetId ? assetUrl(p.look.imageAssetId) : null);
  const copies = rules.collection === "copies";
  /** Earned packs waiting to be opened; null when packs are opened freely. */
  const left = status.packsToOpen;
  const most = left === null ? MAX_OPEN_AT_ONCE : Math.min(MAX_OPEN_AT_ONCE, left);
  const howMany = (id: string) => Math.max(1, Math.min(qty[id] ?? 1, most));
  const earn = status.earning;
  const earnText = [earn.perWin > 0 && `${earn.perWin} per win`, earn.perLoss > 0 && `${earn.perLoss} per loss`].filter(Boolean).join(", ");

  return (
    <div className="stack" aria-label="Packs">
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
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
            {earnText ? ` Play matches to earn more (${earnText}${earn.minTurns > 1 ? `, from turn ${earn.minTurns}` : ""}).` : ""}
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
        title="Your collection"
        actions={
          <div className="segmented" role="group" aria-label="Show cards">
            {(["all", "unlocked", "locked"] as const).map((f) => (
              <button key={f} type="button" aria-pressed={filter === f} onClick={() => setFilter(f)}>
                {f === "all" ? "All" : f === "unlocked" ? "Unlocked" : "Locked"}
              </button>
            ))}
          </div>
        }
      >
        <p className="small muted" aria-label="Collection summary">
          {have} of {total} cards unlocked · {status.packsOpened} pack{status.packsOpened === 1 ? "" : "s"} opened
          {copies ? " · each pulled card is one copy for your decks" : ""}
        </p>
        <ul className="plain-list collection-grid" aria-label="Collection">
          {shown.map((c) => {
            const o = own.get(c.id);
            const open = unlocked(c.id);
            return (
              <li key={c.id} className="collection-cell">
                <button type="button" className="link" style={{ width: "100%" }} aria-label={`${c.name}${open ? "" : " (locked)"}`} onClick={() => setPreview(c.id)}>
                  <CardFace card={c} snap={snap} width="100%" className={open ? "" : "locked"} />
                </button>
                {!open && <span className="badge">Locked</span>}
                {open && copies && o && o.allowed !== null && <span className="badge good">× {o.allowed}</span>}
              </li>
            );
          })}
        </ul>
      </Section>

      {preview && byId.get(preview) && (
        <div className="pack-overlay" onMouseDown={(e) => e.target === e.currentTarget && setPreview(null)}>
          <CardFace card={byId.get(preview)!} snap={snap} width={300} />
          {!unlocked(preview) && <p className="muted">Locked: open packs to get this card.</p>}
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
            key={round}
            pack={opening.pack}
            count={opening.count}
            imageUrl={imageUrl(opening.pack)}
            open={async () => {
              const o = await playerApi.openPack(opening.pack.id, opening.count);
              setStatus(o.status);
              return o.packs.map((cs) => cs.map((c) => ({ cardId: c.cardId, isNew: c.new })));
            }}
            rarityOf={(id) => rarityLook(opening.pack, byId.get(id), snap)}
            renderCard={(id) => (byId.get(id) ? <CardFace card={byId.get(id)!} snap={snap} width="100%" /> : null)}
            onDone={() => setOpening(null)}
            onAgain={left === null || left >= opening.count ? () => setRound((r) => r + 1) : undefined}
          />
        </div>
      )}
    </div>
  );
}
