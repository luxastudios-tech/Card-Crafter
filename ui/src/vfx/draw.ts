// Draw animations: a card drawn into a hand travels there from the zone it
// came from (a slide, a slide that turns the card over, or a fade), and the
// zone's draw effect (a visual effect from Game setup) can play where it
// lands. Each source zone sets its own in the table layout
// (`rules.table.zones[zone].drawMotion` / `drawEffect`). Presentation only.
import type { DrawMotion, MatchEvent, MatchLogLine, MatchView, SetupSnapshot, TableLayout, VisualSlot } from "../api/types";
import { playVisual, type Spot } from "./play";

export interface PlannedDraw {
  /** The drawn card, when the viewer may know which one it is. */
  instance: number | null;
  from: { zone: string; owner: number | null };
  to: { zone: string; owner: number | null };
  motion: DrawMotion;
  effect: VisualSlot | null;
}

/** Cards that moved into a hand from another kind of zone, with the source zone's draw settings. Pure, for tests. */
export function planDraws(lines: MatchLogLine[], view: MatchView, layout: TableLayout | undefined): PlannedDraw[] {
  const role = (zone: string) => view.zones.find((z) => z.zone === zone)?.role;
  const out: PlannedDraw[] = [];
  for (const l of lines) {
    if (!l.event || l.event.type !== "cardMoved") continue;
    const e = l.event as Extract<MatchEvent, { type: "cardMoved" }>;
    if (role(e.to.zone) !== "hand" || role(e.from.zone) === "hand") continue;
    const zl = layout?.zones?.[e.from.zone];
    const motion = zl?.drawMotion ?? "slide";
    const effect = zl?.drawEffect && zl.drawEffect.effect && !zl.drawEffect.off ? zl.drawEffect : null;
    if (motion === "none" && !effect) continue;
    out.push({ instance: e.instance ?? null, from: e.from, to: e.to, motion, effect });
  }
  return out;
}

const SLIDE_MS = 420;
const FLIP_MS = 560;
const FADE_MS = 320;
const STAGGER_MS = 130;

const zoneEl = (root: HTMLElement, z: { zone: string; owner: number | null }) =>
  root.querySelector<HTMLElement>(`[data-zone="${CSS.escape(z.zone)}"][data-owner="${z.owner ?? "shared"}"]`) ??
  // A grid made of each player's own zone is drawn as one.
  root.querySelector<HTMLElement>(`.board-whole[data-zone="${CSS.escape(z.zone)}"]`);

function rectOf(el: Element) {
  const r = el.getBoundingClientRect();
  return { left: r.left, top: r.top, width: r.width, height: r.height };
}

/** A face-down card to fly: a copy of the zone's own card back, else a plain one. */
function backGhost(source: HTMLElement | null): HTMLElement {
  // An image back can be copied; the plain back is drawn with the table's
  // colors, which the overlay (outside the table) doesn't have.
  const back = source?.querySelector<HTMLElement>("img.table-back");
  if (back) return back.cloneNode(true) as HTMLElement;
  const el = document.createElement("div");
  el.className = "vfx-card-back";
  const plain = source?.querySelector<HTMLElement>(".table-back-plain");
  const accent = plain ? getComputedStyle(plain).getPropertyValue("--t-accent").trim() : "";
  if (accent) el.style.setProperty("--back-accent", accent);
  return el;
}

function ghost(overlay: HTMLElement, inner: HTMLElement, r: { left: number; top: number; width: number; height: number }): HTMLElement {
  const g = document.createElement("div");
  g.className = "vfx-card-ghost";
  g.style.left = `${r.left}px`;
  g.style.top = `${r.top}px`;
  g.style.width = `${r.width}px`;
  g.style.height = `${r.height}px`;
  inner.removeAttribute("aria-label");
  inner.removeAttribute("data-instance");
  inner.querySelectorAll("[data-instance]").forEach((x) => x.removeAttribute("data-instance"));
  g.appendChild(inner);
  overlay.appendChild(g);
  return g;
}

/**
 * Play the draws on screen. `root` is the table; `overlay` the effects layer.
 * Returns when the last card lands (ms from now).
 */
export function playDraws(draws: PlannedDraw[], root: HTMLElement, overlay: HTMLElement, snap: SetupSnapshot, startMs = 0): number {
  let end = 0;
  // Several hidden cards drawn into the same hand take its last slots, in order.
  const hiddenLeft = new Map<string, number>();
  for (const d of draws) if (d.instance === null) hiddenLeft.set(`${d.to.zone}:${d.to.owner}`, (hiddenLeft.get(`${d.to.zone}:${d.to.owner}`) ?? 0) + 1);
  draws.forEach((d, n) => {
    const delay = startMs + n * STAGGER_MS;
    const source = zoneEl(root, d.from);
    let dest: HTMLElement | null = d.instance !== null ? root.querySelector<HTMLElement>(`[data-instance="${d.instance}"]`) : null;
    if (!dest) {
      const hand = zoneEl(root, d.to);
      const slots = hand ? [...hand.querySelectorAll<HTMLElement>(".table-slot")] : [];
      const key = `${d.to.zone}:${d.to.owner}`;
      const left = hiddenLeft.get(key) ?? 1;
      hiddenLeft.set(key, left - 1);
      dest = slots[slots.length - left] ?? slots[slots.length - 1] ?? null;
    }
    if (!dest) return;
    const box = rectOf(dest);
    if (box.width === 0) return;
    // A card held in a hand is tilted: fly an upright card of its real size
    // to the middle of where it sits, and tilt it on arrival.
    const w = dest.offsetWidth || box.width;
    const h = dest.offsetHeight || box.height;
    const to = { left: box.left + box.width / 2 - w / 2, top: box.top + box.height / 2 - h / 2, width: w, height: h };
    const tilt = dest.closest<HTMLElement>(".table-slot")?.style.getPropertyValue("--rot") || "0deg";
    const endT = `rotate(${tilt})`;
    const fromBox = source?.querySelector(".table-back, .table-pile, .table-cards") ?? source;
    const from = fromBox ? rectOf(fromBox) : null;
    let lands = delay;
    const faceKnown = d.instance !== null && !dest.querySelector(".table-back");
    if (d.motion === "fade") {
      dest.animate([{ opacity: 0, transform: "scale(0.8)" }, { opacity: 1, transform: "none" }], { duration: FADE_MS, delay, easing: "ease-out", fill: "backwards" });
      lands = delay + FADE_MS;
    } else if ((d.motion === "slide" || d.motion === "flip") && from && from.width > 0) {
      const dx = from.left + from.width / 2 - (to.left + to.width / 2);
      const dy = from.top + from.height / 2 - (to.top + to.height / 2);
      const s = Math.min(1, Math.max(0.4, (from.height || to.height) / to.height));
      const startT = `translate(${dx}px, ${dy}px) scale(${s})`;
      const midT = `translate(${dx / 2}px, ${dy / 2 - Math.min(60, to.height * 0.4)}px) scale(${(1 + s) / 2})`;
      const flip = d.motion === "flip" && faceKnown;
      const ms = flip ? FLIP_MS : SLIDE_MS;
      const ease = "cubic-bezier(.25,.8,.35,1)";
      // The real card stays hidden until its copy arrives.
      dest.animate([{ opacity: 0 }, { opacity: 0 }], { duration: delay + ms });
      if (flip) {
        const back = ghost(overlay, backGhost(source), to);
        const front = ghost(overlay, dest.cloneNode(true) as HTMLElement, to);
        // The back travels to the middle and narrows to nothing; the face
        // then widens from the middle on its way to the hand.
        back.animate(
          [
            { transform: `${startT} scaleX(1)`, opacity: 1, easing: "cubic-bezier(.3,.2,.6,1)" },
            { transform: `${midT} scaleX(0)`, opacity: 1, offset: 0.5 },
            { transform: `${midT} scaleX(0)`, opacity: 0 },
          ],
          { duration: ms, delay, fill: "both" },
        ).onfinish = () => back.remove();
        front.animate(
          [
            { transform: `${midT} scaleX(0)`, opacity: 0 },
            { transform: `${midT} scaleX(0)`, opacity: 0, offset: 0.5 },
            { transform: `${midT} scaleX(0)`, opacity: 1, offset: 0.501, easing: "cubic-bezier(.3,.6,.4,1)" },
            { transform: endT, opacity: 1 },
          ],
          { duration: ms, delay, fill: "both" },
        ).onfinish = () => front.remove();
      } else {
        const inner = faceKnown ? (dest.cloneNode(true) as HTMLElement) : backGhost(source);
        const g = ghost(overlay, inner, to);
        g.animate([{ transform: startT }, { transform: midT, offset: 0.55 }, { transform: endT }], { duration: ms, delay, easing: ease, fill: "both" }).onfinish = () => g.remove();
      }
      lands = delay + ms;
    }
    if (d.effect) {
      const item = snap.visualEffects.find((v) => v.id === d.effect!.effect);
      if (item) {
        const spot: Spot = { rect: to, el: dest };
        playVisual({ effect: item.data, slot: d.effect, from: spot, to: [spot], overlay, delayMs: lands });
      }
    }
    end = Math.max(end, lands);
  });
  return end;
}
