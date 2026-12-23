// What a screen's designers share: the handles that move and resize blocks,
// and the fields of one block and of the screen's background. The Front End
// tab and the campaign editor design their screens with these.
import { useRef, type PointerEvent as ReactPointerEvent } from "react";
import type { Asset, Block, Card, FrontEnd, Screen, SetupSnapshot, TableBox } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { BoxFields, NumberField } from "../routes/TableDesigner";
import { ColorInput } from "../setup/controls";
import { boxStyle } from "../table/TableRenderer";
import { ActionEditor, ButtonStyleEditor, CardPicker, MenuItemsEditor, col } from "./controls";
import { BackdropEditor, BlockMotionEditor, ImageMotionEditor, SceneryEditor } from "./MotionEditors";
import { BLOCK_LABELS, PART_HELP, PART_LABELS, clampBox } from "./model";

/** Selection outline with a move area and a resize corner, on a 16:9 screen. */
export function Handle({ box, label, selected, onSelect, onDrag }: { box: TableBox; label: string; selected: boolean; onSelect: () => void; onDrag: (b: TableBox, done: boolean) => void }) {
  const start = useRef<{ px: number; py: number; box: TableBox; mode: "move" | "size"; w: number; h: number } | null>(null);
  const down = (mode: "move" | "size") => (e: ReactPointerEvent<HTMLDivElement>) => {
    e.stopPropagation();
    e.preventDefault();
    onSelect();
    const stage = (e.currentTarget.closest(".front-stage") as HTMLElement | null)?.getBoundingClientRect();
    if (!stage) return;
    start.current = { px: e.clientX, py: e.clientY, box, mode, w: stage.width, h: stage.height };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const next = (e: ReactPointerEvent<HTMLDivElement>) => {
    const s = start.current!;
    const dx = ((e.clientX - s.px) / s.w) * 100;
    const dy = ((e.clientY - s.py) / s.h) * 100;
    return { moved: dx !== 0 || dy !== 0, box: s.mode === "move" ? { ...s.box, x: s.box.x + dx, y: s.box.y + dy } : { ...s.box, w: s.box.w + dx, h: s.box.h + dy } };
  };
  const move = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (start.current) onDrag(next(e).box, false);
  };
  const up = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!start.current) return;
    const n = next(e);
    start.current = null;
    if (n.moved) onDrag(n.box, true);
  };
  return (
    <div className={`designer-handle${selected ? " selected" : ""}`} style={boxStyle(box)} role="button" aria-label={`Select ${label}`} aria-pressed={selected} tabIndex={0} onPointerDown={down("move")} onPointerMove={move} onPointerUp={up}>
      <span className="designer-handle-label">{label}</span>
      {selected && <div className="designer-resize" aria-label={`Resize ${label}`} onPointerDown={down("size")} onPointerMove={move} onPointerUp={up} />}
    </div>
  );
}

export interface BlockEditorProps {
  block: Block;
  set: (patch: Partial<Block>) => void;
  front: FrontEnd;
  snap: SetupSnapshot;
  cards: Card[];
  images: Asset[];
  onMove: (by: number) => void;
  onDuplicate: () => void;
  onDelete: () => void;
}

export function BlockProperties({ block: b, set, front, snap, cards, images, onMove, onDuplicate, onDelete }: BlockEditorProps) {
  return (
    <div className="stack" role="group" aria-label="Block properties">
      <h3>{b.kind === "campaign" ? PART_LABELS[b.part] : BLOCK_LABELS[b.kind]}</h3>
      <label>
        Name
        <input aria-label="Block name" maxLength={60} value={b.name ?? ""} onChange={(e) => set({ name: e.target.value })} />
      </label>
      {b.kind === "image" && (
        <label>
          Image
          <ImageSelect label="Block image" kind="backgrounds" value={b.assetId || null} images={images} emptyLabel="Choose an image" onChange={(id) => set({ assetId: id ?? "" } as Partial<Block>)} />
        </label>
      )}
      {b.kind === "image" && (
        <label>
          Fit
          <select aria-label="Image fit" value={b.fit ?? "cover"} onChange={(e) => set({ fit: e.target.value as "cover" | "contain" | "tile" } as Partial<Block>)}>
            <option value="cover">Fill the box</option>
            <option value="contain">Show the whole image</option>
            <option value="tile">Repeat</option>
          </select>
        </label>
      )}
      {b.kind === "image" && <ImageMotionEditor block={b} onChange={(patch) => set(patch as Partial<Block>)} />}
      {b.kind === "scenery" && <SceneryEditor block={b} onChange={(patch) => set(patch as Partial<Block>)} />}
      {b.kind === "text" && (
        <>
          <label>
            Text
            <textarea aria-label="Block text" rows={3} maxLength={2000} value={b.text} onChange={(e) => set({ text: e.target.value } as Partial<Block>)} />
          </label>
          <p className="small muted">Card text formatting works here: **bold**, *italic*, [color=#ffcc00]…[/color], ~icon.png~.</p>
          <div className="row wrap">
            <NumberField label="Text size (% of screen)" value={b.size ?? 5} step={0.5} min={0.5} max={50} onChange={(size) => set({ size: Math.min(50, Math.max(0.5, size)) } as Partial<Block>)} />
            <ColorInput label="Text color" value={b.color ?? ""} onChange={(color) => set({ color: col(color) } as Partial<Block>)} />
          </div>
          <label>
            Align
            <select aria-label="Align" value={b.align ?? "center"} onChange={(e) => set({ align: e.target.value as "center" } as Partial<Block>)}>
              <option value="center">Center</option>
              <option value="left">Left</option>
              <option value="right">Right</option>
            </select>
          </label>
          <label className="check">
            <input type="checkbox" checked={!!b.bold} onChange={(e) => set({ bold: e.target.checked } as Partial<Block>)} />
            Bold
          </label>
          <label className="check">
            <input type="checkbox" checked={!!b.heading} onChange={(e) => set({ heading: e.target.checked } as Partial<Block>)} />
            Use the heading font
          </label>
        </>
      )}
      {b.kind === "shape" && (
        <>
          <label>
            Shape
            <select aria-label="Shape" value={b.shape ?? "rectangle"} onChange={(e) => set({ shape: e.target.value as "rectangle" | "ellipse" } as Partial<Block>)}>
              <option value="rectangle">Rectangle</option>
              <option value="ellipse">Ellipse</option>
            </select>
          </label>
          <div className="row wrap">
            <ColorInput label="Fill" value={b.fill ?? ""} onChange={(fill) => set({ fill: col(fill) } as Partial<Block>)} />
            <ColorInput label="Outline" value={b.border ?? ""} onChange={(border) => set({ border: col(border) } as Partial<Block>)} />
          </div>
          <NumberField label="Corner rounding" value={b.radius ?? 0} step={0.5} min={0} max={50} onChange={(radius) => set({ radius: Math.min(50, Math.max(0, radius)) } as Partial<Block>)} />
        </>
      )}
      {b.kind === "button" && (
        <>
          <label>
            Label
            <input aria-label="Button label" maxLength={60} value={b.label} onChange={(e) => set({ label: e.target.value } as Partial<Block>)} />
          </label>
          <ActionEditor value={b.action} onChange={(action) => set({ action } as Partial<Block>)} front={front} snap={snap} />
          <ButtonStyleEditor value={b.style} onChange={(style) => set({ style } as Partial<Block>)} images={images} title="This button's look" />
        </>
      )}
      {b.kind === "menu" && (
        <>
          <label>
            Direction
            <select aria-label="Menu direction" value={b.direction ?? "vertical"} onChange={(e) => set({ direction: e.target.value as "vertical" } as Partial<Block>)}>
              <option value="vertical">A column</option>
              <option value="horizontal">A row</option>
            </select>
          </label>
          <NumberField label="Space between items (% of screen)" value={b.gap ?? 2} step={0.5} min={0} max={20} onChange={(gap) => set({ gap: Math.min(20, Math.max(0, gap)) } as Partial<Block>)} />
          <MenuItemsEditor items={b.items} onChange={(items) => set({ items } as Partial<Block>)} front={front} snap={snap} />
          <ButtonStyleEditor value={b.style} onChange={(style) => set({ style } as Partial<Block>)} images={images} title="This menu's button look" />
        </>
      )}
      {b.kind === "title" && (
        <>
          <p className="small muted">Shows the logo from the Theme, or the game's name in the heading font.</p>
          <ColorInput label="Text color" value={b.color ?? ""} onChange={(color) => set({ color: col(color) } as Partial<Block>)} />
        </>
      )}
      {b.kind === "profile" && (
        <>
          <p className="small muted">The player's avatar, name and title. Clicking it opens their profile.</p>
          <ColorInput label="Text color" value={b.color ?? ""} onChange={(color) => set({ color: col(color) } as Partial<Block>)} />
        </>
      )}
      {b.kind === "cards" && (
        <>
          <label className="check">
            <input type="checkbox" checked={!!b.fan} onChange={(e) => set({ fan: e.target.checked } as Partial<Block>)} />
            Fan the cards like a hand
          </label>
          <CardPicker value={b.cardIds} cards={cards} onChange={(cardIds) => set({ cardIds } as Partial<Block>)} />
        </>
      )}
      {b.kind === "collection" && <p className="small muted">The player's collection, with search and filters. Its look is set under Collection, profile and settings.</p>}
      {b.kind === "campaign" && (
        <>
          <p className="small muted">{PART_HELP[b.part]}</p>
          <div className="row wrap">
            <NumberField label="Text size (% of screen)" value={b.size ?? 3} step={0.5} min={0.5} max={50} onChange={(size) => set({ size: Math.min(50, Math.max(0.5, size)) } as Partial<Block>)} />
            <ColorInput label="Text color" value={b.color ?? ""} onChange={(color) => set({ color: col(color) } as Partial<Block>)} />
          </div>
          {b.part === "continue" && (
            <label>
              Label
              <input aria-label="Continue label" maxLength={60} placeholder="Fits the stop" value={b.label ?? ""} onChange={(e) => set({ label: e.target.value || undefined } as Partial<Block>)} />
            </label>
          )}
          {b.part !== "name" && b.part !== "money" && <ButtonStyleEditor value={b.style} onChange={(style) => set({ style } as Partial<Block>)} images={images} title="Its buttons' look" />}
        </>
      )}
      <BlockMotionEditor value={b.motion} onChange={(motion) => set({ motion })} />
      <BoxFields box={b.box} onChange={(box) => set({ box: clampBox(box) })} />
      <div className="row wrap">
        <NumberField label="Rotation (degrees)" value={b.rotation ?? 0} min={-360} max={360} onChange={(rotation) => set({ rotation: Math.min(360, Math.max(-360, rotation)) })} />
        <NumberField label="Opacity" value={b.opacity ?? 1} step={0.1} min={0} max={1} onChange={(opacity) => set({ opacity: Math.min(1, Math.max(0, opacity)) })} />
      </div>
      <label className="check">
        <input type="checkbox" checked={!!b.hidden} onChange={(e) => set({ hidden: e.target.checked })} />
        Hidden
      </label>
      <div className="row wrap">
        <button type="button" onClick={() => onMove(1)}>
          Bring forward
        </button>
        <button type="button" onClick={() => onMove(-1)}>
          Send backward
        </button>
        <button type="button" onClick={onDuplicate}>
          Duplicate
        </button>
        <button type="button" className="danger" onClick={onDelete}>
          Delete
        </button>
      </div>
    </div>
  );
}

export function BackgroundFields({ screen: s, set, front, images }: { screen: Screen; set: (patch: Partial<Screen>) => void; front: FrontEnd; images: Asset[] }) {
  return (
    <>
      <ColorInput label="Background color" value={s.backgroundColor ?? ""} onChange={(v) => set({ backgroundColor: col(v) })} />
      <label>
        Background image
        <ImageSelect label="Screen background" kind="backgrounds" value={s.backgroundAssetId ?? null} images={images} emptyLabel="The theme's background" onChange={(id) => set({ backgroundAssetId: id ?? undefined })} />
      </label>
      {s.backgroundAssetId && (
        <label>
          Fit
          <select aria-label="Background fit" value={s.backgroundFit ?? "cover"} onChange={(e) => set({ backgroundFit: e.target.value as "cover" })}>
            <option value="cover">Fill the screen</option>
            <option value="contain">Show the whole image</option>
            <option value="tile">Repeat</option>
          </select>
        </label>
      )}
      <BackdropEditor own value={s.backdrop} images={images} hasPicture={!!(s.backgroundAssetId || front.theme?.backgroundAssetId)} onChange={(backdrop) => set({ backdrop })} />
    </>
  );
}
