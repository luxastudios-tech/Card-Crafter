// The Front End tab: design what players see around the match in Homebrew
// Player (home screen, menus, extra pages, theme, collection, profile,
// settings and extra table looks). The canvas is the real screen renderer;
// handles on top move and resize the selected block. Saves `rules.frontEnd`
// (only that part of the rules).
import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, assetUrl, errorMessage } from "../api/client";
import type { Asset, Block, Card, FrontAction, FrontEnd, PlayerProfile, Screen, SetupSnapshot, TableBox } from "../api/types";
import { ImageSelect, useAssetsRefresh } from "../components/ImageSelect";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { ColorInput } from "../setup/controls";
import { useApp } from "../state/AppContext";
import { boxStyle } from "../table/TableRenderer";
import { ActionEditor, ButtonStyleEditor, CardPicker, FontSelect, MenuItemsEditor, col } from "../frontend/controls";
import { FrontEndShell, type PlayerPage } from "../frontend/FrontEndShell";
import { RewardsPreview } from "./Rewards";
import { TournamentsPreview } from "../progression/TournamentsView";
import { WhatsNewPage, changesAsPreview } from "../progression/WhatsNew";
import { BackdropEditor, BlockMotionEditor, ImageMotionEditor, SceneryEditor, TransitionEditor } from "../frontend/MotionEditors";
import { BLOCK_LABELS, FRONT_PRESETS, clampBox, describeAction, newBlock, newScreen, newTableLook, presetFrontEnd, snapBox, startScreen, withFrontEnd, type FrontPresetId } from "../frontend/model";
import { FrontRoot, ScreenView, useStoredState, type FrontHost } from "../frontend/ScreenRenderer";
import { BoxFields, NumberField } from "./TableDesigner";
import { loadTestCollection } from "./PackTest";

const HISTORY = 100;
type Tab = "screens" | "theme" | "menu" | "options" | "looks" | "preview";
const TABS: { id: Tab; label: string }[] = [
  { id: "screens", label: "Screens" },
  { id: "theme", label: "Theme" },
  { id: "menu", label: "Menu bar" },
  { id: "options", label: "Collection, profile and settings" },
  { id: "looks", label: "Table looks" },
  { id: "preview", label: "Preview as player" },
];

/** Selection outline with a move area and a resize corner, on a 16:9 screen. */
function Handle({ box, label, selected, onSelect, onDrag }: { box: TableBox; label: string; selected: boolean; onSelect: () => void; onDrag: (b: TableBox, done: boolean) => void }) {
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

export function FrontEndStudio() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const [doc, setDoc] = useState<FrontEnd>({});
  const [past, setPast] = useState<FrontEnd[]>([]);
  const [future, setFuture] = useState<FrontEnd[]>([]);
  const [dirty, setDirty] = useState(false);
  const [tab, setTab] = useState<Tab>("screens");
  const [screenId, setScreenId] = useState<string | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [drag, setDrag] = useState<FrontEnd | null>(null);
  const [clip, setClip] = useState<Block | null>(null);
  const [grid, setGrid] = useState(1);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Counts Play movement: a new number draws the screen afresh. */
  const [plays, setPlays] = useState(0);
  const [removing, setRemoving] = useState<Screen | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, c, a] = await Promise.all([api.getSetup(), api.listCards({}), api.listAssets()]);
      setSnap(s);
      setCards(c);
      setAssets(a);
      return s;
    } catch (e) {
      setError(errorMessage(e));
      return null;
    }
  }, []);

  useEffect(() => {
    if (!project) return;
    void load().then((s) => {
      if (!s) return;
      setDoc(s.rules.frontEnd ?? {});
      setScreenId(startScreen(s.rules.frontEnd)?.id ?? null);
    });
  }, [project, load]);

  // Cards created or changed elsewhere show up when the window comes back.
  useEffect(() => {
    const h = () => void api.listCards({}).then(setCards).catch(() => undefined);
    window.addEventListener("focus", h);
    return () => window.removeEventListener("focus", h);
  }, []);

  useEffect(() => {
    if (!dirty) return;
    const h = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", h);
    return () => window.removeEventListener("beforeunload", h);
  }, [dirty]);

  const commit = useCallback(
    (next: FrontEnd) => {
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

  const screens = doc.screens ?? [];
  const screen = screens.find((s) => s.id === screenId) ?? screens[0];
  const blocks = screen?.blocks ?? [];
  const block = blocks.find((b) => b.id === sel);

  const setScreen = (id: string, patch: Partial<Screen>, base = doc): FrontEnd => ({ ...base, screens: (base.screens ?? []).map((s) => (s.id === id ? { ...s, ...patch } : s)) });
  const setBlock = (bid: string, patch: Partial<Block>, base = doc): FrontEnd => {
    if (!screen) return base;
    const s = base.screens?.find((x) => x.id === screen.id);
    return setScreen(screen.id, { blocks: (s?.blocks ?? []).map((b) => (b.id === bid ? ({ ...b, ...patch } as Block) : b)) }, base);
  };
  const addBlock = (b: Block) => {
    if (!screen) return;
    commit(setScreen(screen.id, { blocks: [...blocks, b] }));
    setSel(b.id);
  };

  const keys = useRef({ undo, redo, copy: () => {}, paste: () => {} });
  keys.current = {
    undo,
    redo,
    copy: () => block && setClip(block),
    paste: () => {
      if (!clip || !screen) return;
      const fresh = newBlock(clip.kind, screen, doc);
      addBlock({ ...clip, id: fresh.id, name: `${clip.name || "Block"} copy`, box: clampBox({ ...clip.box, x: clip.box.x + 2, y: clip.box.y + 2 }) } as Block);
    },
  };
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || (e.target as HTMLElement)?.closest?.("input, textarea, select")) return;
      const k = e.key.toLowerCase();
      if (k === "z") {
        e.preventDefault();
        if (e.shiftKey) keys.current.redo();
        else keys.current.undo();
      } else if (k === "y") {
        e.preventDefault();
        keys.current.redo();
      } else if (k === "c") keys.current.copy();
      else if (k === "v") keys.current.paste();
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);

  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const [previewProfile, setPreviewProfile] = useStoredState<PlayerProfile>(`front-preview-profile:${project?.summary.id ?? ""}`, { name: "" });
  const [ownership, setOwnership] = useState<FrontHost["ownership"]>(null);
  useEffect(() => {
    if (!project || !snap?.rules.packs?.enabled) {
      setOwnership(null);
      return;
    }
    void api
      .testPackStatus(loadTestCollection(project.summary.id))
      .then((s) => setOwnership(s.cards))
      .catch(() => setOwnership(null));
  }, [project, snap, tab]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return <p className="muted">{error ?? "Loading…"}</p>;

  const images = assets.filter((a) => a.mime.startsWith("image/"));
  const shown = drag ?? doc;
  const shownScreen = shown.screens?.find((s) => s.id === screen?.id);
  const gameName = project.summary.name;
  const designHost: FrontHost = { gameName, snap, cards: cardMap, profile: previewProfile, ownership, run: () => {}, designing: true };

  const save = async () => {
    setStatus(null);
    try {
      const latest = await api.getSetup();
      await api.saveRules(withFrontEnd(latest.rules, doc));
      const s = await load();
      if (s) setDoc(s.rules.frontEnd ?? {});
      setDirty(false);
      setStatus({ kind: "success", text: doc.enabled ? "Front end saved. Homebrew Player shows it in the next published version." : "Front end saved. Turn it on to show it in Homebrew Player." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    }
  };

  const dragTo = (bid: string) => (b: TableBox, done: boolean) => {
    const next = setBlock(bid, { box: snapBox(b, grid) });
    if (done) {
      setDrag(null);
      commit(next);
    } else setDrag(next);
  };

  // ------------------------------------------------------------ properties

  let properties;
  if (block && screen) {
    const b = block;
    const set = (patch: Partial<Block>) => commit(setBlock(b.id, patch));
    const move = (by: number) => {
      const i = blocks.findIndex((x) => x.id === b.id);
      const j = i + by;
      if (i < 0 || j < 0 || j >= blocks.length) return;
      const next = [...blocks];
      [next[i], next[j]] = [next[j], next[i]];
      commit(setScreen(screen.id, { blocks: next }));
    };
    properties = (
      <div className="stack" role="group" aria-label="Block properties">
        <h3>{BLOCK_LABELS[b.kind]}</h3>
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
            <ActionEditor value={b.action} onChange={(action) => set({ action } as Partial<Block>)} front={doc} snap={snap} />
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
            <MenuItemsEditor items={b.items} onChange={(items) => set({ items } as Partial<Block>)} front={doc} snap={snap} />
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
          <button type="button" onClick={() => move(1)}>
            Bring forward
          </button>
          <button type="button" onClick={() => move(-1)}>
            Send backward
          </button>
          <button
            type="button"
            onClick={() => addBlock({ ...structuredClone(b), id: newBlock(b.kind, screen, doc).id, name: `${b.name || "Block"} copy`, box: clampBox({ ...b.box, x: b.box.x + 2, y: b.box.y + 2 }) } as Block)}
          >
            Duplicate
          </button>
          <button
            type="button"
            className="danger"
            onClick={() => {
              commit(setScreen(screen.id, { blocks: blocks.filter((x) => x.id !== b.id) }));
              setSel(null);
            }}
          >
            Delete
          </button>
        </div>
      </div>
    );
  } else if (screen) {
    const s = screen;
    const set = (patch: Partial<Screen>) => commit(setScreen(s.id, patch));
    properties = (
      <div className="stack" role="group" aria-label="Screen properties">
        <h3>Screen</h3>
        <label>
          Name
          <input aria-label="Screen name" maxLength={60} value={s.name} onChange={(e) => set({ name: e.target.value })} />
        </label>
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
        <BackdropEditor own value={s.backdrop} images={images} hasPicture={!!(s.backgroundAssetId || doc.theme?.backgroundAssetId)} onChange={(backdrop) => set({ backdrop })} />
        <TransitionEditor value={s.transition} inherit="As the theme says" onChange={(transition) => set({ transition })} />
        <label className="check">
          <input type="checkbox" checked={!!s.showMenu} onChange={(e) => set({ showMenu: e.target.checked })} />
          Show the menu bar on this screen
        </label>
        {(doc.startScreen || screens[0]?.id) === s.id ? (
          <p className="small muted">The game opens on this screen.</p>
        ) : (
          <button type="button" onClick={() => commit({ ...doc, startScreen: s.id })}>
            Open the game on this screen
          </button>
        )}
        <p className="small muted">Click a block on the canvas to change it, or add one with the toolbar.</p>
      </div>
    );
  }

  // ------------------------------------------------------------ tabs

  let body;
  if (tab === "screens") {
    const handles = shownScreen && (
      <div className="designer-overlay" onPointerDown={() => setSel(null)}>
        {(shownScreen.blocks ?? []).map((b) => (
          <Handle key={b.id} box={b.box} label={b.name || b.id} selected={sel === b.id} onSelect={() => setSel(b.id)} onDrag={dragTo(b.id)} />
        ))}
      </div>
    );
    body = (
      <>
        <div className="designer-toolbar row wrap" role="toolbar" aria-label="Screen tools">
          <label>
            Start from
            <select
              aria-label="Start from a preset"
              value=""
              onChange={(e) => {
                if (!e.target.value) return;
                const next = presetFrontEnd(e.target.value as FrontPresetId, doc, snap.rules, cards.filter((c) => !c.deletedAt).map((c) => c.id));
                commit(next);
                setScreenId("home");
                setSel(null);
              }}
            >
              <option value="">Choose a preset…</option>
              {FRONT_PRESETS.map((p) => (
                <option key={p.id} value={p.id} title={p.description}>
                  {p.name}
                </option>
              ))}
            </select>
          </label>
          {screen &&
            (Object.keys(BLOCK_LABELS) as Block["kind"][]).map((k) => (
              <button key={k} type="button" onClick={() => addBlock(newBlock(k, screen, doc))}>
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
          {screen && (
            <button type="button" title="Show the screen appear again" onClick={() => setPlays((n) => n + 1)}>
              Play movement
            </button>
          )}
        </div>
        <div className="designer-layout">
          <aside className="panel stack designer-layers" aria-label="Screens">
            <h3>Screens</h3>
            <ul className="plain-list">
              {screens.map((s) => (
                <li key={s.id} className="row">
                  <button
                    type="button"
                    className="link"
                    aria-pressed={screen?.id === s.id}
                    onClick={() => {
                      setScreenId(s.id);
                      setSel(null);
                    }}
                  >
                    {s.name}
                  </button>
                  {(doc.startScreen || screens[0]?.id) === s.id && <span className="muted small"> start</span>}
                  <span className="spacer" />
                  <button type="button" className="small danger" aria-label={`Delete ${s.name}`} onClick={() => setRemoving(s)}>
                    ×
                  </button>
                </li>
              ))}
            </ul>
            <button
              type="button"
              onClick={() => {
                const s = newScreen(doc, screens.length === 0 ? "Home" : "New screen");
                commit({ ...doc, screens: [...screens, s], startScreen: doc.startScreen || s.id });
                setScreenId(s.id);
                setSel(null);
              }}
            >
              Add a screen
            </button>
            {screen && (
              <button
                type="button"
                onClick={() => {
                  const s = { ...structuredClone(screen), id: newScreen(doc).id, name: `${screen.name} copy` };
                  commit({ ...doc, screens: [...screens, s] });
                  setScreenId(s.id);
                }}
              >
                Duplicate screen
              </button>
            )}
            {screen && (
              <>
                <h3>On this screen</h3>
                <ul className="plain-list">
                  {[...blocks].reverse().map((b) => (
                    <li key={b.id}>
                      <button type="button" className="link" aria-pressed={sel === b.id} onClick={() => setSel(b.id)}>
                        {b.name || b.id}
                      </button>
                      <span className="muted small">
                        {" "}
                        {BLOCK_LABELS[b.kind].toLowerCase()}
                        {b.hidden ? ", hidden" : ""}
                        {b.kind === "button" ? `: ${describeAction(b.action, doc)}` : ""}
                      </span>
                    </li>
                  ))}
                </ul>
              </>
            )}
          </aside>
          <div className="front-canvas">
            {screen && shownScreen ? (
              <FrontRoot front={shown}>
                <ScreenView key={`${shownScreen.id}-${plays}`} screen={shownScreen} front={shown} host={designHost} overlay={handles} />
              </FrontRoot>
            ) : (
              <div className="panel stack">
                <p>No screens yet. Start from a preset, or add a screen and place blocks on it.</p>
              </div>
            )}
          </div>
          {properties && <aside className="panel designer-properties">{properties}</aside>}
        </div>
      </>
    );
  } else if (tab === "theme") {
    const t = doc.theme ?? {};
    const set = (patch: Partial<NonNullable<FrontEnd["theme"]>>) => {
      const next = { ...t, ...patch };
      for (const k of Object.keys(next) as (keyof typeof next)[]) if (next[k] === undefined) delete next[k];
      commit({ ...doc, theme: Object.keys(next).length ? next : undefined });
    };
    body = (
      <div className="grid-2">
        <section className="panel stack" aria-label="Theme">
          <h3>Look</h3>
          <div className="row wrap">
            <ColorInput label="Background color" value={t.backgroundColor ?? ""} onChange={(v) => set({ backgroundColor: col(v) })} />
            <ColorInput label="Text color" value={t.textColor ?? ""} onChange={(v) => set({ textColor: col(v) })} />
            <ColorInput label="Highlight color" value={t.accentColor ?? ""} onChange={(v) => set({ accentColor: col(v) })} />
          </div>
          <div className="row wrap">
            <ColorInput label="Panel color" value={t.panelColor ?? ""} onChange={(v) => set({ panelColor: col(v) })} />
            <ColorInput label="Panel outline" value={t.panelBorderColor ?? ""} onChange={(v) => set({ panelBorderColor: col(v) })} />
          </div>
          <label>
            Background image
            <ImageSelect label="Theme background" kind="backgrounds" value={t.backgroundAssetId ?? null} images={images} onChange={(id) => set({ backgroundAssetId: id ?? undefined })} />
          </label>
          {t.backgroundAssetId && (
            <label>
              Fit
              <select aria-label="Theme background fit" value={t.backgroundFit ?? "cover"} onChange={(e) => set({ backgroundFit: e.target.value as "cover" })}>
                <option value="cover">Fill the window</option>
                <option value="contain">Show the whole image</option>
                <option value="tile">Repeat</option>
              </select>
            </label>
          )}
          <label>
            Logo
            <ImageSelect label="Logo" kind="artwork" value={t.logoAssetId ?? null} images={images} emptyLabel="None (show the game's name)" onChange={(id) => set({ logoAssetId: id ?? undefined })} />
          </label>
          <FontSelect label="Font" value={t.fontAssetId} assets={assets} onChange={(fontAssetId) => set({ fontAssetId })} />
          <FontSelect label="Heading font" value={t.headingFontAssetId} assets={assets} onChange={(headingFontAssetId) => set({ headingFontAssetId })} />
          <label>
            Installed font name (used when no font file is chosen)
            <input aria-label="Installed font name" maxLength={60} value={t.fontFamily ?? ""} onChange={(e) => set({ fontFamily: e.target.value || undefined })} />
          </label>
          <ButtonStyleEditor value={t.button} onChange={(button) => set({ button })} images={images} title="Buttons" theme />
          <h3>Movement</h3>
          <TransitionEditor value={doc.transition} onChange={(transition) => commit({ ...doc, transition })} />
          <BackdropEditor value={t.backdrop} images={images} hasPicture={!!t.backgroundAssetId} onChange={(backdrop) => set({ backdrop })} />
          <p className="small muted">Players who turn animations off, or whose computer asks for less motion, see everything standing still. Blocks have their own movement on the Screens tab.</p>
        </section>
        <section className="panel stack" aria-label="Theme preview">
          <h3>Preview</h3>
          <FrontRoot front={doc}>
            <ScreenView
              screen={screen ?? { id: "sample", name: "Sample", blocks: [newBlock("title", { id: "s", name: "s" }, doc), { ...newBlock("menu", { id: "s", name: "s" }, doc), id: "menu" }] }}
              front={doc}
              host={designHost}
            />
          </FrontRoot>
        </section>
      </div>
    );
  } else if (tab === "menu") {
    const m = doc.menu;
    body = (
      <section className="panel stack" aria-label="Menu bar">
        <p className="muted">A row of buttons shown on every screen that turns it on (Screen properties), and on the built-in screens if you like.</p>
        {!m ? (
          <button type="button" onClick={() => commit({ ...doc, menu: { items: [{ label: "Home", action: startScreen(doc) ? { type: "screen", screenId: startScreen(doc)!.id } : { type: "back" } }], onBuiltIn: true } })}>
            Add a menu bar
          </button>
        ) : (
          <>
            <div className="row wrap">
              <label>
                Position
                <select aria-label="Menu bar position" value={m.position ?? "top"} onChange={(e) => commit({ ...doc, menu: { ...m, position: e.target.value as "top" } })}>
                  <option value="top">Top</option>
                  <option value="bottom">Bottom</option>
                  <option value="left">Left side</option>
                </select>
              </label>
              <ColorInput label="Bar color" value={m.color ?? ""} onChange={(v) => commit({ ...doc, menu: { ...m, color: col(v) } })} />
            </div>
            <label className="check">
              <input type="checkbox" checked={!!m.onBuiltIn} onChange={(e) => commit({ ...doc, menu: { ...m, onBuiltIn: e.target.checked } })} />
              Also show it on Play, Decks, Collection, Profile and Settings
            </label>
            <MenuItemsEditor items={m.items} onChange={(items) => commit({ ...doc, menu: { ...m, items } })} front={doc} snap={snap} />
            <button type="button" className="danger" onClick={() => commit({ ...doc, menu: undefined })}>
              Remove the menu bar
            </button>
          </>
        )}
      </section>
    );
  } else if (tab === "options") {
    const c = doc.collection ?? {};
    const p = doc.profile ?? {};
    const st = doc.settings ?? {};
    const setC = (patch: Partial<NonNullable<FrontEnd["collection"]>>) => commit({ ...doc, collection: { ...c, ...patch } });
    const setP = (patch: Partial<NonNullable<FrontEnd["profile"]>>) => commit({ ...doc, profile: { ...p, ...patch } });
    const setS = (patch: Partial<NonNullable<FrontEnd["settings"]>>) => commit({ ...doc, settings: { ...st, ...patch } });
    const titlesText = (p.titles ?? []).join("\n");
    body = (
      <div className="grid-2">
        <section className="panel stack" aria-label="Collection options">
          <h3>Collection</h3>
          <p className="muted small">{snap.rules.packs?.enabled ? "Cards a player has not pulled from a pack are locked." : "This game has no card packs, so every card is unlocked."}</p>
          <label>
            Cards the player does not have
            <select aria-label="Locked cards" value={c.locked ?? "greyed"} onChange={(e) => setC({ locked: e.target.value as "greyed" })}>
              <option value="greyed">Shown faded</option>
              <option value="silhouette">Shown as a card back with the name</option>
              <option value="hidden">Not shown</option>
            </select>
          </label>
          <label className="check">
            <input type="checkbox" checked={c.showCounts ?? true} onChange={(e) => setC({ showCounts: e.target.checked })} />
            Show how many copies the player has
          </label>
          <label className="check">
            <input type="checkbox" checked={c.showCompletion ?? true} onChange={(e) => setC({ showCompletion: e.target.checked })} />
            Show how much of the collection is complete
          </label>
          <NumberField label="Card height (pixels)" value={c.cardSize ?? 180} min={80} max={400} step={10} onChange={(v) => setC({ cardSize: Math.min(400, Math.max(80, v)) })} />
        </section>
        <section className="panel stack" aria-label="Profile options">
          <h3>Profile</h3>
          <label className="check">
            <input type="checkbox" checked={p.enabled ?? true} onChange={(e) => setP({ enabled: e.target.checked })} />
            Players have a profile (name and avatar)
          </label>
          <p className="muted small">The name and avatar show on the player badge and at the table. They are kept on the player's computer and will carry over to online play later.</p>
          <div className="stack">
            <span>Avatars to pick from</span>
            <ul className="front-avatar-choices" aria-label="Avatars offered">
              {(p.avatarAssetIds ?? []).map((a) => (
                <li key={a}>
                  <img className="front-avatar-thumb" src={assetUrl(a)} alt="" />
                  <span className="small">{images.find((i) => i.id === a)?.originalFilename ?? "Missing image"}</span>
                  <button type="button" className="small danger" aria-label={`Remove avatar ${images.find((i) => i.id === a)?.originalFilename ?? a}`} onClick={() => setP({ avatarAssetIds: (p.avatarAssetIds ?? []).filter((x) => x !== a) })}>
                    ×
                  </button>
                </li>
              ))}
            </ul>
            <ImageSelect label="Add an avatar" kind="artwork" value={null} images={images.filter((i) => !(p.avatarAssetIds ?? []).includes(i.id))} emptyLabel="Add an avatar…" onChange={(id) => id && setP({ avatarAssetIds: [...(p.avatarAssetIds ?? []), id] })} />
          </div>
          <label className="check">
            <input type="checkbox" checked={p.cardAvatars ?? true} onChange={(e) => setP({ cardAvatars: e.target.checked })} />
            A card the player has can be their avatar
          </label>
          <label className="check">
            <input type="checkbox" checked={!!p.favoriteCard} onChange={(e) => setP({ favoriteCard: e.target.checked })} />
            Players pick a favorite card
          </label>
          <label>
            Titles players can pick (one per line)
            <textarea
              aria-label="Titles"
              rows={4}
              key={titlesText}
              defaultValue={titlesText}
              onBlur={(e) => {
                const titles = [...new Set(e.target.value.split("\n").map((x) => x.trim()).filter(Boolean))];
                if (titles.join("\n") !== titlesText) setP({ titles: titles.length ? titles : undefined });
              }}
            />
          </label>
        </section>
        <section className="panel stack" aria-label="Settings options">
          <h3>Settings players get</h3>
          <label className="check">
            <input type="checkbox" checked={st.animations ?? true} onChange={(e) => setS({ animations: e.target.checked })} />
            Turn table animations on or off
          </label>
          <label className="check">
            <input type="checkbox" checked={st.hoverZoom ?? true} onChange={(e) => setS({ hoverZoom: e.target.checked })} />
            Turn enlarging cards on or off
          </label>
          <label className="check">
            <input type="checkbox" checked={st.tableLook ?? true} onChange={(e) => setS({ tableLook: e.target.checked })} />
            Pick a table look (when the game has more than one)
          </label>
        </section>
      </div>
    );
  } else if (tab === "looks") {
    const looks = doc.tableLooks ?? [];
    body = (
      <section className="panel stack" aria-label="Table looks">
        <p className="muted">
          The main table is the one in Game setup &gt; Table. Extra looks are other designs of the same table that players can pick in Settings (a different background, playmat, card back or layout). Each is edited in the table designer.
        </p>
        {dirty && looks.length > 0 && <Notice kind="info">Save the front end before opening a new look in the table designer.</Notice>}
        <ul className="plain-list stack">
          {looks.map((l) => (
            <li key={l.id} className="row wrap">
              <input aria-label={`Look name ${l.name}`} maxLength={60} value={l.name} onChange={(e) => commit({ ...doc, tableLooks: looks.map((x) => (x.id === l.id ? { ...x, name: e.target.value } : x)) })} />
              <Link className="button-link" to={`/table-designer?look=${encodeURIComponent(l.id)}`}>
                Open in the table designer
              </Link>
              <button type="button" onClick={() => commit({ ...doc, tableLooks: [...looks, { ...newTableLook(doc, l.table, `${l.name} copy`) }] })}>
                Duplicate
              </button>
              <button type="button" className="danger" onClick={() => commit({ ...doc, tableLooks: looks.filter((x) => x.id !== l.id) })}>
                Delete
              </button>
            </li>
          ))}
        </ul>
        <button type="button" disabled={looks.length >= 12} onClick={() => commit({ ...doc, tableLooks: [...looks, newTableLook(doc, snap.rules.table, `Table look ${looks.length + 1}`)] })}>
          Add a look (a copy of the main table)
        </button>
      </section>
    );
  } else {
    body = (
      <div className="stack">
        <p className="muted small">
          Click through the front end the way a player will. Your profile here is a test profile, and the collection is the one in Pack test. Play, Decks and Open packs open Homebrew's own screens in Homebrew Player.
          {dirty ? " The preview shows your unsaved changes." : ""}
        </p>
        {(doc.screens ?? []).length === 0 ? (
          <Notice>Add a screen first.</Notice>
        ) : (
          <div className="front-preview">
            <FrontEndShell
              key={JSON.stringify(doc).length}
              front={doc}
              snap={{ ...snap, rules: { ...snap.rules, frontEnd: doc } }}
              cards={cards}
              gameName={gameName}
              gameKey={project.summary.id}
              profile={previewProfile}
              saveProfile={async (p) => {
                setPreviewProfile(p);
                return p;
              }}
              ownership={ownership}
              renderBuiltIn={(page, action) => <BuiltInStandIn page={page} action={action} />}
              music={false}
              onQuit={() => setStatus({ kind: "success", text: "Quit closes Homebrew Player. The preview stays open." })}
            />
          </div>
        )}
      </div>
    );
  }

  return (
    <div className="stack front-studio">
      <PageHeader
        title="Front End"
        subtitle="Design what players see around the match in Homebrew Player: the home screen, menus, extra pages, the look, the collection, profiles and table looks."
        actions={
          <div className="row wrap">
            <button type="button" onClick={undo} disabled={!past.length} title="Undo (Ctrl+Z)">
              Undo
            </button>
            <button type="button" onClick={redo} disabled={!future.length} title="Redo (Ctrl+Y)">
              Redo
            </button>
            <button
              type="button"
              disabled={!dirty}
              onClick={() => {
                setDoc(snap.rules.frontEnd ?? {});
                setPast([]);
                setFuture([]);
                setDirty(false);
                setSel(null);
              }}
            >
              Discard changes
            </button>
            <button type="button" className="primary" disabled={!dirty} onClick={() => void save()}>
              Save front end
            </button>
          </div>
        }
      />
      {error && <Notice kind="error">{error}</Notice>}
      <label className="check">
        <input type="checkbox" checked={!!doc.enabled} onChange={(e) => commit({ ...doc, enabled: e.target.checked })} />
        Show this front end in Homebrew Player (off: the Player's plain screens)
      </label>
      {doc.enabled && screens.length === 0 && <Notice kind="warning">The front end is on but has no screens. Start from a preset or add a home screen before saving.</Notice>}
      {status && <Notice kind={status.kind}>{status.text}</Notice>}
      <div className="segmented" role="tablist" aria-label="Front end parts">
        {TABS.map((t) => (
          <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} aria-pressed={tab === t.id} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      {body}
      {removing && (
        <ConfirmDialog
          title="Delete screen"
          message={`Delete the screen "${removing.name}"? Buttons that open it must be changed before the front end can be saved.`}
          confirmLabel="Delete"
          danger
          onCancel={() => setRemoving(null)}
          onConfirm={() => {
            const rest = screens.filter((s) => s.id !== removing.id);
            commit({ ...doc, screens: rest, startScreen: doc.startScreen === removing.id ? rest[0]?.id : doc.startScreen });
            if (screenId === removing.id) setScreenId(rest[0]?.id ?? null);
            setRemoving(null);
            setSel(null);
          }}
        />
      )}
    </div>
  );
}

/** What Play, Decks and Open packs open in the Player, said in the preview. */
function BuiltInStandIn({ page, action }: { page: PlayerPage; action: FrontAction }) {
  if (page === "goals" || page === "looks") return <RewardsPreview page={page} />;
  if (page === "whatsNew")
    return (
      <div className="stack">
        <p className="muted">What changed since you last published, the way players will see it.</p>
        <WhatsNewPage load={changesAsPreview} />
      </div>
    );
  if (page === "tournaments")
    return <TournamentsPreview />;
  if (page === "stats") return <p>In Homebrew Player this shows the player&apos;s record: matches won and lost, by deck and opponent, and the cards they play most.</p>;
  const where = page === "play" ? { to: "/game", name: "Game Studio" } : page === "decks" ? { to: "/decks", name: "the Deck Builder" } : page === "limited" ? { to: "/limited-test", name: "Sealed & draft test" } : { to: "/pack-test", name: "Pack test" };
  const what =
    page === "play"
      ? action.type === "play" && action.mode === "computer"
        ? "the match setup with the computer as Player 2"
        : action.type === "play" && action.mode === "hotseat"
          ? "the match setup for two players on one device"
          : "the match setup"
      : page === "decks"
        ? "the player's decks"
        : page === "limited"
          ? "the game's sealed and draft events"
          : "the card packs to open";
  return (
    <div className="stack">
      <p>In Homebrew Player this opens {what}, in your theme.</p>
      <p>
        <Link to={where.to}>Try it in {where.name}</Link>
      </p>
    </div>
  );
}
