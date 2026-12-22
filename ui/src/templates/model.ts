// Helpers for the template designer: new components, starter layouts, card
// sizes, the fields a template can show, and a sample card for previews.
import type { CardTypeData, Component, ComponentKind, FieldDef, FontStyle, Gradient, Paint, SetupItem, SetupSnapshot, TemplateData } from "../api/types";
import { ANY_ELEMENT } from "../api/types";
import type { CardLike } from "../render/resolve";
import { genreLayout } from "./genreFrames";

export const SIZE_PRESETS: { id: string; label: string; width: number; height: number }[] = [
  { id: "standard", label: "Standard card (2.5 × 3.5 in)", width: 750, height: 1050 },
  { id: "tarot", label: "Tarot (2.75 × 4.75 in)", width: 825, height: 1425 },
  { id: "mini", label: "Mini (1.75 × 2.5 in)", width: 525, height: 750 },
  { id: "square", label: "Square (2.5 × 2.5 in)", width: 750, height: 750 },
  { id: "landscape", label: "Landscape standard (3.5 × 2.5 in)", width: 1050, height: 750 },
];

export const fixed = (color: string): Paint => ({ type: "fixed", color });
export const ELEMENT_COLOR: Paint = { type: "element", fallback: "#8a8f98" };
/** Every element of the card, blended (split cards show all their colors). */
export const ELEMENT_COLORS: Paint = { type: "elements", fallback: "#8a8f98" };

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
    letterSpacing: 0,
    outline: null,
    outlineWidth: 0,
    shadow: null,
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
    group: null,
    showWhen: [],
    fill: null,
    gradient: null,
    shadow: null,
    stroke: null,
    strokeWidth: 0,
    radius: 0,
    shape: "rect",
    shapeAssetId: null,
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

export type AddKind = "field" | "text" | "picture" | "badge" | "rect" | "ellipse" | "polygon" | "icon" | "elementIcons" | "cost" | "keywords" | "image" | "setSymbol" | "symbols";

export const ADD_BUTTONS: { kind: AddKind; label: string; help: string }[] = [
  { kind: "field", label: "Card field", help: "Shows a value from the card editor: name, description, attack, …" },
  { kind: "picture", label: "Picture box", help: "The card's artwork, with crop and zoom" },
  { kind: "cost", label: "Cost", help: "Element or resource cost drawn with icons" },
  { kind: "elementIcons", label: "Element icons", help: "One icon per element of the card" },
  { kind: "keywords", label: "Keyword list", help: "Keywords ticked on the card" },
  { kind: "setSymbol", label: "Set symbol", help: "The symbol of the card's set, optionally in its rarity color" },
  { kind: "badge", label: "Stat badge", help: "A card number (attack, health, …) on a shield, heart or other badge" },
  { kind: "symbols", label: "Repeating symbols", help: "A card number as a row of symbols: four stars for Level 4" },
  { kind: "text", label: "Text", help: "Your own text, e.g. a label" },
  { kind: "rect", label: "Rectangle", help: "Backgrounds, borders, bars, badges" },
  { kind: "ellipse", label: "Circle", help: "Badges and gems" },
  { kind: "polygon", label: "Shape", help: "Hexagon, star, shield, heart, banner and more" },
  { kind: "icon", label: "Icon shape", help: "Your own uploaded icon as a shape, colored by the fill" },
  { kind: "image", label: "Image", help: "A fixed picture from the asset library, e.g. a logo or frame" },
];

const KIND_OF: Record<AddKind, ComponentKind> = {
  field: "text",
  text: "text",
  picture: "image",
  badge: "text",
  rect: "shape",
  ellipse: "shape",
  polygon: "shape",
  icon: "shape",
  elementIcons: "elementIcons",
  cost: "cost",
  keywords: "keywords",
  image: "image",
  setSymbol: "setSymbol",
  symbols: "symbols",
};

/** A new component of a kind, centered on the card. */
export function newComponent(kind: AddKind, doc: TemplateData, fields: FieldOption[]): Component {
  const pick = (pred: (f: FieldOption) => boolean) => fields.find(pred)?.id ?? null;
  const size: Record<AddKind, [number, number]> = {
    field: [doc.width * 0.7, 70],
    text: [doc.width * 0.5, 60],
    picture: [doc.width * 0.85, doc.height * 0.42],
    badge: [110, 120],
    rect: [doc.width * 0.5, doc.height * 0.15],
    ellipse: [100, 100],
    polygon: [140, 140],
    icon: [120, 120],
    elementIcons: [doc.width * 0.4, 56],
    cost: [doc.width * 0.3, 64],
    keywords: [doc.width * 0.8, 46],
    image: [doc.width * 0.3, doc.width * 0.3],
    setSymbol: [56, 56],
    symbols: [doc.width * 0.5, 48],
  };
  const [w, h] = size[kind];
  const names: Record<AddKind, string> = {
    field: "Field",
    text: "Text",
    picture: "Picture box",
    badge: "Badge",
    rect: "Rectangle",
    ellipse: "Circle",
    polygon: "Shape",
    icon: "Icon",
    elementIcons: "Element icons",
    cost: "Cost",
    keywords: "Keywords",
    image: "Image",
    setSymbol: "Set symbol",
    symbols: "Repeating symbols",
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
    case "badge": {
      c.field = pick((f) => f.kind === "number") ?? "name";
      c.name = `${fields.find((f) => f.id === c.field)?.label ?? "Stat"} badge`;
      c.shape = "shield";
      c.fill = ELEMENT_COLOR;
      c.gradient = { stops: [fixed("#1d1d1f")], angle: 90, sharp: false };
      c.stroke = fixed("#ffffff");
      c.strokeWidth = 5;
      c.shadow = { color: fixed("#000000"), blur: 10, x: 0, y: 5, opacity: 0.45 };
      c.font = defaultFont({ size: 56, weight: 800, align: "center", valign: "center", color: fixed("#ffffff"), outline: fixed("#1d1d1f"), outlineWidth: 3 });
      break;
    }
    case "polygon":
      c.shape = "hexagon";
      c.fill = ELEMENT_COLOR;
      c.stroke = fixed("#ffffff");
      c.strokeWidth = 4;
      break;
    case "icon":
      c.shape = "custom";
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
    case "symbols":
      c.field = pick((f) => f.kind === "number");
      c.shape = "star";
      c.fill = fixed("#f2b632");
      c.stroke = fixed("#6b4a00");
      c.strokeWidth = 2;
      c.font = defaultFont({ weight: 700, color: fixed("#1d1d1f") });
      break;
    case "image":
      c.fit = "contain";
      break;
    case "setSymbol":
      c.field = pick((f) => f.kind === "cardSet");
      c.fill = { type: "rarity", fallback: "#1d1d1f" };
      c.showWhen = c.field ? [{ field: c.field, op: "notEmpty" }] : [];
      break;
  }
  return c;
}

/** A field a template component can show. */
export interface FieldOption {
  id: string;
  label: string;
  kind: FieldDef["kind"] | "name" | "type" | "artist";
}

/**
 * Fields offered in the designer: name and type, then every field of the
 * card types that use this template (or of all card types), then the artist
 * of the card's picture.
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
  if (out.some((o) => o.kind === "image") && !out.some((o) => o.id === "artist")) out.push({ id: "artist", label: "Artist of the picture", kind: "artist" });
  return out;
}

/** Frame styles laid out like familiar card-game genres (see genreFrames.ts). */
export type GenreFrame = "grimoire" | "duelist" | "wildlands";

export const GENRE_FRAMES: { id: GenreFrame; label: string; help: string }[] = [
  { id: "grimoire", label: "Grimoire", help: "Spell-book frame: element-colored frame, cost in the name bar, tinted type line and text box, power box in the corner" },
  { id: "duelist", label: "Duelist", help: "Duel frame: element-colored card, emblems in the name box, cost row, square art, stats under a rule" },
  { id: "wildlands", label: "Wildlands", help: "Creature frame: element-colored body, big health number, silver art window, cost and power beside the ability" },
];

export const isGenreFrame = (s: string): s is GenreFrame => GENRE_FRAMES.some((g) => g.id === s);

/** A starting layout for a card type: frame, name, artwork, its fields. */
export type FrameStyle = "classic" | "ornate" | "fullArt" | "minimal" | "token" | GenreFrame;

export const FRAME_STYLES: { id: FrameStyle; label: string; help: string }[] = [
  { id: "classic", label: "Classic", help: "Element-colored frame, light panel, round stat badges" },
  { id: "ornate", label: "Ornate", help: "Gradient frame with gold trim, banner name plate, shield and heart badges" },
  { id: "fullArt", label: "Full art", help: "Artwork covers the card, text on a dark panel" },
  { id: "minimal", label: "Minimal", help: "Clean white card with thin accents" },
  { id: "token", label: "Token", help: "For cards that effects create: big art, a TOKEN banner, short text, stats, and no cost or rarity" },
  ...GENRE_FRAMES,
];

const GOLD = "#d4af37";
const INK = "#1d1d1f";

/** The fields a starter layout places, found by kind. */
export function layoutFields(ty: SetupItem<CardTypeData> | undefined) {
  const fields = ty?.data.fields ?? [];
  return {
    cost: fields.find((f) => f.kind === "elementCost") ?? fields.find((f) => f.kind === "cost"),
    art: fields.find((f) => f.kind === "image"),
    el: fields.find((f) => f.kind === "element"),
    kw: fields.find((f) => f.kind === "keywords"),
    numbers: fields.filter((f) => f.kind === "number").slice(0, 2),
    text: fields.find((f) => f.kind === "longText") ?? fields.find((f) => f.kind === "text"),
    rarity: fields.find((f) => f.kind === "rarity"),
  };
}

const isHealth = (key: string) => /health|hp|life|def/i.test(key);

function styledLayout(style: Exclude<FrameStyle, "classic" | GenreFrame>, ty: SetupItem<CardTypeData> | undefined, W: number, H: number): Component[] {
  const s = Math.min(W / 750, H / 1050);
  const r = (n: number) => Math.round(n * s);
  const f = layoutFields(ty);
  const list: Component[] = [];
  const doc = (): TemplateData => ({ description: "", width: W, height: H, cornerRadius: 0, background: null, components: list });
  const add = (c: Partial<Component> & Pick<Component, "kind" | "name">) => list.push(baseComponent({ ...c, id: freshId(doc(), c.name.toLowerCase().replace(/ /g, "_")) }));
  const shadow = (blur: number, y: number, opacity = 0.45) => ({ color: fixed("#000000"), blur: r(blur), x: 0, y: r(y), opacity });

  if (style === "ornate") {
    add({ kind: "shape", name: "Frame", x: 0, y: 0, w: W, h: H, fill: ELEMENT_COLORS, gradient: { stops: [fixed(INK)], angle: 120, sharp: false }, radius: r(36) });
    add({ kind: "shape", name: "Gold trim", x: r(16), y: r(16), w: W - r(32), h: H - r(32), stroke: fixed(GOLD), strokeWidth: r(4), radius: r(28) });
    const m = r(30);
    add({ kind: "shape", name: "Parchment", x: m, y: m, w: W - 2 * m, h: H - 2 * m, fill: fixed("#f7f0de"), gradient: { stops: [fixed("#e3d3ae")], angle: 90, sharp: false }, radius: r(20) });
    const pad = r(44);
    add({ kind: "shape", name: "Name banner", shape: "banner", x: r(20), y: pad, w: W - r(40), h: r(92), fill: ELEMENT_COLOR, gradient: { stops: [fixed(INK)], angle: 90, sharp: false }, stroke: fixed(GOLD), strokeWidth: r(4), shadow: shadow(10, 5) });
    add({ kind: "text", name: "Name", field: "name", x: r(80), y: pad, w: W - r(160) - (f.cost ? r(130) : 0), h: r(92), font: defaultFont({ family: "serif", size: r(46), weight: 700, valign: "center", color: fixed("#ffffff"), outline: fixed(INK), outlineWidth: r(2), minSize: r(22) }) });
    if (f.cost) add({ kind: "cost", name: f.cost.label, field: f.cost.id, x: W - r(80) - r(130), y: pad + r(14), w: r(130), h: r(64), font: defaultFont({ align: "end", weight: 700, color: fixed("#ffffff") }), shadow: shadow(6, 3) });
    let y = pad + r(108);
    const artH = Math.round(H * 0.42);
    add({ kind: "image", name: f.art?.label ?? "Picture box", imageField: f.art?.id ?? null, x: pad, y, w: W - 2 * pad, h: artH, fill: fixed("#d9cfb8"), stroke: fixed(GOLD), strokeWidth: r(5), radius: r(10), shadow: shadow(12, 6, 0.4) });
    if (f.el) add({ kind: "elementIcons", name: "Element icons", field: f.el.id, x: pad + r(16), y: y + artH - r(66), w: r(300), h: r(52), font: defaultFont({ weight: 700, color: fixed("#ffffff") }), shadow: shadow(6, 2) });
    y += artH + r(14);
    add({ kind: "text", name: "Type line", text: f.el ? "{type}  ·  {element}" : "{type}", x: pad, y, w: W - 2 * pad, h: r(54), fill: fixed("#2b2b2e"), gradient: { stops: [fixed("#0d0d0f")], angle: 90, sharp: false }, stroke: fixed(GOLD), strokeWidth: r(2), radius: r(8), padding: r(18), font: defaultFont({ family: "serif", size: r(26), weight: 700, valign: "center", align: "center", color: fixed(GOLD), uppercase: true, letterSpacing: r(3), minSize: r(16) }) });
    y += r(66);
    if (f.kw) {
      add({ kind: "keywords", name: f.kw.label, field: f.kw.id, x: pad + r(16), y, w: W - 2 * pad - r(32), h: r(44), font: defaultFont({ family: "serif", size: r(28), weight: 700, italic: true, color: fixed("#5b3a12"), minSize: r(16) }) });
      y += r(48);
    }
    const badge = r(112);
    const bottom = H - pad - (f.numbers.length ? badge : 0) - r(4);
    if (f.text) add({ kind: "text", name: f.text.label, field: f.text.id, x: pad + r(16), y, w: W - 2 * pad - r(32), h: Math.max(r(60), bottom - y), font: defaultFont({ family: "serif", size: r(32), color: fixed("#2a2118"), minSize: r(16) }) });
    f.numbers.forEach((n, i) => {
      const x = i === 0 ? r(26) : W - r(26) - badge;
      const health = i > 0 && isHealth(n.id);
      add({
        kind: "text",
        name: n.label,
        field: n.id,
        shape: health ? "heart" : "shield",
        x,
        y: H - r(26) - badge,
        w: badge,
        h: badge,
        fill: fixed(health ? "#15803d" : "#b91c1c"),
        gradient: { stops: [fixed(health ? "#052e16" : "#450a0a")], angle: 90, sharp: false },
        stroke: fixed(GOLD),
        strokeWidth: r(4),
        shadow: shadow(10, 5),
        padding: r(10),
        font: defaultFont({ size: r(50), weight: 800, align: "center", valign: "center", color: fixed("#ffffff"), outline: fixed(INK), outlineWidth: r(2.5), minSize: r(20) }),
      });
    });
    if (f.rarity)
      add({ kind: "shape", name: "Rarity gem", rarityIcon: true, shape: "diamond", x: W / 2 - r(22), y: H - r(30) - r(44), w: r(44), h: r(44), fill: { type: "rarity", fallback: "#9a9a9a" }, stroke: fixed(GOLD), strokeWidth: r(3), shadow: shadow(6, 2), showWhen: [{ field: f.rarity.id, op: "notEmpty" }] });
    return list;
  }

  if (style === "fullArt") {
    add({ kind: "image", name: f.art?.label ?? "Picture box", imageField: f.art?.id ?? null, x: 0, y: 0, w: W, h: H, fill: fixed("#2a2a2e") });
    const pad = r(36);
    add({ kind: "text", name: "Name", field: "name", x: pad, y: pad, w: W - 2 * pad - (f.cost ? r(150) : 0), h: r(84), font: defaultFont({ size: r(52), weight: 800, valign: "center", color: fixed("#ffffff"), shadow: shadow(8, 3, 0.8), minSize: r(24) }) });
    if (f.cost) add({ kind: "cost", name: f.cost.label, field: f.cost.id, x: W - pad - r(140), y: pad + r(10), w: r(140), h: r(64), font: defaultFont({ align: "end", weight: 700, color: fixed("#ffffff") }), shadow: shadow(8, 3, 0.7) });
    if (f.el) add({ kind: "elementIcons", name: "Element icons", field: f.el.id, x: pad, y: pad + r(92), w: r(300), h: r(48), font: defaultFont({ weight: 700, color: fixed("#ffffff") }), shadow: shadow(6, 2, 0.7) });
    const panelH = Math.round(H * 0.36);
    const py = H - pad - panelH;
    add({ kind: "shape", name: "Text panel", x: pad, y: py, w: W - 2 * pad, h: panelH, fill: fixed("#0b0b0f"), opacity: 0.78, radius: r(22) });
    add({ kind: "shape", name: "Panel accent", x: pad, y: py, w: W - 2 * pad, h: r(8), fill: ELEMENT_COLOR, radius: r(4) });
    let y = py + r(22);
    const ix = pad + r(24);
    const iw = W - 2 * pad - r(48);
    add({ kind: "text", name: "Type line", text: f.el ? "{type}  ·  {element}" : "{type}", x: ix, y, w: iw, h: r(40), font: defaultFont({ size: r(24), weight: 700, color: ELEMENT_COLOR, uppercase: true, letterSpacing: r(2), minSize: r(14) }) });
    y += r(44);
    if (f.kw) {
      add({ kind: "keywords", name: f.kw.label, field: f.kw.id, x: ix, y, w: iw, h: r(40), font: defaultFont({ size: r(26), weight: 700, italic: true, color: fixed("#f5f5f7"), minSize: r(14) }) });
      y += r(44);
    }
    const badge = r(92);
    const bottom = H - pad - r(20) - (f.numbers.length ? badge * 0.6 : 0);
    if (f.text) add({ kind: "text", name: f.text.label, field: f.text.id, x: ix, y, w: f.numbers.length ? iw : iw, h: Math.max(r(60), bottom - y), font: defaultFont({ size: r(30), color: fixed("#f5f5f7"), minSize: r(15) }) });
    f.numbers.forEach((n, i) => {
      const x = i === 0 ? pad - r(10) : W - pad + r(10) - badge;
      add({ kind: "text", name: n.label, field: n.id, shape: "ellipse", x, y: H - r(20) - badge, w: badge, h: badge, fill: ELEMENT_COLOR, gradient: { stops: [fixed(INK)], angle: 90, sharp: false }, stroke: fixed("#ffffff"), strokeWidth: r(4), shadow: shadow(10, 4, 0.6), font: defaultFont({ size: r(44), weight: 800, align: "center", valign: "center", color: fixed("#ffffff"), minSize: r(18) }) });
    });
    add({ kind: "shape", name: "Border", x: r(6), y: r(6), w: W - r(12), h: H - r(12), stroke: ELEMENT_COLORS, strokeWidth: r(12), radius: r(32) });
    if (f.rarity)
      add({ kind: "shape", name: "Rarity gem", rarityIcon: true, shape: "star", x: W / 2 - r(22), y: H - r(16) - r(44), w: r(44), h: r(44), fill: { type: "rarity", fallback: "#9a9a9a" }, stroke: fixed("#ffffff"), strokeWidth: r(2), showWhen: [{ field: f.rarity.id, op: "notEmpty" }] });
    return list;
  }

  if (style === "token") {
    // Tokens are made by effects, never paid for or opened from packs, so the
    // frame leaves out cost and rarity and gives the art most of the card.
    add({ kind: "shape", name: "Frame", x: 0, y: 0, w: W, h: H, fill: ELEMENT_COLORS, gradient: { stops: [fixed("#16161a")], angle: 160, sharp: false }, radius: r(36) });
    add({ kind: "shape", name: "Inner line", x: r(18), y: r(18), w: W - r(36), h: H - r(36), stroke: fixed("#e8e8ec"), strokeWidth: r(3), radius: r(26), opacity: 0.85 });
    const pad = r(34);
    const artH = Math.round(H * 0.6);
    add({ kind: "image", name: f.art?.label ?? "Picture box", imageField: f.art?.id ?? null, x: pad, y: pad, w: W - 2 * pad, h: artH, fill: fixed("#2a2a2e"), stroke: fixed("#e8e8ec"), strokeWidth: r(4), radius: r(20), shadow: shadow(12, 5, 0.5) });
    if (f.el) add({ kind: "elementIcons", name: "Element icons", field: f.el.id, x: pad + r(16), y: pad + r(16), w: r(300), h: r(48), font: defaultFont({ weight: 700, color: fixed("#ffffff") }), shadow: shadow(6, 2, 0.7) });
    const bannerW = r(240);
    add({ kind: "text", name: "Token banner", text: "Token", shape: "banner", x: W / 2 - bannerW / 2, y: pad + artH - r(30), w: bannerW, h: r(60), fill: fixed("#f4f4f6"), gradient: { stops: [fixed("#b9bcc4")], angle: 90, sharp: false }, stroke: fixed(INK), strokeWidth: r(2), shadow: shadow(8, 3, 0.5), font: defaultFont({ size: r(28), weight: 800, align: "center", valign: "center", color: fixed(INK), uppercase: true, letterSpacing: r(6), minSize: r(14) }) });
    let y = pad + artH + r(38);
    add({ kind: "text", name: "Name", field: "name", x: pad, y, w: W - 2 * pad, h: r(64), font: defaultFont({ family: "serif", size: r(44), weight: 700, align: "center", valign: "center", color: fixed("#ffffff"), shadow: shadow(6, 2, 0.7), minSize: r(20) }) });
    y += r(64);
    add({ kind: "text", name: "Type line", text: f.el ? "{type}  ·  {element}" : "{type}", x: pad, y, w: W - 2 * pad, h: r(34), font: defaultFont({ size: r(22), weight: 600, align: "center", valign: "center", color: fixed("#d6d6dc"), uppercase: true, letterSpacing: r(2.5), minSize: r(12) }) });
    y += r(42);
    const badge = r(92);
    const ix = pad + (f.numbers.length ? badge + r(8) : r(12));
    const iw = W - 2 * ix;
    if (f.kw) {
      add({ kind: "keywords", name: f.kw.label, field: f.kw.id, x: ix, y, w: iw, h: r(38), font: defaultFont({ size: r(26), weight: 700, italic: true, align: "center", color: fixed("#ffffff"), minSize: r(14) }) });
      y += r(40);
    }
    if (f.text) add({ kind: "text", name: f.text.label, field: f.text.id, x: ix, y, w: iw, h: Math.max(r(50), H - pad - r(8) - y), font: defaultFont({ size: r(26), align: "center", color: fixed("#f0f0f3"), minSize: r(13) }) });
    f.numbers.forEach((n, i) => {
      const x = i === 0 ? pad : W - pad - badge;
      add({ kind: "text", name: n.label, field: n.id, shape: "ellipse", x, y: H - pad - badge, w: badge, h: badge, fill: fixed("#f4f4f6"), gradient: { stops: [fixed("#b9bcc4")], angle: 90, sharp: false }, stroke: fixed(INK), strokeWidth: r(3), shadow: shadow(8, 3, 0.5), font: defaultFont({ size: r(42), weight: 800, align: "center", valign: "center", color: fixed(INK), minSize: r(18) }) });
    });
    return list;
  }

  // Minimal
  add({ kind: "shape", name: "Card", x: 0, y: 0, w: W, h: H, fill: fixed("#ffffff"), stroke: fixed("#d9d9de"), strokeWidth: r(3), radius: r(36) });
  add({ kind: "shape", name: "Accent", x: r(36), y: r(30), w: W - r(72), h: r(10), fill: ELEMENT_COLOR, radius: r(5) });
  const pad = r(40);
  add({ kind: "text", name: "Name", field: "name", x: pad, y: pad + r(16), w: W - 2 * pad - (f.cost ? r(150) : 0), h: r(70), font: defaultFont({ size: r(42), weight: 700, valign: "center", color: fixed(INK), minSize: r(20) }) });
  if (f.cost) add({ kind: "cost", name: f.cost.label, field: f.cost.id, x: W - pad - r(140), y: pad + r(20), w: r(140), h: r(60), font: defaultFont({ align: "end", weight: 700, color: fixed("#ffffff") }) });
  let y = pad + r(100);
  const artH = Math.round(H * 0.44);
  add({ kind: "image", name: f.art?.label ?? "Picture box", imageField: f.art?.id ?? null, x: pad, y, w: W - 2 * pad, h: artH, fill: fixed("#f0f0f2"), radius: r(10) });
  if (f.el) add({ kind: "elementIcons", name: "Element icons", field: f.el.id, x: W - pad - r(300) - r(12), y: y + artH - r(60), w: r(300), h: r(48), font: defaultFont({ align: "end", weight: 700, color: fixed("#ffffff") }) });
  y += artH + r(18);
  add({ kind: "text", name: "Type line", text: f.el ? "{type}  ·  {element}" : "{type}", x: pad, y, w: W - 2 * pad, h: r(36), font: defaultFont({ size: r(22), weight: 600, color: fixed("#6e6e73"), uppercase: true, letterSpacing: r(2.5), minSize: r(14) }) });
  y += r(44);
  if (f.kw) {
    add({ kind: "keywords", name: f.kw.label, field: f.kw.id, x: pad, y, w: W - 2 * pad, h: r(40), font: defaultFont({ size: r(26), weight: 700, color: ELEMENT_COLOR, minSize: r(14) }) });
    y += r(44);
  }
  const badge = r(84);
  const bottom = H - pad - (f.numbers.length ? badge : 0) - r(10);
  if (f.text) add({ kind: "text", name: f.text.label, field: f.text.id, x: pad, y, w: W - 2 * pad, h: Math.max(r(60), bottom - y), font: defaultFont({ size: r(30), color: fixed("#3a3a3c"), minSize: r(15) }) });
  f.numbers.forEach((n, i) => {
    const x = i === 0 ? pad : W - pad - badge;
    add({ kind: "text", name: n.label, field: n.id, shape: "ellipse", x, y: H - pad - badge, w: badge, h: badge, stroke: ELEMENT_COLOR, strokeWidth: r(5), fill: fixed("#ffffff"), font: defaultFont({ size: r(38), weight: 700, align: "center", valign: "center", color: fixed(INK), minSize: r(16) }) });
  });
  if (f.rarity)
    add({ kind: "shape", name: "Rarity mark", rarityIcon: true, shape: "diamond", x: W / 2 - r(14), y: H - pad - r(36), w: r(28), h: r(28), fill: { type: "rarity", fallback: "#9a9a9a" }, showWhen: [{ field: f.rarity.id, op: "notEmpty" }] });
  return list;
}

export function starterLayout(ty: SetupItem<CardTypeData> | undefined, width: number, height: number, style: FrameStyle = "classic"): Component[] {
  if (isGenreFrame(style)) return genreLayout(style, ty, width, height);
  if (style !== "classic") return styledLayout(style, ty, width, height);
  const s = Math.min(width / 750, height / 1050);
  const W = width;
  const H = height;
  const r = (n: number) => Math.round(n * s);
  const fields = ty?.data.fields ?? [];
  const list: Component[] = [];
  const doc = (): TemplateData => ({ description: "", width, height, cornerRadius: 0, background: null, components: list });
  const add = (c: Partial<Component> & Pick<Component, "kind" | "name">) => list.push(baseComponent({ ...c, id: freshId(doc(), c.name.toLowerCase().replace(/ /g, "_")) }));
  const m = r(24);
  add({ kind: "shape", name: "Frame", x: 0, y: 0, w: W, h: H, fill: ELEMENT_COLORS, radius: r(36) });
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
    add({ kind: "shape", name: "Rarity gem", rarityIcon: true, shape: "ellipse", x: W / 2 - r(18), y: H - pad - r(42), w: r(36), h: r(36), fill: { type: "rarity", fallback: "#9a9a9a" }, stroke: fixed("#ffffff"), strokeWidth: r(3), showWhen: [{ field: rarity.id, op: "notEmpty" }] });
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
      case "cardSet":
        values[f.id] = snap.cardSets?.[0]?.id;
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
/** Read older gradients (one `to` color) as a list of stops. */
export function normalizeGradient(g: Partial<Gradient>): Gradient {
  const stops = g.stops?.length ? g.stops : g.to ? [g.to] : [];
  return { stops, angle: g.angle ?? 90, sharp: g.sharp ?? false };
}

export function normalizeTemplate(raw: Partial<TemplateData>): TemplateData {
  const base = emptyTemplate(raw.width ?? 750, raw.height ?? 1050);
  return {
    ...base,
    ...raw,
    components: (raw.components ?? []).map((c) => {
      const b = baseComponent({ id: c.id, kind: c.kind ?? "text" });
      const out = { ...b, ...c, font: { ...b.font, ...(c.font ?? {}) }, crop: { ...b.crop, ...(c.crop ?? {}) } } as Component;
      if (out.gradient) out.gradient = normalizeGradient(out.gradient);
      return out;
    }),
  } as TemplateData;
}
