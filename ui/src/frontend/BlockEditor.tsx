// What a screen's designers share: the handles that move and resize blocks,
// and the fields of one block and of the screen's background. The Front End
// tab and the campaign editor design their screens with these.
import { useRef, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import type { Asset, Block, Card, FrontEnd, Screen, SetupSnapshot, TableBox } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { BoxFields, NumberField } from "../routes/TableDesigner";
import { ColorInput } from "../setup/controls";
import { boxStyle } from "../table/TableRenderer";
import { ActionEditor, ButtonStyleEditor, CardPicker, MenuItemsEditor, col } from "./controls";
import { BackdropEditor, BlockMotionEditor, ImageMotionEditor, SceneryEditor } from "./MotionEditors";
import { SCENES } from "../hub/scenes";
import { BLOCK_LABELS, GIFT_HELP, GIFT_LABELS, PART_HELP, PART_LABELS, clampBox } from "./model";
import { GIFT_SIZE, useStoredState, type GiftBlock } from "./ScreenRenderer";
import { pulled, type Grip } from "./snapping";

const GRIPS: Grip[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

/** Selection outline on a 16:9 screen: drag it to move the block, pull a side or corner to resize. */
export function Handle({ box, label, selected, onSelect, onDrag, onOpen, shade }: { box: TableBox; label: string; selected: boolean; onSelect: () => void; onDrag: (b: TableBox, grip: Grip, done: boolean, free: boolean) => void; /** Double-click. */ onOpen?: () => void; /** Hidden from players, or locked. */ shade?: string }) {
  const start = useRef<{ px: number; py: number; box: TableBox; grip: Grip; w: number; h: number; moved: boolean } | null>(null);
  const down = (grip: Grip) => (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button > 0) return;
    e.stopPropagation();
    e.preventDefault();
    onSelect();
    const stage = (e.currentTarget.closest(".front-stage") as HTMLElement | null)?.getBoundingClientRect();
    if (!stage) return;
    start.current = { px: e.clientX, py: e.clientY, box, grip, w: stage.width, h: stage.height, moved: false };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const report = (e: ReactPointerEvent<HTMLDivElement>, done: boolean) => {
    const s = start.current;
    if (!s) return;
    const [px, py] = [e.clientX - s.px, e.clientY - s.py];
    // A click that shakes a little is still a click.
    if (!s.moved && Math.hypot(px, py) < 3) return;
    s.moved = true;
    onDrag(pulled(s.box, s.grip, (px / s.w) * 100, (py / s.h) * 100, e.shiftKey), s.grip, done, e.altKey);
  };
  const up = (e: ReactPointerEvent<HTMLDivElement>) => {
    report(e, true);
    start.current = null;
  };
  const on = (grip: Grip) => ({ onPointerDown: down(grip), onPointerMove: (e: ReactPointerEvent<HTMLDivElement>) => report(e, false), onPointerUp: up });
  return (
    <div className={`designer-handle${selected ? " selected" : ""}${shade ? ` ${shade}` : ""}`} style={boxStyle(box)} role="button" aria-label={`Select ${label}`} aria-pressed={selected} tabIndex={0} onDoubleClick={onOpen} onFocus={(e) => e.target.matches(":focus-visible") && onSelect()} {...on("move")}>
      <span className="designer-handle-label">{label}</span>
      {selected && GRIPS.map((g) => <div key={g} className={`designer-grip ${g}`} aria-label={`Resize ${label}: ${g}`} {...on(g)} />)}
    </div>
  );
}

/** Fields put away under a heading; whether it is open is remembered. */
export function Fold({ title, children, start = false }: { title: string; children: ReactNode; /** Open until the creator closes it. */ start?: boolean }) {
  const key = `front-fold:${title}`;
  const [open, setOpen] = useStoredState(key, start);
  return (
    <details className="fold" open={open} onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary>{title}</summary>
      {open && <div className="stack">{children}</div>}
    </details>
  );
}

export interface BlockEditorProps {
  block: Block;
  set: (patch: Partial<Block>) => void;
  front: FrontEnd;
  snap: SetupSnapshot;
  cards: Card[];
  images: Asset[];
}

export function BlockProperties({ block: b, set, front, snap, cards, images }: BlockEditorProps) {
  return (
    <div className="stack" role="group" aria-label="Block properties">
      <h3>{b.kind === "campaign" ? PART_LABELS[b.part] : b.kind === "gifts" ? GIFT_LABELS[b.part] : BLOCK_LABELS[b.kind]}</h3>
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
          <Fold title="This button's look">
            <ButtonStyleEditor value={b.style} onChange={(style) => set({ style } as Partial<Block>)} images={images} title="This button's look" />
          </Fold>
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
          <Fold title="This menu's button look">
            <ButtonStyleEditor value={b.style} onChange={(style) => set({ style } as Partial<Block>)} images={images} title="This menu's button look" />
          </Fold>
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
          {b.part !== "name" && b.part !== "money" && (
            <Fold title="Its buttons' look">
              <ButtonStyleEditor value={b.style} onChange={(style) => set({ style } as Partial<Block>)} images={images} title="Its buttons' look" />
            </Fold>
          )}
        </>
      )}
      {b.kind === "gifts" && <GiftFields block={b} set={(patch) => set(patch as Partial<Block>)} images={images} />}
      <Fold title="Movement">
        <BlockMotionEditor value={b.motion} onChange={(motion) => set({ motion })} />
      </Fold>
      <Fold title="Place and size">
        <BoxFields box={b.box} onChange={(box) => set({ box: clampBox(box) })} />
        <div className="row wrap">
          <NumberField label="Rotation (degrees)" value={b.rotation ?? 0} min={-360} max={360} onChange={(rotation) => set({ rotation: Math.min(360, Math.max(-360, rotation)) })} />
          <NumberField label="Opacity" value={b.opacity ?? 1} step={0.1} min={0} max={1} onChange={(opacity) => set({ opacity: Math.min(1, Math.max(0, opacity)) })} />
        </div>
      </Fold>
      <label className="check">
        <input type="checkbox" checked={!!b.hidden} onChange={(e) => set({ hidden: e.target.checked })} />
        Hidden
      </label>
    </div>
  );
}

const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v));

function GiftFields({ block: b, set, images }: { block: GiftBlock; set: (patch: Partial<GiftBlock>) => void; images: Asset[] }) {
  const d = b.days ?? {};
  const setDays = (patch: Partial<typeof d>) => {
    const next = Object.fromEntries(Object.entries({ ...d, ...patch }).filter(([, v]) => v !== undefined));
    set({ days: Object.keys(next).length ? next : undefined });
  };
  return (
    <>
      <p className="small muted">{GIFT_HELP[b.part]}</p>
      <div className="row wrap">
        <NumberField label="Text size (% of screen)" value={b.size ?? GIFT_SIZE[b.part]} step={0.5} min={0.5} max={50} onChange={(size) => set({ size: clamp(size, 0.5, 50) })} />
        {b.part !== "take" && <ColorInput label="Text color" value={b.color ?? ""} onChange={(color) => set({ color: col(color) })} />}
      </div>
      {b.part === "take" && (
        <>
          <label>
            Label
            <input aria-label="Button label" maxLength={60} placeholder="Take today's gift" value={b.label ?? ""} onChange={(e) => set({ label: e.target.value || undefined })} />
          </label>
          <ButtonStyleEditor value={b.style} onChange={(style) => set({ style })} images={images} title="This button's look" />
        </>
      )}
      {b.part === "days" && (
        <>
          <label>
            Heading of each day (# is its number)
            <input aria-label="Day heading" maxLength={60} placeholder="Day #" value={b.label ?? ""} onChange={(e) => set({ label: e.target.value || undefined })} />
          </label>
          <NumberField label="Days side by side" value={d.columns ?? 7} min={1} max={14} onChange={(n) => setDays({ columns: clamp(Math.round(n), 1, 14) })} />
          <label className="check">
            <input type="checkbox" checked={!d.noWords} onChange={(e) => setDays({ noWords: e.target.checked ? undefined : true })} />
            Say what each gift is
          </label>
          <Fold title="The boxes' look" start>
            <div className="row wrap">
              <ColorInput label="Box color" value={d.fill ?? ""} onChange={(v) => setDays({ fill: col(v) })} />
              <ColorInput label="Box outline" value={d.border ?? ""} onChange={(v) => setDays({ border: col(v) })} />
              <ColorInput label="Today's color" value={d.readyFill ?? ""} onChange={(v) => setDays({ readyFill: col(v) })} />
              <ColorInput label="Today's outline" value={d.readyBorder ?? ""} onChange={(v) => setDays({ readyBorder: col(v) })} />
            </div>
            <label>
              Picture in every box
              <ImageSelect label="Box picture" kind="backgrounds" value={d.imageAssetId ?? null} images={images} emptyLabel="None" onChange={(id) => setDays({ imageAssetId: id ?? undefined })} />
            </label>
            <NumberField label="Space between days" value={d.gap ?? 1.6} step={0.2} min={0} max={20} onChange={(gap) => setDays({ gap: clamp(gap, 0, 20) })} />
            <NumberField label="Corner rounding" value={d.radius ?? 1.2} step={0.2} min={0} max={50} onChange={(radius) => setDays({ radius: clamp(radius, 0, 50) })} />
          </Fold>
        </>
      )}
    </>
  );
}

export function BackgroundFields({ screen: s, set, front, images }: { screen: Screen; set: (patch: Partial<Screen>) => void; front: FrontEnd; images: Asset[] }) {
  return (
    <>
      <ColorInput label="Background color" value={s.backgroundColor ?? ""} onChange={(v) => set({ backgroundColor: col(v) })} />
      <label>
        Background image
        <ImageSelect label="Screen background" kind="backgrounds" value={s.backgroundAssetId ?? null} images={images} emptyLabel={s.scene ? "The picture below" : "The theme's background"} onChange={(id) => set({ backgroundAssetId: id ?? undefined })} />
      </label>
      {!s.backgroundAssetId && (
        <Fold title="Homebrew's pictures">
          <div className="popups-scenes" role="group" aria-label="Homebrew's pictures">
            <button type="button" className="usual" aria-pressed={!s.scene} onClick={() => set({ scene: undefined })}>
              None
            </button>
            {SCENES.map((x) => (
              <button key={x.id} type="button" aria-label={x.name} title={x.name} aria-pressed={s.scene === x.id} style={{ backgroundImage: `url("${x.url}")` }} onClick={() => set({ scene: x.id })} />
            ))}
          </div>
        </Fold>
      )}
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
      <BackdropEditor own value={s.backdrop} images={images} hasPicture={!!(s.backgroundAssetId || s.scene || front.theme?.backgroundAssetId)} onChange={(backdrop) => set({ backdrop })} />
    </>
  );
}
