// Arrows on the table: from each attack and ability waiting to resolve to
// what it targets, from blockers to the attacker, and from the card that
// asks for a choice to the cards picked for it. Things that happened at once
// (a game without responses) flash their arrow for a moment. Cards are found
// by `data-instance` and players by `data-player`, like visual effects.
import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import type { MatchLogLine, MatchView, OptionView } from "../api/types";

export type ArrowEnd = { card: number } | { player: number };
export interface Arrow {
  from: ArrowEnd;
  to: ArrowEnd;
  kind: "target" | "block" | "pick";
}
type Box = { left: number; top: number; width: number; height: number };

/** How long an arrow for something that already happened stays, in ms. */
export const FLASH_MS = 1700;
/** Most arrows drawn at once, so a board-wide effect stays readable. */
const MAX_ARROWS = 24;

const endKey = (e: ArrowEnd) => ("card" in e ? `c${e.card}` : `p${e.player}`);
export const arrowKey = (a: Arrow) => `${a.kind}:${endKey(a.from)}>${endKey(a.to)}`;

function end(o: OptionView): ArrowEnd | null {
  return o.type === "card" ? { card: o.instance } : o.type === "player" ? { player: o.player } : null;
}

function unique(list: Arrow[]): Arrow[] {
  const seen = new Set<string>();
  return list.filter((a) => {
    const k = arrowKey(a);
    if (endKey(a.from) === endKey(a.to) || seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

/** Arrows for what is on the table now: everything waiting to resolve, and the picks being made. */
export function standingArrows(view: MatchView, picked: Set<number> | null): Arrow[] {
  const out: Arrow[] = [];
  for (const e of view.stack) {
    const from: ArrowEnd = e.source !== null ? { card: e.source } : { player: e.controller };
    for (const t of e.targets) {
      for (const o of t.values) {
        const to = end(o);
        if (!to) continue;
        out.push(t.block ? { from: to, to: from, kind: "block" } : { from, to, kind: "target" });
      }
    }
  }
  const c = view.choice;
  if (c?.source !== undefined && picked) {
    for (const o of c.options) {
      if (o.type === "card" && picked.has(o.instance)) out.push({ from: { card: c.source }, to: { card: o.instance }, kind: "pick" });
      if (o.type === "player" && picked.has(-1 - o.player)) out.push({ from: { card: c.source }, to: { player: o.player }, kind: "pick" });
    }
  }
  return unique(out).slice(0, MAX_ARROWS);
}

/** Arrows for new log lines: attacks, blocks and what abilities were used on. */
export function eventArrows(lines: MatchLogLine[]): Arrow[] {
  const out: Arrow[] = [];
  const num = (v: unknown): v is number => typeof v === "number";
  for (const l of lines) {
    const e = l.event as (Record<string, unknown> & { type: string }) | undefined;
    if (!e) continue;
    if (e.type === "attacked" && num(e.attacker)) {
      const to: ArrowEnd | null = num(e.target) ? { card: e.target } : num(e.targetPlayer) ? { player: e.targetPlayer } : null;
      if (to) out.push({ from: { card: e.attacker }, to, kind: "target" });
    } else if (e.type === "blocked" && num(e.attacker) && num(e.blocker)) {
      out.push({ from: { card: e.blocker }, to: { card: e.attacker }, kind: "block" });
    } else if (e.type === "effectApplied" && num(e.source)) {
      for (const t of (e.targets as { type: string; instance?: number; player?: number }[] | undefined) ?? []) {
        const to: ArrowEnd | null = num(t.instance) ? { card: t.instance } : num(t.player) ? { player: t.player } : null;
        if (to) out.push({ from: { card: e.source }, to, kind: "target" });
      }
    }
  }
  return unique(out).slice(0, MAX_ARROWS);
}

/** Where the line from the middle of `a` towards the middle of `b` leaves `a`. */
export function edgePoint(a: Box, b: Box, gap = 0): { x: number; y: number } {
  const cx = a.left + a.width / 2;
  const cy = a.top + a.height / 2;
  const dx = b.left + b.width / 2 - cx;
  const dy = b.top + b.height / 2 - cy;
  const len = Math.hypot(dx, dy);
  if (!len) return { x: cx, y: cy };
  const t = Math.min(dx ? a.width / 2 / Math.abs(dx) : Infinity, dy ? a.height / 2 / Math.abs(dy) : Infinity, 1);
  return { x: cx + dx * t + (dx / len) * gap, y: cy + dy * t + (dy / len) * gap };
}

/** A gently curved path between two boxes, so arrows both ways between two cards stay apart. */
export function arrowPath(from: Box, to: Box): string {
  const a = edgePoint(from, to, -10);
  const b = edgePoint(to, from, 4);
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const bend = Math.min(46, Math.hypot(dx, dy) * 0.16);
  const len = Math.hypot(dx, dy) || 1;
  const n = (v: number) => Math.round(v * 10) / 10;
  return `M ${n(a.x)} ${n(a.y)} Q ${n((a.x + b.x) / 2 - (dy / len) * bend)} ${n((a.y + b.y) / 2 + (dx / len) * bend)} ${n(b.x)} ${n(b.y)}`;
}

function measure(root: HTMLElement): Map<string, Box> {
  const out = new Map<string, Box>();
  const o = root.getBoundingClientRect();
  const add = (key: string, el: HTMLElement, small: boolean) => {
    const r = el.getBoundingClientRect();
    if (r.width <= 0 || out.has(key)) return;
    out.set(key, { left: r.left - o.left, top: r.top - o.top, width: small ? Math.min(r.width, 160) : r.width, height: small ? Math.min(r.height, 44) : r.height });
  };
  root.querySelectorAll<HTMLElement>("[data-instance]").forEach((el) => add(`c${el.dataset.instance}`, el, false));
  root.querySelectorAll<HTMLElement>("[data-player]").forEach((el) => add(`p${el.dataset.player}`, el, true));
  return out;
}

const sameBoxes = (a: Map<string, Box>, b: Map<string, Box>) =>
  a.size === b.size && [...a].every(([k, v]) => { const w = b.get(k); return !!w && Math.abs(v.left - w.left) < 0.5 && Math.abs(v.top - w.top) < 0.5 && Math.abs(v.width - w.width) < 0.5 && Math.abs(v.height - w.height) < 0.5; });

/** The arrows over a table. Put it inside `root`, which must be positioned. */
export function TableArrows({ root, view, picked }: { root: RefObject<HTMLElement | null>; view: MatchView; picked: Set<number> | null }) {
  const [boxes, setBoxes] = useState<Map<string, Box>>(new Map());
  const [flash, setFlash] = useState<{ arrows: Arrow[]; old: Map<string, Box> } | null>(null);
  const last = useRef<{ seq: number; boxes: Map<string, Box> } | null>(null);

  // What just happened, from new log lines. Cards that left the table are
  // drawn where they were, so the arrow still says what was hit.
  useLayoutEffect(() => {
    // On the first draw the table's own element is not known yet.
    const now = root.current ? measure(root.current) : new Map<string, Box>();
    setBoxes((b) => (sameBoxes(b, now) ? b : now));
    const seq = view.log.length ? view.log[view.log.length - 1].seq : 0;
    const before = last.current;
    last.current = { seq, boxes: now };
    if (!before || seq < before.seq) {
      setFlash(null);
      return;
    }
    if (seq === before.seq) return;
    const fresh = view.log.filter((l) => l.seq > before.seq);
    const standing = new Set(standingArrows(view, null).map(arrowKey));
    const arrows = eventArrows(fresh).filter((a) => !standing.has(arrowKey(a)));
    if (!arrows.length) return;
    const moved = new Set(fresh.flatMap((l) => (l.event?.type === "cardMoved" && typeof l.event.instance === "number" ? [`c${l.event.instance}`] : [])));
    setFlash({ arrows, old: new Map([...before.boxes].filter(([k]) => moved.has(k) || !now.has(k))) });
  }, [view, root]);

  // Where everything is once the table settled, for cards that leave next.
  useEffect(() => {
    if (root.current && last.current) last.current.boxes = measure(root.current);
  }, [view, root]);

  useEffect(() => {
    if (!flash) return;
    const t = window.setTimeout(() => setFlash(null), FLASH_MS);
    return () => window.clearTimeout(t);
  }, [flash]);

  const standing = standingArrows(view, picked);
  const any = standing.length > 0 || !!flash;
  // Follow the table while it scrolls, resizes or settles.
  useEffect(() => {
    if (!any) return;
    const again = () => {
      const el = root.current;
      if (!el) return;
      const now = measure(el);
      setBoxes((b) => (sameBoxes(b, now) ? b : now));
    };
    again();
    const t = window.setInterval(again, 250);
    window.addEventListener("resize", again);
    window.addEventListener("scroll", again, true);
    return () => {
      window.clearInterval(t);
      window.removeEventListener("resize", again);
      window.removeEventListener("scroll", again, true);
    };
  }, [any, view, root]);

  if (!any) return null;
  const drawn = [
    ...standing.map((a) => ({ a, from: boxes.get(endKey(a.from)), to: boxes.get(endKey(a.to)), brief: false })),
    ...(flash?.arrows ?? []).map((a) => ({ a, from: flash!.old.get(endKey(a.from)) ?? boxes.get(endKey(a.from)), to: flash!.old.get(endKey(a.to)) ?? boxes.get(endKey(a.to)), brief: true })),
  ];
  return (
    <svg className="table-arrows" aria-hidden="true">
      <defs>
        {(["target", "block", "pick"] as const).map((k) => (
          <marker key={k} id={`table-arrow-${k}`} viewBox="0 0 10 10" refX="7" refY="5" markerWidth="4.2" markerHeight="4.2" orient="auto-start-reverse">
            <path className={`table-arrow-head ${k}`} d="M 0 0 L 10 5 L 0 10 z" />
          </marker>
        ))}
      </defs>
      {drawn.map(({ a, from, to, brief }) => {
        if (!from || !to) return null;
        const d = arrowPath(from, to);
        return (
          <g key={`${brief ? "b" : "s"}${arrowKey(a)}`} className={`table-arrow ${a.kind}${brief ? " brief" : ""}`} data-arrow={arrowKey(a)}>
            <path className="table-arrow-edge" d={d} />
            <path className="table-arrow-line" d={d} markerEnd={`url(#table-arrow-${a.kind})`} />
          </g>
        );
      })}
    </svg>
  );
}
