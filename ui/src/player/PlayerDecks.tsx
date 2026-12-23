// The Player's deck screen: premade decks to look at and copy, and, when the
// game allows it, the player's own decks built from every card in the game.
import { cardsCanBeLocked, notFoundYet } from "../campaigns/model";
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Card, DeckEntry, DeckKind, DeckReport, SetupSnapshot } from "../api/types";
import { PrintSheetDialog } from "../components/PrintSheetDialog";
import { ConfirmDialog, Notice, Section } from "../components/ui";
import { CardSides, useCardHover, useStoredFilters } from "../cards/CardHover";
import { elementIds } from "../render/resolve";
import { CardFace } from "../render/CardFace";
import { DeckBadge } from "../routes/DeckBuilder";
import { playerApi, type PackStatus, type PlayerDeck } from "./api";

interface Draft {
  id: string | null;
  name: string;
  description: string;
  cards: DeckEntry[];
  /** The deck's leader (games with a leader rule). */
  leaderId: string | null;
  /** Primary or secondary (games with a secondary deck rule). */
  kind?: DeckKind;
}

const size = (cards: DeckEntry[]) => cards.reduce((n, e) => n + e.count, 0);

export function PlayerDecks({ canBuild, gameId }: { canBuild: boolean; /** Keeps the card search for this game between visits. */ gameId?: string }) {
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<PlayerDeck[]>([]);
  const [reports, setReports] = useState<Record<string, DeckReport>>({});
  const [draft, setDraft] = useState<Draft | null>(null);
  const [viewing, setViewing] = useState<string | null>(null);
  const [filters, setFilters, clearFilters] = useStoredFilters(gameId ? `player-deck-filters:${gameId}` : null, { search: "", typeId: "", elementId: "" });
  const { search, typeId, elementId } = filters;
  const [preview, setPreview] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<PlayerDeck | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [printing, setPrinting] = useState<PlayerDeck | null>(null);
  const [busy, setBusy] = useState(false);
  /** Games with card packs: what the player has unlocked. */
  const [owned, setOwned] = useState<PackStatus | null>(null);
  const zoom = useCardHover(snap);

  const load = useCallback(async () => {
    try {
      const [s, c, d] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.decks()]);
      setOwned(cardsCanBeLocked(s.rules) ? await playerApi.packStatus() : null);
      setSnap(s);
      setCards(c);
      setDecks(d);
      const rs = await Promise.all(d.map((x) => api.checkDeck(x.id).catch(() => undefined)));
      const out: Record<string, DeckReport> = {};
      d.forEach((x, i) => {
        if (rs[i]) out[x.id] = rs[i]!;
      });
      setReports(out);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  const byId = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  /** Copies of a card the player may use (Infinity: as many as the deck rules allow). */
  const allowedOf = useMemo(() => {
    const m = new Map((owned?.cards ?? []).map((o) => [o.cardId, o.allowed]));
    return (id: string) => {
      const a = m.get(id);
      return a === undefined || a === null ? Infinity : a;
    };
  }, [owned]);
  const shown = useMemo(() => {
    const q = search.trim().toLowerCase();
    return cards.filter(
      (c) =>
        (!q || c.name.toLowerCase().includes(q)) &&
        (!typeId || c.cardTypeId === typeId) &&
        (!elementId || !snap || elementIds(c, snap).includes(elementId)) &&
        allowedOf(c.id) > 0,
    );
  }, [cards, search, typeId, elementId, snap, allowedOf]);
  const secret = snap ? notFoundYet(snap.rules, owned?.cards) : null;
  const lockedCount = owned ? cards.filter((c) => allowedOf(c.id) === 0 && !secret?.has(c.id)).length : 0;

  if (!snap) return <p className="muted">{error ?? "Loading…"}</p>;

  const setCount = (cardId: string, count: number) => {
    if (!draft) return;
    const rest = draft.cards.filter((e) => e.cardId !== cardId);
    const cardsNext = count > 0 ? [...rest, { cardId, count }] : rest;
    // Keep the list order stable: by card name.
    cardsNext.sort((a, b) => (byId.get(a.cardId)?.name ?? "").localeCompare(byId.get(b.cardId)?.name ?? ""));
    setDraft({ ...draft, cards: cardsNext });
  };
  const countOf = (cardId: string) => draft?.cards.find((e) => e.cardId === cardId)?.count ?? 0;

  async function save() {
    if (!draft) return;
    setBusy(true);
    setError(null);
    try {
      await playerApi.saveDeck({ id: draft.id, name: draft.name, description: draft.description, cards: draft.cards, leaderId: draft.leaderId, ...(draft.kind === "secondary" ? { kind: "secondary" as const } : {}) });
      setDraft(null);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function remove(d: PlayerDeck) {
    setConfirmDelete(null);
    try {
      await playerApi.deleteDeck(d.id);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function exportDeck(d: PlayerDeck) {
    setError(null);
    setNotice(null);
    try {
      const dest = await dialogs.saveDeckFile(`${d.name.replace(/[\\/:*?"<>|]+/g, "_")}.cfdeck`);
      if (!dest) return;
      await playerApi.exportDeck(d.id, dest);
      setNotice(`Exported “${d.name}” to ${dest}.`);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function importDeck() {
    setError(null);
    setNotice(null);
    try {
      const file = await dialogs.pickDeckFile();
      if (!file) return;
      const r = await playerApi.importDeck(file);
      await load();
      setViewing(r.deck.id);
      const parts = [`Imported “${r.deck.name}”.`];
      if (r.otherSource) parts.push(`The file was made for “${r.otherSource}”, so cards were matched by name.`);
      if (r.matchedByName.length > 0) parts.push(`Matched by name: ${r.matchedByName.join(", ")}.`);
      if (r.unmatched.length > 0) parts.push(`Not in this game, left out: ${r.unmatched.join(", ")}.`);
      setNotice(parts.join(" "));
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const foilKinds = snap.rules.packs?.foils ?? [];
  const ownedFoils = (cardId: string) => {
    const mine = owned?.cards.find((o) => o.cardId === cardId)?.foils ?? {};
    return foilKinds.filter((f) => (mine[f.id] ?? 0) > 0);
  };
  async function chooseFoil(d: PlayerDeck, cardId: string, kind: string) {
    const next = { ...(d.foils ?? {}) };
    if (kind) next[cardId] = kind;
    else delete next[cardId];
    try {
      const saved = await playerApi.setDeckFoils(d.id, next);
      setDecks((all) => all.map((x) => (x.id === saved.id ? saved : x)));
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const deckList = (d: { cards: DeckEntry[]; leaderId?: string | null }, foilDeck?: PlayerDeck) => (
    <ul className="deck-cards">
      {snap.rules.deck.leader && d.leaderId && (
        <li {...zoom.hover(byId.get(d.leaderId))}>
          <button type="button" className="link" onClick={() => setPreview(d.leaderId!)}>
            {snap.rules.deck.leader.label || "Leader"}: {byId.get(d.leaderId)?.name ?? "Unknown card"}
          </button>
        </li>
      )}
      {d.cards.map((e) => {
        const shiny = foilDeck ? ownedFoils(e.cardId) : [];
        return (
          <li key={e.cardId} {...zoom.hover(byId.get(e.cardId))}>
            <button type="button" className="link" onClick={() => setPreview(e.cardId)}>
              {e.count} × {byId.get(e.cardId)?.name ?? "Unknown card"}
            </button>
            {foilDeck && shiny.length > 0 && (
              <select className="small" aria-label={`Foil for ${byId.get(e.cardId)?.name ?? "card"}`} value={foilDeck.foils?.[e.cardId] ?? ""} onChange={(ev) => void chooseFoil(foilDeck, e.cardId, ev.target.value)}>
                <option value="">Normal</option>
                {shiny.map((f) => (
                  <option key={f.id} value={f.id}>
                    {f.name}
                  </option>
                ))}
              </select>
            )}
          </li>
        );
      })}
    </ul>
  );

  const secondaryRule = snap.rules.deck.secondary;
  const kindLabel = (k: DeckKind | undefined) => (k === "secondary" ? secondaryRule?.label || "Secondary" : secondaryRule?.primaryLabel || "Primary");
  const leaderRule = snap.rules.deck.leader;
  const leaderLabel = leaderRule?.label || "Leader";

  if (draft) {
    const leader = draft.leaderId ? byId.get(draft.leaderId) : undefined;
    return (
      <div className="stack" aria-label="Deck editor">
        {error && <Notice kind="error">{error}</Notice>}
        <div className="row wrap">
          <label>
            Deck name
            <input value={draft.name} maxLength={80} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
          </label>
          {secondaryRule && (
            <label>
              Deck kind
              <select value={draft.kind ?? "primary"} onChange={(e) => setDraft({ ...draft, kind: e.target.value as DeckKind })}>
                <option value="primary">{kindLabel("primary")}</option>
                <option value="secondary">{kindLabel("secondary")}</option>
              </select>
            </label>
          )}
          <span className="muted">{size(draft.cards)} cards</span>
          {leaderRule && (
            <span className="row" aria-label={leaderLabel}>
              {leaderLabel}: {leader ? <strong>{leader.name}</strong> : <span className="muted">none</span>}
              {leader && (
                <button type="button" className="link small" onClick={() => setDraft({ ...draft, leaderId: null })}>
                  Clear
                </button>
              )}
            </span>
          )}
          <span className="spacer" />
          <button type="button" className="primary" disabled={busy || !draft.name.trim()} onClick={() => void save()}>
            Save deck
          </button>
          <button type="button" onClick={() => setDraft(null)}>
            Cancel
          </button>
        </div>
        <div className="grid-2">
          <Section title={owned ? "Your cards" : "All cards"}>
            <div className="row wrap">
              <input type="search" aria-label="Search cards" placeholder="Search cards" value={search} onChange={(e) => setFilters({ search: e.target.value })} />
              {snap.cardTypes.length > 1 && (
                <select aria-label="Card type filter" value={typeId} onChange={(e) => setFilters({ typeId: e.target.value })}>
                  <option value="">All card types</option>
                  {snap.cardTypes.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.name}
                    </option>
                  ))}
                </select>
              )}
              {snap.elements.length > 0 && (
                <select aria-label="Element filter" value={elementId} onChange={(e) => setFilters({ elementId: e.target.value })}>
                  <option value="">All elements</option>
                  {snap.elements.map((x) => (
                    <option key={x.id} value={x.id}>
                      {x.name}
                    </option>
                  ))}
                </select>
              )}
              {(search || typeId || elementId) && (
                <button type="button" className="link small" onClick={clearFilters}>
                  Clear filters
                </button>
              )}
            </div>
            {lockedCount > 0 && (
              <p className="small muted">
                {lockedCount} locked card{lockedCount === 1 ? " is" : "s are"} not shown. Open packs to unlock more.
              </p>
            )}
            <ul className="deck-cards" style={{ maxHeight: 480, overflowY: "auto" }}>
              {shown.map((c) => (
                <li key={c.id} className="row" {...zoom.hover(c)}>
                  <button type="button" className="link" onClick={() => setPreview(c.id)}>
                    {c.name}
                  </button>
                  <span className="spacer" />
                  {leaderRule && draft.leaderId !== c.id && (
                    <button type="button" className="link small" aria-label={`Make ${c.name} the ${leaderLabel}`} onClick={() => setDraft({ ...draft, leaderId: c.id })}>
                      Make {leaderLabel}
                    </button>
                  )}
                  {leaderRule && draft.leaderId === c.id && <span className="badge good">{leaderLabel}</span>}
                  <button type="button" aria-label={`Remove ${c.name}`} disabled={countOf(c.id) === 0} onClick={() => setCount(c.id, countOf(c.id) - 1)}>
                    −
                  </button>
                  <span aria-label={`${c.name} copies`}>{countOf(c.id)}</span>
                  <button type="button" aria-label={`Add ${c.name}`} disabled={countOf(c.id) >= allowedOf(c.id)} onClick={() => setCount(c.id, countOf(c.id) + 1)}>
                    +
                  </button>
                  {Number.isFinite(allowedOf(c.id)) && <span className="small muted">of {allowedOf(c.id)}</span>}
                </li>
              ))}
            </ul>
          </Section>
          <Section title="Card">{preview && byId.get(preview) ? <CardSides card={byId.get(preview)!} snap={snap} width={260} /> : <p className="muted">Click a card to see it, or rest the pointer on it.</p>}</Section>
        </div>
        {zoom.overlay}
      </div>
    );
  }

  const current = decks.find((d) => d.id === viewing) ?? null;
  return (
    <div className="stack" aria-label="Decks">
      {error && <Notice kind="error">{error}</Notice>}
      {notice && (
        <Notice kind="success" onDismiss={() => setNotice(null)}>
          {notice}
        </Notice>
      )}
      {!canBuild && <p className="muted">This game is played with its premade decks.</p>}
      <div className="grid-2">
        <Section
          title="Decks"
          actions={
            canBuild ? (
              <>
                <button type="button" onClick={() => void importDeck()}>
                  Import deck
                </button>
                <button type="button" onClick={() => setDraft({ id: null, name: "New deck", description: "", cards: [], leaderId: null })}>
                  New deck
                </button>
              </>
            ) : undefined
          }
        >
          <ul className="plain-list stack">
            {decks.map((d) => (
              <li key={d.id} className="row wrap">
                <button type="button" className="link" onClick={() => setViewing(d.id)}>
                  {d.name}
                </button>
                <span className="muted small">
                  {size(d.cards)} cards{secondaryRule ? ` · ${kindLabel(d.kind)}` : ""}{d.premade ? " · premade" : ""}
                  {d.missingCards > 0 ? ` · ${d.missingCards} cards no longer in the game` : ""}
                </span>
                <DeckBadge report={reports[d.id]} />
                <span className="spacer" />
                {canBuild && (
                  <button type="button" onClick={() => setDraft({ id: null, name: `${d.name} (copy)`.slice(0, 80), description: d.description, cards: d.cards, leaderId: d.leaderId ?? null, kind: d.kind })}>
                    Copy
                  </button>
                )}
                {canBuild && !d.premade && (
                  <>
                    <button type="button" onClick={() => setDraft({ id: d.id, name: d.name, description: d.description, cards: d.cards, leaderId: d.leaderId ?? null, kind: d.kind })}>
                      Edit
                    </button>
                    <button type="button" className="danger" onClick={() => setConfirmDelete(d)}>
                      Delete
                    </button>
                  </>
                )}
              </li>
            ))}
          </ul>
        </Section>
        <Section title={current ? current.name : "Deck"}>
          {current ? (
            <>
              <div className="row wrap">
                <button type="button" onClick={() => void exportDeck(current)}>
                  Export
                </button>
                <button type="button" onClick={() => setPrinting(current)}>
                  Print sheets
                </button>
              </div>
              {current.description && <p className="muted">{current.description}</p>}
              {reports[current.id] && !reports[current.id].valid && (
                <ul className="plain-list small">
                  {reports[current.id].problems.map((p, i) => (
                    <li key={i} className="danger-text">
                      {p.message}
                    </li>
                  ))}
                </ul>
              )}
              {deckList(current, current.premade ? undefined : current)}
              {preview && byId.get(preview) && (current.foils?.[preview] ? <CardFace card={byId.get(preview)!} snap={snap} width={220} foil={foilKinds.find((f) => f.id === current.foils![preview])} /> : <CardSides card={byId.get(preview)!} snap={snap} width={220} />)}
            </>
          ) : (
            <p className="muted">Pick a deck to see its cards.</p>
          )}
        </Section>
      </div>
      {zoom.overlay}
      {printing && (
        <PrintSheetDialog
          deckName={printing.name}
          entries={printing.cards}
          leaderId={printing.leaderId}
          cards={byId}
          snap={snap}
          onClose={() => setPrinting(null)}
          onDone={(m) => {
            setPrinting(null);
            setNotice(m);
          }}
        />
      )}
      {confirmDelete && (
        <ConfirmDialog
          title="Delete deck"
          message={`Delete “${confirmDelete.name}”? This cannot be undone.`}
          confirmLabel="Delete"
          danger
          onCancel={() => setConfirmDelete(null)}
          onConfirm={() => void remove(confirmDelete)}
        />
      )}
    </div>
  );
}
