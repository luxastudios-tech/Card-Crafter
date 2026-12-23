// A designer for one screen on its own: the canvas with its blocks, what is
// on the screen, and the fields of the block or background picked. The
// campaign editor designs the map and every stop's screen with it.
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Asset, Block, Card, FrontEnd, Screen, SetupSnapshot, TableBox } from "../api/types";
import type { CampaignPart } from "../campaigns/types";
import { BackgroundFields, BlockProperties, Handle } from "./BlockEditor";
import { BLOCK_LABELS, PART_LABELS, PLAIN_BLOCKS, clampBox, newBlock, snapBox } from "./model";
import { FrontRoot, ScreenView, type FrontHost } from "./ScreenRenderer";

const FULL: Partial<Record<CampaignPart, TableBox>> = {
  conversation: { x: 8, y: 58, w: 84, h: 36 },
  choices: { x: 25, y: 30, w: 50, h: 55 },
  rewards: { x: 20, y: 25, w: 60, h: 45 },
  goods: { x: 6, y: 20, w: 88, h: 62 },
  money: { x: 66, y: 4, w: 30, h: 8 },
  continue: { x: 36, y: 84, w: 28, h: 10 },
};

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
  /** Drawn over the screen and under the handles, such as a map's stops. */
  over?: ReactNode;
  /** More buttons in the toolbar. */
  tools?: ReactNode;
}

export function ScreenDesigner({ screen, onChange, front, snap, cards, images, host, parts = [], over, tools }: ScreenDesignerProps) {
  const [sel, setSel] = useState<string | null>(null);
  const [drag, setDrag] = useState<Screen | null>(null);
  const [grid, setGrid] = useState(1);
  /** Counts Play movement: a new number draws the screen afresh. */
  const [plays, setPlays] = useState(0);
  const [clip, setClip] = useState<Block | null>(null);
  const blocks = screen.blocks ?? [];
  const block = blocks.find((b) => b.id === sel);
  const shown = drag ?? screen;

  const setBlock = (id: string, patch: Partial<Block>): Screen => ({ ...screen, blocks: blocks.map((b) => (b.id === id ? ({ ...b, ...patch } as Block) : b)) });
  const add = (b: Block) => {
    onChange({ ...screen, blocks: [...blocks, b] });
    setSel(b.id);
  };
  const addPart = (part: CampaignPart) => {
    const b = newBlock("campaign", screen, front);
    add({ ...b, name: PART_LABELS[part], part, box: FULL[part] ?? b.box } as Block);
  };
  const copyOf = (b: Block): Block => ({ ...structuredClone(b), id: newBlock(b.kind, screen, front).id, name: `${b.name || "Block"} copy`.slice(0, 60), box: clampBox({ ...b.box, x: b.box.x + 2, y: b.box.y + 2 }) });

  const keys = useRef({ copy: () => {}, paste: () => {} });
  keys.current = { copy: () => block && setClip(block), paste: () => clip && add(copyOf(clip)) };
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || (e.target as HTMLElement)?.closest?.("input, textarea, select")) return;
      if (e.key.toLowerCase() === "c") keys.current.copy();
      else if (e.key.toLowerCase() === "v") keys.current.paste();
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);

  const dragTo = (id: string) => (b: TableBox, done: boolean) => {
    const next = setBlock(id, { box: snapBox(b, grid) });
    if (done) {
      setDrag(null);
      onChange(next);
    } else setDrag(next);
  };
  const overlay = (
    <>
      {over}
      <div className="designer-overlay" onPointerDown={() => setSel(null)}>
        {(shown.blocks ?? []).map((b) => (
          <Handle key={b.id} box={b.box} label={b.name || b.id} selected={sel === b.id} onSelect={() => setSel(b.id)} onDrag={dragTo(b.id)} />
        ))}
      </div>
    </>
  );
  return (
    <>
      <div className="designer-toolbar row wrap" role="toolbar" aria-label="Screen tools">
        {tools}
        {parts.map((p) => (
          <button key={p} type="button" className="camp-tool" onClick={() => addPart(p)}>
            Add {PART_LABELS[p].toLowerCase()}
          </button>
        ))}
        {PLAIN_BLOCKS.map((k) => (
          <button key={k} type="button" onClick={() => add(newBlock(k, screen, front))}>
            Add {BLOCK_LABELS[k].toLowerCase()}
          </button>
        ))}
        <label>
          Snap
          <select aria-label="Snap to grid" value={grid} onChange={(e) => setGrid(Number(e.target.value))}>
            <option value={0}>Off</option>
            <option value={1}>1%</option>
            <option value={2.5}>2.5%</option>
            <option value={5}>5%</option>
          </select>
        </label>
        <button type="button" title="Show the screen appear again" onClick={() => setPlays((n) => n + 1)}>
          Play movement
        </button>
      </div>
      <div className="designer-layout">
        <aside className="panel stack designer-layers" aria-label="On this screen">
          <h3>On this screen</h3>
          <ul className="plain-list">
            <li>
              <button type="button" className="link" aria-pressed={!block} onClick={() => setSel(null)}>
                Background
              </button>
            </li>
            {[...blocks].reverse().map((b) => (
              <li key={b.id}>
                <button type="button" className="link" aria-pressed={sel === b.id} onClick={() => setSel(b.id)}>
                  {b.name || b.id}
                </button>
                {b.hidden && <span className="muted small"> hidden</span>}
              </li>
            ))}
          </ul>
        </aside>
        <div className="front-canvas">
          <FrontRoot front={front}>
            <ScreenView key={plays} screen={shown} front={front} host={{ ...host, designing: true }} overlay={overlay} />
          </FrontRoot>
        </div>
        <aside className="panel designer-properties">
          {block ? (
            <BlockProperties
              block={block}
              set={(patch) => onChange(setBlock(block.id, patch))}
              front={front}
              snap={snap}
              cards={cards}
              images={images}
              onMove={(by) => {
                const i = blocks.indexOf(block);
                const j = i + by;
                if (j < 0 || j >= blocks.length) return;
                const next = [...blocks];
                [next[i], next[j]] = [next[j], next[i]];
                onChange({ ...screen, blocks: next });
              }}
              onDuplicate={() => add(copyOf(block))}
              onDelete={() => {
                onChange({ ...screen, blocks: blocks.filter((b) => b.id !== block.id) });
                setSel(null);
              }}
            />
          ) : (
            <div className="stack" role="group" aria-label="Background">
              <h3>Background</h3>
              <BackgroundFields screen={screen} set={(patch) => onChange({ ...screen, ...patch })} front={front} images={images} />
              <p className="small muted">Click a block on the canvas to change it, or add one with the toolbar.</p>
            </div>
          )}
        </aside>
      </div>
    </>
  );
}
