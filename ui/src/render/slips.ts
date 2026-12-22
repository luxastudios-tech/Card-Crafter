// Low-ink playtest slips: a card as plain black text on white, at the card's
// size, to slide into a sleeve in front of another card. Each slip has a
// fingerprint of its text, so only cards whose text changed need printing
// again.
import type { Ability, Card, LibraryEffect, SetupSnapshot } from "../api/types";
import { describeAbility } from "../effects/describe";
import { backSideCard } from "./back";
import { FONT_STACKS, cardType, fieldText, inlineIcon, keywordSegments, templateForCard, type Segment } from "./resolve";
import { layoutText, measureText, type Measure } from "./textLayout";

export interface SlipFace {
  name: string;
  type: string;
  /** Short values: cost, element, numbers, choices. */
  facts: { label: string; value: string }[];
  /** Rules text, with its markup. */
  text: string[];
}

export interface Slip {
  card: Card;
  faces: SlipFace[];
  /** Changes when the text of the slip does. */
  print: string;
  width: number;
  height: number;
}

export type SlipMark = "new" | "changed" | null;

/** 53-bit string hash (cyrb53): enough to notice a changed card. */
export function fingerprint(s: string): string {
  let a = 0xdeadbeef;
  let b = 0x41c6ce57;
  for (let i = 0; i < s.length; i++) {
    const ch = s.charCodeAt(i);
    a = Math.imul(a ^ ch, 2654435761);
    b = Math.imul(b ^ ch, 1597334677);
  }
  a = Math.imul(a ^ (a >>> 16), 2246822507) ^ Math.imul(b ^ (b >>> 13), 3266489909);
  b = Math.imul(b ^ (b >>> 16), 2246822507) ^ Math.imul(a ^ (a >>> 13), 3266489909);
  return (4294967296 * (2097151 & b) + (a >>> 0)).toString(16);
}

function faceOf(card: Card, snap: SetupSnapshot, library: LibraryEffect[]): SlipFace {
  const ty = cardType(snap, card.cardTypeId);
  const facts: SlipFace["facts"] = [];
  const text: string[] = [];
  const abilities: Ability[] = [];
  for (const f of ty?.data.fields ?? []) {
    if (f.kind === "image" || f.kind === "xValue") continue;
    if (f.kind === "abilities") {
      const v = card.values[f.id];
      if (Array.isArray(v)) abilities.push(...(v as Ability[]));
      continue;
    }
    const value = fieldText(card, f.id, snap).trim();
    if (!value || (f.kind === "boolean" && !card.values[f.id])) continue;
    if (f.kind === "longText") text.push(value);
    else facts.push({ label: f.label, value });
  }
  // A card without written rules still says what it does.
  if (!text.length) for (const a of abilities) text.push(describeAbility(a, { snap, library }));
  return { name: card.name, type: ty?.name ?? "", facts, text };
}

export function slipFor(card: Card, snap: SetupSnapshot, library: LibraryEffect[]): Slip {
  const back = backSideCard(card, snap);
  const faces = [faceOf(card, snap, library), ...(back ? [faceOf(back, snap, library)] : [])];
  const t = templateForCard(card, snap)?.data;
  return { card, faces, print: fingerprint(JSON.stringify(faces)), width: t?.width ?? 750, height: t?.height ?? 1050 };
}

/** Whether a slip differs from the one last printed. */
export function slipMark(slip: Slip, printed: Record<string, string>): SlipMark {
  const last = printed[slip.card.id];
  return last === undefined ? "new" : last === slip.print ? null : "changed";
}

/** Card text as black words: keywords bold, icons as their names. */
function plain(text: string, snap: SetupSnapshot): Segment[] {
  return keywordSegments(text, snap).map((s) => {
    if (s.icon) return { text: `(${(inlineIcon(s.icon, snap)?.label ?? s.icon).replace(/\.[a-z]+$/i, "")})` };
    const { color: _c, font: _f, ...rest } = s;
    return rest;
  });
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

const FONT = { family: FONT_STACKS.sans, weight: 400, italic: false };

/** The slip as an SVG document. */
export function slipSvg(slip: Slip, mark: SlipMark, snap: SetupSnapshot, measure: Measure = measureText): string {
  const { width: W, height: H } = slip;
  const s = Math.min(W / 750, H / 1050) || 1;
  const pad = 40 * s;
  const inner = W - pad * 2;
  const parts: string[] = [];
  const draw = (segments: Segment[], y: number, height: number, size: number, minSize: number): number => {
    const lay = layoutText(segments, { size, minSize, autoShrink: true, lineHeight: 1.25, width: inner, height, font: FONT }, measure);
    lay.lines.forEach((line, i) => {
      const spans = line.segments
        .map((g) => {
          const deco = [g.underline && "underline", g.strike && "line-through"].filter(Boolean).join(" ");
          const attrs = `${g.bold ? ' font-weight="700"' : ""}${g.italic ? ' font-style="italic"' : ""}${deco ? ` text-decoration="${deco}"` : ""}`;
          return `<tspan${attrs}>${esc(g.text)}</tspan>`;
        })
        .join("");
      parts.push(`<text x="${pad}" y="${(y + i * lay.lineHeight + lay.size).toFixed(1)}" font-size="${lay.size}" xml:space="preserve">${spans}</text>`);
    });
    return lay.lines.length * lay.lineHeight;
  };
  let y = pad * 0.8;
  if (mark) {
    // A bar at the edge shows in a fanned hand; the word says what it is.
    const size = 26 * s;
    parts.push(`<text x="${W - pad}" y="${y + size}" text-anchor="end" font-size="${size}" font-weight="700">${mark === "new" ? "NEW" : "CHANGED"}</text>`);
    parts.push(`<rect x="0" y="0" width="${8 * s}" height="${H}" fill="#000000"/>`);
    y += size * 1.3;
  }
  const share = (H - pad - y) / slip.faces.length;
  slip.faces.forEach((f, i) => {
    const top = y + share * i;
    let at = top;
    if (i > 0) {
      parts.push(`<line x1="${pad}" x2="${W - pad}" y1="${top}" y2="${top}" stroke="#000000" stroke-width="${2 * s}" stroke-dasharray="${10 * s} ${8 * s}"/>`);
      at += draw([{ text: "Other side", italic: true }], at + 6 * s, 40 * s, 24 * s, 18 * s) + 6 * s;
    }
    at += draw([{ text: f.name, bold: true }], at, 110 * s, 48 * s, 26 * s);
    if (f.type) at += draw([{ text: f.type, italic: true }], at, 50 * s, 28 * s, 18 * s);
    at += 10 * s;
    parts.push(`<line x1="${pad}" x2="${W - pad}" y1="${at}" y2="${at}" stroke="#000000" stroke-width="${2 * s}"/>`);
    at += 8 * s;
    const body: Segment[] = [];
    const line = (list: Segment[]) => body.push(...(body.length ? [{ text: "\n" }] : []), ...list);
    for (const x of f.facts) line([{ text: `${x.label}: `, bold: true }, { text: x.value }]);
    f.text.forEach((t, n) => n === 0 && f.facts.length ? body.push({ text: "\n\n" }, ...plain(t, snap)) : line(plain(t, snap)));
    if (body.length) draw(body, at, top + share - at - 8 * s, 34 * s, 12 * s);
  });
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" font-family="${esc(FONT.family)}" fill="#000000">` +
    `<rect x="${s}" y="${s}" width="${W - 2 * s}" height="${H - 2 * s}" fill="#ffffff" stroke="#000000" stroke-width="${2 * s}"/>${parts.join("")}</svg>`
  );
}
