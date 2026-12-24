// Dragging a new piece off a palette with the pointer. A plain click is left
// to the button itself, so a palette works both ways (and with the keyboard).
import { useCallback, useRef, type PointerEvent as ReactPointerEvent } from "react";

export interface PaletteEvents<P> {
  onMove: (piece: P, x: number, y: number) => void;
  onDrop: (piece: P, x: number, y: number) => void;
  /** Dropped or called off. */
  onEnd: () => void;
}

export function usePalette<P>(events: PaletteEvents<P>) {
  const latest = useRef(events);
  latest.current = events;
  return useCallback(
    (piece: P) => (e: ReactPointerEvent) => {
      if (e.button > 0) return;
      const from = { x: e.clientX, y: e.clientY };
      let off = false;
      const move = (m: PointerEvent) => {
        if (!off && !(Math.hypot(m.clientX - from.x, m.clientY - from.y) >= 6)) return;
        off = true;
        latest.current.onMove(piece, m.clientX, m.clientY);
      };
      const stop = () => {
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
        window.removeEventListener("pointercancel", stop);
        latest.current.onEnd();
      };
      const up = (u: PointerEvent) => {
        stop();
        if (off) latest.current.onDrop(piece, u.clientX, u.clientY);
      };
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
      window.addEventListener("pointercancel", stop);
    },
    [],
  );
}
