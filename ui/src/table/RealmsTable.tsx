// The "Realms" table: the whole match on one screen. Homebrew draws it from
// the game's own zones, resources and rules, at any window size; the creator
// picks its background and colors, not the position of every zone. Zones keep
// the areas the rules give them: "main" zones are rows across the table,
// "side" zones are piles at the right, "edge" zones are hands. Presentation
// only, like the rest of the table renderer.
import { createContext, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from "react";
import { assetUrl } from "../api/client";
import type { MatchView, MatchZoneView, TableLayout } from "../api/types";
import { useSize } from "../hub/Scaled";
import { backingUrl } from "../hub/scenes";
import type { Backing } from "../hub/types";
import { matStyle, useDress } from "../progression/lookArt";
import { playerName } from "../routes/TestBench";
import { onBoard, tableZones } from "./board";
import { PlayerInfo, TableZone, zoneArea, zoneDisplay, type TableCtx } from "./TableRenderer";

/** The picture of the person playing, wherever in the Player the table opens. */
export const PlayerFace = createContext<ReactNode>(null);

/** Behind the table when neither the game nor the match says anything. */
const USUAL_SCENE = "dawn";

const isSet = (b: Backing | undefined) => !!(b?.imageAssetId || b?.scene);

/**
 * What lies behind the match: the match's own background (its campaign's or
 * event's), else the game's table, else a picture Homebrew brings. Null: the
 * table is a plain color.
 */
export function tableBackdrop(layout: TableLayout | undefined, match: Backing | undefined): string | null {
  if (isSet(match)) return backingUrl(match, USUAL_SCENE);
  const t = layout?.theme;
  if (t?.backgroundAssetId) return assetUrl(t.backgroundAssetId);
  if (t?.backgroundScene) return backingUrl({ scene: t.backgroundScene }, USUAL_SCENE);
  return t?.backgroundColor ? null : backingUrl(undefined, USUAL_SCENE);
}

/** The layout with a match's own background in place of the table's, for the tables drawn the other ways. */
export function withBackdrop(layout: TableLayout | undefined, match: Backing | undefined): CSSProperties {
  if (!isSet(match) || layout?.mode === "realms") return {};
  return { ["--table-bg-image" as string]: `url("${backingUrl(match, USUAL_SCENE)}")`, ["--table-bg-size" as string]: "cover", ["--table-bg-repeat" as string]: "no-repeat" };
}

// ------------------------------------------------------------ fitting cards

const ASPECT = 5 / 7;
/** Cards get no smaller than this part of their row's height; then they overlap. */
const SMALLEST = 0.66;

/** How large `n` cards are in a row of this size, and how far each lies over the one before it (both in pixels). */
export function fitCards(n: number, w: number, h: number, gap: number): { height: number; overlap: number } {
  const full = Math.max(0, h);
  if (n <= 1 || w <= 0) return { height: Math.min(full, w > 0 ? w / ASPECT : full), overlap: 0 };
  const wanted = (w - gap * (n - 1)) / n / ASPECT;
  const height = Math.min(full, Math.max(full * SMALLEST, wanted));
  const card = height * ASPECT;
  const over = (card * n + gap * (n - 1) - w) / (n - 1);
  return { height, overlap: over > 0.5 ? Math.min(over, card + gap - 4) : 0 };
}

/** A zone across the table whose cards always fit it. */
function Row({ z, ctx, first }: { z: MatchZoneView; ctx: TableCtx; first?: boolean }) {
  const [ref, size] = useSize<HTMLDivElement>();
  const board = onBoard(ctx.view, z) ? ctx.view.board! : null;
  const pad = 6;
  let height: number;
  let overlap = 0;
  if (board) {
    // A grid seen from the side of the table has its columns as rows.
    const turned = board.layout === "grid" && ctx.seat % 2 === 1 && ctx.view.players.length > 2;
    const [cols, rows] = turned ? [board.rows, board.columns] : [board.columns, board.rows];
    height = Math.max(0, Math.min((size.h - 2 * pad - (board.layout === "lanes" ? 18 : 0)) / rows - 8, ((size.w - 2 * pad) / cols - 10) / ASPECT));
  } else ({ height, overlap } = fitCards(z.count, size.w - 2 * pad, size.h - 2 * pad, 8));
  return (
    <div ref={ref} className="rt-row" style={{ "--card-h": `${height}px`, "--over": `${overlap}px`, "--weight": rowWeight(z, ctx.view, first) } as CSSProperties}>
      <TableZone z={z} ctx={ctx} />
    </div>
  );
}

/** A hand along the edge: its cards lie side by side while there is room, and over each other when there is not. */
function Hand({ z, ctx, near }: { z: MatchZoneView; ctx: TableCtx; near: boolean }) {
  const [ref, size] = useSize<HTMLDivElement>();
  // The hand's card height is a fixed part of the table's (see the stylesheet).
  const card = size.h * (near ? HAND_CARD : FAR_CARD) * ASPECT;
  const n = near ? z.count : Math.min(z.count, 12);
  const free = near ? -6 : card * 0.34;
  const over = n > 1 ? Math.min(card * 0.86, Math.max(free, (card * n - size.w * (near ? 0.97 : 0.6)) / (n - 1))) : 0;
  return (
    <div ref={ref} className="rt-hand" style={{ "--over": `${over}px` } as CSSProperties}>
      <TableZone z={z} ctx={ctx} />
    </div>
  );
}
const HAND_CARD = 1.24;
const FAR_CARD = 2;

/** The zone nearest the middle, where the fighting is, gets the most room; a board gets it all. */
function rowWeight(z: MatchZoneView, view: MatchView, first = false) {
  const b = onBoard(view, z) ? view.board! : null;
  return b ? (b.layout === "grid" ? 4 : 1 + b.rows * 0.6) : first ? 1.5 : 1;
}

function Piles({ zones, ctx, near }: { zones: MatchZoneView[]; ctx: TableCtx; near: boolean }) {
  if (!zones.length) return null;
  const columns = Math.min(3, zones.length);
  const rows = Math.ceil(zones.length / 3);
  return (
    <div className={`rt-piles ${near ? "near" : "far"}`} style={{ "--columns": columns, "--rows": Math.min(rows, 3) } as CSSProperties}>
      {zones.map((z) => (
        <div key={z.zone} className={`rt-pile${zoneDisplay(z, ctx.layout) === "pile" || z.count <= 1 ? "" : " many"}`}>
          <TableZone z={z} ctx={ctx} />
        </div>
      ))}
    </div>
  );
}

// ------------------------------------------------------------ players

function Plate({ player, ctx, near, slim }: { player: MatchView["players"][number]; ctx: TableCtx; near: boolean; slim?: boolean }) {
  const name = player.name || playerName(player.index);
  return (
    <div className={`rt-plate ${near ? "near" : "far"}${slim ? " slim" : ""}${ctx.view.activePlayer === player.index ? " active" : ""}`}>
      <PlayerInfo
        player={player}
        ctx={ctx}
        portrait={
          <span className="rt-portrait" aria-hidden>
            {ctx.portraits?.[player.index] ?? <b>{name.trim().slice(0, 1).toUpperCase()}</b>}
          </span>
        }
      />
    </div>
  );
}

function Half({ player, zones, ctx, near, slim }: { player: MatchView["players"][number]; zones: MatchZoneView[]; ctx: TableCtx; near: boolean; slim?: boolean }) {
  const mat = useDress(player.index)?.mat;
  const of = (a: string) => zones.filter((z) => zoneArea(z, ctx.layout) === a);
  const rows = of("main");
  const hands = of("edge");
  const lines = rows.map((z, i) => <Row key={z.zone} z={z} ctx={ctx} first={i === 0} />);
  return (
    <section className={`rt-half ${near ? "near" : "far"}`} aria-label={`${playerName(player.index)}'s side`}>
      {slim && (
        <div className="rt-seat-head">
          <Plate player={player} ctx={ctx} near={near} slim />
          <Piles zones={of("side")} ctx={ctx} near={near} />
        </div>
      )}
      <div className={`rt-rows${mat ? " own-mat" : ""}`} style={mat ? matStyle(mat) : undefined}>
        {near ? lines : lines.reverse()}
      </div>
      {hands.length > 0 && (
        <div className="rt-hands">
          {hands.map((z) => (
            <Hand key={z.zone} z={z} ctx={ctx} near={near} />
          ))}
        </div>
      )}
    </section>
  );
}

// ------------------------------------------------------------ the table

export interface RealmsParts {
  /** The match's own background. */
  backdrop?: Backing;
  /** A click on the bare table. */
  onAway?: () => void;
  /** At the left end of the bar above: leaving and options. */
  start?: ReactNode;
  /** The middle of the bar: turn, bosses, states. */
  middle?: ReactNode;
  /** The right end of the bar. */
  end?: ReactNode;
  /** Between the two players' piles: what can be done now. */
  actions?: ReactNode;
  /** Messages over the top of the table. */
  notes?: ReactNode;
  /** Over the table at the left: a lesson, the details of a card. */
  float?: ReactNode;
  /** The log, when it is open: the table makes room for it. */
  log?: ReactNode;
}

export function RealmsSurface({ ctx, backdrop, onAway, start, middle, end, actions, notes, float, log }: { ctx: TableCtx } & RealmsParts) {
  const { view, seat, layout } = ctx;
  const zones = tableZones(view);
  const of = (owner: number | null) => zones.filter((z) => z.owner === owner);
  const others = view.players.map((_, i) => view.players[(seat + i) % view.players.length]).filter((p) => p.index !== seat);
  const me = view.players.find((p) => p.index === seat) ?? view.players[0];
  const several = others.length > 1;
  const shared = of(null);
  const boards = shared.filter((z) => onBoard(view, z));
  const middleZones = shared.filter((z) => !boards.includes(z));
  const picture = tableBackdrop(layout, backdrop ?? ctx.background);
  const side = (list: MatchZoneView[]) => list.filter((z) => zoneArea(z, layout) === "side");
  // How much of the height each half needs, from the rows in it.
  const weigh = (list: MatchZoneView[]) => list.filter((z) => zoneArea(z, layout) === "main").reduce((n, z, i) => n + rowWeight(z, view, i === 0), 0);
  const far = Math.max(...others.map((p) => weigh(of(p.index))));
  return (
    <div className={`rt${log ? " with-log" : ""}${layout?.panel === "left" ? " flipped" : ""}`} aria-label="Table">
      <div className="rt-in" onClick={onAway && ((e) => !(e.target as HTMLElement).closest("button, a, input, select, summary, label, .rt-float, .rt-log, .rt-notes") && onAway())}>
        <div className="rt-back" style={picture ? { backgroundImage: `url("${picture}")` } : { background: layout?.theme?.backgroundColor }} aria-hidden />
        <div className="rt-bar">
          <div className="rt-start">{start}</div>
          <div className="rt-middle">{middle}</div>
          <div className="rt-end">{end}</div>
        </div>
        {!several && (
          <div className="rt-players">
            <Plate player={others[0] ?? me} ctx={ctx} near={false} />
            <Plate player={me} ctx={ctx} near />
          </div>
        )}
        <div className={`rt-board${several ? " several" : ""}`}>
          <div className="rt-far" style={{ flexGrow: far || 0.001 }}>
            {others.map((p) => (
              <Half key={p.index} player={p} zones={of(p.index)} ctx={ctx} near={false} slim={several} />
            ))}
          </div>
          {boards.length > 0 && (
            <div className="rt-whole">
              {boards.map((z) => (
                <Row key={z.zone} z={z} ctx={ctx} />
              ))}
            </div>
          )}
          <div className={`rt-between${middleZones.length ? " used" : ""}`} aria-label="Middle of the table">
            {middleZones.map((z) => (
              <Row key={z.zone} z={z} ctx={ctx} />
            ))}
          </div>
          <div className="rt-near" style={{ flexGrow: weigh(of(me.index)) || 0.001 }}>
            <Half player={me} zones={of(me.index)} ctx={ctx} near />
          </div>
        </div>
        <div className="rt-rail">
          {several ? <Plate player={me} ctx={ctx} near slim /> : <Piles zones={side(of(others[0]?.index ?? -1))} ctx={ctx} near={false} />}
          <div className="rt-actions">{actions}</div>
          <Piles zones={side(of(me.index))} ctx={ctx} near />
        </div>
        {log && <aside className="rt-log">{log}</aside>}
        {notes && <div className="rt-notes">{notes}</div>}
        {float && <div className="rt-float">{float}</div>}
      </div>
    </div>
  );
}

/** Makes its table as tall as the window has room for below whatever is above it. */
export function FullHeight({ children, rootRef }: { children: ReactNode; rootRef?: RefObject<HTMLDivElement | null> }) {
  const own = useRef<HTMLDivElement>(null);
  const ref = rootRef ?? own;
  const [height, setHeight] = useState(0);
  const measure = () => {
    const el = ref.current;
    if (!el) return;
    let scrolled = 0;
    for (let p = el.parentElement; p; p = p.parentElement) scrolled += p.scrollTop;
    const h = Math.max(420, Math.floor(window.innerHeight - el.getBoundingClientRect().top - scrolled));
    setHeight((was) => (Math.abs(was - h) < 1 ? was : h));
  };
  useLayoutEffect(measure);
  useEffect(() => {
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, []);
  return (
    <div ref={ref} className="table-layout realms" style={{ height: height || undefined }}>
      {children}
    </div>
  );
}

// ------------------------------------------------------------ small parts

const LOG_KEY = "table-log";

/** Whether the log is open, kept on this device. Closed until someone opens it. */
export function useLogOpen() {
  const [open, setOpen] = useState(() => {
    try {
      return localStorage.getItem(LOG_KEY) === "open";
    } catch {
      return false;
    }
  });
  const set = (on: boolean) => {
    setOpen(on);
    try {
      localStorage.setItem(LOG_KEY, on ? "open" : "closed");
    } catch {
      /* storage unavailable: it lasts for this screen only */
    }
  };
  return [open, set] as const;
}

/** The options of the match, behind one button. Escape and a click elsewhere close it. */
export function MatchMenu({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    const key = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("pointerdown", away);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("pointerdown", away);
      window.removeEventListener("keydown", key);
    };
  }, [open]);
  return (
    <div ref={root} className="rt-menu">
      <button type="button" className="rt-round" aria-expanded={open} aria-label="Match options" title="Match options" onClick={() => setOpen(!open)}>
        <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden>
          <path d="M4 6.5h16M4 12h16M4 17.5h16" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
        </svg>
      </button>
      {open && (
        <div className="rt-menu-box" role="group" aria-label="Match options">
          {children}
        </div>
      )}
    </div>
  );
}
