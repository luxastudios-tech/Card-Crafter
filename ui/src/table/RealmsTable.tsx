// The "Realms" table: the whole match on one screen. Homebrew draws it from
// the game's own zones, resources and rules, at any window size. Zones keep the
// areas the rules give them: "main" zones are rows across the table, "side"
// zones are piles at the right, "edge" zones are hands. Once the creator has
// moved a piece in the table designer (`rules.table.realms`), every piece is
// drawn in its own box instead (table/realmsPlaces.ts). Presentation only,
// like the rest of the table renderer.
import { createContext, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from "react";
import { assetUrl } from "../api/client";
import type { MatchView, MatchZoneView, TableBox, TableLayout } from "../api/types";
import { useSize } from "../hub/Scaled";
import { backingUrl } from "../hub/scenes";
import { useStyled } from "../hub/Styled";
import type { Backing } from "../hub/types";
import { matStyle, useDress } from "../progression/lookArt";
import { playerName } from "../routes/TestBench";
import { onBoard, tableZones } from "./board";
import { realmsPlaces, isRearranged, rowWeight, type Placed } from "./realmsPlaces";
import { boxStyle, Layers, PlayerInfo, TableZone, zoneArea, zoneDisplay, type TableCtx } from "./TableRenderer";

/** The picture of the person playing, wherever in the Player the table opens. */
export const PlayerFace = createContext<ReactNode>(null);

/** Behind the table when neither the game nor the match says anything. */
const USUAL_SCENE = "dawn";

const isSet = (b: Backing | undefined) => !!(b?.imageAssetId || b?.scene);

/**
 * What lies behind the match: the match's own background (its campaign's or
 * event's), else the game's table, else `usual`, a picture Homebrew brings. Null: the
 * table is a plain color.
 */
export function tableBackdrop(layout: TableLayout | undefined, match: Backing | undefined, usual = USUAL_SCENE): string | null {
  if (isSet(match)) return backingUrl(match, usual);
  const t = layout?.theme;
  if (t?.backgroundAssetId) return assetUrl(t.backgroundAssetId);
  if (t?.backgroundScene) return backingUrl({ scene: t.backgroundScene }, usual);
  return t?.backgroundColor ? null : backingUrl(undefined, usual);
}

/** The layout with a match's own background in place of the table's, for the tables drawn the other ways. */
export function withBackdrop(layout: TableLayout | undefined, match: Backing | undefined): CSSProperties {
  if (!isSet(match) || layout?.mode === "realms") return {};
  return { ["--table-bg-image" as string]: `url("${backingUrl(match, USUAL_SCENE)}")`, ["--table-bg-size" as string]: "cover", ["--table-bg-repeat" as string]: "no-repeat" };
}

/** Between two people on one device: the table's picture, and nothing of the match. */
export function Handover({ layout, match, children }: { layout: TableLayout | undefined; match: Backing | undefined; children: ReactNode }) {
  const picture = tableBackdrop(layout, match, useStyled()?.style.backgrounds.play);
  return (
    <div className="rt-handover" style={{ backgroundImage: `url("${picture ?? ""}")` }}>
      {children}
    </div>
  );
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
function Hand({ z, ctx, near, whole }: { z: MatchZoneView; ctx: TableCtx; near: boolean; whole?: boolean }) {
  const [ref, size] = useSize<HTMLDivElement>();
  // At the table's edge cards reach past it; elsewhere they are shown whole.
  const height = size.h * (whole ? 0.96 : near ? HAND_CARD : FAR_CARD);
  const card = height * ASPECT;
  const n = near ? z.count : Math.min(z.count, 12);
  const free = near ? -6 : card * 0.34;
  const over = n > 1 ? Math.min(card * 0.86, Math.max(free, (card * n - size.w * (near ? 0.97 : 0.6)) / (n - 1))) : 0;
  return (
    <div ref={ref} className="rt-hand" style={{ "--over": `${over}px`, ...(height ? { "--card-h": `${height}px` } : {}) } as CSSProperties}>
      <TableZone z={z} ctx={ctx} />
    </div>
  );
}
const HAND_CARD = 1.24;
const FAR_CARD = 2;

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

// ------------------------------------------------------------ a table the creator arranged

/**
 * Something drawn in a box at the size that fits it: `width` (and `height`)
 * are how large it is on a 1920 x 1080 screen. Without a height, its content
 * is measured.
 */
function Fit({ width, height, className, children }: { width: number; height?: number; className: string; children: ReactNode }) {
  const [outer, box] = useSize<HTMLDivElement>();
  const [inner, content] = useSize<HTMLDivElement>();
  const el = useRef<HTMLDivElement | null>(null);
  const [measured, setMeasured] = useState(0);
  const across = box.w / width;
  const tall = height ?? measured;
  // Never so small that nothing can be read, whatever is in it.
  const u = tall ? Math.max(across * 0.25, Math.min(across, box.h / tall)) : across;
  useLayoutEffect(() => {
    if (height || !u || !el.current) return;
    const now = el.current.offsetHeight / u;
    if (Math.abs(now - measured) > measured * 0.02) setMeasured(now);
  }, [height, u, measured, content.h]);
  return (
    <div ref={outer} className={`rt-fit ${className}`}>
      <div
        ref={(e) => {
          el.current = e;
          inner(e);
        }}
        style={u ? ({ "--u": `${u}px`, width: width * u, ...(height ? { height: box.h } : {}) } as CSSProperties) : undefined}
      >
        {children}
      </div>
    </div>
  );
}

function PlacedZone({ p, ctx }: { p: Placed; ctx: TableCtx }) {
  const { z, far, box, kind } = p;
  const [ref, size] = useSize<HTMLDivElement>();
  if (kind === "hand") {
    const edge = far ? box.y <= 1 : box.y + box.h >= 99;
    return (
      <div className={`rt-place rt-half ${far ? "far" : "near"}`} style={boxStyle(box)}>
        <div className="rt-hands">
          <Hand z={z} ctx={ctx} near={!far} whole={!edge} />
        </div>
      </div>
    );
  }
  if (kind === "pile")
    return (
      <div ref={ref} className="rt-place rt-one-pile" style={{ ...boxStyle(box), "--pile-w": `${size.w}px`, "--pile-h": `${size.h}px` } as CSSProperties}>
        <Piles zones={[z]} ctx={ctx} near={!far} />
      </div>
    );
  return (
    <div className="rt-place" style={boxStyle(box)}>
      <Row z={z} ctx={ctx} />
    </div>
  );
}

/** Every piece in its own box. With several opponents, they share the other player's part of the table. */
function Arranged({ ctx, others, me, actions }: { ctx: TableCtx; others: MatchView["players"]; me: MatchView["players"][number]; actions: ReactNode }) {
  const { view, layout } = ctx;
  const places = realmsPlaces(view, me.index, layout);
  const several = others.length > 1;
  const { you, opponent, actions: turn } = places.parts;
  const plate = (player: MatchView["players"][number], box: TableBox, near: boolean) => {
    // Wide boxes show the picture, name and amounts in a line.
    const line = (box.w * 16) / (box.h * 9) > 1.7;
    return (
      <div className={`rt-place ${near ? "low" : ""}`} style={{ ...boxStyle(box), zIndex: 3 }} role="group" aria-label={`${playerName(player.index)}'s side`}>
        <Fit width={line ? 480 : 208} className="">
          <Plate player={player} ctx={ctx} near={near} slim={line} />
        </Fit>
      </div>
    );
  };
  // What a computer opponent says stays next to its picture.
  const talk = { "--talk-x": `${((opponent.x + opponent.w - turn.x) / turn.w) * 100}%`, "--talk-y": `${((opponent.y - turn.y) / turn.h) * 100}%` };
  return (
    <>
      {!several && <PlacedMat player={others[0]?.index} places={places.zones} far />}
      <PlacedMat player={me.index} places={places.zones} />
      {places.zones
        .filter((p) => !several || !p.far)
        .map((p) => (
          <PlacedZone key={`${p.z.zone}-${p.z.owner}`} p={p} ctx={ctx} />
        ))}
      {several ? (
        <div className="rt-place several" style={boxStyle(places.across)}>
          <div className="rt-far">
            {others.map((p) => (
              <Half key={p.index} player={p} zones={tableZones(view).filter((z) => z.owner === p.index)} ctx={ctx} near={false} slim />
            ))}
          </div>
        </div>
      ) : (
        others[0] && plate(others[0], opponent, false)
      )}
      {plate(me, you, true)}
      <div className="rt-place" style={{ ...boxStyle(turn), zIndex: 6, ...talk } as CSSProperties}>
        <Fit width={306} height={240} className="">
          <div className="rt-actions">{actions}</div>
        </Fit>
      </div>
    </>
  );
}

/** A player's own playmat, under their rows. */
function PlacedMat({ player, places, far = false }: { player: number | undefined; places: Placed[]; far?: boolean }) {
  const mat = useDress(player ?? null)?.mat;
  const rows = places.filter((p) => p.z.owner !== null && p.far === far && p.kind === "row").map((p) => p.box);
  if (!mat || !rows.length) return null;
  const [x, y] = [Math.min(...rows.map((b) => b.x)), Math.min(...rows.map((b) => b.y))];
  const box = { x, y, w: Math.max(...rows.map((b) => b.x + b.w)) - x, h: Math.max(...rows.map((b) => b.y + b.h)) - y };
  return <div className="rt-place rt-rows own-mat" style={{ ...matStyle(mat), ...boxStyle(box) }} aria-hidden />;
}

/** The menu, the log button or the banner, where the creator put it. */
function PlacedBar({ box, width, height, name, children }: { box: TableBox; width: number; height: number; name: string; children: ReactNode }) {
  // A menu opens toward the middle of the table.
  const toward = `${box.x + box.w / 2 > 50 ? " to-left" : ""}${box.y + box.h / 2 > 50 ? " to-top" : ""}`;
  return (
    <div className={`rt-place rt-bar-part${toward}`} style={boxStyle(box)}>
      <Fit width={width} height={height} className="">
        <div className={name}>{children}</div>
      </Fit>
    </div>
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

/** Cards on this table fit their box, so a card height set for the freely designed table does not count here. */
function withoutCardSizes(layout: TableLayout | undefined): TableLayout | undefined {
  if (!layout?.zones || !Object.values(layout.zones).some((z) => z.cardSize)) return layout;
  return { ...layout, zones: Object.fromEntries(Object.entries(layout.zones).map(([id, z]) => [id, { ...z, cardSize: undefined }])) };
}

export function RealmsSurface({ ctx: given, backdrop, onAway, start, middle, end, actions, notes, float, log }: { ctx: TableCtx } & RealmsParts) {
  const layout = withoutCardSizes(given.layout);
  const ctx = { ...given, layout };
  const { view, seat } = ctx;
  const arranged = isRearranged(layout);
  const parts = layout?.realms?.parts ?? {};
  const zones = tableZones(view);
  const of = (owner: number | null) => zones.filter((z) => z.owner === owner);
  const others = view.players.map((_, i) => view.players[(seat + i) % view.players.length]).filter((p) => p.index !== seat);
  const me = view.players.find((p) => p.index === seat) ?? view.players[0];
  const several = others.length > 1;
  const shared = of(null);
  const boards = shared.filter((z) => onBoard(view, z));
  const middleZones = shared.filter((z) => !boards.includes(z));
  const picture = tableBackdrop(layout, backdrop ?? ctx.background, useStyled()?.style.backgrounds.play);
  const side = (list: MatchZoneView[]) => list.filter((z) => zoneArea(z, layout) === "side");
  // How much of the height each half needs, from the rows in it.
  const weigh = (list: MatchZoneView[]) => list.filter((z) => zoneArea(z, layout) === "main").reduce((n, z, i) => n + rowWeight(z, view, i === 0), 0);
  const far = Math.max(...others.map((p) => weigh(of(p.index))));
  return (
    <div className={`rt${log ? " with-log" : ""}${several ? " crowd" : ""}${layout?.panel === "left" ? " flipped" : ""}`} aria-label="Table">
      <div className="rt-in" onClick={onAway && ((e) => !(e.target as HTMLElement).closest("button, a, input, select, summary, label, .rt-float, .rt-log, .rt-notes") && onAway())}>
        <div className="rt-back" style={picture ? { backgroundImage: `url("${picture}")` } : { background: layout?.theme?.backgroundColor }} aria-hidden />
        {!!layout?.realms?.layers?.length && (
          <div className="rt-stage" aria-hidden>
            <Layers layout={{ layers: layout.realms.layers }} opponents={others.length} />
          </div>
        )}
        <div className="rt-bar">
          <div className="rt-start">{!parts.menu && start}</div>
          <div className="rt-middle">{!parts.banner && middle}</div>
          <div className="rt-end">{!parts.log && end}</div>
        </div>
        {arranged && (
          <div className="rt-stage" aria-label="Middle of the table">
            <Arranged ctx={ctx} others={others} me={me} actions={actions} />
            {parts.menu && <PlacedBar box={parts.menu} width={200} height={48} name="rt-start">{start}</PlacedBar>}
            {parts.banner && <PlacedBar box={parts.banner} width={560} height={52} name="rt-middle">{middle}</PlacedBar>}
            {parts.log && <PlacedBar box={parts.log} width={112} height={42} name="rt-end">{end}</PlacedBar>}
          </div>
        )}
        {!arranged && !several && (
          <div className="rt-players">
            <Plate player={others[0] ?? me} ctx={ctx} near={false} />
            <Plate player={me} ctx={ctx} near />
          </div>
        )}
        {!arranged && (
          <>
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
          </>
        )}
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
