// "Touch up": crop, turn, straighten, brighten or cut out a picture. Saves a
// new picture; the original file is never changed.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, errorMessage } from "../api/client";
import { looksApi, type ImageChange } from "../api/looks";
import type { Asset, Card, SetupSnapshot } from "../api/types";
import { backOf } from "../render/back";
import {
  cropToRatio,
  dragCrop,
  drawEdited,
  edgeColor,
  finishPicture,
  isUnchanged,
  loadPicture,
  NO_EDITS,
  readEdits,
  smaller,
  turnedSize,
  withoutBackground,
  type CropHandle,
  type PictureEdits,
} from "../render/touchUp";
import { notifyAssetsChanged } from "./ImageSelect";
import { Modal, Notice } from "./ui";

/** Longest side while editing; the saved picture keeps its full size. */
const WORK = 900;

const HANDLES: [CropHandle, string, number, number][] = [
  ["nw", "Top left corner", 0, 0],
  ["n", "Top edge", 0.5, 0],
  ["ne", "Top right corner", 1, 0],
  ["e", "Right edge", 1, 0.5],
  ["se", "Bottom right corner", 1, 1],
  ["s", "Bottom edge", 0.5, 1],
  ["sw", "Bottom left corner", 0, 1],
  ["w", "Left edge", 0, 0.5],
];

/** The picture windows of the templates, as shapes to crop to. */
export function windowShapes(snap: SetupSnapshot): { label: string; ratio: number }[] {
  const out = new Map<string, { label: string; ratio: number }>();
  for (const t of snap.templates)
    for (const c of t.data.components) {
      if (c.kind !== "image" || !c.imageField || !(c.w > 0 && c.h > 0)) continue;
      const label = `${t.name}: ${c.name || "picture"}`;
      if (!out.has(label)) out.set(label, { label, ratio: c.w / c.h });
    }
  return [...out.values()];
}

/** The card picture fields that show a picture. */
export function picturePlaces(cards: Card[], assetId: string): Omit<ImageChange, "assetId">[] {
  return cards
    .filter((c) => !c.deletedAt)
    .flatMap((c) => [
      ...Object.entries(c.values)
        .filter(([, v]) => v === assetId)
        .map(([field]) => ({ cardId: c.id, field, back: false })),
      ...Object.entries(backOf(c.values)?.values ?? {})
        .filter(([, v]) => v === assetId)
        .map(([field]) => ({ cardId: c.id, field, back: true })),
    ]);
}

/** "hero.png" -> "hero (edited).jpg", or "(edited 2)" when that is taken. */
export function editedName(original: string, taken: string[], extension: string): string {
  const stem = original.replace(/\.[^.]+$/, "").replace(/ \(edited(?: \d+)?\)$/, "");
  const stems = new Set(taken.map((n) => n.replace(/\.[^.]+$/, "").toLowerCase()));
  for (let n = 1; ; n++) {
    const name = `${stem} (edited${n > 1 ? ` ${n}` : ""})`;
    if (!stems.has(name.toLowerCase())) return `${name}.${extension}`;
  }
}

export interface TouchUpResult {
  asset: Asset;
  /** Card pictures switched to the new one. */
  switched: number;
}

export function ArtworkEditor({ asset, assets, offerSwitch, onClose, onSaved }: { asset: Asset; assets: Asset[]; /** Offer to use the new picture on every card that shows this one. */ offerSwitch?: boolean; onClose: () => void; onSaved: (r: TouchUpResult) => void }) {
  // A touched-up picture opens as the original with the edits made to it.
  const original = useMemo(() => (asset.edited ? assets.find((a) => a.id === asset.edited!.from) : undefined), [asset, assets]);
  const source = original ?? asset;
  const [edits, setEdits] = useState<PictureEdits>(() => (original ? readEdits(asset.edited!.edits) : NO_EDITS));
  const [full, setFull] = useState<HTMLCanvasElement | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [shape, setShape] = useState("free");
  const [shapes, setShapes] = useState<{ label: string; ratio: number }[]>([]);
  const [places, setPlaces] = useState<Omit<ImageChange, "assetId">[]>([]);
  const [doSwitch, setDoSwitch] = useState(true);
  const [picking, setPicking] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const stage = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let off = false;
    api
      .assetDataUrl(source.id)
      .then((u) => loadPicture(u))
      .then(
        (c) => !off && setFull(c),
        (e) => !off && setError(`This picture cannot be opened. ${errorMessage(e)}`),
      );
    void api.getSetup().then(
      (s) => !off && setShapes(windowShapes(s)),
      () => {},
    );
    if (offerSwitch)
      void api.listCards({}).then(
        (c) => !off && setPlaces(picturePlaces(c, asset.id)),
        () => {},
      );
    return () => {
      off = true;
    };
  }, [source.id, asset.id, offerSwitch]);

  const work = useMemo(() => (full ? smaller(full, WORK) : null), [full]);
  const bg = edits.background;
  const bgColor = bg?.color ?? null;
  const cut = useMemo(() => (work ? withoutBackground(work, bg && { color: bgColor, tolerance: bg.tolerance, inside: bg.inside }) : null), [work, !bg, bgColor, bg?.tolerance, bg?.inside]); // eslint-disable-line react-hooks/exhaustive-deps
  const found = useMemo(() => (work ? edgeColor(work.getContext("2d")!.getImageData(0, 0, work.width, work.height)) : null), [work]);
  const size = full ? turnedSize(full.width, full.height, edits.turns) : { w: 1, h: 1 };

  const { turns, flip, straighten, brightness, contrast, saturation } = edits;
  useEffect(() => {
    if (!cut || !canvas.current) return;
    const out = drawEdited(cut, { ...NO_EDITS, turns, flip, straighten, brightness, contrast, saturation }, true);
    const c = canvas.current;
    c.width = out.width;
    c.height = out.height;
    c.getContext("2d")?.drawImage(out, 0, 0);
  }, [cut, turns, flip, straighten, brightness, contrast, saturation]);

  const set = useCallback((p: Partial<PictureEdits>) => setEdits((e) => ({ ...e, ...p })), []);

  /** The chosen shape as a ratio of shares of the turned picture. */
  const ratioFor = (s: string, sz = size): number | null => {
    const r = s === "free" ? null : s === "original" ? sz.w / sz.h : s === "square" ? 1 : (shapes.find((x) => x.label === s)?.ratio ?? null);
    return r === null ? null : (r * sz.h) / sz.w;
  };

  const turn = (by: 1 | 3) => {
    // The kept part turns with the picture.
    const { x, y, w, h } = edits.crop;
    set({ turns: ((edits.turns + by) % 4) as PictureEdits["turns"], crop: by === 1 ? { x: 1 - y - h, y: x, w: h, h: w } : { x: y, y: 1 - x - w, w: h, h: w } });
    setShape("free");
  };

  const startDrag = (e: React.PointerEvent, handle: CropHandle) => {
    if (picking) return;
    e.preventDefault();
    e.stopPropagation();
    const box = stage.current!.getBoundingClientRect();
    const start = edits.crop;
    const ratio = ratioFor(shape);
    const move = (m: PointerEvent) => set({ crop: dragCrop(start, handle, (m.clientX - e.clientX) / box.width, (m.clientY - e.clientY) / box.height, ratio) });
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  };
  const nudge = (e: React.KeyboardEvent, handle: CropHandle) => {
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!d) return;
    e.preventDefault();
    e.stopPropagation();
    const step = e.shiftKey ? 0.05 : 0.005;
    set({ crop: dragCrop(edits.crop, handle, d[0] * step, d[1] * step, ratioFor(shape)) });
  };

  const pickColor = (e: React.PointerEvent) => {
    if (!picking || !work) return;
    const box = stage.current!.getBoundingClientRect();
    // Read from the picture before its background was taken out or its colors changed.
    const plain = drawEdited(work, { ...NO_EDITS, turns, flip, straighten }, true);
    const x = Math.min(plain.width - 1, Math.max(0, Math.floor(((e.clientX - box.left) / box.width) * plain.width)));
    const y = Math.min(plain.height - 1, Math.max(0, Math.floor(((e.clientY - box.top) / box.height) * plain.height)));
    const [r, g, b] = plain.getContext("2d")!.getImageData(x, y, 1, 1).data;
    set({ background: { tolerance: 20, inside: false, ...bg, color: `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("")}` } });
    setPicking(false);
  };

  async function save() {
    if (!full) return;
    setBusy(true);
    setError(null);
    // Let "Saving…" show before the picture is worked out.
    await new Promise((r) => setTimeout(r, 20));
    try {
      const out = finishPicture(full, edits, source.mime);
      const saved = await looksApi.saveEditedAsset(source.id, editedName(source.originalFilename, assets.map((a) => a.originalFilename), out.extension), out.data, edits);
      let switched = 0;
      if (offerSwitch && doSwitch && places.length && saved.id !== asset.id) switched = (await looksApi.setCardImages(places.map((p) => ({ ...p, assetId: saved.id })))).updated;
      await notifyAssetsChanged();
      onSaved({ asset: saved, switched });
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }

  const { x, y, w, h } = edits.crop;
  const kept = { w: Math.round(size.w * w), h: Math.round(size.h * h) };
  const slider = (label: string, key: "straighten" | "brightness" | "contrast" | "saturation", limit: number, step = 1, unit = "") => (
    <label className="touch-up-slider">
      <span>{label}</span>
      <input type="range" aria-label={label} min={-limit} max={limit} step={step} value={edits[key]} onChange={(e) => set({ [key]: Number(e.target.value) })} />
      <output>
        {edits[key]}
        {unit}
      </output>
    </label>
  );

  return (
    <Modal title={`Touch up ${source.originalFilename}`} onClose={() => !busy && onClose()}>
      <div className="touch-up">
        <div className="touch-up-stage">
          {full ? (
            <div ref={stage} className={`touch-up-picture${picking ? " picking" : ""}`} style={{ aspectRatio: `${size.w} / ${size.h}`, maxWidth: `calc(56vh * ${size.w / size.h})` }} onPointerDown={pickColor}>
              <canvas ref={canvas} aria-label="Picture" role="img" />
              <div
                className="touch-up-crop"
                style={{ left: `${x * 100}%`, top: `${y * 100}%`, width: `${w * 100}%`, height: `${h * 100}%` }}
                role="group"
                aria-label="Part to keep"
                tabIndex={0}
                onPointerDown={(e) => startDrag(e, "move")}
                onKeyDown={(e) => nudge(e, "move")}
              >
                {!picking &&
                  HANDLES.map(([id, label, hx, hy]) => (
                    <button key={id} type="button" className={`touch-up-handle ${id}`} aria-label={label} style={{ left: `${hx * 100}%`, top: `${hy * 100}%` }} onPointerDown={(e) => startDrag(e, id)} onKeyDown={(e) => nudge(e, id)} />
                  ))}
              </div>
            </div>
          ) : (
            !error && <p className="muted">Opening the picture…</p>
          )}
        </div>
        <div className="touch-up-tools stack">
          <fieldset disabled={!full || busy}>
            <legend>Crop and turn</legend>
            <label>
              Shape
              <select
                value={shape}
                onChange={(e) => {
                  setShape(e.target.value);
                  const r = ratioFor(e.target.value);
                  if (r) set({ crop: cropToRatio(edits.crop, r) });
                }}
              >
                <option value="free">Free</option>
                <option value="original">Same as the picture</option>
                <option value="square">Square</option>
                {shapes.length > 0 && (
                  <optgroup label="Picture window of">
                    {shapes.map((s) => (
                      <option key={s.label} value={s.label}>
                        {s.label}
                      </option>
                    ))}
                  </optgroup>
                )}
              </select>
            </label>
            <div className="row wrap">
              <button type="button" onClick={() => turn(3)}>
                Turn left
              </button>
              <button type="button" onClick={() => turn(1)}>
                Turn right
              </button>
              <button type="button" aria-pressed={flip} onClick={() => set({ flip: !flip, straighten: -straighten, crop: { ...edits.crop, x: 1 - x - w } })}>
                Flip
              </button>
            </div>
            {slider("Straighten", "straighten", 45, 0.5, "°")}
            <small className="muted">
              Keeps {kept.w} × {kept.h} pixels
            </small>
          </fieldset>
          <fieldset disabled={!full || busy}>
            <legend>Light and color</legend>
            {slider("Brightness", "brightness", 100)}
            {slider("Contrast", "contrast", 100)}
            {slider("Color", "saturation", 100)}
          </fieldset>
          <fieldset disabled={!full || busy}>
            <legend>Background</legend>
            <label className="check">
              <input type="checkbox" checked={!!bg} disabled={!bg && !found} onChange={(e) => (setPicking(false), set({ background: e.target.checked ? { color: null, tolerance: 20, inside: false } : null }))} />
              Remove a plain background
            </label>
            {!found && full && <small className="muted">The edges are already see-through.</small>}
            {bg && (
              <>
                <div className="row wrap">
                  <span className="touch-up-swatch" style={{ background: bg.color ?? found ?? "transparent" }} aria-hidden="true" />
                  <button type="button" aria-pressed={picking} onClick={() => setPicking(!picking)}>
                    {picking ? "Click the background…" : "Pick its color"}
                  </button>
                  {bg.color && (
                    <button type="button" className="link" onClick={() => set({ background: { ...bg, color: null } })}>
                      Find it again
                    </button>
                  )}
                </div>
                <label className="touch-up-slider">
                  <span>How much</span>
                  <input type="range" aria-label="How much background" min={0} max={80} value={bg.tolerance} onChange={(e) => set({ background: { ...bg, tolerance: Number(e.target.value) } })} />
                  <output>{bg.tolerance}</output>
                </label>
                <label className="check">
                  <input type="checkbox" checked={bg.inside} onChange={(e) => set({ background: { ...bg, inside: e.target.checked } })} />
                  Also inside the picture
                </label>
                <small className="muted">Works for one plain color, such as a white page. It cannot cut a figure out of a scene.</small>
              </>
            )}
          </fieldset>
        </div>
      </div>
      {error && <Notice kind="error">{error}</Notice>}
      {offerSwitch && places.length > 0 && (
        <label className="check">
          <input type="checkbox" checked={doSwitch} onChange={(e) => setDoSwitch(e.target.checked)} />
          Use the new picture on the {new Set(places.map((p) => p.cardId)).size} card{new Set(places.map((p) => p.cardId)).size === 1 ? "" : "s"} showing this one
        </label>
      )}
      <div className="modal-actions">
        <button type="button" className="link" disabled={busy || isUnchanged(edits)} onClick={() => (setEdits(NO_EDITS), setShape("free"), setPicking(false))}>
          Start over
        </button>
        <span className="muted small grow">Saves a new picture. The original stays in Assets.</span>
        <button type="button" disabled={busy} onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="primary" disabled={!full || busy || isUnchanged(edits)} onClick={() => void save()}>
          {busy ? "Saving…" : "Save"}
        </button>
      </div>
    </Modal>
  );
}
