// The Player's deck screen: premade decks to look at and copy, and, when the
// game allows it, the player's own decks built from every card in the game.
import { cardsCanBeLocked, notFoundYet } from "../campaigns/model";
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Card, DeckEntry, DeckKind, DeckReport, PrintCounts, Prints, SetupSnapshot } from "../api/types";
import { PrintSheetDialog } from "../components/PrintSheetDialog";
import { ConfirmDialog, Notice, Section } from "../components/ui";
import { CardSides, useCardHover, useStoredFilters } from "../cards/CardHover";
import { mayLead } from "../hub/ways";
import { elementIds } from "../render/resolve";
import { cardRarity } from "../packs/model";
import { FormatSelect } from "../setup/FormatSelect";
import { formatName, hasFormats, rulesFor, snapFor } from "../setup/formats";
import { CardFace } from "../render/CardFace";
import { PrintPicker } from "../cards/PrintPicker";
import { allPrints, livePrints, printLook, printName } from "../render/versions";
import { FinishDeckDialog } from "../decks/FinishDeckDialog";
import { DeckBadge } from "../decks/DeckBadge";
import { copiedPair, PairSection, pairForLeader, savedPairOf, type PairDraft } from "../decks/PairSection";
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
  /** A copied deck's chosen foils and versions. */
  prints?: Prints;
  /** The format it is built for (missing: the main one). */
  formatId?: string | null;
}

/** The looks to give a copy of a deck: the player's choices, or a premade deck's own. */
const chosenOnly = (d: PlayerDeck): { prints?: Prints } => {
  const list = Object.entries(d.prints ?? {}).filter(([id]) => d.premade || d.chosenPrints?.includes(id));
  return list.length ? { prints: Object.fromEntries(list) } : {};
};

const size = (cards: DeckEntry[]) => cards.reduce((n, e) => n + e.count, 0);

export function PlayerDecks({ canBuild, gameId }: { canBuild: boolean; /** Keeps the card search for this game between visits. */ gameId?: string }) {
  const [game, setGame] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<PlayerDeck[]>([]);
  const [reports, setReports] = useState<Record<string, DeckReport>>({});
  const [draft, setDraft] = useState<Draft | null>(null);
  /** The secondary deck built together with the open main deck. */
  const [pair, setPair] = useState<PairDraft | null>(null);
  const [pairReport, setPairReport] = useState<DeckReport | null>(null);
  const [viewing, setViewing] = useState<string | null>(null);
  // The game as the open deck's format plays it.
  const openFormat = draft ? draft.formatId : decks.find((d) => d.id === viewing)?.formatId;
  const snap = useMemo(() => game && snapFor(game, openFormat), [game, openFormat]);
  const [filters, setFilters, clearFilters] = useStoredFilters(gameId ? `player-deck-filters:${gameId}` : null, { search: "", typeId: "", elementId: "" });
  const { search, typeId, elementId } = filters;
  const [preview, setPreview] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<PlayerDeck | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [printing, setPrinting] = useState<PlayerDeck | null>(null);
  const [busy, setBusy] = useState(false);
  const [finishing, setFinishing] = useState(false);
  /** Games with card packs: what the player has unlocked. */
  const [owned, setOwned] = useState<PackStatus | null>(null);
  const zoom = useCardHover(snap);

  const load = useCallback(async () => {
    try {
      const [s, c, d] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.decks()]);
      setOwned(cardsCanBeLocked(s.rules) ? await playerApi.packStatus() : null);
      setGame(s);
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

  const pairLeader = draft?.leaderId ?? null;
  const pairFormat = draft?.formatId ?? null;
  useEffect(() => {
    if (!pair) return setPairReport(null);
    let live = true;
    const t = setTimeout(() => void api.checkDeckCards(pair.cards, pairLeader, "secondary", pairFormat).then((r) => live && setPairReport(r), (e) => live && setError(errorMessage(e))), 150);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [pair?.cards, pairLeader, pairFormat]);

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

  if (!game || !snap) return <p className="muted">{error ?? "Loading…"}</p>;

  const setCount = (cardId: string, count: number) => {
    if (!draft) return;
    const rest = draft.cards.filter((e) => e.cardId !== cardId);
    const cardsNext = count > 0 ? [...rest, { cardId, count }] : rest;
    // Keep the list order stable: by card name.
    cardsNext.sort((a, b) => (byId.get(a.cardId)?.name ?? "").localeCompare(byId.get(b.cardId)?.name ?? ""));
    setDraft({ ...draft, cards: cardsNext });
  };
  const countOf = (cardId: string) => draft?.cards.find((e) => e.cardId === cardId)?.count ?? 0;

  const pairCountOf = (id: string) => pair?.cards.find((e) => e.cardId === id)?.count ?? 0;
  const setPairCount = (cardId: string, count: number) => {
    if (!pair) return;
    const at = pair.cards.some((e) => e.cardId === cardId);
    const cardsNext = at ? pair.cards.map((e) => (e.cardId === cardId ? { cardId, count } : e)) : [...pair.cards, { cardId, count }];
    setPair({ ...pair, cards: cardsNext.filter((e) => e.count > 0) });
  };
  /** Another leader for the deck. Its secondary deck may have to start again. */
  const setLeader = (leaderId: string | null) => {
    if (!draft) return;
    const next = draft.kind === "secondary" ? pair : pairForLeader(pair, draft.leaderId, leaderId, draft.id, decks, snap);
    if (pair && next !== pair && pair.cards.length > 0) setNotice(`The ${kindLabel("secondary")} is empty again: it was built for another ${leaderLabel}. Nothing is saved until you save the deck.`);
    setPair(next);
    setDraft({ ...draft, leaderId });
  };
  const edit = (d: Draft, with_: PairDraft | null) => {
    setNotice(null);
    setPair(with_);
    setDraft(d);
  };
  const close = () => {
    setNotice(null);
    setPair(null);
    setDraft(null);
  };

  async function save() {
    if (!draft) return;
    setBusy(true);
    setError(null);
    try {
      const input = { id: draft.id, name: draft.name, description: draft.description, cards: draft.cards, leaderId: draft.leaderId, ...(draft.prints ? { prints: draft.prints } : {}), ...(draft.kind === "secondary" ? { kind: "secondary" as const } : {}), ...(draft.formatId ? { formatId: draft.formatId } : {}) };
      if (pair && secondaryRule && draft.kind !== "secondary") await playerApi.saveDeckPair(input, { ...pair, kind: "secondary" });
      else await playerApi.saveDeck(input);
      close();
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
  /** The foils and versions the player can use for a card: what they own, or every version in a game without packs. */
  const usable = (c: Card) => (owned ? livePrints(c, owned.cards.find((o) => o.cardId === c.id)?.foils, foilKinds).map(([print, max]) => ({ print, max })) : allPrints(c, []).map((print) => ({ print, max: Infinity })));
  async function choosePrints(d: PlayerDeck, cardId: string, prints: PrintCounts | null) {
    try {
      const saved = await playerApi.setDeckPrints(d.id, cardId, prints);
      setDecks((all) => all.map((x) => (x.id === saved.id ? saved : x)));
    } catch (e) {
      setError(errorMessage(e));
    }
  }
  /** What a card's copies in a deck look like: the choice for the player's own decks, words for premade ones. */
  const looksOf = (d: PlayerDeck, c: Card, count: number) => {
    if (d.premade) {
      const list = livePrints(c, d.prints?.[c.id], foilKinds);
      return list.length ? <span className="muted small">{list.map(([k, n]) => `${n} ${printName(c, k, foilKinds)}`).join(", ")}</span> : null;
    }
    const auto = !d.chosenPrints?.includes(c.id);
    return <PrintPicker card={c} snap={snap} foils={foilKinds} count={count} hover={zoom.hover} options={usable(c)} value={d.prints?.[c.id] ?? {}} automatic={auto && !!owned} onChange={(v) => void choosePrints(d, c.id, v)} onAutomatic={owned ? () => void choosePrints(d, c.id, null) : undefined} />;
  };
  /** The looks of a card's copies in a deck, for the big preview: one of each. */
  const previewLooks = (d: PlayerDeck, c: Card) => livePrints(c, d.prints?.[c.id], foilKinds).map(([k]) => ({ key: k, ...printLook(c, k, foilKinds) }));

  const deckList = (d: PlayerDeck) => (
    <ul className="deck-cards">
      {snap.rules.deck.leader && d.leaderId && (
        <li {...zoom.hover(byId.get(d.leaderId))}>
          <button type="button" className="link" onClick={() => setPreview(d.leaderId!)}>
            {snap.rules.deck.leader.label || "Leader"}: {byId.get(d.leaderId)?.name ?? "Unknown card"}
          </button>
          {byId.has(d.leaderId) && !d.cards.some((e) => e.cardId === d.leaderId) && looksOf(d, byId.get(d.leaderId)!, 1)}
        </li>
      )}
      {d.cards.map((e) => {
        const c = byId.get(e.cardId);
        return (
          <li key={e.cardId} {...zoom.hover(c)}>
            <button type="button" className="link" onClick={() => setPreview(e.cardId)}>
              {e.count} × {c?.name ?? "Unknown card"}
            </button>
            {c && looksOf(d, c, e.count + (d.leaderId === c.id ? 1 : 0))}
          </li>
        );
      })}
    </ul>
  );

  const secondaryRule = snap.rules.deck.secondary;
  const kindLabel = (k: DeckKind | undefined, rule = secondaryRule) => (k === "secondary" ? rule?.label || "Secondary" : rule?.primaryLabel || "Primary");
  const leaderRule = snap.rules.deck.leader;
  const leaderLabel = leaderRule?.label || "Leader";

  if (draft) {
    const leader = draft.leaderId ? byId.get(draft.leaderId) : undefined;
    return (
      <div className="stack" aria-label="Deck editor">
        {error && <Notice kind="error">{error}</Notice>}
        {notice && (
          <Notice kind="info" onDismiss={() => setNotice(null)}>
            {notice}
          </Notice>
        )}
        <div className="row wrap">
          <label>
            Deck name
            <input value={draft.name} maxLength={80} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
          </label>
          <FormatSelect rules={game.rules} value={draft.formatId ?? ""} onChange={(id) => {
              if (!rulesFor(game.rules, id).deck.secondary) setPair(null);
              setDraft({ ...draft, formatId: id || null });
            }} />
          {secondaryRule && (
            <label>
              Deck kind
              <select value={draft.kind ?? "primary"} onChange={(e) => {
                if (e.target.value === "secondary") setPair(null);
                setDraft({ ...draft, kind: e.target.value as DeckKind });
              }}>
                <option value="primary">{kindLabel("primary")}</option>
                <option value="secondary">{kindLabel("secondary")}</option>
              </select>
            </label>
          )}
          <span className="muted">{size(draft.cards)} cards</span>
          {leaderRule && (
            <span className="row" aria-label={leaderLabel}>
              {leaderLabel}: {leader ? <strong>{leader.name}</strong> : <span className="muted">choose your {leaderLabel} from the cards below</span>}
              {leader && (
                <button type="button" className="link small" onClick={() => setLeader(null)}>
                  Clear
                </button>
              )}
            </span>
          )}
          <span className="spacer" />
          <button type="button" onClick={() => setFinishing(true)} title="Suggest cards that fill the deck's gaps, up to a legal size">
            Finish my deck
          </button>
          <button type="button" className="primary" disabled={busy || !draft.name.trim() || (!!pair && !pair.name.trim())} onClick={() => void save()}>
            Save deck
          </button>
          <button type="button" onClick={close}>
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
                  {draft.leaderId !== c.id && mayLead(c, snap, [cardRarity(c, snap) ?? ""]) && (
                    <button type="button" className="link small" aria-label={`Make ${c.name} the ${leaderLabel}`} onClick={() => setLeader(c.id)}>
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
                  {pair && (
                    <button type="button" className="small" aria-label={`Add ${c.name} to the ${kindLabel("secondary")}`} disabled={pairCountOf(c.id) >= allowedOf(c.id)} onClick={() => setPairCount(c.id, pairCountOf(c.id) + 1)}>
                      + {kindLabel("secondary")}
                      {pairCountOf(c.id) > 0 && ` (${pairCountOf(c.id)})`}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          </Section>
          <div className="stack">
            {secondaryRule && draft.kind !== "secondary" && (
              <PairSection
                label={kindLabel("secondary")}
                mainName={draft.name}
                pair={pair}
                decks={decks.filter((d) => !d.premade && (d.formatId ?? "") === (draft.formatId ?? ""))}
                report={pairReport}
                cardById={byId}
                onPreview={setPreview}
                hover={zoom.hover}
                onChange={setPair}
                onCount={(id, n) => setPairCount(id, Math.min(n, allowedOf(id)))}
              />
            )}
            <Section title="Card">{preview && byId.get(preview) ? <CardSides card={byId.get(preview)!} snap={snap} width={260} /> : <p className="muted">Click a card to see it, or rest the pointer on it.</p>}</Section>
          </div>
        </div>
        {finishing && (
          <FinishDeckDialog
            deck={{ cards: draft.cards, leaderId: leaderRule ? draft.leaderId : null, kind: draft.kind ?? "primary", formatId: draft.formatId ?? null, deckId: draft.id }}
            cards={byId}
            snap={snap}
            suggest={playerApi.finishDeck}
            hover={zoom.hover}
            onClose={() => setFinishing(false)}
            onAdd={(list) => {
              setFinishing(false);
              setDraft({ ...draft, cards: list });
            }}
          />
        )}
        {zoom.overlay}
      </div>
    );
  }

  const current = decks.find((d) => d.id === viewing) ?? null;
  const second = current?.secondaryId ? decks.find((d) => d.id === current.secondaryId) : undefined;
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
                <button type="button" onClick={() => {
                    const r = game.rules.deck.secondary;
                    // A game that needs one: building it is part of building the deck.
                    edit({ id: null, name: "New deck", description: "", cards: [], leaderId: null }, r?.required ? { id: null, name: `New deck ${r.label || "Secondary"}`.slice(0, 60), description: "", cards: [] } : null);
                  }}>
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
                  {size(d.cards)} cards{hasFormats(game.rules) || d.formatId ? ` · ${formatName(game.rules, d.formatId)}` : ""}
                  {rulesFor(game.rules, d.formatId).deck.secondary ? ` · ${kindLabel(d.kind, rulesFor(game.rules, d.formatId).deck.secondary)}` : ""}
                  {d.premade ? " · premade" : ""}
                  {d.missingCards > 0 ? ` · ${d.missingCards} cards no longer in the game` : ""}
                </span>
                <DeckBadge report={reports[d.id]} />
                <span className="spacer" />
                {canBuild && (
                  <button type="button" onClick={() => edit({ id: null, name: `${d.name} (copy)`.slice(0, 80), description: d.description, cards: d.cards, leaderId: d.leaderId ?? null, kind: d.kind, formatId: d.formatId, ...chosenOnly(d) }, copiedPair(savedPairOf(d, decks)))}>
                    Copy
                  </button>
                )}
                {canBuild && !d.premade && (
                  <>
                    <button type="button" onClick={() => edit({ id: d.id, name: d.name, description: d.description, cards: d.cards, leaderId: d.leaderId ?? null, kind: d.kind, formatId: d.formatId }, savedPairOf(d, decks))}>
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
              {second && (
                <p className="small">
                  {kindLabel("secondary")}:{" "}
                  <button type="button" className="link" onClick={() => setViewing(second.id)}>
                    {second.name}
                  </button>{" "}
                  <DeckBadge report={reports[second.id]} />
                </p>
              )}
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
              {preview && byId.get(preview) && (
                <div className="print-preview">
                  <CardSides card={byId.get(preview)!} snap={snap} width={220} />
                  {previewLooks(current, byId.get(preview)!).map((l) => (
                    <figure key={l.key}>
                      <CardFace card={l.card} snap={snap} width={220} foil={l.foil} live />
                      <figcaption className="muted small">{printName(byId.get(preview)!, l.key, foilKinds)}</figcaption>
                    </figure>
                  ))}
                </div>
              )}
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
