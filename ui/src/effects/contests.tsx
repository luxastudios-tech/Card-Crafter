// Bidding and voting steps: words, defaults and editors.
import type { ReactNode } from "react";
import type { Owner, SetupSnapshot, Step } from "../api/types";
import { valueText, type DescribeContext } from "./describe";
import { ParamInput, Pick, resourceOptions, type Option, type ParamScope } from "./controls";
import { keyWords } from "./stepKinds";

type Bid = Extract<Step, { do: "bid" }>;
type Vote = Extract<Step, { do: "vote" }>;

/** Names the steps inside a bid or a vote can use for its players. */
export function contestRefs(s: Bid | Vote): Option[] {
  const name = keyWords(s.key);
  if (s.do === "vote") return [{ value: s.key, label: `Who voted for this (${name})` }];
  return [
    { value: s.key, label: `Who won the bid (${name})` },
    { value: `${s.key}_others`, label: `The other bidders (${name})` },
  ];
}

export const everyone = (who: Owner | undefined) => (who === "self" ? "you" : who === "opponent" ? "each opponent" : who === "ally" ? "each teammate" : who === "team" ? "each of your team" : "each player");

export function contestText(s: Bid | Vote, ctx: DescribeContext, refs: Record<string, string>, steps: (s: Step[], refs: Record<string, string>) => string): string {
  const who = everyone(s.who);
  const verb = (v: string) => (who === "you" ? v : `${v}s`);
  if (s.do === "vote") {
    const inside = { ...refs, [s.key]: "each player who voted for it" };
    const options = s.options.map((o) => `"${o.label}": ${o.steps.length ? steps(o.steps, inside) : "nothing"}`);
    const tie = s.tie === "controller" ? " (you break ties)" : s.tie === "nobody" ? " (a tie does nothing)" : "";
    return `${who} ${verb("vote")}${s.secret ? " in secret" : ""}, and the option with most votes happens${tie}: ${options.join("; or ")}`;
  }
  const inside = { ...refs, [s.key]: "the winner", [`${s.key}_others`]: "each other bidder" };
  const resource = ctx.snap.resources.find((r) => r.id === s.resource)?.name ?? "a resource";
  const least = s.min === undefined || s.min === 1 ? "" : ` (at least ${valueText(s.min, ctx, refs)})`;
  const tie = !s.secret || !s.tie || s.tie === "random" ? "" : s.tie === "controller" ? ", you win ties" : ", a tie wins nothing";
  const how = `${who} ${verb("bid")} ${resource}${s.secret ? " in secret" : ", going up until everyone else passes"}${least}, ${s.allPay ? "everyone pays their bid" : "the winner pays their bid"}${tie}`;
  const then = s.then.length ? `; when someone wins, ${steps(s.then, inside)}` : "";
  const no = s.else?.length ? `; if nobody wins, ${steps(s.else, inside)}` : "";
  return how + then + no;
}

export const defaultBid = (snap: SetupSnapshot, key: string): Bid => ({ do: "bid", key, resource: snap.resources[0]?.id ?? "", secret: true, then: [] });
export const defaultVote = (key: string): Vote => ({
  do: "vote",
  key,
  options: [
    { label: "Option 1", steps: [] },
    { label: "Option 2", steps: [] },
  ],
});

const WHO: Option[] = [
  { value: "any", label: "Every player" },
  { value: "opponent", label: "Only opponents" },
];
export const whoOptions = (snap: SetupSnapshot, value?: string): Option[] =>
  snap.rules.teams || value === "ally" || value === "team" ? [...WHO, { value: "ally", label: "Only your teammates" }, { value: "team", label: "Your whole team" }] : WHO;

export interface StepFormProps {
  scope: ParamScope;
  disabled?: boolean;
  inner: (steps: Step[], onChange: (s: Step[]) => void) => ReactNode;
}

export function Prompt({ value, placeholder, disabled, onChange }: { value?: string; placeholder: string; disabled?: boolean; onChange: (v: string | undefined) => void }) {
  return (
    <label>
      Question (optional)
      <input value={value ?? ""} maxLength={200} disabled={disabled} placeholder={placeholder} onChange={(e) => onChange(e.target.value || undefined)} />
    </label>
  );
}

export function BidStep({ step, onChange, scope, disabled, inner }: StepFormProps & { step: Bid; onChange: (s: Step) => void }) {
  return (
    <>
      <div className="row wrap">
        <Pick label="Bid with" value={step.resource} options={resourceOptions(scope.snap)} disabled={disabled} onChange={(resource) => onChange({ ...step, resource })} />
        <Pick label="Who bids" value={step.who ?? "any"} options={whoOptions(scope.snap, step.who)} disabled={disabled} onChange={(w) => onChange({ ...step, who: w === "any" ? undefined : (w as Owner) })} />
        <Pick
          label="How"
          value={step.secret ? "secret" : "open"}
          options={[
            { value: "secret", label: "One secret bid each" },
            { value: "open", label: "Raise or pass in turn" },
          ]}
          disabled={disabled}
          onChange={(h) => onChange({ ...step, secret: h === "secret" || undefined, tie: h === "secret" ? step.tie : undefined })}
        />
        <ParamInput param={{ key: "min", label: "Smallest bid", kind: "integer", required: true, default: 1, min: 1, max: 1000, description: "" }} value={step.min ?? 1} scope={scope} disabled={disabled} onChange={(v) => onChange({ ...step, min: v === 1 || v === undefined ? undefined : v })} />
        <Pick
          label="Who pays"
          value={step.allPay ? "all" : "winner"}
          options={[
            { value: "winner", label: "Only the winner" },
            { value: "all", label: "Everyone who bid" },
          ]}
          disabled={disabled}
          onChange={(p) => onChange({ ...step, allPay: p === "all" || undefined })}
        />
        {step.secret && (
          <Pick
            label="A tie"
            value={step.tie ?? "random"}
            options={[
              { value: "random", label: "One of them wins at random" },
              { value: "controller", label: "You win, or the next player after you" },
              { value: "nobody", label: "Nobody wins" },
            ]}
            disabled={disabled}
            onChange={(t) => onChange({ ...step, tie: t === "random" ? undefined : (t as "controller" | "nobody") })}
          />
        )}
      </div>
      <Prompt value={step.prompt} placeholder="How much do you bid?" disabled={disabled} onChange={(prompt) => onChange({ ...step, prompt })} />
      <p className="muted small">Players can always choose not to bid. The steps inside can use the winner, the other bidders and the winning bid (From: A result).</p>
      <div className="step-branch">
        <strong className="small">When someone wins</strong>
        {inner(step.then, (then) => onChange({ ...step, then }))}
      </div>
      <div className="step-branch">
        <strong className="small">When nobody does</strong>
        {inner(step.else ?? [], (e) => onChange({ ...step, else: e.length ? e : undefined }))}
      </div>
    </>
  );
}

export function VoteStep({ step, onChange, scope, disabled, inner }: StepFormProps & { step: Vote; onChange: (s: Step) => void }) {
  const setOption = (i: number, patch: Partial<Vote["options"][number]>) => onChange({ ...step, options: step.options.map((o, j) => (j === i ? { ...o, ...patch } : o)) });
  return (
    <>
      <div className="row wrap">
        <Pick label="Who votes" value={step.who ?? "any"} options={whoOptions(scope.snap, step.who)} disabled={disabled} onChange={(w) => onChange({ ...step, who: w === "any" ? undefined : (w as Owner) })} />
        <Pick
          label="How"
          value={step.secret ? "secret" : "open"}
          options={[
            { value: "open", label: "In turn, for all to see" },
            { value: "secret", label: "In secret, shown together" },
          ]}
          disabled={disabled}
          onChange={(h) => onChange({ ...step, secret: h === "secret" || undefined })}
        />
        <Pick
          label="A tie"
          value={step.tie ?? "random"}
          options={[
            { value: "random", label: "One of them at random" },
            { value: "controller", label: "You decide" },
            { value: "nobody", label: "Nothing happens" },
          ]}
          disabled={disabled}
          onChange={(t) => onChange({ ...step, tie: t === "random" ? undefined : (t as "controller" | "nobody") })}
        />
      </div>
      <Prompt value={step.prompt} placeholder="Vote for one" disabled={disabled} onChange={(prompt) => onChange({ ...step, prompt })} />
      {step.options.map((o, i) => (
        <div key={i} className="step-branch">
          <div className="row wrap">
            <label>
              Option {i + 1}
              <input value={o.label} maxLength={60} disabled={disabled} aria-label={`Option ${i + 1} label`} onChange={(e) => setOption(i, { label: e.target.value })} />
            </label>
            <button type="button" className="icon minus" aria-label={`Remove option ${i + 1}`} title={`Remove option ${i + 1}`} disabled={disabled || step.options.length <= 2} onClick={() => onChange({ ...step, options: step.options.filter((_, j) => j !== i) })}>
              −
            </button>
          </div>
          {inner(o.steps, (steps) => setOption(i, { steps }))}
        </div>
      ))}
      <div>
        <button type="button" disabled={disabled || step.options.length >= 6} onClick={() => onChange({ ...step, options: [...step.options, { label: `Option ${step.options.length + 1}`, steps: [] }] })}>
          Add option
        </button>
      </div>
    </>
  );
}
