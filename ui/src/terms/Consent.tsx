// The page that asks someone to agree to terms: Homebrew's own, those of
// Homebrew Player and those of a game's creator. The boxes come with the text
// from the core, which writes down exactly what was ticked.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { errorMessage } from "../api/client";
import type { TermsView } from "../api/types";
import { Modal, Notice, formatDate } from "../components/ui";
import "../styles/terms.css";

interface ConsentProps {
  heading: string;
  /** What it is about, in a sentence. */
  children: ReactNode;
  view: TermsView | null;
  /** Why the text could not be loaded. */
  error?: string | null;
  picture?: string | null;
  /** The text that was shown, by its hash. */
  onAgree: (textSha256: string) => Promise<void>;
  declineLabel: string;
  onDecline: () => void;
  /** Part of a page that has its own frame. */
  inside?: boolean;
}

export function Consent({ heading, children, view, error, picture, onAgree, declineLabel, onDecline, inside }: ConsentProps) {
  const [read, setRead] = useState(false);
  const [ticked, setTicked] = useState<boolean[]>([]);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  const boxes = view?.statements ?? [];
  const all = boxes.length > 0 && boxes.every((_, i) => ticked[i]);

  async function agree() {
    if (!view) return;
    setBusy(true);
    setFailed(null);
    try {
      await onAgree(view.textSha256);
    } catch (e) {
      setFailed(errorMessage(e));
      setBusy(false);
    }
  }

  const Frame = inside ? "div" : "main";
  return (
    <Frame className={inside ? undefined : "terms-page"}>
      <div className="terms-card panel">
        <div className="terms-head">
          {picture && <img src={picture} alt="" />}
          <div>
            {inside ? <h2>{heading}</h2> : <h1>{heading}</h1>}
            <p>{children}</p>
          </div>
        </div>
        {view?.recordChanged && <Notice kind="warning">The record of what was agreed to on this computer was changed or damaged, so it no longer counts. Please agree again.</Notice>}
        {(failed ?? error) && <Notice kind="error">{failed ?? error}</Notice>}
        {view ? <TermsText view={view} onEnd={() => setRead(true)} /> : !error && <p className="muted">Loading…</p>}
        {view && !read && <p className="small muted">Scroll to the end of the text to go on.</p>}
        {boxes.map((b, i) => (
          <label key={b} className="terms-check">
            <input
              type="checkbox"
              checked={!!ticked[i]}
              disabled={!read}
              onChange={(e) => {
                const next = [...ticked];
                next[i] = e.target.checked;
                setTicked(next);
              }}
            />
            {b}
          </label>
        ))}
        <div className="modal-actions">
          <button type="button" onClick={onDecline}>
            {declineLabel}
          </button>
          <button type="button" className="primary" disabled={!read || !all || busy} onClick={() => void agree()}>
            I agree
          </button>
        </div>
      </div>
    </Frame>
  );
}

/** Terms to read again, with when they were agreed to. */
export function TermsWindow({ title, view, error, onClose }: { title: string; view: TermsView | null | undefined; error?: string | null; onClose: () => void }) {
  return (
    <Modal title={title} onClose={onClose}>
      {error && <Notice kind="error">{error}</Notice>}
      {view === null && !error && <p>The creator of this game wrote no terms for it.</p>}
      {view?.agreement && (
        <p className="muted small">
          You agreed to {view.publisherKey ? "this text" : `version ${view.agreement.version}`} on {formatDate(view.agreement.agreedAt)}.
        </p>
      )}
      {view && <TermsText view={view} />}
      <div className="modal-actions">
        <button type="button" onClick={onClose}>
          Close
        </button>
      </div>
    </Modal>
  );
}

/** Our own files begin with their title, which the page already shows. */
export function TermsText({ view, onEnd }: { view: Pick<TermsView, "title" | "text" | "publisherKey">; /** The last line came into sight. */ onEnd?: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const look = () => {
    const b = box.current;
    if (b && b.scrollTop + b.clientHeight >= b.scrollHeight - 12) onEnd?.();
  };
  // A short text fits without scrolling.
  useEffect(() => {
    look();
    window.addEventListener("resize", look);
    return () => window.removeEventListener("resize", look);
  });
  const blocks = view.text.trim().split(/\n\s*\n/);
  return (
    <div ref={box} className="terms-text" tabIndex={0} role="region" aria-label={view.title} onScroll={look}>
      {(view.publisherKey === undefined ? blocks.slice(1) : blocks).map((b, i) => {
        const lines = b.split("\n");
        if (lines.every((l) => l.startsWith("- ")))
          return (
            <ul key={i}>
              {lines.map((l, n) => (
                <li key={n}>{l.slice(2)}</li>
              ))}
            </ul>
          );
        return lines.length === 1 && /^\d+\. .{1,80}$/.test(b) && !/[.!?]$/.test(b) ? <h2 key={i}>{b}</h2> : <p key={i}>{b}</p>;
      })}
    </div>
  );
}
