// What a tutorial shows on the game table: a bar with how far the player is,
// a message beside the thing it is about, and a ring around that thing.
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { errorMessage } from "../api/client";
import { Notice } from "../components/ui";
import type { Spot, TutorialHost, TutorialView } from "./model";

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

const GAP = 14;
const EDGE = 10;

function find(spot: Spot | undefined): HTMLElement | null {
  if (!spot) return null;
  const q =
    spot.type === "card"
      ? `[data-instance="${spot.instance}"]`
      : spot.type === "zone"
        ? `[data-zone=${JSON.stringify(spot.zone)}][data-owner="${spot.owner ?? "shared"}"]`
        : spot.type === "player"
          ? `[data-player="${spot.player}"]`
          : `[data-tutorial-button="${spot.button}"]`;
  return document.querySelector<HTMLElement>(`.game-table ${q}`);
}

function boxOf(el: HTMLElement | null): Box | null {
  const r = el?.getBoundingClientRect();
  return r && r.width > 0 && r.height > 0 ? { left: r.left, top: r.top, width: r.width, height: r.height } : null;
}

const sameBox = (a: Box | null, b: Box | null) => a === b || (!!a && !!b && Math.abs(a.left - b.left) < 1 && Math.abs(a.top - b.top) < 1 && Math.abs(a.width - b.width) < 1 && Math.abs(a.height - b.height) < 1);

/** Where a message of this size goes so it hides none of the boxes, when there is room. */
export function placeBubble(size: { width: number; height: number }, screen: { width: number; height: number }, at: Box | null, avoid: Box[]): { left: number; top: number } {
  const clampX = (x: number) => Math.max(EDGE, Math.min(x, screen.width - size.width - EDGE));
  const clampY = (y: number) => Math.max(EDGE, Math.min(y, screen.height - size.height - EDGE));
  const rest = { left: clampX((screen.width - size.width) / 2), top: clampY(screen.height - size.height - 24) };
  if (!at) return rest;
  const midX = at.left + at.width / 2 - size.width / 2;
  const midY = at.top + at.height / 2 - size.height / 2;
  const spots = [
    { left: clampX(midX), top: at.top - size.height - GAP },
    { left: clampX(midX), top: at.top + at.height + GAP },
    { left: at.left + at.width + GAP, top: clampY(midY) },
    { left: at.left - size.width - GAP, top: clampY(midY) },
    rest,
  ];
  const hidden = (p: { left: number; top: number }) =>
    [at, ...avoid].reduce((sum, b) => {
      const w = Math.min(p.left + size.width, b.left + b.width) - Math.max(p.left, b.left);
      const h = Math.min(p.top + size.height, b.top + b.height) - Math.max(p.top, b.top);
      return sum + (w > 0 && h > 0 ? w * h : 0);
    }, 0);
  const fits = spots.filter((p) => p.left >= EDGE && p.top >= EDGE && p.left + size.width <= screen.width - EDGE && p.top + size.height <= screen.height - EDGE);
  return fits.sort((a, b) => hidden(a) - hidden(b))[0] ?? rest;
}

/** The boxes of the things pointed at, followed while the table moves. */
function useBoxes(at: Spot | undefined, to: Spot | undefined) {
  const [boxes, setBoxes] = useState<{ at: Box | null; to: Box | null; choice: Box | null }>({ at: null, to: null, choice: null });
  const key = JSON.stringify([at, to]);
  useEffect(() => {
    let live = true;
    let frame = 0;
    const look = () => {
      if (!live) return;
      const choice = document.querySelector<HTMLElement>(".game-table .decision-box");
      const now = { at: boxOf(find(at)), to: boxOf(find(to)), choice: boxOf(choice) };
      setBoxes((b) => (sameBox(b.at, now.at) && sameBox(b.to, now.to) && sameBox(b.choice, now.choice) ? b : now));
    };
    // Cards slide and the page scrolls: look again a few times a second.
    const timer = window.setInterval(look, 150);
    const soon = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(look);
    };
    look();
    window.addEventListener("scroll", soon, true);
    window.addEventListener("resize", soon);
    return () => {
      live = false;
      window.clearInterval(timer);
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", soon, true);
      window.removeEventListener("resize", soon);
    };
  }, [key]);
  return boxes;
}

const Ring = ({ box, goal }: { box: Box | null; goal?: boolean }) => box && <div className={`tutorial-ring${goal ? " goal" : ""}`} aria-hidden="true" style={{ left: box.left - 5, top: box.top - 5, width: box.width + 10, height: box.height + 10 }} />;

function Bubble({ t, busy, onNext, onClose }: { t: TutorialView; busy: boolean; onNext: () => void; onClose: () => void }) {
  const boxes = useBoxes(t.point, t.to);
  const ref = useRef<HTMLDivElement>(null);
  const next = useRef<HTMLButtonElement>(null);
  const [size, setSize] = useState({ width: 340, height: 130 });
  const key = `${t.id}:${t.step}:${t.state}`;
  useEffect(() => {
    const el = ref.current;
    if (el && el.offsetWidth > 0) setSize({ width: el.offsetWidth, height: el.offsetHeight });
    // Bring what it is about on screen, and let Enter go on.
    find(t.point)?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    next.current?.focus({ preventScroll: true });
  }, [key, t.text]);
  const place = placeBubble(size, { width: window.innerWidth, height: window.innerHeight }, boxes.at ?? boxes.choice, [boxes.to, boxes.choice].filter((b): b is Box => !!b));
  const done = t.state === "done";
  return createPortal(
    <>
      <Ring box={boxes.at} />
      <Ring box={boxes.to} goal />
      <div ref={ref} className={`tutorial-bubble${done ? " done" : ""}`} role="dialog" aria-modal="false" aria-label="Tutorial message" style={place}>
        <p aria-live="polite">{t.text}</p>
        {t.state === "stuck" && <p className="small muted">This can't be done right now. Play on until it can, or skip this step.</p>}
        <div className="row">
          <span className="muted small">{done ? t.name : `${t.step + 1} of ${t.steps}`}</span>
          <span className="spacer" />
          {t.state === "read" && (
            <button ref={next} type="button" className="primary" disabled={busy} onClick={onNext}>
              Next
            </button>
          )}
          {t.state === "stuck" && (
            <button type="button" disabled={busy} onClick={onNext}>
              Skip this step
            </button>
          )}
          {done && (
            <button ref={next} type="button" className="primary" onClick={onClose}>
              Close
            </button>
          )}
        </div>
      </div>
    </>,
    document.body,
  );
}

function statusText(t: TutorialView): string {
  switch (t.state) {
    case "waiting":
      return "Your opponent is playing.";
    case "aside":
      return "Answer this first, then the tutorial goes on.";
    case "done":
      return t.step >= t.steps ? "Tutorial finished! You can play this match to the end." : "The match ended before the last step.";
    default:
      return t.free ? "Try things out; the tutorial goes on when you do what it says." : "";
  }
}

export function TutorialGuide({ tutorial: t, host, busy, onNext, onStart }: { tutorial: TutorialView; host: TutorialHost; busy: boolean; onNext: () => void; onStart: (id: string) => void }) {
  const [next, setNext] = useState<string | null>(null);
  const [closed, setClosed] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const finished = t.state === "done" && t.step >= t.steps;
  useEffect(() => {
    setNext(null);
    setClosed(false);
    setError(null);
    if (!finished || !host.done) return;
    let live = true;
    host.done(t.id).then(
      (r) => live && setNext(r.next),
      (e) => live && setError(errorMessage(e)),
    );
    return () => {
      live = false;
    };
  }, [t.id, finished]);
  return (
    <section className={`panel tutorial-bar${finished ? " done" : ""}`} aria-label="Tutorial">
      <div className="row wrap">
        <strong>{t.name}</strong>
        <progress aria-label="Steps done" max={t.steps} value={t.step} />
        <span role="status">{statusText(t)}</span>
        <span className="spacer" />
        {next && (
          <button type="button" className="primary" disabled={busy} onClick={() => onStart(next)}>
            Next tutorial
          </button>
        )}
        <button type="button" disabled={busy} onClick={() => onStart(t.id)}>
          Start over
        </button>
        <button type="button" disabled={busy} onClick={() => host.leave(t.id)}>
          {host.leaveLabel}
        </button>
      </div>
      {error && <Notice kind="error">{error}</Notice>}
      {!!t.text && !closed && <Bubble t={t} busy={busy} onNext={onNext} onClose={() => setClosed(true)} />}
      {!t.text && (t.state === "read" || t.state === "stuck") && (
        <button type="button" className="primary" disabled={busy} onClick={onNext}>
          {t.state === "read" ? "Next" : "Skip this step"}
        </button>
      )}
    </section>
  );
}
