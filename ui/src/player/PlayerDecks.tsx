// The Player's deck screen: premade decks to look at and copy, and, when the
// game allows it, the player's own decks built from every card in the game.
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, DeckEntry, DeckReport, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice, Section } from "../components/ui";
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
}

const size = (cards: DeckEntry[]) => cards.reduce((n, e) => n + e.count, 0);

export function PlayerDecks({ canBuild }: { canBuild: boolean }) {
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<PlayerDeck[]>([]);
  const [reports, setReports] = useState<Record<string, DeckReport>>({});
  const [draft, setDraft] = useState<Draft | null>(null);
  const [viewing, setViewing] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [preview, setPreview] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<PlayerDeck | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  /** Games with card packs: what the player has unlocked. */
  const [owned, setOwned] = useState<PackStatus | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, c, d] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.decks()]);
      setOwned(s.rules.packs?.enabled ? await playerApi.packStatus() : null);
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
    return cards.filter((c) => (!q || c.name.toLowerCase().includes(q)) && allowedOf(c.id) > 0);
  }, [cards, search, allowedOf]);
  const lockedCount = owned ? cards.filter((c) => allowedOf(c.id) === 0).length : 0;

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
      await playerApi.saveDeck({ id: draft.id, name: draft.name, description: draft.description, cards: draft.cards, leaderId: draft.leaderId });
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

  const deckList = (d: { cards: DeckEntry[]; leaderId?: string | null }) => (
    <ul className="deck-cards">
      {snap.rules.deck.leader && d.leaderId && (
        <li>
          <button type="button" className="link" onClick={() => setPreview(d.leaderId!)}>
            {snap.rules.deck.leader.label || "Leader"}: {byId.get(d.leaderId)?.name ?? "Unknown card"}
          </button>
        </li>
      )}
      {d.cards.map((e) => (
        <li key={e.cardId}>
          <button type="button" className="link" onClick={() => setPreview(e.cardId)}>
            {e.count} × {byId.get(e.cardId)?.name ?? "Unknown card"}
          </button>
        </li>
      ))}
    </ul>
  );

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
            <input type="search" aria-label="Search cards" placeholder="Search cards" value={search} onChange={(e) => setSearch(e.target.value)} />
            {lockedCount > 0 && (
              <p className="small muted">
                {lockedCount} locked card{lockedCount === 1 ? " is" : "s are"} not shown. Open packs to unlock more.
              </p>
            )}
            <ul className="deck-cards" style={{ maxHeight: 480, overflowY: "auto" }}>
              {shown.map((c) => (
                <li key={c.id} className="row">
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
          <Section title="Card">{preview && byId.get(preview) ? <CardFace card={byId.get(preview)!} snap={snap} width={260} /> : <p className="muted">Click a card to see it.</p>}</Section>
        </div>
      </div>
    );
  }

  const current = decks.find((d) => d.id === viewing) ?? null;
  return (
    <div className="stack" aria-label="Decks">
      {error && <Notice kind="error">{error}</Notice>}
      {!canBuild && <p className="muted">This game is played with its premade decks.</p>}
      <div className="grid-2">
        <Section
          title="Decks"
          actions={
            canBuild ? (
              <button type="button" onClick={() => setDraft({ id: null, name: "New deck", description: "", cards: [], leaderId: null })}>
                New deck
              </button>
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
                  {size(d.cards)} cards{d.premade ? " · premade" : ""}
                  {d.missingCards > 0 ? ` · ${d.missingCards} cards no longer in the game` : ""}
                </span>
                <DeckBadge report={reports[d.id]} />
                <span className="spacer" />
                {canBuild && (
                  <button type="button" onClick={() => setDraft({ id: null, name: `${d.name} (copy)`.slice(0, 80), description: d.description, cards: d.cards, leaderId: d.leaderId ?? null })}>
                    Copy
                  </button>
                )}
                {canBuild && !d.premade && (
                  <>
                    <button type="button" onClick={() => setDraft({ id: d.id, name: d.name, description: d.description, cards: d.cards, leaderId: d.leaderId ?? null })}>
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
              {deckList(current)}
              {preview && byId.get(preview) && <CardFace card={byId.get(preview)!} snap={snap} width={220} />}
            </>
          ) : (
            <p className="muted">Pick a deck to see its cards.</p>
          )}
        </Section>
      </div>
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
