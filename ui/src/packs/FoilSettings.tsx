// Foil kinds for a game's packs: what each foil looks like (with a live
// preview on one of the game's cards), and how likely each kind is. The
// chance of a foil is set per pack.
import { useState } from "react";
import type { Asset, Card, FoilKind, SetupSnapshot } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { CardFace } from "../render/CardFace";
import { FOIL_AREA_LABELS, FOIL_PATTERN_LABELS, newFoilKind } from "../render/foil";
import { Check, ColorInput, NumberInput } from "../setup/controls";

export const MAX_FOIL_KINDS = 12;

export function FoilSettings({ value, onChange, cards, snap, images, disabled }: { value: FoilKind[]; onChange: (v: FoilKind[]) => void; cards: Card[]; snap: SetupSnapshot; images: Asset[]; disabled?: boolean }) {
  const [selected, setSelected] = useState<string | null>(value[0]?.id ?? null);
  const [sampleId, setSampleId] = useState<string>(cards[0]?.id ?? "");
  const current = value.find((f) => f.id === selected) ?? value[0] ?? null;
  const sample = cards.find((c) => c.id === sampleId) ?? cards[0];
  const set = (f: FoilKind) => onChange(value.map((x) => (x.id === f.id ? f : x)));
  const total = value.reduce((n, f) => n + Math.max(0, f.weight), 0);

  function add() {
    const used = new Set(value.map((f) => f.area));
    const area = (["art", "full", "frame"] as const).find((a) => !used.has(a)) ?? "art";
    const f = newFoilKind(area);
    onChange([...value, f]);
    setSelected(f.id);
  }

  return (
    <div className="stack foil-settings">
      <p className="small muted">
        A foil is a shine on the copy a player pulls; the card itself stays one card here. Each pack sets its chance of a foil and which kinds it can give. In the published game, a player&apos;s foils are kept apart in their collection, and they choose which foil their decks show.
      </p>
      <div className="row wrap" style={{ alignItems: "flex-start", gap: 24 }}>
        <div className="stack" style={{ minWidth: 220 }}>
          <ul className="item-list" aria-label="Foil kinds">
            {value.map((f) => (
              <li key={f.id} className={current?.id === f.id ? "selected" : ""}>
                <button type="button" className="item-button" onClick={() => setSelected(f.id)}>
                  <strong>{f.name || "Foil"}</strong>
                  <small className="muted">
                    {FOIL_AREA_LABELS[f.area]}
                    {total > 0 ? ` · ${Math.round((Math.max(0, f.weight) / total) * 100)}% of foils` : ""}
                  </small>
                </button>
              </li>
            ))}
          </ul>
          <button type="button" disabled={disabled || value.length >= MAX_FOIL_KINDS} onClick={add}>
            Add foil kind
          </button>
        </div>
        {current && (
          <div className="stack" style={{ flex: 1, minWidth: 260 }}>
            <div className="row wrap">
              <label>
                Name
                <input value={current.name} maxLength={60} disabled={disabled} onChange={(e) => set({ ...current, name: e.target.value })} />
              </label>
              <label>
                Shines over
                <select aria-label="Foil area" value={current.area} disabled={disabled} onChange={(e) => set({ ...current, area: e.target.value as FoilKind["area"] })}>
                  {(Object.keys(FOIL_AREA_LABELS) as FoilKind["area"][]).map((a) => (
                    <option key={a} value={a}>
                      {FOIL_AREA_LABELS[a]}
                    </option>
                  ))}
                </select>
              </label>
              <NumberInput label="How likely (weight)" value={current.weight} min={0} max={1000} disabled={disabled} onChange={(v) => set({ ...current, weight: Math.max(0, Math.min(1000, v ?? 0)) })} />
            </div>
            <div className="row wrap">
              <label>
                Pattern
                <select aria-label="Foil pattern" value={current.look.pattern} disabled={disabled} onChange={(e) => set({ ...current, look: { ...current.look, pattern: e.target.value as FoilKind["look"]["pattern"] } })}>
                  {(Object.keys(FOIL_PATTERN_LABELS) as FoilKind["look"]["pattern"][]).map((p) => (
                    <option key={p} value={p}>
                      {FOIL_PATTERN_LABELS[p]}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Strength
                <input type="range" aria-label="Foil strength" min={0} max={100} value={Math.round(current.look.intensity * 100)} disabled={disabled} onChange={(e) => set({ ...current, look: { ...current.look, intensity: Number(e.target.value) / 100 } })} />
              </label>
              <label>
                Angle
                <input type="range" aria-label="Foil angle" min={0} max={360} value={current.look.angle} disabled={disabled} onChange={(e) => set({ ...current, look: { ...current.look, angle: Number(e.target.value) } })} />
              </label>
              <NumberInput label="Seconds per sweep (0: still)" value={current.look.speed} min={0} max={30} disabled={disabled} onChange={(v) => set({ ...current, look: { ...current.look, speed: Math.max(0, Math.min(30, v ?? 0)) } })} />
            </div>
            <div className="row wrap" role="group" aria-label="Foil colors">
              {current.look.colors.map((c, i) => (
                <span key={i} className="row tight">
                  <ColorInput label={`Color ${i + 1}`} value={c} disabled={disabled} onChange={(v) => set({ ...current, look: { ...current.look, colors: current.look.colors.map((x, k) => (k === i ? v : x)) } })} />
                  {current.look.colors.length > 1 && (
                    <button type="button" className="link small" aria-label={`Remove color ${i + 1}`} disabled={disabled} onClick={() => set({ ...current, look: { ...current.look, colors: current.look.colors.filter((_, k) => k !== i) } })}>
                      Remove
                    </button>
                  )}
                </span>
              ))}
              {current.look.colors.length < 6 && (
                <button type="button" className="small" disabled={disabled} onClick={() => set({ ...current, look: { ...current.look, colors: [...current.look.colors, "#ffffff"] } })}>
                  Add color
                </button>
              )}
            </div>
            <div className="row wrap">
              <label>
                Texture (optional)
                <ImageSelect label="Foil texture" value={current.look.textureAssetId ?? null} images={images} kind="backgrounds" disabled={disabled} onChange={(id) => set({ ...current, look: { ...current.look, textureAssetId: id } })} />
              </label>
              <Check label="Still (no movement)" checked={current.look.speed === 0} disabled={disabled} onChange={(still) => set({ ...current, look: { ...current.look, speed: still ? 0 : 4 } })} />
            </div>
            <button type="button" className="danger" disabled={disabled} onClick={() => onChange(value.filter((f) => f.id !== current.id))}>
              Delete foil kind
            </button>
          </div>
        )}
        {current && sample && (
          <div className="stack foil-preview" style={{ width: 220 }} aria-label="Foil preview">
            <CardFace card={sample} snap={snap} width={220} foil={current} fallback={<p className="muted small">This card has no template to preview on.</p>} />
            <label>
              Preview on
              <select aria-label="Foil preview card" value={sample.id} onChange={(e) => setSampleId(e.target.value)}>
                {cards.slice(0, 300).map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            </label>
          </div>
        )}
      </div>
      {value.length === 0 && <p className="muted small">No foil kinds yet. Add one to give packs a chance of foils.</p>}
    </div>
  );
}

/** A pack's foil chance and which kinds it gives. */
export function PackFoils({ chance, kinds, all, onChange, disabled }: { chance: number; kinds: string[]; all: FoilKind[]; onChange: (chance: number, kinds: string[]) => void; disabled?: boolean }) {
  if (all.length === 0) return <p className="small muted">Add foil kinds under Foils to give this pack a chance of foil cards.</p>;
  const allowed = kinds.length === 0 ? all.map((f) => f.id) : kinds;
  return (
    <div className="stack" role="group" aria-label="Pack foils">
      <NumberInput label="Chance each card is a foil (%)" value={chance} min={0} max={100} disabled={disabled} onChange={(v) => onChange(Math.max(0, Math.min(100, v ?? 0)), kinds)} />
      <div className="row wrap">
        <span className="small">Foil kinds it gives:</span>
        {all.map((f) => (
          <Check
            key={f.id}
            label={f.name}
            checked={allowed.includes(f.id)}
            // None ticked would mean every kind; a pack with no foils has chance 0.
            disabled={disabled || (allowed.length === 1 && allowed[0] === f.id)}
            onChange={(on) => {
              const next = on ? [...allowed, f.id] : allowed.filter((x) => x !== f.id);
              // Every kind ticked is the same as none listed.
              onChange(chance, next.length === all.length ? [] : next);
            }}
          />
        ))}
      </div>
    </div>
  );
}
