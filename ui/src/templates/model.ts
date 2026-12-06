// Helpers for the template designer: new components, starter layouts, card
// sizes, the fields a template can show, and a sample card for previews.
import type { CardTypeData, Component, ComponentKind, FieldDef, FontStyle, Paint, SetupItem, SetupSnapshot, TemplateData } from "../api/types";
import { ANY_ELEMENT } from "../api/types";
import type { CardLike } from "../render/resolve";

export const SIZE_PRESETS: { id: string; label: string; width: number; height: number }[] = [
  { id: "standard", label: "Standard card (2.5 × 3.5 in)", width: 750, height: 1050 },
  { id: "tarot", label: "Tarot (2.75 × 4.75 in)", width: 825, height: 1425 },
  { id: "mini", label: "Mini (1.75 × 2.5 in)", width: 525, height: 750 },
  { id: "square", label: "Square (2.5 × 2.5 in)", width: 750, height: 750 },
  { id: "landscape", label: "Landscape standard (3.5 × 2.5 in)", width: 1050, height: 750 },
];

export const fixed = (color: string): Paint => ({ type: "fixed", color });
export const ELEMENT_COLOR: Paint = { type: "element", fallback: "#8a8f98" };

export function defaultFont(over: Partial<FontStyle> = {}): FontStyle {
  return {
    assetId: null,
    family: "sans",
    size: 40,
    weight: 400,
    italic: false,
    lineHeight: 1.2,
    align: "start",
    valign: "start",
    color: fixed("#1d1d1f"),
    autoShrink: true,
    minSize: 14,
    uppercase: false,
    ...over,
  };
}

export function baseComponent(over: Partial<Component> & Pick<Component, "id" | "kind">): Component {
  return {
    name: "",
    x: 0,
    y: 0,
    w: 200,
    h: 100,
    rotation: 0,
    opacity: 1,
    hidden: false,
    locked: false,
    showWhen: [],
    fill: null,
    stroke: null,
    strokeWidth: 0,
    radius: 0,
    shape: "rect",
    text: "",
    font: defaultFont(),
    padding: 0,
    imageField: null,
    imageAssetId: null,
    fit: "cover",
    crop: { x: 0.5, y: 0.5, zoom: 1 },
    field: null,
    ...over,
  };
}

/** A component key not used in the template yet. */
export function freshId(doc: TemplateData, base: string): string {
  const clean = base.replace(/[^A-Za-z0-9_-]+/g, "_").replace(/^_+|_+$/g, "").slice(0, 32) || "item";
  const taken = new Set(doc.components.map((c) => c.id));
  if (!taken.has(clean)) return clean;
  for (let n = 2; ; n++) if (!taken.has(`${clean}_${n}`)) return `${clean}_${n}`;
}

export type AddKind = "field" | "text" | "picture" | "rect" | "ellipse" | "elementIcons" | "cost" | "keywords" | "image";

export const ADD_BUTTONS: { kind: AddKind; label: string; help: string }[] = [
  { kind: "field", label: "Card field", help: "Shows a value from the card editor: name, description, attack, …" },
  { kind: "picture", label: "Picture box", help: "The card's artwork, with crop and zoom" },
  { kind: "cost", label: "Cost", help: "Element or resource cost drawn with icons" },
  { kind: "elementIcons", label: "Element icons", help: "One icon per element of the card" },
  { kind: "keywords", label: "Keyword list", help: "Keywords ticked on the card" },
  { kind: "text", label: "Text", help: "Your own text, e.g. a label" },
  { kind: "rect", label: "Rectangle", help: "Backgrounds, borders, bars, badges" },
  { kind: "ellipse", label: "Circle", help: "Badges and gems" },
  { kind: "image", label: "Image", help: "A fixed picture from the asset library, e.g. a logo or frame" },
];

const KIND_OF: Record<AddKind, ComponentKind> = {
  field: "text",
  text: "text",
  picture: "image",
  rect: "shape",
  ellipse: "shape",
  elementIcons: "elementIcons",
  cost: "cost",
  keywords: "keywords",
  image: "image",
};

/** A new component of a kind, centered on the card. */
export function newComponent(kind: AddKind, doc: TemplateData, fields: FieldOption[]): Component {
  const pick = (pred: (f: FieldOption) => boolean) => fields.find(pred)?.id ?? null;
  const size: Record<AddKind, [number, number]> = {
    field: [doc.width * 0.7, 70],
    text: [doc.width * 0.5, 60],
    picture: [doc.width * 0.85, doc.height * 0.42],
    rect: [doc.width * 0.5, doc.height * 0.15],
    ellipse: [100, 100],
    elementIcons: [doc.width * 0.4, 56],
    cost: [doc.width * 0.3, 64],
    keywords: [doc.width * 0.8, 46],
    image: [doc.width * 0.3, doc.width * 0.3],
  };
  const [w, h] = size[kind];
  const names: Record<AddKind, string> = {
    field: "Field",
    text: "Text",
    picture: "Picture box",
    rect: "Rectangle",
    ellipse: "Circle",
    elementIcons: "Element icons",
    cost: "Cost",
    keywords: "Keywords",
    image: "Image",
  };
  const c = baseComponent({
    id: freshId(doc, names[kind].toLowerCase().replace(/ /g, "_")),
    name: names[kind],
    kind: KIND_OF[kind],
    x: Math.round((doc.width - w) / 2),
    y: Math.round((doc.height - h) / 2),
    w: Math.round(w),
    h: Math.round(h),
  });
  switch (kind) {
    case "field": {
      c.field = pick((f) => f.id === "name") ?? "name";
      c.name = fields.find((f) => f.id === c.field)?.label ?? "Name";
      c.font = defaultFont({ size: 36, valign: "center" });
      break;
    }
    case "text":
      c.text = "Text";
      c.font = defaultFont({ size: 32, valign: "center" });
      break;
    case "picture":
      c.imageField = pick((f) => f.kind === "image");
      c.fill = fixed("#e9e6df");
      c.radius = 12;
      break;
    case "rect":
      c.fill = fixed("#eeeae2");
      c.radius = 12;
      break;
    case "ellipse":
      c.shape = "ellipse";
      c.fill = ELEMENT_COLOR;
      break;
    case "elementIcons":
      c.field = pick((f) => f.kind === "element");
      c.font = defaultFont({ color: fixed("#ffffff"), weight: 700 });
      break;
    case "cost":
      c.field = pick((f) => f.kind === "elementCost") ?? pick((f) => f.kind === "cost");
      c.font = defaultFont({ align: "end", color: fixed("#ffffff"), weight: 700 });
      break;
    case "keywords":
      c.field = pick((f) => f.kind === "keywords");
      c.font = defaultFont({ size: 28, italic: true, weight: 700, color: fixed("#3a3a3c") });
      break;
    case "image":
      c.fit = "contain";
      break;
  }
  return c;
}

/** A field a template component can show. */
export interface FieldOption {
  id: string;
  label: string;
  kind: FieldDef["kind"] | "name" | "type";
}

/**
 * Fields offered in the designer: name and type, then every field of the
 * card types that use this template (or of all card types).
 */
export function fieldOptions(snap: SetupSnapshot, templateId: string | null): FieldOption[] {
  const users = snap.cardTypes.filter((t) => t.data.templateId === templateId);
  const types = users.length ? users : snap.cardTypes;
  const out: FieldOption[] = [
    { id: "name", label: "Name", kind: "name" },
    { id: "type", label: "Card type", kind: "type" },
  ];
  for (const t of types) {
    for (const f of t.data.fields) {
      if (!out.some((o) => o.id === f.id)) out.push({ id: f.id, label: f.label, kind: f.kind });
    }
  }
  return out;
}

/** A starting layout for a card type: frame, name, artwork, its fields. */
export function starterLayout(ty: SetupItem<CardTypeData> | undefined, width: number, height: number): Component[] {
  const s = Math.min(width / 750, height / 1050);
  const W = width;
  const H = height;
  const r = (n: number) => Math.round(n * s);
  const fields = ty?.data.fields ?? [];
  const list: Component[] = [];
  const doc = (): TemplateData => ({ description: "", width, height, cornerRadius: 0, background: null, components: list });
  const add = (c: Partial<Component> & Pick<Component, "kind" | "name">) => list.push(baseComponent({ ...c, id: freshId(doc(), c.name.toLowerCase().replace(/ /g, "_")) }));
  const m = r(24);
  add({ kind: "shape", name: "Frame", x: 0, y: 0, w: W, h: H, fill: ELEMENT_COLOR, radius: r(36) });
  add({ kind: "shape", name: "Inner panel", x: m, y: m, w: W - 2 * m, h: H - 2 * m, fill: fixed("#fbfaf7"), radius: r(24) });
  const pad = r(40);
  add({ kind: "shape", name: "Name bar", x: pad, y: pad, w: W - 2 * pad, h: r(84), fill: ELEMENT_COLOR, radius: r(16), opacity: 0.92 });
  add({ kind: "text", name: "Name", field: "name", x: pad + r(20), y: pad, w: W - 2 * pad - r(170), h: r(84), font: defaultFont({ size: r(44), weight: 700, valign: "center", color: fixed("#ffffff"), minSize: r(22) }) });
  const cost = fields.find((f) => f.kind === "elementCost") ?? fields.find((f) => f.kind === "cost");
  if (cost) add({ kind: "cost", name: cost.label, field: cost.id, x: W - pad - r(150), y: pad + r(8), w: r(138), h: r(68), font: defaultFont({ align: "end", weight: 700, color: fixed("#ffffff") }) });
  let y = pad + r(96);
  const art = fields.find((f) => f.kind === "image");
  const artH = Math.round(H * 0.44);
  add({ kind: "image", name: art?.label ?? "Picture box", imageField: art?.id ?? null, x: pad, y, w: W - 2 * pad, h: artH, fill: fixed("#e9e6df"), stroke: ELEMENT_COLOR, strokeWidth: r(4), radius: r(12) });
  const el = fields.find((f) => f.kind === "element");
  if (el) add({ kind: "elementIcons", name: "Element icons", field: el.id, x: pad + r(16), y: y + artH - r(66), w: r(300), h: r(52), font: defaultFont({ weight: 700, color: fixed("#ffffff") }) });
  y += artH + r(12);
  add({ kind: "text", name: "Type line", text: el ? "{type}  ·  {element}" : "{type}", x: pad, y, w: W - 2 * pad, h: r(56), fill: fixed("#eeeae2"), radius: r(12), padding: r(18), font: defaultFont({ size: r(28), weight: 600, valign: "center", color: fixed("#3a3a3c"), minSize: r(18) }) });
  y += r(68);
  const kw = fields.find((f) => f.kind === "keywords");
  if (kw) {
    add({ kind: "keywords", name: kw.label, field: kw.id, x: pad + r(16), y, w: W - 2 * pad - r(32), h: r(46), font: defaultFont({ size: r(28), weight: 700, italic: true, color: fixed("#3a3a3c"), minSize: r(16) }) });
    y += r(50);
  }
  const numbers = fields.filter((f) => f.kind === "number").slice(0, 2);
  const badge = r(100);
  const bottom = H - pad - (numbers.length ? badge : 0) - r(10);
  const text = fields.find((f) => f.kind === "longText") ?? fields.find((f) => f.kind === "text");
  if (text) add({ kind: "text", name: text.label, field: text.id, x: pad + r(16), y, w: W - 2 * pad - r(32), h: Math.max(r(60), bottom - y), font: defaultFont({ size: r(32), minSize: r(16) }) });
  const colors = ["#c2410c", "#15803d"];
  numbers.forEach((f, i) => {
    const x = i === 0 ? pad : W - pad - badge;
    add({ kind: "shape", name: `${f.label} badge`, shape: "ellipse", x, y: H - pad - badge + r(6), w: badge, h: badge, fill: fixed(colors[i]), stroke: fixed("#ffffff"), strokeWidth: r(5) });
    add({ kind: "text", name: f.label, field: f.id, x, y: H - pad - badge + r(6), w: badge, h: badge, font: defaultFont({ size: r(46), weight: 800, align: "center", valign: "center", color: fixed("#ffffff"), minSize: r(20) }) });
  });
  const rarity = fields.find((f) => f.kind === "rarity");
  if (rarity)
    add({ kind: "shape", name: "Rarity gem", shape: "ellipse", x: W / 2 - r(18), y: H - pad - r(42), w: r(36), h: r(36), fill: { type: "rarity", fallback: "#9a9a9a" }, stroke: fixed("#ffffff"), strokeWidth: r(3), showWhen: [{ field: rarity.id, op: "notEmpty" }] });
  return list;
}

/** A made-up card with every field filled, for previewing a template. */
export function sampleCard(snap: SetupSnapshot, ty: SetupItem<CardTypeData> | undefined): CardLike {
  const values: Record<string, unknown> = {};
  const kw = snap.keywords[0]?.name;
  for (const f of ty?.data.fields ?? []) {
    switch (f.kind) {
      case "text":
        values[f.id] = f.label;
        break;
      case "longText":
        values[f.id] = `${kw ? `{${kw}}. ` : ""}This is where the card's rules text goes. Long text shrinks to fit the box.`;
        break;
      case "number":
        values[f.id] = f.min != null && f.min > 3 ? f.min : 3;
        break;
      case "boolean":
        values[f.id] = true;
        break;
      case "choice":
        values[f.id] = f.multiple ? (f.options ?? []).slice(0, 1) : f.options?.[0];
        break;
      case "tags":
        values[f.id] = ["Sample"];
        break;
      case "element":
        values[f.id] = f.multiple ? snap.elements.slice(0, 2).map((e) => e.id) : snap.elements[0]?.id;
        break;
      case "keywords":
        values[f.id] = snap.keywords.slice(0, 2).map((k) => k.id);
        break;
      case "rarity":
        values[f.id] = snap.rarities[snap.rarities.length - 1]?.id;
        break;
      case "cost":
        if (snap.resources[0]) values[f.id] = { [snap.resources[0].id]: 2 };
        break;
      case "elementCost":
        values[f.id] = snap.elements[0] ? { [ANY_ELEMENT]: 1, [snap.elements[0].id]: 2 } : { [ANY_ELEMENT]: 3 };
        break;
      default:
        break;
    }
  }
  return { name: "Sample card", cardTypeId: ty?.id ?? "", values, layout: {} };
}

export const emptyTemplate = (width = 750, height = 1050): TemplateData => ({
  description: "",
  width,
  height,
  cornerRadius: Math.round(Math.min(width, height) * 0.048),
  background: fixed("#ffffff"),
  components: [],
});

/** Fill in defaults the core adds when it stores a template (for raw files such as the demo). */
export function normalizeTemplate(raw: Partial<TemplateData>): TemplateData {
  const base = emptyTemplate(raw.width ?? 750, raw.height ?? 1050);
  return {
    ...base,
    ...raw,
    components: (raw.components ?? []).map((c) => {
      const b = baseComponent({ id: c.id, kind: c.kind ?? "text" });
      return { ...b, ...c, font: { ...b.font, ...(c.font ?? {}) }, crop: { ...b.crop, ...(c.crop ?? {}) } } as Component;
    }),
  } as TemplateData;
}
