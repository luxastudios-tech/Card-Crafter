// The terms of use: asked for once before anything else, and readable again
// under Settings, About. The text itself comes from TERMS.txt through the core.
import { useEffect, useState, type ReactNode } from "react";
import { api, errorMessage } from "../api/client";
import type { TermsView } from "../api/types";
import { Modal, Notice, formatDate } from "../components/ui";
import { useApp } from "../state/AppContext";
import "../styles/terms.css";

/** Shows the app only once the terms in force were agreed to. */
export function TermsGate({ children }: { children: ReactNode }) {
  const { info } = useApp();
  return info && !info.termsAccepted ? <AskForTerms /> : <>{children}</>;
}

function useTerms() {
  const [terms, setTerms] = useState<TermsView | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api.termsOfUse().then(setTerms, (e) => setError(errorMessage(e)));
  }, []);
  return { terms, error, setError };
}

function AskForTerms() {
  const { refresh } = useApp();
  const { terms, error, setError } = useTerms();
  const [ticked, setTicked] = useState(false);
  const [busy, setBusy] = useState(false);

  async function agree() {
    setBusy(true);
    setError(null);
    try {
      await api.agreeToTerms();
      await refresh();
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }

  return (
    <main className="terms-page">
      <div className="terms-card panel">
        <h1>Before you start</h1>
        <p>Please read the terms of use. In short: your games are yours, and if you sell them, you are the seller and responsible for following the law.</p>
        {error && <Notice kind="error">{error}</Notice>}
        {terms ? <TermsText text={terms.text} /> : !error && <p className="muted">Loading…</p>}
        <label className="terms-check">
          <input type="checkbox" checked={ticked} disabled={!terms} onChange={(e) => setTicked(e.target.checked)} />
          I have read the Homebrew Terms of Use and agree to be bound by them.
        </label>
        <div className="modal-actions">
          <button onClick={() => void api.quitApp().catch((e) => setError(errorMessage(e)))}>Quit</button>
          <button className="primary" disabled={!ticked || busy} onClick={() => void agree()}>
            I agree
          </button>
        </div>
      </div>
    </main>
  );
}

/** The terms to read again, with when they were agreed to. */
export function TermsDialog({ onClose }: { onClose: () => void }) {
  const { terms, error } = useTerms();
  return (
    <Modal title="Terms of use" onClose={onClose}>
      {error && <Notice kind="error">{error}</Notice>}
      {terms?.agreement && <p className="muted small">You agreed to version {terms.agreement.version} on {formatDate(terms.agreement.agreedAt)}.</p>}
      {terms && <TermsText text={terms.text} />}
      <div className="modal-actions">
        <button onClick={onClose}>Close</button>
      </div>
    </Modal>
  );
}

/** TERMS.txt is plain text: a title, numbered headings, paragraphs and "- " lists, each on one line. */
function TermsText({ text }: { text: string }) {
  const blocks = text.trim().split(/\n{2,}/).slice(1);
  return (
    <div className="terms-text" tabIndex={0} role="region" aria-label="Terms of use">
      {blocks.map((b, i) => {
        if (b.startsWith("- "))
          return (
            <ul key={i}>
              {b.split("\n").map((item) => (
                <li key={item}>{item.slice(2)}</li>
              ))}
            </ul>
          );
        return /^\d+\. /.test(b) ? <h2 key={i}>{b}</h2> : <p key={i}>{b}</p>;
      })}
    </div>
  );
}
