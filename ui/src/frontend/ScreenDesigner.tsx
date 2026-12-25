// The designer for one screen: things to drag onto it, the canvas with its
// blocks, what is on the screen, and the fields of the block or background
// picked. The Front End page, the campaign map, every stop's screen and the
// shops are designed with it.
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Asset, Block, BlockKind, Card, FrontEnd, Screen, SetupSnapshot, TableBox } from "../api/types";
import type { CampaignPart } from "../campaigns/types";
import type { GiftPart } from "../live/types";
import { Icon, type IconName } from "../components/icons";
import { applyStyle } from "../render/gameStyle";
import { boxStyle } from "../table/TableRenderer";
import { BackgroundFields, BlockProperties, Handle } from "./BlockEditor";
import { BLOCK_LABELS, GIFT_HELP, GIFT_LABELS, PART_HELP, PART_LABELS, PLAIN_BLOCKS, clampBox, describeAction, newBlock } from "./model";
import { FrontRoot, ScreenView, useStoredState, type FrontHost } from "./ScreenRenderer";
import { rest, type Grip, type Guides } from "./snapping";
import { usePalette } from "./usePalette";

const FULL: Partial<Record<CampaignPart, TableBox>> = {
  conversation: { x: 8, y: 58, w: 84, h: 36 },
  choices: { x: 25, y: 30, w: 50, h: 55 },
  rewards: { x: 20, y: 25, w: 60, h: 45 },
  goods: { x: 6, y: 20, w: 88, h: 62 },
  money: { x: 66, y: 4, w: 30, h: 8 },
  continue: { x: 36, y: 84, w: 28, h: 10 },
};
const GIFT_BOXES: Record<GiftPart, TableBox> = { name: { x: 15, y: 5, w: 70, h: 12 }, days: { x: 7, y: 26, w: 86, h: 40 }, note: { x: 10, y: 72, w: 80, h: 8 }, take: { x: 35, y: 83, w: 30, h: 11 } };
const GIFT_ICONS: Record<GiftPart, IconName> = { days: "grid", take: "gift", note: "message", name: "title" };

const BLOCK_ICONS: Record<BlockKind["kind"], IconName> = { image: "image", scenery: "scenery", text: "text", shape: "shape", button: "button", menu: "menu", title: "title", cards: "cards", profile: "person", collection: "grid", campaign: "map", gifts: "gift" };
const BLOCK_HINTS: Partial<Record<BlockKind["kind"], string>> = {
  image: "A picture from your game",
  scenery: "Swaying grass, trees, clouds, water, fire or mist",
  text: "Any words, with colors and icons",
  shape: "A panel or a circle to put things on",
  button: "Opens a screen, a match, a shop, a campaign…",
  menu: "A list of buttons",
  title: "Your logo or the game's name",
  cards: "Some of your cards on show",
  profile: "The player's picture and name",
  collection: "The player's cards, with search",
};
const PART_ICONS: Record<CampaignPart, IconName> = { conversation: "message", choices: "shuffle", rewards: "gift", goods: "shop", money: "coin", continue: "arrowRight", name: "title" };

type Piece = { kind: BlockKind["kind"] } | { part: CampaignPart } | { gift: GiftPart };
const labelOf = (p: Piece) => ("gift" in p ? GIFT_LABELS[p.gift] : "part" in p ? PART_LABELS[p.part] : BLOCK_LABELS[p.kind]);

export interface ScreenDesignerProps {
  screen: Screen;
  onChange: (s: Screen) => void;
  front: FrontEnd;
  snap: SetupSnapshot;
  cards: Card[];
  images: Asset[];
  host: FrontHost;
  /** Parts of a campaign's stop that can be placed here. */
  parts?: CampaignPart[];
  /** Parts of the daily gifts page that can be placed here. */
  gifts?: GiftPart[];
  /** Plain pieces that have no use on this screen. */
  without?: BlockKind["kind"][];
  /** The root's class where the screen is shown, for its fonts. */
  rootClass?: string;
  /** Drawn over the screen and under the handles, such as a map's stops. */
  over?: ReactNode;
  /** More buttons in the toolbar. */
  tools?: ReactNode;
  /** Above the things to add, such as the list of screens. */
  before?: ReactNode;
  /** The fields shown while no block is picked; missing: the background's. */
  fields?: ReactNode;
}

const typing = (e: KeyboardEvent) => !!(e.target as HTMLElement)?.closest?.("input, textarea, select, [contenteditable], [role=dialog]");
const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

export function ScreenDesigner({ screen, onChange, front, snap, cards, images, host, parts = [], gifts = [], without = [], rootClass, over, tools, before, fields }: ScreenDesignerProps) {
  const [sel, setSel] = useState<string | null>(null);
  const [drag, setDrag] = useState<Screen | null>(null);
  const [guides, setGuides] = useState<Guides | null>(null);
  const [grid, setGrid] = useStoredState("front-designer-grid", 1);
  /** Counts Play movement: a new number draws the screen afresh. */
  const [plays, setPlays] = useState(0);
  const [clip, setClip] = useState<Block | null>(null);
  const [locked, setLocked] = useState<Set<string>>(new Set());
  /** The block whose words are being typed on the canvas. */
  const [writing, setWriting] = useState<string | null>(null);
  /** A new piece on its way to the canvas. */
  const [flying, setFlying] = useState<{ piece: Piece; x: number; y: number; over: boolean } | null>(null);
  const canvas = useRef<HTMLDivElement>(null);
  const blocks = useMemo(() => screen.blocks ?? [], [screen.blocks]);
  const block = blocks.find((b) => b.id === sel);
  const shown = drag ?? screen;
  // As drawn, with the colors and fonts of the game's style filled in.
  const styled = useMemo(() => applyStyle({ ...front, screens: [shown] }, snap.rules.style), [front, shown, snap.rules.style]);

  const setBlock = (id: string, patch: Partial<Block>, base = screen): Screen => ({ ...base, blocks: (base.blocks ?? []).map((b) => (b.id === id ? ({ ...b, ...patch } as Block) : b)) });
  const add = (b: Block) => {
    // New scenery lies behind what is there, so it does not cover the buttons.
    onChange({ ...screen, blocks: b.kind === "scenery" ? [b, ...blocks] : [...blocks, b] });
    setSel(b.id);
  };
  const make = (p: Piece): Block => {
    if ("kind" in p) return newBlock(p.kind, screen, front);
    if ("gift" in p) return { ...newBlock("gifts", screen, front), name: GIFT_LABELS[p.gift], part: p.gift, box: GIFT_BOXES[p.gift] } as Block;
    const b = newBlock("campaign", screen, front);
    return { ...b, name: PART_LABELS[p.part], part: p.part, box: FULL[p.part] ?? b.box } as Block;
  };
  const copyOf = (b: Block): Block => ({ ...structuredClone(b), id: newBlock(b.kind, screen, front).id, name: `${b.name || "Block"} copy`.slice(0, 60), box: clampBox({ ...b.box, x: b.box.x + 2, y: b.box.y + 2 }) });
  const remove = (b: Block) => {
    onChange({ ...screen, blocks: blocks.filter((x) => x.id !== b.id) });
    setSel(null);
  };
  const lift = (b: Block, by: number) => {
    const i = blocks.indexOf(b);
    const j = i + by;
    if (j < 0 || j >= blocks.length) return;
    const next = [...blocks];
    [next[i], next[j]] = [next[j], next[i]];
    onChange({ ...screen, blocks: next });
  };

  // ------------------------------------------------------------ keys

  const keys = useRef<(e: KeyboardEvent) => void>(() => {});
  const settle = useRef(() => {});
  keys.current = (e) => {
    if (typing(e)) return;
    const k = e.key.toLowerCase();
    if (e.ctrlKey || e.metaKey) {
      if (k === "c" && block) setClip(block);
      else if (k === "v" && clip) add(copyOf(clip));
      else if (k === "d" && block) {
        e.preventDefault();
        add(copyOf(block));
      }
      return;
    }
    if (!block) return;
    if (e.key === "Escape") setSel(null);
    else if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      remove(block);
    } else if (ARROWS[e.key]) {
      e.preventDefault();
      const by = e.shiftKey ? 5 : grid || 0.5;
      const now = (drag?.blocks ?? blocks).find((b) => b.id === block.id)!.box;
      setDrag(setBlock(block.id, { box: clampBox({ ...now, x: now.x + ARROWS[e.key][0] * by, y: now.y + ARROWS[e.key][1] * by }) }));
    }
  };
  // Holding an arrow is one step for Undo.
  settle.current = () => {
    if (!drag || guides) return;
    setDrag(null);
    onChange(drag);
  };
  useEffect(() => {
    const down = (e: KeyboardEvent) => keys.current(e);
    const up = (e: KeyboardEvent) => ARROWS[e.key] && settle.current();
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
    };
  }, []);

  // ------------------------------------------------------------ dragging

  const others = (id: string | null) => blocks.filter((b) => b.id !== id && !b.hidden).map((b) => b.box);
  const dragTo = (id: string) => (b: TableBox, grip: Grip, done: boolean, free: boolean) => {
    const r = rest(b, grip, others(id), grid, free);
    const next = setBlock(id, { box: r.box });
    if (done) {
      setDrag(null);
      setGuides(null);
      onChange(next);
    } else {
      setDrag(next);
      setGuides(r.guides);
    }
  };

  /** Where a new piece would land under the pointer. */
  const landing = (b: Block, x: number, y: number) => {
    const s = canvas.current?.querySelector(".front-stage")?.getBoundingClientRect();
    if (!s || x < s.left || x > s.right || y < s.top || y > s.bottom) return null;
    const box = { ...b.box, x: ((x - s.left) / s.width) * 100 - b.box.w / 2, y: ((y - s.top) / s.height) * 100 - b.box.h / 2 };
    return rest(clampBox(box), "move", others(null), grid);
  };
  const pick = usePalette<Piece>({
    onMove: (piece, x, y) => {
      const l = landing(make(piece), x, y);
      setGuides(l?.guides ?? null);
      setFlying({ piece, x, y, over: !!l });
    },
    onDrop: (piece, x, y) => {
      const b = make(piece);
      const l = landing(b, x, y);
      if (l) add({ ...b, box: l.box });
    },
    onEnd: () => {
      setFlying(null);
      setGuides(null);
    },
  });
  const tile = (piece: Piece, icon: IconName, hint?: string, special = false) => (
    <button key={labelOf(piece)} type="button" className={`piece${special ? " special" : ""}`} title={hint} aria-label={`Add ${labelOf(piece).toLowerCase()}`} onPointerDown={pick(piece)} onClick={() => add(make(piece))}>
      <Icon name={icon} size={20} />
      <span>{labelOf(piece)}</span>
    </button>
  );
  const ghost = flying && make(flying.piece);
  const spot = flying && ghost ? landing(ghost, flying.x, flying.y) : null;

  // ------------------------------------------------------------ canvas

  const write = block && writing === block.id && (block.kind === "text" || block.kind === "button") ? block : null;
  const box = (shown.blocks ?? []).find((b) => b.id === sel)?.box;
  const quick = (icon: IconName, label: string, act: () => void, disabled = false) => (
    <button type="button" aria-label={label} title={label} disabled={disabled} onClick={act}>
      <Icon name={icon} size={15} />
    </button>
  );
  const overlay = (
    <>
      {over}
      <div className="designer-overlay" onPointerDown={() => setSel(null)}>
        {(shown.blocks ?? []).map((b) =>
          locked.has(b.id) && sel !== b.id ? null : (
            <Handle
              key={b.id}
              box={b.box}
              label={b.name || b.id}
              selected={sel === b.id}
              shade={b.hidden ? "off" : undefined}
              onSelect={() => setSel(b.id)}
              onDrag={dragTo(b.id)}
              onOpen={() => (b.kind === "text" || b.kind === "button") && setWriting(b.id)}
            />
          ),
        )}
        {guides?.x.map((x) => <span key={`x${x}`} className="designer-guide x" style={{ left: `${x}%` }} />)}
        {guides?.y.map((y) => <span key={`y${y}`} className="designer-guide y" style={{ top: `${y}%` }} />)}
        {spot && ghost && (
          <span className="designer-landing" style={boxStyle(spot.box)}>
            {labelOf(flying!.piece)}
          </span>
        )}
        {write && (
          <textarea
            key={write.id}
            className="designer-write"
            aria-label="Type here"
            autoFocus
            maxLength={write.kind === "text" ? 2000 : 60}
            style={{ ...boxStyle(write.box), fontSize: `${write.kind === "text" ? (write.size ?? 5) : (write.style?.textSize ?? front.theme?.button?.textSize ?? 3)}cqh` }}
            defaultValue={write.kind === "text" ? write.text : write.label}
            onPointerDown={(e) => e.stopPropagation()}
            onFocus={(e) => e.target.select()}
            onKeyDown={(e) => {
              if (e.key === "Escape" || (e.key === "Enter" && !(write.kind === "text" && e.shiftKey))) {
                e.preventDefault();
                e.currentTarget.blur();
              }
            }}
            onBlur={(e) => {
              const v = e.target.value;
              setWriting(null);
              if (v !== (write.kind === "text" ? write.text : write.label)) onChange(setBlock(write.id, (write.kind === "text" ? { text: v } : { label: v }) as Partial<Block>));
            }}
          />
        )}
        {block && box && !drag && !write && (
          <div className="designer-quick" role="toolbar" aria-label="The picked block" style={{ left: `${Math.min(80, box.x)}%`, ...(box.y > 9 ? { bottom: `calc(${100 - box.y}% + 9px)` } : box.y + box.h < 91 ? { top: `calc(${box.y + box.h}% + 9px)` } : { top: `calc(${box.y}% + 9px)`, marginLeft: 9 }) }} onPointerDown={(e) => e.stopPropagation()}>
            {quick("copy", "Duplicate", () => add(copyOf(block)))}
            {quick("front", "Bring forward", () => lift(block, 1), blocks[blocks.length - 1] === block)}
            {quick("back", "Send backward", () => lift(block, -1), blocks[0] === block)}
            {quick("centerX", "Center left to right", () => onChange(setBlock(block.id, { box: clampBox({ ...block.box, x: 50 - block.box.w / 2 }) })))}
            {quick("centerY", "Center top to bottom", () => onChange(setBlock(block.id, { box: clampBox({ ...block.box, y: 50 - block.box.h / 2 }) })))}
            {quick("trash", "Delete", () => remove(block))}
          </div>
        )}
      </div>
    </>
  );

  return (
    <div className="designer-layout front-designer">
      <aside className="stack designer-side">
        {before}
        <section className="panel stack tight designer-layers" aria-label="On this screen">
          <h3>On this screen</h3>
          <ul className="plain-list">
            {[...blocks].reverse().map((b) => (
              <li key={b.id} className={sel === b.id ? "picked" : undefined}>
                <button type="button" className="link" aria-pressed={sel === b.id} title={b.kind === "button" ? describeAction(b.action, front) : undefined} onClick={() => setSel(b.id)}>
                  {b.name || b.id}
                </button>
                <button type="button" className="icon" aria-label={`${b.hidden ? "Show" : "Hide"} ${b.name || b.id}`} aria-pressed={!!b.hidden} onClick={() => onChange(setBlock(b.id, { hidden: !b.hidden || undefined }))}>
                  <Icon name={b.hidden ? "eyeOff" : "eye"} size={14} />
                </button>
                <button
                  type="button"
                  className={`icon lock${locked.has(b.id) ? " on" : ""}`}
                  aria-label={`${locked.has(b.id) ? "Unlock" : "Lock"} ${b.name || b.id}`}
                  title="Locked blocks cannot be clicked on the canvas while you work on what lies over them"
                  onClick={() => setLocked((l) => (l.has(b.id) ? new Set([...l].filter((x) => x !== b.id)) : new Set([...l, b.id])))}
                >
                  {locked.has(b.id) ? "🔒" : "🔓"}
                </button>
              </li>
            ))}
            <li className={!block ? "picked" : undefined}>
              <button type="button" className="link" aria-pressed={!block} onClick={() => setSel(null)}>
                Background
              </button>
            </li>
          </ul>
        </section>
      </aside>
      <div className="stack tight front-canvas" ref={canvas}>
        <section className="pieces" aria-label="Add to the screen">
          {parts.map((p) => tile({ part: p }, PART_ICONS[p], PART_HELP[p], true))}
          {gifts.map((p) => tile({ gift: p }, GIFT_ICONS[p], GIFT_HELP[p], true))}
          {PLAIN_BLOCKS.filter((k) => !without.includes(k)).map((k) => tile({ kind: k }, BLOCK_ICONS[k], BLOCK_HINTS[k]))}
        </section>
        <div className="designer-toolbar row wrap" role="toolbar" aria-label="Screen tools">
          {tools}
          <label className="inline">
            Snap{" "}
            <select aria-label="Snap to grid" value={grid} onChange={(e) => setGrid(Number(e.target.value))}>
              <option value={0}>Off</option>
              <option value={1}>1%</option>
              <option value={2.5}>2.5%</option>
              <option value={5}>5%</option>
            </select>
          </label>
          <button type="button" title="Show the screen appear again. While you work: arrows nudge, Alt drags freely, Shift keeps the shape, Ctrl+D copies." onClick={() => setPlays((n) => n + 1)}>
            Play movement
          </button>
          <span className="spacer" />
          <span className="small muted">Click a piece above or drag it onto the screen. Double-click words to type.</span>
        </div>
        <FrontRoot front={styled} className={rootClass}>
          <ScreenView key={`${shown.id}-${plays}`} screen={styled.screens![0]} front={{ ...styled, screens: front.screens }} host={{ ...host, designing: true }} overlay={overlay} />
        </FrontRoot>
      </div>
      <aside className="panel designer-properties">
        {block ? (
          <BlockProperties key={block.id} block={block} set={(patch) => onChange(setBlock(block.id, patch))} front={front} snap={snap} cards={cards} images={images} />
        ) : (
          (fields ?? (
            <div className="stack" role="group" aria-label="Background">
              <h3>Background</h3>
              <BackgroundFields screen={screen} set={(patch) => onChange({ ...screen, ...patch })} front={front} images={images} />
              <p className="small muted">Click anything on the screen to change it.</p>
            </div>
          ))
        )}
      </aside>
      {flying && !flying.over && (
        <span className="piece flying" style={{ left: flying.x, top: flying.y }}>
          {labelOf(flying.piece)}
        </span>
      )}
    </div>
  );
}
