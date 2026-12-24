// Undo and redo for what is saved in the project, from any screen. The steps
// are kept by the Rust side while the project is open.
import { useCallback, useEffect, useRef, useState } from "react";
import { useLocation } from "react-router-dom";
import { call, errorMessage } from "../api/client";
import { ConfirmDialog, Notice } from "../components/ui";
import { hasUnsaved } from "./unsaved";
import { onOtherWindow, onOwnChange, wentBack, type Touched } from "./windows";

interface UndoState {
  undo: string | null;
  redo: string | null;
  undoSteps: number;
  redoSteps: number;
}
interface UndoReport {
  label: string;
  touched: Touched[];
  state: UndoState;
}

/** Screens with an undo of their own. A second one beside it would only confuse. */
const OWN_UNDO = /^\/(bench|game|table-designer|front-end|campaigns|shop|events|templates\/.+)$/;

/** True while the keys belong to a text box. */
function typing(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el?.closest) return false;
  const input = el.closest("input");
  if (input) return !["checkbox", "radio", "button", "submit", "range", "color"].includes(input.type);
  return !!el.closest("textarea, select, [contenteditable='true']");
}

export function UndoButtons() {
  const { pathname } = useLocation();
  const [state, setState] = useState<UndoState | null>(null);
  const [asking, setAsking] = useState<boolean | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const busy = useRef(false);

  const load = useCallback(() => {
    call<UndoState | null>("undo_state").then(setState, () => setState(null));
  }, []);
  useEffect(() => {
    load();
    const own = onOwnChange(load);
    const other = onOtherWindow(load);
    return () => {
      own();
      other();
    };
  }, [load]);
  useEffect(() => {
    if (!said) return;
    const t = window.setTimeout(() => setSaid(null), 6000);
    return () => window.clearTimeout(t);
  }, [said]);

  const run = useCallback(
    async (redo: boolean) => {
      if (busy.current) return;
      busy.current = true;
      setAsking(null);
      setError(null);
      setSaid(null);
      try {
        const r = await call<UndoReport>("undo_change", { redo });
        setState(r.state);
        setSaid(`${redo ? "Redone" : "Undone"}: ${r.label}`);
        wentBack(r.touched);
      } catch (e) {
        setError(errorMessage(e));
        load();
      } finally {
        busy.current = false;
      }
    },
    [load],
  );

  const keys = useRef<(e: KeyboardEvent) => void>(() => undefined);
  keys.current = (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || e.defaultPrevented) return;
    const key = e.key.toLowerCase();
    const redo = key === "y" || (key === "z" && e.shiftKey);
    if (!redo && key !== "z") return;
    // A screen with unsaved work would lose it: only the button asks first.
    if (OWN_UNDO.test(pathname) || typing(e.target) || hasUnsaved() || document.querySelector('[aria-modal="true"]')) return;
    if (!(redo ? state?.redo : state?.undo)) return;
    e.preventDefault();
    void run(redo);
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => keys.current(e);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const button = (redo: boolean) => {
    const label = (redo ? state?.redo : state?.undo) ?? null;
    const word = redo ? "Redo" : "Undo";
    return (
      <button
        type="button"
        className="quick-open-button undo-button"
        disabled={!label}
        aria-label={label ? `${word}: ${label}` : word}
        title={label ? `${word}: ${label} (Ctrl+${redo ? "Y" : "Z"})` : `Nothing to ${word.toLowerCase()} since the project was opened`}
        onClick={() => (hasUnsaved() ? setAsking(redo) : void run(redo))}
      >
        <span>{word}</span>
        {label && <small>{label}</small>}
      </button>
    );
  };

  if (OWN_UNDO.test(pathname)) return null;
  return (
    <>
      <div className="undo-buttons" role="group" aria-label="Undo saved changes">
        {button(false)}
        {button(true)}
      </div>
      <p className="undo-said" role="status">
        {said}
      </p>
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {asking !== null && (
        <ConfirmDialog
          title={asking ? "Redo a saved change?" : "Undo a saved change?"}
          confirmLabel={asking ? "Redo and reload" : "Undo and reload"}
          onConfirm={() => void run(asking)}
          onCancel={() => setAsking(null)}
          message={
            <p>
              This {asking ? "does" : "takes back"} "{asking ? state?.redo : state?.undo}"{asking ? " again" : ""} and shows this screen afresh. What you changed here and have not saved may be lost.
            </p>
          }
        />
      )}
    </>
  );
}
