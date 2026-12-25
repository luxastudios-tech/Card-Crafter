// Pure helpers for the table designer: presets, the sample match drawn on the
// canvas, new layers, and box arithmetic. No React here, so it is easy to test.
import type { BoardRules, AmountLook, Card, GameRules, MatchCardView, MatchView, MatchZoneView, RealmsDesign, SetupSnapshot, TableBox, TableLayer, TableLayout, Zone, ZoneLayout } from "../api/types";

export type PresetId = "classic" | "arena" | "compact";
export const PRESETS: { id: PresetId; name: string; description: string }[] = [
  { id: "classic", name: "Classic", description: "Play area in the middle of each side, piles on the right, hand at the edge." },
  { id: "arena", name: "Wide arena", description: "Large play areas, piles on the left, a narrow hand strip." },
  { id: "compact", name: "Compact", description: "Everything in one band per side, leaving room for a big background." },
];

const round = (v: number) => Math.round(v * 10) / 10;

export function clampBox(b: TableBox): TableBox {
  const w = Math.min(100, Math.max(2, b.w));
  const h = Math.min(100, Math.max(2, b.h));
  return { x: round(Math.min(100 - w, Math.max(0, b.x))), y: round(Math.min(100 - h, Math.max(0, b.y))), w: round(w), h: round(h) };
}

/** `moved`: only its place changed, so its size stays. */
export function snapBox(b: TableBox, grid: number, moved = false): TableBox {
  if (grid <= 0) return clampBox(b);
  const s = (v: number) => Math.round(v / grid) * grid;
  if (moved) return clampBox({ ...b, x: s(b.x), y: s(b.y) });
  return clampBox({ x: s(b.x), y: s(b.y), w: Math.max(grid, s(b.w)), h: Math.max(grid, s(b.h)) });
}

/** Boxes for each zone of the viewer's side (and shared zones) in a preset. */
export function presetLayout(preset: PresetId, zones: Zone[], keep: TableLayout | undefined): TableLayout {
  const own = zones.filter((z) => !z.shared);
  const shared = zones.filter((z) => z.shared);
  const play = own.filter((z) => z.role === "play");
  const hand = own.filter((z) => z.role === "hand");
  const piles = own.filter((z) => z.role === "deck" || z.role === "discard" || z.role === "other");
  const out: Record<string, ZoneLayout> = {};
  const put = (z: Zone, box: TableBox, extra: Partial<ZoneLayout> = {}) => {
    out[z.id] = { ...(keep?.zones?.[z.id] ?? {}), ...extra, box: clampBox(box) };
    delete out[z.id].opponentBox;
  };
  // The viewer's half is y 50..100; the other half is its mirror.
  const spread = (list: Zone[], x: number, y: number, w: number, h: number, vertical: boolean) =>
    list.forEach((z, i) => {
      const n = list.length;
      if (vertical) put(z, { x, y: y + (h / n) * i, w, h: h / n - 1 });
      else put(z, { x: x + (w / n) * i, y, w: w / n - 1, h });
    });
  let mat: TableBox;
  if (preset === "classic") {
    spread(play, 8, 56, 72, 22, false);
    spread(piles, 82, 56, 12, 40, true);
    spread(hand, 18, 80, 60, 19, false);
    spread(shared, 30, 44, 40, 11, false);
    mat = { x: 4, y: 54, w: 92, h: 45 };
  } else if (preset === "arena") {
    spread(play, 16, 53, 80, 30, false);
    spread(piles, 2, 53, 12, 46, true);
    spread(hand, 22, 85, 68, 14, false);
    spread(shared, 35, 45, 30, 9, false);
    mat = { x: 14, y: 52, w: 84, h: 47 };
  } else {
    spread(play, 18, 62, 56, 20, false);
    spread(piles, 76, 62, 16, 20, false);
    spread(hand, 25, 84, 50, 15, false);
    spread(shared, 38, 47, 24, 8, false);
    mat = { x: 16, y: 60, w: 78, h: 39 };
  }
  for (const z of play) out[z.id].display = out[z.id].display ?? "row";
  const decorations = (keep?.layers ?? []).filter((l) => l.id !== "playmat");
  const playmat: TableLayer = { id: "playmat", name: "Playmat", kind: "shape", shape: "rectangle", fill: keep?.theme?.matColor ?? "#2f6b45", radius: 2, box: mat, side: "eachPlayer", opacity: 0.9 };
  return {
    ...(keep ?? {}),
    mode: "free",
    opponent: "mirror",
    zones: out,
    layers: [playmat, ...decorations],
    playerInfo: preset === "arena" ? { x: 2, y: 47.5, w: 32, h: 4.5 } : { x: 1, y: 50.5, w: 28, h: 4.5 },
  };
}

let counter = 0;
export function newLayerId(layout: TableLayout | undefined, base: string): string {
  const taken = new Set((layout?.layers ?? []).map((l) => l.id));
  let id = base;
  while (taken.has(id)) id = `${base}-${(++counter).toString(36)}`;
  return id;
}

export function newLayer(kind: "image" | "text" | "shape", layout: TableLayout | undefined, assetId?: string): TableLayer {
  const box = { x: 40, y: 40, w: 20, h: kind === "text" ? 8 : 20 };
  if (kind === "image") return { id: newLayerId(layout, "image"), name: "Image", kind: "image", assetId: assetId ?? "", box };
  if (kind === "text") return { id: newLayerId(layout, "text"), name: "Text", kind: "text", text: "Title", size: 5, bold: true, color: "#ffffff", box };
  return { id: newLayerId(layout, "shape"), name: "Shape", kind: "shape", shape: "rectangle", fill: "#000000", radius: 2, box, opacity: 0.4 };
}

/** A cleared color is no color. */
const cleanLayers = (layers: TableLayer[]) => layers.map((l) => Object.fromEntries(Object.entries(l).filter(([k, v]) => !(v === "" && (k === "color" || k === "fill" || k === "border")))) as unknown as TableLayer);

/** Drop empty and default values so an untouched table stays out of the rules file. */
export function cleanTable(t: TableLayout): TableLayout | undefined {
  const theme: Record<string, string> = {};
  for (const [k, v] of Object.entries(t.theme ?? {})) {
    if (v !== undefined && v !== "" && !(k === "backgroundFit" && v === "cover")) theme[k] = v as string;
  }
  const zones: Record<string, ZoneLayout> = {};
  for (const [id, z] of Object.entries(t.zones ?? {})) {
    const c: ZoneLayout = {};
    if (z.area && z.area !== "auto") c.area = z.area;
    if (z.display && z.display !== "auto") c.display = z.display;
    if (z.box) c.box = z.box;
    if (z.opponentBox) c.opponentBox = z.opponentBox;
    if (z.cardSize) c.cardSize = z.cardSize;
    if (z.label) c.label = z.label;
    const f = Object.fromEntries(Object.entries(z.frame ?? {}).filter(([, v]) => v !== undefined && v !== "" && v !== false));
    if (Object.keys(f).length) c.frame = f;
    if (z.spread !== undefined) c.spread = z.spread;
    if (z.drawMotion && z.drawMotion !== "slide") c.drawMotion = z.drawMotion;
    if (z.drawEffect && (z.drawEffect.effect || z.drawEffect.off)) c.drawEffect = z.drawEffect;
    if (Object.keys(c).length) zones[id] = c;
  }
  const out: TableLayout = {};
  if (t.cardBackAssetId) out.cardBackAssetId = t.cardBackAssetId;
  if (Object.keys(zones).length) out.zones = zones;
  if (Object.keys(theme).length) out.theme = theme;
  if (t.mode === "free" || t.mode === "realms") out.mode = t.mode;
  if (t.opponent === "own") out.opponent = "own";
  if (t.layers?.length) out.layers = cleanLayers(t.layers);
  if (t.playerInfo) out.playerInfo = t.playerInfo;
  if (t.panel === "left") out.panel = "left";
  if (t.hoverZoom) out.hoverZoom = t.hoverZoom;
  if (t.showElements) out.showElements = true;
  if (t.centerPopups) out.centerPopups = true;
  if (t.coach) out.coach = true;
  if (t.replays) out.replays = true;
  const realms = cleanRealms(t.realms);
  if (realms) out.realms = realms;
  const amounts: Record<string, AmountLook> = {};
  for (const [id, a] of Object.entries(t.amounts ?? {})) {
    const c: AmountLook = {};
    if (a.style && a.style !== "number") c.style = a.style;
    if (a.color) c.color = a.color;
    if (a.iconAssetId) c.iconAssetId = a.iconAssetId;
    if (a.hideName) c.hideName = true;
    if (a.max !== undefined && a.max !== null && Number.isFinite(a.max)) c.max = a.max;
    if (Object.keys(c).length) amounts[id] = c;
  }
  if (Object.keys(amounts).length) out.amounts = amounts;
  return Object.keys(out).length ? out : undefined;
}

function cleanRealms(d: RealmsDesign | undefined): RealmsDesign | undefined {
  const out: RealmsDesign = {};
  const zones: NonNullable<RealmsDesign["zones"]> = {};
  for (const [id, z] of Object.entries(d?.zones ?? {})) {
    if (z.box || z.opponentBox) zones[id] = { ...(z.box ? { box: z.box } : {}), ...(z.opponentBox ? { opponentBox: z.opponentBox } : {}) };
  }
  if (Object.keys(zones).length) out.zones = zones;
  const parts = Object.fromEntries(Object.entries(d?.parts ?? {}).filter(([, b]) => b));
  if (Object.keys(parts).length) out.parts = parts;
  if (d?.layers?.length) out.layers = cleanLayers(d.layers);
  return Object.keys(out).length ? out : undefined;
}

/** The rules with `table` replaced (or removed when empty). */
export function withTable(rules: GameRules, table: TableLayout | undefined): GameRules {
  const next = { ...rules, table: table ? cleanTable(table) : undefined };
  if (!next.table) delete next.table;
  return next;
}

/** A made-up match on the project's zones and cards, drawn on the designer canvas as Player 1 sees it (2 to 4 players). */
export function sampleView(snap: SetupSnapshot, cards: Card[], playerCount = 2): MatchView {
  const seats = Array.from({ length: Math.min(4, Math.max(2, playerCount)) }, (_, i) => i);
  let next = 1;
  const pick = (n: number, owner: number): MatchCardView[] =>
    cards.length === 0
      ? []
      : Array.from({ length: n }, (_, i) => {
          const c = cards[(i + owner * 3 + next) % cards.length];
          return {
            instance: next++,
            cardId: c.id,
            name: c.name,
            cardTypeId: c.cardTypeId,
            owner,
            controller: owner,
            values: c.values,
            changed: [],
            keywords: [],
            counters: {},
            attachedTo: null,
            token: false,
            activated: [],
            tapped: false,
            faceDown: false,
            hidden: false,
          };
        });
  const zone = (z: Zone, owner: number | null): MatchZoneView => {
    const seen = owner === null || owner === 0 || z.visibility === "public";
    const count = z.role === "deck" ? 24 : z.role === "hand" ? 5 : z.role === "play" ? 3 : z.role === "discard" ? 2 : 1;
    const visible = z.visibility !== "hidden" && seen;
    return { zone: z.id, name: z.name, role: z.role, owner, visibility: z.visibility, count, cards: visible ? pick(count, owner ?? 0) : null };
  };
  const zones = snap.rules.zones.flatMap((z) => (z.shared ? [zone(z, null)] : seats.map((p) => zone(z, p))));
  const board = snap.rules.board && sampleBoard(snap.rules.board, zones);
  return {
    viewer: { type: "player", player: 0 },
    turn: 3,
    activePlayer: 0,
    firstPlayer: 0,
    phase: snap.rules.phases[0] ? { id: snap.rules.phases[0].id, name: snap.rules.phases[0].name, index: 0 } : { id: "", name: "", index: 0 },
    status: { type: "playing" },
    developerMode: false,
    players: seats.map((index) => ({ index, resources: snap.resources.map((r) => ({ id: r.id, name: r.name, value: 5 })), pools: [], outcome: null })),
    zones,
    stack: [],
    choice: null,
    responses: false,
    priority: null,
    log: [],
    version: 0,
    ...(board ? { board } : {}),
  };
}

/** The board, with the sample cards of its zone standing on it. */
function sampleBoard(b: BoardRules, zones: MatchZoneView[]): NonNullable<MatchView["board"]> {
  for (const z of zones.filter((x) => x.zone === b.zone))
    (z.cards ?? []).forEach((c, i) => {
      const p = z.owner ?? 0;
      const column = i % b.columns;
      if (b.layout === "lanes") {
        if (i < b.columns * b.rows) c.place = { column, row: Math.floor(i / b.columns), side: p };
      } else if (p < 2 && i < b.columns) c.place = { column, row: p === 0 ? b.rows - 1 : 0 };
    });
  const names = b.layout === "lanes" ? Array.from({ length: b.columns }, (_, i) => b.names?.[i]?.trim() || `Lane ${i + 1}`) : [];
  return { layout: b.layout, zone: b.zone, columns: b.columns, rows: b.rows, names };
}
