// Plays visual effects on a game table as new events arrive in the match
// log: card played, an ability's actions (a fireball flying from its card to
// each target), and cards destroyed. Cards are found on screen by their
// `data-instance` attribute and players by `data-player`. Positions from
// the previous screen are remembered, so a card that just left (destroyed,
// or a spell moved to the discard pile) still plays from where it was.
import { frontId } from "../render/back";
import { useLayoutEffect, useRef } from "react";
import type { Card, MatchLogLine, MatchView, SetupSnapshot, VisualSlot } from "../api/types";
import { vfxOverlay } from "./components";
import { planDraws, playDraws } from "./draw";
import { canAnimate, effectDuration, playVisual, prefersReducedMotion, type Spot } from "./play";
import { pickAbility, pickAction, pickDestroyed, pickPlayed, type CardRef, type Picked } from "./resolve";

type Rect = Spot["rect"];

const ANIMATIONS_KEY = "table-animations";

export function animationsEnabled(): boolean {
  try {
    return localStorage.getItem(ANIMATIONS_KEY) !== "off";
  } catch {
    return true;
  }
}

export function setAnimationsEnabled(on: boolean) {
  try {
    localStorage.setItem(ANIMATIONS_KEY, on ? "on" : "off");
  } catch {
    /* storage unavailable: the choice lasts for this screen only */
  }
}

/** Log lines shown to people: the action reports behind animations are left out. */
export function shownInLog(l: MatchLogLine): boolean {
  return l.event?.type !== "effectApplied";
}

interface Planned {
  picked: Picked;
  from: number | { player: number } | null;
  to: (number | { player: number })[];
}

type Ev = NonNullable<MatchLogLine["event"]> & Record<string, unknown>;

/** Turn new log entries into the visual effects to play, in order. Pure, for tests. */
export function planVisuals(lines: MatchLogLine[], view: MatchView, snap: SetupSnapshot, cards: Map<string, Card>): Planned[] {
  const role = (zone: string) => view.zones.find((z) => z.zone === zone)?.role;
  const card = (id: unknown): CardRef | null => (typeof id === "string" && id ? cards.get(id) ?? cards.get(frontId(id) ?? "") ?? null : null);
  const out: Planned[] = [];
  // Abilities whose own visual already played (once per resolution).
  let group: { key: string; handled: boolean } | null = null;
  for (const l of lines) {
    const e = l.event as Ev | undefined;
    if (!e) continue;
    if (e.type === "cardPlayed") {
      const p = pickPlayed(snap, card(e.cardId));
      if (p && typeof e.instance === "number") out.push({ picked: p, from: e.instance, to: [e.instance] });
    } else if (e.type === "effectApplied") {
      const c = card(e.cardId);
      const source = typeof e.source === "number" ? e.source : null;
      const targets = ((e.targets as { type: string; instance?: number; player?: number }[]) ?? []).map((t) => (t.type === "card" ? (t.instance as number) : { player: t.player as number }));
      const from = source ?? { player: e.controller as number };
      const key = `${source}:${e.ability}`;
      if (!group || group.key !== key) group = { key, handled: false };
      const own = pickAbility(snap, c, String(e.ability));
      if (own === "off") continue;
      if (own) {
        if (group.handled) {
          // Add these targets to the ability's one visual.
          const last = out[out.length - 1];
          if (last && last.picked === own) last.to.push(...targets.filter((t) => !last.to.includes(t)));
          continue;
        }
        group.handled = true;
        out.push({ picked: own, from, to: targets });
        continue;
      }
      const p = pickAction(snap, c, String(e.effect));
      if (p) out.push({ picked: p, from, to: targets });
    } else if (e.type === "abilityResolved") {
      group = null;
    } else if (e.type === "cardMoved") {
      const from = e.from as { zone: string };
      const to = e.to as { zone: string };
      if (typeof e.instance !== "number" || role(from.zone) !== "play" || role(to.zone) === "play" || e.cause === "attached") continue;
      const c = card(e.cardId);
      // A one-time card (a spell) moving away after it was played is not destroyed.
      const ty = c ? snap.cardTypes.find((t) => t.id === c.cardTypeId) : undefined;
      if (ty?.data.afterPlay && ty.data.afterPlay === to.zone && e.cause === "effect") continue;
      const p = pickDestroyed(snap, c);
      if (p) out.push({ picked: p, from: e.instance, to: [e.instance] });
    }
  }
  return out;
}

/**
 * How far the table around an old position moved between two measurements:
 * the vertical move of the card that stayed put nearest to it (a zone above
 * that grew pushes everything below it down, but nothing above it).
 */
export function layoutShift(before: Map<number, Rect>, now: Map<number, Rect>, moved: Set<number>, at: Rect): { x: number; y: number } {
  let best: { d: number; y: number } | null = null;
  for (const [i, r] of now) {
    const b = before.get(i);
    if (!b || moved.has(i)) continue;
    const d = Math.abs(b.top - at.top);
    if (!best || d < best.d) best = { d, y: r.top - b.top };
  }
  return { x: 0, y: best?.y ?? 0 };
}

function measure(root: HTMLElement | null): { cards: Map<number, Rect>; players: Map<number, Rect> } {
  const cards = new Map<number, Rect>();
  const players = new Map<number, Rect>();
  if (!root) return { cards, players };
  // Relative to the table, so scrolling between two updates changes nothing.
  const o = root.getBoundingClientRect();
  root.querySelectorAll<HTMLElement>("[data-instance]").forEach((el) => {
    const r = el.getBoundingClientRect();
    if (r.width > 0) cards.set(Number(el.dataset.instance), { left: r.left - o.left, top: r.top - o.top, width: r.width, height: r.height });
  });
  root.querySelectorAll<HTMLElement>("[data-player]").forEach((el) => {
    const r = el.getBoundingClientRect();
    if (r.width > 0) players.set(Number(el.dataset.player), { left: r.left - o.left, top: r.top - o.top, width: Math.min(r.width, 160), height: Math.min(r.height, 60) });
  });
  return { cards, players };
}

/**
 * Watch a match view and play visual effects for what happened since the
 * last view. The first view only records where the log is: past events are
 * never replayed.
 */
export function useTableVisuals(root: React.RefObject<HTMLElement | null>, view: MatchView | null | undefined, snap: SetupSnapshot | null, cards: Map<string, Card>, enabled: boolean) {
  const lastSeq = useRef<number | null>(null);
  const known = useRef<{ cards: Map<number, Rect>; players: Map<number, Rect> }>({ cards: new Map(), players: new Map() });
  useLayoutEffect(() => {
    const now = measure(root.current);
    const before = known.current;
    known.current = { cards: new Map([...before.cards, ...now.cards]), players: new Map([...before.players, ...now.players]) };
    if (!view) {
      lastSeq.current = null;
      return;
    }
    const top = view.log.length ? view.log[view.log.length - 1].seq : 0;
    const prev = lastSeq.current;
    lastSeq.current = top;
    // A new match (log restarted) or the first view: nothing to replay.
    if (prev === null || top < prev || !snap || !enabled || !canAnimate() || prefersReducedMotion()) return;
    const fresh = view.log.filter((l) => l.seq > prev);
    if (!fresh.length) return;
    const draws = planDraws(fresh, view, snap.rules.table);
    if (draws.length && root.current) playDraws(draws, root.current, vfxOverlay(), snap);
    const plan = planVisuals(fresh, view, snap, cards);
    if (!plan.length) return;
    const el = (i: number) => root.current?.querySelector<HTMLElement>(`[data-instance="${i}"]`) ?? null;
    // Cards that changed zone in this update are drawn where they were (a
    // destroyed target, not its new place in the discard pile).
    const moved = new Set(fresh.flatMap((l) => (l.event?.type === "cardMoved" && typeof l.event.instance === "number" ? [l.event.instance] : [])));
    // Table-relative positions back to the screen.
    const o = root.current?.getBoundingClientRect() ?? { left: 0, top: 0 };
    const screen = (r: Rect | undefined) => r && { ...r, left: r.left + o.left, top: r.top + o.top };
    // Old positions follow the cards that stayed put nearby (a zone above
    // that grew pushed them down).
    const old = (r: Rect | undefined) => {
      if (!r) return undefined;
      const shift = layoutShift(before.cards, now.cards, moved, r);
      return screen({ ...r, left: r.left + shift.x, top: r.top + shift.y });
    };
    const spot = (t: number | { player: number }, preferOld: boolean): Spot | null => {
      if (typeof t === "number") {
        const rect = preferOld ? old(before.cards.get(t)) ?? screen(now.cards.get(t)) : screen(now.cards.get(t)) ?? old(before.cards.get(t));
        return rect ? { rect, el: !preferOld && now.cards.has(t) ? el(t) : null } : null;
      }
      const rect = screen(now.players.get(t.player)) ?? old(before.players.get(t.player));
      return rect ? { rect } : null;
    };
    const overlay = vfxOverlay();
    let at = 0;
    for (const p of plan) {
      // The source plays from where it was before this update (a card just
      // played from hand, a spell now in the discard pile); targets where
      // they are now, or where they were if they are gone.
      const from = p.from === null ? null : spot(p.from, true);
      const to = p.to.map((t) => spot(t, typeof t === "number" && (moved.has(t) || !now.cards.has(t)))).filter((s): s is Spot => !!s);
      if (!from && !to.length) continue;
      playVisual({ effect: p.picked.effect, slot: p.picked.slot as VisualSlot, from, to, overlay, delayMs: at });
      // Effects follow each other, overlapping a little; long chains are compressed.
      at += Math.min(900, effectDuration(p.picked.effect, p.picked.slot) * 0.7) * (at > 3000 ? 0.3 : 1);
    }
  });
}
