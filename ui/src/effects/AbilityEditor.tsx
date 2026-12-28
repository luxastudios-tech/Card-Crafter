// The visual ability builder: When (trigger), If (condition), Choose
// (targets) and Do (steps), with a plain-language preview. Used for card
// Abilities fields and keyword behaviors.
import { useMemo, useRef, useState } from "react";
import type { Ability, Card, CardFilter, CombatRole, Condition, KeywordParam, LibraryEffect, SetupSnapshot, SourceFilter, SourceWho, Step, StepOption, TargetSpec, Trigger } from "../api/types";
import { ConditionEditor, defaultCondition } from "../setup/ConditionEditor";
import { MoveButtons, moveItem } from "../setup/controls";
import {
  CardFilterEditor,
  cardTypeOptions,
  EffectPicker,
  effectProblem,
  elementOptions,
  keywordOptions,
  Num,
  numberFieldOptions,
  ownerOptions,
  ParamForm,
  phaseOptions,
  Pick,
  useCardOptions,
  useProjectCards,
  zoneOptions,
  type Option,
  type ParamScope,
} from "./controls";
import { hasBoard, MoveStep } from "./board";
import { DiceStep, LaterStep, RememberStep, RepeatStep, TableStep } from "./MoreSteps";
import { AbilityNamesContext, MemoryTestPick, useAbilityNames } from "./names";
import { defaultSecretPick, eachPickRefs, secretRefs, SecretPickStep, type PickRefs } from "./secretPick";
import { BidStep, contestRefs, defaultBid, defaultVote, VoteStep } from "./contests";
import { defaultStateStep, defaultStateTrigger, hasStates, StateStep, StateTriggerFields } from "./states";
import { allSteps, decisionKeys, keyWords, memoryKeys, resultKeys } from "./stepKinds";
import { LibraryDialog } from "./LibraryDialog";
import { linkedCopy, LinkedAbility, SharedAbilityDialog, unlinked, useSharedAbilities, UseSharedAbility } from "./shared";
import { describeAbility, targetText, type DescribeContext } from "./describe";
import { AbilityFindings, useEditedCard } from "./checker";
import { FromTextDialog } from "../plugins/FromTextDialog";
import { useEffectLibrary } from "./library";
import { TryAbility } from "./TryAbility";

export { decisionKeys } from "./stepKinds";

/** A small "−" button that removes one row and goes back to the list. */
export function MinusButton({ label, onClick, disabled }: { label: string; onClick: () => void; disabled?: boolean }) {
  return (
    <button type="button" className="icon minus" aria-label={label} title={label} disabled={disabled} onClick={onClick}>
      −
    </button>
  );
}

export const newId = () => (typeof crypto !== "undefined" && "randomUUID" in crypto ? crypto.randomUUID() : `a${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`);

export function newAbility(): Ability {
  return { abilityVersion: 1, id: newId(), name: "", trigger: { event: "played", source: { who: "this" } }, steps: [] };
}

const TRIGGERS: { value: Trigger["event"]; label: string }[] = [
  { value: "played", label: "When a card is played" },
  { value: "entersZone", label: "When a card enters a zone" },
  { value: "leavesZone", label: "When a card leaves a zone" },
  { value: "drawn", label: "When a card is drawn" },
  { value: "bought", label: "When a card is bought from a market" },
  { value: "destroyed", label: "When a card is destroyed" },
  { value: "turnedFaceUp", label: "When a card is turned face up" },
  { value: "flipped", label: "When a double-sided card flips" },
  { value: "turnStarts", label: "At the start of a turn" },
  { value: "turnEnds", label: "At the end of a turn" },
  { value: "phaseStarts", label: "At the start of a phase" },
  { value: "valueChanged", label: "When a card's value changes" },
  { value: "counterChanged", label: "When counters on a card change" },
  { value: "dealsDamage", label: "When a card deals damage" },
  { value: "damaged", label: "When a card is dealt damage" },
  { value: "attacks", label: "When a card attacks" },
  { value: "blocks", label: "When a card blocks" },
  { value: "blocked", label: "When a card's attack is blocked" },
  { value: "movedOnBoard", label: "When a card moves on the board" },
  { value: "resourceChanged", label: "When a resource changes" },
  { value: "stateChanged", label: "When a match state changes" },
  { value: "activated", label: "Activated (the player uses it)" },
  { value: "ongoing", label: "Ongoing (always on while in a zone)" },
];

function defaultTrigger(event: Trigger["event"], snap: SetupSnapshot): Trigger {
  const play = snap.rules.zones.find((z) => z.role === "play")?.id ?? null;
  switch (event) {
    case "played":
    case "drawn":
    case "bought":
    case "destroyed":
    case "turnedFaceUp":
    case "flipped":
      return { event, source: { who: "this" } };
    case "entersZone":
    case "leavesZone":
      return { event, zone: play, source: { who: "this" } };
    case "turnStarts":
    case "turnEnds":
      return { event, whose: "self" };
    case "phaseStarts":
      return { event, phase: snap.rules.phases[0]?.id ?? "", whose: "self" };
    case "valueChanged":
      return { event, field: numberFieldOptions(snap)[0]?.value ?? "", source: { who: "this" } };
    case "counterChanged":
    case "dealsDamage":
    case "damaged":
    case "attacks":
    case "blocks":
    case "blocked":
    case "movedOnBoard":
      return { event, source: { who: "this" } };
    case "resourceChanged":
      return { event, resourceId: snap.resources[0]?.id ?? "", whose: "self" };
    case "stateChanged":
      return defaultStateTrigger(snap);
    case "activated":
      return { event, oncePerTurn: false, zone: play };
    case "ongoing":
      return { event, zone: play };
  }
}

const WHO: Option[] = [
  { value: "this", label: "This card" },
  { value: "mine", label: "One of your cards" },
  { value: "opponents", label: "One of your opponent's cards" },
  { value: "any", label: "Any card" },
];
const whoOptions = (snap: SetupSnapshot, value?: string): Option[] =>
  snap.rules.teams || value === "allies" || value === "team" ? [...WHO, { value: "allies", label: "One of a teammate's cards" }, { value: "team", label: "One of your team's cards" }] : WHO;

/** Whether a trigger is about the ability's own card (those work wherever the card is). */
function triggerAboutItself(t: Trigger): boolean {
  const withSource = ["played", "entersZone", "leavesZone", "drawn", "bought", "destroyed", "turnedFaceUp", "flipped", "valueChanged", "counterChanged", "dealsDamage", "damaged", "attacks", "blocks", "blocked", "movedOnBoard"];
  if (!withSource.includes(t.event)) return false;
  const who = "source" in t ? t.source?.who : undefined;
  return (who ?? "this") === "this";
}

function SourceEditor({ value, onChange, snap, disabled }: { value: SourceFilter | undefined; onChange: (s: SourceFilter) => void; snap: SetupSnapshot; disabled?: boolean }) {
  const v = value ?? { who: "this" };
  const inState = useAbilityNames().state;
  const set = (p: Partial<SourceFilter>) => {
    const next: SourceFilter = { ...v, ...p };
    for (const k of Object.keys(next) as (keyof SourceFilter)[]) if (!next[k]) delete next[k];
    onChange(next);
  };
  return (
    <>
      {!inState && <Pick label="Which card" value={v.who ?? "this"} options={whoOptions(snap, v.who)} disabled={disabled} onChange={(w) => set(w === "this" ? { who: "this", cardTypeId: undefined, elementId: undefined, keywordId: undefined, tag: undefined, memory: undefined } : { who: w as SourceWho })} />}
      {v.who && v.who !== "this" && (
        <>
          <Pick label="Card type" value={v.cardTypeId ?? ""} empty="Any type" options={cardTypeOptions(snap)} disabled={disabled} onChange={(cardTypeId) => set({ cardTypeId })} />
          <Pick label="Element" value={v.elementId ?? ""} empty="Any element" options={elementOptions(snap)} disabled={disabled} onChange={(elementId) => set({ elementId })} />
          <Pick label="Keyword" value={v.keywordId ?? ""} empty="Any keyword" options={keywordOptions(snap)} disabled={disabled} onChange={(keywordId) => set({ keywordId })} />
          <label>
            Tag or subtype
            <input value={v.tag ?? ""} maxLength={40} disabled={disabled} placeholder="Any" title="A word in one of the card's tag fields, such as a subtype (Treasure)" onChange={(e) => set({ tag: e.target.value })} />
          </label>
          {!inState && <MemoryTestPick value={v.memory} disabled={disabled} onChange={(memory) => set({ memory })} />}
        </>
      )}
    </>
  );
}

/** The same trigger for a match-wide state: about any card, on anyone's turn. A boss has turns of its own. */
export function forState(t: Trigger, boss = false): Trigger {
  const next = { ...t } as Trigger & { source?: SourceFilter; whose?: string; zone?: string | null };
  if ("source" in next) next.source = { ...next.source, who: "any" };
  if ("whose" in next && !boss) next.whose = "any";
  if (next.event === "ongoing") next.zone = null;
  return next as Trigger;
}

export function TriggerEditor({ value, onChange, snap, disabled }: { value: Trigger; onChange: (t: Trigger) => void; snap: SetupSnapshot; disabled?: boolean }) {
  const zones = zoneOptions(snap);
  const { state: inState, boss } = useAbilityNames();
  let extra = null;
  switch (value.event) {
    case "played":
    case "drawn":
    case "bought":
    case "destroyed":
    case "turnedFaceUp":
      extra = <SourceEditor value={value.source} snap={snap} disabled={disabled} onChange={(source) => onChange({ ...value, source })} />;
      break;
    case "flipped":
      extra = (
        <>
          <Pick
            label="Flips to"
            value={value.toBack === true ? "back" : value.toBack === false ? "front" : ""}
            empty="Either side"
            options={[
              { value: "back", label: "Its back side" },
              { value: "front", label: "Its front" },
            ]}
            disabled={disabled}
            onChange={(v) => onChange({ ...value, toBack: v === "back" ? true : v === "front" ? false : undefined })}
          />
          <SourceEditor value={value.source} snap={snap} disabled={disabled} onChange={(source) => onChange({ ...value, source })} />
        </>
      );
      break;
    case "entersZone":
    case "leavesZone":
      extra = (
        <>
          <Pick label="Zone" value={value.zone ?? ""} empty="Any zone" options={zones} disabled={disabled} onChange={(z) => onChange({ ...value, zone: z || null })} />
          <SourceEditor value={value.source} snap={snap} disabled={disabled} onChange={(source) => onChange({ ...value, source })} />
        </>
      );
      break;
    case "turnStarts":
    case "turnEnds":
      extra = <Pick label="Whose turn" value={value.whose ?? "self"} options={ownerOptions(snap, value.whose)} disabled={disabled} onChange={(w) => onChange({ ...value, whose: w as never })} />;
      break;
    case "phaseStarts":
      extra = (
        <>
          <Pick label="Phase" value={value.phase} options={phaseOptions(snap)} disabled={disabled} onChange={(phase) => onChange({ ...value, phase })} />
          <Pick label="Whose turn" value={value.whose ?? "self"} options={ownerOptions(snap, value.whose)} disabled={disabled} onChange={(w) => onChange({ ...value, whose: w as never })} />
        </>
      );
      break;
    case "valueChanged":
      extra = (
        <>
          <Pick label="Value" value={value.field} options={numberFieldOptions(snap)} disabled={disabled} onChange={(field) => onChange({ ...value, field })} />
          <SourceEditor value={value.source} snap={snap} disabled={disabled} onChange={(source) => onChange({ ...value, source })} />
        </>
      );
      break;
    case "dealsDamage":
      extra = (
        <>
          <SourceEditor value={value.source} snap={snap} disabled={disabled} onChange={(source) => onChange({ ...value, source })} />
          <Pick
            label="To"
            value={value.to ?? "any"}
            options={[
              { value: "any", label: "A card or a player" },
              { value: "cards", label: "A card" },
              { value: "players", label: "A player" },
            ]}
            disabled={disabled}
            onChange={(v) => onChange({ ...value, to: v === "any" ? undefined : (v as "cards" | "players") })}
          />
        </>
      );
      break;
    case "damaged":
    case "attacks":
    case "blocks":
    case "blocked":
    case "movedOnBoard":
      extra = <SourceEditor value={value.source} snap={snap} disabled={disabled} onChange={(source) => onChange({ ...value, source })} />;
      break;
    case "counterChanged":
      extra = (
        <>
          <label>
            Counter name
            <input className="narrow" value={value.name ?? ""} maxLength={40} placeholder="Any counter" disabled={disabled} onChange={(e) => onChange({ ...value, name: e.target.value || undefined })} />
          </label>
          <Pick
            label="Change"
            value={value.added === undefined ? "" : value.added ? "added" : "removed"}
            empty="Added or removed"
            options={[
              { value: "added", label: "Put on" },
              { value: "removed", label: "Removed" },
            ]}
            disabled={disabled}
            onChange={(v) => onChange({ ...value, added: v === "" ? undefined : v === "added" })}
          />
          <SourceEditor value={value.source} snap={snap} disabled={disabled} onChange={(source) => onChange({ ...value, source })} />
        </>
      );
      break;
    case "resourceChanged":
      extra = (
        <>
          <Pick label="Resource" value={value.resourceId} options={snap.resources.map((r) => ({ value: r.id, label: r.name }))} disabled={disabled} onChange={(resourceId) => onChange({ ...value, resourceId })} />
          <Pick label="Whose" value={value.whose ?? "self"} options={ownerOptions(snap, value.whose)} disabled={disabled} onChange={(w) => onChange({ ...value, whose: w as never })} />
        </>
      );
      break;
    case "activated":
      extra = (
        <>
          <Pick label="From zone" value={value.zone ?? ""} empty="Any zone" options={zones} disabled={disabled} onChange={(z) => onChange({ ...value, zone: z || null })} />
          <label className="check">
            <input type="checkbox" checked={!!value.oncePerTurn} disabled={disabled} onChange={(e) => onChange({ ...value, oncePerTurn: e.target.checked })} />
            Once per turn
          </label>
          <Pick
            label="Speed"
            value={value.speed ?? "normal"}
            options={[
              { value: "normal", label: "Normal (your own turn)" },
              { value: "response", label: "Response (also in response)" },
            ]}
            disabled={disabled}
            onChange={(sp) => onChange({ ...value, speed: sp === "response" ? "response" : undefined })}
          />
          <label className="check" title="A trap: the card is set face down and this ability is used from there, which turns it face up">
            <input type="checkbox" checked={!!value.fromFaceDown} disabled={disabled} onChange={(e) => onChange({ ...value, fromFaceDown: e.target.checked || undefined })} />
            Can be used while face down (turns it face up)
          </label>
        </>
      );
      break;
    case "stateChanged":
      extra = <StateTriggerFields value={value} snap={snap} disabled={disabled} onChange={onChange} />;
      break;
    case "ongoing":
      extra = inState ? null : <Pick label="While in zone" value={value.zone ?? ""} empty="Any play zone" options={zones} disabled={disabled} onChange={(z) => onChange({ ...value, zone: z || null })} />;
      break;
  }
  // Match states are offered once the game has some, and a state is not a
  // card that a player could use.
  const offered = TRIGGERS.filter((t) => t.value === value.event || ((t.value !== "stateChanged" || hasStates(snap)) && (t.value !== "bought" || !!snap.rules.markets?.length) && (t.value !== "activated" || !inState)));
  return (
    <div className="row wrap">
      <Pick label="Trigger" value={value.event} options={offered} disabled={disabled} onChange={(e) => onChange(inState ? forState(defaultTrigger(e as Trigger["event"], snap), boss) : defaultTrigger(e as Trigger["event"], snap))} />
      {extra}
    </div>
  );
}

function nextKey(list: TargetSpec[]) {
  let n = list.length + 1;
  while (list.some((t) => t.key === `target${n}`)) n++;
  return `target${n}`;
}

const COMBAT_ROLES: Option[] = [
  { value: "", label: "Not an attack" },
  { value: "attackCard", label: "An attack on a card (such as a creature)" },
  { value: "attackPlayer", label: "An attack on a player" },
];

const CHOOSERS: Option[] = [
  { value: "controller", label: "You choose" },
  { value: "opponent", label: "Your opponent chooses" },
  { value: "random", label: "Chosen at random" },
  { value: "all", label: "All that match" },
];

export function TargetsEditor({ value, onChange, snap, disabled, ongoing, ctx }: { value: TargetSpec[]; onChange: (t: TargetSpec[]) => void; snap: SetupSnapshot; disabled?: boolean; ongoing?: boolean; ctx: DescribeContext }) {
  const set = (i: number, t: TargetSpec) => onChange(value.map((x, j) => (j === i ? t : x)));
  const inState = useAbilityNames().state;
  return (
    <div className="stack">
      {value.length === 0 && <p className="muted small">No targets: steps act on this card, you or your opponent.</p>}
      {value.map((t, i) => (
        <div key={i} className="condition">
          <div className="row wrap">
            <label>
              Name
              <input className="narrow mono" value={t.key} maxLength={40} disabled={disabled} onChange={(e) => set(i, { ...t, key: e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, "_") })} />
            </label>
            <Pick
              label="Choose"
              value={t.kind ?? "card"}
              options={[
                { value: "card", label: "Cards" },
                { value: "player", label: "Players" },
              ]}
              disabled={disabled}
              onChange={(k) => set(i, k === "player" ? { key: t.key, kind: "player", player: "opponent", chooser: t.chooser } : { key: t.key, kind: "card", filter: { owner: "opponent" }, count: { min: 1, max: 1 }, chooser: t.chooser })}
            />
            <Pick label="Who picks" value={ongoing ? "all" : (t.chooser ?? "controller")} options={CHOOSERS} disabled={disabled || ongoing} onChange={(c) => set(i, { ...t, chooser: c as TargetSpec["chooser"] })} />
            <MinusButton label={`Remove target ${t.key}`} disabled={disabled} onClick={() => onChange(value.filter((_, j) => j !== i))} />
          </div>
          {t.kind === "player" ? (
            <Pick label="Player" value={t.player ?? "any"} options={ownerOptions(snap, t.player, true)} disabled={disabled} onChange={(p) => set(i, { ...t, player: p as never })} />
          ) : (
            <>
              <CardFilterEditor value={t.filter ?? {}} snap={snap} disabled={disabled} subjects={onlyIfSubjects(value.slice(0, i), ctx).filter((o) => o.value !== "candidate" && !(inState && o.value === "this"))} onChange={(filter) => set(i, { ...t, filter })} />
              <OnlyIfEditor value={t} earlier={value.slice(0, i)} snap={snap} ctx={ctx} disabled={disabled} onChange={(next) => set(i, next)} />
              {value.slice(0, i).some((x) => x.kind !== "player") && (
                <Pick
                  label="Leave out cards chosen for"
                  value={t.filter?.exclude?.[0] ?? ""}
                  empty="Nothing"
                  options={value
                    .slice(0, i)
                    .filter((x) => x.kind !== "player")
                    .map((x) => ({ value: x.key, label: `Target "${x.key}"` }))}
                  disabled={disabled}
                  onChange={(k) => {
                    const filter = { ...(t.filter ?? {}) };
                    if (k) filter.exclude = [k];
                    else delete filter.exclude;
                    set(i, { ...t, filter });
                  }}
                />
              )}
              {t.chooser !== "all" && !ongoing && (
                <div className="row wrap">
                  <Num label="At least" value={t.count?.min ?? 1} min={0} max={20} disabled={disabled} onChange={(min) => set(i, { ...t, count: { min, max: Math.max(min, t.count?.max ?? 1) } })} />
                  <Num label="At most" value={t.count?.max ?? 1} min={1} max={20} disabled={disabled} onChange={(max) => set(i, { ...t, count: { min: Math.min(t.count?.min ?? 1, max), max } })} />
                </div>
              )}
            </>
          )}
          {t.kind !== "player" && t.chooser !== "all" && !ongoing && (
            <label className="check" title="Game setup › Rules › Combat can turn blocking off; then nothing is chosen here">
              <input type="checkbox" checked={!!t.block} disabled={disabled} onChange={(e) => set(i, { ...t, block: e.target.checked || undefined })} />
              The chosen card blocks an attack (skipped when the rules turn blocking off)
            </label>
          )}
          {t.kind !== "player" && t.chooser !== "all" && t.chooser !== "random" && !ongoing && (
            <label className="check">
              <input type="checkbox" checked={!!t.see} disabled={disabled} onChange={(e) => set(i, { ...t, see: e.target.checked || undefined })} />
              The player choosing sees the cards (searching a deck, looking at the top cards)
            </label>
          )}
          {t.chooser !== "all" && t.chooser !== "random" && !ongoing && (
            <label>
              Prompt (optional)
              <input value={t.prompt ?? ""} maxLength={200} disabled={disabled} placeholder="Shown when choosing" onChange={(e) => set(i, { ...t, prompt: e.target.value || undefined })} />
            </label>
          )}
          <p className="muted small">Means: {targetText(t, ctx)}.</p>
        </div>
      ))}
      <div>
        <button type="button" disabled={disabled || value.length >= 8} onClick={() => onChange([...value, { key: nextKey(value), kind: "card", filter: { owner: "opponent" }, count: { min: 1, max: 1 }, chooser: ongoing ? "all" : "controller" }])}>
          Add target
        </button>
      </div>
    </div>
  );
}

/** Cards an "only if" condition can be about: the card being chosen, this card, the card that triggered it and earlier card groups. */
export function onlyIfSubjects(earlier: TargetSpec[], ctx: DescribeContext): Option[] {
  return [
    { value: "candidate", label: "The card being chosen" },
    { value: "this", label: "This card" },
    { value: "trigger", label: "The card that triggered it" },
    ...earlier.filter((t) => t.kind !== "player").map((t) => ({ value: t.key, label: `Target "${t.key}": ${targetText(t, ctx)}` })),
  ];
}

/** A target group's "only if": a condition each card must meet, which can compare it with this card (Flying: only Units with Flying or Ranged may pick it). */
function OnlyIfEditor({ value, earlier, snap, ctx, disabled, onChange }: { value: TargetSpec; earlier: TargetSpec[]; snap: SetupSnapshot; ctx: DescribeContext; disabled?: boolean; onChange: (t: TargetSpec) => void }) {
  const filter = value.filter ?? {};
  const setCondition = (condition: Condition | undefined) => {
    const next: CardFilter = { ...filter, condition };
    if (!condition) delete next.condition;
    onChange({ ...value, filter: next });
  };
  if (!filter.condition)
    return (
      <div>
        <button type="button" disabled={disabled} title="A condition each card must meet, for example: it has no Flying, or this card has Flying" onClick={() => setCondition({ type: "hasKeyword", subject: "candidate", keywordId: snap.keywords[0]?.id ?? "" })}>
          Add "only if"
        </button>
      </div>
    );
  return (
    <div className="stack">
      <p className="muted small">Only if (checked for each card that could be chosen; "the card being chosen" is that card):</p>
      <ConditionEditor value={filter.condition} snap={snap} mode="ability" disabled={disabled} subjects={onlyIfSubjects(earlier, ctx)} onChange={setCondition} onRemove={() => setCondition(undefined)} />
    </div>
  );
}

interface StepScope {
  snap: SetupSnapshot;
  effects: LibraryEffect[];
  loading: boolean;
  targets: TargetSpec[];
  keywordParams?: KeywordParam[];
  cards: Option[];
  ongoing: boolean;
  inEach: boolean;
  /** "You may" and "choose one" are allowed here (top level and inside other decisions). */
  decide: boolean;
  depth: number;
  ctx: DescribeContext;
  /** Adds a target group to the ability and returns its name. */
  addTarget: (t: Omit<TargetSpec, "key">) => string;
  /** A decision name not used by any target or decision of the ability. */
  newKey: (prefix: string) => string;
  /** What this card's abilities remember. */
  memory: string[];
  /** Players named by the bids and votes around these steps. */
  won: Option[];
  /** Cards named by the secret picks around these steps. */
  shown: Option[];
  /** The ability is a match-wide state's: there is no "this card". */
  state?: boolean;
}

const NEW_TARGET = "__new_target";

function refOptions(scope: StepScope, want: "cards" | "players" | "cardsOrPlayers" | "none"): Option[] {
  const remembered = scope.memory.map((k) => ({ value: `memory:${k}`, label: `Remembered: ${keyWords(k)}` }));
  const cards: Option[] = [
    ...(scope.state ? [] : [{ value: "this", label: "This card" }]),
    { value: "trigger", label: "The card that triggered it" },
    ...(scope.inEach ? [{ value: "each", label: "Each one (for each)" }] : []),
    ...scope.targets.filter((t) => t.kind !== "player").map((t) => ({ value: t.key, label: `Target "${t.key}": ${targetText(t, scope.ctx)}` })),
    ...scope.shown,
    ...remembered,
  ];
  const players: Option[] = [
    { value: "controller", label: "You" },
    { value: "opponent", label: "Your opponent" },
    ...(scope.snap.rules.teams
      ? [
          { value: "yourAllies", label: "Your teammates" },
          { value: "yourTeam", label: "Your whole team" },
        ]
      : []),
    { value: "triggerPlayer", label: "The player who triggered it" },
    ...scope.targets.filter((t) => t.kind === "player").map((t) => ({ value: t.key, label: `Target "${t.key}": ${targetText(t, scope.ctx)}` })),
    ...scope.won,
    ...remembered,
  ];
  if (want === "cards") return cards;
  if (want === "players") return players;
  if (want === "none") return [];
  return [...cards, ...players.filter((p) => !remembered.includes(p))];
}

function defaultStep(kind: Step["do"], scope: StepScope): Step {
  if (kind === "if") return { do: "if", condition: defaultCondition("cardCount", scope.snap), then: [] };
  if (kind === "forEach") return { do: "forEach", target: scope.targets[0]?.key ?? scope.won[0]?.value ?? scope.shown[0]?.value ?? (scope.memory[0] ? `memory:${scope.memory[0]}` : ""), steps: [] };
  if (kind === "rollDice") return { do: "rollDice", key: scope.newKey("roll"), count: 1, sides: 6 };
  if (kind === "randomTable")
    return {
      do: "randomTable",
      rows: [
        { label: "Row 1", weight: 1, steps: [] },
        { label: "Row 2", weight: 1, steps: [] },
      ],
    };
  if (kind === "repeat") return { do: "repeat", times: 2, steps: [] };
  if (kind === "later") return { do: "later", when: { event: "turnStarts", whose: "self" }, steps: [] };
  if (kind === "remember") return { do: "remember", key: scope.memory[0] ?? "chosen", what: scope.targets.length ? { kind: "targets", of: scope.targets[0].key } : { kind: "element" } };
  if (kind === "moveOnBoard") return { do: "moveOnBoard", ...(scope.state ? { target: scope.targets.find((t) => t.kind !== "player")?.key ?? "trigger" } : {}), spaces: 1 };
  if (kind === "setState") return defaultStateStep(scope.snap);
  if (kind === "bid") return defaultBid(scope.snap, scope.newKey("bid"));
  if (kind === "vote") return defaultVote(scope.newKey("vote"));
  if (kind === "secretPick") return defaultSecretPick(scope.newKey("pick"));
  if (kind === "coinFlip") return { do: "coinFlip", heads: [], tails: [] };
  if (kind === "may") return { do: "may", key: scope.newKey("may"), steps: [] };
  if (kind === "chooseOne")
    return {
      do: "chooseOne",
      key: scope.newKey("choice"),
      options: [
        { label: "Option 1", steps: [] },
        { label: "Option 2", steps: [] },
      ],
    };
  return { do: "effect", effect: scope.ongoing ? "cardforge.modify-value" : "cardforge.damage", params: {} };
}

function StepEditor({ step, onChange, onRemove, scope, disabled, index, length, onMove }: { step: Step; onChange: (s: Step) => void; onRemove: () => void; scope: StepScope; disabled?: boolean; index: number; length: number; onMove: (a: number, b: number) => void }) {
  const kinds: Option[] = [
    { value: "effect", label: "Do an effect" },
    ...(scope.ongoing ? [] : [{ value: "if", label: "If… otherwise…" }]),
    ...(scope.ongoing || (scope.targets.length === 0 && scope.memory.length === 0 && scope.won.length === 0 && scope.shown.length === 0) ? [] : [{ value: "forEach", label: "For each target" }]),
    ...(scope.ongoing
      ? []
      : [
          { value: "repeat", label: "Repeat steps" },
          { value: "later", label: "Do something later" },
          ...(scope.state ? [] : [{ value: "remember", label: "Remember something" }]),
          ...(hasStates(scope.snap) || step.do === "setState" ? [{ value: "setState", label: "Change a match state" }] : []),
          ...(hasBoard(scope.snap) || step.do === "moveOnBoard" ? [{ value: "moveOnBoard", label: "Move on the board" }] : []),
          { value: "coinFlip", label: "Flip a coin" },
          { value: "rollDice", label: "Roll dice" },
          { value: "randomTable", label: "Draw from a random table" },
          ...(scope.snap.resources.length > 0 || step.do === "bid" ? [{ value: "bid", label: "Players bid" }] : []),
          { value: "vote", label: "Players vote" },
          { value: "secretPick", label: "Everyone picks in secret" },
        ]),
    ...(scope.ongoing
      ? []
      : [
          { value: "may", label: scope.decide ? "You may… (optional, can have a cost)" : "You may… (asked while it resolves)" },
          { value: "chooseOne", label: scope.decide ? "Choose one…" : "Choose one… (asked while it resolves)" },
        ]),
  ];
  const inner = { ...scope, depth: scope.depth + 1, decide: false };
  const pscope: ParamScope = { snap: scope.snap, keywordParams: scope.keywordParams, cardRefs: refOptions(scope, "cards"), cards: scope.cards };
  const more = {
    scope: pscope,
    disabled,
    inner: (steps: Step[], set: (s: Step[]) => void, asksEarly = false) => <StepsEditor steps={steps} onChange={set} scope={{ ...inner, decide: asksEarly }} disabled={disabled} />,
  };
  let body = null;
  if (step.do === "effect") {
    const offered = scope.effects.filter((e) => e.kind === "action" && (!scope.ongoing || (e.source === "builtin" && e.modifier)));
    const info = scope.effects.find((e) => e.id === step.effect);
    const problem = effectProblem(step.effect, scope.effects, "action", scope.loading);
    const onOptions = info ? refOptions(scope, info.targets) : [];
    body = (
      <>
        <div className="row wrap">
          <EffectPicker label="Effect" value={step.effect} effects={offered} disabled={disabled} onChange={(effect) => onChange({ do: "effect", effect, params: {} })} />
          {info && info.targets !== "none" && (
            <Pick
              label="On"
              value={step.target ?? ""}
              empty={info.targets === "players" ? "You (default)" : scope.state ? "Pick what it acts on" : "This card (default)"}
              options={[
                ...onOptions,
                ...(scope.ongoing || info.targets === "players" || scope.targets.length >= 8 ? [] : [{ value: NEW_TARGET, label: "Other cards… (adds a target in Choose)" }]),
              ]}
              disabled={disabled}
              onChange={(t) => {
                if (t === NEW_TARGET) {
                  const summonLike = step.effect === "cardforge.summon" || step.effect === "cardforge.move";
                  const hand = scope.snap.rules.zones.find((z) => z.role === "hand")?.id;
                  const key = scope.addTarget(
                    step.effect === "cardforge.play-card"
                      ? { kind: "card", filter: { owner: "opponent", ...(hand ? { zone: hand } : {}) }, count: { min: 1, max: 1 }, chooser: "controller" }
                      : summonLike
                      ? { kind: "card", filter: { owner: "self", ...(hand ? { zone: hand } : {}) }, count: { min: 1, max: 1 }, chooser: "controller" }
                      : { kind: "card", filter: { owner: "opponent" }, count: { min: 1, max: 1 }, chooser: "controller" },
                  );
                  onChange({ ...step, target: key });
                } else onChange({ ...step, target: t || undefined });
              }}
            />
          )}
        </div>
        {info && <p className="muted small">{info.description}</p>}
        {info && <ParamForm effect={info} params={step.params ?? {}} scope={pscope} disabled={disabled} onChange={(params) => onChange({ ...step, params })} />}
        {problem && <p className="notice notice-warning small">{problem}</p>}
      </>
    );
  } else if (step.do === "if") {
    body = (
      <>
        <ConditionEditor value={step.condition} snap={scope.snap} disabled={disabled} mode="ability" subjects={refOptions(scope, "cards")} onChange={(condition) => onChange({ ...step, condition })} />
        <div className="step-branch">
          <strong className="small">Then</strong>
          <StepsEditor steps={step.then} onChange={(then) => onChange({ ...step, then })} scope={inner} disabled={disabled} />
        </div>
        <div className="step-branch">
          <strong className="small">Otherwise</strong>
          <StepsEditor steps={step.else ?? []} onChange={(e) => onChange({ ...step, else: e.length ? e : undefined })} scope={inner} disabled={disabled} />
        </div>
      </>
    );
  } else if (step.do === "coinFlip") {
    body = (
      <>
        <div className="step-branch">
          <strong className="small">Heads</strong>
          <StepsEditor steps={step.heads} onChange={(heads) => onChange({ ...step, heads })} scope={inner} disabled={disabled} />
        </div>
        <div className="step-branch">
          <strong className="small">Tails</strong>
          <StepsEditor steps={step.tails} onChange={(tails) => onChange({ ...step, tails })} scope={inner} disabled={disabled} />
        </div>
      </>
    );
  } else if (step.do === "may") {
    const branch = { ...scope, depth: scope.depth + 1 };
    body = (
      <>
        <label>
          Question (optional)
          <input value={step.prompt ?? ""} maxLength={200} disabled={disabled} placeholder="Shown to the player, such as: Pay 2 to draw a card?" onChange={(e) => onChange({ ...step, prompt: e.target.value || undefined })} />
        </label>
        {scope.decide ? (
          <>
            <p className="muted small">Asked before the ability waits to resolve. Cost if they say yes (optional). When it cannot be paid, the answer is no.</p>
            <CostEditor value={step.cost} snap={scope.snap} disabled={disabled} onChange={(cost) => onChange({ ...step, cost })} />
          </>
        ) : (
          <p className="muted small">Asked while the ability resolves, when this step is reached (inside “for each”, once per target). It cannot have a cost.</p>
        )}
        <div className="step-branch">
          <strong className="small">If they do</strong>
          <StepsEditor steps={step.steps} onChange={(steps) => onChange({ ...step, steps })} scope={branch} disabled={disabled} />
        </div>
        <div className="step-branch">
          <strong className="small">If they don't</strong>
          <StepsEditor steps={step.else ?? []} onChange={(e) => onChange({ ...step, else: e.length ? e : undefined })} scope={branch} disabled={disabled} />
        </div>
      </>
    );
  } else if (step.do === "chooseOne") {
    const branch = { ...scope, depth: scope.depth + 1 };
    const setOption = (i: number, o: StepOption) => onChange({ ...step, options: step.options.map((x, j) => (j === i ? o : x)) });
    body = (
      <>
        <div className="row wrap">
          <Pick label="Who picks" value={step.chooser ?? "controller"} options={CHOOSERS.filter((c) => c.value !== "all")} disabled={disabled} onChange={(c) => onChange({ ...step, chooser: c === "controller" ? undefined : (c as "opponent" | "random") })} />
          {step.chooser !== "random" && (
            <label>
              Prompt (optional)
              <input value={step.prompt ?? ""} maxLength={200} disabled={disabled} placeholder="Choose one" onChange={(e) => onChange({ ...step, prompt: e.target.value || undefined })} />
            </label>
          )}
        </div>
        {step.options.map((o, i) => (
          <div key={i} className="step-branch">
            <div className="row wrap">
              <label>
                Option {i + 1}
                <input value={o.label} maxLength={60} disabled={disabled} aria-label={`Option ${i + 1} label`} onChange={(e) => setOption(i, { ...o, label: e.target.value })} />
              </label>
              <MinusButton label={`Remove option ${i + 1}`} disabled={disabled || step.options.length <= 2} onClick={() => onChange({ ...step, options: step.options.filter((_, j) => j !== i) })} />
            </div>
            <StepsEditor steps={o.steps} onChange={(steps) => setOption(i, { ...o, steps })} scope={branch} disabled={disabled} />
          </div>
        ))}
        <div>
          <button type="button" disabled={disabled || step.options.length >= 6} onClick={() => onChange({ ...step, options: [...step.options, { label: `Option ${step.options.length + 1}`, steps: [] }] })}>
            Add option
          </button>
        </div>
      </>
    );
  } else if (step.do === "rollDice") {
    body = <DiceStep step={step} onChange={onChange} {...more} />;
  } else if (step.do === "randomTable") {
    body = <TableStep step={step} onChange={onChange} {...more} />;
  } else if (step.do === "repeat") {
    body = <RepeatStep step={step} onChange={onChange} subjects={refOptions(scope, "cards")} {...more} />;
  } else if (step.do === "later") {
    body = <LaterStep step={step} onChange={onChange} {...more} />;
  } else if (step.do === "bid" || step.do === "vote") {
    const won = { ...inner, won: [...scope.won, ...contestRefs(step)] };
    const branch = { ...more, inner: (steps: Step[], set: (s: Step[]) => void) => <StepsEditor steps={steps} onChange={set} scope={won} disabled={disabled} /> };
    body = step.do === "bid" ? <BidStep step={step} onChange={onChange} {...branch} /> : <VoteStep step={step} onChange={onChange} {...branch} />;
  } else if (step.do === "secretPick") {
    const within = (refs: PickRefs) => ({ ...inner, won: [...scope.won, ...refs.players], shown: [...scope.shown, ...refs.cards] });
    const branch = (s: StepScope) => (steps: Step[], set: (s: Step[]) => void) => <StepsEditor steps={steps} onChange={set} scope={s} disabled={disabled} />;
    body = <SecretPickStep step={step} onChange={onChange} snap={scope.snap} disabled={disabled} inner={branch({ ...within(eachPickRefs(step)), inEach: false })} after={branch(within(secretRefs(step)))} />;
  } else if (step.do === "setState") {
    body = <StateStep step={step} onChange={onChange} scope={pscope} disabled={disabled} />;
  } else if (step.do === "moveOnBoard") {
    body = <MoveStep step={step} onChange={onChange} scope={pscope} refs={refOptions(scope, "cards")} disabled={disabled} />;
  } else if (step.do === "remember") {
    body = <RememberStep step={step} onChange={onChange} refs={refOptions(scope, "cardsOrPlayers")} {...more} />;
  } else {
    body = (
      <>
        <Pick label="For each of" value={step.target} options={[...scope.targets.map((t) => ({ value: t.key, label: `Target "${t.key}"` })), ...scope.won, ...scope.shown, ...scope.memory.map((k) => ({ value: `memory:${k}`, label: `Remembered: ${keyWords(k)}` }))]} disabled={disabled} onChange={(target) => onChange({ ...step, target })} />
        <div className="step-branch">
          <StepsEditor steps={step.steps} onChange={(steps) => onChange({ ...step, steps })} scope={{ ...inner, inEach: true }} disabled={disabled} />
        </div>
      </>
    );
  }
  return (
    <div className="step condition" data-depth={scope.depth}>
      <div className="row wrap">
        <Pick label="Step" value={step.do} options={kinds} disabled={disabled} onChange={(k) => onChange(defaultStep(k as Step["do"], scope))} />
        <MoveButtons index={index} length={length} onMove={onMove} label="step" disabled={disabled} />
        <MinusButton label="Remove step" disabled={disabled} onClick={onRemove} />
      </div>
      {body}
    </div>
  );
}

function StepsEditor({ steps, onChange, scope, disabled }: { steps: Step[]; onChange: (s: Step[]) => void; scope: StepScope; disabled?: boolean }) {
  return (
    <div className="stack">
      {steps.map((s, i) => (
        <StepEditor
          key={i}
          step={s}
          index={i}
          length={steps.length}
          scope={scope}
          disabled={disabled}
          onMove={(a, b) => onChange(moveItem(steps, a, b))}
          onChange={(n) => onChange(steps.map((x, j) => (j === i ? n : x)))}
          onRemove={() => onChange(steps.filter((_, j) => j !== i))}
        />
      ))}
      {scope.depth < 4 && (
        <div>
          <button type="button" disabled={disabled} onClick={() => onChange([...steps, defaultStep("effect", scope)])}>
            Add step
          </button>
        </div>
      )}
    </div>
  );
}

function CostEditor({ value, onChange, snap, disabled, allowX }: { value: Ability["cost"]; onChange: (c: Ability["cost"]) => void; snap: SetupSnapshot; disabled?: boolean; allowX?: boolean }) {
  const x = value?.x ?? null;
  const xPick = x ? (x.resourceId ? `r:${x.resourceId}` : x.elementId ? `e:${x.elementId}` : "") : "";
  const setX = (next: NonNullable<Ability["cost"]>["x"] | null) => {
    const c = { ...value, x: next ?? undefined };
    if (!c.x) delete c.x;
    onChange(Object.keys(c).length ? c : undefined);
  };
  const set = (group: "resources" | "elements", id: string, n: number) => {
    const g = { ...(value?.[group] ?? {}) };
    if (n > 0) g[id] = n;
    else delete g[id];
    const next = { ...value, [group]: g };
    if (!Object.keys(next.resources ?? {}).length) delete next.resources;
    if (!Object.keys(next.elements ?? {}).length) delete next.elements;
    onChange(Object.keys(next).length ? next : undefined);
  };
  const setTap = (tap: boolean) => {
    const next = { ...value, tap: tap || undefined };
    if (!next.tap) delete next.tap;
    onChange(Object.keys(next).length ? next : undefined);
  };
  return (
    <div className="row wrap" role="group" aria-label="Cost">
      {snap.resources.map((r) => (
        <Num key={r.id} label={r.name} value={value?.resources?.[r.id] ?? 0} min={0} disabled={disabled} onChange={(n) => set("resources", r.id, Math.max(0, Math.round(n)))} />
      ))}
      {snap.elements.map((e) => (
        <Num key={e.id} label={e.name} value={value?.elements?.[e.id] ?? 0} min={0} disabled={disabled} onChange={(n) => set("elements", e.id, Math.max(0, Math.round(n)))} />
      ))}
      <label className="check">
        <input type="checkbox" checked={!!value?.tap} disabled={disabled} onChange={(e) => setTap(e.target.checked)} />
        Tap this card (it must be untapped to use this)
      </label>
      {allowX && (
        <>
          <label>
            Pay X
            <select
              aria-label="Pay X"
              value={xPick}
              disabled={disabled}
              onChange={(e) => {
                const v = e.target.value;
                if (!v) return setX(null);
                const base = { min: x?.min ?? undefined, max: x?.max ?? undefined };
                setX(v.startsWith("r:") ? { ...base, resourceId: v.slice(2) } : { ...base, elementId: v.slice(2) });
              }}
            >
              <option value="">No X</option>
              {snap.resources.map((r) => (
                <option key={r.id} value={`r:${r.id}`}>
                  X {r.name}
                </option>
              ))}
              <option value="e:any">X of any element</option>
              {snap.elements.map((el) => (
                <option key={el.id} value={`e:${el.id}`}>
                  X {el.name}
                </option>
              ))}
            </select>
          </label>
          {x && <Num label="Largest X" value={x.max ?? null} min={0} max={99} disabled={disabled} onChange={(n) => setX({ ...x, max: Math.max(0, Math.min(99, Math.round(n))) })} />}
          {x && <small className="muted">The player picks X when using it. Steps can use X as an amount (From: X).</small>}
        </>
      )}
    </div>
  );
}

/** Quick checks shown before saving; the core validates everything on save. */
export function abilityHints(a: Ability): string[] {
  const out: string[] = [];
  if (a.steps.length === 0) out.push("Add at least one step.");
  const keys = new Set<string>();
  for (const t of a.targets ?? []) {
    if (!/^[a-z0-9_]{1,40}$/.test(t.key) || ["this", "controller", "opponent", "trigger", "triggerplayer", "each"].includes(t.key)) out.push(`Target name "${t.key}" must use a-z, 0-9 and _ and not be a reserved word.`);
    if (keys.has(t.key)) out.push(`Two targets are called "${t.key}".`);
    keys.add(t.key);
  }
  for (const k of decisionKeys(a.steps)) {
    if (keys.has(k)) out.push(`Two targets or decisions are called "${k}".`);
    keys.add(k);
  }
  for (const s of allSteps(a.steps)) {
    if (s.do === "chooseOne" && s.options.some((o) => !o.label.trim())) out.push('Every "choose one" option needs a label.');
    if (s.do === "may" && s.steps.length === 0 && !(s.else ?? []).length) out.push('A "you may" step needs at least one step.');
    if (s.do === "randomTable" && s.rows.some((r) => !r.label.trim())) out.push("Every row of a random table needs a name.");
    if (s.do === "vote" && s.options.some((o) => !o.label.trim())) out.push("Every option of a vote needs a name.");
    if (s.do === "secretPick" && s.pick.kind === "option" && s.pick.options.some((o) => !o.label.trim())) out.push("Every option of a secret pick needs a name.");
    if (s.do === "bid" && s.then.length === 0 && !(s.else ?? []).length) out.push('A "players bid" step needs at least one step.');
    if (s.do === "repeat" && s.steps.length === 0) out.push('A "repeat" step needs at least one step.');
    if (s.do === "later" && s.steps.length === 0) out.push('A "do something later" step needs at least one step.');
    if ((s.do === "rollDice" || s.do === "remember") && !s.key) out.push(s.do === "remember" ? "What a card remembers needs a name." : "A dice roll needs a result name.");
  }
  return out;
}

export function AbilityForm({ value, onChange, snap, keywordParams, disabled, ctx }: { value: Ability; onChange: (a: Ability) => void; snap: SetupSnapshot; keywordParams?: KeywordParam[]; disabled?: boolean; ctx: DescribeContext }) {
  const lib = useEffectLibrary();
  const cards = useCardOptions();
  const ongoing = value.trigger.event === "ongoing";
  const targets = value.targets ?? [];
  // Several changes can happen in one click (a new target, then the step
  // that uses it); each builds on the latest ability, not the rendered one.
  const latest = useRef(value);
  latest.current = value;
  const commit = (a: Ability) => {
    latest.current = a;
    onChange(a);
  };
  const addTarget = (t: Omit<TargetSpec, "key">) => {
    const list = latest.current.targets ?? [];
    const key = nextKey(list);
    commit({ ...latest.current, targets: [...list, { key, ...t }] });
    return key;
  };
  const newKey = (prefix: string) => {
    const used = new Set([...(latest.current.targets ?? []).map((t) => t.key), ...decisionKeys(latest.current.steps), ...resultKeys(latest.current.steps)]);
    let n = 1;
    while (used.has(`${prefix}${n}`)) n++;
    return `${prefix}${n}`;
  };
  // This ability's own names, and what the card's other abilities remember.
  const outer = useAbilityNames();
  const inState = outer.state;
  const names = { state: inState, boss: outer.boss, results: resultKeys(value.steps), memory: [...new Set([...outer.memory, ...memoryKeys([value])])] };
  const scope: StepScope = { won: [], shown: [], state: inState, memory: names.memory, snap, effects: lib.effects, loading: lib.loading, targets, keywordParams, cards, ongoing, inEach: false, decide: true, depth: 0, ctx, addTarget, newKey };
  const preview = describeAbility(value, ctx);
  const hints = abilityHints(value);
  return (
    <AbilityNamesContext.Provider value={names}>
    <div className="stack ability-form">
      <label>
        Name (optional)
        <input value={value.name ?? ""} maxLength={60} disabled={disabled} onChange={(e) => onChange({ ...value, name: e.target.value })} />
      </label>
      <fieldset className="ability-block">
        <legend>When</legend>
        <TriggerEditor
          value={value.trigger}
          snap={snap}
          disabled={disabled}
          onChange={(trigger) =>
            onChange({
              ...value,
              trigger,
              cost: trigger.event === "activated" ? value.cost : undefined,
              combat: trigger.event === "activated" ? value.combat : undefined,
              worksIn: trigger.event === "activated" || trigger.event === "ongoing" ? undefined : value.worksIn,
            })
          }
        />
        {value.trigger.event !== "activated" && value.trigger.event !== "ongoing" && !inState && !triggerAboutItself(value.trigger) && (
          <Pick
            label="Works while this card is in"
            value={value.worksIn ?? ""}
            empty="Any play zone"
            options={zoneOptions(snap)}
            disabled={disabled}
            onChange={(z) => onChange({ ...value, worksIn: z || undefined })}
          />
        )}
        {value.trigger.event !== "ongoing" && (
          <div className="row wrap">
            <Pick
              label="Use limit"
              value={value.limit ? (value.limit.per ?? "turn") : ""}
              empty="No limit"
              options={[
                { value: "turn", label: "Per turn" },
                { value: "game", label: "Per game" },
              ]}
              disabled={disabled}
              onChange={(per) => onChange({ ...value, limit: per ? { ...value.limit, per: per as "turn" | "game", count: value.limit?.count ?? 1 } : undefined })}
            />
            {value.limit && (
              <>
                <Num label="Times" value={value.limit.count ?? 1} min={1} max={99} disabled={disabled} onChange={(count) => onChange({ ...value, limit: { ...value.limit, count: Math.max(1, Math.min(99, count)) } })} />
                {!inState && <label className="check">
                  <input type="checkbox" checked={!!value.limit.byName} disabled={disabled} onChange={(e) => onChange({ ...value, limit: { ...value.limit, byName: e.target.checked || undefined } })} />
                  Shared by every copy of the card
                </label>}
              </>
            )}
          </div>
        )}
        {value.trigger.event === "activated" && (
          <>
            <p className="muted small">Cost to activate</p>
            <CostEditor value={value.cost} snap={snap} disabled={disabled} allowX onChange={(cost) => onChange({ ...value, cost })} />
            <Pick
              label="Combat"
              value={value.combat ?? ""}
              options={COMBAT_ROLES}
              disabled={disabled}
              onChange={(c) => onChange({ ...value, combat: (c || undefined) as CombatRole | undefined })}
            />
            {value.combat && <p className="muted small">Game setup › Rules › Combat decides whether this attack may be used.</p>}
          </>
        )}
      </fieldset>
      <fieldset className="ability-block">
        <legend>If</legend>
        {value.condition ? (
          <ConditionEditor
            value={value.condition}
            snap={snap}
            mode="ability"
            disabled={disabled}
            subjects={refOptions(scope, "cards")}
            onChange={(condition) => onChange({ ...value, condition })}
            onRemove={() => onChange({ ...value, condition: undefined })}
          />
        ) : (
          <button type="button" disabled={disabled} onClick={() => onChange({ ...value, condition: defaultCondition("cardCount", snap) })}>
            Add a condition
          </button>
        )}
      </fieldset>
      <fieldset className="ability-block">
        <legend>Choose</legend>
        <TargetsEditor value={targets} snap={snap} ctx={ctx} ongoing={ongoing} disabled={disabled} onChange={(t) => onChange({ ...value, targets: t.length ? t : undefined })} />
      </fieldset>
      <fieldset className="ability-block">
        <legend>Do</legend>
        <StepsEditor steps={value.steps} scope={scope} disabled={disabled} onChange={(steps) => commit({ ...latest.current, steps })} />
        {value.trigger.event !== "ongoing" && !inState && (
          <label className="check">
            <input type="checkbox" checked={!!value.tapAfter} disabled={disabled} onChange={(e) => onChange({ ...value, tapAfter: e.target.checked || undefined })} />
            Then tap this card (after it resolves, even if it was not paid as a cost)
          </label>
        )}
      </fieldset>
      <div className="ability-preview">
        <p aria-label="Ability preview">{preview}</p>
        <label>
          Card text for this ability (optional)
          <textarea rows={2} value={value.text ?? ""} maxLength={2000} disabled={disabled} placeholder={preview} onChange={(e) => onChange({ ...value, text: e.target.value || undefined })} />
        </label>
        <button type="button" disabled={disabled} onClick={() => onChange({ ...value, text: preview })}>
          Use the preview as text
        </button>
      </div>
      {hints.length > 0 && (
        <ul className="notice notice-warning small" aria-label="Ability problems">
          {hints.map((h) => (
            <li key={h}>{h}</li>
          ))}
        </ul>
      )}
    </div>
    </AbilityNamesContext.Provider>
  );
}

/** The rules text of the card being edited, for the assistant. */
function cardText(edited: ReturnType<typeof useEditedCard>, snap: SetupSnapshot) {
  const type = snap.cardTypes.find((t) => t.id === edited?.draft.cardTypeId);
  const texts = (type?.data.fields ?? []).filter((f) => f.kind === "longText").map((f) => edited?.draft.values[f.id]);
  // The back of a card has its own text, which is not in the draft's fields.
  if (edited?.back) return { name: edited.draft.name, type: type?.name ?? "", text: "" };
  return { name: edited?.draft.name ?? "", type: type?.name ?? "", text: texts.find((t): t is string => typeof t === "string" && !!t.trim()) ?? "" };
}

/** A list of abilities with previews; each opens into the builder. */
export function AbilityListEditor({ value, onChange, snap, keywordParams, disabled, label = "Abilities" }: { value: Ability[]; onChange: (a: Ability[]) => void; snap: SetupSnapshot; keywordParams?: KeywordParam[]; disabled?: boolean; label?: string }) {
  const lib = useEffectLibrary();
  const cards = useCardOptions();
  const [open, setOpen] = useState<string | null>(null);
  const [adding, setAdding] = useState<"copy" | "shared" | "library" | "text" | null>(null);
  const [sharing, setSharing] = useState<Ability | null>(null);
  const shared = useSharedAbilities(snap);
  const edited = useEditedCard();
  const add = (a: Ability) => {
    onChange([...value, a]);
    setOpen(a.id);
    setAdding(null);
  };
  const toggle = (what: "copy" | "shared") => setAdding(adding === what ? null : what);
  const ctx: DescribeContext = useMemo(() => ({ snap, library: lib.effects, params: keywordParams, cardNames: Object.fromEntries(cards.map((c) => [c.value, c.label])) }), [snap, lib.effects, keywordParams, cards]);
  const { state: inState, boss } = useAbilityNames();
  const names = useMemo(() => ({ state: inState, boss, results: [], memory: memoryKeys(value) }), [value, inState, boss]);
  return (
    <AbilityNamesContext.Provider value={names}>
    <div className="stack ability-list" role="group" aria-label={label}>
      {lib.error && <p className="notice notice-warning small">Effects could not be loaded: {lib.error}</p>}
      {value.length === 0 && <p className="muted small">No abilities yet.</p>}
      {value.map((a, i) => {
        const isOpen = open === a.id;
        // A link to a shared ability this project does not have means nothing.
        const original = a.link ? shared.find((s) => s.id === a.link) : undefined;
        return (
          <div key={a.id || i} className="ability-item">
            <div className="row wrap ability-head">
              <button type="button" className="link" aria-expanded={isOpen} onClick={() => setOpen(isOpen ? null : a.id)}>
                {isOpen ? "▾" : "▸"} {a.name || `Ability ${i + 1}`}
              </button>
              {original && (
                <span className="badge" title="Used by many cards. Editing it changes all of them.">
                  Shared
                </span>
              )}
              <MoveButtons index={i} length={value.length} label="ability" disabled={disabled} onMove={(x, y) => onChange(moveItem(value, x, y))} />
              <button type="button" className="link" disabled={disabled} onClick={() => onChange([...value.slice(0, i + 1), { ...unlinked(structuredClone(a)), id: newId(), name: a.name ? `${a.name} copy` : "" }, ...value.slice(i + 1)])}>
                Duplicate
              </button>
              {!original && !inState && (
                <button type="button" className="link" disabled={disabled} title="Use this ability on many cards and edit it in one place" onClick={() => setSharing(a)}>
                  Share…
                </button>
              )}
              <button type="button" className="link danger-text" disabled={disabled} onClick={() => onChange(value.filter((_, j) => j !== i))}>
                Remove
              </button>
            </div>
            <AbilityFindings id={a.id} />
            {!isOpen && <p className="small ability-summary">{(original ?? a).text || describeAbility(original ?? a, ctx)}</p>}
            {isOpen && original && <LinkedAbility value={a} shared={original} snap={snap} ctx={ctx} disabled={disabled} onChange={(n) => onChange(value.map((x, j) => (j === i ? n : x)))} />}
            {isOpen && !original && <AbilityForm value={a} snap={snap} keywordParams={keywordParams} disabled={disabled} ctx={ctx} onChange={(n) => onChange(value.map((x, j) => (j === i ? unlinked(n) : x)))} />}
            {isOpen && <TryAbility id={a.id} snap={snap} />}
          </div>
        );
      })}
      <div>
        <button
          type="button"
          disabled={disabled || value.length >= 20}
          onClick={() => {
            const a = inState ? { ...newAbility(), trigger: forState({ event: "turnStarts", whose: "self" }, boss) } : newAbility();
            onChange([...value, a]);
            setOpen(a.id);
          }}
        >
          Add ability
        </button>{" "}
        {!inState && (
          <>
        <button type="button" disabled={disabled || value.length >= 20} onClick={() => setAdding("library")}>
          Ability library…
        </button>{" "}
        {!keywordParams && (
          <>
            <button type="button" disabled={disabled || value.length >= 20} title="The assistant plugin reads the card's text" onClick={() => setAdding("text")}>
              From text…
            </button>{" "}
          </>
        )}
        <button type="button" aria-expanded={adding === "shared"} disabled={disabled || value.length >= 20} onClick={() => toggle("shared")}>
          Use a shared ability…
        </button>{" "}
        <button type="button" aria-expanded={adding === "copy"} disabled={disabled || value.length >= 20} onClick={() => toggle("copy")}>
          Copy ability from…
        </button>
          </>
        )}
      </div>
      {adding === "library" && <LibraryDialog snap={snap} ctx={ctx} cards={cards} onClose={() => setAdding(null)} onAdd={(a) => add({ ...a, id: newId() })} />}
      {adding === "text" && (
        <FromTextDialog
          snap={snap}
          ctx={ctx}
          cards={cards}
          card={cardText(edited, snap)}
          room={20 - value.length}
          onClose={() => setAdding(null)}
          onAdd={(list) => {
            onChange([...value, ...list.map((a) => ({ ...a, id: newId() }))]);
            setAdding(null);
          }}
        />
      )}
      {adding === "shared" && <UseSharedAbility list={shared} ctx={ctx} onCancel={() => setAdding(null)} onUse={(a) => add(linkedCopy(a, newId()))} />}
      {sharing && (
        <SharedAbilityDialog
          start={{ ...unlinked(structuredClone(sharing)), id: newId() }}
          snap={snap}
          isNew
          onClose={() => setSharing(null)}
          onSaved={(s) => {
            onChange(value.map((x) => (x.id === sharing.id ? linkedCopy(s, x.id) : x)));
            setSharing(null);
          }}
        />
      )}
      {adding === "copy" && (
        <CopyAbilityFrom
          snap={snap}
          ctx={ctx}
          onCancel={() => setAdding(null)}
          onCopy={(a) => add({ ...unlinked(structuredClone(a)), id: newId() })}
        />
      )}
    </div>
    </AbilityNamesContext.Provider>
  );
}

/** Every ability written on a card, from all of its Abilities fields. */
function abilitiesOf(snap: SetupSnapshot, card: Card): Ability[] {
  const type = snap.cardTypes.find((t) => t.id === card.cardTypeId);
  return (type?.data.fields ?? []).filter((f) => f.kind === "abilities").flatMap((f) => (Array.isArray(card.values[f.id]) ? (card.values[f.id] as Ability[]) : []));
}

/** Pick a card, then one of its abilities, and add a copy of it here. The card list is fetched when this opens. */
function CopyAbilityFrom({ snap, ctx, onCopy, onCancel }: { snap: SetupSnapshot; ctx: DescribeContext; onCopy: (a: Ability) => void; onCancel: () => void }) {
  const { cards, refresh } = useProjectCards();
  const withAbilities = useMemo(() => cards.map((c) => ({ card: c, abilities: abilitiesOf(snap, c) })).filter((x) => x.abilities.length > 0), [cards, snap]);
  const [cardId, setCardId] = useState("");
  const [index, setIndex] = useState(0);
  const picked = withAbilities.find((x) => x.card.id === cardId);
  const short = (t: string) => (t.length > 80 ? `${t.slice(0, 79)}…` : t);
  return (
    <fieldset className="ability-block stack" aria-label="Copy ability from another card">
      <legend>Copy ability from another card</legend>
      {withAbilities.length === 0 ? (
        <p className="muted small">No cards with abilities yet.</p>
      ) : (
        <>
          <Pick
            label="Card"
            value={cardId}
            options={withAbilities.map((x) => ({ value: x.card.id, label: `${x.card.name} (${x.abilities.length})` }))}
            onChange={(v) => {
              setCardId(v);
              setIndex(0);
            }}
          />
          {picked && (
            <Pick
              label="Ability"
              value={String(index)}
              options={picked.abilities.map((a, i) => ({ value: String(i), label: short(a.name ? `${a.name}: ${a.text || describeAbility(a, ctx)}` : a.text || describeAbility(a, ctx)) }))}
              onChange={(v) => setIndex(Number(v))}
            />
          )}
          {picked?.abilities[index] && <p className="small ability-summary">{picked.abilities[index].text || describeAbility(picked.abilities[index], ctx)}</p>}
        </>
      )}
      <div className="row wrap">
        <button type="button" disabled={!picked?.abilities[index]} onClick={() => picked?.abilities[index] && onCopy(picked.abilities[index])}>
          Copy this ability
        </button>
        <button type="button" className="link" onClick={refresh}>
          Refresh card list
        </button>
        <button type="button" className="link" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </fieldset>
  );
}
