// The game table renderer: draws a match on the table the creator designed
// (`rules.table`). The Play screen, the table designer's canvas and (later)
// the Homebrew Player all draw through this file, the way cards all draw
// through render/CardFace. Presentation only: it never decides what a
// player may see; it draws the view the engine sent.
import { BackArt, DeckBoxArt, matStyle, useDress } from "../progression/lookArt";
import { useEffect, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { termLower } from "./terms";
import { assetUrl } from "../api/client";
import type { BoardSpace, Card, FightTarget, MatchCardView, MatchCommand, MatchView, MatchZoneView, TableArea, TableBox, TableLayer, TableLayout, ZoneDisplay, ZoneLayout } from "../api/types";
import { CardFace } from "../render/CardFace";
import { backingUrl } from "../hub/scenes";
import type { Backing } from "../hub/types";
import { useCardHover } from "./CardHelp";
import { AmountView, ElementChips, handSlotStyle } from "./battle";
import { BoardCards, onBoard, tableZones, useCardDrop } from "./board";
import { canFight, fightBadge, fightDrop } from "./fight";
import { printLook } from "../render/versions";
import { isPlaced } from "./secret";
import { looksLike, PriceBadge } from "./market";
import { TeamBadge } from "./seats";
import { matchSides } from "../render/back";
import { RealmsSurface, type RealmsParts } from "./RealmsTable";
import { cardName, optionLabel, playerName, type Ctx } from "../routes/TestBench";

// ------------------------------------------------------------ layout rules

/** Where a zone sits on its owner's side: by the rules' table layout, else by role. */
export function zoneArea(z: Pick<MatchZoneView, "zone" | "role">, layout: TableLayout | undefined): Exclude<TableArea, "auto"> {
  const set = layout?.zones?.[z.zone]?.area;
  if (set && set !== "auto") return set;
  return z.role === "hand" ? "edge" : z.role === "play" ? "main" : "side";
}

/** How a zone's cards are drawn: by the rules' table layout, else by role. */
export function zoneDisplay(z: Pick<MatchZoneView, "zone" | "role">, layout: TableLayout | undefined): Exclude<ZoneDisplay, "auto"> {
  const set = layout?.zones?.[z.zone]?.display;
  if (set && set !== "auto") return set;
  return z.role === "deck" || z.role === "discard" ? "pile" : z.role === "hand" ? "fan" : "row";
}

/** CSS variables for the table's theme. Unset fields fall back to the app's look in the stylesheet. */
export function themeStyle(layout: TableLayout | undefined): CSSProperties {
  const t = layout?.theme ?? {};
  const v: Record<string, string> = {};
  if (t.backgroundColor) v["--table-bg"] = t.backgroundColor;
  if (t.backgroundAssetId || t.backgroundScene) {
    v["--table-bg-image"] = `url("${backingUrl({ imageAssetId: t.backgroundAssetId, scene: t.backgroundScene }, "")}")`;
    const fit = t.backgroundFit ?? "cover";
    v["--table-bg-size"] = fit === "tile" ? "auto" : fit;
    v["--table-bg-repeat"] = fit === "tile" ? "repeat" : "no-repeat";
  }
  if (t.matColor) v["--table-mat"] = t.matColor;
  if (t.matAssetId) v["--table-mat-image"] = `url("${assetUrl(t.matAssetId)}")`;
  if (t.zoneColor) v["--table-zone"] = t.zoneColor;
  if (t.zoneBorderColor) v["--table-zone-border"] = t.zoneBorderColor;
  if (t.textColor) v["--table-text"] = t.textColor;
  if (t.accentColor) v["--table-accent"] = t.accentColor;
  if (t.barColor) v["--table-bar"] = t.barColor;
  if (t.buttonColor) v["--table-button"] = t.buttonColor;
  if (t.buttonTextColor) v["--table-button-text"] = t.buttonTextColor;
  if (t.buttonAssetId) v["--table-button-image"] = `url("${assetUrl(t.buttonAssetId)}")`;
  if (t.infoColor) {
    v["--table-info"] = t.infoColor;
    v["--table-info-pad"] = "2px 8px";
  }
  if (t.handColor) v["--table-hand"] = t.handColor;
  if (t.handAssetId) v["--table-hand-image"] = `url("${assetUrl(t.handAssetId)}")`;
  if (t.fontAssetId) v["--table-font"] = `"${TABLE_FONT}"${t.fontFamily ? `, "${t.fontFamily}"` : ""}, var(--font, system-ui)`;
  else if (t.fontFamily) v["--table-font"] = `"${t.fontFamily}", var(--font, system-ui)`;
  return v as CSSProperties;
}

// ------------------------------------------------------------ table pieces

export interface TableCtx extends Ctx {
  /** The match's own background, for a replay. */
  background?: Backing;
  layout: TableLayout | undefined;
  act: (cmd: MatchCommand, player?: number) => void;
  /** Card being dragged from a hand. */
  dragging: number | null;
  setDragging: (i: number | null) => void;
  /** A dropped card needs picks first (a card to go on, payment cards or
   * materials): the table asks for them. Missing: the match picks. */
  askPlay?: (ask: PlayAsk) => void;
  /** Pictures of the players, by seat, on tables that show them. */
  portraits?: Record<number, ReactNode>;
}

/** A card dropped on a zone that needs picks before it is played. */
export interface PlayAsk {
  instance: number;
  zone: string;
  controller: number;
  x: number | null;
  onto: number[];
  payWith: number[];
  materials: boolean;
  /** The space of the board it was dropped on. */
  space?: BoardSpace;
}

/** `owner`: whose card it is; their deck's own back and sleeves are used. */
export function CardBack({ layout, label, owner }: { layout: TableLayout | undefined; label?: string; owner?: number | null }) {
  const dress = useDress(owner);
  return <BackArt back={dress?.back ?? layout?.cardBackAssetId} sleeve={dress?.sleeve} label={label ?? "Card back"} />;
}

// ------------------------------------------------------------ dragging
//
// Cards are dragged with pointer events, not the browser's HTML5 drag and
// drop: the same code then works with a mouse, a pen and a touch screen, and
// does not depend on how the WebView (WebView2 on Windows, WebKitGTK on
// Linux) or Tauri's own file-drop handling treat native drags. A zone that
// takes the card is found under the pointer and told with a DOM event.

/** Pixels the pointer must move before a press becomes a drag (a shorter move is a click). */
export const DRAG_START = 6;
/** The DOM event a zone gets when a card is dropped on it; `detail` is the card's instance. */
export const CARD_DROP = "cf-card-drop";

/** The drop zone under a point, if any. */
function zoneAt(x: number, y: number): HTMLElement | null {
  const hit = typeof document.elementFromPoint === "function" ? document.elementFromPoint(x, y) : null;
  return (hit?.closest("[data-drop-zone]") as HTMLElement | null) ?? null;
}

/**
 * Press-and-drag for one card. Returns the pointer-down handler, whether a
 * click that follows should be ignored (it ended a drag), and where the
 * dragged picture is.
 */
function useCardDrag(instance: number, enabled: boolean, setDragging: (i: number | null) => void) {
  const [pos, setPos] = useState<{ x: number; y: number } | null>(null);
  const justDragged = useRef(false);
  const cleanup = useRef<(() => void) | null>(null);
  useEffect(() => () => cleanup.current?.(), []);
  const onPointerDown = (e: ReactPointerEvent<HTMLElement>) => {
    if (!enabled || (e.pointerType === "mouse" && e.button !== 0)) return;
    // Touch and pen presses capture the pointer to the card; release it so
    // the zone under the finger can be found while moving.
    if (e.currentTarget.hasPointerCapture?.(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    const start = { x: e.clientX, y: e.clientY, id: e.pointerId };
    let dragging = false;
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== start.id) return;
      if (!dragging && Math.hypot(ev.clientX - start.x, ev.clientY - start.y) < DRAG_START) return;
      if (!dragging) {
        dragging = true;
        setDragging(instance);
      }
      ev.preventDefault();
      setPos({ x: ev.clientX, y: ev.clientY });
    };
    const end = (ev: PointerEvent) => {
      if (ev.pointerId !== start.id) return;
      stop();
      if (!dragging) return;
      justDragged.current = true;
      // Ignore the click that a mouse sends right after the drag ends.
      window.setTimeout(() => (justDragged.current = false), 0);
      setPos(null);
      if (ev.type === "pointerup") zoneAt(ev.clientX, ev.clientY)?.dispatchEvent(new CustomEvent(CARD_DROP, { detail: instance }));
      setDragging(null);
    };
    const key = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      stop();
      setPos(null);
      if (dragging) setDragging(null);
    };
    const stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      window.removeEventListener("keydown", key);
      cleanup.current = null;
    };
    cleanup.current?.();
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    window.addEventListener("keydown", key);
    cleanup.current = stop;
  };
  return { onPointerDown, justDragged, pos };
}

/** Takes a card dragged onto a card or player it can attack or block. */
function useFightDrop(ctx: TableCtx, on: FightTarget) {
  const ref = useRef<HTMLButtonElement & HTMLDivElement>(null);
  useCardDrop(ref, (instance) => {
    const cmd = fightDrop(ctx.view, instance, on);
    if (cmd) ctx.act(cmd, ctx.view.combat!.player);
  });
  return { ref, open: !!fightDrop(ctx.view, ctx.dragging, on) };
}

function TableCard({ c, ctx, draggable, role, slotStyle }: { c: MatchCardView; ctx: TableCtx; draggable: boolean; role?: string; slotStyle?: CSSProperties }) {
  const drag = useCardDrag(c.instance, draggable, ctx.setDragging);
  const fight = useFightDrop(ctx, { type: "card", instance: c.instance });
  const fighting = fightBadge(ctx.view, c.instance);
  const sides = c.hidden ? null : matchSides(c.cardId, ctx.cards, ctx.snap);
  const printed = sides?.face;
  const live: Card | null = printed ? { ...printed, name: c.name, values: c.values } : null;
  // This copy's version and foil. A flipped card's back has no versions.
  const look = live && printed ? printLook(live, c.print, ctx.snap.rules.packs?.foils ?? [], printed) : null;
  const face = look?.card ?? null;
  const foil = look?.foil;
  // A flipped card whose creator chose "the game's card back until enlarged".
  const backArt = !!(c.flipped && sides?.back?.smallView === "cardBack");
  const hz = ctx.hoverZoom;
  const choosable = ctx.choosing !== null && ctx.view.choice?.options.some((o) => o.type === "card" && o.instance === c.instance);
  const sleeve = useDress(c.owner)?.sleeve;
  const canAct = !!ctx.playable?.has(c.instance);
  const cls = ["table-card", ctx.selected === c.instance ? "selected" : "", choosable ? "choosable" : "", ctx.choosing?.has(c.instance) ? "picked" : "", canAct ? "can-act" : "", ctx.coached?.has(c.instance) ? "coached" : "", c.tapped ? "tapped" : "", c.faceDown && !c.hidden ? "own-face-down" : "", sleeve ? "sleeved" : ""].join(" ");
  const name = cardName(c);
  const still = ctx.dragging === null;
  const zoom = useCardHover({ c, card: face, foil, other: sides?.other, snap: ctx.snap, zoom: hz, enlarge: still && (!!hz?.allZones || role === "hand"), explain: still && !!ctx.help?.explain, name });
  return (
    <li className="table-slot" style={slotStyle}>
      <button
        type="button"
        ref={fight.ref}
        className={`${cls}${fighting ? " fighting" : ""}${fight.open ? " fight-target" : ""}`}
        data-drop-zone={fight.open ? `card:${c.instance}` : undefined}
        style={sleeve ? ({ "--sleeve": sleeve } as CSSProperties) : undefined}
        data-instance={c.instance}
        aria-label={`${name} (#${c.instance})`}
        aria-pressed={ctx.selected === c.instance}
        aria-description={canAct ? "Can be played or used now" : undefined}
        title={hz ? undefined : name}
        data-draggable={draggable || undefined}
        draggable={false}
        onDragStart={(e) => e.preventDefault()}
        onMouseEnter={(e) => zoom.enter(e.currentTarget)}
        onMouseLeave={zoom.leave}
        onMouseDown={zoom.leave}
        onPointerDown={(e) => {
          zoom.leave();
          drag.onPointerDown(e);
        }}
        onClick={() => {
          if (!drag.justDragged.current) ctx.onSelect(c);
        }}
      >
        {c.hidden ? <CardBack layout={ctx.layout} owner={c.owner} label="Face-down card" /> : backArt ? <CardBack layout={ctx.layout} owner={c.owner} label={`${name} (back side)`} /> : face ? <CardFace card={face} snap={ctx.snap} foil={foil} fallback={<span className="table-card-text">{name}</span>} /> : <span className="table-card-text">{name}</span>}
        {face && <ElementChips card={face} snap={ctx.snap} layout={ctx.layout} />}
        {(c.faceDown && !c.hidden) || fighting || c.price || c.token || c.leader || c.flipped || Object.keys(c.counters).length > 0 ? (
          <span className="table-card-badges">
            <PriceBadge card={c} snap={ctx.snap} />
            {isPlaced(ctx.view, c.instance) && <span className="badge good">placed</span>}
            {fighting && <span className="badge fight">{fighting}</span>}
            {c.leader && <span className="badge good">{ctx.snap.rules.deck.leader?.label.trim() || "Leader"}</span>}
            {c.flipped && <span className="badge">flipped</span>}
            {c.faceDown && !c.hidden && <span className="badge">{termLower(ctx.view.terms, "faceDown")}</span>}
            {c.token && <span className="badge">token</span>}
            {Object.entries(c.counters).map(([k, n]) => (
              <span key={k} className="badge">
                {k} {n}
              </span>
            ))}
          </span>
        ) : null}
      </button>
      {/* On the page itself: a table that is a container would place it from its own corner. */}
      {drag.pos &&
        createPortal(
        <div className="table-drag-ghost" style={{ left: drag.pos.x, top: drag.pos.y }} aria-hidden>
          {face ? <CardFace card={face} snap={ctx.snap} foil={foil} fallback={<span className="table-card-text">{name}</span>} /> : <span className="table-card-text">{name}</span>}
        </div>,
          document.body,
        )}
      {zoom.drawn}
    </li>
  );
}


export function PlayerInfo({ player, ctx, style, portrait }: { player: MatchView["players"][number]; ctx: TableCtx; style?: CSSProperties; portrait?: ReactNode }) {
  const { view } = ctx;
  const box = useDress(player.index)?.box;
  const fight = useFightDrop(ctx, { type: "player", player: player.index });
  const face = ctx.portraits?.[player.index];
  return (
    <div ref={fight.ref} className={`table-side-head${fight.open ? " fight-target" : ""}`} style={style} data-player={player.index} data-drop-zone={fight.open ? `player:${player.index}` : undefined}>
      {portrait ??
        (face && (
          <span className="table-face" aria-hidden>
            {face}
          </span>
        ))}
      {box && <DeckBoxArt look={box} size={24} label={`Deck box: ${box.name}`} />}
      <strong>{player.name || playerName(player.index)}</strong>
      <TeamBadge view={view} player={player.index} />
      {view.activePlayer === player.index && <span className="badge good">their turn</span>}
      {player.outcome && <span className={`badge ${player.outcome.type === "won" ? "good" : "bad"}`}>{player.outcome.type}</span>}
      {player.resources.map((r) => {
        const res = ctx.snap.resources.find((x) => x.id === r.id)?.data;
        return (
        <AmountView
          key={r.id}
          id={r.id}
          name={r.name}
          value={r.value}
          label={`${r.name} of ${playerName(player.index)}`}
          layout={ctx.layout}
          base={{ color: res?.color, iconAssetId: res?.iconAssetId, max: res?.maxValue ?? res?.startingValue ?? null }}
          developer={view.developerMode}
          controls={view.developerMode && (
            <>
              <button type="button" className="small" aria-label={`Lower ${r.name} of ${playerName(player.index)}`} onClick={() => ctx.act({ type: "adjustResource", player: player.index, resource: r.id, amount: -1 })}>
                −
              </button>
              <button type="button" className="small" aria-label={`Raise ${r.name} of ${playerName(player.index)}`} onClick={() => ctx.act({ type: "adjustResource", player: player.index, resource: r.id, amount: 1 })}>
                +
              </button>
            </>
          )}
        />
        );
      })}
      {player.pools
        .filter((x) => x.value !== 0)
        .map((x) => {
          const el = ctx.snap.elements.find((e) => e.id === x.id)?.data;
          return (
            <AmountView
              key={x.id}
              id={x.id}
              name={`${x.name} pool`}
              value={x.value}
              label={`${x.name} pool of ${playerName(player.index)}`}
              layout={ctx.layout}
              base={{ color: el?.color, iconAssetId: el?.iconAssetId, max: el?.pool?.max ?? null }}
              developer={view.developerMode}
            />
          );
        })}
    </div>
  );
}

/** A card outside a hand that may be played from where it is (a leader in its starting zone). */
function playableOutsideHand(view: MatchView, instance: number) {
  return (view.playableOutsideHand ?? []).includes(instance) || !!view.actions?.play.some((p) => p.instance === instance);
}

/** Whether a card from a hand (or a leader zone) may be dropped on a zone now. */
function dropCheck(ctx: TableCtx, z: MatchZoneView, instance: number | null) {
  const dragged = instance !== null ? ctx.view.zones.flatMap((h) => (h.cards ?? []).filter((x) => h.role === "hand" || playableOutsideHand(ctx.view, x.instance))).find((x) => x.instance === instance) : undefined;
  if (!dragged) return { dragged, droppable: false };
  const ty = ctx.snap.cardTypes.find((t) => t.id === dragged.cardTypeId);
  // A player's own view says exactly where each card can be played now; the
  // developer view (no action list) allows the card type's play zones.
  const fromActions = ctx.view.actions ? ctx.view.actions.play.find((p) => p.instance === dragged.instance)?.zones ?? [] : null;
  const allowed = fromActions ?? (ty?.data.restrictions.playZones.length ? ty.data.restrictions.playZones : ctx.snap.rules.zones.filter((x) => x.role === "play").map((x) => x.id));
  return { dragged, droppable: (z.owner === null || z.owner === dragged.controller) && allowed.includes(z.zone) };
}

export function TableZone({ z, ctx, style }: { z: MatchZoneView; ctx: TableCtx; style?: CSSProperties }) {
  const cards = z.cards;
  const display = zoneDisplay({ zone: z.zone, role: looksLike(z.zone, z.role, ctx.snap.rules) }, ctx.layout);
  const label = `${z.name}${z.owner === null ? "" : ` of ${playerName(z.owner)}`}`;
  const zl = ctx.layout?.zones?.[z.zone];
  const frame = zl?.frame;
  const shown = zl?.label || z.name;
  const [over, setOver] = useState(false);
  // A card dragged from a hand can be dropped on a zone it may be played to.
  const { dragged, droppable } = dropCheck(ctx, z, ctx.dragging);
  const board = onBoard(ctx.view, z) && cards !== null;
  const ref = useRef<HTMLElement>(null);
  // The drop listener stays on the zone and reads the latest view, so a
  // drop right after the drag starts (before a re-render) still lands.
  const latest = useRef(ctx);
  latest.current = ctx;
  const drop = (instance: number, space?: BoardSpace) => {
    setOver(false);
    const c = latest.current;
    const d = dropCheck(c, zoneRef.current, instance);
    if (!d.droppable || !d.dragged) return;
    // A card whose X its player picks is dragged in with the most X they
    // can pay; the card details panel lets them pick another X.
    const entry = c.view.actions?.play.find((p) => p.instance === instance);
    const x = entry?.x?.max ?? null;
    const zone = zoneRef.current.zone;
    // Cards that go on another card, are paid by giving up picked cards,
    // or give up materials ask for those picks before they are played.
    if (entry && c.askPlay && (entry.onto?.length || entry.payWith?.length || entry.materials)) {
      c.askPlay({ instance, zone, controller: d.dragged.controller, x, onto: entry.onto ?? [], payWith: entry.payWith ?? [], materials: !!entry.materials, ...(space ? { space } : {}) });
      return;
    }
    c.act({ type: "playCard", instance, zone, payment: [], ...(x !== null ? { x } : {}), ...(space ? { space } : {}) }, d.dragged.controller);
  };
  const dropRef = useRef(drop);
  dropRef.current = drop;
  const zoneRef = useRef(z);
  zoneRef.current = z;
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const onDrop = (ev: Event) => dropRef.current(Number((ev as CustomEvent<number>).detail));
    el.addEventListener(CARD_DROP, onDrop);
    return () => el.removeEventListener(CARD_DROP, onDrop);
  }, []);
  const isDragging = ctx.dragging !== null;
  useEffect(() => {
    const el = ref.current;
    if (!el || !isDragging) {
      setOver(false);
      return;
    }
    const onMove = (ev: PointerEvent) => setOver(zoneAt(ev.clientX, ev.clientY) === el);
    window.addEventListener("pointermove", onMove);
    return () => window.removeEventListener("pointermove", onMove);
  }, [isDragging]);
  const devDraw = z.role === "deck" && z.owner !== null && ctx.view.developerMode;
  // Manual draw: the active player draws from their own deck, up to the draw limit.
  const draw = ctx.view.draw;
  const ownDraw = z.role === "deck" && z.owner !== null && draw?.mode === "manual" && z.owner === ctx.view.activePlayer && (ctx.view.actions ? !!ctx.view.actions.draw : ctx.view.developerMode && draw.left > 0);
  const drawNow = () => ownDraw && ctx.act({ type: "drawCard" }, z.owner!);
  const isMovable = (c: MatchCardView) => (z.role === "hand" || playableOutsideHand(ctx.view, c.instance)) && (ctx.view.developerMode || (ctx.view.actions ? ctx.view.actions.play.some((p) => p.instance === c.instance) : c.controller === ctx.seat)) || canFight(ctx.view, c.instance);
  return (
    <section
      data-zone={z.zone}
      data-owner={z.owner ?? "shared"}
      className={`table-zone${board && z.owner === null ? " board-whole" : ""} display-${display} role-${z.role}${droppable ? " droppable" : ""}${over && droppable ? " over" : ""}${frame?.hideFrame ? " frameless" : ""}${frame?.imageAssetId ? " zone-image" : ""}${frame?.fill || frame?.imageAssetId ? " filled" : ""}`}
      aria-label={label}
      style={{ ...zoneStyle(zl), ...style }}
      ref={ref}
      data-drop-zone={`${z.zone}:${z.owner ?? "shared"}`}
    >
      <header className={`table-zone-head${frame?.hideLabel ? " hidden-label" : ""}`}>
        <span>{shown}</span>
        <span className="table-count" aria-label={`${label}: ${z.count} ${z.count === 1 ? "card" : "cards"}`}>
          {z.count}
        </span>
        {ownDraw && (
          <button type="button" className="small primary" onClick={drawNow} title={`Draw for the turn (limit ${draw!.limit})`}>
            Draw ({draw!.left} left)
          </button>
        )}
        {devDraw && (
          <button type="button" className="small" onClick={() => ctx.act({ type: "draw", player: z.owner!, count: 1 })} title="Developer tool: draws a card, ignoring the draw limit">
            Draw extra
          </button>
        )}
      </header>
      {board ? (
        <BoardCards
          view={ctx.view}
          z={z}
          seat={ctx.seat}
          playerName={playerName}
          dragging={droppable ? dragged : null}
          onDrop={drop}
          renderCard={(c) => <TableCard key={c.instance} c={c} ctx={ctx} role={z.role} draggable={isMovable(c)} />}
        />
      ) : display === "pile" ? (
        <div className="table-pile">
          {z.count === 0 ? (
            <span className="table-empty">Empty</span>
          ) : cards && cards.length > 0 && z.role !== "deck" ? (
            <ul className="plain-list">
              <TableCard c={cards[0]} ctx={ctx} role={z.role} draggable={playableOutsideHand(ctx.view, cards[0].instance)} />
            </ul>
          ) : (
            ownDraw ? (
              <button type="button" className="table-draw" onClick={drawNow} aria-label={`Draw from ${label}`} title="Click to draw">
                <CardBack layout={ctx.layout} owner={z.owner} label={`${label}: ${z.count} face-down cards`} />
              </button>
            ) : (
              <CardBack layout={ctx.layout} owner={z.owner} label={`${label}: ${z.count} face-down cards`} />
            )
          )}
        </div>
      ) : cards === null ? (
        <ul className={`table-cards ${display}${z.owner !== null && z.owner !== ctx.seat ? " far" : ""}`} aria-label={`${z.count} face-down cards`}>
          {Array.from({ length: Math.min(z.count, 12) }, (_, i) => (
            <li key={i} className="table-slot" style={display === "hand" ? handSlotStyle(i, Math.min(z.count, 12), zl?.spread) : undefined}>
              <CardBack layout={ctx.layout} owner={z.owner} />
            </li>
          ))}
        </ul>
      ) : cards.length === 0 ? (
        <span className="table-empty">{droppable ? "Drop here to play" : "Empty"}</span>
      ) : (
        <ul className={`table-cards ${display}`}>
          {cards.map((c, i) => (
            <TableCard key={c.instance} c={c} ctx={ctx} role={z.role} slotStyle={display === "hand" ? handSlotStyle(i, cards.length, zl?.spread) : undefined} draggable={isMovable(c)} />
          ))}
        </ul>
      )}
    </section>
  );
}

export function Side({ player, zones, ctx, far }: { player: MatchView["players"][number]; zones: MatchZoneView[]; ctx: TableCtx; far: boolean }) {
  const { view } = ctx;
  const mat = useDress(player.index)?.mat;
  const area = (a: Exclude<TableArea, "auto">) => zones.filter((z) => zoneArea(z, ctx.layout) === a);
  const edge = area("edge");
  const header = <PlayerInfo player={player} ctx={ctx} />;
  const edgeRow = edge.length > 0 && (
    <div className="table-edge">
      {edge.map((z) => (
        <TableZone key={z.zone} z={z} ctx={ctx} />
      ))}
    </div>
  );
  return (
    <section className={`table-side${far ? " far" : " near"}${view.activePlayer === player.index ? " active" : ""}`} aria-label={`${playerName(player.index)}'s side`}>
      {far ? edgeRow : header}
      <div className={mat ? "table-mat own-mat" : "table-mat"} style={mat ? matStyle(mat) : undefined}>
        <div className="table-main">
          {area("main").map((z) => (
            <TableZone key={z.zone} z={z} ctx={ctx} />
          ))}
        </div>
        <div className="table-column">
          {area("side").map((z) => (
            <TableZone key={z.zone} z={z} ctx={ctx} />
          ))}
        </div>
      </div>
      {far ? header : edgeRow}
    </section>
  );
}


const TABLE_FONT = "cardforge-table-font";

/** Loads the table's font asset, if the design uses one. */
export function TableFontFace({ layout }: { layout: TableLayout | undefined }) {
  const id = layout?.theme?.fontAssetId;
  if (!id) return null;
  return <style>{`@font-face { font-family: "${TABLE_FONT}"; src: url("${assetUrl(id)}"); font-display: swap; }`}</style>;
}

/** Inline styles for a zone's frame, label and card size from its layout. */
export function zoneStyle(zl: ZoneLayout | undefined): CSSProperties {
  const v: Record<string, string | number> = {};
  const f = zl?.frame;
  if (f?.fill) v["--zone-fill"] = f.fill;
  if (f?.border) v["--zone-border"] = f.border;
  if (f?.radius !== undefined) v.borderRadius = `${f.radius}px`;
  if (f?.opacity !== undefined) v["--zone-opacity"] = f.opacity;
  if (f?.imageAssetId) {
    const url = `url("${assetUrl(f.imageAssetId)}")`;
    if (f.imageSlice) {
      v["--zone-image-9"] = url;
      v["--zone-slice"] = `${f.imageSlice}%`;
      v["--zone-slice-w"] = "clamp(8px, 2.5cqh, 28px)";
    } else v["--zone-image"] = url;
  }
  if (zl?.cardSize) v["--card-h"] = `${zl.cardSize}cqh`;
  return v as CSSProperties;
}

/** The same box on the opposite side of the table (turned half a turn). */
export function mirrored(b: TableBox): TableBox {
  return { x: 100 - b.x - b.w, y: 100 - b.y - b.h, w: b.w, h: b.h };
}

export const boxStyle = (b: TableBox, rotation = 0): CSSProperties => ({
  left: `${b.x}%`,
  top: `${b.y}%`,
  width: `${b.w}%`,
  height: `${b.h}%`,
  ...(rotation ? { transform: `rotate(${rotation}deg)` } : {}),
});

/**
 * A box on the far side for opponent `k` of `n`: with more than one
 * opponent, the far half is split into side-by-side seats, one per opponent,
 * and each opponent's boxes are squeezed into their seat.
 */
export function seatBox(b: TableBox, k: number, n: number): TableBox {
  if (n <= 1) return b;
  const w = 100 / n;
  return { x: k * w + (b.x * w) / 100, y: b.y, w: (b.w * w) / 100, h: b.h };
}

/**
 * Where a zone sits in a free layout, for a viewer in `seat`. Shared zones use
 * their one box; the viewer's zones their box; other players' zones the
 * mirror of it (or their own box), each opponent in their own seat when there
 * are several. `opponents` lists the other players in seat order (a single
 * number: one opponent). Null: not placed.
 */
export function freeBox(z: Pick<MatchZoneView, "zone" | "owner">, layout: TableLayout | undefined, seat: number, opponents: number[] | number | null): TableBox | null {
  const zl = layout?.zones?.[z.zone];
  const b = zl?.box;
  if (z.owner === null) return b ?? null;
  if (z.owner === seat) return b ?? null;
  const list = opponents === null ? [] : Array.isArray(opponents) ? opponents : [opponents];
  const k = list.indexOf(z.owner);
  if (k < 0) return null;
  const far = layout?.opponent === "own" && zl?.opponentBox ? zl.opponentBox : b ? mirrored(b) : null;
  return far ? seatBox(far, k, list.length) : null;
}

/** A grid made of every player's own zone covers all their boxes. */
function gridBox(view: MatchView, layout: TableLayout | undefined, seat: number, order: number[]): TableBox | null {
  const boxes = view.zones.filter((z) => onBoard(view, z)).flatMap((z) => freeBox(z, layout, seat, order) ?? []);
  if (!boxes.length) return null;
  const [x, y] = [Math.min(...boxes.map((b) => b.x)), Math.min(...boxes.map((b) => b.y))];
  return { x, y, w: Math.max(...boxes.map((b) => b.x + b.w)) - x, h: Math.max(...boxes.map((b) => b.y + b.h)) - y };
}

/** The other players in seat order, starting after the viewer. */
export function opponentsOf(view: MatchView, seat: number): number[] {
  const n = view.players.length;
  return view.players
    .filter((p) => p.index !== seat)
    .map((p) => p.index)
    .sort((a, b) => ((a - seat + n) % n) - ((b - seat + n) % n));
}

function Layer({ l, mirror, seat }: { l: TableLayer; mirror?: boolean; seat?: { k: number; n: number } }) {
  const b = mirror ? seatBox(mirrored(l.box), seat?.k ?? 0, seat?.n ?? 1) : l.box;
  const style: CSSProperties = { ...boxStyle(b, (l.rotation ?? 0) + (mirror ? 180 : 0)), opacity: l.opacity ?? 1 };
  if (l.kind === "image") {
    const fit = l.fit ?? "cover";
    return (
      <div
        className="table-layer"
        style={{ ...style, backgroundImage: `url("${assetUrl(l.assetId)}")`, backgroundSize: fit === "tile" ? "auto" : fit, backgroundRepeat: fit === "tile" ? "repeat" : "no-repeat", backgroundPosition: "center" }}
      />
    );
  }
  if (l.kind === "text") {
    return (
      <div className="table-layer table-layer-text" style={{ ...style, fontSize: `${l.size ?? 4}cqh`, color: l.color, fontWeight: l.bold ? 700 : undefined }}>
        {l.text}
      </div>
    );
  }
  return (
    <div
      className="table-layer"
      style={{
        ...style,
        background: l.fill ?? "transparent",
        border: l.border ? `2px solid ${l.border}` : undefined,
        borderRadius: l.shape === "ellipse" ? "50%" : `${l.radius ?? 0}cqh`,
      }}
    />
  );
}

/** Every visible layer, with "each player" layers drawn again for each other player's side. */
export function Layers({ layout, opponents = 1 }: { layout: TableLayout | undefined; opponents?: number }) {
  const n = Math.max(1, opponents);
  return (
    <>
      {(layout?.layers ?? [])
        .filter((l) => !l.hidden)
        .flatMap((l) => {
          const out = [<Layer key={l.id} l={l} />];
          if (l.side === "eachPlayer") {
            for (let k = n - 1; k >= 0; k--) out.unshift(<Layer key={`${l.id}-far-${k}`} l={l} mirror seat={{ k, n }} />);
          }
          return out;
        })}
    </>
  );
}

export function StackList({ view }: { view: MatchView }) {
  if (view.stack.length === 0) return null;
  return (
    <section className="table-stack" aria-label="Waiting to resolve">
      <strong>Waiting to resolve</strong>
      <ol className="plain-list small">
        {[...view.stack].reverse().map((e) => (
          <li key={e.id}>
            <strong>{e.ability}</strong> ({playerName(e.controller)}){e.text ? `: ${e.text}` : ""}
            {e.respondsTo !== null && <span className="muted"> · in response to {view.stack.find((x) => x.id === e.respondsTo)?.ability ?? "an ability that is gone"}</span>}
            {e.targets.map((t) => (
              <div key={t.key} className="muted">
                {t.key}: {t.values.map(optionLabel).join(", ") || "none"}
              </div>
            ))}
          </li>
        ))}
      </ol>
    </section>
  );
}

/** A player's own playmat on their half of a free table, over the table's own pictures. */
function HalfMat({ player, far }: { player: number; far?: boolean }) {
  const mat = useDress(player)?.mat;
  return mat ? <div className={`table-half-mat ${far ? "far" : "near"}`} style={matStyle(mat)} aria-hidden /> : null;
}

/** A free layout: a 16:9 table with zones, layers and player info where the creator put them. */
function FreeTable({ ctx, overlay }: { ctx: TableCtx; overlay?: ReactNode }) {
  const { view, seat, layout } = ctx;
  const order = opponentsOf(view, seat);
  const others = order.map((i) => view.players.find((p) => p.index === i)!).filter(Boolean);
  const me = view.players.find((p) => p.index === seat) ?? view.players[0];
  const placed: { z: MatchZoneView; b: TableBox }[] = [];
  const unplaced: MatchZoneView[] = [];
  for (const z of tableZones(view)) {
    const b = z.owner === null && view.board?.layout === "grid" && onBoard(view, z) ? gridBox(view, layout, seat, order) : freeBox(z, layout, seat, order);
    if (b) placed.push({ z, b });
    else unplaced.push(z);
  }
  const info = layout?.playerInfo;
  return (
    <div className="table-free">
      <div className="table-stage" aria-label="Table">
        <Layers layout={layout} opponents={order.length} />
        {others.length === 1 && <HalfMat player={others[0].index} far />}
        <HalfMat player={me.index} />
        {placed.map(({ z, b }) => (
          // Cards fit the box's height unless the zone sets a card size.
          <div key={`${z.zone}-${z.owner}`} className="table-slot-box" style={{ ...boxStyle(b), ["--card-h" as string]: `max(5cqh, min(24cqh, calc(${b.h}cqh - 26px)))` }}>
            <TableZone z={z} ctx={ctx} />
          </div>
        ))}
        {info && (
          <>
            <div className="table-slot-box table-info-box" style={boxStyle(info)} aria-label={`${playerName(me.index)}'s side`} role="group">
              <PlayerInfo player={me} ctx={ctx} />
            </div>
            {others.map((p, k) => (
              <div key={p.index} className="table-slot-box table-info-box" style={boxStyle(seatBox(mirrored(info), k, others.length))} aria-label={`${playerName(p.index)}'s side`} role="group">
                <PlayerInfo player={p} ctx={ctx} />
              </div>
            ))}
          </>
        )}
        {overlay}
      </div>
      {!info && (
        <div className="table-free-info">
          {others.map((p) => (
            <PlayerInfo key={p.index} player={p} ctx={ctx} />
          ))}
          <PlayerInfo player={me} ctx={ctx} />
        </div>
      )}
      {unplaced.length > 0 && (
        <div className="table-tray" aria-label="Zones not placed on the table">
          {unplaced.map((z) => (
            <TableZone key={`${z.zone}-${z.owner}`} z={z} ctx={ctx} />
          ))}
        </div>
      )}
    </div>
  );
}

/**
 * The table surface for the current layout mode. `overlay` is drawn above a
 * designed table (the designer's handles); `parts` are what stands
 * around the cards on a Realms table.
 */
export function TableSurface({ ctx, overlay, parts }: { ctx: TableCtx; overlay?: ReactNode; parts?: Pick<RealmsParts, "start" | "middle" | "end" | "actions"> }) {
  const { view, seat } = ctx;
  if (ctx.layout?.mode === "realms") return <RealmsSurface ctx={ctx} {...parts} />;
  if (ctx.layout?.mode === "free") return <FreeTable ctx={ctx} overlay={overlay} />;
  const zones = tableZones(view);
  const zonesOf = (owner: number | null) => zones.filter((z) => z.owner === owner);
  // In turn order, starting after the player at this side of the table.
  const others = view.players.map((_, i) => view.players[(seat + i) % view.players.length]).filter((p) => p.index !== seat);
  const me = view.players.find((p) => p.index === seat) ?? view.players[0];
  const sides = others.map((p) => <Side key={p.index} player={p} zones={zonesOf(p.index)} ctx={ctx} far />);
  return (
    <div className="table-surface">
      {others.length > 1 ? (
        <div className="table-others" style={{ "--others": others.length } as CSSProperties}>
          {sides}
        </div>
      ) : (
        sides
      )}
      <div className="table-shared" aria-label="Middle of the table">
        {zonesOf(null).map((z) => (
          <TableZone key={z.zone} z={z} ctx={ctx} />
        ))}
        <StackList view={view} />
      </div>
      <Side player={me} zones={zonesOf(me.index)} ctx={ctx} far={false} />
    </div>
  );
}
