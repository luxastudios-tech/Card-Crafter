// Lanes and grids in abilities: where cards stand compared with each other,
// moving to another space, counting cards that match, and the words for them.
import type { CardFilter, Comparison, Condition, NearTest, SetupSnapshot, Step } from "../api/types";
import { CardFilterEditor, COMPARISON_OPTIONS, Num, ParamInput, Pick, type Option, type ParamScope } from "./controls";

export const hasBoard = (snap: SetupSnapshot) => !!snap.rules.board;
const isGrid = (snap: SetupSnapshot) => snap.rules.board?.layout === "grid";

/** "Lane 2", the lane's own name, or "Column 2". */
export function laneName(snap: SetupSnapshot, n: number): string {
  return snap.rules.board?.names?.[n - 1]?.trim() || `${isGrid(snap) ? "Column" : "Lane"} ${n}`;
}

const nearOptions = (snap: SetupSnapshot): Option[] =>
  isGrid(snap)
    ? [
        { value: "nextTo", label: "Next to" },
        { value: "within", label: "Within a number of spaces of" },
        { value: "opposite", label: "Straight ahead of" },
        { value: "sameLane", label: "In the same column as" },
        { value: "sameRow", label: "In the same row as" },
      ]
    : [
        { value: "sameLane", label: "In the same lane as" },
        { value: "opposite", label: "Opposite (across the lane from)" },
        { value: "nextTo", label: "Next to (same side)" },
        { value: "within", label: "Within a number of spaces of" },
        { value: "sameRow", label: "In the same row as" },
      ];

/** "Where on the board" and "Lane" of a card filter. Shown for games with a board, or when already set. */
export function BoardFilterFields({ value, snap, disabled, subjects, onChange }: { value: CardFilter; snap: SetupSnapshot; disabled?: boolean; subjects: Option[]; onChange: (patch: Partial<CardFilter>) => void }) {
  if (!hasBoard(snap) && !value.near && !value.lane) return null;
  const near = value.near;
  const set = (patch: Partial<NearTest>) => {
    const next = { how: "nextTo" as NearTest["how"], ...near, ...patch };
    if (next.how !== "within" || next.spaces === 1) delete next.spaces;
    if (next.of === "this") delete next.of;
    onChange({ near: next });
  };
  const word = isGrid(snap) ? "Column" : "Lane";
  return (
    <>
      {(subjects.length > 0 || near) && (
        <Pick label="Where on the board" value={near?.how ?? ""} empty="Anywhere" options={nearOptions(snap)} disabled={disabled} onChange={(how) => (how ? set({ how: how as NearTest["how"] }) : onChange({ near: undefined }))} />
      )}
      {near && (subjects.length > 1 || (near.of && near.of !== "this")) && <Pick label="Compared with" value={near.of ?? "this"} options={subjects} disabled={disabled} onChange={(of) => set({ of })} />}
      {near?.how === "within" && <Num label="Spaces" value={near.spaces ?? 1} min={1} max={16} disabled={disabled} onChange={(n) => set({ spaces: Math.max(1, Math.min(16, Math.round(n))) })} />}
      <Pick
        label={word}
        value={value.lane ? String(value.lane) : ""}
        empty={`Any ${word.toLowerCase()}`}
        options={Array.from({ length: snap.rules.board?.columns ?? 0 }, (_, i) => ({ value: String(i + 1), label: laneName(snap, i + 1) }))}
        disabled={disabled}
        onChange={(v) => onChange({ lane: v ? Number(v) : undefined })}
      />
    </>
  );
}

/** " in the same lane as this card". */
export function nearText(near: NearTest, snap: SetupSnapshot, of: string): string {
  switch (near.how) {
    case "sameLane":
      return ` in the same ${isGrid(snap) ? "column" : "lane"} as ${of}`;
    case "sameRow":
      return ` in the same row as ${of}`;
    case "opposite":
      return isGrid(snap) ? ` straight ahead of ${of}` : ` opposite ${of}`;
    case "nextTo":
      return ` next to ${of}`;
    case "within":
      return (near.spaces ?? 1) === 1 ? ` within 1 space of ${of}` : ` within ${near.spaces} spaces of ${of}`;
  }
}

type Move = Extract<Step, { do: "moveOnBoard" }>;

const SPACES = { key: "spaces", label: "At most this many spaces", kind: "integer" as const, required: true, default: 1, min: 1, max: 16, description: "Counted in steps to a touching space" };

export function MoveStep({ step, onChange, scope, refs, disabled }: { step: Move; onChange: (s: Step) => void; scope: ParamScope; refs: Option[]; disabled?: boolean }) {
  const set = (patch: Partial<Move>) => {
    const next = { ...step, ...patch };
    for (const k of ["target", "spaces", "chooser", "swap", "optional"] as const) if (next[k] === undefined || next[k] === false) delete next[k];
    onChange(next);
  };
  return (
    <>
      <div className="row wrap">
        <Pick label="Move" value={step.target ?? "this"} options={refs} disabled={disabled} onChange={(t) => set({ target: t === "this" ? undefined : t })} />
        <Pick
          label="How far"
          value={step.spaces === undefined ? "any" : "some"}
          options={[
            { value: "any", label: "To any free space" },
            { value: "some", label: "A number of spaces" },
          ]}
          disabled={disabled}
          onChange={(v) => set({ spaces: v === "any" ? undefined : 1 })}
        />
        {step.spaces !== undefined && <ParamInput param={SPACES} value={step.spaces} scope={scope} disabled={disabled} onChange={(v) => set({ spaces: v ?? 1 })} />}
        <Pick
          label="Who picks the space"
          value={step.chooser ?? "controller"}
          options={[
            { value: "controller", label: "You" },
            { value: "opponent", label: "Your opponent" },
            { value: "random", label: "Random" },
          ]}
          disabled={disabled}
          onChange={(c) => set({ chooser: c === "controller" ? undefined : (c as Move["chooser"]) })}
        />
      </div>
      <div className="row wrap">
        <label className="check">
          <input type="checkbox" checked={!!step.swap} disabled={disabled} onChange={(e) => set({ swap: e.target.checked })} />
          It may change places with a card of the same player
        </label>
        <label className="check">
          <input type="checkbox" checked={!!step.optional} disabled={disabled} onChange={(e) => set({ optional: e.target.checked })} />
          It may also stay where it is
        </label>
      </div>
      {!hasBoard(scope.snap) && <p className="notice notice-warning small">This game has no board. Add one in Game setup, Rules, Lanes and grid.</p>}
    </>
  );
}

export function moveText(s: Move, snap: SetupSnapshot, target: string, words: (v: unknown) => string): string {
  const far = s.spaces === undefined ? "to any free space" : s.spaces === 1 ? "1 space" : typeof s.spaces === "number" ? `up to ${s.spaces} spaces` : `up to ${words(s.spaces)} spaces`;
  const who = s.chooser === "opponent" ? " (your opponent picks where)" : s.chooser === "random" ? " (at random)" : "";
  const swap = s.swap ? ", or change places with another card of its controller" : "";
  return `${s.optional ? "you may " : ""}move ${target} ${far}${isGrid(snap) || s.spaces === undefined ? "" : " along the lanes"}${swap}${who}`;
}

type Matching = Extract<Condition, { type: "matching" }>;

export function MatchingFields({ value, snap, subjects, disabled, onChange }: { value: Matching; snap: SetupSnapshot; subjects: Option[]; disabled?: boolean; onChange: (c: Condition) => void }) {
  return (
    <>
      <CardFilterEditor value={value.filter} snap={snap} disabled={disabled} subjects={subjects} onChange={(filter) => onChange({ ...value, filter })} />
      <div className="row wrap">
        <Pick label="Compare" value={value.comparison ?? "atLeast"} options={COMPARISON_OPTIONS} disabled={disabled} onChange={(c) => onChange({ ...value, comparison: c as Comparison })} />
        <Num label="Cards" value={value.count} min={0} max={1000} disabled={disabled} onChange={(n) => onChange({ ...value, count: Math.max(0, Math.round(n)) })} />
      </div>
    </>
  );
}
