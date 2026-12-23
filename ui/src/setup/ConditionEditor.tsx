// Visual builder for conditions: summoning requirements and the "If" block
// of abilities share it.
import type { CardFilter, Comparison, Condition, Owner, SetupSnapshot } from "../api/types";
import { NumberInput } from "./controls";
import {
  CardFilterEditor,
  COMPARISON_OPTIONS,
  EffectPicker,
  effectProblem,
  elementOptions,
  poolOptions,
  keywordOptions,
  numberFieldOptions,
  ownerOptions,
  ParamForm,
  phaseOptions,
  Pick,
  zoneOptions,
  type Option,
  type ParamScope,
} from "../effects/controls";
import { hasBoard, MatchingFields } from "../effects/board";
import { useEffectLibrary } from "../effects/library";
import { defaultStateCondition, hasStates, StateConditionFields } from "../effects/states";
import { nameOptions, useAbilityNames } from "../effects/names";

type CondType = Condition["type"];

const TYPE_LABELS: Record<CondType, string> = {
  all: "All of these",
  any: "Any of these",
  not: "Not",
  resourceCost: "Pay a resource",
  resourceAtLeast: "Have at least an amount of a resource",
  cardCount: "Count cards in a zone",
  valueCompare: "Compare a card's value",
  hasKeyword: "A card has a keyword",
  hasTag: "A card has a tag or subtype",
  hasElement: "A card has an element",
  inZone: "A card is in a zone",
  turnOf: "Whose turn it is",
  phaseIs: "The current phase",
  cardState: "A card is tapped or face down",
  counters: "Counters on a card",
  poolAtLeast: "Have at least an amount in an element pool",
  elementRelation: "Element interaction",
  matching: "Count cards that match",
  placeOn: "Place on a card (evolution)",
  materials: "Give up cards as materials",
  result: "A result (dice, table, repeat)",
  remembers: "This card remembers something",
  matchesMemory: "A card matches what this card remembers",
  matchState: "A match state (weather, threat)",
  custom: "Custom (described, optionally checked by an effect)",
};

/** Which condition types each place offers. */
const MODE_TYPES: Record<"requirement" | "ability" | "match", CondType[]> = {
  /** Game rules checked for each player (win conditions): no card, nothing paid. */
  match: ["all", "any", "not", "resourceAtLeast", "cardCount", "turnOf", "phaseIs", "poolAtLeast", "custom"],
  requirement: ["all", "any", "not", "resourceCost", "resourceAtLeast", "cardCount", "valueCompare", "hasKeyword", "hasElement", "turnOf", "phaseIs", "poolAtLeast", "placeOn", "materials", "custom"],
  ability: ["all", "any", "not", "resourceAtLeast", "cardCount", "valueCompare", "hasKeyword", "hasTag", "hasElement", "inZone", "cardState", "counters", "turnOf", "phaseIs", "poolAtLeast", "elementRelation", "custom"],
};

export function defaultCondition(type: CondType, snap: SetupSnapshot): Condition {
  const resourceId = snap.resources[0]?.id ?? "";
  const zone = snap.rules.zones.find((z) => z.role === "play")?.id ?? snap.rules.zones[0]?.id ?? "";
  const field = numberFieldOptions(snap)[0]?.value ?? "";
  switch (type) {
    case "all":
    case "any":
      return { type, conditions: [] };
    case "not":
      return { type, condition: { type: "resourceAtLeast", resourceId, amount: 1 } };
    case "resourceCost":
      return { type, resourceId, amount: null };
    case "resourceAtLeast":
      return { type, resourceId, amount: 1 };
    case "cardCount":
      return { type, zone, owner: "self", cardTypeId: null, elementId: null, comparison: "atLeast", count: 1 };
    case "valueCompare":
      return { type, field, comparison: "atLeast", value: 1 };
    case "hasKeyword":
      return { type, keywordId: snap.keywords[0]?.id ?? "" };
    case "hasTag":
      return { type, subject: "trigger", tag: "" };
    case "hasElement":
      return { type, elementId: snap.elements[0]?.id ?? "" };
    case "inZone":
      return { type, zone };
    case "turnOf":
      return { type, owner: "self" };
    case "phaseIs":
      return { type, phase: snap.rules.phases[0]?.id ?? "" };
    case "cardState":
      return { type, state: "tapped" };
    case "counters":
      return { type, name: "counter", comparison: "atLeast", count: 1 };
    case "poolAtLeast":
      return { type, elementId: snap.elements[0]?.id ?? "", amount: 1 };
    case "elementRelation":
      return { type, label: "" };
    case "matching":
      return { type, filter: { owner: "opponent" }, count: 1 };
    case "placeOn":
      return { type, filter: { zone } };
    case "materials":
      return { type, filter: { zone }, count: 2 };
    case "result":
      return { type, key: "", comparison: "atLeast", value: 4 };
    case "remembers":
      return { type, key: "" };
    case "matchesMemory":
      return { type, key: "" };
    case "matchState":
      return defaultStateCondition(snap);
    case "custom":
      return { type, description: "", effectId: null };
  }
}

const THIS: Option[] = [{ value: "this", label: "This card" }];

/** Point a new condition at a card this editor offers: "a card has a tag"
 * starts on the triggering card, which a summoning requirement has none of,
 * so there it checks this card instead (it would never be true otherwise). */
function withSubject(c: Condition, subjects: Option[]): Condition {
  if (!("subject" in c) || typeof c.subject !== "string") return c;
  if (subjects.some((o) => o.value === c.subject)) return c;
  return { ...c, subject: subjects[0]?.value ?? "this" } as Condition;
}

export function ConditionEditor({
  value,
  onChange,
  onRemove,
  snap,
  disabled,
  depth = 0,
  mode = "requirement",
  subjects = THIS,
}: {
  value: Condition;
  onChange: (c: Condition) => void;
  onRemove?: () => void;
  snap: SetupSnapshot;
  disabled?: boolean;
  depth?: number;
  mode?: "requirement" | "ability" | "match";
  /** Cards a condition can be about ("this", "that card", target groups). */
  subjects?: Option[];
}) {
  const lib = useEffectLibrary();
  const names = useAbilityNames();
  const child = (c: Condition, set: (n: Condition) => void, remove?: () => void, key?: number) => (
    <ConditionEditor key={key} value={c} snap={snap} disabled={disabled} depth={depth + 1} mode={mode} subjects={subjects} onChange={set} onRemove={remove} />
  );
  const resourceSelect = (id: string, set: (id: string) => void) => (
    <Pick label="Resource" value={id} options={snap.resources.map((r) => ({ value: r.id, label: r.name }))} disabled={disabled} onChange={set} />
  );
  const subjectSelect = (s: string | undefined, set: (s: string) => void, label = "Card") =>
    subjects.length > 1 ? <Pick label={label} value={s ?? "this"} options={subjects} disabled={disabled} onChange={set} /> : null;
  const scope: ParamScope = { snap, cardRefs: subjects, cards: [] };

  let body = null;
  switch (value.type) {
    case "all":
    case "any":
      body = (
        <div className="stack condition-children">
          {value.conditions.length === 0 && <p className="muted small">Add at least one condition.</p>}
          {value.conditions.map((c, i) =>
            child(
              c,
              (n) => onChange({ ...value, conditions: value.conditions.map((x, j) => (j === i ? n : x)) }),
              () => onChange({ ...value, conditions: value.conditions.filter((_, j) => j !== i) }),
              i,
            ),
          )}
          {depth < 6 && (
            <div>
              <button type="button" disabled={disabled} onClick={() => onChange({ ...value, conditions: [...value.conditions, defaultCondition(mode === "requirement" ? "resourceCost" : "cardCount", snap)] })}>
                Add condition
              </button>
            </div>
          )}
        </div>
      );
      break;
    case "not":
      body = <div className="condition-children">{child(value.condition, (n) => onChange({ ...value, condition: n }))}</div>;
      break;
    case "resourceCost":
      body = (
        <div className="row wrap">
          {resourceSelect(value.resourceId, (resourceId) => onChange({ ...value, resourceId }))}
          <label>
            Amount
            <select value={value.amount === null ? "card" : "fixed"} onChange={(e) => onChange({ ...value, amount: e.target.value === "card" ? null : 1 })} disabled={disabled}>
              <option value="card">The card&apos;s own cost</option>
              <option value="fixed">A fixed amount</option>
            </select>
          </label>
          {value.amount !== null && <NumberInput label="Fixed amount" value={value.amount} min={0} disabled={disabled} onChange={(n) => onChange({ ...value, amount: n ?? 0 })} />}
        </div>
      );
      break;
    case "resourceAtLeast":
      body = (
        <div className="row wrap">
          {resourceSelect(value.resourceId, (resourceId) => onChange({ ...value, resourceId }))}
          <NumberInput label="At least" value={value.amount} disabled={disabled} onChange={(n) => onChange({ ...value, amount: n ?? 0 })} />
        </div>
      );
      break;
    case "cardCount":
      body = (
        <div className="row wrap">
          <label>
            Whose
            <select value={value.owner} onChange={(e) => onChange({ ...value, owner: e.target.value as Owner })} disabled={disabled}>
              <option value="self">Your</option>
              <option value="opponent">Opponent&apos;s</option>
              <option value="any">Anyone&apos;s</option>
            </select>
          </label>
          <Pick label="Zone" value={value.zone} options={zoneOptions(snap)} disabled={disabled} onChange={(zone) => onChange({ ...value, zone })} />
          <Pick label="Card type" value={value.cardTypeId ?? ""} empty="Any type" options={snap.cardTypes.map((t) => ({ value: t.id, label: t.name }))} disabled={disabled} onChange={(v) => onChange({ ...value, cardTypeId: v || null })} />
          <Pick label="Element" value={value.elementId ?? ""} empty="Any element" options={elementOptions(snap)} disabled={disabled} onChange={(v) => onChange({ ...value, elementId: v || null })} />
          <Pick label="With keyword" value={value.keywordId ?? ""} empty="Any keywords" options={keywordOptions(snap)} disabled={disabled} onChange={(v) => onChange({ ...value, keywordId: v || null })} />
          <Pick label="Compare" value={value.comparison} options={COMPARISON_OPTIONS} disabled={disabled} onChange={(c) => onChange({ ...value, comparison: c as Comparison })} />
          <NumberInput label="Cards" value={value.count} min={0} disabled={disabled} onChange={(n) => onChange({ ...value, count: Math.max(0, n ?? 0) })} />
        </div>
      );
      break;
    case "valueCompare":
      body = (
        <div className="row wrap">
          {subjectSelect(value.subject, (subject) => onChange({ ...value, subject }))}
          <Pick label="Value" value={value.field} options={numberFieldOptions(snap)} disabled={disabled} onChange={(field) => onChange({ ...value, field })} />
          <Pick label="Compare" value={value.comparison} options={COMPARISON_OPTIONS} disabled={disabled} onChange={(c) => onChange({ ...value, comparison: c as Comparison })} />
          <NumberInput label="Than" value={value.value} disabled={disabled} onChange={(n) => onChange({ ...value, value: n ?? 0 })} />
        </div>
      );
      break;
    case "hasKeyword":
      body = (
        <div className="row wrap">
          {subjectSelect(value.subject, (subject) => onChange({ ...value, subject }))}
          <Pick label="Keyword" value={value.keywordId} options={keywordOptions(snap)} disabled={disabled} onChange={(keywordId) => onChange({ ...value, keywordId })} />
        </div>
      );
      break;
    case "hasTag":
      body = (
        <div className="row wrap">
          {subjectSelect(value.subject, (subject) => onChange({ ...value, subject }))}
          <label>
            Tag
            <input value={value.tag} maxLength={40} disabled={disabled} placeholder="e.g. Treasure" onChange={(e) => onChange({ ...value, tag: e.target.value })} />
          </label>
        </div>
      );
      break;
    case "hasElement":
      body = (
        <div className="row wrap">
          {subjectSelect(value.subject, (subject) => onChange({ ...value, subject }))}
          <Pick label="Element" value={value.elementId} options={elementOptions(snap)} disabled={disabled} onChange={(elementId) => onChange({ ...value, elementId })} />
        </div>
      );
      break;
    case "inZone":
      body = (
        <div className="row wrap">
          {subjectSelect(value.subject, (subject) => onChange({ ...value, subject }))}
          <Pick label="Zone" value={value.zone} options={zoneOptions(snap)} disabled={disabled} onChange={(zone) => onChange({ ...value, zone })} />
        </div>
      );
      break;
    case "turnOf":
      body = <Pick label="Whose turn" value={value.owner} options={ownerOptions(snap, value.owner)} disabled={disabled} onChange={(o) => onChange({ ...value, owner: o as Owner })} />;
      break;
    case "cardState":
      body = (
        <div className="row wrap">
          {subjectSelect(value.subject, (subject) => onChange({ ...value, subject }))}
          <Pick
            label="Is"
            value={`${value.state}:${value.value === false ? "no" : "yes"}`}
            options={[
              { value: "tapped:yes", label: "Tapped" },
              { value: "tapped:no", label: "Untapped" },
              { value: "faceDown:yes", label: "Face down" },
              { value: "faceDown:no", label: "Face up" },
              { value: "flipped:yes", label: "Showing its back side" },
              { value: "flipped:no", label: "Showing its front" },
            ]}
            disabled={disabled}
            onChange={(v) => {
              const [state, yes] = v.split(":");
              onChange({ ...value, state: state as "tapped" | "faceDown" | "flipped", value: yes === "yes" ? undefined : false });
            }}
          />
        </div>
      );
      break;
    case "counters":
      body = (
        <div className="row wrap">
          {subjectSelect(value.subject, (subject) => onChange({ ...value, subject }))}
          <label>
            Counter name
            <input className="narrow" value={value.name} maxLength={40} disabled={disabled} onChange={(e) => onChange({ ...value, name: e.target.value })} />
          </label>
          <Pick label="Compare" value={value.comparison} options={COMPARISON_OPTIONS} disabled={disabled} onChange={(c) => onChange({ ...value, comparison: c as Comparison })} />
          <NumberInput label="Count" value={value.count} min={0} disabled={disabled} onChange={(n) => onChange({ ...value, count: Math.max(0, n ?? 0) })} />
        </div>
      );
      break;
    case "result":
      body = (
        <div className="row wrap">
          <Pick label="Result" value={value.key} options={nameOptions(names.results)} disabled={disabled} onChange={(key) => onChange({ ...value, key })} />
          <Pick label="Compare" value={value.comparison} options={COMPARISON_OPTIONS} disabled={disabled} onChange={(c) => onChange({ ...value, comparison: c as Comparison })} />
          <NumberInput label="Than" value={value.value} disabled={disabled} onChange={(n) => onChange({ ...value, value: n ?? 0 })} />
        </div>
      );
      break;
    case "remembers":
      body = (
        <div className="row wrap">
          <Pick label="Remembered as" value={value.key} options={nameOptions(names.memory)} disabled={disabled} onChange={(key) => onChange({ ...value, key })} />
          <Pick
            label="Is"
            value={value.value === undefined ? "" : (value.comparison ?? "atLeast")}
            empty="Anything"
            options={COMPARISON_OPTIONS.map((o) => ({ ...o, label: `A number: ${o.label.toLowerCase()}` }))}
            disabled={disabled}
            onChange={(c) => onChange(c ? { type: "remembers", key: value.key, comparison: c as Comparison, value: value.value ?? 1 } : { type: "remembers", key: value.key })}
          />
          {value.value !== undefined && <NumberInput label="Than" value={value.value} disabled={disabled} onChange={(n) => onChange({ ...value, value: n ?? 0 })} />}
        </div>
      );
      break;
    case "matchesMemory":
      body = (
        <div className="row wrap">
          {subjectSelect(value.subject, (subject) => onChange({ ...value, subject }))}
          <Pick label="Matches what is remembered as" value={value.key} options={nameOptions(names.memory)} disabled={disabled} onChange={(key) => onChange({ ...value, key })} />
          <label className="check" title="For a remembered card: every copy of it matches, not only that one">
            <input type="checkbox" checked={!!value.sameName} disabled={disabled} onChange={(e) => onChange({ ...value, sameName: e.target.checked || undefined })} />
            Any copy of the remembered card
          </label>
        </div>
      );
      break;
    case "matchState":
      body = <StateConditionFields value={value} snap={snap} disabled={disabled} onChange={onChange} />;
      break;
    case "matching":
      body = <MatchingFields value={value} snap={snap} subjects={mode === "match" ? [] : subjects} disabled={disabled} onChange={onChange} />;
      break;
    case "phaseIs":
      body = <Pick label="Phase" value={value.phase} options={phaseOptions(snap)} disabled={disabled} onChange={(phase) => onChange({ ...value, phase })} />;
      break;
    case "poolAtLeast":
      body = (
        <div className="row wrap">
          <Pick label="Pool" value={value.elementId} options={poolOptions(snap)} disabled={disabled} onChange={(elementId) => onChange({ ...value, elementId })} />
          <NumberInput label="At least" value={value.amount} min={0} disabled={disabled} onChange={(n) => onChange({ ...value, amount: n ?? 0 })} />
        </div>
      );
      break;
    case "elementRelation": {
      const labels = [...new Set(snap.elements.flatMap((e) => Object.values(e.data.relations ?? {})))];
      body = (
        <div className="row wrap">
          {subjectSelect(value.from, (from) => onChange({ ...value, from }), "From card")}
          {subjectSelect(value.to, (to) => onChange({ ...value, to }), "Against card")}
          <label>
            Interaction label
            <input value={value.label} list="element-relation-labels" maxLength={24} disabled={disabled} onChange={(e) => onChange({ ...value, label: e.target.value })} placeholder="e.g. strong" />
            <datalist id="element-relation-labels">
              {labels.map((l) => (
                <option key={l} value={l} />
              ))}
            </datalist>
          </label>
          <label className="check">
            <input type="checkbox" checked={!!value.firstElementOnly} disabled={disabled} onChange={(e) => onChange({ ...value, firstElementOnly: e.target.checked || undefined })} />
            Only the first element of each card
          </label>
        </div>
      );
      break;
    }
    case "placeOn":
      body = (
        <>
          <p className="muted small">The card is played on top of a card matching this; that card goes under it and moves with it.</p>
          <CardFilterEditor value={value.filter} snap={snap} disabled={disabled} allowSelf={false} onChange={(filter: CardFilter) => onChange({ ...value, filter })} />
        </>
      );
      break;
    case "materials":
      body = (
        <>
          <p className="muted small">To play the card, its player gives up cards they control that match this (tribute, fusion and similar). They pick which; the match picks the first matching ones when they don't.</p>
          <div className="row wrap">
            <NumberInput label="How many" value={value.count} min={1} max={20} disabled={disabled} onChange={(v) => onChange({ ...value, count: v ?? 1 })} />
            <label>
              They go to
              <select value={value.to ?? ""} disabled={disabled} onChange={(e) => onChange({ ...value, to: e.target.value || undefined })}>
                <option value="">the discard zone</option>
                {snap.rules.zones.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <CardFilterEditor value={value.filter} snap={snap} disabled={disabled} allowSelf={false} onChange={(filter: CardFilter) => onChange({ ...value, filter })} />
        </>
      );
      break;
    case "custom": {
      const conditions = lib.effects.filter((e) => e.kind === "condition");
      const effect = conditions.find((e) => e.id === value.effectId);
      const problem = effectProblem(value.effectId, lib.effects, "condition", lib.loading);
      body = (
        <>
          <label>
            Description
            <input value={value.description} maxLength={200} disabled={disabled} onChange={(e) => onChange({ ...value, description: e.target.value })} placeholder="e.g. Discard a card from your hand" />
          </label>
          <EffectPicker
            label="Checked by"
            value={value.effectId ?? ""}
            empty="Nothing (only described)"
            effects={conditions}
            disabled={disabled}
            onChange={(id) => onChange({ ...value, effectId: id || null, params: undefined })}
          />
          {effect && <ParamForm effect={effect} params={value.params ?? {}} scope={scope} disabled={disabled} onChange={(params) => onChange({ ...value, params: Object.keys(params).length ? params : undefined })} />}
          {problem && <p className="notice notice-warning small">{problem}</p>}
          {!value.effectId && <p className="muted small">Without an effect, the condition is shown but not checked; the match log says so.</p>}
          {!lib.loading && conditions.length === 0 && !value.effectId && <p className="muted small">No condition effects are installed. Lua effects with &quot;kind&quot;: &quot;condition&quot; appear here after Reload on the Effects screen.</p>}
        </>
      );
      break;
    }
  }

  // Results and memories are offered once the ability has some.
  const extra: CondType[] = mode === "ability" ? [...(names.results.length ? (["result"] as const) : []), ...(names.memory.length ? (["remembers", "matchesMemory"] as const) : [])] : [];
  // Match states are offered once the game has some.
  const offered = [...MODE_TYPES[mode], ...extra, ...(hasBoard(snap) && mode !== "requirement" ? (["matching"] as const) : []), ...(hasStates(snap) ? (["matchState"] as const) : [])];
  const startCondition = (t: CondType): Condition => {
    const c = withSubject(defaultCondition(t, snap), subjects);
    if (c.type === "result") return { ...c, key: names.results[0] ?? "" };
    if (c.type === "remembers" || c.type === "matchesMemory") return { ...c, key: names.memory[0] ?? "" };
    return c;
  };
  const known = offered.includes(value.type);

  return (
    <div className="condition" data-depth={depth}>
      <div className="row wrap">
        <label>
          Condition
          <select value={value.type} disabled={disabled} onChange={(e) => onChange(startCondition(e.target.value as CondType))}>
            {!known && <option value={value.type}>{TYPE_LABELS[value.type] ?? value.type} (not used here)</option>}
            {offered.map((t) => (
              <option key={t} value={t}>
                {TYPE_LABELS[t]}
              </option>
            ))}
          </select>
        </label>
        {onRemove && (
          <button type="button" className="icon minus" aria-label="Remove condition" title="Remove condition" onClick={onRemove} disabled={disabled}>
            −
          </button>
        )}
      </div>
      {body}
    </div>
  );
}
