// The "everyone picks in secret" step: words, defaults and editor.
import type { Owner, SecretKind, SetupSnapshot, Step, StepOption } from "../api/types";
import { CardFilterEditor, Num, Pick, type Option } from "./controls";
import { everyone, Prompt, whoOptions, type StepFormProps } from "./contests";
import { keyWords } from "./stepKinds";

type SecretPick = Extract<Step, { do: "secretPick" }>;

/** Furthest apart the smallest and largest number may be. */
const MAX_RANGE = 50;

/** What the steps around a pick can name: players, and cards. */
export interface PickRefs {
  players: Option[];
  cards: Option[];
}

/** Names for the steps after the picks are shown (`then`). */
export function secretRefs(s: SecretPick): PickRefs {
  const name = keyWords(s.key);
  if (s.pick.kind === "card") return { players: [], cards: [{ value: s.key, label: `The picked cards (${name})` }] };
  if (s.pick.kind === "option") return { players: [], cards: [] };
  return {
    players: [
      { value: s.key, label: `Who picked the ${s.pick.lowest ? "lowest" : "highest"} (${name})` },
      { value: `${s.key}_others`, label: `The others who picked (${name})` },
    ],
    cards: [],
  };
}

/** Names for the steps done once for every pick, where "each" is the player or their card. */
export function eachPickRefs(s: SecretPick): PickRefs {
  const all = secretRefs(s);
  return s.pick.kind === "card" ? { ...all, cards: [{ value: "each", label: "The card they picked" }, ...all.cards] } : { ...all, players: [{ value: "each", label: "The player who picked it" }, ...all.players] };
}

export function secretPickText(s: SecretPick, refs: Record<string, string>, cardWords: string, steps: (s: Step[], refs: Record<string, string>) => string): string {
  const who = everyone(s.who);
  const verb = who === "you" ? "pick" : "picks";
  const pick = s.pick;
  const after = { ...refs };
  if (pick.kind === "card") after[s.key] = "the picked cards";
  if (pick.kind === "number") {
    after[s.key] = `whoever picked the ${pick.lowest ? "lowest" : "highest"}`;
    after[`${s.key}_others`] = "each other player who picked";
  }
  const then = s.then?.length ? `; then ${steps(s.then, after)}` : "";
  const each = { ...after, each: pick.kind === "card" ? "that card" : "that player" };
  if (pick.kind === "option") {
    const options = pick.options.map((o) => `"${o.label}": ${o.steps.length ? steps(o.steps, each) : "nothing"}`);
    return `${who} secretly ${verb} one, all are shown together, and each pick happens: ${options.join("; or ")}${then}`;
  }
  const what = pick.kind === "number" ? `a number from ${pick.min} to ${pick.max}` : `${pick.optional ? "up to one" : "one"} of their own cards${cardWords ? ` (${cardWords})` : ""}`;
  const own = s.each?.length ? `; for each pick, ${steps(s.each, each)}` : "";
  return `${who} secretly ${verb} ${what}, and all picks are shown together${own}${then}`;
}

const defaultPick = (kind: SecretKind["kind"]): SecretKind =>
  kind === "number"
    ? { kind, min: 0, max: 5 }
    : kind === "card"
      ? { kind }
      : {
          kind,
          options: [
            { label: "Option 1", steps: [] },
            { label: "Option 2", steps: [] },
          ],
        };

export const defaultSecretPick = (key: string): SecretPick => ({ do: "secretPick", key, pick: defaultPick("option") });

export function SecretPickStep({ step, onChange, snap, disabled, inner, after }: Omit<StepFormProps, "scope"> & { step: SecretPick; onChange: (s: Step) => void; snap: SetupSnapshot; after: StepFormProps["inner"] }) {
  const pick = step.pick;
  const setPick = (patch: Partial<SecretKind>) => {
    const next = { ...pick, ...patch } as SecretKind;
    if (next.kind === "number" && !next.lowest) delete next.lowest;
    if (next.kind === "card") {
      if (!next.optional) delete next.optional;
      if (next.filter && Object.keys(next.filter).length === 0) delete next.filter;
    }
    onChange({ ...step, pick: next });
  };
  const setOption = (i: number, patch: Partial<StepOption>) => pick.kind === "option" && setPick({ options: pick.options.map((o, j) => (j === i ? { ...o, ...patch } : o)) });
  return (
    <>
      <div className="row wrap">
        <Pick label="Who picks" value={step.who ?? "any"} options={whoOptions(snap, step.who)} disabled={disabled} onChange={(w) => onChange({ ...step, who: w === "any" ? undefined : (w as Owner) })} />
        <Pick
          label="What they pick"
          value={pick.kind}
          options={[
            { value: "option", label: "One of a few options" },
            { value: "number", label: "A number" },
            { value: "card", label: "One of their own cards" },
          ]}
          disabled={disabled}
          onChange={(k) => {
            const { each: _, ...rest } = step;
            onChange({ ...rest, pick: defaultPick(k as SecretKind["kind"]) });
          }}
        />
        {pick.kind === "number" && (
          <>
            <Num label="Smallest" value={pick.min} disabled={disabled} onChange={(n) => setPick({ min: Math.round(n), max: Math.min(Math.max(pick.max, Math.round(n)), Math.round(n) + MAX_RANGE) })} />
            <Num label="Largest" value={pick.max} disabled={disabled} onChange={(n) => setPick({ max: Math.round(n), min: Math.max(Math.min(pick.min, Math.round(n)), Math.round(n) - MAX_RANGE) })} />
            <Pick
              label="Who wins"
              value={pick.lowest ? "lowest" : "highest"}
              options={[
                { value: "highest", label: "The highest number" },
                { value: "lowest", label: "The lowest number" },
              ]}
              disabled={disabled}
              onChange={(v) => setPick({ lowest: v === "lowest" || undefined })}
            />
          </>
        )}
        {pick.kind === "card" && (
          <label className="check">
            <input type="checkbox" checked={!!pick.optional} disabled={disabled} onChange={(e) => setPick({ optional: e.target.checked || undefined })} />
            They may pick no card
          </label>
        )}
      </div>
      <Prompt value={step.prompt} placeholder={pick.kind === "number" ? "Pick a number in secret" : pick.kind === "card" ? "Pick a card in secret" : "Pick one in secret"} disabled={disabled} onChange={(prompt) => onChange({ ...step, prompt })} />
      <p className="muted small">
        Nobody sees the others&apos; picks until everyone has picked.{" "}
        {pick.kind === "option"
          ? "The steps of an option happen once for every player who picked it. The result is how many different options were picked: 1 means everyone picked the same."
          : pick.kind === "number"
            ? "For each pick, the result (From: A result) is that player's number; afterwards it is all numbers added up. Players who tie all win."
            : "Players with no card that fits are not asked. The result is how many cards were picked."}
      </p>
      {pick.kind === "card" && <CardFilterEditor value={pick.filter ?? {}} snap={snap} disabled={disabled} own onChange={(filter) => setPick({ filter })} />}
      {pick.kind === "option" ? (
        <>
          {pick.options.map((o, i) => (
            <div key={i} className="step-branch">
              <div className="row wrap">
                <label>
                  Option {i + 1}
                  <input value={o.label} maxLength={60} disabled={disabled} aria-label={`Option ${i + 1} label`} onChange={(e) => setOption(i, { label: e.target.value })} />
                </label>
                <button type="button" className="icon minus" aria-label={`Remove option ${i + 1}`} title={`Remove option ${i + 1}`} disabled={disabled || pick.options.length <= 2} onClick={() => setPick({ options: pick.options.filter((_, j) => j !== i) })}>
                  −
                </button>
              </div>
              {inner(o.steps, (steps) => setOption(i, { steps }))}
            </div>
          ))}
          <div>
            <button type="button" disabled={disabled || pick.options.length >= 6} onClick={() => setPick({ options: [...pick.options, { label: `Option ${pick.options.length + 1}`, steps: [] }] })}>
              Add option
            </button>
          </div>
        </>
      ) : (
        <div className="step-branch">
          <strong className="small">{pick.kind === "card" ? "For each card picked" : "For each player who picked"}</strong>
          {inner(step.each ?? [], (each) => onChange({ ...step, each: each.length ? each : undefined }))}
        </div>
      )}
      <div className="step-branch">
        <strong className="small">Afterwards, once</strong>
        {after(step.then ?? [], (then) => onChange({ ...step, then: then.length ? then : undefined }))}
      </div>
    </>
  );
}
