// Where every piece of the Realms table sits, in percent of the table. The
// usual places are worked out for a 1920 x 1080 screen the way the stylesheet
// lays the table out, so a table looks the same before and after the first
// piece is moved; the boxes the creator set replace them one by one. No React
// here, so it is easy to test.
import type { MatchView, MatchZoneView, RealmsPart, TableBox, TableLayout } from "../api/types";
import { onBoard, tableZones } from "./board";
import { clampBox } from "./designModel";
import { opponentsOf, zoneArea, zoneDisplay } from "./TableRenderer";

/** How a zone is drawn: cards side by side, one pile, or a hand. */
export type PlaceKind = "row" | "pile" | "hand";
export interface Placed {
  z: MatchZoneView;
  /** On the other player's side. */
  far: boolean;
  kind: PlaceKind;
  box: TableBox;
}
export interface Places {
  zones: Placed[];
  parts: Record<RealmsPart, TableBox>;
  /** The other players' part of the table, shared by several opponents. */
  across: TableBox;
}

export const REALMS_PARTS: Record<RealmsPart, { name: string; about: string }> = {
  you: { name: "Player (yours)", about: "The picture, name and resources of the player at this side. Make the box wide and low to show them in a line." },
  opponent: { name: "Player (opponent)", about: "The other player's picture, name and resources. Make the box wide and low to show them in a line." },
  actions: { name: "Turn and buttons", about: "Whose turn it is, the phases, questions to answer and the big button. Leave it some height: questions need room." },
  menu: { name: "Menu and turn", about: "The match options and the turn number." },
  log: { name: "Log button", about: "Opens and folds away the match log." },
  banner: { name: "Boss and match states", about: "Boss bars, and states of the match such as day and night. Empty in most matches." },
};
export const PART_IDS = Object.keys(REALMS_PARTS) as RealmsPart[];

export type RealmsPresetId = "usual" | "mirrored" | "wide";
export const REALMS_PRESETS: { id: RealmsPresetId; name: string; description: string }[] = [
  { id: "usual", name: "The usual places", description: "Players at the left, piles and the big button at the right." },
  { id: "mirrored", name: "Mirrored", description: "Players at the right, piles and the big button at the left." },
  { id: "wide", name: "Large play area", description: "Players in a line in the corners, so the rows of cards get most of the screen." },
];

/** The zone nearest the middle, where the fighting is, gets the most room; a board gets it all. */
export function rowWeight(z: MatchZoneView, view: MatchView, first = false) {
  const b = onBoard(view, z) ? view.board! : null;
  return b ? (b.layout === "grid" ? 4 : 1 + b.rows * 0.6) : first ? 1.5 : 1;
}

/** Whether any piece was moved from its usual place. */
export function isRearranged(layout: TableLayout | undefined): boolean {
  const d = layout?.realms;
  return Object.values(d?.zones ?? {}).some((z) => z.box || z.opponentBox) || Object.values(d?.parts ?? {}).some(Boolean);
}

// ------------------------------------------------------------ the usual places

const W = 1920;
const H = 1080;
/** Pixels of a 1920 x 1080 screen. */
type Px = [x: number, y: number, w: number, h: number];
const percent = ([x, y, w, h]: Px): TableBox => {
  const r = (v: number) => Math.round(v * 100) / 100;
  return { x: r((x / W) * 100), y: r((y / H) * 100), w: r((w / W) * 100), h: r((h / H) * 100) };
};

/** The measures of an arrangement; the first is the stylesheet's own. */
interface Frame {
  rows: { x: number; w: number };
  farHand: Px;
  nearHand: Px;
  /** Where the rows of cards begin and end. */
  top: number;
  bottom: number;
  /** The piles: the far ones from `top` down, the near ones from `bottom` up. */
  piles: { x: number; w: number; top: number; bottom: number; columns: number };
  parts: Record<Exclude<RealmsPart, "actions">, Px>;
  /** Missing: between the piles. */
  actions?: Px;
}
const USUAL: Frame = {
  rows: { x: 248, w: 1326 },
  farHand: [248, 0, 1326, 74],
  nearHand: [248, 877, 1326, 203],
  top: 84,
  bottom: 865,
  piles: { x: 1590, w: 306, top: 78, bottom: 1058, columns: 3 },
  parts: { you: [24, 744, 208, 310], opponent: [24, 84, 208, 310], menu: [22, 16, 200, 48], log: [1786, 16, 112, 42], banner: [260, 10, 560, 52] },
};
const WIDE: Frame = {
  rows: { x: 24, w: 1570 },
  farHand: [800, 0, 620, 62],
  nearHand: [500, 877, 1080, 203],
  top: 78,
  bottom: 865,
  piles: { x: 1610, w: 286, top: 78, bottom: 812, columns: 2 },
  parts: { you: [24, 912, 460, 140], opponent: [270, 6, 500, 64], menu: [22, 16, 200, 48], log: [1786, 16, 112, 42], banner: [1440, 8, 330, 52] },
  actions: [1600, 824, 296, 246],
};

function sideBySide(list: MatchZoneView[], [x, y, w, h]: Px, gap: number): [MatchZoneView, Px][] {
  const each = (w - gap * (list.length - 1)) / list.length;
  return list.map((z, i) => [z, [x + i * (each + gap), y, each, h]]);
}

/** Rows over each other. `up`: the first is at the bottom. */
function stacked(list: MatchZoneView[], weights: number[], [x, y, w, h]: Px, up: boolean): [MatchZoneView, Px][] {
  const gap = 8;
  const room = h - gap * (list.length - 1);
  const sum = weights.reduce((a, b) => a + b, 0) || 1;
  let at = up ? y + h : y;
  return list.map((z, i) => {
    const tall = (room * weights[i]) / sum;
    const top = up ? at - tall : at;
    at = up ? top - gap : top + tall + gap;
    return [z, [x, top, w, tall]];
  });
}

function pileGrid(list: MatchZoneView[], f: Frame, near: boolean, label: (z: MatchZoneView) => string | undefined): { placed: [MatchZoneView, Px][]; edge: number } {
  const { x, w, top, bottom } = f.piles;
  const columns = Math.min(f.piles.columns, list.length) || 1;
  const rows = Math.ceil(list.length / columns);
  const tall = 130 / (0.62 + 0.38 * Math.min(rows, 3)) + 26;
  // Long names go over two lines, under their pile.
  const line = list.some((z) => (label(z) ?? z.name).length > 10) ? 17 : 0;
  const whole = rows * (tall + line) + 10 * (rows - 1);
  const y0 = near ? bottom - whole : top;
  const cell = (w - 10 * (columns - 1)) / columns;
  const wide = Math.min(cell, 108);
  const placed = list.map((z, i): [MatchZoneView, Px] => [z, [x + (i % columns) * (cell + 10) + (cell - wide) / 2, y0 + Math.floor(i / columns) * (tall + line + 10), wide, tall]]);
  return { placed, edge: list.length ? (near ? y0 : y0 + whole) : near ? bottom : top };
}

function arrange(view: MatchView, seat: number, layout: TableLayout | undefined, f: Frame): Places {
  const all = tableZones(view);
  const foe = opponentsOf(view, seat)[0];
  const of = (owner: number | undefined, area: string) => all.filter((z) => owner !== undefined && z.owner === owner && zoneArea(z, layout) === area);
  const shared = all.filter((z) => z.owner === null);
  const boards = shared.filter((z) => onBoard(view, z));
  const middle = shared.filter((z) => !onBoard(view, z));
  const [farRows, nearRows] = [of(foe, "main"), of(seat, "main")];
  const weights = (list: MatchZoneView[]) => list.map((z, i) => rowWeight(z, view, i === 0));
  const sum = (list: number[]) => list.reduce((a, b) => a + b, 0);
  const [wf, wn, wb] = [sum(weights(farRows)), sum(weights(nearRows)), boards.length ? 4 : 0];

  // From the top: the other player's rows, a board, shared zones, the own rows.
  const between = middle.length ? 150 : 26;
  const margin = boards.length ? 12 : 0;
  const share = (f.bottom - f.top - between - margin + 12) / Math.max(1, wf + wn + wb);
  const farH = Math.max(0, share * wf - 6);
  const nearH = Math.max(0, share * wn - 6);
  const board = Math.max(0, f.bottom - f.top - farH - nearH - between - margin);
  const { x, w } = f.rows;
  const label = (z: MatchZoneView) => layout?.zones?.[z.zone]?.label;
  const [farPiles, nearPiles] = [pileGrid(of(foe, "side"), f, false, label), pileGrid(of(seat, "side"), f, true, label)];
  const px: [MatchZoneView, Px, boolean][] = [];
  const put = (far: boolean, list: [MatchZoneView, Px][]) => list.forEach(([z, b]) => px.push([z, b, far]));
  put(true, stacked(farRows, weights(farRows), [x, f.top, w, farH], true));
  put(false, stacked(nearRows, weights(nearRows), [x, f.bottom - nearH, w, nearH], false));
  put(false, sideBySide(boards, [x, f.top + farH + 6, w, board], 8));
  put(false, sideBySide(middle, [x, f.bottom - nearH - between + 8, w, between - 16], 10));
  put(true, sideBySide(of(foe, "edge"), f.farHand, 20));
  put(false, sideBySide(of(seat, "edge"), f.nearHand, 20));
  put(true, farPiles.placed);
  put(false, nearPiles.placed);

  const actions = f.actions ?? [f.piles.x, farPiles.edge + 12, f.piles.w, Math.max(120, nearPiles.edge - farPiles.edge - 24)];
  const parts = Object.fromEntries(Object.entries({ ...f.parts, actions }).map(([id, b]) => [id, percent(b as Px)])) as Places["parts"];
  const zones = px.map(([z, b, far]): Placed => ({ z, far, kind: "row", box: percent(b) }));
  return { zones, parts, across: { x: 0, y: 0, w: 100, h: 50 } };
}

const mirror = (b: TableBox): TableBox => ({ ...b, x: Math.round((100 - b.x - b.w) * 100) / 100 });

function mirrorAll(p: Places, bar: boolean): Places {
  const keep = (id: string) => !bar && (id === "menu" || id === "log" || id === "banner");
  return { ...p, zones: p.zones.map((z) => ({ ...z, box: mirror(z.box) })), parts: Object.fromEntries(Object.entries(p.parts).map(([id, b]) => [id, keep(id) ? b : mirror(b)])) as Places["parts"] };
}

/** Where everything sits for the player in `seat`: the creator's boxes, and the usual places for the rest. */
export function realmsPlaces(view: MatchView, seat: number, layout: TableLayout | undefined): Places {
  let usual = arrange(view, seat, layout, USUAL);
  if (layout?.panel === "left") usual = mirrorAll(usual, false);
  const d = layout?.realms;
  const zones = usual.zones.map((p): Placed => {
    const set = d?.zones?.[p.z.zone];
    const box = (p.far ? set?.opponentBox : set?.box) ?? p.box;
    const area = p.z.owner === null ? "main" : zoneArea(p.z, layout);
    // A zone from beside the table shows a small heap until its box is wide enough for a row.
    const heap = area === "side" && (zoneDisplay(p.z, layout) === "pile" || (box.w * 16) / (box.h * 9) < 1.3);
    return { ...p, box, kind: area === "edge" ? "hand" : heap ? "pile" : "row" };
  });
  const parts = { ...usual.parts, ...Object.fromEntries(Object.entries(d?.parts ?? {}).filter(([, b]) => b)) };
  const theirs = [...zones.filter((p) => p.far && p.kind !== "pile").map((p) => p.box), parts.opponent];
  const x = Math.min(...theirs.map((b) => b.x));
  const bottom = Math.max(...theirs.map((b) => b.y + b.h));
  const across = { x, y: 0, w: Math.max(...theirs.map((b) => b.x + b.w)) - x, h: Math.min(60, Math.max(25, bottom)) };
  return { zones, parts, across };
}

/** The layout with its pieces where a preset puts them. Decorations stay. */
export function realmsPreset(id: RealmsPresetId, view: MatchView, layout: TableLayout): TableLayout {
  const layers = layout.realms?.layers;
  const next: TableLayout = { ...layout, mode: "realms", realms: layers ? { layers } : undefined };
  if (id === "usual") return next;
  const base = { ...next, panel: undefined };
  const places = id === "wide" ? arrange(view, 0, base, WIDE) : mirrorAll(arrange(view, 0, base, USUAL), true);
  const zones: NonNullable<NonNullable<TableLayout["realms"]>["zones"]> = {};
  for (const p of places.zones) zones[p.z.zone] = { ...zones[p.z.zone], [p.far ? "opponentBox" : "box"]: clampBox(p.box) };
  const parts = Object.fromEntries(Object.entries(places.parts).map(([k, b]) => [k, clampBox(b)]));
  return { ...next, realms: { zones, parts, ...(layers ? { layers } : {}) } };
}
