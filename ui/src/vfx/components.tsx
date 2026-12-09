// Visual effect editors: the Game setup editor for one visual effect, a
// picker for "which effect plays here", and a small preview stage.
import { useRef, useState } from "react";
import type { Asset, SetupSnapshot, VisualEffectData, VisualLayer, VisualLayerKind, VisualSlot } from "../api/types";
import { Check, ColorInput, MoveButtons, moveItem } from "../setup/controls";
import { ImageSelect } from "../components/ImageSelect";
import type { EditorProps } from "../setup/editors";
import { canAnimate, playVisual, prefersReducedMotion } from "./play";
import { isSet } from "./resolve";

export const LAYER_KINDS: { kind: VisualLayerKind; label: string; travels?: boolean }[] = [
  { kind: "projectile", label: "Projectile (flies to each target)", travels: true },
  { kind: "beam", label: "Beam (a line to each target)", travels: true },
  { kind: "burst", label: "Burst" },
  { kind: "ring", label: "Ring" },
  { kind: "particles", label: "Sparks" },
  { kind: "glow", label: "Glow" },
  { kind: "flash", label: "Flash" },
  { kind: "shake", label: "Shake the card" },
  { kind: "text", label: "Floating text" },
];

export const newLayer = (kind: VisualLayerKind = "burst"): VisualLayer => ({
  kind,
  at: "target",
  color: "#ff7a1a",
  size: 1,
  delayMs: 0,
  durationMs: kind === "glow" || kind === "particles" ? 800 : 500,
  easing: "easeOut",
  count: 12,
  opacity: 1,
});

/** Ready-made starting points; everything can be changed afterwards. */
export const PRESETS: { name: string; data: VisualEffectData }[] = [
  {
    name: "Fireball",
    data: {
      description: "A ball of fire arcs to the target and bursts.",
      layers: [
        { ...newLayer("projectile"), color: "#ff7a1a", color2: "#ffd23f", glyph: "🔥", size: 1.2, durationMs: 550, trail: true, arc: true, spin: true },
        { ...newLayer("burst"), color: "#ff7a1a", color2: "#ffd23f", glyph: "💥", size: 1.6, delayMs: 520 },
        { ...newLayer("shake"), delayMs: 520, durationMs: 400 },
      ],
    },
  },
  {
    name: "Lightning",
    data: {
      description: "A crackling beam and a flash.",
      layers: [
        { ...newLayer("beam"), color: "#7fd3ff", color2: "#ffffff", size: 1, durationMs: 400 },
        { ...newLayer("flash"), color: "#ffffff", delayMs: 150, durationMs: 250 },
        { ...newLayer("particles"), color: "#7fd3ff", glyph: "⚡", count: 6, delayMs: 150, durationMs: 500 },
      ],
    },
  },
  {
    name: "Ice shard",
    data: {
      description: "A shard of ice flies straight and shatters.",
      layers: [
        { ...newLayer("projectile"), color: "#9be7ff", color2: "#ffffff", glyph: "❄️", durationMs: 420, trail: true },
        { ...newLayer("particles"), color: "#9be7ff", color2: "#ffffff", count: 14, delayMs: 400, durationMs: 600 },
      ],
    },
  },
  {
    name: "Heal",
    data: {
      description: "Green light and rising crosses.",
      layers: [
        { ...newLayer("glow"), color: "#4fd17a", durationMs: 900 },
        { ...newLayer("particles"), color: "#4fd17a", color2: "#c9ffd8", glyph: "✚", count: 10, size: 0.8, durationMs: 900 },
      ],
    },
  },
  {
    name: "Summon",
    data: {
      description: "A golden ring as the card arrives.",
      layers: [
        { ...newLayer("ring"), color: "#ffd23f", size: 1.8, durationMs: 600 },
        { ...newLayer("glow"), color: "#ffd23f", durationMs: 700 },
      ],
    },
  },
  {
    name: "Shatter",
    data: {
      description: "The card breaks apart.",
      layers: [
        { ...newLayer("flash"), color: "#ffffff", durationMs: 200 },
        { ...newLayer("particles"), color: "#9aa4b2", color2: "#5b6573", glyph: "◆", count: 16, size: 0.7, durationMs: 700, spin: true },
      ],
    },
  },
  {
    name: "Slash",
    data: {
      description: "A quick strike from attacker to target.",
      layers: [
        { ...newLayer("projectile"), color: "#ff4d4d", glyph: "⚔️", durationMs: 300, easing: "easeIn" },
        { ...newLayer("flash"), color: "#ff4d4d", delayMs: 290, durationMs: 250 },
        { ...newLayer("shake"), delayMs: 290, durationMs: 300 },
      ],
    },
  },
  {
    name: "Buff",
    data: {
      description: "Sparkles and a +1 for a card that gets stronger.",
      layers: [
        { ...newLayer("particles"), color: "#4da3ff", color2: "#d6ebff", glyph: "✦", count: 12, size: 0.7, durationMs: 800 },
        { ...newLayer("text"), color: "#4da3ff", glyph: "+1", durationMs: 900 },
      ],
    },
  },
];

let overlayEl: HTMLElement | null = null;

/** The screen-wide layer visual effects draw in. */
export function vfxOverlay(): HTMLElement {
  if (overlayEl && overlayEl.isConnected) return overlayEl;
  overlayEl = document.createElement("div");
  overlayEl.className = "vfx-overlay";
  overlayEl.setAttribute("aria-hidden", "true");
  document.body.appendChild(overlayEl);
  return overlayEl;
}

/** Two stand-in cards to preview an effect on: the source and a target. */
export function VfxStage({ effect, slot, label = "Preview" }: { effect: VisualEffectData | null; slot?: VisualSlot | null; label?: string }) {
  const src = useRef<HTMLDivElement>(null);
  const dst = useRef<HTMLDivElement>(null);
  const [played, setPlayed] = useState(0);
  const play = () => {
    if (!effect || !src.current || !dst.current) return;
    playVisual({
      effect,
      slot,
      from: { rect: src.current.getBoundingClientRect(), el: src.current },
      to: [{ rect: dst.current.getBoundingClientRect(), el: dst.current }],
      overlay: vfxOverlay(),
    });
    setPlayed((n) => n + 1);
  };
  return (
    <div className="vfx-stage" aria-label={`${label} stage`}>
      <div className="vfx-stage-card" ref={src}>
        This card
      </div>
      <button type="button" onClick={play} disabled={!effect || !effect.layers.length} aria-label={label}>
        ▶ {label}
      </button>
      <div className="vfx-stage-card target" ref={dst}>
        Target
      </div>
      {played > 0 && !canAnimate() && <span className="muted small">Animations are not available here.</span>}
      {prefersReducedMotion() && <span className="muted small">Your system asks for reduced motion; the game table skips animations.</span>}
    </div>
  );
}

// ------------------------------------------------------------ setup editor

export const emptyVisualEffect = (): VisualEffectData => ({ description: "", layers: [newLayer("burst")] });

function NumberField({ label, value, min, max, step, onChange, disabled }: { label: string; value: number; min: number; max: number; step?: number | "any"; onChange: (n: number) => void; disabled?: boolean }) {
  return (
    <label>
      {label}
      <input type="number" className="narrow" min={min} max={max} step={step ?? "any"} value={value} disabled={disabled} onChange={(e) => e.target.value !== "" && onChange(Number(e.target.value))} />
    </label>
  );
}

function LayerEditor({ l, onChange, assets, disabled, index }: { l: VisualLayer; onChange: (l: VisualLayer) => void; assets: Asset[]; disabled?: boolean; index: number }) {
  const travels = LAYER_KINDS.find((k) => k.kind === l.kind)?.travels;
  const name = `layer ${index + 1}`;
  return (
    <div className="stack vfx-layer">
      <div className="row wrap">
        <label>
          Kind
          <select aria-label={`Kind of ${name}`} value={l.kind} disabled={disabled} onChange={(e) => onChange({ ...l, kind: e.target.value as VisualLayerKind })}>
            {LAYER_KINDS.map((k) => (
              <option key={k.kind} value={k.kind}>
                {k.label}
              </option>
            ))}
          </select>
        </label>
        {!travels && (
          <label>
            Where
            <select aria-label={`Where ${name} plays`} value={l.at ?? "target"} disabled={disabled} onChange={(e) => onChange({ ...l, at: e.target.value as "target" | "source" })}>
              <option value="target">On each target</option>
              <option value="source">On this card</option>
            </select>
          </label>
        )}
        <ColorInput label="Color" value={l.color} disabled={disabled} onChange={(color) => onChange({ ...l, color })} />
        {l.kind !== "shake" && <ColorInput label="Second color" value={l.color2 ?? ""} disabled={disabled} onChange={(c) => onChange({ ...l, color2: c || null })} />}
      </div>
      <div className="row wrap">
        {["projectile", "burst", "particles", "text"].includes(l.kind) && (
          <label>
            {l.kind === "text" ? "Text" : "Symbol or emoji"}
            <input aria-label={`Symbol of ${name}`} className="narrow" maxLength={24} value={l.glyph ?? ""} placeholder={l.kind === "text" ? "-3" : "🔥"} disabled={disabled} onChange={(e) => onChange({ ...l, glyph: e.target.value })} />
          </label>
        )}
        {["projectile", "burst", "particles"].includes(l.kind) && (
          <label>
            Image
            <ImageSelect
              label={`Image of ${name}`}
              kind="icons"
              value={l.imageAssetId ?? null}
              images={assets.filter((a) => a.mime.startsWith("image/"))}
              onChange={(imageAssetId) => onChange({ ...l, imageAssetId })}
              disabled={disabled}
              emptyLabel="No image"
              optionLabel={(a) => a.originalFilename}
            />
          </label>
        )}
        <NumberField label="Size" value={l.size} min={0.1} max={10} disabled={disabled} onChange={(size) => onChange({ ...l, size })} />
        <NumberField label="Delay (ms)" value={l.delayMs} min={0} max={10000} step={10} disabled={disabled} onChange={(delayMs) => onChange({ ...l, delayMs })} />
        <NumberField label="Duration (ms)" value={l.durationMs} min={50} max={10000} step={10} disabled={disabled} onChange={(durationMs) => onChange({ ...l, durationMs })} />
        {l.kind === "particles" && <NumberField label="Count" value={l.count ?? 12} min={1} max={100} step={1} disabled={disabled} onChange={(count) => onChange({ ...l, count })} />}
        <NumberField label="Opacity" value={l.opacity ?? 1} min={0} max={1} disabled={disabled} onChange={(opacity) => onChange({ ...l, opacity })} />
        <label>
          Motion
          <select aria-label={`Motion of ${name}`} value={l.easing ?? "easeOut"} disabled={disabled} onChange={(e) => onChange({ ...l, easing: e.target.value as VisualLayer["easing"] })}>
            <option value="easeOut">Fast, then slow</option>
            <option value="easeIn">Slow, then fast</option>
            <option value="linear">Steady</option>
            <option value="bounce">Overshoot and settle</option>
          </select>
        </label>
      </div>
      {(l.kind === "projectile" || l.kind === "particles") && (
        <div className="row wrap">
          {l.kind === "projectile" && <Check label="Trail" checked={!!l.trail} disabled={disabled} onChange={(trail) => onChange({ ...l, trail })} />}
          {l.kind === "projectile" && <Check label="Fly in an arc" checked={!!l.arc} disabled={disabled} onChange={(arc) => onChange({ ...l, arc })} />}
          <Check label="Spin" checked={!!l.spin} disabled={disabled} onChange={(spin) => onChange({ ...l, spin })} />
        </div>
      )}
    </div>
  );
}

export function VisualEffectEditor({ data, onChange, assets, disabled }: EditorProps<VisualEffectData>) {
  const layers = data.layers ?? [];
  const set = (next: VisualLayer[]) => onChange({ ...data, layers: next });
  return (
    <>
      <p className="muted small">
        A visual effect is an animation the game table plays, for example when a card is played or destroyed, or when an ability deals damage. It is
        made of layers that play together; use delays to play them one after another. Card types pick default effects, and each card can change them in
        its Effects tab.
      </p>
      <label>
        Start from a preset
        <select
          aria-label="Start from a preset"
          value=""
          disabled={disabled}
          onChange={(e) => {
            const p = PRESETS.find((x) => x.name === e.target.value);
            if (p) onChange({ description: data.description || p.data.description, layers: p.data.layers.map((l) => ({ ...l })) });
          }}
        >
          <option value="">Choose a preset (replaces the layers)…</option>
          {PRESETS.map((p) => (
            <option key={p.name} value={p.name}>
              {p.name}
            </option>
          ))}
        </select>
      </label>
      <label>
        Description
        <textarea rows={2} value={data.description} maxLength={2000} disabled={disabled} onChange={(e) => onChange({ ...data, description: e.target.value })} />
      </label>
      <VfxStage effect={data} />
      <fieldset>
        <legend>Layers</legend>
        {layers.length === 0 && <p className="muted small">No layers yet: this effect shows nothing.</p>}
        <ol className="plain-list stack">
          {layers.map((l, i) => (
            <li key={i} className="panel">
              <div className="row">
                <strong>Layer {i + 1}</strong>
                <span className="spacer" />
                <MoveButtons index={i} length={layers.length} label={`layer ${i + 1}`} disabled={disabled} onMove={(a, b) => set(moveItem(layers, a, b))} />
                <button type="button" className="link danger-text" disabled={disabled} onClick={() => set(layers.filter((_, j) => j !== i))}>
                  Remove
                </button>
              </div>
              <LayerEditor l={l} index={i} assets={assets} disabled={disabled} onChange={(nl) => set(layers.map((x, j) => (j === i ? nl : x)))} />
            </li>
          ))}
        </ol>
        <button type="button" disabled={disabled || layers.length >= 12} onClick={() => set([...layers, newLayer("burst")])}>
          Add a layer
        </button>
      </fieldset>
    </>
  );
}

// ------------------------------------------------------------------ picker

/**
 * Which visual effect plays at one moment. `inherited` describes what plays
 * when nothing is set here (the card type's default), if anything.
 */
export function SlotPicker({
  label,
  value,
  onChange,
  snap,
  inherited,
  disabled,
  compact,
}: {
  label: string;
  value: VisualSlot | undefined;
  onChange: (s: VisualSlot | undefined) => void;
  snap: SetupSnapshot;
  inherited?: string | null;
  disabled?: boolean;
  compact?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const mode = value?.off ? "off" : value?.effect ?? "";
  const chosen = value?.effect ? snap.visualEffects.find((v) => v.id === value.effect) : undefined;
  const inheritedEffect = !isSet(value) && inherited ? snap.visualEffects.find((v) => v.name === inherited) : undefined;
  const tweak = (patch: Partial<VisualSlot>) => onChange({ ...(value ?? {}), ...patch });
  return (
    <div className={`vfx-slot ${compact ? "compact" : ""}`}>
      <div className="row wrap">
        <label className="vfx-slot-label">
          {label}
          <select
            aria-label={label}
            value={mode}
            disabled={disabled}
            onChange={(e) => {
              const v = e.target.value;
              if (v === "") onChange(undefined);
              else if (v === "off") onChange({ off: true });
              else onChange({ effect: v, color: value?.color, scale: value?.scale, speed: value?.speed });
            }}
          >
            <option value="">{inherited === undefined ? "None" : inherited ? `Default (${inherited})` : "Default (none)"}</option>
            {inherited !== undefined && <option value="off">No effect</option>}
            {snap.visualEffects.map((v) => (
              <option key={v.id} value={v.id}>
                {v.name}
              </option>
            ))}
          </select>
        </label>
        {chosen && (
          <button type="button" className="link small" aria-expanded={open} aria-label={`Adjust ${label}`} onClick={() => setOpen(!open)}>
            {open ? "Hide options" : "Options"}
          </button>
        )}
        {(chosen || inheritedEffect) && <VfxMiniPlay effect={(chosen ?? inheritedEffect)!.data} slot={value} label={`Preview ${label}`} />}
      </div>
      {chosen && open && (
        <div className="row wrap vfx-slot-options">
          <ColorInput label="Color" value={value?.color ?? ""} disabled={disabled} onChange={(c) => tweak({ color: c || null })} />
          <label>
            Size ×
            <input type="number" className="narrow" aria-label={`Size of ${label}`} min={0.25} max={4} step="any" value={value?.scale ?? 1} disabled={disabled} onChange={(e) => tweak({ scale: Number(e.target.value) === 1 ? null : Number(e.target.value) })} />
          </label>
          <label>
            Speed ×
            <input type="number" className="narrow" aria-label={`Speed of ${label}`} min={0.25} max={4} step="any" value={value?.speed ?? 1} disabled={disabled} onChange={(e) => tweak({ speed: Number(e.target.value) === 1 ? null : Number(e.target.value) })} />
          </label>
          {(value?.color || value?.scale || value?.speed) && (
            <button type="button" className="link" disabled={disabled} onClick={() => onChange({ effect: value?.effect })}>
              Reset options
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** A small play button that previews an effect from the button to a point beside it. */
function VfxMiniPlay({ effect, slot, label }: { effect: VisualEffectData; slot?: VisualSlot | null; label: string }) {
  const ref = useRef<HTMLButtonElement>(null);
  return (
    <button
      ref={ref}
      type="button"
      className="icon vfx-mini-play"
      aria-label={label}
      title={label}
      onClick={() => {
        const r = ref.current?.getBoundingClientRect();
        if (!r) return;
        const card = { left: r.left - 10, top: r.top - 20, width: 50, height: 70 };
        const target = { ...card, left: card.left + 160 };
        playVisual({ effect, slot, from: { rect: card }, to: [{ rect: target }], overlay: vfxOverlay() });
      }}
    >
      ▶
    </button>
  );
}
