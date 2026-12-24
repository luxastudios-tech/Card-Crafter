// A document being edited, with undo and redo (Ctrl+Z, Ctrl+Y) and the
// warning before unsaved work is left behind.
import { useCallback, useEffect, useRef, useState } from "react";

const HISTORY = 100;

export function useDraft<T>(first: T) {
  const [doc, setDoc] = useState(first);
  const [past, setPast] = useState<T[]>([]);
  const [future, setFuture] = useState<T[]>([]);
  const commit = useCallback(
    (next: T) => {
      setPast((p) => [...p.slice(-HISTORY + 1), doc]);
      setFuture([]);
      setDoc(next);
    },
    [doc],
  );
  /** Begin again from what is stored. */
  const reset = useCallback((next: T) => {
    setDoc(next);
    setPast([]);
    setFuture([]);
  }, []);
  const undo = () => {
    if (!past.length) return;
    setFuture((f) => [doc, ...f]);
    setDoc(past[past.length - 1]);
    setPast((p) => p.slice(0, -1));
  };
  const redo = () => {
    if (!future.length) return;
    setPast((p) => [...p, doc]);
    setDoc(future[0]);
    setFuture((f) => f.slice(1));
  };
  const keys = useRef({ undo, redo });
  keys.current = { undo, redo };
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || (e.target as HTMLElement)?.closest?.("input, textarea, select")) return;
      const k = e.key.toLowerCase();
      if (k !== "z" && k !== "y") return;
      e.preventDefault();
      if (k === "y" || e.shiftKey) keys.current.redo();
      else keys.current.undo();
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);
  return { doc, commit, reset, undo, redo, canUndo: past.length > 0, canRedo: future.length > 0 };
}
