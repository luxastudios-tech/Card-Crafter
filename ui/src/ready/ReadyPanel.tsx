import { useCallback, useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { errorMessage } from "../api/client";
import { Notice, Section } from "../components/ui";
import { useApp } from "../state/AppContext";
import { PARTS, partName, readyApi, type Part, type ReadyStatus, type Spot } from "./api";

const SHOWN = 6;
const names = (parts: Part[]) => parts.map(partName).join(", ");

/** On the project page: ready-made parts the game can add, offered once to a
 *  game from before they existed, and places that lost their deck or card. */
export function ReadyPanel({ onAdded }: { onAdded?: () => void }) {
  const { project } = useApp();
  const [status, setStatus] = useState<ReadyStatus | null>(null);
  const [off, setOff] = useState<Part[]>([]);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const readOnly = project!.readOnly;
  const id = project!.summary.id;

  const load = useCallback(async () => {
    try {
      setStatus((await readyApi.status()) ?? null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load, id]);

  async function run(action: () => Promise<string>) {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      setMessage(await action());
      await load();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  if (!status) return error ? <Notice kind="error">{error}</Notice> : null;
  const missing = PARTS.filter((p) => status.missing.includes(p.id));
  const blocked = (p: Part) => p === "shop" && status.packsOff;
  const picked = missing.map((p) => p.id).filter((p) => !off.includes(p) && !blocked(p));

  const add = () =>
    run(async () => {
      const done = await readyApi.add(picked);
      onAdded?.();
      const noButton = done.noButton.length
        ? ` Your front end has no button for them yet (${names(done.noButton)}); add one on the Front End page.`
        : "";
      return `Added: ${names(done.parts)}. A backup from before is in this project's backups.${noButton}`;
    });

  return (
    <>
      {status.spots.length > 0 && <Spots spots={status.spots} status={status} disabled={busy || readOnly} onFill={() =>
        void run(async () => {
          const left = await readyApi.fill();
          return left.length ? `Filled what could be filled. ${left.length} still empty.` : "Every place has a deck or card again.";
        })
      } />}
      {message && (
        <Notice kind="success" onDismiss={() => setMessage(null)}>
          {message}
        </Notice>
      )}
      {error && <Notice kind="error">{error}</Notice>}
      {missing.length > 0 && !readOnly && (
        <Section title={status.offer ? "New: ready-made parts for your game" : "Ready-made parts"}>
          <div className="stack">
            <p className="muted">
              Homebrew can set these up around your own cards and decks. Only what your game doesn't have is added; nothing of yours is changed.
            </p>
            <ul className="ready-parts">
              {missing.map((p) => (
                <li key={p.id}>
                  <label className="check">
                    <input
                      type="checkbox"
                      checked={picked.includes(p.id)}
                      disabled={busy || blocked(p.id)}
                      onChange={(e) => setOff((o) => (e.target.checked ? o.filter((x) => x !== p.id) : [...o, p.id]))}
                    />
                    <strong>{p.name}</strong>
                  </label>
                  <p className="muted small">{blocked(p.id) ? "Turn on card packs first, so there is something to sell." : p.about}</p>
                </li>
              ))}
            </ul>
            <div className="actions">
              <button className="primary" disabled={busy || picked.length === 0} onClick={() => void add()}>
                {busy ? "Working…" : picked.length === missing.length ? "Add all of them" : `Add ${picked.length} of ${missing.length}`}
              </button>
              {status.offer && (
                <button disabled={busy} onClick={() => void run(async () => (await readyApi.dismiss(), "All right. They stay here if you change your mind."))}>
                  No thanks
                </button>
              )}
            </div>
          </div>
        </Section>
      )}
    </>
  );
}

function Spots({ spots, status, disabled, onFill }: { spots: Spot[]; status: ReadyStatus; disabled: boolean; onFill: () => void }) {
  const need = (what: Spot["needs"]) => spots.some((s) => s.needs === what);
  const wants = [need("deck") && !status.decks && "deck", need("card") && !status.cards && "card"].filter(Boolean);
  const canFill = (need("deck") && status.decks > 0) || (need("card") && status.cards > 0);
  return (
    <Section
      title="Places waiting for a deck or card"
      actions={
        <button className="primary" disabled={disabled || !canFill} onClick={onFill}>
          Fill with my decks and cards
        </button>
      }
    >
      <p className="muted">
        Something these used was removed. The game still works, and each place takes a new deck or card, or the old one if it comes back.
        {wants.length > 0 && ` Make a ${wants.join(" and a ")} first.`}
      </p>
      <ul>
        {spots.slice(0, SHOWN).map((s) => (
          <li key={`${s.place}:${s.needs}`}>
            <Link to={PARTS.find((p) => p.id === s.part)?.path ?? "/project"}>{s.place}</Link>: needs a {s.needs}
          </li>
        ))}
        {spots.length > SHOWN && <li className="muted">and {spots.length - SHOWN} more</li>}
      </ul>
    </Section>
  );
}
