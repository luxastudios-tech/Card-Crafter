// One input for a card field, chosen by the field's kind. Used by the card
// editor and by bulk edit.
import { useRef, useState } from "react";
import { assetUrl } from "../api/client";
import { ArtworkEditor } from "../components/ArtworkEditor";
import { ImageSelect } from "../components/ImageSelect";
import { BraceInput, type BraceSuggestion } from "../components/BraceInput";
import { FormatToolbar, formatShortcut } from "../components/FormatToolbar";
import type { Asset, CardFilter, FieldDef, SetupSnapshot, XRule, XSource } from "../api/types";
import { ANY_ELEMENT, X_VALUE, isX } from "../api/types";
import { CardFilterEditor } from "../effects/controls";
import { scanKeywords, unknownIcons } from "../render/resolve";
import type { Ability, KeywordEntry, KeywordParam } from "../api/types";
import { AbilityListEditor } from "../effects/AbilityEditor";

export interface FieldInputProps {
  field: FieldDef;
  value: unknown;
  onChange: (v: unknown) => void;
  snap: SetupSnapshot;
  assets: Asset[];
  disabled?: boolean;
  /** Overrides the accessible label (bulk edit uses "Value"). */
  label?: string;
}

const asArray = (v: unknown): string[] => (Array.isArray(v) ? (v as string[]) : typeof v === "string" && v ? [v] : []);

function CheckList({ items, value, onChange, label, disabled }: { items: { id: string; name: string }[]; value: unknown; onChange: (v: string[]) => void; label: string; disabled?: boolean }) {
  const selected = asArray(value);
  if (items.length === 0) return <span className="muted small">None defined in Game setup.</span>;
  return (
    <div className="row wrap" role="group" aria-label={label}>
      {items.map((i) => (
        <label key={i.id} className="check">
          <input
            type="checkbox"
            disabled={disabled}
            checked={selected.includes(i.id)}
            onChange={(e) => onChange(e.target.checked ? [...selected, i.id] : selected.filter((x) => x !== i.id))}
          />
          {i.name}
        </label>
      ))}
    </div>
  );
}


function entryId(e: unknown): string | null {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && typeof (e as { id?: unknown }).id === "string") return (e as { id: string }).id;
  return null;
}

/** Keyword value input (the 2 in "Cheaper 2"). */
function KeywordValueInput({ param, value, onChange, snap, label, disabled }: { param: KeywordParam; value: unknown; onChange: (v: unknown) => void; snap: SetupSnapshot; label: string; disabled?: boolean }) {
  const pick = (list: { id: string; name: string }[]) => (
    <select aria-label={label} value={typeof value === "string" ? value : ""} disabled={disabled} onChange={(e) => onChange(e.target.value || undefined)}>
      <option value="">Default</option>
      {list.map((x) => (
        <option key={x.id} value={x.id}>
          {x.name}
        </option>
      ))}
    </select>
  );
  switch (param.kind) {
    case "number":
      return (
        <input
          aria-label={label}
          type="number"
          className="narrow"
          min={param.min}
          max={param.max}
          placeholder={param.default !== undefined ? String(param.default) : undefined}
          value={typeof value === "number" ? value : ""}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value === "" ? undefined : Number(e.target.value))}
        />
      );
    case "choice":
      return pick((param.options ?? []).map((o) => ({ id: o, name: o })));
    case "element":
      return pick(snap.elements);
    case "resource":
      return pick(snap.resources);
    case "cardType":
      return pick(snap.cardTypes);
    default:
      return <input aria-label={label} className="narrow" value={typeof value === "string" ? value : ""} disabled={disabled} onChange={(e) => onChange(e.target.value || undefined)} />;
  }
}

/** Keywords a card has, with their values when the keyword takes any. */
export function KeywordsInput({ value, onChange, snap, label, disabled }: { value: unknown; onChange: (v: unknown) => void; snap: SetupSnapshot; label: string; disabled?: boolean }) {
  const entries: KeywordEntry[] = (Array.isArray(value) ? value : value ? [value] : []).filter((e) => entryId(e) !== null) as KeywordEntry[];
  if (snap.keywords.length === 0) return <span className="muted small">None defined in Game setup.</span>;
  const find = (id: string) => entries.find((e) => entryId(e) === id);
  const save = (next: KeywordEntry[]) => onChange(next.length ? next : undefined);
  return (
    <div className="stack" role="group" aria-label={label}>
      {snap.keywords.map((k) => {
        const entry = find(k.id);
        const params = k.data.parameters ?? [];
        const values = entry && typeof entry === "object" ? (entry.values ?? {}) : {};
        return (
          <div key={k.id} className="row wrap">
            <label className="check">
              <input
                type="checkbox"
                disabled={disabled}
                checked={!!entry}
                onChange={(e) => save(e.target.checked ? [...entries, k.id] : entries.filter((x) => entryId(x) !== k.id))}
              />
              {k.name}
            </label>
            {entry &&
              params.map((p) => (
                <label key={p.key} className="small">
                  {p.label || p.key}
                  <KeywordValueInput
                    param={p}
                    snap={snap}
                    label={`${k.name} ${p.label || p.key}`}
                    value={values[p.key]}
                    disabled={disabled}
                    onChange={(v) => {
                      const nv = { ...values };
                      if (v === undefined) delete nv[p.key];
                      else nv[p.key] = v;
                      const ne: KeywordEntry = Object.keys(nv).length ? { id: k.id, values: nv } : k.id;
                      save(entries.map((x) => (entryId(x) === k.id ? ne : x)));
                    }}
                  />
                </label>
              ))}
          </div>
        );
      })}
    </div>
  );
}

function TagsInput({ value, onChange, label, disabled }: { value: unknown; onChange: (v: string[]) => void; label: string; disabled?: boolean }) {
  const [raw, setRaw] = useState(asArray(value).join(", "));
  return (
    <input
      aria-label={label}
      value={raw}
      disabled={disabled}
      placeholder="tag one, tag two"
      onChange={(e) => {
        setRaw(e.target.value);
        onChange(
          e.target.value
            .split(/[,;]/)
            .map((t) => t.trim())
            .filter(Boolean),
        );
      }}
    />
  );
}

/**
 * Several elements in order: the first one drives "element color" on card
 * templates, so the order is visible and can be changed.
 */
function OrderedElements({ value, onChange, snap, label, disabled }: { value: unknown; onChange: (v: string[]) => void; snap: SetupSnapshot; label: string; disabled?: boolean }) {
  const selected = asArray(value);
  if (snap.elements.length === 0) return <span className="muted small">None defined in Game setup.</span>;
  const move = (i: number, d: number) => {
    const next = [...selected];
    [next[i], next[i + d]] = [next[i + d], next[i]];
    onChange(next);
  };
  const rest = snap.elements.filter((e) => !selected.includes(e.id));
  return (
    <div className="stack tight" role="group" aria-label={label}>
      {selected.length > 0 && (
        <ol className="chip-list">
          {selected.map((id, i) => {
            const e = snap.elements.find((x) => x.id === id);
            return (
              <li key={id} className="chip">
                <span className="swatch" style={{ background: e?.data.color ?? "transparent" }} aria-hidden />
                {e?.name ?? "(missing)"}
                {i === 0 && selected.length > 1 && <small className="muted"> first</small>}
                <button type="button" className="icon" aria-label={`Move ${e?.name} earlier`} disabled={disabled || i === 0} onClick={() => move(i, -1)}>
                  ←
                </button>
                <button type="button" className="icon" aria-label={`Move ${e?.name} later`} disabled={disabled || i === selected.length - 1} onClick={() => move(i, 1)}>
                  →
                </button>
                <button type="button" className="icon" aria-label={`Remove ${e?.name}`} disabled={disabled} onClick={() => onChange(selected.filter((x) => x !== id))}>
                  ×
                </button>
              </li>
            );
          })}
        </ol>
      )}
      {rest.length > 0 && (
        <select aria-label={`Add to ${label}`} value="" disabled={disabled} onChange={(e) => e.target.value && onChange([...selected, e.target.value])}>
          <option value="">{selected.length ? "Add another element…" : "Add an element…"}</option>
          {rest.map((e) => (
            <option key={e.id} value={e.id}>
              {e.name}
            </option>
          ))}
        </select>
      )}
    </div>
  );
}

/** A number that can also be X (worked out when the card is played). */
export function XAmountInput({ label, value, onChange, min, max, disabled, dropZero }: { label: string; value: unknown; onChange: (v: unknown) => void; min?: number; max?: number; disabled?: boolean; dropZero?: boolean }) {
  const x = isX(value);
  return (
    <span className="x-amount">
      {x ? (
        <span className="x-badge" role="img" aria-label={`${label} is X`} title="X: worked out when the card is played">
          X
        </span>
      ) : (
        <input
          type="number"
          className="narrow"
          min={min}
          max={max}
          step={1}
          aria-label={label}
          value={typeof value === "number" ? value : ""}
          disabled={disabled}
          onChange={(e) => {
            if (e.target.value === "" || (dropZero && Number(e.target.value) === 0)) return onChange(undefined);
            let n = Math.round(Number(e.target.value));
            if (min !== undefined) n = Math.max(min, n);
            if (max !== undefined) n = Math.min(max, n);
            onChange(n);
          }}
        />
      )}
      <button
        type="button"
        className={`x-toggle${x ? " on" : ""}`}
        aria-pressed={x}
        aria-label={`${label}: use X`}
        title={x ? "Use a fixed number instead" : "Use X: the amount is worked out when the card is played"}
        disabled={disabled}
        onClick={() => onChange(x ? undefined : X_VALUE)}
      >
        X
      </button>
    </span>
  );
}

const X_SOURCES: { value: XSource; label: string }[] = [
  { value: "choose", label: "The player chooses X when playing it" },
  { value: "count", label: "Count cards when it is played" },
  { value: "resource", label: "The player's amount of a resource" },
  { value: "pool", label: "The player's element pool" },
];

/** How a card's X is worked out. */
export function XRuleInput({ value, onChange, snap, label, disabled }: { value: unknown; onChange: (v: unknown) => void; snap: SetupSnapshot; label: string; disabled?: boolean }) {
  const rule: XRule = value && typeof value === "object" ? (value as XRule) : {};
  const set = (patch: Partial<XRule>) => {
    const next: XRule = { ...rule, ...patch };
    for (const k of Object.keys(next) as (keyof XRule)[]) if (next[k] === undefined || next[k] === null || next[k] === "") delete next[k];
    onChange(next);
  };
  const source = rule.source ?? "choose";
  const num = (v: string) => (v === "" ? undefined : Math.max(0, Math.min(99, Math.round(Number(v)))));
  return (
    <div className="stack tight" role="group" aria-label={label}>
      <div className="row wrap">
        <label>
          X is
          <select aria-label={`${label}: where X comes from`} value={source} disabled={disabled} onChange={(e) => set({ source: e.target.value as XSource, filter: undefined, resourceId: undefined, elementId: undefined })}>
            {X_SOURCES.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
        {source === "choose" && (
          <label>
            Smallest
            <input type="number" className="narrow" min={0} max={99} aria-label={`${label}: smallest X`} value={rule.min ?? ""} placeholder="0" disabled={disabled} onChange={(e) => set({ min: num(e.target.value) })} />
          </label>
        )}
        <label>
          Largest
          <input type="number" className="narrow" min={0} max={99} aria-label={`${label}: largest X`} value={rule.max ?? ""} placeholder="No limit" disabled={disabled} onChange={(e) => set({ max: num(e.target.value) })} />
        </label>
        {source === "resource" && (
          <label>
            Resource
            <select aria-label={`${label}: resource`} value={rule.resourceId ?? ""} disabled={disabled} onChange={(e) => set({ resourceId: e.target.value || undefined })}>
              <option value="">Choose…</option>
              {snap.resources.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name}
                </option>
              ))}
            </select>
          </label>
        )}
        {source === "pool" && (
          <label>
            Element
            <select aria-label={`${label}: element`} value={rule.elementId ?? ""} disabled={disabled} onChange={(e) => set({ elementId: e.target.value || undefined })}>
              <option value="">Choose…</option>
              {snap.elements.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      {source === "count" && <CardFilterEditor value={(rule.filter ?? {}) as CardFilter} snap={snap} disabled={disabled} allowSelf={false} onChange={(filter) => set({ filter })} />}
      <small className="muted">
        {source === "choose"
          ? "When the card is played its player picks X, up to what they can pay. Number fields and costs set to X use it; the card's text says what X is."
          : "X is worked out once, when the card is played, and stays with the card while it is in play."}
      </small>
    </div>
  );
}

/** Character count with the field's recommended and maximum length. */
function LengthHint({ field, value }: { field: FieldDef; value: string }) {
  const n = [...value].length;
  const rec = field.recommendedLength;
  const max = field.maxLength;
  if (!rec && !max) return null;
  const over = rec != null && n > rec;
  return (
    <small className={over ? "warning-text" : "muted"} aria-live="polite">
      {n}
      {max ? ` / ${max}` : ""} characters{rec ? ` (recommended up to ${rec})` : ""}
    </small>
  );
}

/** Keywords written as {Name} in a text, and braced words that match none. */
function KeywordHint({ text, snap }: { text: string; snap: SetupSnapshot }) {
  const { found, unknown } = scanKeywords(text, snap);
  const badIcons = unknownIcons(text, snap);
  if (!found.length && !unknown.length && !badIcons.length) return null;
  return (
    <small className="muted">
      {found.length > 0 && <>Keywords found: {found.map((id) => snap.keywords.find((k) => k.id === id)?.name).join(", ")}. </>}
      {unknown.length > 0 && <span className="warning-text">Not a keyword: {unknown.map((u) => `{${u}}`).join(", ")}. </span>}
      {badIcons.length > 0 && <span className="warning-text">No icon named {badIcons.join(", ")} (import it as an Icon in Assets).</span>}
    </small>
  );
}

/** Keywords, suggested after "{" in card text. */
const keywordSuggestions = (snap: SetupSnapshot): BraceSuggestion[] => snap.keywords.map((k) => ({ key: k.name, hint: k.data.reminderText || "keyword" }));

/** Rules text: a text area with a collapsible formatting toolbar above it. */
function LongTextInput({ name, text, max, disabled, snap, assets, onChange }: { name: string; text: string; max: number; disabled?: boolean; snap: SetupSnapshot; assets: Asset[]; onChange: (v: unknown) => void }) {
  const ref = useRef<HTMLInputElement | HTMLTextAreaElement | null>(null);
  const set = (v: string) => onChange(v || undefined);
  return (
    <>
      <FormatToolbar target={ref} value={text} onChange={set} assets={assets} snap={snap} disabled={disabled} label={name} />
      <BraceInput
        multiline
        inputRef={ref}
        aria-label={name}
        rows={4}
        value={text}
        maxLength={max}
        disabled={disabled}
        suggestions={keywordSuggestions(snap)}
        onValueChange={set}
        onKeyDown={(e) => formatShortcut(e, text, set)}
      />
    </>
  );
}

export function FieldInput({ field, value, onChange, snap, assets, disabled, label }: FieldInputProps) {
  const name = label ?? field.label;
  const opt = (v: string) => onChange(v === "" ? undefined : v);
  switch (field.kind) {
    case "text":
    case "longText": {
      const text = typeof value === "string" ? value : "";
      const max = field.maxLength ?? (field.kind === "text" ? 200 : 5000);
      return (
        <div className="stack tight">
          {field.kind === "text" ? (
            <BraceInput aria-label={name} value={text} maxLength={max} disabled={disabled} suggestions={keywordSuggestions(snap)} onValueChange={(v) => onChange(v || undefined)} />
          ) : (
            <LongTextInput name={name} text={text} max={max} disabled={disabled} snap={snap} assets={assets} onChange={onChange} />
          )}
          {!label && <LengthHint field={field} value={text} />}
          {!label && <KeywordHint text={text} snap={snap} />}
        </div>
      );
    }
    case "number":
      if (isX(value)) return <XAmountInput label={name} value={value} disabled={disabled} onChange={onChange} />;
      return (
        <span className="x-amount">
          <input
            aria-label={name}
            type="number"
            className="narrow"
            min={field.min ?? undefined}
            max={field.max ?? undefined}
            value={typeof value === "number" ? value : ""}
            disabled={disabled}
            onChange={(e) => onChange(e.target.value === "" ? undefined : Number(e.target.value))}
          />
          <button type="button" className="x-toggle" aria-pressed={false} aria-label={`${name}: use X`} title="Use X: the value is worked out when the card is played" disabled={disabled} onClick={() => onChange(X_VALUE)}>
            X
          </button>
        </span>
      );
    case "xValue":
      return <XRuleInput label={name} value={value} snap={snap} disabled={disabled} onChange={onChange} />;
    case "boolean":
      return (
        <label className="check">
          <input aria-label={name} type="checkbox" checked={value === true} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
          Yes
        </label>
      );
    case "choice":
      if (field.multiple)
        return <CheckList label={name} disabled={disabled} items={(field.options ?? []).map((o) => ({ id: o, name: o }))} value={value} onChange={(v) => onChange(v.length ? v : undefined)} />;
      return (
        <select aria-label={name} value={typeof value === "string" ? value : ""} disabled={disabled} onChange={(e) => opt(e.target.value)}>
          <option value="">—</option>
          {(field.options ?? []).map((o) => (
            <option key={o}>{o}</option>
          ))}
        </select>
      );
    case "tags":
      return <TagsInput label={name} value={value} disabled={disabled} onChange={(v) => onChange(v.length ? v : undefined)} />;
    case "image": {
      const images = assets.filter((a) => a.mime.startsWith("image/"));
      const id = typeof value === "string" ? value : "";
      return (
        <div className="row">
          <ImageSelect label={name} kind="artwork" value={id || null} images={images} disabled={disabled} emptyLabel="No image" onChange={(v) => opt(v ?? "")} />
          {id && images.some((a) => a.id === id) && <img className="field-thumb" src={assetUrl(id)} alt="" />}
          {id && !disabled && images.some((a) => a.id === id) && <TouchUpButton label={name} asset={images.find((a) => a.id === id)!} assets={images} onSaved={(v) => opt(v)} />}
        </div>
      );
    }
    case "element":
      if (field.multiple) return <OrderedElements label={name} disabled={disabled} snap={snap} value={value} onChange={(v) => onChange(v.length ? v : undefined)} />;
      return (
        <select aria-label={name} value={typeof value === "string" ? value : ""} disabled={disabled} onChange={(e) => opt(e.target.value)}>
          <option value="">—</option>
          {snap.elements.map((o) => (
            <option key={o.id} value={o.id}>
              {o.name}
            </option>
          ))}
        </select>
      );
    case "rarity":
    case "cardSet":
      return (
        <select aria-label={name} value={typeof value === "string" ? value : ""} disabled={disabled} onChange={(e) => opt(e.target.value)}>
          <option value="">—</option>
          {(field.kind === "rarity" ? snap.rarities : (snap.cardSets ?? [])).map((o) => (
            <option key={o.id} value={o.id}>
              {o.name}
            </option>
          ))}
        </select>
      );
    case "keywords":
      return <KeywordsInput label={name} disabled={disabled} snap={snap} value={value} onChange={onChange} />;
    case "requirements":
      return <CheckList label={name} disabled={disabled} items={snap.requirements} value={value} onChange={(v) => onChange(v)} />;
    case "cost": {
      const cost = (value && typeof value === "object" ? value : {}) as Record<string, number | string>;
      if (snap.resources.length === 0) return <span className="muted small">No resources defined in Game setup.</span>;
      return (
        <div className="row wrap" role="group" aria-label={name}>
          {snap.resources.map((r) => (
            <label key={r.id}>
              {r.name}
              <XAmountInput
                label={`${name} ${r.name}`}
                min={0}
                value={cost[r.id]}
                disabled={disabled}
                onChange={(v) => {
                  const next = { ...cost };
                  if (v === undefined) delete next[r.id];
                  else next[r.id] = v as number | string;
                  onChange(Object.keys(next).length ? next : undefined);
                }}
              />
            </label>
          ))}
        </div>
      );
    }
    case "abilities":
      return <AbilityListEditor label={name} value={Array.isArray(value) ? (value as Ability[]) : []} snap={snap} disabled={disabled} onChange={(list) => onChange(list.length ? list : undefined)} />;
    case "elementCost": {
      const cost = (value && typeof value === "object" ? value : {}) as Record<string, number | string>;
      const entries = [{ id: ANY_ELEMENT, name: "Any", color: "#9a968e" }, ...snap.elements.map((e) => ({ id: e.id, name: e.name, color: e.data.color }))];
      return (
        <div className="row wrap" role="group" aria-label={name}>
          {entries.map((e) => (
            <label key={e.id} className="cost-input">
              <span className="swatch" style={{ background: e.color }} aria-hidden />
              {e.name}
              <XAmountInput
                label={`${name} ${e.name}`}
                min={0}
                max={99}
                dropZero
                value={cost[e.id]}
                disabled={disabled}
                onChange={(v) => {
                  const next = { ...cost };
                  if (v === undefined) delete next[e.id];
                  else next[e.id] = v as number | string;
                  onChange(Object.keys(next).length ? next : undefined);
                }}
              />
            </label>
          ))}
        </div>
      );
    }
  }
}

/** Quick checks while editing; the core does the full validation on save. */
export function fieldProblem(field: FieldDef, value: unknown): string | null {
  const empty = value === undefined || value === null || value === "" || (Array.isArray(value) && value.length === 0) || (typeof value === "object" && value !== null && !Array.isArray(value) && Object.keys(value).length === 0);
  if (empty) return field.required ? "Required" : null;
  if (field.kind === "number" && typeof value === "number") {
    if (field.min != null && value < field.min) return `At least ${field.min}`;
    if (field.max != null && value > field.max) return `At most ${field.max}`;
  }
  if ((field.kind === "text" || field.kind === "longText") && typeof value === "string") {
    const max = field.maxLength ?? (field.kind === "text" ? 200 : 5000);
    if ([...value].length > max) return `At most ${max} characters`;
  }
  return null;
}

function TouchUpButton({ label, asset, assets, onSaved }: { label: string; asset: Asset; assets: Asset[]; onSaved: (id: string) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" aria-label={`Touch up ${label}`} title="Crop, turn, brighten or cut out. The original picture is kept." onClick={() => setOpen(true)}>
        Touch up…
      </button>
      {open && (
        <ArtworkEditor
          asset={asset}
          assets={assets}
          onClose={() => setOpen(false)}
          onSaved={(r) => {
            setOpen(false);
            onSaved(r.asset.id);
          }}
        />
      )}
    </>
  );
}
