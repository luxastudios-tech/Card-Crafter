// Properties panel of the template designer: the selected component's
// settings, or the template's own settings when nothing is selected.
import { useState } from "react";
import { DEFAULT_TAG_SEPARATOR, DEFAULT_SYMBOLS, MAX_PAINT_COLORS, MAX_SYMBOLS, SHAPES, type Asset, type BlendMode, type Gradient, type Component, type CostStyle, type FilterOp, type Paint, type Shadow, type ShapeKind, type ShowRule, type SymbolStyle, type TemplateData } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { SHAPE_LABELS } from "../render/shapes";
import { align, bounds, distribute, matchSize, type AlignHow } from "./arrange";
import { Check, ColorInput } from "../setup/controls";
import { SIZE_PRESETS, type FieldOption } from "./model";
import { isColor, linkMatching, useGameStyle } from "../render/gameStyle";
import { GrowInputs } from "./GrowInputs";
import { BraceInput, type BraceSuggestion } from "../components/BraceInput";


function Num({ label, value, onChange, min, max, step, disabled }: { label: string; value: number; onChange: (v: number) => void; min?: number; max?: number; step?: number; disabled?: boolean }) {
  return (
    <label className="prop-num">
      {label}
      <input
        type="number"
        value={Number.isFinite(value) ? Math.round(value * 100) / 100 : 0}
        min={min}
        max={max}
        step={step ?? 1}
        disabled={disabled}
        onChange={(e) => e.target.value !== "" && !Number.isNaN(Number(e.target.value)) && onChange(Number(e.target.value))}
      />
    </label>
  );
}

/** How a layer mixes with the ones below. */
const BLENDS: [BlendMode, string][] = [
  ["multiply", "Multiply (darkens)"],
  ["color-burn", "Burn"],
  ["darken", "Darker only"],
  ["screen", "Screen (lightens)"],
  ["color-dodge", "Glow"],
  ["lighten", "Lighter only"],
  ["overlay", "Overlay (contrast)"],
  ["soft-light", "Soft light"],
  ["hard-light", "Hard light"],
  ["color", "Tint (its color, their light)"],
  ["luminosity", "Light only (its light, their color)"],
];

/** A color: none, fixed, or taken from the card (element, rarity, card type, tag). */
export function PaintInput({ label, value, onChange, allowNone = true, multi = true, disabled }: { label: string; value: Paint | null | undefined; onChange: (p: Paint | null) => void; allowNone?: boolean; multi?: boolean; disabled?: boolean }) {
  const type = value?.type ?? "none";
  const color = value ? (value.type === "fixed" ? value.color : value.fallback) : "#888888";
  const set = (t: string, c = color) => {
    const col = isColor(c) ? c : "#888888";
    if (t === "none") onChange(null);
    else if (t === "fixed") onChange({ type: "fixed", color: col });
    else onChange({ type: t as "element" | "elements" | "rarity" | "cardType" | "tags", fallback: col });
  };
  return (
    <fieldset className="paint-input">
      <legend>{label}</legend>
      <div className="row wrap">
        <select aria-label={`${label} source`} value={type} disabled={disabled} onChange={(e) => set(e.target.value)}>
          {allowNone && <option value="none">None</option>}
          <option value="fixed">Color</option>
          <option value="element">Element color</option>
          {multi && <option value="elements">All element colors</option>}
          <option value="rarity">Rarity color</option>
          <option value="cardType">Card type color</option>
          <option value="tags">Tag color</option>
        </select>
        {type !== "none" && <ColorInput label={type === "fixed" ? "Color" : "If the card has none"} value={color} disabled={disabled} onChange={(c) => set(type, c)} />}
      </div>
      {type === "element" && <small className="muted">Uses the card's first element.</small>}
      {type === "tags" && <small className="muted">Uses the color of the card's first tag that has one (Game setup, Tags).</small>}
      {type === "elements" && <small className="muted">Each of the card's elements in order (up to 5), so a two-element card shows both colors. One element gives a plain color.</small>}
    </fieldset>
  );
}

const DEFAULT_SHADOW: Shadow = { color: { type: "fixed", color: "#000000" }, blur: 12, x: 0, y: 6, opacity: 0.5 };

/** Drop shadow or glow settings; `prefix` keeps labels unique when two appear. */
function ShadowInputs({ prefix, value, onChange, disabled }: { prefix: string; value: Shadow | null; onChange: (s: Shadow | null) => void; disabled?: boolean }) {
  return (
    <div className="stack tight">
      <Check label={prefix} checked={!!value} disabled={disabled} onChange={(on) => onChange(on ? DEFAULT_SHADOW : null)} />
      {value && (
        <>
          <PaintInput label={`${prefix} color`} value={value.color} allowNone={false} multi={false} disabled={disabled} onChange={(color) => color && onChange({ ...value, color })} />
          <div className="row wrap">
            <Num label={`${prefix} blur`} value={value.blur} min={0} max={200} disabled={disabled} onChange={(blur) => onChange({ ...value, blur })} />
            <Num label={`${prefix} offset X`} value={value.x} min={-500} max={500} disabled={disabled} onChange={(x) => onChange({ ...value, x })} />
            <Num label={`${prefix} offset Y`} value={value.y} min={-500} max={500} disabled={disabled} onChange={(y) => onChange({ ...value, y })} />
            <Num label={`${prefix} strength`} value={value.opacity} min={0} max={1} step={0.05} disabled={disabled} onChange={(opacity) => onChange({ ...value, opacity })} />
          </div>
          <small className="muted">Offset 0 and 0 makes a glow around the edges.</small>
        </>
      )}
    </div>
  );
}

const OPS: { op: FilterOp; label: string; needsValue: boolean }[] = [
  { op: "notEmpty", label: "has a value", needsValue: false },
  { op: "isEmpty", label: "is empty", needsValue: false },
  { op: "equals", label: "is", needsValue: true },
  { op: "contains", label: "contains", needsValue: true },
  { op: "atLeast", label: "is at least", needsValue: true },
  { op: "atMost", label: "is at most", needsValue: true },
];

function ShowRules({ rules, fields, onChange, disabled }: { rules: ShowRule[]; fields: FieldOption[]; onChange: (r: ShowRule[]) => void; disabled?: boolean }) {
  const shown = fields.filter((f) => f.id !== "type");
  return (
    <fieldset>
      <legend>Show only when</legend>
      {rules.length === 0 && <p className="muted small">Always shown.</p>}
      {rules.map((r, i) => {
        const op = OPS.find((o) => o.op === r.op);
        const set = (patch: Partial<ShowRule>) => onChange(rules.map((x, j) => (j === i ? { ...x, ...patch } : x)));
        return (
          <div key={i} className="row wrap">
            <select aria-label="Rule field" value={r.field} disabled={disabled} onChange={(e) => set({ field: e.target.value })}>
              {shown.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.label}
                </option>
              ))}
            </select>
            <select aria-label="Rule test" value={r.op} disabled={disabled} onChange={(e) => set({ op: e.target.value as FilterOp })}>
              {OPS.map((o) => (
                <option key={o.op} value={o.op}>
                  {o.label}
                </option>
              ))}
            </select>
            {op?.needsValue && (
              <input
                aria-label="Rule value"
                className="narrow"
                value={r.value === undefined || r.value === null ? "" : String(r.value)}
                disabled={disabled}
                onChange={(e) => set({ value: r.op === "atLeast" || r.op === "atMost" ? Number(e.target.value) : e.target.value })}
              />
            )}
            <button type="button" className="link danger-text" disabled={disabled} onClick={() => onChange(rules.filter((_, j) => j !== i))}>
              Remove
            </button>
          </div>
        );
      })}
      <button type="button" disabled={disabled || shown.length === 0} onClick={() => onChange([...rules, { field: shown[0].id, op: "notEmpty" }])}>
        Add rule
      </button>
    </fieldset>
  );
}

function FontSection({ c, set, assets, disabled }: { c: Component; set: (p: Partial<Component>) => void; assets: Asset[]; disabled?: boolean }) {
  const f = c.font;
  const font = (p: Partial<Component["font"]>) => set({ font: { ...f, ...p } });
  const fonts = assets.filter((a) => a.mime.startsWith("font/"));
  const styleFonts = useGameStyle()?.fonts ?? [];
  const named = styleFonts.find((s) => s.id === f.namedFont);
  return (
    <fieldset>
      <legend>Text</legend>
      <div className="row wrap">
        <label>
          Font
          <select
            aria-label="Font"
            value={named ? `style:${named.id}` : (f.assetId ?? `builtin:${f.family}`)}
            disabled={disabled}
            onChange={(e) => {
              const v = e.target.value;
              const s = v.startsWith("style:") ? styleFonts.find((x) => x.id === v.slice(6)) : undefined;
              if (s) font({ namedFont: s.id, assetId: s.assetId ?? null, family: s.family });
              else if (v.startsWith("builtin:")) font({ namedFont: undefined, assetId: null, family: v.slice(8) as "sans" });
              else font({ namedFont: undefined, assetId: v });
            }}
          >
            {styleFonts.length > 0 && (
              <optgroup label="Game style">
                {styleFonts.map((s) => (
                  <option key={s.id} value={`style:${s.id}`}>
                    {s.name}
                  </option>
                ))}
              </optgroup>
            )}
            <option value="builtin:sans">Sans serif</option>
            <option value="builtin:serif">Serif</option>
            <option value="builtin:mono">Monospace</option>
            {fonts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.originalFilename}
              </option>
            ))}
          </select>
        </label>
        <label>
          Weight
          <select aria-label="Weight" value={f.weight} disabled={disabled} onChange={(e) => font({ weight: Number(e.target.value) })}>
            {[300, 400, 500, 600, 700, 800, 900].map((w) => (
              <option key={w} value={w}>
                {w === 400 ? "Regular" : w === 700 ? "Bold" : w}
              </option>
            ))}
          </select>
        </label>
      </div>
      {fonts.length === 0 && <small className="muted">Add font files (TTF, OTF, WOFF) in the project's assets to use your own fonts.</small>}
      <div className="row wrap">
        <Num label="Size" value={f.size} min={1} max={1000} disabled={disabled} onChange={(size) => font({ size, minSize: Math.min(f.minSize, size) })} />
        <Num label="Line height" value={f.lineHeight} min={0.5} max={4} step={0.05} disabled={disabled} onChange={(lineHeight) => font({ lineHeight })} />
        <Num label="Padding" value={c.padding} min={0} max={500} disabled={disabled} onChange={(padding) => set({ padding })} />
      </div>
      <div className="row wrap">
        <Check label="Shrink to fit" checked={f.autoShrink} disabled={disabled} onChange={(autoShrink) => font({ autoShrink })} />
        {f.autoShrink && <Num label="Smallest size" value={f.minSize} min={1} max={f.size} disabled={disabled} onChange={(minSize) => font({ minSize })} />}
      </div>
      <div className="row wrap">
        <Check label="Italic" checked={f.italic} disabled={disabled} onChange={(italic) => font({ italic })} />
        <Check label="Uppercase" checked={f.uppercase} disabled={disabled} onChange={(uppercase) => font({ uppercase })} />
      </div>
      <div className="row wrap">
        <label>
          Align
          <select aria-label="Horizontal alignment" value={f.align} disabled={disabled} onChange={(e) => font({ align: e.target.value as "start" })}>
            <option value="start">Left</option>
            <option value="center">Center</option>
            <option value="end">Right</option>
          </select>
        </label>
        <label>
          Vertical
          <select aria-label="Vertical alignment" value={f.valign} disabled={disabled} onChange={(e) => font({ valign: e.target.value as "start" })}>
            <option value="start">Top</option>
            <option value="center">Middle</option>
            <option value="end">Bottom</option>
          </select>
        </label>
      </div>
      <PaintInput label="Text color" value={f.color} allowNone={false} disabled={disabled} onChange={(color) => font({ color })} />
      <Num label="Letter spacing" value={f.letterSpacing} min={-50} max={200} step={0.5} disabled={disabled} onChange={(letterSpacing) => font({ letterSpacing })} />
      <label className="prop-num">
        Curve
        <span className="row">
          <input type="range" aria-label="Curve" min={-180} max={180} step={5} value={f.curve ?? 0} disabled={disabled} onChange={(e) => {
              const curve = Number(e.target.value) || undefined;
              // A curve is usually wanted around the middle; it can be aligned otherwise afterwards.
              font({ curve, ...(curve && !f.curve && f.align === "start" ? { align: "center" as const } : {}) });
            }} />
          <span className="small">{f.curve ? `${Math.abs(f.curve)}° ${f.curve > 0 ? "up" : "down"}` : "Straight"}</span>
        </span>
      </label>
      <PaintInput label="Text outline" value={f.outline} disabled={disabled} onChange={(outline) => font({ outline, outlineWidth: outline && f.outlineWidth === 0 ? 3 : f.outlineWidth })} />
      {f.outline && <Num label="Text outline width" value={f.outlineWidth} min={0} max={50} step={0.5} disabled={disabled} onChange={(outlineWidth) => font({ outlineWidth })} />}
      <ShadowInputs prefix="Text shadow" value={f.shadow} disabled={disabled} onChange={(shadow) => font({ shadow })} />
    </fieldset>
  );
}

const DIRECTIONS: [number, string][] = [
  [90, "Top to bottom"],
  [0, "Left to right"],
  [45, "Diagonal ↘"],
  [135, "Diagonal ↙"],
];

/** Extra colors after the fill (5 in all), direction, and blend or bands. */
function GradientInputs({ c, set, disabled }: { c: Component; set: (p: Partial<Component>) => void; disabled?: boolean }) {
  const multi = c.fill?.type === "elements";
  const g = c.gradient;
  const update = (p: Partial<Gradient>) => set({ gradient: { ...(g ?? { stops: [], angle: 90, sharp: false }), ...p } });
  const stops = g?.stops ?? [];
  const room = MAX_PAINT_COLORS - 1 - stops.length;
  return (
    <fieldset>
      <legend>Colors</legend>
      {!multi && !g && (
        <button type="button" disabled={disabled} onClick={() => update({ stops: [{ type: "fixed", color: "#000000" }] })}>
          Add a color (gradient)
        </button>
      )}
      {stops.map((p, i) => (
        <div key={i} className="row wrap">
          <PaintInput label={`Color ${i + 2}`} value={p} allowNone={false} multi={false} disabled={disabled} onChange={(np) => np && update({ stops: stops.map((x, j) => (j === i ? np : x)) })} />
          <button type="button" className="icon" aria-label={`Remove color ${i + 2}`} disabled={disabled} onClick={() => (stops.length === 1 && !multi ? set({ gradient: null }) : update({ stops: stops.filter((_, j) => j !== i) }))}>
            ×
          </button>
        </div>
      ))}
      {(g || multi) && (
        <>
          {room > 0 && (
            <button type="button" disabled={disabled} onClick={() => update({ stops: [...stops, { type: "fixed", color: "#ffffff" }] })}>
              {multi ? "Add another color after the element colors" : `Add another color (${stops.length + 2} of ${MAX_PAINT_COLORS})`}
            </button>
          )}
          <div className="row wrap">
            <label>
              Direction
              <select
                aria-label="Gradient direction"
                value={DIRECTIONS.some(([a]) => a === (g?.angle ?? 90)) ? String(g?.angle ?? 90) : "custom"}
                disabled={disabled}
                onChange={(e) => e.target.value !== "custom" && update({ angle: Number(e.target.value) })}
              >
                {DIRECTIONS.map(([a, l]) => (
                  <option key={a} value={a}>
                    {l}
                  </option>
                ))}
                <option value="custom">Custom angle</option>
              </select>
            </label>
            <Num label="Angle" value={g?.angle ?? 90} min={-360} max={360} step={15} disabled={disabled} onChange={(angle) => update({ angle })} />
          </div>
          <Check label="Split into bands (no blending)" checked={g?.sharp ?? false} disabled={disabled} onChange={(sharp) => update({ sharp })} />
          <small className="muted">{multi ? "The card's element colors come first, in order, then any colors added here (5 colors at most)." : "Colors run from the fill to the last color."} 0° runs left to right, 90° top to bottom.</small>
        </>
      )}
    </fieldset>
  );
}

/** Pick an image asset as a custom shape, or upload a new icon. */
function IconPicker({ value, images, onChange, disabled }: { value: string | null; images: Asset[]; onChange: (id: string | null) => void; disabled?: boolean }) {
  const sorted = [...images].sort((a, b) => Number(b.kind === "icons") - Number(a.kind === "icons") || a.originalFilename.localeCompare(b.originalFilename));
  return (
    <div className="stack tight">
      <label>
        Icon
        <ImageSelect label="Shape icon" kind="icons" value={value} images={sorted} disabled={disabled} showMissing={false} emptyLabel="Choose an icon…" onChange={onChange} />
      </label>
      <small className="muted">PNG with a transparent background or SVG. With a fill, the icon's silhouette is painted in that color (element color works too); with no fill, the icon keeps its own colors.</small>
    </div>
  );
}

/** What "{" suggests in template text: placeholders, the card type's fields, then keywords. */
export function textSuggestions(fields: FieldOption[], bound: boolean, keywords: string[]): BraceSuggestion[] {
  const out: BraceSuggestion[] = [];
  const add = (key: string, hint: string) => {
    if (key && !out.some((x) => x.key.toLowerCase() === key.toLowerCase())) out.push({ key, hint });
  };
  if (bound) add("value", "the chosen card field");
  add("name", "card name");
  add("type", "card type");
  add("element", "all elements");
  add("artist", "artist of the card's picture");
  for (const f of fields) add(f.id, f.label);
  for (const k of keywords) add(k, "keyword (shown in bold)");
  return out;
}

function fieldSelect(label: string, value: string | null, options: FieldOption[], onChange: (v: string | null) => void, disabled?: boolean, emptyLabel = "—") {
  return (
    <label>
      {label}
      <select aria-label={label} value={value ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value || null)}>
        <option value="">{emptyLabel}</option>
        {options.map((f) => (
          <option key={f.id} value={f.id}>
            {f.label} ({f.id})
          </option>
        ))}
      </select>
    </label>
  );
}

export function ComponentProperties({
  c,
  doc,
  onChange,
  onRemove,
  onDuplicate,
  fields,
  assets,
  disabled,
  keywords = [],
  onShowGrown,
}: {
  c: Component;
  doc: TemplateData;
  onChange: (c: Component) => void;
  onRemove: () => void;
  onDuplicate: () => void;
  fields: FieldOption[];
  assets: Asset[];
  disabled?: boolean;
  /** Keyword names, suggested after "{" in text. */
  keywords?: string[];
  /** Show the preview card with its boxes grown. */
  onShowGrown?: () => void;
}) {
  const set = (p: Partial<Component>) => onChange({ ...c, ...p });
  const braceSuggestions = textSuggestions(fields, !!c.field, keywords);
  const images = assets.filter((a) => a.mime.startsWith("image/"));
  const align = (how: string) => {
    const pos: Record<string, Partial<Component>> = {
      left: { x: 0 },
      hcenter: { x: Math.round((doc.width - c.w) / 2) },
      right: { x: doc.width - c.w },
      top: { y: 0 },
      vcenter: { y: Math.round((doc.height - c.h) / 2) },
      bottom: { y: doc.height - c.h },
    };
    set(pos[how]);
  };
  const KIND_LABEL: Record<Component["kind"], string> = {
    text: c.field ? "Card field" : "Text",
    shape: c.shape === "ellipse" ? "Circle" : SHAPE_LABELS[c.shape],
    image: c.imageField ? "Picture box" : "Image",
    elementIcons: "Element icons",
    keywords: "Keyword list",
    cost: "Cost",
    setSymbol: "Set symbol",
    symbols: "Repeating symbols",
  };
  const symbols: SymbolStyle = { ...DEFAULT_SYMBOLS, ...(c.symbols ?? {}) };
  const setSymbols = (p: Partial<SymbolStyle>) => set({ symbols: { ...symbols, ...p } });
  return (
    <div className="stack props">
      <div className="row">
        <strong>{KIND_LABEL[c.kind]}</strong>
        <span className="spacer" />
        <button type="button" disabled={disabled} onClick={onDuplicate}>
          Duplicate
        </button>
        <button type="button" className="danger-text" disabled={disabled} onClick={onRemove}>
          Delete
        </button>
      </div>
      <div className="row wrap">
        <label>
          Layer name
          <input aria-label="Layer name" value={c.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
        </label>
        <label>
          Key
          <input aria-label="Component key" className="mono narrow-wide" value={c.id} maxLength={40} disabled={disabled} onChange={(e) => set({ id: e.target.value.replace(/[^A-Za-z0-9_-]/g, "") })} />
        </label>
      </div>

      {c.kind === "text" && (
        <fieldset>
          <legend>Content</legend>
          {fieldSelect("Card field", c.field, fields, (field) => set({ field, name: c.name === "Field" || fields.some((f) => f.label === c.name) ? fields.find((f) => f.id === field)?.label ?? c.name : c.name }), disabled, "None (your own text)")}
          <label>
            {c.field ? "Format (optional)" : "Text"}
            <BraceInput aria-label={c.field ? "Format" : "Text"} value={c.text} maxLength={5000} disabled={disabled} placeholder={c.field ? "{value}" : "Type { to insert a card value"} suggestions={braceSuggestions} onValueChange={(text) => set({ text })} />
          </label>
          <small className="muted">
            {c.field ? "Leave empty to show the value as is, or write e.g. +{value}. " : ""}Type {"{"} to pick a card value: {"{name}"}, {"{type}"}, {"{element}"}, any field key, or a keyword.
          </small>
        </fieldset>
      )}
      {c.kind === "image" && (
        <fieldset>
          <legend>Picture</legend>
          {fieldSelect("Card image field", c.imageField, fields.filter((f) => f.kind === "image"), (imageField) => set({ imageField }), disabled, "None")}
          <label>
            {c.imageField ? "Image when the card has none" : "Image"}
            <ImageSelect label="Fixed image" kind="artwork" value={c.imageAssetId} images={images} disabled={disabled} showMissing={false} onChange={(imageAssetId) => set({ imageAssetId })} />
          </label>
          <label>
            Fit
            <select aria-label="Fit" value={c.fit} disabled={disabled} onChange={(e) => set({ fit: e.target.value as "cover" })}>
              <option value="cover">Fill the box (crop)</option>
              <option value="contain">Show all (letterbox)</option>
              <option value="stretch">Stretch</option>
            </select>
          </label>
          {c.fit !== "stretch" && (
            <div className="row wrap">
              <Num label="Zoom" value={c.crop.zoom} min={1} max={10} step={0.05} disabled={disabled} onChange={(zoom) => set({ crop: { ...c.crop, zoom } })} />
              <Num label="Focus left–right" value={c.crop.x} min={0} max={1} step={0.05} disabled={disabled} onChange={(x) => set({ crop: { ...c.crop, x } })} />
              <Num label="Focus up–down" value={c.crop.y} min={0} max={1} step={0.05} disabled={disabled} onChange={(y) => set({ crop: { ...c.crop, y } })} />
            </div>
          )}
          <label className="prop-num">
            Soft edge
            <input type="range" aria-label="Soft edge" min={0} max={Math.round(Math.min(c.w, c.h) * 0.4)} value={c.softEdge ?? 0} disabled={disabled} onChange={(e) => set({ softEdge: Number(e.target.value) || undefined })} />
          </label>
          <small className="muted">Each card can adjust its own crop in the card editor.</small>
        </fieldset>
      )}
      {c.kind === "elementIcons" && fieldSelect("Element field", c.field, fields.filter((f) => f.kind === "element" || f.kind === "elementCost"), (field) => set({ field }), disabled, "First element field")}
      {c.kind === "cost" && fieldSelect("Cost field", c.field, fields.filter((f) => f.kind === "cost" || f.kind === "elementCost"), (field) => set({ field }), disabled, "First cost field")}
      {c.kind === "cost" && (
        <label>
          Show amounts as
          <select aria-label="Cost style" value={c.costStyle ?? "auto"} disabled={disabled} onChange={(e) => set({ costStyle: e.target.value === "auto" ? undefined : (e.target.value as CostStyle) })}>
            <option value="auto">Automatic: element costs repeat the icon (up to 4), others show a number</option>
            <option value="repeat">Repeated icons: 3 Fire shows three Fire icons (up to 10)</option>
            <option value="number">Number in the icon: 3 Fire shows one Fire icon with a 3</option>
          </select>
        </label>
      )}
      {c.kind === "keywords" && fieldSelect("Keywords field", c.field, fields.filter((f) => f.kind === "keywords"), (field) => set({ field }), disabled, "First keywords field")}
      {c.kind === "symbols" && (
        <fieldset>
          <legend>Number</legend>
          {fieldSelect("Number field", c.field, fields.filter((f) => f.kind === "number"), (field) => set({ field }), disabled, "First number field")}
          <div className="row wrap">
            <Num label="Most symbols" value={symbols.max} min={1} max={MAX_SYMBOLS} disabled={disabled} onChange={(max) => setSymbols({ max: Math.min(MAX_SYMBOLS, Math.max(1, Math.round(max))) })} />
            <Num label="Space between" value={symbols.gap} min={0} max={2} step={0.05} disabled={disabled} onChange={(gap) => setSymbols({ gap: Math.min(2, Math.max(0, gap)) })} />
          </div>
          <Check
            label="Also show the ones not reached"
            checked={!!symbols.empty}
            disabled={disabled}
            onChange={(on) => setSymbols({ empty: on ? { type: "fixed", color: "#d5d0c5" } : undefined })}
          />
          {symbols.empty && <PaintInput label="Color when not reached" value={symbols.empty} allowNone={false} multi={false} disabled={disabled} onChange={(p) => p && setSymbols({ empty: p })} />}
          <small className="muted">
            Symbols are as tall as the box and shrink to fit it; a box that is taller than wide stacks them. A number above {symbols.max} shows one symbol and the number.
          </small>
        </fieldset>
      )}
      {(c.kind === "elementIcons" || c.kind === "cost" || c.kind === "symbols") && (
        <div className="row wrap">
          <label>
            Align
            <select aria-label="Icon alignment" value={c.font.align} disabled={disabled} onChange={(e) => set({ font: { ...c.font, align: e.target.value as "start" } })}>
              <option value="start">Left</option>
              <option value="center">Center</option>
              <option value="end">Right</option>
            </select>
          </label>
          {c.kind !== "symbols" && <small className="muted">Icons are as tall as the box. Elements without an icon show a colored circle with their initial.</small>}
        </div>
      )}

      <fieldset>
        <legend>Position and size</legend>
        <div className="row wrap">
          <Num label="X" value={c.x} disabled={disabled || c.locked} onChange={(x) => set({ x })} />
          <Num label="Y" value={c.y} disabled={disabled || c.locked} onChange={(y) => set({ y })} />
          <Num label="Width" value={c.w} min={1} disabled={disabled || c.locked} onChange={(w) => set({ w: Math.max(1, w) })} />
          <Num label="Height" value={c.h} min={1} disabled={disabled || c.locked} onChange={(h) => set({ h: Math.max(1, h) })} />
          <Num label="Rotation" value={c.rotation} min={-360} max={360} disabled={disabled || c.locked} onChange={(rotation) => set({ rotation })} />
        </div>
        <div className="row wrap align-buttons" role="group" aria-label="Align on card">
          {[
            ["left", "⇤ Left"],
            ["hcenter", "↔ Center"],
            ["right", "Right ⇥"],
            ["top", "⤒ Top"],
            ["vcenter", "↕ Middle"],
            ["bottom", "Bottom ⤓"],
          ].map(([k, l]) => (
            <button key={k} type="button" className="icon" disabled={disabled || c.locked} onClick={() => align(k)}>
              {l}
            </button>
          ))}
        </div>
        <div className="row wrap">
          <label className="prop-num">
            Opacity
            <input type="range" aria-label="Opacity" min={0} max={1} step={0.05} value={c.opacity} disabled={disabled} onChange={(e) => set({ opacity: Number(e.target.value) })} />
          </label>
          <label>
            Blend
            <select aria-label="Blend" value={c.blend ?? ""} disabled={disabled} onChange={(e) => set({ blend: (e.target.value || undefined) as Component["blend"] })}>
              <option value="">Normal</option>
              {BLENDS.map(([id, label]) => (
                <option key={id} value={id}>
                  {label}
                </option>
              ))}
            </select>
          </label>
          <Check label="Locked" checked={c.locked} disabled={disabled} onChange={(locked) => set({ locked })} />
          <Check label="Hidden" checked={c.hidden} disabled={disabled} onChange={(hidden) => set({ hidden })} />
        </div>
      </fieldset>

      {(c.kind === "text" || c.kind === "keywords") && <GrowInputs c={c} doc={doc} disabled={disabled} onChange={(grow) => set({ grow })} onShow={onShowGrown} />}

      {c.kind === "setSymbol" && (
        <fieldset>
          <legend>Set symbol</legend>
          {fieldSelect("Set field", c.field, fields.filter((f) => f.kind === "cardSet"), (field) => set({ field }), disabled, "First set field")}
          <PaintInput label="Symbol color" value={c.fill} disabled={disabled} onChange={(fill) => set({ fill, gradient: fill ? c.gradient : null })} />
          {c.fill && <GradientInputs c={c} set={set} disabled={disabled} />}
          <small className="muted">
            No color draws the symbol as it was uploaded. A color fills its shape in one solid color: pick &quot;Rarity color&quot; to match the card&apos;s rarity. A set without a
            symbol shows its code.
          </small>
          <ShadowInputs prefix="Shadow" value={c.shadow} disabled={disabled} onChange={(shadow) => set({ shadow })} />
        </fieldset>
      )}
      {c.kind !== "setSymbol" && (
        <fieldset>
          <legend>{c.kind === "symbols" ? "Symbol" : c.kind === "shape" ? "Shape" : "Box"}</legend>
          <label>
            Shape
            <select aria-label="Shape" value={c.shape} disabled={disabled} onChange={(e) => set({ shape: e.target.value as ShapeKind })}>
              {SHAPES.map((k) => (
                <option key={k} value={k}>
                  {SHAPE_LABELS[k]}
                </option>
              ))}
            </select>
          </label>
          {c.shape === "custom" && <IconPicker value={c.shapeAssetId} images={images} disabled={disabled} onChange={(shapeAssetId) => set({ shapeAssetId })} />}
          {c.kind === "shape" && (
            <Check
              label="Use the card's rarity icon"
              checked={!!c.rarityIcon}
              disabled={disabled}
              onChange={(on) => set(on ? { rarityIcon: true, fill: c.fill ?? { type: "rarity", fallback: "#9a9a9a" } } : { rarityIcon: undefined })}
            />
          )}
          {c.rarityIcon && c.kind === "shape" && (
            <p className="muted small">When the card&apos;s rarity has an icon, it is drawn in the fill (a single solid color) instead of this shape. Pick &quot;Rarity color&quot; as the fill to match the rarity.</p>
          )}
          <PaintInput label="Fill" value={c.fill} disabled={disabled} onChange={(fill) => set({ fill, gradient: fill ? c.gradient : null })} />
          {c.fill && <GradientInputs c={c} set={set} disabled={disabled} />}
          {c.shape !== "custom" && (
            <>
              <PaintInput label="Border" value={c.stroke} disabled={disabled} onChange={(stroke) => set({ stroke, strokeWidth: stroke && c.strokeWidth === 0 ? 4 : c.strokeWidth })} />
              <div className="row wrap">
                {c.stroke && <Num label="Border width" value={c.strokeWidth} min={0} max={200} disabled={disabled} onChange={(strokeWidth) => set({ strokeWidth })} />}
                {c.shape === "rect" && <Num label="Corner radius" value={c.radius} min={0} disabled={disabled} onChange={(radius) => set({ radius })} />}
              </div>
            </>
          )}
          <ShadowInputs prefix="Shadow" value={c.shadow} disabled={disabled} onChange={(shadow) => set({ shadow })} />
        </fieldset>
      )}

      {(c.kind === "text" || c.kind === "keywords") && <FontSection c={c} set={set} assets={assets} disabled={disabled} />}
      {(c.kind === "elementIcons" || c.kind === "cost" || c.kind === "symbols") && (
        <PaintInput label={c.kind === "symbols" ? "Number color" : "Number and letter color"} value={c.font.color} allowNone={false} disabled={disabled} onChange={(color) => set({ font: { ...c.font, color } })} />
      )}
      <ShowRules rules={c.showWhen} fields={fields} disabled={disabled} onChange={(showWhen) => set({ showWhen })} />
    </div>
  );
}

/** Several layers selected: arrange them together. */
export function MultiProperties({
  doc,
  list,
  onChange,
  onGroup,
  onDuplicate,
  onCopy,
  onRemove,
  disabled,
}: {
  doc: TemplateData;
  list: Component[];
  onChange: (changed: Component[]) => void;
  onGroup: (on: boolean) => void;
  onDuplicate: () => void;
  onCopy: () => void;
  onRemove: () => void;
  disabled?: boolean;
}) {
  const grouped = list.every((c) => c.group && c.group === list[0].group);
  const box = bounds(list);
  const card = { x: 0, y: 0, w: doc.width, h: doc.height };
  const [toCard, setToCard] = useState(false);
  const ALIGN: [AlignHow, string][] = [
    ["left", "⇤ Left"],
    ["hcenter", "↔ Center"],
    ["right", "Right ⇥"],
    ["top", "⤒ Top"],
    ["vcenter", "↕ Middle"],
    ["bottom", "Bottom ⤓"],
  ];
  return (
    <div className="stack props">
      <div className="row wrap">
        <strong>{list.length} layers selected</strong>
        <span className="spacer" />
        <button type="button" onClick={onCopy}>
          Copy
        </button>
        <button type="button" disabled={disabled} onClick={onDuplicate}>
          Duplicate
        </button>
        <button type="button" className="danger-text" disabled={disabled} onClick={onRemove}>
          Delete
        </button>
      </div>
      <fieldset>
        <legend>Group</legend>
        <p className="muted small">{grouped ? `These layers form ${list[0].group!.replace("_", " ")}: clicking one on the card selects them all.` : "Group layers to select and move them together."}</p>
        <div className="row wrap">
          {!grouped && (
            <button type="button" disabled={disabled} onClick={() => onGroup(true)}>
              Group (Ctrl+G)
            </button>
          )}
          {list.some((c) => c.group) && (
            <button type="button" disabled={disabled} onClick={() => onGroup(false)}>
              Ungroup
            </button>
          )}
        </div>
      </fieldset>
      <fieldset>
        <legend>Align</legend>
        <div className="row wrap align-buttons" role="group" aria-label="Align layers">
          {ALIGN.map(([k, l]) => (
            <button key={k} type="button" className="icon" disabled={disabled} onClick={() => onChange(align(list, k, toCard ? card : box))}>
              {l}
            </button>
          ))}
        </div>
        <Check label="Align to the card instead of the selection" checked={toCard} onChange={setToCard} />
      </fieldset>
      <fieldset>
        <legend>Spacing and size</legend>
        <div className="row wrap">
          <button type="button" disabled={disabled || list.length < 3} onClick={() => onChange(distribute(list, "x"))}>
            Space evenly across
          </button>
          <button type="button" disabled={disabled || list.length < 3} onClick={() => onChange(distribute(list, "y"))}>
            Space evenly down
          </button>
        </div>
        <div className="row wrap">
          <button type="button" disabled={disabled} onClick={() => onChange(matchSize(list, "w", list[0]))}>
            Same width
          </button>
          <button type="button" disabled={disabled} onClick={() => onChange(matchSize(list, "h", list[0]))}>
            Same height
          </button>
        </div>
        <small className="muted">Sizes are copied from {list[0].name || list[0].id} (the lowest selected layer). Locked layers do not move.</small>
      </fieldset>
      <fieldset>
        <legend>All selected</legend>
        <div className="row wrap">
          <Check label="Locked" checked={list.every((c) => c.locked)} disabled={disabled} onChange={(locked) => onChange(list.map((c) => ({ ...c, locked })))} />
          <Check label="Hidden" checked={list.every((c) => c.hidden)} disabled={disabled} onChange={(hidden) => onChange(list.map((c) => ({ ...c, hidden })))} />
        </div>
        <label className="prop-num">
          Opacity
          <input type="range" aria-label="Opacity of selected" min={0} max={1} step={0.05} value={list[0].opacity} disabled={disabled} onChange={(e) => onChange(list.map((c) => ({ ...c, opacity: Number(e.target.value) })))} />
        </label>
      </fieldset>
    </div>
  );
}

/** Quick picks for the tag separator. */
const TAG_SEPARATORS = [" * ", " • ", " · ", " / ", ", "];

export function TemplateProperties({ doc, onChange, disabled }: { doc: TemplateData; onChange: (d: TemplateData) => void; disabled?: boolean }) {
  const matching = linkMatching(doc, useGameStyle());
  const preset = SIZE_PRESETS.find((p) => p.width === doc.width && p.height === doc.height)?.id ?? "custom";
  const resize = (width: number, height: number) => {
    // Keep components in proportion when the card size changes.
    const sx = width / doc.width;
    const sy = height / doc.height;
    const s = Math.min(sx, sy);
    onChange({
      ...doc,
      width,
      height,
      cornerRadius: Math.round(doc.cornerRadius * s),
      components: doc.components.map((c) => ({
        ...c,
        x: Math.round(c.x * sx),
        y: Math.round(c.y * sy),
        w: Math.max(1, Math.round(c.w * sx)),
        h: Math.max(1, Math.round(c.h * sy)),
        radius: Math.round(c.radius * s),
        strokeWidth: Math.round(c.strokeWidth * s * 10) / 10,
        padding: Math.round(c.padding * s),
        ...(c.grow ? { grow: { ...c.grow, min: Math.round(c.grow.min * sy), max: Math.max(1, Math.round(c.grow.max * sy)) } } : {}),
        font: { ...c.font, size: Math.max(1, Math.round(c.font.size * s)), minSize: Math.max(1, Math.round(c.font.minSize * s)) },
      })),
    });
  };
  return (
    <div className="stack props">
      <strong>Card</strong>
      <p className="muted small">Select a layer to edit it, or add components from the left.</p>
      {matching.count > 0 && (
        <button type="button" disabled={disabled} title="They look the same now, and change with the game's style from then on" onClick={() => onChange(matching.out)}>
          Connect {matching.count} matching color{matching.count === 1 ? "" : "s"} to the style
        </button>
      )}
      <label>
        Size
        <select
          aria-label="Card size"
          value={preset}
          disabled={disabled}
          onChange={(e) => {
            const p = SIZE_PRESETS.find((x) => x.id === e.target.value);
            if (p) resize(p.width, p.height);
          }}
        >
          {SIZE_PRESETS.map((p) => (
            <option key={p.id} value={p.id}>
              {p.label}
            </option>
          ))}
          <option value="custom">Custom</option>
        </select>
      </label>
      <div className="row wrap">
        <Num label="Width" value={doc.width} min={100} max={4000} disabled={disabled} onChange={(w) => w >= 100 && w <= 4000 && resize(w, doc.height)} />
        <Num label="Height" value={doc.height} min={100} max={4000} disabled={disabled} onChange={(h) => h >= 100 && h <= 4000 && resize(doc.width, h)} />
        <button type="button" disabled={disabled} onClick={() => resize(doc.height, doc.width)}>
          {doc.width > doc.height ? "Make portrait" : "Make landscape"}
        </button>
      </div>
      <small className="muted">Sizes are in pixels at 300 dpi. Resizing scales the layout.</small>
      <Num label="Corner radius" value={doc.cornerRadius} min={0} max={Math.min(doc.width, doc.height) / 2} disabled={disabled} onChange={(cornerRadius) => onChange({ ...doc, cornerRadius })} />
      <PaintInput label="Background" value={doc.background} disabled={disabled} onChange={(background) => onChange({ ...doc, background })} />
      <label>
        Tag separator
        <span className="row">
          <input
            aria-label="Tag separator"
            value={doc.tagSeparator ?? DEFAULT_TAG_SEPARATOR}
            maxLength={12}
            disabled={disabled}
            onChange={(e) => onChange({ ...doc, tagSeparator: e.target.value })}
          />
          {TAG_SEPARATORS.map((s) => (
            <button key={s} type="button" className="small" disabled={disabled} aria-pressed={(doc.tagSeparator ?? DEFAULT_TAG_SEPARATOR) === s} onClick={() => onChange({ ...doc, tagSeparator: s })}>
              {s.trim()}
            </button>
          ))}
        </span>
      </label>
      <small className="muted">Drawn between a card's tags, such as its subtypes. Spaces count.</small>
      <label>
        Description
        <textarea rows={2} value={doc.description} maxLength={5000} disabled={disabled} onChange={(e) => onChange({ ...doc, description: e.target.value })} />
      </label>
    </div>
  );
}
