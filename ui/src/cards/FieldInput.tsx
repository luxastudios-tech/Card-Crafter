// One input for a card field, chosen by the field's kind. Used by the card
// editor and by bulk edit.
import { useState } from "react";
import { assetUrl } from "../api/client";
import type { Asset, FieldDef, SetupSnapshot } from "../api/types";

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

export function FieldInput({ field, value, onChange, snap, assets, disabled, label }: FieldInputProps) {
  const name = label ?? field.label;
  const opt = (v: string) => onChange(v === "" ? undefined : v);
  switch (field.kind) {
    case "text":
      return <input aria-label={name} value={typeof value === "string" ? value : ""} maxLength={200} disabled={disabled} onChange={(e) => onChange(e.target.value || undefined)} />;
    case "longText":
      return <textarea aria-label={name} rows={3} value={typeof value === "string" ? value : ""} maxLength={5000} disabled={disabled} onChange={(e) => onChange(e.target.value || undefined)} />;
    case "number":
      return (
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
      );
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
          <select aria-label={name} value={id} disabled={disabled} onChange={(e) => opt(e.target.value)}>
            <option value="">No image</option>
            {images.map((a) => (
              <option key={a.id} value={a.id}>
                {a.originalFilename}
              </option>
            ))}
            {id && !images.some((a) => a.id === id) && <option value={id}>(missing asset)</option>}
          </select>
          {id && images.some((a) => a.id === id) && <img className="field-thumb" src={assetUrl(id)} alt="" />}
        </div>
      );
    }
    case "element":
      if (field.multiple) return <CheckList label={name} disabled={disabled} items={snap.elements} value={value} onChange={(v) => onChange(v.length ? v : undefined)} />;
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
      return (
        <select aria-label={name} value={typeof value === "string" ? value : ""} disabled={disabled} onChange={(e) => opt(e.target.value)}>
          <option value="">—</option>
          {snap.rarities.map((o) => (
            <option key={o.id} value={o.id}>
              {o.name}
            </option>
          ))}
        </select>
      );
    case "keywords":
      return <CheckList label={name} disabled={disabled} items={snap.keywords} value={value} onChange={(v) => onChange(v)} />;
    case "requirements":
      return <CheckList label={name} disabled={disabled} items={snap.requirements} value={value} onChange={(v) => onChange(v)} />;
    case "cost": {
      const cost = (value && typeof value === "object" ? value : {}) as Record<string, number>;
      if (snap.resources.length === 0) return <span className="muted small">No resources defined in Game setup.</span>;
      return (
        <div className="row wrap" role="group" aria-label={name}>
          {snap.resources.map((r) => (
            <label key={r.id}>
              {r.name}
              <input
                type="number"
                className="narrow"
                min={0}
                step={1}
                aria-label={`${name} ${r.name}`}
                value={cost[r.id] ?? ""}
                disabled={disabled}
                onChange={(e) => {
                  const next = { ...cost };
                  if (e.target.value === "") delete next[r.id];
                  else next[r.id] = Math.max(0, Math.round(Number(e.target.value)));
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
  if (field.kind === "text" && typeof value === "string" && value.length > 200) return "At most 200 characters";
  return null;
}
