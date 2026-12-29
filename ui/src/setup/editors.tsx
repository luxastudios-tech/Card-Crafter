// Editors for each kind of setup item. Each takes the item's data document
// and reports changes; saving is handled by the surrounding tab.
import type {
  Asset,
  CardSetData,
  CardTypeData,
  ElementData,
  FieldDef,
  FieldKind,
  KeywordData,
  KeywordKind,
  KeywordParam,
  KeywordParamKind,
  PlayFace,
  RarityData,
  RequirementData,
  ResourceData,
  SetupSnapshot,
} from "../api/types";
import { ConditionEditor } from "./ConditionEditor";
import { Check, ColorInput, IconPicker, MoveButtons, NumberInput, moveItem } from "./controls";
import { FIELD_KIND_LABELS, SELECTABLE_FIELD_KINDS, slugify } from "./format";
import { AbilityListEditor } from "../effects/AbilityEditor";
import { PaymentEditor } from "./PaymentEditor";
import { KeywordsInput } from "../cards/FieldInput";
import { TypeVisualsEditor } from "../vfx/TypeVisualsEditor";
import { termFor } from "../table/terms";
import { assetUrl } from "../api/client";

export interface EditorProps<D> {
  data: D;
  onChange: (d: D) => void;
  snap: SetupSnapshot;
  assets: Asset[];
  selfId: string | null;
  disabled?: boolean;
}

function Description({ value, onChange, disabled }: { value: string; onChange: (v: string) => void; disabled?: boolean }) {
  return (
    <label>
      Description
      <textarea rows={2} value={value} onChange={(e) => onChange(e.target.value)} disabled={disabled} maxLength={5000} />
    </label>
  );
}

// ------------------------------------------------------------------ rarity

export const emptyRarity = (): RarityData => ({ color: "#8a8f98" });

export function RarityEditor({ data, onChange, assets, disabled }: EditorProps<RarityData>) {
  return (
    <>
      <div className="row wrap">
        <ColorInput label="Color" value={data.color} onChange={(color) => onChange({ ...data, color })} disabled={disabled} />
        <IconPicker value={data.iconAssetId ?? null} assets={assets} onChange={(iconAssetId) => onChange({ ...data, iconAssetId })} disabled={disabled} />
      </div>
      {data.iconAssetId && (
        <div className="row">
          <RarityIconPreview assetId={data.iconAssetId} color={data.color} />
          <p className="muted small">
            Rarity symbols on cards draw this icon&apos;s shape in one solid color, the rarity color. Transparent parts of the image (like eye sockets) stay
            see-through. In the template designer, tick &quot;Use the card&apos;s rarity icon&quot; on a shape to use it.
          </p>
        </div>
      )}
    </>
  );
}

/** The icon's silhouette filled with the rarity color, as cards draw it. */
function RarityIconPreview({ assetId, color }: { assetId: string; color: string }) {
  const url = assetUrl(assetId);
  return (
    <span
      role="img"
      aria-label="Rarity icon preview"
      style={{
        display: "inline-block",
        flex: "none",
        width: 40,
        height: 40,
        backgroundColor: color,
        WebkitMaskImage: `url("${url}")`,
        maskImage: `url("${url}")`,
        WebkitMaskSize: "contain",
        maskSize: "contain",
        WebkitMaskRepeat: "no-repeat",
        maskRepeat: "no-repeat",
        WebkitMaskPosition: "center",
        maskPosition: "center",
      }}
    />
  );
}

// ------------------------------------------------------------------ set

export const emptyCardSet = (): CardSetData => ({ color: "#495057" });

export function CardSetEditor({ data, onChange, snap, assets, selfId, disabled }: EditorProps<CardSetData>) {
  const word = termFor(snap.rules.terms, "cardSet");
  return (
    <>
      <div className="row wrap">
        <label>
          Code
          <input aria-label={`${word} code`} value={data.code ?? ""} maxLength={8} placeholder="e.g. S1" disabled={disabled} onChange={(e) => onChange({ ...data, code: e.target.value.toUpperCase() || undefined })} />
        </label>
        <ColorInput label="Color" value={data.color} onChange={(color) => onChange({ ...data, color })} disabled={disabled} />
        <IconPicker value={data.iconAssetId ?? null} assets={assets} onChange={(iconAssetId) => onChange({ ...data, iconAssetId: iconAssetId ?? undefined })} disabled={disabled} />
      </div>
      <p className="muted small">
        The icon is the {word.toLowerCase()} symbol drawn on its cards by a template&apos;s Set symbol. Without an icon the code is shown. The color is used for the code, and in
        lists.
      </p>
      <Description value={data.description ?? ""} onChange={(description) => onChange({ ...data, description: description || undefined })} disabled={disabled} />
      {selfId && <SetPacksNote snap={snap} setId={selfId} word={word} />}
    </>
  );
}

function SetPacksNote({ snap, setId, word }: { snap: SetupSnapshot; setId: string; word: string }) {
  const packs = (snap.rules.packs?.packs ?? []).filter((p) => p.setId === setId || p.filter?.setIds?.includes(setId));
  const w = word.toLowerCase();
  return (
    <p className="muted small" data-testid="set-packs">
      {packs.length === 0
        ? `No card pack draws from this ${w} yet. Make one on the Card packs tab and choose this ${w} as its contents.`
        : `Card packs that draw from this ${w}: ${packs.map((p) => p.name).join(", ")}.`}
    </p>
  );
}

// ----------------------------------------------------------------- element

export const emptyElement = (): ElementData => ({ description: "", color: "#e4572e", iconAssetId: null, relations: {} });
const RELATION_PRESETS = ["strong", "weak", "immune", "resists"];

export function ElementEditor({ data, onChange, snap, assets, selfId, disabled }: EditorProps<ElementData>) {
  const others = snap.elements.filter((e) => e.id !== selfId);
  const pool = data.pool ?? { starting: 0, max: null };
  return (
    <>
      <div className="row wrap">
        <ColorInput label="Color" value={data.color} onChange={(color) => onChange({ ...data, color })} disabled={disabled} />
        <IconPicker value={data.iconAssetId} assets={assets} onChange={(iconAssetId) => onChange({ ...data, iconAssetId })} disabled={disabled} />
      </div>
      <Description value={data.description} onChange={(description) => onChange({ ...data, description })} disabled={disabled} />
      <fieldset>
        <legend>Interactions with other elements</legend>
        <p className="muted small">
          Describe how this element relates to others, for example &quot;strong&quot; or &quot;weak&quot;. What each word does in play is decided by your
          effects and rules later. Leave blank for no interaction.
        </p>
        {others.length === 0 && <p className="muted small">Add more elements to set interactions.</p>}
        <datalist id="relation-presets">
          {RELATION_PRESETS.map((p) => (
            <option key={p} value={p} />
          ))}
        </datalist>
        <table className="table compact">
          <tbody>
            {others.map((o) => (
              <tr key={o.id}>
                <td>Against {o.name}</td>
                <td>
                  <input
                    list="relation-presets"
                    aria-label={`Interaction against ${o.name}`}
                    value={data.relations[o.id] ?? ""}
                    maxLength={24}
                    disabled={disabled}
                    onChange={(e) => {
                      const relations = { ...data.relations };
                      if (e.target.value.trim()) relations[o.id] = e.target.value;
                      else delete relations[o.id];
                      onChange({ ...data, relations });
                    }}
                  />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </fieldset>
      <fieldset>
        <legend>Element pool</legend>
        <p className="muted small">
          Used when element costs are paid from pools (see Element costs in Rules). Abilities fill pools with the &quot;Change an element pool&quot; effect.
        </p>
        <label>
          Pay with
          <select aria-label="Pay this element with" value={data.backingResourceId ?? ""} disabled={disabled} onChange={(e) => onChange({ ...data, backingResourceId: e.target.value || undefined })}>
            <option value="">Its own pool</option>
            {snap.resources.map((r) => (
              <option key={r.id} value={r.id}>
                The {r.name} resource
              </option>
            ))}
          </select>
        </label>
        {!data.backingResourceId && (
          <div className="row wrap">
            <NumberInput label="Starting amount" value={pool.starting} min={0} disabled={disabled} onChange={(v) => onChange({ ...data, pool: { ...pool, starting: v ?? 0 } })} />
            <NumberInput label="Maximum (blank = none)" value={pool.max} allowEmpty min={0} disabled={disabled} onChange={(max) => onChange({ ...data, pool: { ...pool, max } })} />
            <label>
              Empties
              <select aria-label="Pool empties" value={pool.emptyAtPhase ?? ""} disabled={disabled} onChange={(e) => onChange({ ...data, pool: { ...pool, emptyAtPhase: e.target.value || undefined } })}>
                <option value="">Never</option>
                {snap.rules.phases.map((p) => (
                  <option key={p.id} value={p.id}>
                    At the start of {p.name} (active player)
                  </option>
                ))}
              </select>
            </label>
          </div>
        )}
      </fieldset>
    </>
  );
}

// ---------------------------------------------------------------- resource

export const emptyResource = (): ResourceData => ({
  description: "",
  color: "#3b82f6",
  iconAssetId: null,
  startingValue: 0,
  minValue: 0,
  maxValue: null,
  generation: { perTurn: 0, phase: "", resetEachTurn: false },
});

export function ResourceEditor({ data, onChange, snap, assets, disabled }: EditorProps<ResourceData>) {
  const gen = data.generation;
  return (
    <>
      <div className="row wrap">
        <ColorInput label="Color" value={data.color} onChange={(color) => onChange({ ...data, color })} disabled={disabled} />
        <IconPicker value={data.iconAssetId} assets={assets} onChange={(iconAssetId) => onChange({ ...data, iconAssetId })} disabled={disabled} />
      </div>
      <Description value={data.description} onChange={(description) => onChange({ ...data, description })} disabled={disabled} />
      <div className="row wrap">
        <NumberInput label="Starting value" value={data.startingValue} disabled={disabled} onChange={(v) => onChange({ ...data, startingValue: v ?? 0 })} />
        <NumberInput label="Minimum" value={data.minValue} disabled={disabled} onChange={(v) => onChange({ ...data, minValue: v ?? 0 })} />
        <NumberInput label="Maximum" value={data.maxValue} allowEmpty disabled={disabled} onChange={(v) => onChange({ ...data, maxValue: v })} />
      </div>
      <fieldset>
        <legend>Generation</legend>
        <div className="row wrap">
          <NumberInput label="Gained each turn" value={gen.perTurn} disabled={disabled} onChange={(v) => onChange({ ...data, generation: { ...gen, perTurn: v ?? 0 } })} />
          <label>
            During phase
            <select value={gen.phase} disabled={disabled} onChange={(e) => onChange({ ...data, generation: { ...gen, phase: e.target.value } })}>
              <option value="">First phase of the turn</option>
              {snap.rules.phases.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
              {gen.phase && !snap.rules.phases.some((p) => p.id === gen.phase) && <option value={gen.phase}>{gen.phase} (missing)</option>}
            </select>
          </label>
          <Check label="Unspent amount is lost each turn" checked={gen.resetEachTurn} disabled={disabled} onChange={(resetEachTurn) => onChange({ ...data, generation: { ...gen, resetEachTurn } })} />
        </div>
      </fieldset>
    </>
  );
}

// ----------------------------------------------------------------- keyword

export const emptyKeyword = (): KeywordData => ({ description: "", reminderText: "", kind: "passive", behavior: null });

const PARAM_KINDS: { value: KeywordParamKind; label: string }[] = [
  { value: "number", label: "Number" },
  { value: "text", label: "Text" },
  { value: "choice", label: "Choice" },
  { value: "element", label: "Element" },
  { value: "resource", label: "Resource" },
  { value: "cardType", label: "Card type" },
];

function KeywordParamsEditor({ value, onChange, disabled }: { value: KeywordParam[]; onChange: (p: KeywordParam[]) => void; disabled?: boolean }) {
  const set = (i: number, p: KeywordParam) => onChange(value.map((x, j) => (j === i ? p : x)));
  return (
    <div className="stack" role="group" aria-label="Keyword values">
      {value.length === 0 && <p className="muted small">No values. Add one so cards can say, for example, {"{Cheaper 2}"}.</p>}
      {value.map((p, i) => (
        <div key={i} className="row wrap">
          <label>
            Label
            <input value={p.label} maxLength={40} disabled={disabled} onChange={(e) => set(i, { ...p, label: e.target.value, key: p.key || slugify(e.target.value, "value") })} />
          </label>
          <label>
            Key
            <input className="narrow mono" value={p.key} maxLength={40} disabled={disabled} onChange={(e) => set(i, { ...p, key: e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, "_") })} />
          </label>
          <label>
            Kind
            <select value={p.kind} disabled={disabled} onChange={(e) => set(i, { key: p.key, label: p.label, kind: e.target.value as KeywordParamKind })}>
              {PARAM_KINDS.map((k) => (
                <option key={k.value} value={k.value}>
                  {k.label}
                </option>
              ))}
            </select>
          </label>
          {p.kind === "number" && (
            <>
              <NumberInput label="Default" value={typeof p.default === "number" ? p.default : null} allowEmpty disabled={disabled} onChange={(n) => set(i, { ...p, default: n ?? undefined })} />
              <NumberInput label="Min" value={p.min ?? null} allowEmpty disabled={disabled} onChange={(n) => set(i, { ...p, min: n ?? undefined })} />
              <NumberInput label="Max" value={p.max ?? null} allowEmpty disabled={disabled} onChange={(n) => set(i, { ...p, max: n ?? undefined })} />
            </>
          )}
          {p.kind === "choice" && (
            <label>
              Options
              <input value={(p.options ?? []).join(", ")} disabled={disabled} placeholder="one, two" onChange={(e) => set(i, { ...p, options: e.target.value.split(",").map((x) => x.trim()).filter(Boolean) })} />
            </label>
          )}
          {(p.kind === "text" || p.kind === "choice") && (
            <label>
              Default
              <input className="narrow" value={typeof p.default === "string" ? p.default : ""} disabled={disabled} onChange={(e) => set(i, { ...p, default: e.target.value || undefined })} />
            </label>
          )}
          <MoveButtons index={i} length={value.length} label="value" disabled={disabled} onMove={(a, b) => onChange(moveItem(value, a, b))} />
          <button type="button" className="link danger-text" disabled={disabled} onClick={() => onChange(value.filter((_, j) => j !== i))}>
            Remove
          </button>
        </div>
      ))}
      <div>
        <button type="button" disabled={disabled || value.length >= 10} onClick={() => onChange([...value, { key: `value${value.length + 1}`, label: "Amount", kind: "number", default: 1 }])}>
          Add value
        </button>
      </div>
    </div>
  );
}

/** A keyword that lets cards have more (or fewer) copies in a deck than the deck rules allow. */
function DeckCopiesEditor({ data, onChange, disabled }: { data: KeywordData; onChange: (d: KeywordData) => void; disabled?: boolean }) {
  const dc = data.deckCopies ?? null;
  const numbers = (data.parameters ?? []).filter((p) => p.kind === "number");
  const mode = !dc ? "rules" : dc.param ? "param" : dc.copies == null ? "any" : "fixed";
  const set = (next: KeywordData["deckCopies"]) => onChange({ ...data, deckCopies: next ?? undefined });
  return (
    <fieldset className="ability-block">
      <legend>Copies in a deck</legend>
      <div className="row wrap">
        <label>
          Cards with this keyword can be in a deck
          <select
            aria-label="Copies in a deck"
            value={mode}
            disabled={disabled}
            onChange={(e) => {
              const m = e.target.value;
              if (m === "rules") set(null);
              else if (m === "any") set({});
              else if (m === "fixed") set({ copies: 20 });
              else set({ param: numbers[0]?.key });
            }}
          >
            <option value="rules">As often as the deck rules allow</option>
            <option value="any">Any number of times (up to 99)</option>
            <option value="fixed">A set number of times</option>
            {numbers.length > 0 && <option value="param">As many times as the card&apos;s value says</option>}
          </select>
        </label>
        {mode === "fixed" && (
          <label>
            Copies
            <input type="number" className="narrow" min={0} max={99} aria-label="Copies allowed" value={dc?.copies ?? ""} disabled={disabled} onChange={(e) => set({ copies: Math.max(0, Math.min(99, Math.round(Number(e.target.value) || 0))) })} />
          </label>
        )}
        {mode === "param" && (
          <label>
            Value
            <select aria-label="Copies come from the value" value={dc?.param ?? ""} disabled={disabled} onChange={(e) => set({ ...dc, param: e.target.value })}>
              {numbers.map((p) => (
                <option key={p.key} value={p.key}>
                  {p.label || p.key}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      {mode !== "rules" && <p className="muted small">This replaces every other copy limit (the game&apos;s, the card type&apos;s and the rarity&apos;s) for cards that have the keyword, for example {"{Swarm 20}"} lets a Rat be in a deck 20 times.</p>}
    </fieldset>
  );
}

export function KeywordEditor({ data, onChange, snap, disabled }: EditorProps<KeywordData>) {
  const params = data.parameters ?? [];
  return (
    <>
      <label>
        Kind
        <select value={data.kind} disabled={disabled} onChange={(e) => onChange({ ...data, kind: e.target.value as KeywordKind })}>
          <option value="passive">Passive (always on)</option>
          <option value="triggered">Triggered (reacts to an event)</option>
          <option value="activated">Activated (the player uses it)</option>
        </select>
      </label>
      <label>
        Reminder text
        <input value={data.reminderText} maxLength={200} disabled={disabled} onChange={(e) => onChange({ ...data, reminderText: e.target.value })} placeholder="Short text shown on cards" />
      </label>
      <Description value={data.description} onChange={(description) => onChange({ ...data, description })} disabled={disabled} />
      <label>
        Cards with this keyword are played
        <select aria-label="Keyword play face" value={data.playFace ?? ""} disabled={disabled} onChange={(e) => onChange({ ...data, playFace: e.target.value ? (e.target.value as PlayFace) : undefined })}>
          <option value="">As their card type says</option>
          <option value="up">Face up</option>
          <option value="down">Face down</option>
          <option value="choice">Face up or face down, as the player chooses</option>
        </select>
      </label>
      <label>
        Status group (optional)
        <input value={data.statusGroup ?? ""} maxLength={40} disabled={disabled} placeholder="For example: Condition" onChange={(e) => onChange({ ...data, statusGroup: e.target.value || undefined })} />
        <span className="muted small">Keywords in the same group replace each other when an effect gives one, so a card has only one of them at a time.</span>
      </label>
      <fieldset className="ability-block">
        <legend>Values per card</legend>
        <KeywordParamsEditor value={params} disabled={disabled} onChange={(p) => onChange({ ...data, parameters: p.length ? p : undefined })} />
      </fieldset>
      <DeckCopiesEditor data={data} onChange={onChange} disabled={disabled} />
      <fieldset className="ability-block">
        <legend>Behavior</legend>
        <p className="muted small">What the keyword does on every card that has it, in the keywords field or written as {"{Keyword}"} in card text. Without a behavior, it is a label only.</p>
        <AbilityListEditor label="Behavior" value={data.behavior ?? []} snap={snap} keywordParams={params} disabled={disabled} onChange={(b) => onChange({ ...data, behavior: b.length ? b : null })} />
      </fieldset>
    </>
  );
}

// ------------------------------------------------------------- requirement

export const emptyRequirement = (snap: SetupSnapshot): RequirementData => ({
  description: "",
  condition: { type: "resourceCost", resourceId: snap.resources[0]?.id ?? "", amount: null },
});

export function RequirementEditor({ data, onChange, snap, disabled }: EditorProps<RequirementData>) {
  return (
    <>
      <Description value={data.description} onChange={(description) => onChange({ ...data, description })} disabled={disabled} />
      <ConditionEditor value={data.condition} snap={snap} disabled={disabled} onChange={(condition) => onChange({ ...data, condition })} />
      <p className="muted small">Matches check requirements when a card is played and explain which condition failed.</p>
    </>
  );
}

// --------------------------------------------------------------- card type

export const emptyCardType = (): CardTypeData => ({
  description: "",
  color: "#7c5cff",
  fields: [{ id: "text", label: "Rules text", kind: "longText", required: false }],
  requirementIds: [],
  restrictions: { maxCopiesPerDeck: null, playZones: [] },
});

function newField(existing: FieldDef[]): FieldDef {
  let n = existing.length + 1;
  while (existing.some((f) => f.id === `field_${n}`)) n++;
  return { id: `field_${n}`, label: `Field ${n}`, kind: "text", required: false };
}

function DefaultInput({ field, onChange, snap, disabled }: { field: FieldDef; onChange: (v: unknown) => void; snap: SetupSnapshot; disabled?: boolean }) {
  const v = field.default;
  const common = { "aria-label": `Default for ${field.label}`, disabled };
  switch (field.kind) {
    case "text":
    case "longText":
      return <input {...common} value={typeof v === "string" ? v : ""} onChange={(e) => onChange(e.target.value || undefined)} />;
    case "number":
      return <input {...common} type="number" className="narrow" value={typeof v === "number" ? v : ""} onChange={(e) => onChange(e.target.value === "" ? undefined : Number(e.target.value))} />;
    case "boolean":
      return (
        <select {...common} value={v === undefined ? "" : v ? "yes" : "no"} onChange={(e) => onChange(e.target.value === "" ? undefined : e.target.value === "yes")}>
          <option value="">None</option>
          <option value="yes">Yes</option>
          <option value="no">No</option>
        </select>
      );
    case "choice":
      if (field.multiple) return <span className="muted small">None</span>;
      return (
        <select {...common} value={typeof v === "string" ? v : ""} onChange={(e) => onChange(e.target.value || undefined)}>
          <option value="">None</option>
          {(field.options ?? []).map((o) => (
            <option key={o}>{o}</option>
          ))}
        </select>
      );
    case "rarity":
    case "cardSet":
    case "element": {
      if (field.multiple) return <span className="muted small">None</span>;
      const list = field.kind === "rarity" ? snap.rarities : field.kind === "cardSet" ? snap.cardSets : snap.elements;
      return (
        <select {...common} value={typeof v === "string" ? v : ""} onChange={(e) => onChange(e.target.value || undefined)}>
          <option value="">None</option>
          {list.map((o) => (
            <option key={o.id} value={o.id}>
              {o.name}
            </option>
          ))}
        </select>
      );
    }
    default:
      return <span className="muted small">None</span>;
  }
}

function FieldRow({
  field,
  index,
  count,
  onChange,
  onMove,
  onRemove,
  snap,
  disabled,
}: {
  field: FieldDef;
  index: number;
  count: number;
  onChange: (f: FieldDef) => void;
  onMove: (from: number, to: number) => void;
  onRemove: () => void;
  snap: SetupSnapshot;
  disabled?: boolean;
}) {
  const setKind = (kind: FieldKind) => {
    const f: FieldDef = { id: field.id, label: field.label, kind, required: field.required };
    if (kind === "choice") f.options = ["Option 1"];
    onChange(f);
  };
  return (
    <div className="field-row">
      <div className="row wrap">
        <label>
          Label
          <input
            value={field.label}
            maxLength={60}
            disabled={disabled}
            onChange={(e) => {
              const label = e.target.value;
              const autoKey = field.id === slugify(field.label, "field") || /^field_\d+$/.test(field.id);
              onChange({ ...field, label, id: autoKey ? slugify(label, "field") : field.id });
            }}
          />
        </label>
        <label>
          Key
          <input className="mono key-input" value={field.id} maxLength={40} disabled={disabled} onChange={(e) => onChange({ ...field, id: e.target.value })} />
        </label>
        <label>
          Type
          <select value={field.kind} disabled={disabled} onChange={(e) => setKind(e.target.value as FieldKind)}>
            {(field.kind === "abilities" && !SELECTABLE_FIELD_KINDS.includes(field.kind) ? [...SELECTABLE_FIELD_KINDS, field.kind] : SELECTABLE_FIELD_KINDS).map((k) => (
              <option key={k} value={k}>
                {FIELD_KIND_LABELS[k]}
              </option>
            ))}
          </select>
        </label>
        <label>
          Default
          <DefaultInput
            field={field}
            snap={snap}
            disabled={disabled}
            onChange={(v) => {
              const f = { ...field };
              if (v === undefined) delete f.default;
              else f.default = v;
              onChange(f);
            }}
          />
        </label>
        <Check label="Required" checked={!!field.required} disabled={disabled} onChange={(required) => onChange({ ...field, required })} />
        {(field.kind === "choice" || field.kind === "element") && (
          <Check label="Several values" checked={!!field.multiple} disabled={disabled} onChange={(multiple) => onChange({ ...field, multiple, default: undefined })} />
        )}
        <span className="spacer" />
        <MoveButtons index={index} length={count} onMove={onMove} label={`field ${field.label}`} disabled={disabled} />
        <button type="button" className="link danger-text" onClick={onRemove} disabled={disabled}>
          Remove
        </button>
      </div>
      {field.kind === "choice" && (
        <label>
          Options (comma separated)
          <input
            value={(field.options ?? []).join(", ")}
            disabled={disabled}
            onChange={(e) => onChange({ ...field, options: e.target.value.split(",").map((s) => s.trim()).filter(Boolean) })}
          />
        </label>
      )}
      {field.kind === "number" && (
        <div className="row wrap">
          <NumberInput label="Minimum" value={field.min ?? null} allowEmpty disabled={disabled} onChange={(min) => onChange({ ...field, min: min ?? undefined })} />
          <NumberInput label="Maximum" value={field.max ?? null} allowEmpty disabled={disabled} onChange={(max) => onChange({ ...field, max: max ?? undefined })} />
        </div>
      )}
      {(field.kind === "text" || field.kind === "longText") && (
        <div className="row wrap">
          <NumberInput
            label="Maximum length (blank = no limit)"
            value={field.maxLength ?? null}
            allowEmpty
            min={1}
            disabled={disabled}
            onChange={(maxLength) => onChange({ ...field, maxLength: maxLength ?? undefined })}
          />
          <NumberInput
            label="Recommended length (editor warns above it)"
            value={field.recommendedLength ?? null}
            allowEmpty
            min={1}
            disabled={disabled}
            onChange={(recommendedLength) => onChange({ ...field, recommendedLength: recommendedLength ?? undefined })}
          />
        </div>
      )}
      {field.kind === "longText" && <p className="muted small">Players can write keywords in this text as {"{Keyword name}"}; they are shown in bold on the card and count as the card's keywords. The Formatting bar above the text adds bold, italics, underline, strikethrough, fonts and colors.</p>}
      {field.kind === "elementCost" && <p className="muted small">An amount per element (plus "Any"), drawn with each element's icon by the template's cost component. An amount can be X.</p>}
      {field.kind === "number" && <p className="muted small">A card can set this to X (drawn as a circled X): it is worked out when the card is played, by the card&apos;s X value field.</p>}
      {field.kind === "xValue" && <p className="muted small">How each card works out its X when it is played: the player chooses it (up to what they can pay), or it counts cards, a resource or an element pool. Number fields and costs set to X use it, and abilities can read it.</p>}
    </div>
  );
}

export function CardTypeEditor({ data, onChange, snap, disabled }: EditorProps<CardTypeData>) {
  const toggle = (list: string[], id: string) => (list.includes(id) ? list.filter((x) => x !== id) : [...list, id]);
  const setFields = (fields: FieldDef[]) => onChange({ ...data, fields });
  return (
    <>
      <div className="row wrap">
        <ColorInput label="Color" value={data.color ?? "#7c5cff"} onChange={(color) => onChange({ ...data, color })} disabled={disabled} />
        <label>
          Default template
          <select value={data.templateId ?? ""} disabled={disabled} onChange={(e) => onChange({ ...data, templateId: e.target.value || null })}>
            <option value="">None</option>
            {snap.templates.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Default back template
          <select aria-label="Default back template" value={data.backTemplateId ?? ""} disabled={disabled} onChange={(e) => onChange({ ...data, backTemplateId: e.target.value || null })}>
            <option value="">Same as the front</option>
            {snap.templates.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
      </div>
      <p className="muted small">New cards of this type are drawn with the default template. Each card can pick another one in the card editor. Cards with a back side draw it with the default back template unless they pick one.</p>
      <Description value={data.description} onChange={(description) => onChange({ ...data, description })} disabled={disabled} />
      <fieldset>
        <legend>Fields</legend>
        <p className="muted small">Every card of this type has these fields, in this order. Name is always included.</p>
        {data.fields.map((f, i) => (
          <FieldRow
            key={i}
            field={f}
            index={i}
            count={data.fields.length}
            snap={snap}
            disabled={disabled}
            onChange={(nf) => setFields(data.fields.map((x, j) => (j === i ? nf : x)))}
            onMove={(a, b) => setFields(moveItem(data.fields, a, b))}
            onRemove={() => setFields(data.fields.filter((_, j) => j !== i))}
          />
        ))}
        <div>
          <button type="button" disabled={disabled} onClick={() => setFields([...data.fields, newField(data.fields)])}>
            Add field
          </button>
        </div>
      </fieldset>
      <fieldset>
        <legend>Summoning requirements</legend>
        {snap.requirements.length === 0 && <p className="muted small">No summoning requirements defined yet.</p>}
        <div className="row wrap">
          {snap.requirements.map((r) => (
            <Check
              key={r.id}
              label={r.name}
              checked={data.requirementIds.includes(r.id)}
              disabled={disabled}
              onChange={() => onChange({ ...data, requirementIds: toggle(data.requirementIds, r.id) })}
            />
          ))}
        </div>
      </fieldset>
      <fieldset>
        <legend>Restrictions</legend>
        <NumberInput
          label="Copies allowed per deck (blank = game default)"
          value={data.restrictions.maxCopiesPerDeck}
          allowEmpty
          min={0}
          disabled={disabled}
          onChange={(maxCopiesPerDeck) => onChange({ ...data, restrictions: { ...data.restrictions, maxCopiesPerDeck } })}
        />
        <NumberInput
          label="Plays per turn for each player (blank = no limit, such as 1 for lands)"
          value={data.restrictions.maxPlaysPerTurn ?? null}
          allowEmpty
          min={0}
          disabled={disabled}
          onChange={(maxPlaysPerTurn) => {
            const restrictions: CardTypeData["restrictions"] = { ...data.restrictions, maxPlaysPerTurn };
            if (maxPlaysPerTurn === null) delete restrictions.maxPlaysPerTurn;
            onChange({ ...data, restrictions });
          }}
        />
        <Check
          label="Keep these cards out of decks and the collection"
          checked={!!data.restrictions.keptOut}
          disabled={disabled}
          onChange={(on) => {
            const restrictions: CardTypeData["restrictions"] = { ...data.restrictions, keptOut: true };
            if (!on) delete restrictions.keptOut;
            onChange({ ...data, restrictions });
          }}
        />
        <p className="muted small">For cards that only come up during a match, such as tokens. Players can&apos;t add them to a deck, collect them or get them from packs. Abilities can still create them.</p>
        <p className="small">Can be played to {data.restrictions.playZones.length === 0 && <span className="muted">(any zone)</span>}</p>
        <div className="row wrap">
          {snap.rules.zones.map((z) => (
            <Check
              key={z.id}
              label={z.name}
              checked={data.restrictions.playZones.includes(z.id)}
              disabled={disabled}
              onChange={() => onChange({ ...data, restrictions: { ...data.restrictions, playZones: toggle(data.restrictions.playZones, z.id) } })}
            />
          ))}
          {snap.rules.zones.length === 0 && <span className="muted small">Define zones in Rules first.</span>}
        </div>
        <label>
          After it is played
          <select aria-label="After it is played" value={data.afterPlay ?? ""} disabled={disabled} onChange={(e) => onChange({ ...data, afterPlay: e.target.value || undefined })}>
            <option value="">It stays where it was played</option>
            {snap.rules.zones.map((z) => (
              <option key={z.id} value={z.id}>
                It moves to {z.name} (after its &quot;when played&quot; abilities)
              </option>
            ))}
          </select>
        </label>
        <label>
          Speed
          <select aria-label="Speed" value={data.speed ?? "normal"} disabled={disabled} onChange={(e) => onChange({ ...data, speed: e.target.value === "response" ? "response" : undefined })}>
            <option value="normal">Normal: on your own turn, while nothing is waiting to resolve</option>
            <option value="response">Response: also in response to other players (instants, counters)</option>
          </select>
        </label>
        {data.speed === "response" && !snap.rules.turn.responses?.enabled && <p className="muted small">Responding is off in Rules, so these cards are played like normal cards until it is turned on.</p>}
      </fieldset>
      <fieldset className="ability-block">
        <legend>Innate abilities</legend>
        <p className="muted small">
          What every card of this type does or is, on top of its own abilities and keywords. For example, a Trap is always played face down, a Land taps to add one of its element, and a Unit attacks and blocks the way its abilities say (their targets set what it can attack or block).
        </p>
        <label>
          Played
          <select aria-label="Played face up or down" value={data.playFace ?? "up"} disabled={disabled} onChange={(e) => onChange({ ...data, playFace: e.target.value === "up" ? undefined : (e.target.value as PlayFace) })}>
            <option value="up">Face up</option>
            <option value="down">Always face down (traps, hidden cards)</option>
            <option value="choice">Face up or face down, as the player chooses</option>
          </select>
        </label>
        {snap.rules.faceDown?.enabled === false ? (
          <p className="muted small">Face-down cards are turned off in Rules, so every card is played face up.</p>
        ) : (
          <p className="muted small">A keyword on a card can change this, for example a &quot;Hidden&quot; keyword set to face down.</p>
        )}
        <Check
          label="Using an ability taps the card (it must be untapped to use one)"
          checked={!!data.abilitiesTap}
          disabled={disabled}
          onChange={() => onChange({ ...data, abilitiesTap: !data.abilitiesTap || undefined })}
        />
        <AbilityListEditor label="Innate ability list" value={data.abilities ?? []} snap={snap} disabled={disabled} onChange={(abilities) => onChange({ ...data, abilities: abilities.length ? abilities : undefined })} />
      </fieldset>
      <fieldset>
        <legend>Innate keywords</legend>
        <p className="muted small">
          Keywords every card of this type has. They are not printed on the card, but they work like any keyword the card has: their behaviors,
          face-down rules and &quot;has keyword&quot; checks all count them. For example, give Units a Fighter keyword that lets them attack and block.
        </p>
        <KeywordsInput
          label="Innate keyword list"
          value={data.keywords ?? []}
          snap={snap}
          disabled={disabled}
          onChange={(v) => onChange({ ...data, keywords: Array.isArray(v) && v.length ? (v as CardTypeData["keywords"]) : undefined })}
        />
      </fieldset>
      <TypeVisualsEditor value={data.visuals} snap={snap} disabled={disabled} onChange={(visuals) => onChange({ ...data, visuals })} />
      {data.fields.some((f) => f.kind === "elementCost") && (
        <fieldset>
          <legend>Element costs</legend>
          <PaymentEditor value={data.elementPayment} inherit="Game default (set in Rules)" snap={snap} disabled={disabled} onChange={(elementPayment) => onChange({ ...data, elementPayment })} />
        </fieldset>
      )}
    </>
  );
}
