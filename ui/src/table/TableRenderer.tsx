// The game table renderer: draws a match on the table the creator designed
// (`rules.table`). The Play screen, the table designer's canvas and (later)
// the CardForge Player all draw through this file, the way cards all draw
// through render/CardFace. Presentation only: it never decides what a
// player may see; it draws the view the engine sent.
import { useState, type CSSProperties, type DragEvent, type ReactNode } from "react";
import { termLower } from "./terms";
import { assetUrl } from "../api/client";
import type { Card, MatchCardView, MatchCommand, MatchView, MatchZoneView, TableArea, TableBox, TableLayer, TableLayout, ZoneDisplay, ZoneLayout } from "../api/types";
import { CardFace } from "../render/CardFace";
import { AmountView, ElementChips, ZoomPreview, handSlotStyle, useHoverZoom } from "./battle";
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
  if (t.backgroundAssetId) {
    v["--table-bg-image"] = `url("${assetUrl(t.backgroundAssetId)}")`;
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
  if (t.fontAssetId) v["--table-font"] = `"${TABLE_FONT}"${t.fontFamily ? `, "${t.fontFamily}"` : ""}, var(--font, system-ui)`;
  else if (t.fontFamily) v["--table-font"] = `"${t.fontFamily}", var(--font, system-ui)`;
  return v as CSSProperties;
}

// ------------------------------------------------------------ table pieces

export interface TableCtx extends Ctx {
  layout: TableLayout | undefined;
  act: (cmd: MatchCommand, player?: number) => void;
  /** Card being dragged from a hand. */
  dragging: number | null;
  setDragging: (i: number | null) => void;
}

export function CardBack({ layout, label }: { layout: TableLayout | undefined; label?: string }) {
  return layout?.cardBackAssetId ? (
    <img className="table-back" src={assetUrl(layout.cardBackAssetId)} alt={label ?? "Card back"} draggable={false} />
  ) : (
    <span className="table-back table-back-plain" role="img" aria-label={label ?? "Card back"} />
  );
}

function TableCard({ c, ctx, draggable, role, slotStyle }: { c: MatchCardView; ctx: TableCtx; draggable: boolean; role?: string; slotStyle?: CSSProperties }) {
  const printed = c.hidden ? undefined : ctx.cards.get(c.cardId);
  const face: Card | null = printed ? { ...printed, name: c.name, values: c.values } : null;
  const hz = ctx.layout?.hoverZoom;
  const zoom = useHoverZoom(hz, !!face && ctx.dragging === null && (!!hz?.allZones || role === "hand"));
  const choosable = ctx.choosing !== null && ctx.view.choice?.options.some((o) => o.type === "card" && o.instance === c.instance);
  const cls = ["table-card", ctx.selected === c.instance ? "selected" : "", choosable ? "choosable" : "", ctx.choosing?.has(c.instance) ? "picked" : "", c.tapped ? "tapped" : "", c.faceDown && !c.hidden ? "own-face-down" : ""].join(" ");
  const name = cardName(c);
  return (
    <li className="table-slot" style={slotStyle}>
      <button
        type="button"
        className={cls}
        data-instance={c.instance}
        aria-label={`${name} (#${c.instance})`}
        aria-pressed={ctx.selected === c.instance}
        title={name}
        draggable={draggable}
        onMouseEnter={(e) => zoom.enter(e.currentTarget)}
        onMouseLeave={zoom.leave}
        onMouseDown={zoom.leave}
        onDragStart={(e) => {
          zoom.leave();
          e.dataTransfer.setData("text/plain", String(c.instance));
          e.dataTransfer.effectAllowed = "move";
          ctx.setDragging(c.instance);
        }}
        onDragEnd={() => ctx.setDragging(null)}
        onClick={() => ctx.onSelect(c)}
      >
        {c.hidden ? <CardBack layout={ctx.layout} label="Face-down card" /> : face ? <CardFace card={face} snap={ctx.snap} fallback={<span className="table-card-text">{name}</span>} /> : <span className="table-card-text">{name}</span>}
        {face && <ElementChips card={face} snap={ctx.snap} layout={ctx.layout} />}
        {(c.faceDown && !c.hidden) || c.token || c.leader || Object.keys(c.counters).length > 0 ? (
          <span className="table-card-badges">
            {c.leader && <span className="badge good">{ctx.snap.rules.deck.leader?.label.trim() || "Leader"}</span>}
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
      {zoom.rect && face && <ZoomPreview rect={zoom.rect} card={face} snap={ctx.snap} size={hz?.size ?? 55} name={name} />}
    </li>
  );
}


export function PlayerInfo({ player, ctx, style }: { player: MatchView["players"][number]; ctx: TableCtx; style?: CSSProperties }) {
  const { view } = ctx;
  return (
    <div className="table-side-head" style={style} data-player={player.index}>
      <strong>{player.name || playerName(player.index)}</strong>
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

export function TableZone({ z, ctx, style }: { z: MatchZoneView; ctx: TableCtx; style?: CSSProperties }) {
  const display = zoneDisplay(z, ctx.layout);
  const label = `${z.name}${z.owner === null ? "" : ` of ${playerName(z.owner)}`}`;
  const zl = ctx.layout?.zones?.[z.zone];
  const frame = zl?.frame;
  const shown = zl?.label || z.name;
  const [over, setOver] = useState(false);
  // A card dragged from a hand can be dropped on a zone it may be played to.
  const dragged = ctx.dragging !== null ? ctx.view.zones.flatMap((h) => (h.role === "hand" ? h.cards ?? [] : [])).find((x) => x.instance === ctx.dragging) : undefined;
  const ty = dragged ? ctx.snap.cardTypes.find((t) => t.id === dragged.cardTypeId) : undefined;
  // A player's own view says exactly where each card can be played now; the
  // developer view (no action list) allows the card type's play zones.
  const fromActions = ctx.view.actions && dragged ? ctx.view.actions.play.find((p) => p.instance === dragged.instance)?.zones ?? [] : null;
  const allowed = fromActions ?? (ty?.data.restrictions.playZones.length ? ty.data.restrictions.playZones : ctx.snap.rules.zones.filter((x) => x.role === "play").map((x) => x.id));
  const droppable = !!dragged && (z.owner === null || z.owner === dragged.controller) && allowed.includes(z.zone);
  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    setOver(false);
    const instance = Number(e.dataTransfer.getData("text/plain"));
    ctx.setDragging(null);
    if (!droppable || !Number.isFinite(instance) || !dragged) return;
    ctx.act({ type: "playCard", instance, zone: z.zone, payment: [] }, dragged.controller);
  };
  const devDraw = z.role === "deck" && z.owner !== null && ctx.view.developerMode;
  // Manual draw: the active player draws from their own deck, up to the draw limit.
  const draw = ctx.view.draw;
  const ownDraw = z.role === "deck" && z.owner !== null && draw?.mode === "manual" && z.owner === ctx.view.activePlayer && (ctx.view.actions ? !!ctx.view.actions.draw : ctx.view.developerMode && draw.left > 0);
  const drawNow = () => ownDraw && ctx.act({ type: "drawCard" }, z.owner!);
  const cards = z.cards;
  return (
    <section
      data-zone={z.zone}
      data-owner={z.owner ?? "shared"}
      className={`table-zone display-${display} role-${z.role}${droppable ? " droppable" : ""}${over && droppable ? " over" : ""}${frame?.hideFrame ? " frameless" : ""}`}
      aria-label={label}
      style={{ ...zoneStyle(zl), ...style }}
      onDragOver={(e) => {
        if (!droppable) return;
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={onDrop}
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
      {display === "pile" ? (
        <div className="table-pile">
          {z.count === 0 ? (
            <span className="table-empty">Empty</span>
          ) : cards && cards.length > 0 && z.role !== "deck" ? (
            <ul className="plain-list">
              <TableCard c={cards[0]} ctx={ctx} role={z.role} draggable={false} />
            </ul>
          ) : (
            ownDraw ? (
              <button type="button" className="table-draw" onClick={drawNow} aria-label={`Draw from ${label}`} title="Click to draw">
                <CardBack layout={ctx.layout} label={`${label}: ${z.count} face-down cards`} />
              </button>
            ) : (
              <CardBack layout={ctx.layout} label={`${label}: ${z.count} face-down cards`} />
            )
          )}
        </div>
      ) : cards === null ? (
        <ul className={`table-cards ${display}${z.owner !== null && z.owner !== ctx.seat ? " far" : ""}`} aria-label={`${z.count} face-down cards`}>
          {Array.from({ length: Math.min(z.count, 12) }, (_, i) => (
            <li key={i} className="table-slot" style={display === "hand" ? handSlotStyle(i, Math.min(z.count, 12), zl?.spread) : undefined}>
              <CardBack layout={ctx.layout} />
            </li>
          ))}
        </ul>
      ) : cards.length === 0 ? (
        <span className="table-empty">{droppable ? "Drop here to play" : "Empty"}</span>
      ) : (
        <ul className={`table-cards ${display}`}>
          {cards.map((c, i) => (
            <TableCard key={c.instance} c={c} ctx={ctx} role={z.role} slotStyle={display === "hand" ? handSlotStyle(i, cards.length, zl?.spread) : undefined} draggable={z.role === "hand" && (ctx.view.developerMode || (ctx.view.actions ? ctx.view.actions.play.some((p) => p.instance === c.instance) : c.controller === ctx.seat))} />
          ))}
        </ul>
      )}
    </section>
  );
}

export function Side({ player, zones, ctx, far }: { player: MatchView["players"][number]; zones: MatchZoneView[]; ctx: TableCtx; far: boolean }) {
  const { view } = ctx;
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
      <div className="table-mat">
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
 * Where a zone sits in a free layout, for a viewer in `seat`. Shared zones use
 * their one box; the viewer's zones their box; the first other player's zones
 * the mirror of it (or their own box). Null: not placed.
 */
export function freeBox(z: Pick<MatchZoneView, "zone" | "owner">, layout: TableLayout | undefined, seat: number, opponent: number | null): TableBox | null {
  const zl = layout?.zones?.[z.zone];
  const b = zl?.box;
  if (z.owner === null) return b ?? null;
  if (z.owner === seat) return b ?? null;
  if (z.owner === opponent) {
    if (layout?.opponent === "own" && zl?.opponentBox) return zl.opponentBox;
    return b ? mirrored(b) : null;
  }
  return null;
}

function Layer({ l, mirror }: { l: TableLayer; mirror?: boolean }) {
  const b = mirror ? mirrored(l.box) : l.box;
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

/** Every visible layer, with "each player" layers drawn again for the other side. */
export function Layers({ layout }: { layout: TableLayout | undefined }) {
  return (
    <>
      {(layout?.layers ?? [])
        .filter((l) => !l.hidden)
        .flatMap((l) => {
          const out = [<Layer key={l.id} l={l} />];
          if (l.side === "eachPlayer") out.unshift(<Layer key={`${l.id}-far`} l={l} mirror />);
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

/** A free layout: a 16:9 table with zones, layers and player info where the creator put them. */
function FreeTable({ ctx, overlay }: { ctx: TableCtx; overlay?: ReactNode }) {
  const { view, seat, layout } = ctx;
  const others = view.players.filter((p) => p.index !== seat);
  const opponent = others[0]?.index ?? null;
  const me = view.players.find((p) => p.index === seat) ?? view.players[0];
  const placed: { z: MatchZoneView; b: TableBox }[] = [];
  const unplaced: MatchZoneView[] = [];
  for (const z of view.zones) {
    const b = freeBox(z, layout, seat, opponent);
    if (b) placed.push({ z, b });
    else unplaced.push(z);
  }
  const info = layout?.playerInfo;
  return (
    <div className="table-free">
      <div className="table-stage" aria-label="Table">
        <Layers layout={layout} />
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
            {opponent !== null && (
              <div className="table-slot-box table-info-box" style={boxStyle(mirrored(info))} aria-label={`${playerName(opponent)}'s side`} role="group">
                <PlayerInfo player={others[0]} ctx={ctx} />
              </div>
            )}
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

/** The table surface for the current layout mode. `overlay` is drawn above a free table (the designer's handles). */
export function TableSurface({ ctx, overlay }: { ctx: TableCtx; overlay?: ReactNode }) {
  const { view, seat } = ctx;
  if (ctx.layout?.mode === "free") return <FreeTable ctx={ctx} overlay={overlay} />;
  const zonesOf = (owner: number | null) => view.zones.filter((z) => z.owner === owner);
  const others = view.players.filter((p) => p.index !== seat);
  const me = view.players.find((p) => p.index === seat) ?? view.players[0];
  return (
    <div className="table-surface">
      {others.map((p) => (
        <Side key={p.index} player={p} zones={zonesOf(p.index)} ctx={ctx} far />
      ))}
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
