// Plays a visual effect (setup item) over the screen: a projectile from one
// card to its targets, bursts, rings, sparks, glows... Presentation only.
// Everything is drawn in a fixed overlay with the Web Animations API, so it
// never changes the layout underneath, and does nothing where animations
// are not available (tests).
import { assetUrl } from "../api/client";
import type { VisualEasing, VisualEffectData, VisualLayer, VisualSlot } from "../api/types";

export interface Spot {
  /** Position on screen (viewport coordinates). */
  rect: { left: number; top: number; width: number; height: number };
  /** The card's element, for shaking it. */
  el?: HTMLElement | null;
}

export interface PlayRequest {
  effect: VisualEffectData;
  slot?: VisualSlot | null;
  from: Spot | null;
  to: Spot[];
  /** Overlay to draw in (fixed, covering the screen, no pointer events). */
  overlay: HTMLElement;
  /** Milliseconds to wait before starting. */
  delayMs?: number;
}

const EASE: Record<VisualEasing, string> = {
  easeOut: "cubic-bezier(.2,.8,.3,1)",
  easeIn: "cubic-bezier(.6,0,.9,.4)",
  linear: "linear",
  bounce: "cubic-bezier(.3,1.6,.5,1)",
};

const center = (s: Spot) => ({ x: s.rect.left + s.rect.width / 2, y: s.rect.top + s.rect.height / 2 });

export function canAnimate(): boolean {
  return typeof Element !== "undefined" && typeof Element.prototype.animate === "function";
}

export function prefersReducedMotion(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** How long a visual effect lasts, in ms, at the slot's speed. */
export function effectDuration(effect: VisualEffectData, slot?: VisualSlot | null): number {
  const speed = slot?.speed ?? 1;
  const end = effect.layers.reduce((m, l) => Math.max(m, l.delayMs + l.durationMs), 0);
  return Math.round(end / speed);
}

function piece(overlay: HTMLElement, cls: string, x: number, y: number, size: number): HTMLElement {
  const el = document.createElement("div");
  el.className = `vfx-piece ${cls}`;
  el.style.left = `${x - size / 2}px`;
  el.style.top = `${y - size / 2}px`;
  el.style.width = `${size}px`;
  el.style.height = `${size}px`;
  overlay.appendChild(el);
  return el;
}

function fill(el: HTMLElement, l: VisualLayer, color: string) {
  const c2 = l.color2 || color;
  if (l.imageAssetId) {
    const img = document.createElement("img");
    img.src = assetUrl(l.imageAssetId);
    img.alt = "";
    el.appendChild(img);
  } else if (l.glyph) {
    el.textContent = l.glyph;
    el.style.color = color;
    el.style.fontSize = `${parseFloat(el.style.width) * 0.8}px`;
    el.style.textShadow = `0 0 ${parseFloat(el.style.width) * 0.3}px ${c2}`;
  } else {
    el.style.background = `radial-gradient(circle, #ffffff 0%, ${c2} 30%, ${color} 60%, transparent 72%)`;
    el.style.borderRadius = "50%";
  }
}

function run(el: HTMLElement, frames: Keyframe[], duration: number, delay: number, easing: string, opacity: number) {
  el.style.opacity = "0";
  const a = el.animate(
    frames.map((f) => ({ ...f, opacity: (typeof f.opacity === "number" ? f.opacity : 1) * opacity })),
    { duration, delay, easing, fill: "both" },
  );
  a.onfinish = () => el.remove();
  a.oncancel = () => el.remove();
  return a;
}

function playLayer(l: VisualLayer, req: PlayRequest, unit: number, speed: number, startDelay: number) {
  const { overlay } = req;
  const color = req.slot?.color || l.color;
  const size = unit * l.size;
  const duration = Math.max(30, l.durationMs / speed);
  const delay = startDelay + l.delayMs / speed;
  const easing = EASE[l.easing ?? "easeOut"];
  const opacity = l.opacity ?? 1;
  const from = req.from ?? req.to[0] ?? null;
  const targets = req.to.length ? req.to : from ? [from] : [];
  if (!from) return;
  const spots = l.at === "source" ? [from] : targets;

  switch (l.kind) {
    case "projectile": {
      const a = center(from);
      for (const t of targets) {
        const b = center(t);
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const lift = l.arc ? -Math.max(60, Math.hypot(dx, dy) * 0.35) : 0;
        const spin = l.spin ? 720 : 0;
        const frames: Keyframe[] = [
          { transform: `translate(0px, 0px) rotate(0deg) scale(0.6)`, opacity: 0.2 },
          { transform: `translate(${dx * 0.5}px, ${dy * 0.5 + lift}px) rotate(${spin / 2}deg) scale(1)`, opacity: 1, offset: 0.5 },
          { transform: `translate(${dx}px, ${dy}px) rotate(${spin}deg) scale(1)`, opacity: 1 },
        ];
        const ghosts = l.trail ? 4 : 0;
        for (let g = ghosts; g >= 0; g--) {
          const el = piece(overlay, "vfx-orb", a.x, a.y, size * (1 - g * 0.15));
          fill(el, l, color);
          run(el, frames, duration, delay + g * 28, easing, opacity * (1 - g * 0.2));
        }
      }
      break;
    }
    case "beam": {
      const a = center(from);
      for (const t of targets) {
        const b = center(t);
        const len = Math.hypot(b.x - a.x, b.y - a.y);
        const angle = (Math.atan2(b.y - a.y, b.x - a.x) * 180) / Math.PI;
        const el = document.createElement("div");
        el.className = "vfx-piece vfx-beam";
        const thick = Math.max(3, size * 0.25);
        el.style.left = `${a.x}px`;
        el.style.top = `${a.y - thick / 2}px`;
        el.style.width = `${len}px`;
        el.style.height = `${thick}px`;
        el.style.background = `linear-gradient(90deg, ${color}, ${l.color2 || "#ffffff"})`;
        el.style.boxShadow = `0 0 ${thick * 2}px ${color}`;
        el.style.transformOrigin = "0 50%";
        overlay.appendChild(el);
        run(
          el,
          [
            { transform: `rotate(${angle}deg) scaleX(0)`, opacity: 1 },
            { transform: `rotate(${angle}deg) scaleX(1)`, opacity: 1, offset: 0.4 },
            { transform: `rotate(${angle}deg) scaleX(1)`, opacity: 0 },
          ],
          duration,
          delay,
          easing,
          opacity,
        );
      }
      break;
    }
    case "burst":
      for (const s of spots) {
        const c = center(s);
        const el = piece(overlay, "vfx-burst", c.x, c.y, size * 1.5);
        fill(el, l, color);
        run(
          el,
          [
            { transform: "scale(0.2)", opacity: 1 },
            { transform: "scale(1.1)", opacity: 1, offset: 0.4 },
            { transform: "scale(1.5)", opacity: 0 },
          ],
          duration,
          delay,
          easing,
          opacity,
        );
      }
      break;
    case "ring":
      for (const s of spots) {
        const c = center(s);
        const el = piece(overlay, "vfx-ring", c.x, c.y, size * 1.5);
        el.style.border = `${Math.max(2, size * 0.08)}px solid ${color}`;
        el.style.boxShadow = `0 0 ${size * 0.3}px ${l.color2 || color}`;
        run(
          el,
          [
            { transform: "scale(0.2)", opacity: 1 },
            { transform: "scale(1.6)", opacity: 0 },
          ],
          duration,
          delay,
          easing,
          opacity,
        );
      }
      break;
    case "particles":
      for (const s of spots) {
        const c = center(s);
        const n = Math.max(1, Math.min(100, l.count ?? 12));
        for (let i = 0; i < n; i++) {
          const angle = (i / n) * Math.PI * 2 + Math.random() * 0.6;
          const dist = size * (1.2 + Math.random() * 1.2);
          const el = piece(overlay, "vfx-spark", c.x, c.y, size * 0.35);
          const tint = i % 2 && l.color2 ? l.color2 : color;
          if (l.glyph || l.imageAssetId) fill(el, l, tint);
          else {
            el.style.background = tint;
            el.style.borderRadius = "50%";
            el.style.boxShadow = `0 0 ${size * 0.2}px ${tint}`;
          }
          const spin = l.spin ? 360 : 0;
          run(
            el,
            [
              { transform: "translate(0px, 0px) scale(1) rotate(0deg)", opacity: 1 },
              { transform: `translate(${Math.cos(angle) * dist}px, ${Math.sin(angle) * dist}px) scale(0.4) rotate(${spin}deg)`, opacity: 0 },
            ],
            duration * (0.7 + Math.random() * 0.3),
            delay,
            easing,
            opacity,
          );
        }
      }
      break;
    case "glow":
    case "flash":
      for (const s of spots) {
        const el = document.createElement("div");
        el.className = `vfx-piece vfx-${l.kind}`;
        const pad = l.kind === "glow" ? 4 : 0;
        el.style.left = `${s.rect.left - pad}px`;
        el.style.top = `${s.rect.top - pad}px`;
        el.style.width = `${s.rect.width + pad * 2}px`;
        el.style.height = `${s.rect.height + pad * 2}px`;
        if (l.kind === "glow") el.style.boxShadow = `0 0 ${size * 0.6}px ${size * 0.15}px ${color}, inset 0 0 ${size * 0.3}px ${l.color2 || color}`;
        else el.style.background = color;
        overlay.appendChild(el);
        run(
          el,
          [
            { opacity: 0 },
            { opacity: l.kind === "glow" ? 1 : 0.75, offset: 0.3 },
            { opacity: 0 },
          ],
          duration,
          delay,
          easing,
          opacity,
        );
      }
      break;
    case "shake":
      for (const s of spots) {
        if (!s.el) continue;
        const d = Math.max(3, size * 0.12);
        s.el.animate(
          [
            { transform: "translateX(0)" },
            { transform: `translateX(${-d}px) rotate(-1deg)` },
            { transform: `translateX(${d}px) rotate(1deg)` },
            { transform: `translateX(${-d * 0.6}px)` },
            { transform: `translateX(${d * 0.6}px)` },
            { transform: "translateX(0)" },
          ],
          { duration, delay, easing: "linear" },
        );
      }
      break;
    case "text":
      for (const s of spots) {
        const c = center(s);
        const el = piece(overlay, "vfx-text", c.x, c.y, size);
        el.textContent = l.glyph || "!";
        el.style.color = color;
        el.style.fontSize = `${size * 0.6}px`;
        el.style.textShadow = `0 0 ${size * 0.15}px ${l.color2 || "#000000"}`;
        run(
          el,
          [
            { transform: "translateY(0) scale(0.6)", opacity: 0 },
            { transform: `translateY(${-size * 0.4}px) scale(1.1)`, opacity: 1, offset: 0.25 },
            { transform: `translateY(${-size * 1.4}px) scale(1)`, opacity: 0 },
          ],
          duration,
          delay,
          easing,
          opacity,
        );
      }
      break;
  }
}

/** Play a visual effect. Returns how long it lasts (ms), or 0 if nothing plays. */
export function playVisual(req: PlayRequest): number {
  if (!canAnimate() || req.slot?.off) return 0;
  const speed = req.slot?.speed ?? 1;
  const scale = req.slot?.scale ?? 1;
  const ref = req.from ?? req.to[0];
  if (!ref) return 0;
  // One size unit: a third of a card's width (at least 24 px).
  const unit = Math.max(24, (ref.rect.width || 80) * 0.33) * scale;
  for (const l of req.effect.layers) playLayer(l, req, unit, speed, req.delayMs ?? 0);
  return effectDuration(req.effect, req.slot);
}
