// Properties panel of the template designer: the selected component's
// settings, or the template's own settings when nothing is selected.
import type { Asset, Component, FilterOp, Paint, ShowRule, TemplateData } from "../api/types";
import { Check, ColorInput } from "../setup/controls";
import { SIZE_PRESETS, type FieldOption } from "./model";

const HEX = /^#[0-9a-f]{6}$/i;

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

/** A color: none, fixed, or taken from the card (element, rarity, card type). */
export function PaintInput({ label, value, onChange, allowNone = true, disabled }: { label: string; value: Paint | null; onChange: (p: Paint | null) => void; allowNone?: boolean; disabled?: boolean }) {
  const type = value?.type ?? "none";
  const color = value ? (value.type === "fixed" ? value.color : value.fallback) : "#888888";
  const set = (t: string, c = color) => {
    const col = HEX.test(c) ? c : "#888888";
    if (t === "none") onChange(null);
    else if (t === "fixed") onChange({ type: "fixed", color: col });
    else onChange({ type: t as "element" | "rarity" | "cardType", fallback: col });
  };
  return (
    <fieldset className="paint-input">
      <legend>{label}</legend>
      <div className="row wrap">
        <select aria-label={`${label} source`} value={type} disabled={disabled} onChange={(e) => set(e.target.value)}>
          {allowNone && <option value="none">None</option>}
          <option value="fixed">Color</option>
          <option value="element">Element color</option>
          <option value="rarity">Rarity color</option>
          <option value="cardType">Card type color</option>
        </select>
        {type !== "none" && <ColorInput label={type === "fixed" ? "Color" : "If the card has none"} value={color} disabled={disabled} onChange={(c) => set(type, c)} />}
      </div>
      {type === "element" && <small className="muted">Uses the card's first element.</small>}
    </fieldset>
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
  return (
    <fieldset>
      <legend>Text</legend>
      <div className="row wrap">
        <label>
          Font
          <select
            aria-label="Font"
            value={f.assetId ?? `builtin:${f.family}`}
            disabled={disabled}
            onChange={(e) => (e.target.value.startsWith("builtin:") ? font({ assetId: null, family: e.target.value.slice(8) as "sans" }) : font({ assetId: e.target.value }))}
          >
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
    </fieldset>
  );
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
}: {
  c: Component;
  doc: TemplateData;
  onChange: (c: Component) => void;
  onRemove: () => void;
  onDuplicate: () => void;
  fields: FieldOption[];
  assets: Asset[];
  disabled?: boolean;
}) {
  const set = (p: Partial<Component>) => onChange({ ...c, ...p });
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
    shape: c.shape === "ellipse" ? "Circle" : "Rectangle",
    image: c.imageField ? "Picture box" : "Image",
    elementIcons: "Element icons",
    keywords: "Keyword list",
    cost: "Cost",
  };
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
            <input aria-label={c.field ? "Format" : "Text"} value={c.text} maxLength={5000} disabled={disabled} placeholder={c.field ? "{value}" : ""} onChange={(e) => set({ text: e.target.value })} />
          </label>
          <small className="muted">
            {c.field ? "Leave empty to show the value as is, or write e.g. +{value}. " : ""}Insert card values with {"{name}"}, {"{type}"}, {"{element}"} or any field key in braces.
          </small>
        </fieldset>
      )}
      {c.kind === "image" && (
        <fieldset>
          <legend>Picture</legend>
          {fieldSelect("Card image field", c.imageField, fields.filter((f) => f.kind === "image"), (imageField) => set({ imageField }), disabled, "None")}
          <label>
            {c.imageField ? "Image when the card has none" : "Image"}
            <select aria-label="Fixed image" value={c.imageAssetId ?? ""} disabled={disabled} onChange={(e) => set({ imageAssetId: e.target.value || null })}>
              <option value="">None</option>
              {images.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.originalFilename}
                </option>
              ))}
            </select>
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
          <small className="muted">Each card can adjust its own crop in the card editor.</small>
        </fieldset>
      )}
      {c.kind === "elementIcons" && fieldSelect("Element field", c.field, fields.filter((f) => f.kind === "element" || f.kind === "elementCost"), (field) => set({ field }), disabled, "First element field")}
      {c.kind === "cost" && fieldSelect("Cost field", c.field, fields.filter((f) => f.kind === "cost" || f.kind === "elementCost"), (field) => set({ field }), disabled, "First cost field")}
      {c.kind === "keywords" && fieldSelect("Keywords field", c.field, fields.filter((f) => f.kind === "keywords"), (field) => set({ field }), disabled, "First keywords field")}
      {(c.kind === "elementIcons" || c.kind === "cost") && (
        <div className="row wrap">
          <label>
            Align
            <select aria-label="Icon alignment" value={c.font.align} disabled={disabled} onChange={(e) => set({ font: { ...c.font, align: e.target.value as "start" } })}>
              <option value="start">Left</option>
              <option value="center">Center</option>
              <option value="end">Right</option>
            </select>
          </label>
          <small className="muted">Icons are as tall as the box. Elements without an icon show a colored circle with their initial.</small>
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
          <Check label="Locked" checked={c.locked} disabled={disabled} onChange={(locked) => set({ locked })} />
          <Check label="Hidden" checked={c.hidden} disabled={disabled} onChange={(hidden) => set({ hidden })} />
        </div>
      </fieldset>

      <fieldset>
        <legend>Box</legend>
        {c.kind !== "image" && (
          <label>
            Shape
            <select aria-label="Shape" value={c.shape} disabled={disabled} onChange={(e) => set({ shape: e.target.value as "rect" })}>
              <option value="rect">Rectangle</option>
              <option value="ellipse">Ellipse</option>
            </select>
          </label>
        )}
        <PaintInput label="Fill" value={c.fill} disabled={disabled} onChange={(fill) => set({ fill })} />
        <PaintInput label="Border" value={c.stroke} disabled={disabled} onChange={(stroke) => set({ stroke, strokeWidth: stroke && c.strokeWidth === 0 ? 4 : c.strokeWidth })} />
        <div className="row wrap">
          {c.stroke && <Num label="Border width" value={c.strokeWidth} min={0} max={200} disabled={disabled} onChange={(strokeWidth) => set({ strokeWidth })} />}
          {c.shape === "rect" && <Num label="Corner radius" value={c.radius} min={0} disabled={disabled} onChange={(radius) => set({ radius })} />}
        </div>
      </fieldset>

      {(c.kind === "text" || c.kind === "keywords") && <FontSection c={c} set={set} assets={assets} disabled={disabled} />}
      {(c.kind === "elementIcons" || c.kind === "cost") && (
        <PaintInput label="Number and letter color" value={c.font.color} allowNone={false} disabled={disabled} onChange={(color) => set({ font: { ...c.font, color } })} />
      )}
      <ShowRules rules={c.showWhen} fields={fields} disabled={disabled} onChange={(showWhen) => set({ showWhen })} />
    </div>
  );
}

export function TemplateProperties({ doc, onChange, disabled }: { doc: TemplateData; onChange: (d: TemplateData) => void; disabled?: boolean }) {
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
        font: { ...c.font, size: Math.max(1, Math.round(c.font.size * s)), minSize: Math.max(1, Math.round(c.font.minSize * s)) },
      })),
    });
  };
  return (
    <div className="stack props">
      <strong>Card</strong>
      <p className="muted small">Select a layer to edit it, or add components from the left.</p>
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
        Description
        <textarea rows={2} value={doc.description} maxLength={5000} disabled={disabled} onChange={(e) => onChange({ ...doc, description: e.target.value })} />
      </label>
    </div>
  );
}
