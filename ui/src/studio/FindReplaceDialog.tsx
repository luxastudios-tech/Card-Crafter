// Find and replace over card names and text: every change is listed first,
// and only the ticked ones are made.
import { useState } from "react";
import { errorMessage } from "../api/client";
import { Modal, Notice } from "../components/ui";
import { studioApi, type FindReplaceQuery, type FindReplaceReport, type TextChange } from "./api";

const keyOf = (c: { cardId: string; place: string }) => `${c.cardId} ${c.place}`;
const SHOWN = 300;

/** The part of a text that changes, with a little of what is around it. */
export function changedPart(before: string, after: string, around = 30): { lead: string; from: string; to: string; tail: string } {
  let a = 0;
  while (a < before.length && a < after.length && before[a] === after[a]) a++;
  let z = 0;
  while (z < before.length - a && z < after.length - a && before[before.length - 1 - z] === after[after.length - 1 - z]) z++;
  // Whole words read better than the letters that differ inside them.
  const letter = (c: string | undefined) => !!c && /[\p{L}\p{N}]/u.test(c);
  while (a > 0 && letter(before[a - 1]) && (letter(before[a]) || letter(after[a]))) a--;
  while (z > 0 && letter(before[before.length - z]) && (letter(before[before.length - z - 1]) || letter(after[after.length - z - 1]))) z--;
  const lead = before.slice(0, a);
  const tail = z ? before.slice(-z) : "";
  return {
    lead: lead.length > around ? `…${lead.slice(-around)}` : lead,
    from: before.slice(a, before.length - z),
    to: after.slice(a, after.length - z),
    tail: tail.length > around ? `${tail.slice(0, around)}…` : tail,
  };
}

function ChangeText({ c }: { c: TextChange }) {
  const p = changedPart(c.before, c.after);
  return (
    <span>
      {p.lead}
      {p.from && <del>{p.from}</del>}
      {p.to && <ins>{p.to}</ins>}
      {p.tail}
    </span>
  );
}

export function FindReplaceDialog({ selected, onClose, onDone }: { selected: string[]; onClose: () => void; onDone: (message: string) => void }) {
  const [q, setQ] = useState<FindReplaceQuery>({ find: "", replace: "", matchCase: false, wholeWords: false, names: true, ids: selected });
  const [found, setFound] = useState<FindReplaceReport | null>(null);
  const [off, setOff] = useState<Set<string>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const edit = (patch: Partial<FindReplaceQuery>) => {
    setQ({ ...q, ...patch });
    // The list belongs to the words it was made for.
    setFound(null);
  };
  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const preview = () =>
    run(async () => {
      setFound(await studioApi.findReplace(q, null, false));
      setOff(new Set());
    });
  const picked = (found?.changes ?? []).filter((c) => !off.has(keyOf(c)));
  const cards = new Set(picked.map((c) => c.cardId)).size;
  const apply = () =>
    run(async () => {
      const r = await studioApi.findReplace(q, picked.map(({ cardId, place }) => ({ cardId, place })), true);
      onDone(`Changed ${r.cards} ${r.cards === 1 ? "card" : "cards"}.${r.problems.length ? ` Left unchanged: ${r.problems.join("; ")}` : ""}`);
    });
  const toggle = (c: TextChange) => {
    const next = new Set(off);
    if (next.has(keyOf(c))) next.delete(keyOf(c));
    else next.add(keyOf(c));
    setOff(next);
  };
  return (
    <Modal title="Find and replace" onClose={() => !busy && onClose()}>
      <form
        className="stack find-replace"
        onSubmit={(e) => {
          e.preventDefault();
          if (q.find && !busy) void preview();
        }}
      >
        <div className="grid-2">
          <label>
            Find
            <input value={q.find} onChange={(e) => edit({ find: e.target.value })} />
          </label>
          <label>
            Replace with
            <input value={q.replace} onChange={(e) => edit({ replace: e.target.value })} />
          </label>
        </div>
        <div className="row wrap">
          <label className="check">
            <input type="checkbox" checked={q.names} onChange={(e) => edit({ names: e.target.checked })} />
            Card names too
          </label>
          <label className="check">
            <input type="checkbox" checked={q.matchCase} onChange={(e) => edit({ matchCase: e.target.checked })} />
            Match capital letters
          </label>
          <label className="check">
            <input type="checkbox" checked={q.wholeWords} onChange={(e) => edit({ wholeWords: e.target.checked })} />
            Whole words only
          </label>
          {selected.length > 0 && (
            <label className="check">
              <input type="checkbox" checked={q.ids.length > 0} onChange={(e) => edit({ ids: e.target.checked ? selected : [] })} />
              Only the {selected.length} selected
            </label>
          )}
          <span className="spacer" />
          <button type="submit" className={found ? undefined : "primary"} disabled={!q.find || busy}>
            Show matches
          </button>
        </div>
        <p className="muted small">Looks in every text field, on both sides of a card. Nothing changes until you press Replace.</p>
        {found && found.changes.length === 0 && found.problems.length === 0 && <p className="muted">No card has this text.</p>}
        {found && found.changes.length > 0 && (
          <div className="scroll-box find-results">
            <table className="table compact" aria-label="Changes">
              <thead>
                <tr>
                  <th className="check-col">
                    <input type="checkbox" aria-label="Pick every change" checked={off.size === 0} onChange={() => setOff(off.size === 0 ? new Set(found.changes.map(keyOf)) : new Set())} />
                  </th>
                  <th>Card</th>
                  <th>Where</th>
                  <th>Change</th>
                </tr>
              </thead>
              <tbody>
                {found.changes.slice(0, SHOWN).map((c) => (
                  <tr key={keyOf(c)}>
                    <td className="check-col">
                      <input type="checkbox" aria-label={`Change ${c.cardName}: ${c.label}`} checked={!off.has(keyOf(c))} onChange={() => toggle(c)} />
                    </td>
                    <td>{c.cardName}</td>
                    <td>{c.label}</td>
                    <td>
                      <ChangeText c={c} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {found.changes.length > SHOWN && <p className="muted small">…and {found.changes.length - SHOWN} more, which are changed too.</p>}
          </div>
        )}
        {found && found.problems.length > 0 && <Notice kind="warning">These cards would not be valid and are left alone: {found.problems.join("; ")}</Notice>}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button type="button" className="primary" disabled={busy || picked.length === 0} onClick={() => void apply()}>
            {picked.length > 0 ? `Replace on ${cards} ${cards === 1 ? "card" : "cards"}` : "Replace"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
