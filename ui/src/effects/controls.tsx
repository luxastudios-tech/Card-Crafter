// Small pickers shared by the condition editor and the ability editor.
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, onCardsChanged } from "../api/client";
import type { Card, CardFilter, Comparison, Duration, KeywordParam, LibraryEffect, LibraryParam, Owner, SetupSnapshot } from "../api/types";
import { ALL_ELEMENTS, ANY_ELEMENT, colorlessName } from "../api/types";
import { SOURCE_LABELS } from "./library";
import { BoardFilterFields } from "./board";
import { MemoryTestPick, nameOptions, useAbilityNames } from "./names";

export interface Option {
  value: string;
  label: string;
}

export function Pick({
  label,
  value,
  options,
  onChange,
  disabled,
  empty,
  missing = "missing",
}: {
  label: string;
  value: string | null | undefined;
  options: Option[];
  onChange: (v: string) => void;
  disabled?: boolean;
  /** Label of an empty choice; without it there is none. */
  empty?: string;
  missing?: string;
}) {
  const v = value ?? "";
  const known = options.some((o) => o.value === v) || (empty !== undefined && v === "");
  return (
    <label>
      {label}
      <select value={v} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
        {!known && <option value={v}>{v ? `${v} (${missing})` : "Choose…"}</option>}
        {empty !== undefined && <option value="">{empty}</option>}
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
    </label>
  );
}

const items = (list: { id: string; name: string }[]): Option[] => list.map((x) => ({ value: x.id, label: x.name }));

export const zoneOptions = (snap: SetupSnapshot): Option[] => snap.rules.zones.map((z) => ({ value: z.id, label: z.name }));
export const phaseOptions = (snap: SetupSnapshot): Option[] => snap.rules.phases.map((p) => ({ value: p.id, label: p.name }));
export const resourceOptions = (snap: SetupSnapshot) => items(snap.resources);
export const elementOptions = (snap: SetupSnapshot, any = false): Option[] => [...(any ? [{ value: ANY_ELEMENT, label: "Any element" }] : []), ...items(snap.elements)];
/** The player's pools: one per element, then the colorless pool. */
export const poolOptions = (snap: SetupSnapshot): Option[] => [...items(snap.elements), { value: ANY_ELEMENT, label: `${colorlessName(snap)} (no element)` }];
export const keywordOptions = (snap: SetupSnapshot) => items(snap.keywords);
export const cardTypeOptions = (snap: SetupSnapshot) => items(snap.cardTypes);

/** Number fields of every card type (fields are matched by key across types). */
export function numberFieldOptions(snap: SetupSnapshot, kinds: string[] = ["number"]): Option[] {
  const out: Option[] = [];
  for (const t of snap.cardTypes)
    for (const f of t.data.fields)
      if (kinds.includes(f.kind) && !out.some((o) => o.value === f.id)) out.push({ value: f.id, label: `${f.label} (${f.id})` });
  return out;
}

/** Field kinds abilities can compare and read as a number: numbers, and costs (their total). */
export const COMPARABLE_KINDS = ["number", "cost", "elementCost"];

/** Whose cards, turns or players: with teammates in games that have teams (or where one is already chosen). */
export function ownerOptions(snap: SetupSnapshot, value?: string, players = false): Option[] {
  const words = players ? { self: "You", opponent: "Your opponent", any: "Any player", ally: "A teammate", team: "You or a teammate" } : { self: "Yours", opponent: "Opponent's", any: "Anyone's", ally: "A teammate's", team: "Your team's" };
  const teams = !!snap.rules.teams || value === "ally" || value === "team";
  return (Object.keys(words) as (keyof typeof words)[]).filter((k) => teams || (k !== "ally" && k !== "team")).map((k) => ({ value: k, label: words[k] }));
}

export const COMPARISON_OPTIONS: Option[] = [
  { value: "atLeast", label: "At least" },
  { value: "atMost", label: "At most" },
  { value: "exactly", label: "Exactly" },
];

export function Num({ label, value, onChange, min, max, disabled, step }: { label: string; value: number | null | undefined; onChange: (v: number) => void; min?: number; max?: number; disabled?: boolean; step?: number }) {
  return (
    <label>
      {label}
      <input
        type="number"
        className="narrow"
        value={value ?? ""}
        min={min}
        max={max}
        step={step ?? 1}
        disabled={disabled}
        onChange={(e) => {
          if (e.target.value === "") return;
          const n = Number(e.target.value);
          if (!Number.isNaN(n)) onChange(n);
        }}
      />
    </label>
  );
}

const THIS_CARD: Option[] = [{ value: "this", label: "This card" }];

/** Which cards: zone, owner, type, element, keyword, value and more. */
export function CardFilterEditor({ value, onChange, snap, disabled, allowSelf = true, own = false, subjects }: { value: CardFilter; onChange: (f: CardFilter) => void; snap: SetupSnapshot; disabled?: boolean; allowSelf?: boolean; /** The cards are always the picking player's own, from their hand unless a zone is picked. */ own?: boolean; /** Cards that "where on the board" can compare with. */ subjects?: Option[] }) {
  const set = (patch: Partial<CardFilter>) => {
    const next: CardFilter = { ...value, ...patch };
    for (const k of Object.keys(next) as (keyof CardFilter)[]) if (next[k] === "" || next[k] === undefined || (k === "excludeSelf" && next[k] === false)) delete next[k];
    onChange(next);
  };
  const fields = numberFieldOptions(snap, COMPARABLE_KINDS);
  const cards = useCardOptions();
  const inState = useAbilityNames().state;
  return (
    <div className="row wrap">
      <Pick label="Card" value={value.cardId ?? ""} empty="Any card" options={cards} disabled={disabled} onChange={(cardId) => set({ cardId })} />
      <Pick label="Zone" value={value.zone ?? ""} empty={own ? "Their hand" : "Any play zone"} options={zoneOptions(snap)} disabled={disabled} onChange={(zone) => set({ zone })} />
      {!own && <Pick label="Whose" value={value.owner ?? "any"} options={ownerOptions(snap, value.owner)} disabled={disabled} onChange={(o) => set({ owner: o === "any" ? undefined : (o as Owner) })} />}
      <Pick label="Card type" value={value.cardTypeId ?? ""} empty="Any type" options={cardTypeOptions(snap)} disabled={disabled} onChange={(cardTypeId) => set({ cardTypeId })} />
      <Pick label="Element" value={value.elementId ?? ""} empty="Any element" options={elementOptions(snap)} disabled={disabled} onChange={(elementId) => set({ elementId })} />
      <Pick label="Keyword" value={value.keywordId ?? ""} empty="Any keyword" options={keywordOptions(snap)} disabled={disabled} onChange={(keywordId) => set({ keywordId })} />
      <Pick
        label="Value"
        value={value.field?.field ?? ""}
        empty="Any value"
        options={fields}
        disabled={disabled}
        onChange={(field) => set({ field: field ? { field, comparison: value.field?.comparison ?? "atLeast", value: value.field?.value ?? 1 } : undefined })}
      />
      {value.field && (
        <>
          <Pick label="Compare" value={value.field.comparison} options={COMPARISON_OPTIONS} disabled={disabled} onChange={(c) => set({ field: { ...value.field!, comparison: c as Comparison } })} />
          <Num label="Than" value={value.field.value} disabled={disabled} onChange={(n) => set({ field: { ...value.field!, value: n } })} />
        </>
      )}
      <label>
        Tag
        <input className="narrow" value={value.tag ?? ""} maxLength={40} disabled={disabled} placeholder="Any" onChange={(e) => set({ tag: e.target.value })} />
      </label>
      <Pick
        label="State"
        value={value.tapped === undefined ? "" : value.tapped ? "tapped" : "untapped"}
        empty="Tapped or not"
        options={[
          { value: "tapped", label: "Tapped" },
          { value: "untapped", label: "Untapped" },
        ]}
        disabled={disabled}
        onChange={(v) => set({ tapped: v === "" ? undefined : v === "tapped" })}
      />
      <Pick
        label="Face"
        value={value.faceDown === undefined ? "" : value.faceDown ? "down" : "up"}
        empty="Face up or down"
        options={[
          { value: "down", label: "Face down" },
          { value: "up", label: "Face up" },
        ]}
        disabled={disabled}
        onChange={(v) => set({ faceDown: v === "" ? undefined : v === "down" })}
      />
      <Pick
        label="Side"
        value={value.flipped === undefined ? "" : value.flipped ? "back" : "front"}
        empty="Either side"
        options={[
          { value: "front", label: "Front up" },
          { value: "back", label: "Back side up (flipped)" },
        ]}
        disabled={disabled}
        onChange={(v) => set({ flipped: v === "" ? undefined : v === "back" })}
      />
      <label>
        Only the top
        <input
          className="narrow"
          type="number"
          min={1}
          max={100}
          value={value.top ?? ""}
          disabled={disabled}
          placeholder="All"
          aria-label="Only the top cards of the zone"
          onChange={(e) => {
            const n = Math.trunc(Number(e.target.value));
            set({ top: e.target.value === "" || !n || n < 1 ? undefined : Math.min(n, 100) });
          }}
        />
      </label>
      <MemoryTestPick value={value.memory} disabled={disabled} onChange={(memory) => set({ memory })} />
      <BoardFilterFields value={value} snap={snap} disabled={disabled} subjects={subjects ?? (allowSelf && !inState ? THIS_CARD : [])} onChange={set} />
      {allowSelf && !inState && (
        <label className="check">
          <input type="checkbox" checked={!!value.excludeSelf} disabled={disabled} onChange={(e) => set({ excludeSelf: e.target.checked })} />
          Not this card
        </label>
      )}
    </div>
  );
}

export const DURATION_OPTIONS: Option[] = [
  { value: "permanent", label: "Permanently" },
  { value: "endOfTurn", label: "Until end of turn" },
  { value: "endOfPhase", label: "Until end of phase" },
  { value: "turns", label: "For a number of turns" },
  { value: "whileSourceInZone", label: "While this card stays where it is" },
];

export function DurationInput({ label, value, onChange, disabled }: { label: string; value: unknown; onChange: (d: Duration) => void; disabled?: boolean }) {
  const d = (value && typeof value === "object" ? value : { type: "permanent" }) as Duration;
  return (
    <span className="row wrap">
      <Pick label={label} value={d.type} options={DURATION_OPTIONS} disabled={disabled} onChange={(t) => onChange(t === "turns" ? { type: "turns", turns: 1 } : ({ type: t } as Duration))} />
      {d.type === "turns" && <Num label="Turns" value={d.turns} min={1} disabled={disabled} onChange={(turns) => onChange({ type: "turns", turns: Math.max(1, Math.round(turns)) })} />}
    </span>
  );
}

// One request at a time: every picker that asks while a fetch is running
// shares it, and later asks start a new one so new and renamed cards show up.
let cardsInFlight: Promise<Card[]> | null = null;
function fetchProjectCards(): Promise<Card[]> {
  if (cardsInFlight) return cardsInFlight;
  const p: Promise<Card[]> = Promise.resolve()
    .then(() => api.listCards({}))
    .then((list) => list ?? [])
    .catch(() => [] as Card[])
    .finally(() => {
      if (cardsInFlight === p) cardsInFlight = null;
    });
  cardsInFlight = p;
  return p;
}
// A request that started before a change may answer with the old list.
onCardsChanged(() => {
  cardsInFlight = null;
});

/**
 * The project's cards as they are now. Read on mount, again whenever a card is
 * saved, duplicated, deleted or imported anywhere in the app, when the window
 * regains focus, and on refresh().
 */
export function useProjectCards(): { cards: Card[]; refresh: () => void } {
  const [cards, setCards] = useState<Card[]>([]);
  const [tick, setTick] = useState(0);
  const refresh = useCallback(() => setTick((t) => t + 1), []);
  useEffect(() => {
    window.addEventListener("focus", refresh);
    const off = onCardsChanged(refresh);
    return () => {
      window.removeEventListener("focus", refresh);
      off();
    };
  }, [refresh]);
  useEffect(() => {
    let live = true;
    void fetchProjectCards().then((c) => live && setCards(c));
    return () => {
      live = false;
    };
  }, [tick]);
  return { cards, refresh };
}

/** Project cards as picker options (for summoning and tokens). */
export function useCardOptions(): Option[] {
  const { cards } = useProjectCards();
  return useMemo(() => cards.map((c) => ({ value: c.id, label: c.name })), [cards]);
}

/** Where a value comes from: a fixed value, a keyword value, a card's value, counters, X or a count of cards. */
type ValueMode = "fixed" | "param" | "field" | "counters" | "x" | "count" | "excess" | "damage" | "result" | "memory" | "state";

export interface ParamScope {
  snap: SetupSnapshot;
  /** Keyword parameters (behaviors only). */
  keywordParams?: KeywordParam[];
  /** Card references for "a card's value" and "onto": this, trigger, target keys, each. */
  cardRefs: Option[];
  cards: Option[];
}

function modeOf(v: unknown): ValueMode {
  if (v && typeof v === "object" && !Array.isArray(v)) {
    if ("$param" in v) return "param";
    if ("$field" in v) return "field";
    if ("$x" in v) return "x";
    if ("$count" in v) return "count";
    if ("$counters" in v) return "counters";
    if ("$excess" in v) return "excess";
    if ("$damage" in v) return "damage";
    if ("$result" in v) return "result";
    if ("$memory" in v) return "memory";
    if ("$state" in v) return "state";
  }
  return "fixed";
}

/** An element setting the player picks from a list of ticked elements. */
export const CHOOSE_ELEMENT = "$chooseElement";
const SELECT_ELEMENT = "@@select";

/** One generated form input for an effect parameter. */
export function ParamInput({ param, value, onChange, scope, disabled, pool = false }: { param: LibraryParam; value: unknown; onChange: (v: unknown) => void; scope: ParamScope; disabled?: boolean; /** Its element names a pool: "any" is the colorless pool. */ pool?: boolean }) {
  const { snap } = scope;
  const label = param.label + (param.required ? "" : " (optional)");
  const empty = param.required ? undefined : param.default !== undefined ? "Default" : "None";
  const canRef = param.kind === "integer" || param.kind === "number" || param.kind === "text";
  const mode = modeOf(value);
  const names = useAbilityNames();
  const stateChoices = (snap.rules.states ?? []).map((s) => ({ value: s.id, label: s.name }));
  const canRemember = param.kind === "integer" || param.kind === "number" || param.kind === "element" || param.kind === "cardType";
  const kwNumber = (scope.keywordParams ?? []).filter((p) => (param.kind === "text" ? true : p.kind === "number"));

  let input = null;
  if (mode === "param") {
    input = (
      <Pick
        label={label}
        value={(value as { $param: string }).$param}
        options={kwNumber.map((p) => ({ value: p.key, label: `Keyword value: ${p.label || p.key}` }))}
        disabled={disabled}
        onChange={(k) => onChange({ $param: k })}
      />
    );
  } else if (mode === "counters") {
    const o = value as { $counters: string; of?: string };
    input = (
      <>
        <Pick label={`${label}: card`} value={o.of ?? "this"} options={scope.cardRefs} disabled={disabled} onChange={(of) => onChange({ ...o, of })} />
        <label>
          {label}: counter name
          <input className="narrow" value={o.$counters} maxLength={40} disabled={disabled} onChange={(e) => onChange({ ...o, $counters: e.target.value })} />
        </label>
      </>
    );
  } else if (mode === "field") {
    const o = value as { $field: string; of?: string };
    input = (
      <>
        <Pick label={`${label}: card`} value={o.of ?? "this"} options={scope.cardRefs} disabled={disabled} onChange={(of) => onChange({ ...o, of })} />
        <Pick label={`${label}: value`} value={o.$field} options={numberFieldOptions(snap, param.kind === "text" ? ["text", "longText", "number"] : COMPARABLE_KINDS)} disabled={disabled} onChange={(f) => onChange({ ...o, $field: f })} />
      </>
    );
  } else if (mode === "x") {
    const o = value as { $x: string };
    input = (
      <Pick
        label={`${label}: X of`}
        value={o.$x}
        options={[{ value: "ability", label: "This ability (the X paid, else this card's X)" }, ...scope.cardRefs.map((r) => ({ value: r.value, label: `The X of: ${r.label}` }))]}
        disabled={disabled}
        onChange={($x) => onChange({ $x })}
      />
    );
  } else if (mode === "result") {
    input = <Pick label={`${label}: result`} value={(value as { $result: string }).$result} options={nameOptions(names.results)} disabled={disabled} onChange={($result) => onChange({ $result })} />;
  } else if (mode === "memory") {
    input = <Pick label={`${label}: what this card remembers as`} value={(value as { $memory: string }).$memory} options={nameOptions(names.memory)} disabled={disabled} onChange={($memory) => onChange({ $memory })} />;
  } else if (mode === "state") {
    input = <Pick label={`${label}: match state`} value={(value as { $state: string }).$state} options={stateChoices} disabled={disabled} onChange={($state) => onChange({ $state })} />;
  } else if (mode === "damage") {
    input = <span className="small muted">{label}: the damage dealt in the event that set this off (&quot;deals damage&quot; or &quot;is dealt damage&quot;)</span>;
  } else if (mode === "excess") {
    input = <span className="small muted">{label}: the damage past lethal dealt by the last &quot;Deal damage&quot; step</span>;
  } else if (mode === "count") {
    const o = value as { $count: CardFilter };
    input = (
      <span className="stack tight">
        <span className="small muted">{label}: the number of cards (whose: relative to you)</span>
        <CardFilterEditor value={o.$count ?? {}} snap={snap} disabled={disabled} subjects={scope.cardRefs} onChange={($count) => onChange({ $count })} />
      </span>
    );
  } else {
    const str = typeof value === "string" ? value : "";
    const setStr = (s: string) => onChange(s === "" && !param.required ? undefined : s);
    switch (param.kind) {
      case "integer":
      case "number":
        input = (
          <label>
            {label}
            <input
              type="number"
              className="narrow"
              value={typeof value === "number" ? value : ""}
              placeholder={param.default !== undefined ? String(param.default) : undefined}
              min={param.min}
              max={param.max}
              step={param.kind === "integer" ? 1 : "any"}
              disabled={disabled}
              onChange={(e) => onChange(e.target.value === "" ? undefined : param.kind === "integer" ? Math.round(Number(e.target.value)) : Number(e.target.value))}
            />
          </label>
        );
        break;
      case "boolean":
        input = (
          <label className="check">
            <input type="checkbox" checked={typeof value === "boolean" ? value : param.default === true} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
            {param.label}
          </label>
        );
        break;
      case "text":
        input = (
          <label>
            {label}
            <input value={str} maxLength={200} disabled={disabled} onChange={(e) => setStr(e.target.value)} />
          </label>
        );
        break;
      case "choice":
        input = <Pick label={label} value={str} empty={empty} options={(param.options ?? []).map((o) => ({ value: o, label: CHOICE_LABELS[`${param.key}.${o}`] ?? o }))} disabled={disabled} onChange={setStr} />;
        break;
      case "field":
        input = <Pick label={label} value={str} empty={empty} options={numberFieldOptions(snap)} disabled={disabled} onChange={setStr} />;
        break;
      case "zone":
        input = <Pick label={label} value={str} empty={empty} options={zoneOptions(snap)} disabled={disabled} onChange={setStr} />;
        break;
      case "phase":
        input = <Pick label={label} value={str} empty={empty ?? "None"} options={phaseOptions(snap)} disabled={disabled} onChange={setStr} />;
        break;
      case "resource":
        input = <Pick label={label} value={str} empty={empty} options={resourceOptions(snap)} disabled={disabled} onChange={setStr} />;
        break;
      case "element": {
        // "One of a card's elements" is stored as {"$element": "<card>"}.
        // "Select element" (the player picks one of the ticked elements) is
        // stored as {"$chooseElement": ["<element id>", ...]}.
        const ref = value && typeof value === "object" && "$element" in value ? String((value as { $element: string }).$element) : null;
        const chosen = value && typeof value === "object" && CHOOSE_ELEMENT in value ? ((value as Record<string, unknown>)[CHOOSE_ELEMENT] as unknown[]).filter((x): x is string => typeof x === "string") : null;
        const fromCards = scope.cardRefs.map((r) => ({
          value: `@${r.value}`,
          label: r.value === "this" ? `This card's element (its player picks when it has several${pool ? `; ${colorlessName(snap)} when it has none` : ""})` : `The element of: ${r.label}`,
        }));
        // Elements to tick: in a pool setting, the colorless pool too.
        const tickable = [...snap.elements.map((x) => ({ id: x.id, name: x.name })), ...(pool ? [{ id: ANY_ELEMENT, name: colorlessName(snap) }] : [])];
        input = (
          <>
            <Pick
              label={label}
              value={chosen !== null ? SELECT_ELEMENT : ref !== null ? `@${ref}` : str}
              empty={empty}
              options={[
                ...fromCards,
                { value: SELECT_ELEMENT, label: "Select element (the player picks from a list)" },
                ...((param.options ?? []).includes(ALL_ELEMENTS) ? [{ value: ALL_ELEMENTS, label: "All elements" }] : []),
                ...(pool ? poolOptions(snap) : elementOptions(snap, true)),
              ]}
              disabled={disabled}
              onChange={(v) => (v === SELECT_ELEMENT ? onChange({ [CHOOSE_ELEMENT]: [] }) : v.startsWith("@") ? onChange({ $element: v.slice(1) }) : setStr(v))}
            />
            {chosen !== null && (
              <span className="row wrap" role="group" aria-label={`${param.label}: elements to choose from`}>
                {tickable.map((el) => (
                  <label key={el.id} className="row">
                    <input
                      type="checkbox"
                      checked={chosen.includes(el.id)}
                      disabled={disabled}
                      onChange={(e) => {
                        const next = new Set(e.target.checked ? [...chosen, el.id] : chosen.filter((x) => x !== el.id));
                        // Keep the game's element order.
                        onChange({ [CHOOSE_ELEMENT]: tickable.map((x) => x.id).filter((id) => next.has(id)) });
                      }}
                    />
                    {el.name}
                  </label>
                ))}
                {chosen.length === 0 && <span className="muted small">Tick at least one element.</span>}
              </span>
            )}
          </>
        );
        break;
      }
      case "keyword":
        input = <Pick label={label} value={str} empty={empty} options={keywordOptions(snap)} disabled={disabled} onChange={setStr} />;
        break;
      case "cardType":
        input = <Pick label={label} value={str} empty={empty} options={cardTypeOptions(snap)} disabled={disabled} onChange={setStr} />;
        break;
      case "card":
        input = <Pick label={label} value={str} empty={empty} options={scope.cards} disabled={disabled} onChange={setStr} />;
        break;
      case "targetRef":
        input = <Pick label={label} value={str} empty={empty} options={scope.cardRefs} disabled={disabled} onChange={setStr} />;
        break;
      case "duration":
        input = <DurationInput label={label} value={value} disabled={disabled} onChange={onChange} />;
        break;
      default:
        input = <span className="muted small">{label}: this kind of setting ({param.kind}) is kept as it is.</span>;
    }
  }

  return (
    <span className="param-input row wrap" title={param.description || undefined}>
      {input}
      {!canRef && canRemember && (names.memory.length > 0 || mode === "memory") && (
        <label className="check">
          <input type="checkbox" checked={mode === "memory"} disabled={disabled} onChange={(e) => onChange(e.target.checked ? { $memory: names.memory[0] ?? "" } : param.default)} />
          What this card remembers
        </label>
      )}
      {canRef && (kwNumber.length > 0 || scope.cardRefs.length > 0) && (
        <label>
          From
          <select
            aria-label={`${param.label} comes from`}
            value={mode}
            disabled={disabled}
            onChange={(e) => {
              const m = e.target.value as ValueMode;
              if (m === "fixed") onChange(param.default);
              else if (m === "param") onChange({ $param: kwNumber[0]?.key ?? "" });
              else if (m === "x") onChange({ $x: "ability" });
              else if (m === "count") onChange({ $count: { owner: "self" } });
              else if (m === "counters") onChange({ $counters: "counter", of: "this" });
              else if (m === "excess") onChange({ $excess: true });
              else if (m === "damage") onChange({ $damage: true });
              else if (m === "result") onChange({ $result: names.results[0] ?? "" });
              else if (m === "state") onChange({ $state: stateChoices[0]?.value ?? "" });
              else if (m === "memory") onChange({ $memory: names.memory[0] ?? "" });
              else onChange({ $field: numberFieldOptions(snap)[0]?.value ?? "", of: "this" });
            }}
          >
            <option value="fixed">A fixed value</option>
            {kwNumber.length > 0 && <option value="param">The keyword&apos;s value</option>}
            <option value="field">A card&apos;s value</option>
            {param.kind !== "text" && <option value="x">X</option>}
            {param.kind !== "text" && <option value="count">A number of cards</option>}
            {param.kind !== "text" && <option value="counters">Counters on a card</option>}
            {param.kind !== "text" && <option value="excess">The excess damage</option>}
            {param.kind !== "text" && <option value="damage">The damage dealt (what set this off)</option>}
            {(names.results.length > 0 || mode === "result") && <option value="result">A result (dice, table, repeat)</option>}
            {param.kind !== "text" && (names.memory.length > 0 || mode === "memory") && <option value="memory">What this card remembers</option>}
            {param.kind !== "text" && (stateChoices.length > 0 || mode === "state") && <option value="state">A match state</option>}
          </select>
        </label>
      )}
    </span>
  );
}

/** Generated form for every parameter of an effect. */
/** Plain words for some built-in effects' choices, by "param.option". */
const CHOICE_LABELS: Record<string, string> = {
  "playedBy.you": "Play as yourself",
  "playedBy.opponent": "Play as your opponent",
  "playedBy.owner": "Play as its owner",
  "side.owner": "its owner's",
  "side.controller": "its controller's",
  "side.you": "yours (taken by you)",
  "protection.untargetable": "can't be targeted",
  "protection.indestructible": "can't be destroyed",
  "protection.preventDamage": "takes less damage",
  "from.opponents": "opponents",
  "from.anyone": "anyone",
  "when.destroyed": "destroyed",
  "when.leavesPlay": "leaving play",
  "when.discarded": "discarded from the hand",
  "order.asIs": "as they are",
  "order.chooser": "you choose the order",
  "to.controller": "you",
  "to.opponent": "your opponent",
  "what.attack": "Attack",
  "what.block": "Block",
  "what.beBlocked": "Be blocked",
  "trait.firstStrike": "deal combat damage first",
  "trait.doubleStrike": "deal combat damage first and again with the others",
  "trait.attacksAtOnce": "can attack on the turn they arrive",
  "trait.staysUntapped": "stay untapped when they attack",
};

export function ParamForm({ effect, params, onChange, scope, disabled, skip = [] }: { effect: LibraryEffect; params: Record<string, unknown>; onChange: (p: Record<string, unknown>) => void; scope: ParamScope; disabled?: boolean; skip?: string[] }) {
  const shown = effect.params.filter((p) => !skip.includes(p.key));
  if (shown.length === 0) return null;
  return (
    <div className="row wrap param-form">
      {shown.map((p) => (
        <ParamInput
          key={p.key}
          param={p}
          value={params[p.key]}
          scope={scope}
          disabled={disabled}
          pool={effect.id === "cardforge.modify-pool"}
          onChange={(v) => {
            const next = { ...params };
            if (v === undefined) delete next[p.key];
            else next[p.key] = v;
            onChange(next);
          }}
        />
      ))}
    </div>
  );
}

/** Effect chooser grouped by source; unknown ids stay selectable with a warning. */
export function EffectPicker({ label, value, effects, onChange, disabled, empty }: { label: string; value: string | null | undefined; effects: LibraryEffect[]; onChange: (id: string) => void; disabled?: boolean; empty?: string }) {
  const v = value ?? "";
  const known = effects.some((e) => e.id === v) || (empty !== undefined && v === "");
  const groups = (["builtin", "official", "project", "custom"] as const).map((s) => ({ s, list: effects.filter((e) => e.source === s) })).filter((g) => g.list.length);
  return (
    <label>
      {label}
      <select value={v} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
        {!known && <option value={v}>{v ? `${v} (not installed)` : "Choose…"}</option>}
        {empty !== undefined && <option value="">{empty}</option>}
        {groups.map((g) => (
          <optgroup key={g.s} label={SOURCE_LABELS[g.s]}>
            {g.list.map((e) => (
              <option key={e.id} value={e.id}>
                {e.name}
              </option>
            ))}
          </optgroup>
        ))}
      </select>
    </label>
  );
}

/** Missing or wrong-kind effect, in words; null when fine. */
export function effectProblem(id: string | null | undefined, effects: LibraryEffect[], kind: LibraryEffect["kind"], loading: boolean): string | null {
  if (!id || loading) return null;
  const e = effects.find((x) => x.id === id);
  if (!e) return `"${id}" is not installed, or it is broken or incompatible. Matches skip it and say so in the log.`;
  if (e.kind !== kind) return `"${e.name}" is a ${e.kind} effect, but this place needs a ${kind} effect.`;
  return null;
}
