// Card configuration: alternate versions of a card (full art, promo). A
// version has its own pictures, texts, rarity and template; everything the
// rules read stays the card's own.
import { useState } from "react";
import type { Asset, CardTypeData, CardVersion, SetupItem, SetupSnapshot } from "../api/types";
import { ConfirmDialog } from "../components/ui";
import { NumberInput } from "../setup/controls";
import { formatFieldValue } from "../setup/format";
import { MAX_VERSIONS, versionField } from "../render/versions";
import { LivingArtSection } from "./LivingArtSection";
import { FieldInput, fieldProblem } from "./FieldInput";

/** Problems with a card's versions, in words; empty when it can be saved. */
export function versionProblems(versions: CardVersion[], type: SetupItem<CardTypeData> | undefined): string[] {
  const out: string[] = [];
  versions.forEach((v, i) => {
    if (!v.name.trim()) out.push(`Version ${i + 1} needs a name.`);
    for (const f of (type?.data.fields ?? []).filter(versionField)) {
      const x = v.values?.[f.id];
      if (x === undefined || x === null || x === "") continue;
      const p = fieldProblem(f, x);
      if (p) out.push(`${v.name || `Version ${i + 1}`}: ${f.label}: ${p}`);
    }
  });
  const total = versions.reduce((n, v) => n + (v.packChance ?? 0), 0);
  if (total > 100.000001) out.push("The pack chances add up to more than 100%.");
  return out;
}

export function VersionsSection({
  snap,
  assets,
  type,
  values,
  versions,
  onChange,
  onShow,
  packsOn,
  disabled,
}: {
  snap: SetupSnapshot;
  assets: Asset[];
  type: SetupItem<CardTypeData> | undefined;
  /** The main card's values, shown where a version has none of its own. */
  values: Record<string, unknown>;
  versions: CardVersion[];
  onChange: (v: CardVersion[]) => void;
  /** Show a version in the preview, where its template is picked too. */
  onShow: (id: string) => void;
  packsOn: boolean;
  disabled: boolean;
}) {
  const [removing, setRemoving] = useState<CardVersion | null>(null);
  const fields = (type?.data.fields ?? []).filter(versionField);
  const set = (id: string, patch: Partial<CardVersion>) => onChange(versions.map((v) => (v.id === id ? { ...v, ...patch } : v)));
  const setValue = (v: CardVersion, key: string, x: unknown) => {
    const next = { ...(v.values ?? {}) };
    if (x === undefined || x === null || x === "") delete next[key];
    else next[key] = x;
    set(v.id, { values: next });
  };
  const add = () => {
    const names = new Set(versions.map((v) => v.name));
    let name = "Full art";
    for (let i = 2; names.has(name); i++) name = `Version ${i}`;
    const v: CardVersion = { id: crypto.randomUUID().slice(0, 8), name, values: {} };
    onChange([...versions, v]);
    onShow(v.id);
  };
  const problems = versionProblems(versions, type);
  return (
    <fieldset className="stack versions-section" aria-label="Versions">
      <legend>Versions</legend>
      <p className="muted small">
        Other looks of the same card, such as a full art or a promo. A version can have its own artwork, texts, rarity and template. It plays exactly like the main card, and all versions share the deck&apos;s copy limit.
        {packsOn ? " Players collect versions the way they collect foils; owning any version unlocks the card." : ""}
      </p>
      {versions.map((v) => (
        <div key={v.id} className="panel stack version-row" role="group" aria-label={`Version ${v.name}`}>
          <div className="row wrap">
            <label className="grow">
              Version name
              <input value={v.name} maxLength={60} disabled={disabled} aria-invalid={!v.name.trim()} onChange={(e) => set(v.id, { name: e.target.value })} />
            </label>
            {packsOn && (
              <NumberInput label="Share of pulled copies (%)" value={v.packChance ?? 0} min={0} max={100} disabled={disabled} onChange={(n) => set(v.id, { packChance: Math.max(0, Math.min(100, n ?? 0)) || undefined })} />
            )}
            <button type="button" onClick={() => onShow(v.id)}>
              Show
            </button>
            <button type="button" className="danger-text" disabled={disabled} onClick={() => setRemoving(v)}>
              Remove
            </button>
          </div>
          <div className="field-grid">
            {fields.map((f) => {
              const own = v.values?.[f.id];
              const main = formatFieldValue(f, values[f.id], snap);
              return (
                <div key={f.id} className={`field ${f.kind === "longText" ? "wide" : ""}`}>
                  <span className="field-label">{f.label}</span>
                  <FieldInput field={{ ...f, required: false }} label={`${v.name}: ${f.label}`} value={own} snap={snap} assets={assets} disabled={disabled} onChange={(x) => setValue(v, f.id, x)} />
                  {(own === undefined || own === "") && <small className="muted">Same as the card{main && f.kind !== "image" ? `: ${main.length > 60 ? `${main.slice(0, 60)}…` : main}` : ""}</small>}
                </div>
              );
            })}
          </div>
          <LivingArtSection fields={fields} values={v.values ?? {}} assets={assets} disabled={disabled} prefix={`${v.name}: `} onChange={(x) => set(v.id, { values: x })} />
        </div>
      ))}
      {problems.map((p) => (
        <small key={p} className="error">
          {p}
        </small>
      ))}
      <div>
        <button type="button" disabled={disabled || versions.length >= MAX_VERSIONS} onClick={add}>
          Add version
        </button>
      </div>
      {removing && (
        <ConfirmDialog
          title="Remove version"
          message={`Remove the version “${removing.name}”? Copies of it in decks and collections show the main card instead. This takes effect when you save the card.`}
          confirmLabel="Remove"
          danger
          onCancel={() => setRemoving(null)}
          onConfirm={() => {
            onChange(versions.filter((v) => v.id !== removing.id));
            setRemoving(null);
          }}
        />
      )}
    </fieldset>
  );
}
