// The help and testing tools shown around a running match, on the test bench
// and at the game table alike: the "Match help" switches, the coach's
// suggested move, and playtest notes pinned to a moment of the match.
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { errorMessage } from "../api/client";
import { ConfirmDialog } from "../components/ui";
import type { BenchView, MatchCommand, MatchNote, MatchView, Viewer } from "../api/types";
import { matchApi, useTableHelp, type CoachTip, type MatchPlace, type TableHelp } from "./matchTools";

/** Cards the player looking (or, for a developer, the player who must act) can play or use now. */
export function playableCards(table: Pick<BenchView, "view" | "hints">): Set<number> {
  const a = table.view.actions ?? table.hints;
  return new Set(a ? [...a.play.map((p) => p.instance), ...a.activate.map((u) => u.instance), ...(a.reveal ?? [])] : []);
}

/** Abilities that can be used now, as `card:ability`. */
export function usableAbilities(table: Pick<BenchView, "view" | "hints">): Set<string> {
  const a = table.view.actions ?? table.hints;
  return new Set((a?.activate ?? []).map((u) => `${u.instance}:${u.ability}`));
}

function HelpMenu({ help, set }: { help: TableHelp; set: (kind: keyof TableHelp, on: boolean) => void }) {
  const row = (kind: keyof TableHelp, label: string) => (
    <label className="check">
      <input type="checkbox" checked={help[kind]} onChange={(e) => set(kind, e.target.checked)} />
      {label}
    </label>
  );
  return (
    <details className="match-help">
      <summary>Match help</summary>
      <div className="match-help-menu">
        {row("playable", "Highlight cards I can play or use")}
        {row("arrows", "Arrows to what is targeted")}
        {row("explain", "Explain a card's keywords and numbers when I point at it")}
      </div>
    </details>
  );
}

// ------------------------------------------------------------ notes

function NoteForm({ title, start, onSave, onClose }: { title: string; start: string; onSave: (text: string) => Promise<void>; onClose: () => void }) {
  const [text, setText] = useState(start);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const save = async () => {
    if (!text.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      await onSave(text);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };
  return (
    <form
      className="panel stack tight match-note-form"
      aria-label={title}
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <label>
        {title}
        <textarea
          autoFocus
          rows={3}
          maxLength={2000}
          value={text}
          placeholder="What did you notice? For example: this card came down too early."
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.stopPropagation();
              onClose();
            }
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              void save();
            }
          }}
        />
      </label>
      {error && <p className="small danger-text">{error}</p>}
      <div className="row">
        <button type="submit" className="primary" disabled={busy || !text.trim()} title="Ctrl+Enter">
          Save note
        </button>
        <button type="button" onClick={onClose}>
          Cancel
        </button>
      </div>
    </form>
  );
}

function NoteList({ notes, step, busy, onJump, onEdit, onDelete, where }: { notes: MatchNote[]; step?: number; busy: boolean; onJump?: (step: number) => void; onEdit: (n: MatchNote) => void; onDelete: (n: MatchNote) => void; where: ReactNode }) {
  if (notes.length === 0) return null;
  return (
    <section className="panel" aria-label="Playtest notes">
      <h3>Playtest notes</h3>
      <ol className="plain-list small match-notes">
        {notes.map((n) => (
          <li key={n.id} className={step === n.step ? "current" : undefined}>
            {onJump ? (
              <button type="button" className="link" disabled={busy} title="Show the board as it was then" onClick={() => onJump(n.step)}>
                Turn {n.turn}, step {n.step}
              </button>
            ) : (
              <strong>
                Turn {n.turn}, step {n.step}
              </strong>
            )}
            <p>{n.text}</p>
            <button type="button" className="link" disabled={busy} aria-label={`Edit the note on step ${n.step}`} onClick={() => onEdit(n)}>
              Edit
            </button>
            <button type="button" className="link" disabled={busy} aria-label={`Delete the note on step ${n.step}`} onClick={() => onDelete(n)}>
              Delete
            </button>
          </li>
        ))}
      </ol>
      <p className="muted small">{where}</p>
    </section>
  );
}

// ------------------------------------------------------------ the tools

export interface MatchToolsInput {
  place: MatchPlace;
  table: BenchView | null;
  viewer: Viewer;
  busy: boolean;
  /** Whose move the coach thinks about. */
  player: number;
  /** Offer the coach (a published game asks its creator's setting). */
  coach: boolean;
  /** Offer playtest notes (never in a published game). */
  notes: boolean;
  /** Nothing private may be shown now (the device is changing hands). */
  covered?: boolean;
  /** Names the replay the first note makes. */
  noteName: () => string;
  onView: (v: BenchView) => void;
  act: (cmd: MatchCommand, player?: number) => void;
  /** Show the board as it was at a step (the test bench). */
  onJump?: (step: number) => void;
}

export interface MatchTools {
  help: TableHelp;
  /** Cards to highlight: playable now, and the coach's. */
  playable: Set<number>;
  usable: Set<string>;
  coached: Set<number>;
  /** Hold the computer and the decision timer while a note is written. */
  paused: boolean;
  /** Buttons and switches for the bar above the table. */
  bar: ReactNode;
  /** The coach's answer and the note being written; shown above the table. */
  panel: ReactNode;
  /** The list of notes, for the side panel. */
  list: ReactNode;
}

const typing = (t: EventTarget | null) => t instanceof HTMLElement && (t.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName));

export function useMatchTools(input: MatchToolsInput): MatchTools {
  const { place, table, viewer, busy, player, coach, notes, covered = false, noteName, onView, act, onJump } = input;
  const [help, setHelp] = useTableHelp();
  const view: MatchView | null = table?.view ?? null;
  const at = table?.tools?.step ?? null;
  const step = at ?? view?.version ?? 0;
  const finished = view?.status.type === "finished";

  // ---- coach
  const [tip, setTip] = useState<{ tip: CoachTip | null; key: string } | null>(null);
  const [thinking, setThinking] = useState(false);
  const [coachError, setCoachError] = useState<string | null>(null);
  const seed = table?.seed;
  // A tip is good for one moment and one player: anything else hides it.
  const key = `${seed}:${view?.version}:${player}`;
  const now = useRef(key);
  now.current = key;
  useEffect(() => setCoachError(null), [key]);
  const ask = async () => {
    setThinking(true);
    setCoachError(null);
    setTip(null);
    const asked = key;
    try {
      const t = await matchApi.coach(place, player);
      if (now.current === asked) setTip({ tip: t, key: asked });
    } catch (e) {
      if (now.current === asked) setCoachError(errorMessage(e));
    } finally {
      setThinking(false);
    }
  };
  const computerSeat = !!table?.ai?.some((a) => a.player === player);
  const canAsk = coach && !!view && !finished && !covered && at === null && !computerSeat && table!.toAct === player;
  const shown = tip && tip.key === key && canAsk ? tip : null;

  // ---- notes
  const [form, setForm] = useState<{ step: number; note?: MatchNote } | null>(null);
  const canNote = notes && !!view && !covered;
  useEffect(() => {
    if (!canNote) setForm(null);
  }, [canNote]);
  useEffect(() => setForm(null), [seed]);
  const open = useCallback(() => setForm((f) => f ?? { step }), [step]);
  useEffect(() => {
    if (!canNote) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() !== "n" || e.ctrlKey || e.metaKey || e.altKey || e.repeat || typing(e.target)) return;
      if (document.querySelector(".modal-backdrop")) return;
      e.preventDefault();
      open();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [canNote, open]);
  const [noteError, setNoteError] = useState<string | null>(null);
  const save = async (text: string) => {
    if (!form) return;
    onView(form.note ? await matchApi.editNote(place, form.note.id, text, at, viewer) : await matchApi.addNote(place, form.step, text, noteName(), at, viewer));
    setNoteError(null);
    setForm(null);
  };
  const [deleting, setDeleting] = useState<MatchNote | null>(null);
  const remove = async (n: MatchNote) => {
    setDeleting(null);
    try {
      onView(await matchApi.editNote(place, n.id, null, at, viewer));
      setNoteError(null);
    } catch (e) {
      setNoteError(errorMessage(e));
    }
  };

  const on = !!table && !covered && at === null && !finished;
  return {
    help,
    playable: on && help.playable ? playableCards(table) : new Set(),
    usable: on && help.playable ? usableAbilities(table) : new Set(),
    coached: new Set(shown?.tip?.cards ?? []),
    paused: !!form,
    bar: (
      <>
        <HelpMenu help={help} set={setHelp} />
        {coach && !finished && (
          <button type="button" disabled={busy || thinking || !canAsk} title={canAsk ? "Ask the computer what it would do here, and why. It knows only what this player can see." : "Ask when it is your move"} onClick={() => void ask()}>
            {thinking ? "Thinking…" : "Suggest a move"}
          </button>
        )}
        {notes && (
          <button type="button" disabled={!canNote || !!form} title="Pin a note to this moment of the match (N)" onClick={open}>
            Add note
          </button>
        )}
      </>
    ),
    panel: (
      <>
        {shown && (
          <div className="panel match-tip" role="status" aria-label="Suggested move">
            {shown.tip ? (
              <>
                <span>
                  <strong>{shown.tip.text}</strong>
                  {shown.tip.reason && <span className="muted"> · {shown.tip.reason}</span>}
                </span>
                <span className="spacer" />
                <button
                  type="button"
                  className="primary"
                  disabled={busy}
                  onClick={() => {
                    const t = shown.tip!;
                    setTip(null);
                    act(t.command, t.player);
                  }}
                >
                  Do it
                </button>
              </>
            ) : (
              <>
                <span>There is nothing to suggest right now.</span>
                <span className="spacer" />
              </>
            )}
            <button type="button" onClick={() => setTip(null)}>
              Hide
            </button>
          </div>
        )}
        {coachError && <p className="small danger-text match-tip-error">{coachError}</p>}
        {form && canNote && <NoteForm key={form.note?.id ?? "new"} title={form.note ? `Edit the note on step ${form.note.step}` : `Note on this moment (step ${form.step})`} start={form.note?.text ?? ""} onSave={save} onClose={() => setForm(null)} />}
        {deleting && <ConfirmDialog title="Delete note" message={<>Delete this note? “{deleting.text.length > 80 ? `${deleting.text.slice(0, 80)}…` : deleting.text}”</>} confirmLabel="Delete note" danger onConfirm={() => void remove(deleting)} onCancel={() => setDeleting(null)} />}
        {noteError && <p className="small danger-text">{noteError}</p>}
      </>
    ),
    list: canNote && (
      <NoteList
        notes={table?.notes ?? []}
        step={at ?? undefined}
        busy={busy}
        onJump={onJump}
        onEdit={(n) => setForm({ step: n.step, note: n })}
        onDelete={setDeleting}
        where={place === "bench" ? "Kept with a replay of this match, under Saved replays on the Test bench." : "Kept with a replay of this match. Open it on the Test bench, under Saved replays, to jump back to each moment."}
      />
    ),
  };
}
