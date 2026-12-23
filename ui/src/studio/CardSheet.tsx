// The spreadsheet view of the card library: one card type at a time, a card
// a row. Type in cells, fill down, copy and paste with other spreadsheets.
// Nothing is saved until "Save changes"; a card with a bad cell waits while
// the others save.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { assetUrl, errorMessage } from "../api/client";
import type { CardQuery, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice } from "../components/ui";
import { studioApi, type CardGrid, type CellProblem, type GridColumn, type GridEdits } from "./api";
import { NAME, afterSave, blockOf, changedOutside, countCells, draftOf, fillDown, fromClipboard, hint, inside, keepDraft, moveColumn, ordered, pasteAt, readLook, savedText, textAt, toClipboard, visible, widthOf, withCells, type ColumnLook, type Draft, type Put, type Spot } from "./grid";
import { useUnsaved } from "./unsaved";
import { onOtherWindow } from "./windows";

const ROW = 32;
/** Rows drawn above and below what can be seen. */
const SPARE = 8;
const MAX_UNDO = 100;

interface Props {
  projectId: string;
  snap: SetupSnapshot;
  /** The library's search and filters; the card type picked here is added. */
  query: CardQuery;
  /** Card type of the filters above; "" for any. */
  typeId: string;
  /** Goes up when the cards should be read again. */
  version: number;
  readOnly: boolean;
  onOpen: (id: string) => void;
  onSaved: () => void;
}

const things = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

export function CardSheet({ projectId, snap, query, typeId, version, readOnly, onOpen, onSaved }: Props) {
  const typeKey = `card-sheet-type:${projectId}`;
  const [ownType, setOwnType] = useState(() => localStorage.getItem(typeKey) ?? "");
  const type = typeId || (snap.cardTypes.some((t) => t.id === ownType) ? ownType : (snap.cardTypes[0]?.id ?? ""));
  const lookKey = `card-sheet:${projectId}:${type}`;

  const [grid, setGrid] = useState<{ type: string; data: CardGrid } | null>(null);
  const [draft, setDraft] = useState<Draft>(() => draftOf(projectId));
  const [problems, setProblems] = useState<CellProblem[]>([]);
  const [look, setLook] = useState<ColumnLook>(() => readLook(localStorage.getItem(lookKey)));
  const [anchor, setAnchor] = useState<Spot>({ row: 0, col: 0 });
  const [focus, setFocus] = useState<Spot>({ row: 0, col: 0 });
  const [editing, setEditing] = useState<{ row: number; col: number; text: string; fresh: boolean } | null>(null);
  const [fillTo, setFillTo] = useState<number | null>(null);
  const [columnsOpen, setColumnsOpen] = useState(false);
  const [discarding, setDiscarding] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [scroll, setScroll] = useState({ top: 0, height: 600 });
  const box = useRef<HTMLDivElement>(null);
  /** Has the keyboard focus for the cells: takes typing, copying and pasting. */
  const sink = useRef<HTMLTextAreaElement>(null);

  // ----- the cards
  const load = useCallback(async () => {
    if (!type) return;
    const data = await studioApi.grid(type, query);
    return { type, data };
  }, [type, query]);
  useEffect(() => {
    let stale = false;
    load().then(
      (g) => !stale && g && (setGrid(g), setError(null)),
      (e) => !stale && setError(errorMessage(e)),
    );
    return () => {
      stale = true;
    };
  }, [load, version]);
  useEffect(() => setLook(readLook(localStorage.getItem(lookKey))), [lookKey]);
  const shown = grid?.type === type ? grid.data : null;
  const rows = useMemo(() => shown?.rows ?? [], [shown]);
  const columns = useMemo(() => (shown ? visible(shown.columns, look) : []), [shown, look]);
  const saveLook = (l: ColumnLook) => {
    setLook(l);
    localStorage.setItem(lookKey, JSON.stringify(l));
  };
  // A search or another type may leave the selection outside the table.
  useEffect(() => {
    const clamp = (s: Spot): Spot => ({ row: Math.max(0, Math.min(s.row, rows.length - 1)), col: Math.max(0, Math.min(s.col, columns.length - 1)) });
    setAnchor(clamp);
    setFocus(clamp);
    setEditing(null);
  }, [rows, columns]);

  // ----- changed cells
  const { edits } = draft;
  useUnsaved(Object.keys(edits).length > 0);
  const latest = useRef(draft);
  latest.current = draft;
  const keep = useCallback(
    (d: Draft) => {
      latest.current = d;
      keepDraft(projectId, d);
      setDraft(d);
    },
    [projectId],
  );
  const put = (changes: Put[]) => {
    if (readOnly || changes.length === 0) return;
    const d = latest.current;
    const next = withCells(d.edits, changes);
    if (JSON.stringify(next) === JSON.stringify(d.edits)) return;
    setMessage(null);
    keep({ edits: next, undo: [...d.undo, d.edits].slice(-MAX_UNDO), redo: [], names: { ...d.names, ...Object.fromEntries(changes.map((c) => [c.row.id, savedText(c.row, NAME)])) } });
  };
  const step = (from: "undo" | "redo") => {
    const d = latest.current;
    const to = d[from][d[from].length - 1];
    if (!to || readOnly) return;
    const other = from === "undo" ? "redo" : "undo";
    keep({ ...d, edits: to, [from]: d[from].slice(0, -1), [other]: [...d[other], d.edits] });
  };
  // The core says which cells can not be saved, shortly after a change.
  useEffect(() => {
    if (Object.keys(edits).length === 0) {
      setProblems([]);
      return;
    }
    let stale = false;
    const t = setTimeout(() => {
      studioApi.saveGrid(edits, false).then(
        (r) => !stale && setProblems(r.problems),
        (e) => !stale && setError(errorMessage(e)),
      );
    }, 350);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  }, [edits, shown]);
  const problemAt = useMemo(() => {
    const m = new Map<string, string>();
    for (const p of problems) {
      const k = `${p.id}|${p.column ?? NAME}`;
      m.set(k, m.has(k) ? `${m.get(k)}; ${p.message}` : p.message);
    }
    return m;
  }, [problems]);
  const badCards = new Set(problems.map((p) => p.id).filter((id) => edits[id]));

  // Another window may have changed the cards.
  const reload = useCallback(() => void load().then((g) => g && setGrid(g), (e) => setError(errorMessage(e))), [load]);
  useEffect(() => onOtherWindow((c) => c === "data" && reload()), [reload]);

  const save = async () => {
    const sent = edits;
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      const r = await studioApi.saveGrid(sent, true);
      const left = afterSave(latest.current.edits, sent, r.fine);
      keep({ edits: left, undo: [], redo: [], names: latest.current.names });
      setProblems(r.problems);
      const waiting = new Set(r.problems.map((p) => p.id)).size;
      setMessage(`Saved ${things(r.fine.length, "card")}.${waiting ? ` ${things(waiting, "card")} with a red cell ${waiting === 1 ? "was" : "were"} not saved.` : ""}`);
      if (r.fine.length) onSaved();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  // ----- moving around
  const block = blockOf(anchor, focus);
  const reveal = (s: Spot) => {
    const el = box.current;
    if (!el) return;
    const top = s.row * ROW;
    const view = el.clientHeight - ROW * 2;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top > el.scrollTop + view && view > 0) el.scrollTop = top - view;
    const cell = el.querySelector<HTMLElement>(`[data-head="${s.col}"]`);
    const first = el.querySelector<HTMLElement>('[data-head="0"]');
    if (!cell || !first || s.col === 0) return;
    const hiddenLeft = first.offsetLeft + first.offsetWidth;
    if (cell.offsetLeft - el.scrollLeft < hiddenLeft) el.scrollLeft = cell.offsetLeft - hiddenLeft;
    else if (cell.offsetLeft + cell.offsetWidth > el.scrollLeft + el.clientWidth) el.scrollLeft = cell.offsetLeft + cell.offsetWidth - el.clientWidth;
  };
  const go = (s: Spot, extend = false) => {
    const at = { row: Math.max(0, Math.min(s.row, rows.length - 1)), col: Math.max(0, Math.min(s.col, columns.length - 1)) };
    setFocus(at);
    if (!extend) setAnchor(at);
    reveal(at);
  };
  const takeKeys = () => sink.current?.focus({ preventScroll: true });
  const begin = (at: Spot, text?: string) => {
    const row = rows[at.row];
    const col = columns[at.col];
    if (!row || !col) return;
    if (!col.editable) {
      onOpen(row.id);
      return;
    }
    if (readOnly) return;
    setAnchor(at);
    setFocus(at);
    setEditing({ ...at, text: text ?? textAt(edits, row, col.id), fresh: text !== undefined });
  };
  /** Ends typing in a cell and moves on. */
  const finish = (move: Spot | null, keepText = true) => {
    if (!editing) return;
    const { row, col, text } = editing;
    setEditing(null);
    if (keepText && rows[row] && columns[col]) put([{ row: rows[row], col: columns[col].id, text: text.trim() }]);
    if (move) go({ row: row + move.row, col: col + move.col });
    takeKeys();
  };

  const selectedText = () => toClipboard(rows.slice(block.top, block.bottom + 1).map((r) => columns.slice(block.left, block.right + 1).map((c) => textAt(edits, r, c.id))));
  const clear = () => put(rows.slice(block.top, block.bottom + 1).flatMap((row) => columns.slice(block.left, block.right + 1).filter((c) => c.editable).map((c) => ({ row, col: c.id, text: "" }))));
  const fill = () => {
    if (block.bottom === block.top) return;
    put(fillDown(edits, { ...block, bottom: block.top }, block.bottom, rows, columns));
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    const ctrl = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    const page = Math.max(1, Math.floor(scroll.height / ROW) - 2);
    const moves: Record<string, Spot> = { ArrowUp: { row: -1, col: 0 }, ArrowDown: { row: 1, col: 0 }, ArrowLeft: { row: 0, col: -1 }, ArrowRight: { row: 0, col: 1 }, PageUp: { row: -page, col: 0 }, PageDown: { row: page, col: 0 } };
    if (e.nativeEvent.isComposing) return;
    if (moves[e.key]) {
      e.preventDefault();
      const far = ctrl ? 1e9 : 1;
      go({ row: focus.row + moves[e.key].row * far, col: focus.col + moves[e.key].col * far }, e.shiftKey);
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      const end = e.key === "End";
      go({ row: ctrl ? (end ? rows.length - 1 : 0) : focus.row, col: end ? columns.length - 1 : 0 }, e.shiftKey);
    } else if (e.key === "Tab") {
      // Past the first or last cell of a row, Tab leaves the table as usual.
      const col = focus.col + (e.shiftKey ? -1 : 1);
      if (col < 0 || col >= columns.length) return;
      e.preventDefault();
      go({ row: focus.row, col });
    } else if (e.key === "Enter" || e.key === "F2") {
      e.preventDefault();
      begin(focus);
    } else if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      clear();
    } else if (ctrl && k === "a") {
      e.preventDefault();
      setAnchor({ row: 0, col: 0 });
      setFocus({ row: rows.length - 1, col: columns.length - 1 });
    } else if (ctrl && k === "d") {
      e.preventDefault();
      fill();
    } else if (ctrl && k === "s") {
      e.preventDefault();
      if (!busy && !readOnly && Object.keys(edits).length) void save();
    } else if (ctrl && (k === "z" || k === "y")) {
      e.preventDefault();
      e.stopPropagation();
      step(k === "y" || e.shiftKey ? "redo" : "undo");
    } else if (ctrl && (k === "c" || k === "x") && sink.current) {
      // Selected text in the box is what every browser copies.
      const el = sink.current;
      el.value = selectedText();
      el.select();
      setTimeout(() => (el.value = ""), 0);
      if (k === "x") setTimeout(clear, 0);
    }
  };
  const onPaste = (e: React.ClipboardEvent) => {
    e.preventDefault();
    if (readOnly || rows.length === 0) return;
    const r = pasteAt(fromClipboard(e.clipboardData.getData("text/plain")), block, rows, columns);
    put(r.changes);
    setAnchor({ row: r.block.top, col: r.block.left });
    setFocus({ row: r.block.bottom, col: r.block.right });
    const left = [r.outside ? `${things(r.outside, "cell")} did not fit in the table` : "", r.locked ? `${things(r.locked, "cell")} can only be changed in the card editor` : ""].filter(Boolean);
    if (left.length) setMessage(`Pasted, but ${left.join(" and ")}.`);
  };

  // ----- the mouse
  const spotOf = (t: EventTarget | null): Spot | null => {
    const td = (t as Element | null)?.closest?.("[data-cell]");
    if (!td) return null;
    const [row, col] = td.getAttribute("data-cell")!.split(":").map(Number);
    return { row, col };
  };
  /** Follows the pointer until it is let go. */
  const follow = (move: (at: Spot, e: PointerEvent) => void, end: () => void) => {
    const onMove = (e: PointerEvent) => {
      const at = spotOf(document.elementFromPoint?.(e.clientX, e.clientY) ?? null);
      if (at) move(at, e);
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      end();
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  };
  const onCellDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || (e.target as Element).closest("input, textarea, button")) return;
    const at = spotOf(e.target);
    if (!at) return;
    e.preventDefault();
    if (editing) finish(null);
    setFocus(at);
    if (!e.shiftKey) setAnchor(at);
    takeKeys();
    follow((to) => setFocus(to), () => undefined);
  };
  const onFillDown = (e: React.PointerEvent) => {
    e.preventDefault();
    e.stopPropagation();
    let to = block.bottom;
    follow(
      (at) => {
        to = Math.max(block.bottom, at.row);
        setFillTo(to);
      },
      () => {
        setFillTo(null);
        if (to > block.bottom) {
          put(fillDown(edits, block, to, rows, columns));
          setAnchor({ row: block.top, col: block.left });
          setFocus({ row: to, col: block.right });
        }
        takeKeys();
      },
    );
  };
  const onHeadDown = (e: React.PointerEvent, col: number) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const from = e.clientX;
    const c = columns[col];
    if ((e.target as Element).closest(".sheet-grip")) {
      const width = widthOf(c, look);
      let next = look;
      const onMove = (ev: PointerEvent) => {
        next = { ...look, widths: { ...look.widths, [c.id]: Math.round(Math.max(48, Math.min(1000, width + ev.clientX - from))) } };
        setLook(next);
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", () => (window.removeEventListener("pointermove", onMove), saveLook(next)), { once: true });
      return;
    }
    // A click takes the whole column; dragging moves it.
    const onUp = (ev: PointerEvent) => {
      const over = document.elementFromPoint?.(ev.clientX, ev.clientY)?.closest("[data-head]")?.getAttribute("data-head");
      if (Math.abs(ev.clientX - from) > 6) {
        if (over != null && shown) saveLook(moveColumn(shown.columns, look, c.id, columns[Number(over)].id));
        return;
      }
      setAnchor({ row: 0, col: ev.shiftKey ? anchor.col : col });
      setFocus({ row: rows.length - 1, col });
      takeKeys();
    };
    window.addEventListener("pointerup", onUp, { once: true });
  };

  // ----- drawing
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const measure = () => el.clientHeight && setScroll((s) => ({ ...s, height: el.clientHeight }));
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [shown]);
  // Never past the end: with fewer rows than before, the table would keep the
  // height it was scrolled to and show nothing.
  const inView = Math.ceil(scroll.height / ROW);
  const topRow = Math.max(0, Math.min(Math.floor(scroll.top / ROW), rows.length - inView));
  const firstRow = Math.max(0, topRow - SPARE);
  const lastRow = Math.min(rows.length, topRow + inView + SPARE + 1);
  const changed = Object.keys(edits).length;
  const hidden = changedOutside(edits, shown);
  const active = rows[focus.row] && columns[focus.col] ? problemAt.get(`${rows[focus.row].id}|${columns[focus.col].id}`) : undefined;

  if (snap.cardTypes.length === 0) return <p className="muted">Make a card type in Game setup first.</p>;
  return (
    <div className="stack sheet">
      <div className="row wrap">
        <label>
          Card type
          <select
            value={type}
            disabled={!!typeId}
            title={typeId ? "Set by the Card type filter above" : undefined}
            onChange={(e) => {
              setOwnType(e.target.value);
              localStorage.setItem(typeKey, e.target.value);
            }}
          >
            {snap.cardTypes.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
        <button type="button" aria-expanded={columnsOpen} onClick={() => setColumnsOpen(!columnsOpen)} disabled={!shown}>
          Columns{look.hidden.length ? ` (${look.hidden.length} hidden)` : ""}
        </button>
        <button type="button" onClick={fill} disabled={readOnly || block.bottom === block.top} title="Copy the top row of the selection to the rows below it (Ctrl+D)">
          Fill down
        </button>
        <button type="button" onClick={() => step("undo")} disabled={readOnly || draft.undo.length === 0} title="Undo a change to the table (Ctrl+Z)">
          Undo
        </button>
        <button type="button" onClick={() => step("redo")} disabled={readOnly || draft.redo.length === 0} title="Do it again (Ctrl+Y)">
          Redo
        </button>
        <span className="spacer" />
        {changed > 0 && (
          <span className="small" role="status">
            {things(countCells(edits), "changed cell")} on {things(changed, "card")}
            {badCards.size > 0 && <span className="danger-text">, {things(badCards.size, "card")} with a problem</span>}
          </span>
        )}
        <button type="button" onClick={() => setDiscarding(true)} disabled={busy || changed === 0}>
          Discard…
        </button>
        <button type="button" className="primary" onClick={() => void save()} disabled={readOnly || busy || changed === 0 || badCards.size === changed} title="Save the changed cards (Ctrl+S)">
          Save changes
        </button>
      </div>
      {error && <Notice kind="error" onDismiss={() => setError(null)}>{error}</Notice>}
      {message && <Notice kind="success" onDismiss={() => setMessage(null)}>{message}</Notice>}
      {hidden.length > 0 && (
        <p className="muted small">
          {things(hidden.length, "changed card")} {hidden.length === 1 ? "is" : "are"} not in this table because of its type or the filters: {hidden.slice(0, 5).map((id) => draft.names[id] ?? "a card").join(", ")}
          {hidden.length > 5 && "…"}. Saving includes {hidden.length === 1 ? "it" : "them"}.
        </p>
      )}
      {columnsOpen && shown && <ColumnPicker columns={shown.columns} look={look} onChange={saveLook} />}
      {!shown ? (
        !error && <p className="muted">Loading…</p>
      ) : rows.length === 0 ? (
        <p className="muted">No {snap.cardTypes.find((t) => t.id === type)?.name} cards match.</p>
      ) : (
        <>
          <div className="sheet-box" ref={box} onScroll={(e) => setScroll({ top: e.currentTarget.scrollTop, height: e.currentTarget.clientHeight || 600 })}>
            <table role="grid" aria-label="Cards as a table" aria-rowcount={rows.length + 1} aria-colcount={columns.length} style={{ width: 48 + columns.reduce((n, c) => n + widthOf(c, look), 0) }}>
              <colgroup>
                <col style={{ width: 48 }} />
                {columns.map((c) => (
                  <col key={c.id} style={{ width: widthOf(c, look) }} />
                ))}
              </colgroup>
              <thead>
                <tr>
                  <th className="sheet-number" aria-label="Row" />
                  {columns.map((c, i) => (
                    <th key={c.id} scope="col" data-head={i} title={hint(c) || undefined} className={i === 0 ? "sheet-first" : undefined} onPointerDown={(e) => onHeadDown(e, i)}>
                      {c.label}
                      {c.required && <span aria-label="required"> *</span>}
                      <span className="sheet-grip" aria-hidden />
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody onPointerDown={onCellDown} onDoubleClick={(e) => (spotOf(e.target) && !editing ? begin(spotOf(e.target)!) : undefined)}>
                {firstRow > 0 && <tr style={{ height: firstRow * ROW }} aria-hidden />}
                {rows.slice(firstRow, lastRow).map((r, n) => {
                  const i = firstRow + n;
                  return (
                    <tr key={r.id} aria-rowindex={i + 2} className={badCards.has(r.id) ? "bad" : undefined}>
                      <th
                        scope="row"
                        className="sheet-number"
                        onClick={() => {
                          setAnchor({ row: i, col: 0 });
                          setFocus({ row: i, col: columns.length - 1 });
                          takeKeys();
                        }}
                      >
                        {i + 1}
                      </th>
                      {columns.map((c, j) => {
                        const text = textAt(edits, r, c.id);
                        const problem = problemAt.get(`${r.id}|${c.id}`);
                        const isActive = focus.row === i && focus.col === j;
                        const filling = fillTo !== null && i > block.bottom && i <= fillTo && j >= block.left && j <= block.right;
                        const cls = [j === 0 ? "sheet-first" : "", inside(block, i, j) ? "picked" : "", isActive ? "active" : "", edits[r.id]?.[c.id] ? "changed" : "", problem ? "bad" : "", filling ? "filling" : "", c.kind === "number" ? "number" : ""].filter(Boolean).join(" ");
                        const typing = editing?.row === i && editing.col === j;
                        return (
                          <td key={c.id} id={`sheet-${i}-${j}`} role="gridcell" data-cell={`${i}:${j}`} aria-selected={inside(block, i, j)} aria-invalid={!!problem || undefined} className={cls || undefined} title={problem ?? (text.length > 20 ? text : undefined)}>
                            {typing ? (
                              <CellInput column={c} text={editing.text} fresh={editing.fresh} label={`${c.label} of ${savedText(r, NAME)}`} onText={(t) => setEditing({ ...editing, text: t })} onDone={finish} />
                            ) : c.editable ? (
                              text
                            ) : (
                              <button type="button" className="link" tabIndex={-1} title={`Open ${savedText(r, NAME)} to change this`} onClick={() => onOpen(r.id)}>
                                {r.images[c.id] && <img src={assetUrl(r.images[c.id])} alt="" />}
                                {text || "Add…"}
                              </button>
                            )}
                            {!typing && !readOnly && i === block.bottom && j === block.right && <span className="sheet-fill" title="Drag down to fill" onPointerDown={onFillDown} />}
                          </td>
                        );
                      })}
                    </tr>
                  );
                })}
                {lastRow < rows.length && <tr style={{ height: (rows.length - lastRow) * ROW }} aria-hidden />}
              </tbody>
            </table>
            <textarea
              ref={sink}
              className="sheet-sink"
              aria-label="Selected cell"
              aria-activedescendant={`sheet-${focus.row}-${focus.col}`}
              autoComplete="off"
              spellCheck={false}
              onKeyDown={onKeyDown}
              onPaste={onPaste}
              onCopy={(e) => {
                e.clipboardData.setData("text/plain", selectedText());
                e.preventDefault();
              }}
              onInput={(e) => {
                const t = e.currentTarget.value;
                e.currentTarget.value = "";
                if (t && columns[focus.col]?.editable) begin(focus, t);
              }}
            />
          </div>
          <p className="muted small sheet-foot">
            {active ? <span className="danger-text">{active}</span> : `${things(rows.length, "card")}. ${hint(columns[focus.col] ?? columns[0]) || "Type to replace a cell, Enter to change it. Copy and paste work with Excel and Google Sheets."}`}
          </p>
        </>
      )}
      {discarding && (
        <ConfirmDialog
          title="Discard the changes?"
          message={
            <p>
              {things(countCells(edits), "changed cell")} on {things(changed, "card")} {countCells(edits) === 1 ? "goes" : "go"} back to what is saved.
            </p>
          }
          confirmLabel="Discard"
          danger
          onCancel={() => setDiscarding(false)}
          onConfirm={() => {
            setDiscarding(false);
            setEditing(null);
            keep({ edits: {} as GridEdits, undo: [], redo: [], names: {} });
          }}
        />
      )}
    </div>
  );
}

/** Typing in one cell. Enter goes down, Tab goes right, Esc gives up. */
function CellInput({ column, text, fresh, label, onText, onDone }: { column: GridColumn; text: string; fresh: boolean; label: string; onText: (t: string) => void; onDone: (move: Spot | null, keep?: boolean) => void }) {
  const long = column.kind === "longText";
  const ref = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  const done = useRef(false);
  useEffect(() => {
    const el = ref.current;
    el?.focus();
    // A cell that was opened, not typed over, is ready to be replaced or changed.
    if (!fresh) el?.select();
    else el?.setSelectionRange(text.length, text.length);
  }, []);
  const end = (move: Spot | null, keep = true) => {
    if (done.current) return;
    done.current = true;
    onDone(move, keep);
  };
  const list = column.options.length > 0 && !(column.many && text.includes(";")) ? `options-${column.id}` : undefined;
  const common = {
    ref,
    value: text,
    "aria-label": label,
    onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => onText(e.target.value),
    onBlur: () => end(null),
    onKeyDown: (e: React.KeyboardEvent) => {
      e.stopPropagation();
      if (e.nativeEvent.isComposing) return;
      if (e.key === "Escape") {
        e.preventDefault();
        end(null, false);
      } else if (e.key === "Enter" && !(long && (e.shiftKey || e.altKey))) {
        e.preventDefault();
        end({ row: 1, col: 0 });
      } else if (e.key === "Tab") {
        e.preventDefault();
        end({ row: 0, col: e.shiftKey ? -1 : 1 });
      }
    },
  };
  if (long) return <textarea {...common} rows={5} />;
  return (
    <>
      <input {...common} list={list} />
      {list && (
        <datalist id={list}>
          {column.options.map((o) => (
            <option key={o} value={o} />
          ))}
        </datalist>
      )}
    </>
  );
}

function ColumnPicker({ columns, look, onChange }: { columns: GridColumn[]; look: ColumnLook; onChange: (l: ColumnLook) => void }) {
  const list = ordered(columns, look).filter((c) => c.id !== NAME);
  return (
    <div className="panel sheet-columns" role="group" aria-label="Columns">
      <p className="muted small">Pick the columns to show and their order. You can also drag a heading to move it, or its right edge to make it wider.</p>
      <ul className="plain-list">
        {list.map((c, i) => (
          <li key={c.id} className="row">
            <label className="check grow">
              <input type="checkbox" checked={!look.hidden.includes(c.id)} onChange={(e) => onChange({ ...look, hidden: e.target.checked ? look.hidden.filter((x) => x !== c.id) : [...look.hidden, c.id] })} /> {c.label}
            </label>
            <button type="button" aria-label={`Move ${c.label} left`} disabled={i === 0} onClick={() => onChange(moveColumn(columns, look, c.id, list[i - 1].id))}>
              ↑
            </button>
            <button type="button" aria-label={`Move ${c.label} right`} disabled={i === list.length - 1} onClick={() => onChange(moveColumn(columns, look, c.id, list[i + 1].id))}>
              ↓
            </button>
          </li>
        ))}
      </ul>
      <button type="button" className="link" onClick={() => onChange({ order: [], hidden: [], widths: {} })}>
        Show all columns as they were
      </button>
    </div>
  );
}
