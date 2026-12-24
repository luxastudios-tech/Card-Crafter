// Shows something drawn at a fixed size as wide as the room it gets.
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";

/** The inner size of an element, kept up to date. */
export function useSize<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => setSize((s) => (s.w === el.clientWidth && s.h === el.clientHeight ? s : { w: el.clientWidth, h: el.clientHeight }));
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    return () => watch.disconnect();
  }, []);
  return [ref, size] as const;
}

export function Scaled({ width, height, children, className }: { width: number; height: number; children: ReactNode; className?: string }) {
  const [ref, size] = useSize<HTMLDivElement>();
  const scale = size.w ? size.w / width : 1;
  return (
    <div ref={ref} className={className} style={{ position: "relative", height: height * scale }}>
      <div style={{ position: "absolute", left: 0, top: 0, width, height, transform: `scale(${scale})`, transformOrigin: "0 0" }}>{children}</div>
    </div>
  );
}
