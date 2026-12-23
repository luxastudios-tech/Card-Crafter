// Sealed and draft: the screen a player sees. Start an event, draft cards
// pick by pick, build a deck from the pool, and play the computer rivals.
// Homebrew Player shows it with the player's stored event; the studio's
// Sealed & draft test shows it with a pretend one, so both work the same.
// Every rule (what is in a pack, what the computers pick, which decks are
// valid) is decided by the engine; this screen only shows and asks.
import { useMemo, useState, type ReactNode } from "react";
import { errorMessage } from "../api/client";
import type { AiLevel, Card, DeckEntry, LimitedMode, LimitedView, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice, Section } from "../components/ui";
import { CardSides, useCardHover } from "../cards/CardHover";
import { CardFace } from "../render/CardFace";
import { packRules } from "../packs/model";

export interface LimitedBackend {
  start: (mode: LimitedMode) => Promise<LimitedView>;
  pick: (cardId: string) => Promise<LimitedView>;
  saveDeck: (cards: DeckEntry[], leaderId: string | null, auto: boolean) => Promise<LimitedView>;
  end: () => Promise<void>;
  /** Start a match against a rival; the caller then shows the table. */
  play: (rival: number, level: AiLevel) => Promise<void>;
}

export interface LimitedScreenProps {
  snap: SetupSnapshot;
  cards: Card[];
  view: LimitedView | null;
  backend: LimitedBackend;
  onView: (v: LimitedView | null) => void;
  /** Part of something bigger, such as a tournament: shown instead of the rivals; ending the event is left to it. */
  instead?: (ready: boolean) => ReactNode;
  /** What the deck is called there, instead of "Sealed". */
  title?: string;
}

const MODE_NAME: Record<LimitedMode, string> = { sealed: "Sealed", draft: "Draft" };

/** What a sealed event or a draft is, in words, from the game's rules. */
export function limitedSummary(snap: SetupSnapshot): { sealed: string | null; draft: string | null; deck: string } {
  const rules = packRules(snap);
  const l = rules.limited ?? {};
  const packName = (id: string) => rules.packs?.find((p) => p.id === id)?.name ?? "a missing pack";
  const sealedPacks = l.sealed?.packs ?? [];
  const sealedCount = sealedPacks.reduce((n, p) => n + p.count, 0);
  const sealed = l.sealed?.enabled
    ? `Open ${sealedCount} pack${sealedCount === 1 ? "" : "s"} (${sealedPacks.map((p) => `${p.count} × ${packName(p.packId)}`).join(", ")}) and build a deck from what comes out.`
    : null;
  const rounds = l.draft?.rounds ?? [];
  const seats = l.draft?.seats ?? 8;
  const draft = l.draft?.enabled
    ? `Draft with ${seats - 1} computer drafter${seats === 2 ? "" : "s"}: ${rounds.length} round${rounds.length === 1 ? "" : "s"} (${rounds.map(packName).join(", ")}). Take one card from your pack, pass the rest, and build a deck from your picks.`
    : null;
  const min = l.deck?.minCards ?? snap.rules.deck.minSize;
  const max = l.deck?.minCards !== undefined || l.deck?.maxCards !== undefined ? l.deck?.maxCards : snap.rules.deck.maxSize;
  const free = l.deck?.freeCards?.length ?? 0;
  const deck = `Decks need ${max ? `${min} to ${max}` : `at least ${min}`} cards${free > 0 ? `; ${free} free card${free === 1 ? "" : "s"} can be added as often as you like` : ""}.`;
  return { sealed, draft, deck };
}

function counts(ids: string[]): Map<string, number> {
  const m = new Map<string, number>();
  for (const id of ids) m.set(id, (m.get(id) ?? 0) + 1);
  return m;
}

export function LimitedScreen({ snap, cards, view, backend, onView, instead, title }: LimitedScreenProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [ending, setEnding] = useState(false);
  const [preview, setPreview] = useState<string | null>(null);
  const [level, setLevel] = useState<AiLevel>("normal");
  const zoom = useCardHover(snap);
  const byId = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const summary = limitedSummary(snap);
  const elementName = (id: string) => snap.elements.find((e) => e.id === id)?.name ?? id;
  const leaderRule = snap.rules.deck.leader;

  async function run(f: () => Promise<LimitedView | null | void>) {
    setBusy(true);
    setError(null);
    try {
      const v = await f();
      if (v !== undefined) onView(v);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  const errorNotice = error && (
    <Notice kind="error" onDismiss={() => setError(null)}>
      {error}
    </Notice>
  );
  const cardButton = (id: string, label: string, onClick: () => void, extra?: string) => {
    const c = byId.get(id);
    if (!c) return null;
    return (
      <button type="button" className="link" style={{ width: "100%" }} aria-label={`${label} ${c.name}${extra ?? ""}`} disabled={busy} onClick={onClick} {...zoom.hover(c)}>
        <CardFace card={c} snap={snap} width="100%" />
      </button>
    );
  };
  const previewOverlay = (
    <>
      {zoom.overlay}
      {preview && byId.get(preview) && (
        <div className="pack-overlay" onMouseDown={(e) => e.target === e.currentTarget && setPreview(null)}>
          <CardSides card={byId.get(preview)!} snap={snap} width={300} />
          <button type="button" onClick={() => setPreview(null)}>
            Close
          </button>
        </div>
      )}
    </>
  );

  // ----------------------------------------------------- no event yet
  if (!view) {
    return (
      <div className="stack" aria-label="Sealed and draft">
        {errorNotice}
        <Section title="Start an event">
          <p className="small muted">{summary.deck} The cards of an event are only for that event: they do not join your collection.</p>
          <ul className="plain-list limited-modes" aria-label="Events">
            {(["sealed", "draft"] as const).map((m) =>
              summary[m] ? (
                <li key={m} className="panel stack">
                  <h3>{MODE_NAME[m]}</h3>
                  <p>{summary[m]}</p>
                  <div>
                    <button type="button" className="primary" disabled={busy} onClick={() => void run(() => backend.start(m))}>
                      {m === "sealed" ? "Open sealed packs" : "Start a draft"}
                    </button>
                  </div>
                </li>
              ) : null,
            )}
          </ul>
          {!summary.sealed && !summary.draft && <p className="muted">This game has no sealed or draft events.</p>}
        </Section>
      </div>
    );
  }

  const endButton = !instead && (
    <button type="button" className="danger" disabled={busy} onClick={() => setEnding(true)}>
      End event
    </button>
  );
  const endDialog = ending && (
    <ConfirmDialog
      title="End event"
      message="End this event? Its cards and your deck for it are gone, and you can start a new one."
      confirmLabel="End event"
      danger
      onCancel={() => setEnding(false)}
      onConfirm={() => {
        setEnding(false);
        void run(async () => {
          await backend.end();
          return null;
        });
      }}
    />
  );

  // ----------------------------------------------------------- drafting
  const d = view.draft;
  if (d && !d.done) {
    const packName = packRules(snap).packs?.find((p) => p.id === d.packId)?.name ?? "Pack";
    return (
      <div className="stack" aria-label="Sealed and draft">
        {errorNotice}
        <Section title={`Draft: round ${d.round} of ${d.rounds}, pick ${d.pick}`} actions={endButton}>
          <p className="small muted" aria-label="Draft status">
            {packName} · {d.pack.length} card{d.pack.length === 1 ? "" : "s"} left in this pack · the rest is passed to the {d.passLeft ? "left" : "right"} · {view.rivals.length} computer drafter{view.rivals.length === 1 ? "" : "s"}
          </p>
          <p>Pick a card to keep. The computer drafters pick at the same time, then the packs move on.</p>
          <ul className="plain-list collection-grid limited-pack" aria-label="Your pack">
            {d.pack.map((id, i) => (
              <li key={`${id}-${i}`} className="collection-cell">
                {cardButton(id, "Pick", () => void run(() => backend.pick(id)))}
              </li>
            ))}
          </ul>
        </Section>
        <Section title={`Your picks (${view.pool.length})`}>
          {view.pool.length === 0 ? (
            <p className="muted small">Nothing yet.</p>
          ) : (
            <ul className="plain-list collection-grid limited-picks" aria-label="Your picks">
              {view.pool.map((id, i) => (
                <li key={`${id}-${i}`} className="collection-cell">
                  {cardButton(id, "Look at", () => setPreview(id))}
                </li>
              ))}
            </ul>
          )}
        </Section>
        {previewOverlay}
        {endDialog}
      </div>
    );
  }

  // ------------------------------------------------------ deck building
  const pool = counts(view.pool);
  const inDeck = new Map(view.deck.map((e) => [e.cardId, e.count]));
  const free = new Set(view.freeCards);
  const leaderUses = (id: string) => (view.leaderId === id ? 1 : 0);
  const left = (id: string) => (pool.get(id) ?? 0) - (inDeck.get(id) ?? 0) - leaderUses(id);
  const poolIds = [...pool.keys()].sort((a, b) => (byId.get(a)?.name ?? "").localeCompare(byId.get(b)?.name ?? ""));
  const report = view.report;
  const size = report.size;

  const save = (deck: DeckEntry[], leaderId: string | null) => void run(() => backend.saveDeck(deck, leaderId, false));
  const change = (id: string, by: number) => {
    const next = new Map(inDeck);
    const n = Math.max(0, (next.get(id) ?? 0) + by);
    if (n === 0) next.delete(id);
    else next.set(id, n);
    save(
      [...next.entries()].filter(([, c]) => c > 0).map(([cardId, count]) => ({ cardId, count })),
      view.leaderId,
    );
  };
  const deckRows = [...view.deck].sort((a, b) => (byId.get(a.cardId)?.name ?? "").localeCompare(byId.get(b.cardId)?.name ?? ""));
  const leaderChoices = poolIds.filter((id) => free.has(id) || (pool.get(id) ?? 0) - (inDeck.get(id) ?? 0) > 0 || view.leaderId === id).concat(view.freeCards.filter((id) => !pool.has(id)));

  return (
    <div className="stack" aria-label="Sealed and draft">
      {errorNotice}
      <Section
        title={title ?? `${MODE_NAME[view.mode]}: build your deck`}
        actions={
          <>
            <button type="button" disabled={busy} onClick={() => void run(() => backend.saveDeck([], null, true))}>
              Build it for me
            </button>
            <button type="button" disabled={busy || (view.deck.length === 0 && !view.leaderId)} onClick={() => save([], null)}>
              Clear deck
            </button>
            {endButton}
          </>
        }
      >
        <p className="small muted">
          {summary.deck} Click a card in your pool to add it, and a card in your deck to take it out. Your deck is kept as you go.
        </p>
        <p aria-label="Deck size" className={report.valid ? "" : "muted"}>
          <strong>{size}</strong> card{size === 1 ? "" : "s"} in your deck{" "}
          {report.valid ? <span className="badge good">Ready to play</span> : <span className="badge bad">Not ready</span>}
        </p>
        {report.problems.length > 0 && (
          <ul className="small" aria-label="Deck problems">
            {report.problems.map((p, i) => (
              <li key={i}>{p.message}</li>
            ))}
          </ul>
        )}
        {leaderRule && (
          <label>
            {leaderRule.label || "Leader"}
            <select aria-label={leaderRule.label || "Leader"} value={view.leaderId ?? ""} disabled={busy} onChange={(e) => save(view.deck, e.target.value || null)}>
              <option value="">None chosen</option>
              {leaderChoices.map((id) => (
                <option key={id} value={id}>
                  {byId.get(id)?.name ?? id}
                </option>
              ))}
            </select>
          </label>
        )}
      </Section>

      <div className="grid-2 limited-builder">
        <Section title={`Your pool (${view.pool.length})`}>
          <ul className="plain-list collection-grid" aria-label="Your pool">
            {poolIds.map((id) => {
              const n = left(id);
              return (
                <li key={id} className="collection-cell">
                  {n > 0 ? cardButton(id, "Add", () => change(id, 1)) : <div className="locked" {...zoom.hover(byId.get(id))}>{byId.get(id) && <CardFace card={byId.get(id)!} snap={snap} width="100%" className="locked" />}</div>}
                  <span className={`badge ${n > 0 ? "good" : ""}`}>× {n}</span>
                </li>
              );
            })}
          </ul>
          {view.freeCards.length > 0 && (
            <>
              <h3>Free cards</h3>
              <p className="small muted">Add as many as you like.</p>
              <ul className="plain-list collection-grid" aria-label="Free cards">
                {view.freeCards.map((id) => (
                  <li key={id} className="collection-cell">
                    {cardButton(id, "Add", () => change(id, 1), " (free)")}
                    <span className="badge good">Free</span>
                  </li>
                ))}
              </ul>
            </>
          )}
        </Section>
        <Section title={`Your deck (${size})`}>
          {deckRows.length === 0 ? (
            <p className="muted small">Empty. Add cards from your pool, or click Build it for me.</p>
          ) : (
            <ul className="pack-card-list" aria-label="Your deck">
              {deckRows.map((e) => (
                <li key={e.cardId} className="row" {...zoom.hover(byId.get(e.cardId))}>
                  <button type="button" className="link" onClick={() => setPreview(e.cardId)}>
                    {byId.get(e.cardId)?.name ?? "Missing card"}
                  </button>
                  <span className="spacer" />
                  <span className="small muted">× {e.count}</span>
                  <button type="button" aria-label={`Take out ${byId.get(e.cardId)?.name ?? "card"}`} disabled={busy} onClick={() => change(e.cardId, -1)}>
                    −
                  </button>
                  <button type="button" aria-label={`Add another ${byId.get(e.cardId)?.name ?? "card"}`} disabled={busy || (!free.has(e.cardId) && left(e.cardId) <= 0)} onClick={() => change(e.cardId, 1)}>
                    +
                  </button>
                </li>
              ))}
            </ul>
          )}
        </Section>
      </div>

      {instead ? instead(report.valid) : <Section title="Play your rivals">
        <p className="small muted">
          Each rival {view.mode === "draft" ? "drafted at your table" : "opened the same packs"} and built a deck from its own cards. You play Player 1; the computer sees only what a player would.
        </p>
        <label>
          Computer
          <select aria-label="Computer level" value={level} onChange={(e) => setLevel(e.target.value as AiLevel)}>
            <option value="easy">Easy</option>
            <option value="normal">Normal</option>
          </select>
        </label>
        <ul className="pack-card-list" aria-label="Rivals">
          {view.rivals.map((r) => (
            <li key={r.index} className="row">
              <strong>{r.name}</strong>
              <span className="small muted">
                {r.cards} cards{r.elements.length > 0 ? ` · ${r.elements.map(elementName).join(" and ")}` : ""}
              </span>
              <span className="spacer" />
              <button
                type="button"
                className="primary"
                aria-label={`Play ${r.name}`}
                disabled={busy || !report.valid}
                title={report.valid ? undefined : "Fix your deck first"}
                onClick={() => void run(() => backend.play(r.index, level))}
              >
                Play
              </button>
            </li>
          ))}
        </ul>
      </Section>}
      {previewOverlay}
      {endDialog}
    </div>
  );
}
