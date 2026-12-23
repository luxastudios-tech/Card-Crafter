// The parts of the spreadsheet view without a screen: changed cells, copying
// and pasting, filling, and which columns are shown.
import type { CardGrid, GridColumn, GridEdits, GridRow } from "./api";

export const NAME = "$name";

/** A block of cells by row and column number, ends included. */
export interface Block {
  top: number;
  left: number;
  bottom: number;
  right: number;
}
export interface Spot {
  row: number;
  col: number;
}
export const blockOf = (a: Spot, b: Spot): Block => ({ top: Math.min(a.row, b.row), bottom: Math.max(a.row, b.row), left: Math.min(a.col, b.col), right: Math.max(a.col, b.col) });
export const inside = (b: Block, row: number, col: number) => row >= b.top && row <= b.bottom && col >= b.left && col <= b.right;

export const savedText = (row: GridRow, col: string) => row.cells[col] ?? "";
export const textAt = (edits: GridEdits, row: GridRow, col: string) => edits[row.id]?.[col]?.text ?? savedText(row, col);
export const countCells = (edits: GridEdits) => Object.values(edits).reduce((n, cells) => n + Object.keys(cells).length, 0);

/** The edits with some cells changed. A cell back at what is saved is no edit. */
export function withCells(edits: GridEdits, changes: { row: GridRow; col: string; text: string }[]): GridEdits {
  const next = { ...edits };
  for (const { row, col, text } of changes) {
    const cells = { ...next[row.id] };
    if (text === savedText(row, col)) delete cells[col];
    else cells[col] = { was: savedText(row, col), text };
    if (Object.keys(cells).length) next[row.id] = cells;
    else delete next[row.id];
  }
  return next;
}

/** What is left to save after `sent` was, and the cards in `fine` were saved. */
export function afterSave(edits: GridEdits, sent: GridEdits, fine: string[]): GridEdits {
  const next = { ...edits };
  for (const id of fine) {
    const cells = { ...next[id] };
    for (const [col, e] of Object.entries(sent[id] ?? {})) {
      if (!cells[col]) continue;
      if (cells[col].text === e.text) delete cells[col];
      // Typed on while it was being saved.
      else cells[col] = { ...cells[col], was: e.text };
    }
    if (Object.keys(cells).length) next[id] = cells;
    else delete next[id];
  }
  return next;
}

/** Cells as spreadsheets put them on the clipboard. */
export function toClipboard(cells: string[][]): string {
  return cells.map((r) => r.map((t) => (/["\t\n\r]/.test(t) ? `"${t.replaceAll('"', '""')}"` : t)).join("\t")).join("\n");
}

/** Reads cells copied in a spreadsheet: tabs, lines, and quotes around cells with either in them. */
export function fromClipboard(text: string): string[][] {
  const rows: string[][] = [[]];
  let cell = "";
  let i = 0;
  const s = text.replace(/\r\n?/g, "\n").replace(/\n$/, "");
  while (i <= s.length) {
    // A cell starts here.
    if (s[i] === '"') {
      const end = closing(s, i);
      if (end > 0) {
        cell = s.slice(i + 1, end).replaceAll('""', '"');
        i = end + 1;
      }
    }
    while (i < s.length && s[i] !== "\t" && s[i] !== "\n") cell += s[i++];
    rows[rows.length - 1].push(cell);
    cell = "";
    if (s[i] === "\n") rows.push([]);
    i++;
  }
  return rows;
}
/** The quote that ends the cell started by the one at `from`, or -1 when the quote is just text. */
function closing(s: string, from: number): number {
  for (let i = from + 1; i < s.length; i++) {
    if (s[i] !== '"') continue;
    if (s[i + 1] === '"') i++;
    else return i + 1 >= s.length || s[i + 1] === "\t" || s[i + 1] === "\n" ? i : -1;
  }
  return -1;
}

export interface Put {
  row: GridRow;
  col: string;
  text: string;
}
export interface PutResult {
  changes: Put[];
  /** Cells that hold something a cell can not take, such as abilities. */
  locked: number;
  /** Cells past the last row or column. */
  outside: number;
  block: Block;
}

/** Puts pasted cells at a selection. One cell fills all of it. */
export function pasteAt(cells: string[][], at: Block, rows: GridRow[], columns: GridColumn[]): PutResult {
  const single = cells.length === 1 && cells[0].length === 1;
  const height = single ? at.bottom - at.top + 1 : cells.length;
  const width = single ? at.right - at.left + 1 : Math.max(...cells.map((r) => r.length));
  const out: PutResult = { changes: [], locked: 0, outside: 0, block: { ...at, bottom: Math.min(rows.length - 1, at.top + height - 1), right: Math.min(columns.length - 1, at.left + width - 1) } };
  for (let r = 0; r < height; r++)
    for (let c = 0; c < width; c++) {
      const text = single ? cells[0][0] : cells[r][c];
      if (text === undefined) continue;
      const row = rows[at.top + r];
      const column = columns[at.left + c];
      if (!row || !column) out.outside++;
      else if (!column.editable) out.locked++;
      else out.changes.push({ row, col: column.id, text: text.trim() });
    }
  return out;
}

/** Repeats the rows of `from` down to `bottom`. */
export function fillDown(edits: GridEdits, from: Block, bottom: number, rows: GridRow[], columns: GridColumn[]): Put[] {
  const out: Put[] = [];
  const height = from.bottom - from.top + 1;
  for (let r = from.bottom + 1; r <= Math.min(bottom, rows.length - 1); r++)
    for (let c = from.left; c <= from.right; c++) {
      if (!columns[c].editable) continue;
      out.push({ row: rows[r], col: columns[c].id, text: textAt(edits, rows[from.top + ((r - from.top) % height)], columns[c].id) });
    }
  return out;
}

/** How the columns of one card type are shown. */
export interface ColumnLook {
  order: string[];
  hidden: string[];
  widths: Record<string, number>;
}
export const NO_LOOK: ColumnLook = { order: [], hidden: [], widths: {} };

export function readLook(raw: string | null): ColumnLook {
  try {
    const v = JSON.parse(raw ?? "") as Partial<ColumnLook>;
    const list = (x: unknown) => (Array.isArray(x) ? x.filter((i): i is string => typeof i === "string") : []);
    const widths = v.widths && typeof v.widths === "object" ? Object.fromEntries(Object.entries(v.widths).filter(([, w]) => typeof w === "number" && w >= 40 && w <= 1200)) : {};
    return { order: list(v.order), hidden: list(v.hidden), widths };
  } catch {
    return NO_LOOK;
  }
}

/** All columns in the order picked; new ones keep their place at the end. The name is always first. */
export function ordered(columns: GridColumn[], look: ColumnLook): GridColumn[] {
  const at = (c: GridColumn) => {
    if (c.id === NAME) return -1;
    const i = look.order.indexOf(c.id);
    return i < 0 ? look.order.length + columns.indexOf(c) : i;
  };
  return [...columns].sort((a, b) => at(a) - at(b));
}
export const visible = (columns: GridColumn[], look: ColumnLook) => ordered(columns, look).filter((c) => c.id === NAME || !look.hidden.includes(c.id));

/** Moves a column to where another one is. */
export function moveColumn(columns: GridColumn[], look: ColumnLook, id: string, to: string): ColumnLook {
  const ids = ordered(columns, look).map((c) => c.id);
  const target = ids.indexOf(to);
  if (id === NAME || to === NAME || id === to || !ids.includes(id) || target < 0) return look;
  const rest = ids.filter((x) => x !== id);
  rest.splice(target, 0, id);
  return { ...look, order: rest };
}

export function widthOf(c: GridColumn, look: ColumnLook): number {
  const set = look.widths[c.id];
  if (set) return set;
  if (c.id === NAME) return 190;
  switch (c.kind) {
    case "longText":
      return 320;
    case "number":
    case "boolean":
      return Math.max(80, c.label.length * 9 + 24);
    case "image":
    case "abilities":
      return 170;
    default:
      return 150;
  }
}

/** What to type in a column, for its heading. */
export function hint(c: GridColumn): string {
  if (!c.editable) return "Open the card to change this";
  switch (c.kind) {
    case "cost":
      return 'An amount for each resource, such as "2 Energy; 1 Gold"';
    case "elementCost":
      return 'An amount for each element, such as "2 Fire; 1 any"';
    case "keywords":
      return 'Names with ";" between them, and a value after the name if it has one: "Swift; Armor 2"';
    case "boolean":
      return "yes or no";
    case "number":
      return "A number, or X";
    default:
      return c.many ? 'Several fit, with ";" between them' : "";
  }
}

/** Unsaved cells stay while other screens are open, until the app closes. */
export interface Draft {
  edits: GridEdits;
  undo: GridEdits[];
  redo: GridEdits[];
  /** Names of the changed cards, for those a filter hides. */
  names: Record<string, string>;
}
const drafts = new Map<string, Draft>();
export const EMPTY: Draft = { edits: {}, undo: [], redo: [], names: {} };
export const draftOf = (projectId: string) => drafts.get(projectId) ?? EMPTY;
export const keepDraft = (projectId: string, d: Draft) => void drafts.set(projectId, d);

export const changedOutside = (edits: GridEdits, grid: CardGrid | null) => Object.keys(edits).filter((id) => !grid?.rows.some((r) => r.id === id));
