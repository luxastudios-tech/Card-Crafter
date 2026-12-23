import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { Unsaved } from "../studio/unsaved";
import { Navigate, useNavigate, useParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Card, CardTypeData, Deck, DeckEntry, DeckKind, DeckReport, Prints, SetupItem, SetupSnapshot } from "../api/types";
import { isX } from "../api/types";
import { PrintSheetDialog } from "../components/PrintSheetDialog";
import { TabletopSimDialog } from "../components/TabletopSimDialog";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { CardSides, useCardHover, useStoredFilters, type CardHoverHandlers } from "../cards/CardHover";
import { PrintPicker } from "../cards/PrintPicker";
import { allPrints, capPrints } from "../render/versions";
import { formatFieldValue } from "../setup/format";
import { FormatSelect } from "../setup/FormatSelect";
import { decksFor, formatName, hasFormats, rulesFor, snapFor } from "../setup/formats";
import { useApp } from "../state/AppContext";
import { DeckStatsPanel } from "./DeckStats";
import { DeckPictureDialog } from "../decks/DeckPictureDialog";
import { DeckTextDialog } from "../decks/DeckTextDialog";
import { DeckVersionsDialog } from "../decks/DeckVersionsDialog";
import { FinishDeckDialog } from "../decks/FinishDeckDialog";
import { SampleHands } from "../decks/SampleHands";
import { studioApi } from "../studio/api";
import { NO_COLLECTION_FILTERS, anyFilter, passes, type CollectionFilters } from "../decks/filters";
import { tagsInUse } from "../setup/tags";
import { SaveImagesDialog } from "../studio/SaveImagesDialog";
import { termFor } from "../table/terms";

interface Draft {
  id: string | null;
  name: string;
  description: string;
  cards: DeckEntry[];
  leaderId: string | null;
  kind: DeckKind;
  /** Which copies are foils or other versions. */
  prints: Prints;
  /** The format it is built for (null: the main one). */
  formatId: string | null;
}

const NEW_DRAFT: Draft = { id: null, name: "", description: "", cards: [], leaderId: null, kind: "primary", prints: {}, formatId: null };
const toDraft = (d: Deck): Draft => ({ id: d.id, name: d.name, description: d.description, cards: d.cards, leaderId: d.leaderId ?? null, kind: d.kind ?? "primary", prints: d.prints ?? {}, formatId: d.formatId ?? null });
/** A deck's prints to save, when it has any. */
const withPrints = (p: Prints | undefined) => (p && Object.values(p).some((x) => Object.keys(x).length > 0) ? { prints: p } : {});
const sameDraft = (a: Draft, b: Draft) => JSON.stringify(a) === JSON.stringify(b);

/** The different cards of a deck, its leader first, for saving as images. */
function deckImageScope(d: Draft, cards: Map<string, Card>) {
  const ids = [...new Set([...(d.leaderId ? [d.leaderId] : []), ...d.cards.map((e) => e.cardId)])];
  const list = ids.map((id) => cards.get(id)).filter((c): c is Card => !!c);
  return { id: "deck", label: "Every card of this deck, once", count: list.length, cards: list };
}

/** One of the collection's filters; left out when the game has nothing to pick. */
function FilterSelect({ label, all, value, items, onChange }: { label: string; all: string; value: string; items: { id: string; name: string }[]; onChange: (v: string) => void }) {
  if (items.length === 0 && !value) return null;
  return (
    <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value)}>
      <option value="">{all}</option>
      {items.map((i) => (
        <option key={i.id} value={i.id}>
          {i.name}
        </option>
      ))}
    </select>
  );
}

/** The secondary deck built together with the open main deck. */
interface PairDraft {
  id: string | null;
  name: string;
  description: string;
  cards: DeckEntry[];
  /** Which copies are foils or other versions. */
  prints?: Prints;
}
const toPair = (d: Deck): PairDraft => ({ id: d.id, name: d.name, description: d.description, cards: d.cards, ...(d.prints ? { prints: d.prints } : {}) });
/** The open deck's paired secondary deck, as saved. */
const savedPairOf = (d: Deck | undefined, decks: Deck[]): PairDraft | null => {
  const s = d?.secondaryId ? decks.find((x) => x.id === d.secondaryId && x.kind === "secondary") : undefined;
  return s ? toPair(s) : null;
};
const size = (cards: DeckEntry[]) => cards.reduce((n, e) => n + e.count, 0);

function fieldText(card: Card, kind: string, type: SetupItem<CardTypeData> | undefined, snap: SetupSnapshot): string {
  const f = type?.data.fields.find((x) => x.kind === kind);
  return f ? formatFieldValue(f, card.values[f.id], snap) : "";
}

/** Element ids set on a card (any element field of its type). */
function cardElements(card: Card, type: SetupItem<CardTypeData> | undefined): string[] {
  const ids: string[] = [];
  type?.data.fields
    .filter((f) => f.kind === "element")
    .forEach((f) => {
      const v = card.values[f.id];
      if (typeof v === "string") ids.push(v);
      else if (Array.isArray(v)) v.forEach((x) => typeof x === "string" && ids.push(x));
    });
  return ids;
}

/** A card's elements for leader checks: its element fields and the elements in its element cost. */
export function cardIdentity(card: Card, type: SetupItem<CardTypeData> | undefined): { elements: string[]; costElements: string[] } {
  const costElements: string[] = [];
  type?.data.fields
    .filter((f) => f.kind === "elementCost")
    .forEach((f) => {
      const v = card.values[f.id];
      if (v && typeof v === "object" && !Array.isArray(v)) {
        Object.entries(v as Record<string, unknown>).forEach(([k, n]) => {
          if (k !== "any" && ((typeof n === "number" && n > 0) || isX(n)) && !costElements.includes(k)) costElements.push(k);
        });
      }
    });
  const elements = cardElements(card, type);
  return { elements: [...new Set([...elements, ...costElements])], costElements };
}

/** Check every deck; a deck that cannot be checked is left out. */
export async function checkAll(decks: Deck[]): Promise<Record<string, DeckReport>> {
  const rs = await Promise.all(decks.map((d) => api.checkDeck(d.id).catch(() => undefined)));
  const out: Record<string, DeckReport> = {};
  decks.forEach((d, i) => {
    const r = rs[i];
    if (r) out[d.id] = r;
  });
  return out;
}

/** A small "valid / N problems" badge. */
export function DeckBadge({ report }: { report: DeckReport | undefined }) {
  if (!report) return null;
  if (report.valid) return <span className="badge good">Valid</span>;
  const n = report.problems.length;
  return <span className="badge bad">{n === 1 ? "1 problem" : `${n} problems`}</span>;
}

export function DeckBuilder() {
  const { project } = useApp();
  const navigate = useNavigate();
  const { id: routeId } = useParams();
  const [game, setGame] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [reports, setReports] = useState<Record<string, DeckReport>>({});
  const [draft, setDraft] = useState<Draft | null>(null);
  // The game as the open deck's format plays it.
  const snap = useMemo(() => game && snapFor(game, draft?.formatId), [game, draft?.formatId]);
  const [saved, setSaved] = useState<Draft | null>(null);
  const [report, setReport] = useState<DeckReport | null>(null);
  const [pair, setPair] = useState<PairDraft | null>(null);
  const [savedPair, setSavedPair] = useState<PairDraft | null>(null);
  const [pairReport, setPairReport] = useState<DeckReport | null>(null);
  // Kept for the project between visits, so the search does not need typing again.
  const [filters, setFilters, clearFilters] = useStoredFilters<CollectionFilters>(project ? `deck-filters:${project.summary.id}` : null, NO_COLLECTION_FILTERS);
  const { search, typeId, elementId, fitsLeader } = filters;
  const [preview, setPreview] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<ReactNode>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [printing, setPrinting] = useState(false);
  const [tool, setTool] = useState<"finish" | "hands" | "text" | "versions" | "picture" | "images" | null>(null);
  const [tabletop, setTabletop] = useState(false);
  const [discard, setDiscard] = useState<(() => void) | null>(null);
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const zoom = useCardHover(snap);

  const refreshDecks = useCallback(async () => {
    const list = await api.listDecks();
    setDecks(list);
    setReports(await checkAll(list));
    return list;
  }, []);

  useEffect(() => {
    if (!project) return;
    void (async () => {
      try {
        const [s, c] = await Promise.all([api.getSetup(), api.listCards({})]);
        setGame(s);
        setCards(c);
        await refreshDecks();
      } catch (e) {
        setError(errorMessage(e));
      } finally {
        setLoaded(true);
      }
    })();
  }, [project, refreshDecks]);

  // Open the deck named in the address.
  useEffect(() => {
    if (!loaded) return;
    if (routeId === "new") {
      setDraft(NEW_DRAFT);
      setSaved(null);
      setPair(null);
      setSavedPair(null);
      return;
    }
    const d = decks.find((x) => x.id === routeId);
    if (d) {
      if (saved?.id !== d.id) {
        setDraft(toDraft(d));
        setSaved(toDraft(d));
        setPair(savedPairOf(d, decks));
        setSavedPair(savedPairOf(d, decks));
      }
    } else if (!routeId) {
      setDraft(null);
      setSaved(null);
      setPair(null);
      setSavedPair(null);
    }
  }, [routeId, decks, loaded]);

  // Check the draft as it changes.
  useEffect(() => {
    if (!draft) {
      setReport(null);
      return;
    }
    const t = setTimeout(() => {
      const check = () => {
        if (draft.formatId) return api.checkDeckCards(draft.cards, draft.leaderId, draft.kind, draft.formatId);
        return draft.kind === "secondary" ? api.checkDeckCards(draft.cards, draft.leaderId, "secondary") : api.checkDeckCards(draft.cards, draft.leaderId);
      };
      check()
        .then(setReport)
        .catch((e) => setError(errorMessage(e)));
    }, 150);
    return () => clearTimeout(t);
  }, [draft?.cards, draft?.leaderId, draft?.kind, draft?.formatId]);

  // Check the paired secondary deck, built for the main deck's leader.
  useEffect(() => {
    if (!pair) {
      setPairReport(null);
      return;
    }
    const t = setTimeout(() => {
      api
        .checkDeckCards(pair.cards, draft?.leaderId ?? null, "secondary", ...(draft?.formatId ? [draft.formatId] : []))
        .then(setPairReport)
        .catch((e) => setError(errorMessage(e)));
    }, 150);
    return () => clearTimeout(t);
  }, [pair?.cards, draft?.leaderId, draft?.formatId]);

  const typeOf = useMemo(() => new Map((snap?.cardTypes ?? []).map((t) => [t.id, t])), [snap]);
  const cardById = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const tags = useMemo(() => (snap ? tagsInUse(cards, snap).filter((t) => t.cards > 0) : []), [cards, snap]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!loaded || !game || !snap) return <p className="muted">{error ?? "Loading…"}</p>;

  const pairDirty = JSON.stringify(pair) !== JSON.stringify(savedPair);
  const dirty = draft !== null && (saved === null ? draft.name !== "" || draft.cards.length > 0 || draft.leaderId !== null || pair !== null : !sameDraft(draft, saved) || pairDirty);
  const secondaryRule = snap.rules.deck.secondary;
  const isSecondary = !!secondaryRule && draft?.kind === "secondary";
  const kindLabel = (k: DeckKind | undefined, rule = secondaryRule) => (k === "secondary" ? rule?.label || "Secondary" : rule?.primaryLabel || "Primary");
  const leaderRule = snap.rules.deck.leader;
  const leaderLabel = leaderRule?.label || "Leader";
  /** Run `f`, asking first when the open deck has unsaved changes. */
  const guard = (f: () => void) => (dirty ? setDiscard(() => f) : f());
  const leave = () => {
    setNotice(null);
    setError(null);
    setSaved(null);
    setSavedPair(null);
  };
  const open = (id: string) =>
    guard(() => {
      leave();
      navigate(`/decks/${id}`);
    });
  const startNew = () =>
    guard(() => {
      leave();
      navigate("/decks/new");
    });

  /** The versions and foils of a card's copies; nothing when it has neither. */
  const looksOf = (c: Card, count: number, prints: Prints | undefined, onChange: (p: Prints) => void) => {
    const foils = snap.rules.packs?.enabled ? (snap.rules.packs.foils ?? []) : [];
    return (
      <PrintPicker
        card={c}
        snap={snap}
        foils={foils}
        count={count}
        hover={zoom.hover}
        options={allPrints(c, foils).map((print) => ({ print, max: Infinity }))}
        value={capPrints(prints?.[c.id] ?? {}, count)}
        onChange={(v) => {
          const next = { ...(prints ?? {}) };
          if (Object.keys(v).length > 0) next[c.id] = v;
          else delete next[c.id];
          onChange(next);
        }}
      />
    );
  };
  const countOf = (id: string) => draft?.cards.find((e) => e.cardId === id)?.count ?? 0;
  const setCount = (id: string, n: number) => {
    if (!draft) return;
    const next = draft.cards.filter((e) => e.cardId !== id);
    if (n > 0) {
      const at = draft.cards.findIndex((e) => e.cardId === id);
      const entry = { cardId: id, count: Math.min(99, n) };
      if (at >= 0) next.splice(at, 0, entry);
      else next.push(entry);
    }
    setDraft({ ...draft, cards: next });
  };
  const pairCountOf = (id: string) => pair?.cards.find((e) => e.cardId === id)?.count ?? 0;
  const setPairCount = (id: string, n: number) => {
    if (!pair) return;
    const next = pair.cards.filter((e) => e.cardId !== id);
    if (n > 0) {
      const at = pair.cards.findIndex((e) => e.cardId === id);
      const entry = { cardId: id, count: Math.min(99, n) };
      if (at >= 0) next.splice(at, 0, entry);
      else next.push(entry);
    }
    setPair({ ...pair, cards: next });
  };

  const act = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const save = () =>
    act(async () => {
      if (!draft) return;
      const input = { id: draft.id, name: draft.name, description: draft.description, cards: draft.cards, leaderId: draft.leaderId, ...(draft.kind === "secondary" ? { kind: "secondary" as const } : {}), ...withPrints(draft.prints), ...(draft.formatId ? { formatId: draft.formatId } : {}) };
      const usePair = !!pair && draft.kind !== "secondary" && !!secondaryRule;
      let d: Deck;
      if (usePair && pair) {
        const [main, second] = await api.saveDeckPair(input, { id: pair.id, name: pair.name, description: pair.description, cards: pair.cards, kind: "secondary", ...withPrints(pair.prints) });
        d = main;
        setPair(toPair(second));
        setSavedPair(toPair(second));
      } else {
        d = await api.saveDeck(secondaryRule && draft.kind !== "secondary" ? { ...input, secondaryId: null } : input);
        setPair(null);
        setSavedPair(null);
      }
      setSaved(toDraft(d));
      setDraft(toDraft(d));
      await refreshDecks();
      setNotice(usePair && pair ? <>Saved “{d.name}” and its {kindLabel("secondary")} “{pair.name}”.</> : <>Saved “{d.name}”.</>);
      navigate(`/decks/${d.id}`, { replace: true });
    });
  const duplicate = () =>
    act(async () => {
      if (!draft?.id) return;
      const d = await api.duplicateDeck(draft.id);
      await refreshDecks();
      setNotice(<>Made “{d.name}”.</>);
      setSaved(toDraft(d));
      setDraft(toDraft(d));
      navigate(`/decks/${d.id}`);
    });
  const remove = () =>
    act(async () => {
      if (!draft?.id) return;
      await api.deleteDeck(draft.id, true);
      setConfirmDelete(false);
      const name = draft.name;
      setDraft(null);
      setSaved(null);
      await refreshDecks();
      setNotice(<>Deleted “{name}”.</>);
      navigate("/decks");
    });
  const exportDeck = () =>
    act(async () => {
      if (!draft?.id) return;
      const dest = await dialogs.saveDeckFile(`${draft.name}.cfdeck`);
      if (!dest) return;
      await api.exportDeck(draft.id, dest);
      setNotice(<>Exported to {dest}.</>);
    });
  const importDeck = () =>
    act(async () => {
      const file = await dialogs.pickDeckFile();
      if (!file) return;
      const r = await api.importDeck(file);
      await refreshDecks();
      setSaved(toDraft(r.deck));
      setDraft(toDraft(r.deck));
      navigate(`/decks/${r.deck.id}`);
      setNotice(
        <>
          Imported “{r.deck.name}”.
          {r.otherSource && <> The file was made for “{r.otherSource}”, so cards were matched by name.</>}
          {r.matchedByName.length > 0 && <> Matched by name: {r.matchedByName.join(", ")}.</>}
          {r.unmatched.length > 0 && <> Not in this project, left out: {r.unmatched.join(", ")}.</>}
        </>,
      );
    });
  const addDemo = () =>
    act(async () => {
      const n = await api.addDemoDecks();
      await refreshDecks();
      setNotice(n === 0 ? "No demo decks to add: the demo cards are missing or the decks already exist." : `Added ${n} demo deck${n === 1 ? "" : "s"}.`);
    });

  const words = search.trim().toLowerCase();
  const allowed = report?.leader?.allowedElements ?? [];
  const canFilterLeader = !!leaderRule?.matchElements && !!report?.leader?.cardId && allowed.length > 0;
  /** Whether a card fits the leader's elements (the same check as the deck rules). */
  const fits = (c: Card) => {
    const id = cardIdentity(c, typeOf.get(c.cardTypeId));
    if (leaderRule?.onlyElementCosts && id.costElements.length === 0) return true;
    return id.elements.every((e) => allowed.includes(e));
  };
  const collection = cards.filter(
    (c) =>
      (!words || c.name.toLowerCase().includes(words)) &&
      (!typeId || c.cardTypeId === typeId) &&
      (!elementId || cardElements(c, typeOf.get(c.cardTypeId)).includes(elementId)) &&
      (!fitsLeader || !canFilterLeader || fits(c)) &&
      passes(c, typeOf.get(c.cardTypeId), filters, snap),
  );
  const leaderCard = draft?.leaderId ? cardById.get(draft.leaderId) : undefined;
  const leaderProblems = (report?.problems ?? []).filter((p) => p.kind === "leader");
  const problemCards = new Set((report?.problems ?? []).flatMap((p) => p.cardIds ?? []));
  const groups = snap.cardTypes
    .map((t) => ({ type: t, entries: (draft?.cards ?? []).filter((e) => cardById.get(e.cardId)?.cardTypeId === t.id) }))
    .filter((g) => g.entries.length > 0);
  const missing = (draft?.cards ?? []).filter((e) => !cardById.has(e.cardId));
  const previewCard = preview ? cardById.get(preview) : undefined;
  const sizeText = (r: DeckReport) => (r.maxSize !== null ? `${r.minSize}–${r.maxSize}` : `at least ${r.minSize}`);

  return (
    <div className="stack">
      <Unsaved when={dirty} />
      <PageHeader
        title="Deck Builder"
        subtitle="Build decks from this project's cards. Decks are checked against the deck rules in Game setup > Rules."
        actions={
          <>
            <button type="button" onClick={() => guard(() => void importDeck())} disabled={busy}>
              Import deck
            </button>
            <button type="button" className="primary" onClick={startNew} disabled={busy}>
              New deck
            </button>
          </>
        }
      />
      {notice && (
        <Notice kind="success" onDismiss={() => setNotice(null)}>
          {notice}
        </Notice>
      )}
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      <div className="deck-builder">
        <aside className="panel deck-list" aria-label="Decks">
          <h3>Decks</h3>
          {decks.length === 0 && (
            <div className="stack">
              <p className="muted small">No decks yet.</p>
              <button type="button" onClick={() => void addDemo()} disabled={busy}>
                Add the demo decks
              </button>
            </div>
          )}
          <ul className="plain-list">
            {decks.map((d) => (
              <li key={d.id}>
                <button type="button" className={`link deck-link${draft?.id === d.id ? " active" : ""}`} onClick={() => open(d.id)} aria-current={draft?.id === d.id ? "true" : undefined}>
                  {d.name}
                </button>
                <span className="muted small"> {size(d.cards)} cards</span>
                {rulesFor(game.rules, d.formatId).deck.secondary && <span className="badge">{kindLabel(d.kind, rulesFor(game.rules, d.formatId).deck.secondary)}</span>}
                {(hasFormats(game.rules) || d.formatId) && <span className="badge">{formatName(game.rules, d.formatId)}</span>}
                {d.isDemo && <span className="badge">Demo</span>}
                <DeckBadge report={reports[d.id]} />
              </li>
            ))}
          </ul>
        </aside>

        {!draft ? (
          <div className="panel">
            <p className="muted">Pick a deck on the left, or make a new one.</p>
          </div>
        ) : (
          <>
            <section className="panel deck-collection" aria-label="Collection">
              <h3>Collection</h3>
              <div className="row wrap">
                <input type="search" placeholder="Search cards" aria-label="Search cards" value={search} onChange={(e) => setFilters({ search: e.target.value })} />
                <select aria-label="Card type filter" value={typeId} onChange={(e) => setFilters({ typeId: e.target.value })}>
                  <option value="">All card types</option>
                  {snap.cardTypes.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.name}
                    </option>
                  ))}
                </select>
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
                {canFilterLeader && (
                  <label className="check">
                    <input type="checkbox" checked={fitsLeader} onChange={(e) => setFilters({ fitsLeader: e.target.checked })} />
                    Only cards that fit the {leaderLabel}
                  </label>
                )}
                <FilterSelect label="Keyword filter" all="Any keyword" value={filters.keywordId} items={snap.keywords} onChange={(keywordId) => setFilters({ keywordId })} />
                <FilterSelect label="Rarity filter" all="Any rarity" value={filters.rarityId} items={snap.rarities} onChange={(rarityId) => setFilters({ rarityId })} />
                <FilterSelect label="Set filter" all={`Any ${termFor(snap.rules.terms, "cardSet").toLowerCase()}`} value={filters.setId} items={snap.cardSets ?? []} onChange={(setId) => setFilters({ setId })} />
                <FilterSelect label="Tag filter" all="Any tag" value={filters.tag} items={tags.map((t) => ({ id: t.name, name: t.name }))} onChange={(tag) => setFilters({ tag })} />
                {snap.cardTypes.some((t) => t.data.fields.some((f) => f.kind === "cost" || f.kind === "elementCost")) && (
                  <span className="cost-range">
                    Cost
                    <input type="number" min={0} aria-label="Lowest cost" placeholder="any" value={filters.minCost} onChange={(e) => setFilters({ minCost: e.target.value })} />
                    to
                    <input type="number" min={0} aria-label="Highest cost" placeholder="any" value={filters.maxCost} onChange={(e) => setFilters({ maxCost: e.target.value })} />
                  </span>
                )}
                {anyFilter(filters) && (
                  <button type="button" className="link small" onClick={clearFilters} title="Filters are kept for this project until cleared">
                    Clear filters
                  </button>
                )}
              </div>
              <ul className="deck-cards">
                {collection.map((c) => {
                  const t = typeOf.get(c.cardTypeId);
                  const n = countOf(c.id);
                  return (
                    <li key={c.id} className="row" {...zoom.hover(c)}>
                      <button type="button" className="link grow" onClick={() => setPreview(c.id)} title="Show the card">
                        {c.name}
                      </button>
                      <span className="muted small">
                        {t?.name}
                        {fieldText(c, "element", t, snap) && ` · ${fieldText(c, "element", t, snap)}`}
                        {fieldText(c, "cost", t, snap) && ` · ${fieldText(c, "cost", t, snap)}`}
                      </span>
                      {n > 0 && <span className="badge">{n}</span>}
                      {draft.leaderId === c.id && <span className="badge good">{leaderLabel}</span>}
                      {leaderRule && draft.leaderId !== c.id && (
                        <button type="button" className="link small" aria-label={`Make ${c.name} the ${leaderLabel}`} onClick={() => setDraft({ ...draft, leaderId: c.id })} title={`Make this card the deck's ${leaderLabel}`}>
                          ★
                        </button>
                      )}
                      <button type="button" aria-label={`Add ${c.name}`} onClick={() => setCount(c.id, n + 1)}>
                        +
                      </button>
                      {pair && (
                        <button type="button" className="small" aria-label={`Add ${c.name} to the ${kindLabel("secondary")}`} title={`Add to the ${kindLabel("secondary")} built with this deck`} onClick={() => setPairCount(c.id, pairCountOf(c.id) + 1)}>
                          + {kindLabel("secondary")}
                          {pairCountOf(c.id) > 0 && ` (${pairCountOf(c.id)})`}
                        </button>
                      )}
                    </li>
                  );
                })}
                {collection.length === 0 && <li className="muted small">No cards match.</li>}
              </ul>
              {previewCard && (
                <div className="deck-preview" aria-label="Card preview">
                  <CardSides card={previewCard} snap={snap} width={220} />
                </div>
              )}
            </section>

            <section className="panel deck-editor" aria-label="Deck">
              <label>
                Deck name
                <input value={draft.name} maxLength={60} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
              </label>
              <label>
                Description
                <textarea rows={2} value={draft.description} maxLength={2000} onChange={(e) => setDraft({ ...draft, description: e.target.value })} />
              </label>
              <FormatSelect
                rules={game.rules}
                value={draft.formatId ?? ""}
                onChange={(id) => {
                  if (!rulesFor(game.rules, id).deck.secondary) setPair(null);
                  setDraft({ ...draft, formatId: id || null });
                }}
              />
              {secondaryRule && (
                <label>
                  Deck kind
                  <select
                    value={draft.kind}
                    onChange={(e) => {
                      const kind = e.target.value as DeckKind;
                      if (kind === "secondary") setPair(null);
                      setDraft({ ...draft, kind });
                    }} title="A secondary deck is brought alongside a primary deck and follows its own rules (Game rules, Deck building)">
                    <option value="primary">{kindLabel("primary")}</option>
                    <option value="secondary">{kindLabel("secondary")}</option>
                  </select>
                </label>
              )}
              <div className="row wrap">
                <button type="button" className="primary" onClick={() => void save()} disabled={busy || !dirty || !draft.name.trim() || (!!pair && !pair.name.trim())}>
                  Save deck
                </button>
                {draft.id && (
                  <>
                    <button type="button" onClick={() => void duplicate()} disabled={busy || dirty}>
                      Duplicate
                    </button>
                    <button type="button" onClick={() => void exportDeck()} disabled={busy || dirty} title="Save the deck as a .cfdeck file that imports into this project or the published game">
                      Export
                    </button>
                    <button type="button" className="danger" onClick={() => setConfirmDelete(true)} disabled={busy}>
                      Delete
                    </button>
                  </>
                )}
                <button type="button" onClick={() => setPrinting(true)} disabled={busy || (draft.cards.length === 0 && !draft.leaderId)} title="Save every card at real size on printable PNG pages">
                  Print sheets
                </button>
                <button type="button" onClick={() => setTabletop(true)} disabled={busy || (draft.cards.length === 0 && !draft.leaderId)} title="Save the deck as card sheets for Tabletop Simulator">
                  Tabletop Simulator
                </button>
                {dirty && <span className="muted small">Unsaved changes</span>}
              </div>
              <div className="row wrap" role="group" aria-label="Deck tools">
                <button type="button" onClick={() => setTool("finish")} title="Suggest cards that fill the deck's gaps, up to a legal size">
                  Finish my deck
                </button>
                <button type="button" onClick={() => setTool("hands")} disabled={draft.cards.length === 0} title="Deal opening hands from this deck and see the odds by turn">
                  Sample hands
                </button>
                <button type="button" onClick={() => setTool("text")} title="Copy the deck as a plain list, or paste one">
                  Deck as text
                </button>
                {draft.id && (
                  <button type="button" onClick={() => setTool("versions")} title="Earlier saves of this deck, to compare and put back">
                    Versions
                  </button>
                )}
                <button type="button" onClick={() => setTool("picture")} disabled={draft.cards.length === 0} title="One picture with every card, its copies and the cost curve">
                  Deck picture
                </button>
                <button type="button" onClick={() => setTool("images")} disabled={draft.cards.length === 0 && !draft.leaderId} title="Each card of the deck as its own PNG picture">
                  Card images
                </button>
              </div>

              {leaderRule && (
                <div className={`deck-leader${leaderProblems.length > 0 ? " has-problem" : ""}`} aria-label={leaderLabel}>
                  <h4>{isSecondary ? `Built for a ${leaderLabel} (optional)` : leaderLabel}</h4>
                  {isSecondary && <p className="muted small">Its {leaderLabel} stats can set this deck&apos;s size, card types and rules. Players use it with a main deck led by the same card.</p>}
                  {draft.leaderId ? (
                    <div className="row" {...zoom.hover(leaderCard)}>
                      {leaderCard ? (
                        <button type="button" className="link grow" onClick={() => setPreview(leaderCard.id)}>
                          {leaderCard.name}
                        </button>
                      ) : (
                        <span className="grow muted">A deleted card</span>
                      )}
                      {report?.leader && report.leader.elements.length > 0 && (
                        <span className="muted small">{report.leader.elements.map((e) => snap.elements.find((x) => x.id === e)?.name ?? "?").join(" / ")}</span>
                      )}
                      <button type="button" onClick={() => setDraft({ ...draft, leaderId: null })}>
                        Clear
                      </button>
                    </div>
                  ) : (
                    <p className="muted small">Choose one with ★ in the collection.</p>
                  )}
                  {leaderCard && countOf(leaderCard.id) === 0 && looksOf(leaderCard, 1, draft.prints, (prints) => setDraft({ ...draft, prints }))}
                  {leaderRule.matchElements && report?.leader?.cardId && (
                    <p className="muted small">
                      Cards must use only {allowed.length > 0 ? allowed.map((e) => snap.elements.find((x) => x.id === e)?.name ?? "?").join(", ") : "no element"}
                      {leaderRule.onlyElementCosts ? " in their element cost" : ""}; cards with no element are always allowed.
                    </p>
                  )}
                </div>
              )}

              {report && (
                <div className="deck-report" aria-label="Deck check">
                  <p>
                    <strong>{report.size} cards</strong> <span className="muted small">({sizeText(report)} allowed{report.leader && !report.leader.countsTowardSize ? `, not counting the ${leaderLabel}` : ""})</span> <DeckBadge report={report} />
                  </p>
                  {report.rules.length > 0 && (
                    <ul className="plain-list small">
                      {report.rules.map((r) => (
                        <li key={r.name}>
                          {r.name}: {r.count}
                          {r.min !== null && ` (at least ${r.min})`}
                          {r.max !== null && ` (at most ${r.max})`}
                        </li>
                      ))}
                    </ul>
                  )}
                  {report.problems.length > 0 && (
                    <ul className="plain-list small deck-problems">
                      {report.problems.map((p, i) => (
                        <li key={i} className="danger-text">
                          {p.message}
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
              )}

              {secondaryRule && !isSecondary && (
                <PairSection
                  label={kindLabel("secondary")}
                  mainName={draft.name}
                  pair={pair}
                  decks={decksFor(game.rules, decks, draft.formatId ?? "")}
                  report={pairReport}
                  cardById={cardById}
                  onPreview={setPreview}
                  hover={zoom.hover}
                  onChange={setPair}
                  onCount={setPairCount}
                  looks={(c, n) => looksOf(c, n, pair?.prints, (prints) => pair && setPair({ ...pair, prints }))}
                />
              )}

              <DeckStatsPanel entries={draft.cards} cards={cardById} snap={snap} />

              {draft.cards.length === 0 && <p className="muted small">Add cards from the collection.</p>}
              {groups.map((g) => (
                <div key={g.type.id}>
                  <h4>
                    {g.type.name} <span className="muted small">{size(g.entries)}</span>
                  </h4>
                  <ul className="deck-cards">
                    {g.entries.map((e) => {
                      const c = cardById.get(e.cardId)!;
                      return (
                        <li key={e.cardId} className={`row${problemCards.has(e.cardId) ? " has-problem" : ""}`} {...zoom.hover(c)}>
                          <button type="button" className="link grow" onClick={() => setPreview(c.id)}>
                            {c.name}
                          </button>
                          <button type="button" aria-label={`Remove one ${c.name}`} onClick={() => setCount(c.id, e.count - 1)}>
                            −
                          </button>
                          <span className="bench-count" aria-label={`${c.name} copies`}>
                            {e.count}
                          </span>
                          <button type="button" aria-label={`Add one ${c.name}`} onClick={() => setCount(c.id, e.count + 1)}>
                            +
                          </button>
                          {looksOf(c, e.count + (leaderRule && draft.leaderId === c.id ? 1 : 0), draft.prints, (prints) => setDraft({ ...draft, prints }))}
                        </li>
                      );
                    })}
                  </ul>
                </div>
              ))}
              {missing.length > 0 && (
                <div>
                  <h4>Missing cards</h4>
                  <ul className="deck-cards">
                    {missing.map((e) => (
                      <li key={e.cardId} className="row has-problem">
                        <span className="grow muted">A deleted card ({e.count})</span>
                        <button type="button" onClick={() => setCount(e.cardId, 0)}>
                          Remove
                        </button>
                      </li>
                    ))}
                  </ul>
                </div>
              )}
            </section>
          </>
        )}
      </div>
      {zoom.overlay}
      {discard && (
        <ConfirmDialog
          title="Unsaved changes"
          message="Discard the changes to this deck?"
          confirmLabel="Discard changes"
          danger
          onConfirm={() => {
            const f = discard;
            setDiscard(null);
            f();
          }}
          onCancel={() => setDiscard(null)}
        />
      )}
      {confirmDelete && draft && (
        <ConfirmDialog
          title="Delete deck"
          message={<>Delete “{draft.name}”? This cannot be undone.</>}
          confirmLabel="Delete deck"
          danger
          onConfirm={() => void remove()}
          onCancel={() => setConfirmDelete(false)}
        />
      )}
      {tool === "finish" && draft && (
        <FinishDeckDialog
          deck={{ cards: draft.cards, leaderId: leaderRule ? draft.leaderId : null, kind: draft.kind, formatId: draft.formatId, deckId: draft.id }}
          cards={cardById}
          snap={snap}
          suggest={studioApi.finishDeck}
          hover={zoom.hover}
          onClose={() => setTool(null)}
          onAdd={(list, message) => {
            setTool(null);
            setDraft({ ...draft, cards: list });
            setNotice(message);
          }}
        />
      )}
      {tool === "hands" && draft && <SampleHands entries={draft.cards} leader={leaderRule ? leaderCard : undefined} cards={cardById} snap={snap} onClose={() => setTool(null)} />}
      {tool === "text" && draft && (
        <DeckTextDialog
          deck={draft}
          cards={cards}
          snap={snap}
          leaderLabel={leaderRule ? leaderLabel : null}
          onClose={() => setTool(null)}
          onUse={(list, leaderId, message) => {
            setTool(null);
            setDraft({ ...draft, cards: list, leaderId });
            setNotice(message);
          }}
        />
      )}
      {tool === "versions" && draft?.id && (
        <DeckVersionsDialog
          deck={{ id: draft.id, cards: draft.cards, leaderId: draft.leaderId }}
          cards={cardById}
          dirty={dirty}
          readOnly={project.readOnly}
          onClose={() => setTool(null)}
          onRestored={(d, message) => {
            setTool(null);
            setSaved(toDraft(d));
            setDraft(toDraft(d));
            setNotice(message);
            void refreshDecks();
          }}
        />
      )}
      {tool === "picture" && draft && (
        <DeckPictureDialog
          name={draft.name}
          entries={draft.cards}
          leaderId={leaderRule ? draft.leaderId : null}
          leaderLabel={leaderLabel}
          cards={cardById}
          snap={snap}
          onClose={() => setTool(null)}
          onDone={(m) => (setTool(null), setNotice(m))}
        />
      )}
      {tool === "images" && draft && (
        <SaveImagesDialog
          snap={snap}
          scopes={[deckImageScope(draft, cardById)]}
          onClose={() => setTool(null)}
          onDone={(m) => (setTool(null), setNotice(m))}
        />
      )}
      {tabletop && draft && (
        <TabletopSimDialog
          deckName={draft.name || "Deck"}
          entries={draft.cards}
          leaderId={draft.leaderId}
          cards={cardById}
          snap={snap}
          onClose={() => setTabletop(false)}
          onDone={(m) => {
            setTabletop(false);
            setNotice(m);
          }}
        />
      )}
      {printing && draft && (
        <PrintSheetDialog
          studio
          deckName={draft.name || "Deck"}
          entries={draft.cards}
          leaderId={draft.leaderId}
          cards={cardById}
          snap={snap}
          onClose={() => setPrinting(false)}
          onDone={(m) => {
            setPrinting(false);
            setNotice(m);
          }}
        />
      )}
    </div>
  );
}

/** The secondary deck (a side deck or spell book) built together with a main deck. */
function PairSection({
  label,
  mainName,
  pair,
  decks,
  report,
  cardById,
  onPreview,
  hover,
  onChange,
  onCount,
  looks,
}: {
  label: string;
  mainName: string;
  pair: PairDraft | null;
  decks: Deck[];
  report: DeckReport | null;
  cardById: Map<string, Card>;
  onPreview: (id: string) => void;
  hover: (card: Card | undefined) => CardHoverHandlers;
  onChange: (p: PairDraft | null) => void;
  onCount: (id: string, n: number) => void;
  /** The version and foil choice of a card's copies. */
  looks: (card: Card, count: number) => ReactNode;
}) {
  const choices = decks.filter((d) => d.kind === "secondary");
  const value = pair ? (pair.id ?? "__new") : "";
  return (
    <div className="deck-pair stack" aria-label={`${label} built with this deck`}>
      <h4>{label}</h4>
      <p className="muted small">Build a {label} together with this deck. Picking this deck for a match picks its {label} too.</p>
      <label>
        Paired {label}
        <select
          value={value}
          onChange={(e) => {
            const v = e.target.value;
            if (!v) onChange(null);
            else if (v === "__new") onChange({ id: null, name: `${mainName.trim() || "Deck"} ${label}`.slice(0, 60), description: "", cards: [] });
            else {
              const d = choices.find((x) => x.id === v);
              if (d) onChange(toPair(d));
            }
          }}
        >
          <option value="">None</option>
          <option value="__new">New {label}</option>
          {choices.map((d) => (
            <option key={d.id} value={d.id}>
              {d.name}
            </option>
          ))}
        </select>
      </label>
      {pair && (
        <>
          <label>
            {label} name
            <input value={pair.name} maxLength={60} onChange={(e) => onChange({ ...pair, name: e.target.value })} />
          </label>
          {report && (
            <p className="small">
              <strong>{report.size} cards</strong> <span className="muted">({report.maxSize !== null ? `${report.minSize}–${report.maxSize}` : `at least ${report.minSize}`} allowed)</span> <DeckBadge report={report} />
            </p>
          )}
          {report && report.problems.length > 0 && (
            <ul className="plain-list small deck-problems">
              {report.problems.map((p, i) => (
                <li key={i} className="danger-text">
                  {p.message}
                </li>
              ))}
            </ul>
          )}
          {pair.cards.length === 0 && <p className="muted small">Add cards with “+ {label}” in the collection.</p>}
          <ul className="deck-cards">
            {pair.cards.map((e) => {
              const c = cardById.get(e.cardId);
              return (
                <li key={e.cardId} className="row" {...hover(c)}>
                  {c ? (
                    <button type="button" className="link grow" onClick={() => onPreview(c.id)}>
                      {c.name}
                    </button>
                  ) : (
                    <span className="grow muted">A deleted card</span>
                  )}
                  <button type="button" aria-label={`Remove one ${c?.name ?? "card"} from the ${label}`} onClick={() => onCount(e.cardId, e.count - 1)}>
                    −
                  </button>
                  <span className="bench-count" aria-label={`${c?.name ?? "card"} copies in the ${label}`}>
                    {e.count}
                  </span>
                  <button type="button" aria-label={`Add one ${c?.name ?? "card"} to the ${label}`} onClick={() => onCount(e.cardId, e.count + 1)}>
                    +
                  </button>
                  {c && looks(c, e.count)}
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}
