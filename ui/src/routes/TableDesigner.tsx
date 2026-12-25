// The table designer: place zones, playmats, pictures, text and shapes on the
// game table, the way the Template Designer lays out cards. The canvas is the
// real table renderer drawing a sample match; handles on top move and resize
// what is selected. Saves `rules.table` (only that part of the rules).
import { applyStyle, StyleContext } from "../render/gameStyle";
import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { Link, Navigate, useSearchParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Asset, Card, GameRules, SetupSnapshot, TableBox, TableLayer, TableLayout, ZoneDisplay, ZoneLayout } from "../api/types";
import { ImageSelect, useAssetsRefresh } from "../components/ImageSelect";
import { Notice, PageHeader } from "../components/ui";
import { ColorInput } from "../setup/controls";
import { TableEditor } from "../setup/TableEditor";
import { PRESETS, clampBox, newLayer, newLayerId, presetLayout, sampleView, snapBox, withTable, type PresetId } from "../table/designModel";
import { SpreadField, ZoneDrawSettings } from "../setup/BattleEditor";
import { TableFontFace, TableSurface, boxStyle, mirrored, themeStyle, type TableCtx } from "../table/TableRenderer";
import { useApp } from "../state/AppContext";
import { useUnsaved } from "../studio/unsaved";

const HISTORY = 100;

type Selection = { type: "zone"; id: string; far?: boolean } | { type: "layer"; id: string } | { type: "info" } | null;

const DISPLAY_LABELS: Record<ZoneDisplay, string> = { auto: "By role", pile: "Pile", row: "Row", fan: "Fan", hand: "Held in a hand" };

export function NumberField({ label, value, onChange, step = 1, min, max }: { label: string; value: number; onChange: (v: number) => void; step?: number; min?: number; max?: number }) {
  return (
    <label className="table-num">
      {label}
      <input type="number" aria-label={label} value={Number.isFinite(value) ? value : 0} step={step} min={min} max={max} onChange={(e) => e.target.value !== "" && onChange(Number(e.target.value))} />
    </label>
  );
}

export function BoxFields({ box, onChange, prefix = "" }: { box: TableBox; onChange: (b: TableBox) => void; prefix?: string }) {
  return (
    <div className="row wrap">
      <NumberField label={`${prefix}Left %`} value={box.x} onChange={(x) => onChange(clampBox({ ...box, x }))} />
      <NumberField label={`${prefix}Top %`} value={box.y} onChange={(y) => onChange(clampBox({ ...box, y }))} />
      <NumberField label={`${prefix}Width %`} value={box.w} onChange={(w) => onChange(clampBox({ ...box, w }))} />
      <NumberField label={`${prefix}Height %`} value={box.h} onChange={(h) => onChange(clampBox({ ...box, h }))} />
    </div>
  );
}

/** Selection outline with a move area and a resize corner. */
function Handle({ box, label, selected, onSelect, onDrag }: { box: TableBox; label: string; selected: boolean; onSelect: (additive: boolean) => void; onDrag: (b: TableBox, done: boolean) => void }) {
  const start = useRef<{ px: number; py: number; box: TableBox; mode: "move" | "size"; w: number; h: number } | null>(null);
  const down = (mode: "move" | "size") => (e: ReactPointerEvent<HTMLDivElement>) => {
    e.stopPropagation();
    e.preventDefault();
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    onSelect(additive);
    // Shift/Ctrl-click only adds to (or takes from) the selection.
    if (additive && mode === "move") return;
    const stage = (e.currentTarget.closest(".table-stage") as HTMLElement | null)?.getBoundingClientRect();
    if (!stage) return;
    start.current = { px: e.clientX, py: e.clientY, box, mode, w: stage.width, h: stage.height };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const move = (e: ReactPointerEvent<HTMLDivElement>) => {
    const s = start.current;
    if (!s) return;
    const dx = ((e.clientX - s.px) / s.w) * 100;
    const dy = ((e.clientY - s.py) / s.h) * 100;
    onDrag(s.mode === "move" ? { ...s.box, x: s.box.x + dx, y: s.box.y + dy } : { ...s.box, w: s.box.w + dx, h: s.box.h + dy }, false);
  };
  const up = (e: ReactPointerEvent<HTMLDivElement>) => {
    const s = start.current;
    if (!s) return;
    start.current = null;
    const dx = ((e.clientX - s.px) / s.w) * 100;
    const dy = ((e.clientY - s.py) / s.h) * 100;
    if (dx === 0 && dy === 0) return;
    onDrag(s.mode === "move" ? { ...s.box, x: s.box.x + dx, y: s.box.y + dy } : { ...s.box, w: s.box.w + dx, h: s.box.h + dy }, true);
  };
  return (
    <div className={`designer-handle${selected ? " selected" : ""}`} style={boxStyle(box)} role="button" aria-label={`Select ${label}`} aria-pressed={selected} tabIndex={0} onPointerDown={down("move")} onPointerMove={move} onPointerUp={up}>
      <span className="designer-handle-label">{label}</span>
      {selected && <div className="designer-resize" aria-label={`Resize ${label}`} onPointerDown={down("size")} onPointerMove={move} onPointerUp={up} />}
    </div>
  );
}

/** The table being designed: the main table, or one of the front end's extra looks. */
function tableOf(rules: GameRules, lookId: string | null): TableLayout {
  if (lookId) return rules.frontEnd?.tableLooks?.find((l) => l.id === lookId)?.table ?? {};
  return rules.table ?? {};
}

function withDesignedTable(rules: GameRules, lookId: string | null, table: TableLayout): GameRules {
  if (!lookId) return withTable(rules, table);
  const looks = rules.frontEnd?.tableLooks ?? [];
  if (!looks.some((l) => l.id === lookId)) throw new Error("This table look no longer exists. Save the front end first, or add the look again.");
  return { ...rules, frontEnd: { ...rules.frontEnd, tableLooks: looks.map((l) => (l.id === lookId ? { ...l, table } : l)) } };
}

export function TableDesigner() {
  const { project } = useApp();
  const [params] = useSearchParams();
  const lookId = params.get("look");
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const [doc, setDoc] = useState<TableLayout>({});
  const [past, setPast] = useState<TableLayout[]>([]);
  const [future, setFuture] = useState<TableLayout[]>([]);
  const [dirty, setDirty] = useState(false);
  useUnsaved(dirty);
  const [sel, setSelOne] = useState<Selection>(null);
  /** More selected pieces (Shift/Ctrl-click): moved and aligned with `sel`. */
  const [extra, setExtra] = useState<Selection[]>([]);
  /** The box being dragged over empty space to select pieces, in % of the stage. */
  const [marquee, setMarquee] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  const setSel = (s: Selection) => {
    setSelOne(s);
    setExtra([]);
  };
  /** Preview the table with this many players (3 or 4: opponents share the far side in seats). */
  const [previewPlayers, setPreviewPlayers] = useState(2);
  const [drag, setDrag] = useState<TableLayout | null>(null);
  const [grid, setGrid] = useState(1);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!project) return;
    void (async () => {
      try {
        const [s, c, a] = await Promise.all([api.getSetup(), api.listCards({}), api.listAssets()]);
        setSnap(s);
        setCards(c);
        setAssets(a);
        setDoc(tableOf(s.rules, lookId));
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
  }, [project, lookId]);

  useEffect(() => {
    if (!dirty) return;
    const h = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", h);
    return () => window.removeEventListener("beforeunload", h);
  }, [dirty]);

  /** Apply a change as one undo step. */
  const commit = useCallback(
    (next: TableLayout) => {
      setPast((p) => [...p.slice(-HISTORY + 1), doc]);
      setFuture([]);
      setDoc(next);
      setDirty(true);
      setStatus(null);
    },
    [doc],
  );
  const undo = useCallback(() => {
    if (!past.length) return;
    setFuture((f) => [doc, ...f]);
    setDoc(past[past.length - 1]);
    setPast((p) => p.slice(0, -1));
    setDirty(true);
  }, [past, doc]);
  const redo = useCallback(() => {
    if (!future.length) return;
    setPast((p) => [...p, doc]);
    setDoc(future[0]);
    setFuture((f) => f.slice(1));
    setDirty(true);
  }, [future, doc]);

  const shown = drag ?? doc;
  const freeShown: TableLayout = { ...shown, mode: "free" };
  const view = useMemo(() => (snap ? sampleView(snap, cards, previewPlayers) : null), [snap, cards, previewPlayers]);
  const images = assets.filter((a) => a.mime.startsWith("image/"));

  const keys = useRef({ undo, redo });
  keys.current = { undo, redo };
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || (e.target as HTMLElement)?.closest?.("input, textarea, select")) return;
      if (e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) keys.current.redo();
        else keys.current.undo();
      } else if (e.key.toLowerCase() === "y") {
        e.preventDefault();
        keys.current.redo();
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !view) return <p className="muted">{error ?? "Loading…"}</p>;

  const zones = snap.rules.zones;
  const zoneLayout = (id: string): ZoneLayout => doc.zones?.[id] ?? {};
  const setZone = (id: string, patch: Partial<ZoneLayout>, base = doc) => ({ ...base, zones: { ...(base.zones ?? {}), [id]: { ...(base.zones?.[id] ?? {}), ...patch } } });
  const setLayer = (id: string, patch: Partial<TableLayer>, base = doc): TableLayout => ({ ...base, layers: (base.layers ?? []).map((l) => (l.id === id ? ({ ...l, ...patch } as TableLayer) : l)) });
  const layers = doc.layers ?? [];

  /** The box being edited for a selection, and how to write it back. */
  const boxOf = (s: Selection, d: TableLayout): TableBox | null => {
    if (!s) return null;
    if (s.type === "info") return d.playerInfo ?? null;
    if (s.type === "layer") return d.layers?.find((l) => l.id === s.id)?.box ?? null;
    const zl = d.zones?.[s.id];
    if (s.far) return zl?.opponentBox ?? (zl?.box ? mirrored(zl.box) : null);
    return zl?.box ?? null;
  };
  const writeBox = (s: Selection, b: TableBox, base: TableLayout): TableLayout => {
    if (!s) return base;
    if (s.type === "info") return { ...base, playerInfo: b };
    if (s.type === "layer") return setLayer(s.id, { box: b }, base);
    return setZone(s.id, s.far ? { opponentBox: b } : { box: b }, base);
  };
  const same = (a: Selection, b: Selection) => JSON.stringify(a) === JSON.stringify(b);
  const selection = (sel ? [sel, ...extra] : []) as NonNullable<Selection>[];
  /** Shift/Ctrl-click: add a piece to the selection, or take it out. */
  const pick = (s: NonNullable<Selection>, additive: boolean) => {
    // Pressing a piece that is already selected keeps the selection (to drag them all).
    if (!additive && sel && (same(sel, s) || extra.some((x) => same(x, s)))) return;
    if (!additive || !sel) return setSel(s);
    if (same(sel, s)) {
      const [first, ...rest] = extra;
      setSelOne(first ?? null);
      setExtra(rest);
    } else if (extra.some((x) => same(x, s))) setExtra(extra.filter((x) => !same(x, s)));
    else setExtra([...extra, s]);
  };
  const isSelected = (s: NonNullable<Selection>) => selection.some((x) => same(x, s));
  const dragTo = (s: Selection) => (b: TableBox, done: boolean) => {
    const old = boxOf(s, doc);
    const snapped = snapBox(b, grid);
    let next = writeBox(s, snapped, doc);
    // Moving one of several selected pieces moves them all.
    const moving = old && b.w === old.w && b.h === old.h;
    if (moving && isSelected(s as NonNullable<Selection>) && selection.length > 1) {
      // They stop together at the table's edge, keeping their arrangement.
      const all = selection.map((o) => [o, boxOf(o, doc)] as const).filter((x): x is readonly [NonNullable<Selection>, TableBox] => !!x[1]);
      const within = (d: number, lo: number, hi: number) => Math.min(100 - hi, Math.max(-lo, d));
      const dx = within(snapped.x - old.x, Math.min(...all.map(([, o]) => o.x)), Math.max(...all.map(([, o]) => o.x + o.w)));
      const dy = within(snapped.y - old.y, Math.min(...all.map(([, o]) => o.y)), Math.max(...all.map(([, o]) => o.y + o.h)));
      for (const [o, ob] of all) next = writeBox(o, clampBox({ ...ob, x: ob.x + dx, y: ob.y + dy }), next);
    }
    if (done) {
      setDrag(null);
      commit(next);
    } else setDrag(next);
  };
  /** Line up every selected piece with the selection's edge or middle. */
  const align = (how: "left" | "right" | "top" | "bottom" | "hcenter" | "vcenter") => {
    const boxes = selection.map((o) => [o, boxOf(o, doc)] as const).filter((x): x is readonly [NonNullable<Selection>, TableBox] => !!x[1]);
    if (boxes.length < 2) return;
    const minX = Math.min(...boxes.map(([, b]) => b.x));
    const maxX = Math.max(...boxes.map(([, b]) => b.x + b.w));
    const minY = Math.min(...boxes.map(([, b]) => b.y));
    const maxY = Math.max(...boxes.map(([, b]) => b.y + b.h));
    let next = doc;
    for (const [o, b] of boxes) {
      const nb = { ...b };
      if (how === "left") nb.x = minX;
      if (how === "right") nb.x = maxX - b.w;
      if (how === "top") nb.y = minY;
      if (how === "bottom") nb.y = maxY - b.h;
      if (how === "hcenter") nb.x = (minX + maxX) / 2 - b.w / 2;
      if (how === "vcenter") nb.y = (minY + maxY) / 2 - b.h / 2;
      next = writeBox(o, clampBox(nb), next);
    }
    commit(next);
  };
  /** Copies of the selected layers, a little lower and to the right. */
  const duplicateLayers = () => {
    let next = doc;
    const made: NonNullable<Selection>[] = [];
    for (const o of selection) {
      if (o.type !== "layer") continue;
      const l = next.layers?.find((x) => x.id === o.id);
      if (!l) continue;
      const copy = { ...l, id: newLayerId(next, l.id), name: `${l.name || l.id} copy`, box: clampBox({ ...l.box, x: l.box.x + 2, y: l.box.y + 2 }) } as TableLayer;
      next = { ...next, layers: [...(next.layers ?? []), copy] };
      made.push({ type: "layer", id: copy.id });
    }
    if (made.length === 0) return;
    commit(next);
    setSelOne(made[0]);
    setExtra(made.slice(1));
  };

  const save = async () => {
    setStatus(null);
    try {
      const latest = await api.getSetup();
      const rules = withDesignedTable(latest.rules, lookId, doc);
      await api.saveRules(rules);
      const s = await api.getSetup();
      setSnap(s);
      setDoc(tableOf(s.rules, lookId));
      setDirty(false);
      setStatus({ kind: "success", text: lookId ? "Table look saved. Players can pick it in the front end's Settings." : "Table saved. Game Studio uses it for the next match view." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    }
  };

  const styledTable = applyStyle(freeShown, snap.rules.style);
  const ctx: TableCtx = {
    snap,
    cards: new Map(cards.map((c) => [c.id, c])),
    view,
    seat: 0,
    selected: null,
    choosing: null,
    onSelect: () => {},
    layout: styledTable,
    hoverZoom: freeShown?.hoverZoom,
    act: () => {},
    dragging: null,
    setDragging: () => {},
  };

  const placedZone = (id: string) => !!doc.zones?.[id]?.box;
  /** Every piece on the stage that can be selected, with its box. */
  const pieces = (): { s: NonNullable<Selection>; box: TableBox }[] => {
    const out: { s: NonNullable<Selection>; box: TableBox }[] = [];
    for (const l of layers) out.push({ s: { type: "layer", id: l.id }, box: l.box });
    for (const z of zones.filter((z) => placedZone(z.id))) {
      const near = { type: "zone" as const, id: z.id };
      const b = boxOf(near, doc);
      if (b) out.push({ s: near, box: b });
      if (!z.shared && doc.opponent === "own") {
        const far = { type: "zone" as const, id: z.id, far: true };
        const fb = boxOf(far, doc);
        if (fb) out.push({ s: far, box: fb });
      }
    }
    if (doc.playerInfo) out.push({ s: { type: "info" }, box: doc.playerInfo });
    return out;
  };
  /** Dragging a box over empty space selects every piece it touches. */
  const boxSelect = (e: ReactPointerEvent<HTMLDivElement>) => {
    const stage = (e.currentTarget.closest(".table-stage") as HTMLElement | null)?.getBoundingClientRect();
    if (!stage || stage.width === 0 || stage.height === 0) return setSel(null);
    const at = (ev: { clientX: number; clientY: number }) => ({ x: ((ev.clientX - stage.left) / stage.width) * 100, y: ((ev.clientY - stage.top) / stage.height) * 100 });
    const from = at(e);
    const add = e.shiftKey || e.ctrlKey || e.metaKey;
    const before = selection;
    setMarquee({ x0: from.x, y0: from.y, x1: from.x, y1: from.y });
    e.currentTarget.setPointerCapture?.(e.pointerId);
    const el = e.currentTarget;
    const onMove = (ev: PointerEvent) => {
      const to = at(ev);
      setMarquee({ x0: from.x, y0: from.y, x1: to.x, y1: to.y });
    };
    const onUp = (ev: PointerEvent) => {
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerup", onUp);
      setMarquee(null);
      const to = at(ev);
      const [x0, x1] = [Math.min(from.x, to.x), Math.max(from.x, to.x)];
      const [y0, y1] = [Math.min(from.y, to.y), Math.max(from.y, to.y)];
      // A click (no real drag) empties the selection, as before.
      if (x1 - x0 < 0.5 && y1 - y0 < 0.5) {
        if (!add) setSel(null);
        return;
      }
      const hit = pieces()
        .filter(({ box: b }) => b.x < x1 && b.x + b.w > x0 && b.y < y1 && b.y + b.h > y0)
        .map((p) => p.s);
      const all = add ? [...before, ...hit.filter((h) => !before.some((b) => same(b, h)))] : hit;
      setSelOne(all[0] ?? null);
      setExtra(all.slice(1));
    };
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerup", onUp);
  };
  const handles = (
    <div className="designer-overlay" onPointerDown={boxSelect}>
      {marquee && (
        <div
          className="designer-marquee"
          aria-hidden
          style={{ left: `${Math.min(marquee.x0, marquee.x1)}%`, top: `${Math.min(marquee.y0, marquee.y1)}%`, width: `${Math.abs(marquee.x1 - marquee.x0)}%`, height: `${Math.abs(marquee.y1 - marquee.y0)}%` }}
        />
      )}
      {layers.map((l) => (
        <Handle key={l.id} box={shown.layers?.find((x) => x.id === l.id)?.box ?? l.box} label={l.name || l.id} selected={isSelected({ type: "layer", id: l.id })} onSelect={(add) => pick({ type: "layer", id: l.id }, add)} onDrag={dragTo({ type: "layer", id: l.id })} />
      ))}
      {zones
        .filter((z) => placedZone(z.id))
        .flatMap((z) => {
          const near = { type: "zone" as const, id: z.id };
          const out = [<Handle key={z.id} box={boxOf(near, shown)!} label={z.shared ? z.name : `${z.name} (yours)`} selected={isSelected(near)} onSelect={(add) => pick(near, add)} onDrag={dragTo(near)} />];
          if (!z.shared && doc.opponent === "own") {
            const far = { type: "zone" as const, id: z.id, far: true };
            out.push(<Handle key={`${z.id}-far`} box={boxOf(far, shown)!} label={`${z.name} (opponent)`} selected={isSelected(far)} onSelect={(add) => pick(far, add)} onDrag={dragTo(far)} />);
          }
          return out;
        })}
      {shown.playerInfo && <Handle box={shown.playerInfo} label="Player info" selected={isSelected({ type: "info" })} onSelect={(add) => pick({ type: "info" }, add)} onDrag={dragTo({ type: "info" })} />}
    </div>
  );

  const selectedLayer = sel?.type === "layer" ? layers.find((l) => l.id === sel.id) : undefined;
  const selectedZone = sel?.type === "zone" ? zones.find((z) => z.id === sel.id) : undefined;
  const moveLayer = (id: string, by: number) => {
    const i = layers.findIndex((l) => l.id === id);
    const j = i + by;
    if (i < 0 || j < 0 || j >= layers.length) return;
    const next = [...layers];
    [next[i], next[j]] = [next[j], next[i]];
    commit({ ...doc, layers: next });
  };

  let properties;
  if (selection.length > 1) {
    properties = (
      <div className="stack" aria-label="Selected pieces" role="group">
        <h3>{selection.length} pieces selected</h3>
        <p className="muted small">Drag any of them to move them together. Shift-click or Ctrl-click a piece to add it or take it out.</p>
        <div className="row wrap" role="group" aria-label="Align">
          <button type="button" onClick={() => align("left")}>Align left</button>
          <button type="button" onClick={() => align("hcenter")}>Center across</button>
          <button type="button" onClick={() => align("right")}>Align right</button>
          <button type="button" onClick={() => align("top")}>Align top</button>
          <button type="button" onClick={() => align("vcenter")}>Center up and down</button>
          <button type="button" onClick={() => align("bottom")}>Align bottom</button>
        </div>
        {selection.some((o) => o.type === "layer") && (
          <button type="button" onClick={duplicateLayers}>
            Duplicate selected layers
          </button>
        )}
        <button type="button" onClick={() => setSel(null)}>
          Clear selection
        </button>
      </div>
    );
  } else if (selectedZone) {
    const zl = zoneLayout(selectedZone.id);
    const f = zl.frame ?? {};
    const setF = (patch: Partial<NonNullable<ZoneLayout["frame"]>>) => commit(setZone(selectedZone.id, { frame: { ...f, ...patch } }));
    properties = (
      <div className="stack" aria-label="Zone properties" role="group">
        <h3>{selectedZone.name}{sel?.type === "zone" && sel.far ? " (opponent's side)" : ""}</h3>
        {zl.box && (
          <BoxFields box={boxOf(sel, doc)!} onChange={(b) => commit(writeBox(sel, b, doc))} />
        )}
        <label>
          Cards shown as
          <select aria-label="Cards shown as" value={zl.display ?? "auto"} onChange={(e) => commit(setZone(selectedZone.id, { display: e.target.value as ZoneDisplay }))}>
            {Object.entries(DISPLAY_LABELS).map(([k, l]) => (
              <option key={k} value={k}>
                {l}
              </option>
            ))}
          </select>
        </label>
        {zl.display === "hand" && <SpreadField name={selectedZone.name} zl={zl} onChange={(spread) => commit(setZone(selectedZone.id, { spread }))} />}
        {selectedZone.role !== "hand" && (
          <div role="group" aria-label="Cards drawn from here">
            <span className="small">Cards drawn from here</span>
            <ZoneDrawSettings name={selectedZone.name} zl={zl} snap={snap} onChange={(patch) => commit(setZone(selectedZone.id, patch))} />
          </div>
        )}
        <NumberField label="Card height (% of table)" value={zl.cardSize ?? 16} min={2} max={60} onChange={(v) => commit(setZone(selectedZone.id, { cardSize: Math.min(60, Math.max(2, v)) }))} />
        <label>
          Label on the table
          <input aria-label="Label on the table" placeholder={selectedZone.name} maxLength={60} value={zl.label ?? ""} onChange={(e) => commit(setZone(selectedZone.id, { label: e.target.value }))} />
        </label>
        <div className="row wrap">
          <ColorInput label="Frame fill" value={f.fill ?? ""} onChange={(fill) => setF({ fill })} />
          <ColorInput label="Frame outline" value={f.border ?? ""} onChange={(border) => setF({ border })} />
        </div>
        <div className="row wrap">
          <NumberField label="Corner rounding (px)" value={f.radius ?? 8} min={0} max={200} onChange={(radius) => setF({ radius: Math.min(200, Math.max(0, radius)) })} />
          <NumberField label="Frame opacity" value={f.opacity ?? 1} step={0.1} min={0} max={1} onChange={(opacity) => setF({ opacity: Math.min(1, Math.max(0, opacity)) })} />
        </div>
        <label className="check">
          <input type="checkbox" checked={!!f.hideLabel} onChange={(e) => setF({ hideLabel: e.target.checked })} />
          Hide the zone's name
        </label>
        <label className="check">
          <input type="checkbox" checked={!!f.hideFrame} onChange={(e) => setF({ hideFrame: e.target.checked })} />
          No frame (cards only)
        </label>
        <label>
          Frame image
          <ImageSelect label="Zone frame image" kind="other" value={f.imageAssetId ?? null} images={images} emptyLabel="None (use the colors)" onChange={(id) => setF({ imageAssetId: id ?? undefined, imageSlice: id ? f.imageSlice : undefined })} />
        </label>
        {f.imageAssetId && (
          <>
            <label className="check">
              <input type="checkbox" checked={f.imageSlice !== undefined} onChange={(e) => setF({ imageSlice: e.target.checked ? 30 : undefined })} />
              Keep the image's edges, stretch only the middle
            </label>
            {f.imageSlice !== undefined && (
              <NumberField label="Edge size (% of the image)" value={f.imageSlice} min={1} max={50} onChange={(v) => setF({ imageSlice: Math.min(50, Math.max(1, v)) })} />
            )}
          </>
        )}
        <button type="button" className="danger" onClick={() => {
          const next = setZone(selectedZone.id, { box: undefined, opponentBox: undefined });
          commit(next);
          setSel(null);
        }}>
          Take off the table
        </button>
      </div>
    );
  } else if (selectedLayer) {
    const l = selectedLayer;
    const set = (patch: Partial<TableLayer>) => commit(setLayer(l.id, patch));
    properties = (
      <div className="stack" aria-label="Layer properties" role="group">
        <label>
          Name
          <input aria-label="Layer name" value={l.name ?? ""} maxLength={60} onChange={(e) => set({ name: e.target.value })} />
        </label>
        {l.kind === "image" && (
          <label>
            Image
            <ImageSelect label="Layer image" kind="backgrounds" value={l.assetId || null} images={images} emptyLabel="Choose an image" optionLabel={(a) => `${a.originalFilename} (${a.kind})`} onChange={(id) => set({ assetId: id ?? "" } as Partial<TableLayer>)} />
          </label>
        )}
        {l.kind === "text" && (
          <>
            <label>
              Text
              <textarea aria-label="Layer text" rows={2} maxLength={500} value={l.text} onChange={(e) => set({ text: e.target.value } as Partial<TableLayer>)} />
            </label>
            <div className="row wrap">
              <NumberField label="Text size (% of table)" value={l.size ?? 4} step={0.5} min={0.5} max={50} onChange={(size) => set({ size: Math.min(50, Math.max(0.5, size)) } as Partial<TableLayer>)} />
              <ColorInput label="Text color" value={l.color ?? ""} onChange={(color) => set({ color } as Partial<TableLayer>)} />
            </div>
            <label className="check">
              <input type="checkbox" checked={!!l.bold} onChange={(e) => set({ bold: e.target.checked } as Partial<TableLayer>)} />
              Bold
            </label>
          </>
        )}
        {l.kind === "shape" && (
          <>
            <label>
              Shape
              <select aria-label="Shape" value={l.shape ?? "rectangle"} onChange={(e) => set({ shape: e.target.value as "rectangle" | "ellipse" } as Partial<TableLayer>)}>
                <option value="rectangle">Rectangle</option>
                <option value="ellipse">Ellipse</option>
              </select>
            </label>
            <div className="row wrap">
              <ColorInput label="Fill" value={l.fill ?? ""} onChange={(fill) => set({ fill } as Partial<TableLayer>)} />
              <ColorInput label="Outline" value={l.border ?? ""} onChange={(border) => set({ border } as Partial<TableLayer>)} />
            </div>
            <NumberField label="Corner rounding" value={l.radius ?? 0} step={0.5} min={0} max={50} onChange={(radius) => set({ radius: Math.min(50, Math.max(0, radius)) } as Partial<TableLayer>)} />
          </>
        )}
        <BoxFields box={l.box} onChange={(box) => set({ box })} />
        <div className="row wrap">
          <NumberField label="Rotation (degrees)" value={l.rotation ?? 0} min={-360} max={360} onChange={(rotation) => set({ rotation: Math.min(360, Math.max(-360, rotation)) })} />
          <NumberField label="Opacity" value={l.opacity ?? 1} step={0.1} min={0} max={1} onChange={(opacity) => set({ opacity: Math.min(1, Math.max(0, opacity)) })} />
        </div>
        <label className="check">
          <input type="checkbox" checked={l.side === "eachPlayer"} onChange={(e) => set({ side: e.target.checked ? "eachPlayer" : "table" })} />
          Repeat on the other player's side (turned around)
        </label>
        <label className="check">
          <input type="checkbox" checked={!!l.hidden} onChange={(e) => set({ hidden: e.target.checked })} />
          Hidden
        </label>
        <div className="row wrap">
          <button type="button" onClick={() => moveLayer(l.id, 1)}>
            Bring forward
          </button>
          <button type="button" onClick={() => moveLayer(l.id, -1)}>
            Send backward
          </button>
          <button type="button" onClick={() => {
            const copy = { ...l, id: newLayer(l.kind, doc).id, name: `${l.name || "Layer"} copy`, box: clampBox({ ...l.box, x: l.box.x + 2, y: l.box.y + 2 }) } as TableLayer;
            commit({ ...doc, layers: [...layers, copy] });
            setSel({ type: "layer", id: copy.id });
          }}>
            Duplicate
          </button>
          <button type="button" className="danger" onClick={() => {
            commit({ ...doc, layers: layers.filter((x) => x.id !== l.id) });
            setSel(null);
          }}>
            Delete
          </button>
        </div>
      </div>
    );
  } else if (sel?.type === "info" && doc.playerInfo) {
    properties = (
      <div className="stack" aria-label="Player info properties" role="group">
        <h3>Player info</h3>
        <p className="muted small">Each player's name and resources. The other player's box is the mirror of this one.</p>
        <BoxFields box={doc.playerInfo} onChange={(b) => commit({ ...doc, playerInfo: b })} />
        <button type="button" className="danger" onClick={() => {
          commit({ ...doc, playerInfo: undefined });
          setSel(null);
        }}>
          Show it above the table instead
        </button>
      </div>
    );
  } else {
    properties = (
      <div className="stack" aria-label="Table properties" role="group">
        <h3>Table</h3>
        <TableEditor rules={{ ...snap.rules, table: doc }} snap={snap} assets={assets} inDesigner onChange={(t) => commit(t ?? {})} />
      </div>
    );
  }

  const unplaced = zones.filter((z) => !placedZone(z.id));

  return (
    <StyleContext.Provider value={snap.rules.style}>
    <div className="stack table-designer">
      <PageHeader
        title={lookId ? `Table designer: ${snap.rules.frontEnd?.tableLooks?.find((l) => l.id === lookId)?.name ?? "missing look"}` : "Table designer"}
        subtitle={lookId ? "An extra table look players can pick in the front end's Settings. The main table is not changed." : "Place zones, playmats, pictures, text and shapes on the game table. The canvas shows a sample match with your cards."}
        actions={
          <div className="row wrap">
            <Link to={lookId ? "/front-end" : "/setup"} className="button-link">
              {lookId ? "Back to Front End" : "Back to Game setup"}
            </Link>
            <Link to="/game" className="button-link">
              Play
            </Link>
          </div>
        }
      />
      {error && <Notice kind="error">{error}</Notice>}
      {doc.mode !== "free" && (
        <Notice kind="info">
          The table uses {doc.mode === "realms" ? "the Realms layout" : "the automatic layout"}. Placing anything here switches it to this designed layout when you save.{" "}
          <button type="button" className="link" onClick={() => commit({ ...doc, mode: "free" })}>
            Use the designed layout
          </button>
        </Notice>
      )}
      <div className="designer-toolbar row wrap" role="toolbar" aria-label="Table tools">
        <label>
          Start from
          <select
            aria-label="Start from a preset"
            value=""
            onChange={(e) => {
              if (!e.target.value) return;
              commit(presetLayout(e.target.value as PresetId, zones, doc));
              setSel(null);
            }}
          >
            <option value="">Choose a preset…</option>
            {PRESETS.map((p) => (
              <option key={p.id} value={p.id} title={p.description}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        <button type="button" onClick={() => { const l = newLayer("image", doc); commit({ ...doc, mode: "free", layers: [...layers, l] }); setSel({ type: "layer", id: l.id }); }}>
          Add image
        </button>
        <button type="button" onClick={() => { const l = newLayer("text", doc); commit({ ...doc, mode: "free", layers: [...layers, l] }); setSel({ type: "layer", id: l.id }); }}>
          Add text
        </button>
        <button type="button" onClick={() => { const l = newLayer("shape", doc); commit({ ...doc, mode: "free", layers: [...layers, l] }); setSel({ type: "layer", id: l.id }); }}>
          Add shape
        </button>
        {!doc.playerInfo && (
          <button type="button" onClick={() => { commit({ ...doc, mode: "free", playerInfo: { x: 1, y: 50.5, w: 28, h: 4.5 } }); setSel({ type: "info" }); }}>
            Place player info
          </button>
        )}
        <label>
          Other player's side
          <select aria-label="Other player's side" value={doc.opponent ?? "mirror"} onChange={(e) => commit({ ...doc, opponent: e.target.value as "mirror" | "own" })}>
            <option value="mirror">Mirror of yours</option>
            <option value="own">Designed separately</option>
          </select>
        </label>
        <label>
          Side panel
          <select aria-label="Side panel" value={doc.panel ?? "right"} onChange={(e) => commit({ ...doc, panel: e.target.value as "right" | "left" })}>
            <option value="right">Right</option>
            <option value="left">Left</option>
          </select>
        </label>
        <label>
          Snap
          <select aria-label="Snap to grid" value={grid} onChange={(e) => setGrid(Number(e.target.value))}>
            <option value={0}>Off</option>
            <option value={1}>1%</option>
            <option value={2.5}>2.5%</option>
            <option value={5}>5%</option>
          </select>
        </label>
        <label title="See how opponents share the far side in 3 and 4 player games. Pieces can be moved in the 2 player preview.">
          Preview
          <select aria-label="Preview players" value={previewPlayers} onChange={(e) => setPreviewPlayers(Number(e.target.value))}>
            <option value={2}>2 players</option>
            <option value={3}>3 players</option>
            <option value={4}>4 players</option>
          </select>
        </label>
        <span className="spacer" />
        <button type="button" onClick={undo} disabled={!past.length} title="Undo (Ctrl+Z)">
          Undo
        </button>
        <button type="button" onClick={redo} disabled={!future.length} title="Redo (Ctrl+Y)">
          Redo
        </button>
        <button type="button" disabled={!dirty} onClick={() => { setDoc(tableOf(snap.rules, lookId)); setPast([]); setFuture([]); setDirty(false); setSel(null); }}>
          Discard changes
        </button>
        <button type="button" className="primary" disabled={!dirty} onClick={() => void save()}>
          Save table
        </button>
      </div>
      {status && <Notice kind={status.kind}>{status.text}</Notice>}
      <div className="designer-layout">
        <aside className="panel stack designer-layers" aria-label="Table layers">
          <h3>On the table</h3>
          <ul className="plain-list">
            {zones.filter((z) => placedZone(z.id)).map((z) => (
              <li key={z.id}>
                <button type="button" className="link" aria-pressed={sel?.type === "zone" && sel.id === z.id} onClick={() => setSel({ type: "zone", id: z.id })}>
                  {z.name}
                </button>
                <span className="muted small"> zone</span>
              </li>
            ))}
            {[...layers].reverse().map((l) => (
              <li key={l.id}>
                <button type="button" className="link" aria-pressed={sel?.type === "layer" && sel.id === l.id} onClick={() => setSel({ type: "layer", id: l.id })}>
                  {l.name || l.id}
                </button>
                <span className="muted small"> {l.kind}{l.hidden ? ", hidden" : ""}</span>
              </li>
            ))}
            {doc.playerInfo && (
              <li>
                <button type="button" className="link" aria-pressed={sel?.type === "info"} onClick={() => setSel({ type: "info" })}>
                  Player info
                </button>
              </li>
            )}
          </ul>
          {unplaced.length > 0 && (
            <>
              <h3>Not placed yet</h3>
              <p className="muted small">These zones sit under the table until placed.</p>
              <ul className="plain-list">
                {unplaced.map((z) => (
                  <li key={z.id} className="row">
                    <span>{z.name}</span>
                    <button type="button" className="small" aria-label={`Place ${z.name}`} onClick={() => {
                      commit(setZone(z.id, { box: { x: 40, y: z.shared ? 45 : 60, w: 20, h: 18 } }, { ...doc, mode: "free" }));
                      setSel({ type: "zone", id: z.id });
                    }}>
                      Place
                    </button>
                  </li>
                ))}
              </ul>
            </>
          )}
        </aside>
        <div className="tdesigner-canvas game-table" style={themeStyle(styledTable)}>
          <TableFontFace layout={styledTable} />
          <TableSurface ctx={ctx} overlay={previewPlayers === 2 ? handles : undefined} />
        </div>
        <aside className="panel designer-properties">{properties}</aside>
      </div>
    </div>
    </StyleContext.Provider>
  );
}
