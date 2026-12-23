// Card library: browse, search, filter, sort and select the project's cards.
import { looksApi } from "../api/looks";
import { GalleryDialog } from "../gallery/GalleryDialog";
import { artResult, BulkArtworkModal } from "../cards/BulkArtwork";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { Link, Navigate, useNavigate, useSearchParams } from "react-router-dom";
import { TrashCardsDialog } from "../cards/TrashCardsDialog";
import { api, assetUrl, errorMessage } from "../api/client";
import { CardFace } from "../render/CardFace";
import { backOf, backSideCard } from "../render/back";
import type { Asset, Card, CardQuery, CardTypeData, FieldDef, FilterOp, GenBatch, SetupItem, SetupSnapshot } from "../api/types";
import { BulkEditModal, ExportCardsModal, ImportCardsModal } from "../cards/modals";
import { Notice, PageHeader } from "../components/ui";
import { formatFieldValue, nameOf } from "../setup/format";
import { useApp } from "../state/AppContext";
import { useStoredFilters } from "../cards/CardHover";
import { termFor } from "../table/terms";
import { studioApi, type BoardColumn, type CardNotes } from "../studio/api";
import { BoardColumnsDialog, CardBoard } from "../studio/CardBoard";
import { CheckpointsDialog } from "../cards/CheckpointsDialog";
import { onOtherWindow, onWentBack } from "../studio/windows";
import { CardSheet } from "../studio/CardSheet";
import { FindReplaceDialog } from "../studio/FindReplaceDialog";
import { SaveImagesDialog } from "../studio/SaveImagesDialog";
import { SavedSearches } from "../studio/SavedSearches";
import { NO_FILTERS, filtersActive, needsValue, queryFor, sameFilters, type CardFilters, type FieldCondition } from "../studio/searches";

const PAGE_SIZE = 100;
type View = "list" | "grid" | "board" | "sheet";

function useDebounced<T>(value: T, ms: number): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setV(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return v;
}

function fieldValue(card: Card, kind: string, type: SetupItem<CardTypeData> | undefined, snap: SetupSnapshot): string {
  // The cost column shows a resource cost, or an element cost when the type has no resource cost.
  const f = type?.data.fields.find((x) => x.kind === kind) ?? (kind === "cost" ? type?.data.fields.find((x) => x.kind === "elementCost") : undefined);
  return f ? formatFieldValue(f, card.values[f.id], snap) : "";
}

/** Fields across all card types, by key (for sorting and filtering). */
function allFields(snap: SetupSnapshot): FieldDef[] {
  const seen = new Map<string, FieldDef>();
  snap.cardTypes.forEach((t) => t.data.fields.forEach((f) => !seen.has(f.id) && seen.set(f.id, f)));
  return [...seen.values()];
}

export function Cards() {
  const { project } = useApp();
  const navigate = useNavigate();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [page, setPage] = useState<{ cards: Card[]; total: number }>({ cards: [], total: 0 });
  // Search, filters and sorting are kept per project on this device until
  // "Clear filters".
  const [stored, setFilters, clearStored] = useStoredFilters<CardFilters>(project ? `cards-filters:${project.summary.id}` : null, NO_FILTERS);
  const { search, typeId, elementId, rarityId, setId, keywordId, needsAbility, notes, status, fields: conditions, sortBy, descending } = stored;
  const setCondition = (i: number, patch: Partial<FieldCondition>) => setFilters({ fields: conditions.map((c, j) => (j === i ? { ...c, ...patch } : c)) });
  const filtersSet = !sameFilters(stored, NO_FILTERS);
  const [params] = useSearchParams();
  const [batchId, setBatchId] = useState(() => params.get("batch") ?? "");
  const [batches, setBatches] = useState<GenBatch[]>([]);
  const [cardNotes, setCardNotes] = useState<Record<string, CardNotes>>({});
  const [columns, setColumns] = useState<BoardColumn[]>([]);
  const [offset, setOffset] = useState(0);
  const [view, setView] = useState<View>(() => (localStorage.getItem("cards-view") as View) || "list");
  const pickView = (v: View) => {
    setView(v);
    localStorage.setItem("cards-view", v);
  };
  const [selected, setSelected] = useState<Set<string>>(new Set());
  /** Grid tiles turned over to show their back side. */
  const [flippedTiles, setFlippedTiles] = useState<Set<string>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<ReactNode>(null);
  const [modal, setModal] = useState<"import" | "export" | "bulk" | "trash" | "replace" | "checkpoints" | "images" | "artwork" | "gallery" | "columns" | null>(null);
  const [version, setVersion] = useState(0);
  const debouncedSearch = useDebounced(search, 250);

  const query = useMemo<CardQuery>(() => {
    const q: CardQuery = { ...queryFor({ ...stored, search: debouncedSearch }), ...(view === "board" ? {} : { offset, limit: PAGE_SIZE }) };
    if (batchId) q.generatedBatch = batchId;
    return q;
  }, [debouncedSearch, stored, batchId, offset, view]);

  /** The same cards, all of them: the table has no pages. */
  const sheetQuery = useMemo<CardQuery>(() => ({ ...query, offset: 0, limit: undefined }), [query]);

  const loadSetup = useCallback(async () => {
    const [s, a] = await Promise.all([api.getSetup(), api.listAssets()]);
    setSnap(s);
    setAssets(a);
    Promise.resolve()
      .then(() => api.generatorBatches())
      .then((b) => setBatches(b ?? []), () => setBatches([]));
    studioApi.cardNotes().then((n) => setCardNotes(n ?? {}), () => setCardNotes({}));
    studioApi.board().then((b) => setColumns(b ?? []), () => setColumns([]));
  }, []);

  useEffect(() => {
    if (project) loadSetup().catch((e) => setError(errorMessage(e)));
  }, [project, loadSetup, version]);

  useEffect(() => {
    if (!project) return;
    let stale = false;
    api.queryCards(query).then(
      (p) => !stale && setPage(p),
      (e) => !stale && setError(errorMessage(e)),
    );
    return () => {
      stale = true;
    };
  }, [project, query, version]);

  // Another window changed something: list the cards again.
  useEffect(() => onOtherWindow((c) => (c === "data" || c === "notes") && setVersion((v) => v + 1)), []);
  useEffect(() => onWentBack(() => setVersion((v) => v + 1)), []);

  // Any change to the filters goes back to the first page.
  useEffect(() => setOffset(0), [debouncedSearch, stored, batchId]);

  if (!project) return <Navigate to="/projects" replace />;
  const readOnly = project.readOnly;
  const refresh = () => setVersion((v) => v + 1);
  const typeOf = (c: Card) => snap?.cardTypes.find((t) => t.id === c.cardTypeId);
  const fields = snap ? allFields(snap) : [];
  const selectedIds = [...selected];
  const toggle = (id: string) => {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setSelected(next);
  };
  const allOnPage = page.cards.length > 0 && page.cards.every((c) => selected.has(c.id));
  const filtered = !!batchId || filtersActive({ ...stored, search: debouncedSearch });

  async function moveTo(ids: string[], column: string | null) {
    try {
      await studioApi.setCardStatus(ids, column);
      setCardNotes((all) => {
        const next = { ...all };
        for (const id of ids) next[id] = { ...(next[id] ?? { text: "", todos: [] }), status: column ?? undefined };
        return next;
      });
      // With a status filter on, moved cards may not belong in the list any more.
      if (status) refresh();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function duplicateSelected() {
    try {
      const copies = await api.duplicateCards(selectedIds);
      setNotice(`Duplicated ${copies.length} cards.`);
      setSelected(new Set(copies.map((c) => c.id)));
      refresh();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  function trashed(n: number, decksFixed: number) {
    setModal(null);
    setNotice(
      <>
        Moved {n} cards to the trash{decksFixed ? ` and took them out of ${decksFixed} ${decksFixed === 1 ? "deck" : "decks"}` : ""}. <Link to="/cards/trash">Open the trash</Link> to restore them.
      </>,
    );
    setSelected(new Set());
    refresh();
  }

  return (
    <>
      <PageHeader
        title="Cards"
        subtitle={snap ? `${snap.cardCount} cards in this project` : undefined}
        actions={
          <>
            <NewCardButton snap={snap} disabled={readOnly} onPick={(t) => navigate(`/cards/new?type=${t}`)} />
            <Link className="button-link" to="/cards/generate" aria-disabled={readOnly || !snap?.cardTypes.length}>
              Generate cards…
            </Link>
            <button onClick={() => setModal("import")} disabled={readOnly || !snap?.cardTypes.length}>
              Import…
            </button>
            <button onClick={() => setModal("artwork")} disabled={readOnly || !snap?.cardCount}>
              Import artwork…
            </button>
            <button onClick={() => setModal("export")} disabled={!snap?.cardCount}>
              Export…
            </button>
            <button onClick={() => setModal("images")} disabled={!snap?.cardCount}>
              Save images…
            </button>
            <button onClick={() => setModal("replace")} disabled={readOnly || !snap?.cardCount}>
              Find and replace…
            </button>
            <button onClick={() => setModal("checkpoints")} disabled={!snap} title="Name this moment, see what changed since an earlier one, and put cards back">
              Checkpoints…
            </button>
            <Link className="button-link" to="/cards/trash">
              Trash{snap && snap.trashCount > 0 ? ` (${snap.trashCount})` : ""}
            </Link>
          </>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {notice && (
        <Notice kind="success" onDismiss={() => setNotice(null)}>
          {notice}
        </Notice>
      )}

      <div className="panel filters" aria-label="Filters">
        <div className="row wrap">
          <label className="grow">
            Search
            <input type="search" value={search} onChange={(e) => setFilters({ search: e.target.value })} placeholder="Names and card text" />
          </label>
          <Select label="Card type" value={typeId} onChange={(typeId) => setFilters({ typeId })} items={snap?.cardTypes} all="All types" />
          <Select label="Element" value={elementId} onChange={(elementId) => setFilters({ elementId })} items={snap?.elements} all="Any element" />
          <Select label="Rarity" value={rarityId} onChange={(rarityId) => setFilters({ rarityId })} items={snap?.rarities} all="Any rarity" />
          {!!snap?.cardSets?.length && (
            <Select label={termFor(snap.rules.terms, "cardSet")} value={setId} onChange={(setId) => setFilters({ setId })} items={snap.cardSets} all={`Any ${termFor(snap.rules.terms, "cardSet").toLowerCase()}`} />
          )}
          <Select label="Keyword" value={keywordId} onChange={(keywordId) => setFilters({ keywordId })} items={snap?.keywords} all="Any keyword" />
          <label>
            Notes
            <select value={notes} onChange={(e) => setFilters({ notes: e.target.value })}>
              <option value="">Any card</option>
              <option value="notes">Has private notes</option>
              <option value="todos">Has something to do</option>
            </select>
          </label>
          <label>
            Status
            <select value={status} onChange={(e) => setFilters({ status: e.target.value })}>
              <option value="">Any status</option>
              <option value="-">No status</option>
              {columns.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </label>
          {(batches.length > 0 || batchId) && (
            <Select
              label="Generated batch"
              value={batchId}
              onChange={setBatchId}
              items={batches.map((b) => ({ id: b.batchId, name: `${b.recipe || "Generated"} (${new Date(b.createdAt).toLocaleDateString()}, ${b.cards})` }))}
              all="Any card"
            />
          )}
          {(batches.length > 0 || needsAbility) && (
            <label className="checkbox" title="Generated cards tagged for a hand-made ability that don't have one yet">
              <input type="checkbox" checked={needsAbility} onChange={(e) => setFilters({ needsAbility: e.target.checked })} />
              Needs ability
            </label>
          )}
        </div>
        <div className="row wrap">
          <div className="stack tight field-conditions">
            {conditions.map((c, i) => (
              <div key={i} className="row wrap">
                <label>
                  Field
                  <select value={c.field} onChange={(e) => setCondition(i, { field: e.target.value })}>
                    <option value="">Pick a field</option>
                    {fields.map((f) => (
                      <option key={f.id} value={f.id}>
                        {f.label}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  Condition
                  <select value={c.op} onChange={(e) => setCondition(i, { op: e.target.value as FilterOp })}>
                    <option value="atLeast">At least</option>
                    <option value="atMost">At most</option>
                    <option value="equals">Is</option>
                    <option value="contains">Contains</option>
                    <option value="notEmpty">Has a value</option>
                    <option value="isEmpty">Is empty</option>
                  </select>
                </label>
                {needsValue(c.op) && (
                  <label>
                    Value
                    <input className="narrow-wide" value={c.value} onChange={(e) => setCondition(i, { value: e.target.value })} />
                  </label>
                )}
                <button type="button" className="link small" aria-label={`Remove field filter ${i + 1}`} onClick={() => setFilters({ fields: conditions.filter((_, j) => j !== i) })}>
                  Remove
                </button>
              </div>
            ))}
            <div>
              <button type="button" disabled={fields.length === 0 || conditions.length >= 10} title="Only cards that pass every field filter are listed" onClick={() => setFilters({ fields: [...conditions, { field: "", op: "atLeast", value: "" }] })}>
                Add a field filter
              </button>
            </div>
          </div>
          <span className="spacer" />
          <label>
            Sort by
            <select value={sortBy} onChange={(e) => setFilters({ sortBy: e.target.value })}>
              <option value="name">Name</option>
              <option value="type">Card type</option>
              <option value="updated">Last changed</option>
              <option value="created">Date added</option>
              {fields.map((f) => (
                <option key={f.id} value={`field:${f.id}`}>
                  {f.label}
                </option>
              ))}
            </select>
          </label>
          <button type="button" onClick={() => setFilters({ descending: !descending })} aria-label={descending ? "Sort descending" : "Sort ascending"} title="Change sort direction">
            {descending ? "↓ Descending" : "↑ Ascending"}
          </button>
          <SavedSearches projectId={project.summary.id} filters={stored} canSave={filtersSet} readOnly={readOnly} onPick={setFilters} />
          {filtersSet && (
            <button type="button" onClick={clearStored}>
              Clear filters
            </button>
          )}
          <div className="segmented" role="group" aria-label="View">
            <button type="button" aria-pressed={view === "list"} onClick={() => pickView("list")}>
              List
            </button>
            <button type="button" aria-pressed={view === "grid"} onClick={() => pickView("grid")}>
              Grid
            </button>
            <button type="button" aria-pressed={view === "board"} title="Cards by their status, such as Needs art or Done" onClick={() => pickView("board")}>
              Board
            </button>
            <button type="button" aria-pressed={view === "sheet"} title="Change many cards at once, like in a spreadsheet" onClick={() => pickView("sheet")}>
              Table
            </button>
          </div>
        </div>
      </div>

      {selected.size > 0 && (
        <div className="bulk-bar" role="toolbar" aria-label="Selected cards">
          <strong>{selected.size} selected</strong>
          <button onClick={() => void duplicateSelected()} disabled={readOnly}>
            Duplicate
          </button>
          <button onClick={() => setModal("bulk")} disabled={readOnly}>
            Edit a field…
          </button>
          <button onClick={() => setModal("replace")} disabled={readOnly}>
            Find and replace…
          </button>
          <select aria-label="Set the status of the selected cards" value="" disabled={readOnly} onChange={(e) => e.target.value && void moveTo(selectedIds, e.target.value === "-" ? null : e.target.value).then(() => setNotice(`Set the status of ${selected.size} cards.`))}>
            <option value="">Set status…</option>
            {columns.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
            <option value="-">No status</option>
          </select>
          <button onClick={() => setModal("export")}>Export…</button>
          <button onClick={() => setModal("images")}>Save images…</button>
          <button className="danger-text" onClick={() => setModal("trash")} disabled={readOnly}>
            Move to trash
          </button>
          <button className="link" onClick={() => setSelected(new Set())}>
            Clear selection
          </button>
        </div>
      )}

      <section className="panel">
        {snap && snap.cardCount === 0 ? (
          <p className="muted">
            No cards yet. Click <strong>New card</strong>, import a file, or add the demo cards from <Link to="/setup">Game setup</Link>.
          </p>
        ) : page.cards.length === 0 ? (
          <p className="muted">No cards match{filtered ? " these filters" : ""}.</p>
        ) : view === "board" ? (
          snap && <CardBoard cards={page.cards} snap={snap} columns={columns} notes={cardNotes} selected={selected} readOnly={readOnly} onToggle={toggle} onOpen={(id) => navigate(`/cards/${id}`)} onMove={(ids, c) => void moveTo(ids, c)} onEditColumns={() => setModal("columns")} />
        ) : view === "sheet" ? (
          snap && <CardSheet projectId={project.summary.id} snap={snap} query={sheetQuery} typeId={typeId} version={version} readOnly={readOnly} onOpen={(id) => navigate(`/cards/${id}`)} onSaved={refresh} />
        ) : view === "list" ? (
          <table className="table clickable" aria-label="Cards">
            <thead>
              <tr>
                <th className="check-col">
                  <input
                    type="checkbox"
                    aria-label="Select all on this page"
                    checked={allOnPage}
                    onChange={() => {
                      const next = new Set(selected);
                      page.cards.forEach((c) => (allOnPage ? next.delete(c.id) : next.add(c.id)));
                      setSelected(next);
                    }}
                  />
                </th>
                <th>Name</th>
                <th>Type</th>
                <th>Element</th>
                <th>Cost</th>
                <th>Rarity</th>
              </tr>
            </thead>
            <tbody>
              {snap &&
                page.cards.map((c) => {
                  const t = typeOf(c);
                  return (
                    <tr key={c.id} onClick={() => navigate(`/cards/${c.id}`)} tabIndex={0} onKeyDown={(e) => e.key === "Enter" && navigate(`/cards/${c.id}`)} className={selected.has(c.id) ? "selected" : ""}>
                      <td className="check-col" onClick={(e) => e.stopPropagation()}>
                        <input type="checkbox" aria-label={`Select ${c.name}`} checked={selected.has(c.id)} onChange={() => toggle(c.id)} />
                      </td>
                      <td>
                        <strong>{c.name}</strong>
                        {c.isDemo && <span className="badge">Demo</span>}
                        <NotesBadge notes={cardNotes[c.id]} />
                        {Object.keys(c.parked ?? {}).length > 0 && <span className="badge warning" title="Has values kept aside after a type change">Kept aside</span>}
                      </td>
                      <td>
                        <span className="swatch" style={{ background: t?.data.color ?? "transparent" }} aria-hidden />
                        {nameOf(snap.cardTypes, c.cardTypeId)}
                      </td>
                      <td>{fieldValue(c, "element", t, snap)}</td>
                      <td>{fieldValue(c, "cost", t, snap)}</td>
                      <td>{fieldValue(c, "rarity", t, snap)}</td>
                    </tr>
                  );
                })}
            </tbody>
          </table>
        ) : (
          <ul className="card-grid" aria-label="Cards">
            {snap &&
              page.cards.map((c) => {
                const t = typeOf(c);
                const imageField = t?.data.fields.find((f) => f.kind === "image");
                const image = imageField ? (c.values[imageField.id] as string | undefined) : undefined;
                const hasImage = !!image && assets.some((a) => a.id === image);
                const back = flippedTiles.has(c.id) ? backSideCard(c, snap) : null;
                const twoSided = !!backOf(c.values);
                return (
                  <li key={c.id} className={`card-tile${selected.has(c.id) ? " selected" : ""}`}>
                    <input type="checkbox" className="tile-check" aria-label={`Select ${c.name}`} checked={selected.has(c.id)} onChange={() => toggle(c.id)} />
                    <button className="tile-body" onClick={() => navigate(`/cards/${c.id}`)}>
                      <CardFace
                        card={back ?? c}
                        snap={snap}
                        className="tile-face"
                        fallback={
                          <div className="tile-art" style={{ borderColor: t?.data.color ?? "var(--border)" }}>
                            {hasImage ? <img src={assetUrl(image!)} alt="" /> : <span aria-hidden>{c.name.slice(0, 1)}</span>}
                          </div>
                        }
                      />
                      <strong>
                        {c.name}
                        <NotesBadge notes={cardNotes[c.id]} />
                      </strong>
                      <small className="muted">
                        {nameOf(snap.cardTypes, c.cardTypeId)}
                        {fieldValue(c, "element", t, snap) && ` · ${fieldValue(c, "element", t, snap)}`}
                      </small>
                      <small>{fieldValue(c, "cost", t, snap)}</small>
                    </button>
                    {twoSided && (
                      <button
                        type="button"
                        className="tile-flip badge"
                        aria-pressed={!!back}
                        aria-label={back ? `Show the front of ${c.name}` : `Show the back side of ${c.name}`}
                        title="This card has a back side: turn it over"
                        onClick={() => setFlippedTiles((s) => {
                          const next = new Set(s);
                          if (next.has(c.id)) next.delete(c.id);
                          else next.add(c.id);
                          return next;
                        })}
                      >
                        {back ? "Back" : "2 sides"}
                      </button>
                    )}
                  </li>
                );
              })}
          </ul>
        )}
        {page.total > 0 && view !== "board" && view !== "sheet" && (
          <div className="row pager">
            <span className="muted small">
              {offset + 1}–{Math.min(offset + PAGE_SIZE, page.total)} of {page.total}
            </span>
            <span className="spacer" />
            <button disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - PAGE_SIZE))}>
              Previous
            </button>
            <button disabled={offset + PAGE_SIZE >= page.total} onClick={() => setOffset(offset + PAGE_SIZE)}>
              Next
            </button>
          </div>
        )}
      </section>

      {modal === "import" && (
        <ImportCardsModal
          onClose={() => setModal(null)}
          onDone={(r) => {
            setModal(null);
            setNotice(`Imported ${r.added} cards${r.replaced ? `, ${r.format === "sheet" ? "changed" : "replaced"} ${r.replaced}` : ""}${r.problems.length ? `, skipped ${r.problems.length} with problems` : ""}.`);
            refresh();
          }}
        />
      )}
      {modal === "artwork" && snap && (
        <BulkArtworkModal
          snap={snap}
          onClose={() => setModal(null)}
          onDone={(r) => {
            setModal(null);
            setNotice(
              <>
                {artResult(r)}{" "}
                {r.before.length > 0 && (
                  <button
                    className="link"
                    onClick={() =>
                      void looksApi.setCardImages(r.before).then(
                        () => {
                          setNotice("The earlier pictures are back.");
                          refresh();
                        },
                        (e) => setNotice(errorMessage(e)),
                      )
                    }
                  >
                    Undo
                  </button>
                )}
              </>,
            );
            refresh();
          }}
        />
      )}
      {modal === "gallery" && snap && (
        <GalleryDialog
          snap={snap}
          projectName={project.summary.name}
          onClose={() => setModal(null)}
          onDone={(m) => {
            setModal(null);
            setNotice(m);
          }}
        />
      )}
      {modal === "export" && (
        <ExportCardsModal
          query={query}
          filteredCount={page.total}
          selected={selectedIds}
          totalCount={snap?.cardCount ?? 0}
          projectName={project.summary.name}
          onClose={() => setModal(null)}
          onGallery={() => setModal("gallery")}
          onDone={(m) => {
            setModal(null);
            setNotice(m);
          }}
        />
      )}
      {modal === "replace" && (
        <FindReplaceDialog
          selected={selectedIds}
          onClose={() => setModal(null)}
          onDone={(m) => {
            setModal(null);
            setNotice(m);
            refresh();
          }}
        />
      )}
      {modal === "checkpoints" && snap && (
        <CheckpointsDialog
          snap={snap}
          readOnly={readOnly}
          onClose={() => setModal(null)}
          onRestored={(m) => {
            setNotice(m);
            refresh();
          }}
        />
      )}
      {modal === "columns" && (
        <BoardColumnsDialog
          columns={columns}
          counts={Object.values(cardNotes).reduce<Record<string, number>>((n, c) => (c.status ? { ...n, [c.status]: (n[c.status] ?? 0) + 1 } : n), {})}
          onClose={() => setModal(null)}
          onSaved={(c) => {
            setModal(null);
            setColumns(c);
            if (status && status !== "-" && !c.some((x) => x.id === status)) setFilters({ status: "" });
            refresh();
          }}
        />
      )}
      {modal === "images" && snap && (
        <SaveImagesDialog
          snap={snap}
          initial={selected.size ? "selected" : filtered ? "filtered" : "all"}
          scopes={[
            { id: "selected", label: "Selected cards", count: selected.size, cards: { ids: selectedIds } },
            { id: "filtered", label: "Cards matching the current search and filters", count: filtered ? page.total : 0, cards: { ...query, offset: 0, limit: undefined } },
            { id: "all", label: "All cards", count: snap.cardCount, cards: {} },
          ]}
          onClose={() => setModal(null)}
          onDone={(m) => {
            setModal(null);
            setNotice(m);
          }}
        />
      )}
      {modal === "bulk" && snap && (
        <BulkEditCards
          ids={selectedIds}
          snap={snap}
          assets={assets}
          onClose={() => setModal(null)}
          onDone={(m) => {
            setModal(null);
            setNotice(m);
            refresh();
          }}
        />
      )}
      {modal === "trash" && (
        <TrashCardsDialog ids={selectedIds} title={`Move ${selected.size} cards to the trash?`} onCancel={() => setModal(null)} onDone={trashed} />
      )}
    </>
  );
}

/** Shows that the creator has something to do, or a note, on a card. */
function NotesBadge({ notes }: { notes: CardNotes | undefined }) {
  if (!notes || (!notes.text && !notes.todos.length)) return null;
  const open = notes.todos.filter((t) => !t.done).length;
  const title = [notes.text, ...notes.todos.filter((t) => !t.done).map((t) => `To do: ${t.text}`)].filter(Boolean).join("\n");
  return (
    <span className={`badge${open ? " warning" : ""}`} title={title}>
      {open ? `${open} to do` : "Note"}
    </span>
  );
}

/** Loads every selected card (selection can span pages) before showing bulk edit. */
function BulkEditCards({ ids, snap, assets, onClose, onDone }: { ids: string[]; snap: SetupSnapshot; assets: Asset[]; onClose: () => void; onDone: (m: ReactNode) => void }) {
  const [cards, setCards] = useState<Card[] | null>(null);
  useEffect(() => {
    api.queryCards({ ids }).then((p) => setCards(p.cards), () => setCards([]));
  }, [ids]);
  if (!cards) return null;
  return (
    <BulkEditModal
      cards={cards}
      snap={snap}
      assets={assets}
      onClose={onClose}
      onDone={(r) =>
        onDone(
          <>
            Updated {r.updated} cards.
            {r.skipped.length > 0 && (
              <>
                {" "}
                Left unchanged: <span className="small">{r.skipped.join("; ")}</span>
              </>
            )}
          </>,
        )
      }
    />
  );
}

function Select({ label, value, onChange, items, all }: { label: string; value: string; onChange: (v: string) => void; items?: { id: string; name: string }[]; all: string }) {
  return (
    <label>
      {label}
      <select value={value} onChange={(e) => onChange(e.target.value)}>
        <option value="">{all}</option>
        {items?.map((i) => (
          <option key={i.id} value={i.id}>
            {i.name}
          </option>
        ))}
      </select>
    </label>
  );
}

function NewCardButton({ snap, disabled, onPick }: { snap: SetupSnapshot | null; disabled: boolean; onPick: (typeId: string) => void }) {
  const [open, setOpen] = useState(false);
  if (!snap || snap.cardTypes.length === 0)
    return (
      <button className="primary" disabled title="Create a card type in Game setup first">
        New card
      </button>
    );
  if (snap.cardTypes.length === 1)
    return (
      <button className="primary" disabled={disabled} onClick={() => onPick(snap.cardTypes[0].id)}>
        New card
      </button>
    );
  return (
    <div className="menu-wrap">
      <button className="primary" disabled={disabled} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        New card ▾
      </button>
      {open && (
        <ul className="menu" role="menu">
          {snap.cardTypes.map((t) => (
            <li key={t.id}>
              <button role="menuitem" onClick={() => (setOpen(false), onPick(t.id))}>
                <span className="swatch" style={{ background: t.data.color ?? "transparent" }} aria-hidden />
                {t.name}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
