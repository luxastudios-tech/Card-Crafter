// Lets the picture of an enlarged card drift with the pointer. Cards without
// layers, and players who turned animations off, get the card as it is.
import { useEffect, useRef, type PointerEvent, type ReactNode } from "react";
import type { TemplateData } from "../api/types";
import { prefersReducedMotion } from "../vfx/play";
import { animationsEnabled } from "../vfx/useTableVisuals";
import { isLiving, pointerAt } from "./living";
import type { CardLike } from "./resolve";

export interface Area {
  left: number;
  top: number;
  width: number;
  height: number;
}

/**
 * `follow`: the pointer moves over this part of the window instead of over
 * the card itself (the small card an enlarged one belongs to).
 */
export function LivingCard({ template, card, follow, width, children }: { template: TemplateData; card: CardLike; follow?: Area; width?: number | string; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const on = isLiving(template, card) && animationsEnabled() && !prefersReducedMotion();
  const { left = 0, top = 0, width: w = 0, height: h = 0 } = follow ?? {};
  const far = !!follow;

  const point = ([x, y]: [number, number], live: boolean) => {
    const el = ref.current;
    if (!el) return;
    el.style.setProperty("--living-x", x.toFixed(3));
    el.style.setProperty("--living-y", y.toFixed(3));
    el.style.setProperty("--living-on", live ? "1" : "0");
  };
  useEffect(() => {
    if (!on || !far) return;
    point([0, 0], true);
    const move = (e: globalThis.PointerEvent) => point(pointerAt({ left, top, width: w, height: h }, e.clientX, e.clientY), true);
    window.addEventListener("pointermove", move);
    return () => window.removeEventListener("pointermove", move);
  }, [on, far, left, top, w, h]);

  if (!on) return <>{children}</>;
  const own = far
    ? {}
    : {
        onPointerMove: (e: PointerEvent<HTMLDivElement>) => point(pointerAt(e.currentTarget.getBoundingClientRect(), e.clientX, e.clientY), true),
        onPointerLeave: () => point([0, 0], false),
      };
  return (
    <div ref={ref} className="living-card" style={{ width }} {...own}>
      {children}
    </div>
  );
}
