// Three built-in frame styles laid out the way familiar card-game genres
// arrange a card: a spell-book frame (cost in the name bar, type line, text
// box, power box), a duel-monster frame (emblem, cost row, square art, text
// box with stats under a rule) and a creature frame (big health number,
// silver art window, cost-and-power line). The names, shapes and ornaments are
// CardForge's own.
//
// Every part that a genre would color by the card's color uses the card's
// element colors: solid parts use "All element colors" (so a two-element card
// shows both), and pale panels are the element colors under a semi-transparent
// light layer, so they are tints of the same colors. Plates built from two
// layers share a group, so one click moves both.
import type { CardTypeData, Component, FieldDef, Paint, SetupItem, ShapeKind, Shadow, TemplateData } from "../api/types";
import { ELEMENT_COLORS, baseComponent, defaultFont, fixed, freshId, layoutFields, type GenreFrame } from "./model";

const INK = "#1d1d1f";
const PARCHMENT = "#f6f1e3";
// Literal paints: this module and model.ts import each other, so nothing here
// may call into model.ts before a layout is built.
const SILVER: Paint = { type: "fixed", color: "#f4f5f7" };
const SILVER_DARK: Paint = { type: "fixed", color: "#9aa1ab" };
/** Left to right, so a two-element card splits its frame side by side. */
const ACROSS = 0;

const isHealth = (key: string) => /health|hp|life|def/i.test(key);

/** Health first if there is one, then the other number. */
function healthAndPower(numbers: FieldDef[]) {
  const health = numbers.find((n) => isHealth(n.id)) ?? (numbers.length > 1 ? numbers[1] : undefined);
  const power = numbers.find((n) => n !== health);
  return { health, power };
}

export function genreLayout(style: GenreFrame, ty: SetupItem<CardTypeData> | undefined, W: number, H: number): Component[] {
  const s = Math.min(W / 750, H / 1050);
  const r = (n: number) => Math.round(n * s);
  // Vertical positions are laid out for a standard card and stretched to the height.
  const v = (n: number) => Math.round((n * H) / 1050);
  const f = layoutFields(ty);
  const subtypes = ty?.data.fields.find((x) => x.id === "subtypes" || x.kind === "tags");
  const supertype = ty?.data.fields.find((x) => x.id === "supertype");
  const list: Component[] = [];
  const doc = (): TemplateData => ({ description: "", width: W, height: H, cornerRadius: 0, background: null, components: list });
  const add = (c: Partial<Component> & Pick<Component, "kind" | "name">) => {
    const made = baseComponent({ ...c, id: freshId(doc(), c.name.toLowerCase().replace(/ /g, "_")) });
    list.push(made);
    return made;
  };
  const shadow = (blur: number, y: number, opacity = 0.45): Shadow => ({ color: fixed("#000000"), blur: r(blur), x: 0, y: r(y), opacity });
  const notEmpty = (field: FieldDef | undefined) => (field ? [{ field: field.id, op: "notEmpty" as const }] : []);
  let groups = 0;

  /**
   * An element-colored plate. With `tint`, a light layer on top turns it into
   * a pale version of the same colors (0 = full color, 1 = no color).
   */
  const plate = (
    name: string,
    x: number,
    y: number,
    w: number,
    h: number,
    o: { radius?: number; shape?: ShapeKind; tint?: number; tintColor?: string; angle?: number; stroke?: Paint; strokeWidth?: number; shadow?: Shadow; dark?: number } = {},
  ) => {
    const group = o.tint || o.dark ? `${style}_plate_${++groups}` : null;
    const radius = o.radius ?? 0;
    const shape = o.shape ?? "rect";
    add({ kind: "shape", name, x, y, w, h, shape, radius, fill: ELEMENT_COLORS, gradient: { stops: [], angle: o.angle ?? ACROSS, sharp: false }, stroke: o.stroke ?? null, strokeWidth: o.strokeWidth ?? 0, shadow: o.shadow ?? null, group });
    const inset = Math.ceil((o.strokeWidth ?? 0) / 2);
    const over = { kind: "shape" as const, x: x + inset, y: y + inset, w: w - 2 * inset, h: h - 2 * inset, shape, radius: Math.max(0, radius - inset), group };
    if (o.tint) add({ ...over, name: `${name} tint`, fill: fixed(o.tintColor ?? PARCHMENT), opacity: o.tint });
    if (o.dark) add({ ...over, name: `${name} shade`, fill: fixed("#000000"), gradient: { stops: [fixed("#ffffff")], angle: 90, sharp: false }, opacity: o.dark });
  };
  const typeLine = (withElement: boolean) =>
    `${supertype ? `[{${supertype.id}} ]` : ""}{type}${subtypes ? `[ — {${subtypes.id}}]` : ""}${withElement && f.el ? "[  ·  {element}]" : ""}`;

  if (style === "grimoire") {
    // Black edge, element frame with a carved inner line.
    add({ kind: "shape", name: "Edge", x: 0, y: 0, w: W, h: H, fill: fixed("#121212"), radius: r(34) });
    const fm = r(22);
    plate("Frame", fm, fm, W - 2 * fm, H - 2 * fm, { radius: r(16), dark: 0.16 });
    add({ kind: "shape", name: "Frame groove", x: fm + r(12), y: fm + r(12), w: W - 2 * fm - r(24), h: H - 2 * fm - r(24), stroke: fixed("#000000"), strokeWidth: r(2), radius: r(10), opacity: 0.35 });
    const px = r(48);
    const pw = W - 2 * px;
    // Name bar with the cost at its right end.
    const nameY = v(46);
    const nameH = r(72);
    plate("Name plate", px, nameY, pw, nameH, { radius: r(14), tint: 0.6, stroke: fixed(INK), strokeWidth: r(3), shadow: shadow(6, 3, 0.35) });
    add({ kind: "text", name: "Name", field: "name", x: px + r(22), y: nameY, w: pw - r(44) - (f.cost ? r(180) : 0), h: nameH, font: defaultFont({ family: "serif", size: r(42), weight: 700, valign: "center", color: fixed(INK), minSize: r(20) }) });
    if (f.cost) add({ kind: "cost", name: f.cost.label, field: f.cost.id, x: px + pw - r(16) - r(180), y: nameY + r(12), w: r(180), h: r(48), font: defaultFont({ align: "end", weight: 700, color: fixed("#ffffff") }), shadow: shadow(3, 2, 0.5) });
    // Art, slightly narrower than the plates.
    const ax = r(62);
    const artY = nameY + nameH + v(8);
    const artH = v(418);
    add({ kind: "image", name: f.art?.label ?? "Picture box", imageField: f.art?.id ?? null, x: ax, y: artY, w: W - 2 * ax, h: artH, fill: fixed("#d8d2c4"), stroke: fixed(INK), strokeWidth: r(4) });
    // Type line with the rarity gem.
    const typeY = artY + artH + v(8);
    const typeH = r(62);
    plate("Type plate", px, typeY, pw, typeH, { radius: r(14), tint: 0.6, stroke: fixed(INK), strokeWidth: r(3), shadow: shadow(6, 3, 0.35) });
    add({ kind: "text", name: "Type line", text: typeLine(false), x: px + r(22), y: typeY, w: pw - r(44) - (f.rarity ? r(60) : 0), h: typeH, font: defaultFont({ family: "serif", size: r(30), weight: 700, valign: "center", color: fixed(INK), minSize: r(16) }) });
    if (f.rarity) add({ kind: "shape", name: "Rarity gem", rarityIcon: true, shape: "diamond", x: px + pw - r(22) - r(40), y: typeY + (typeH - r(40)) / 2, w: r(40), h: r(40), fill: { type: "rarity", fallback: "#9a9a9a" }, stroke: fixed(INK), strokeWidth: r(2), showWhen: notEmpty(f.rarity) });
    // Text box: a pale tint of the element colors.
    const boxX = r(60);
    const boxY = typeY + typeH + v(8);
    const boxBottom = H - v(96);
    plate("Text box", boxX, boxY, W - 2 * boxX, boxBottom - boxY, { radius: r(6), tint: 0.8, stroke: fixed(INK), strokeWidth: r(2) });
    let y = boxY + r(16);
    const tx = boxX + r(24);
    const tw = W - 2 * boxX - r(48);
    if (f.kw) {
      add({ kind: "keywords", name: f.kw.label, field: f.kw.id, x: tx, y, w: tw, h: r(42), font: defaultFont({ family: "serif", size: r(30), weight: 700, color: fixed(INK), minSize: r(16) }) });
      y += r(46);
    }
    if (f.text) add({ kind: "text", name: f.text.label, field: f.text.id, x: tx, y, w: tw, h: Math.max(r(60), boxBottom - r(16) - y), font: defaultFont({ family: "serif", size: r(32), color: fixed(INK), minSize: r(15) }) });
    // Footer: element icons on the left, power box on the right.
    if (f.el) add({ kind: "elementIcons", name: "Element icons", field: f.el.id, x: r(52), y: H - v(80), w: r(240), h: r(42), font: defaultFont({ weight: 700, color: fixed("#ffffff") }), shadow: shadow(4, 2, 0.5) });
    if (f.numbers.length) {
      const [a, b] = f.numbers;
      const bw = r(170);
      const bh = r(74);
      const bx = W - r(44) - bw;
      const by = H - v(40) - bh;
      plate("Power box", bx, by, bw, bh, { radius: r(16), tint: 0.6, stroke: fixed(INK), strokeWidth: r(3), shadow: shadow(8, 4, 0.45) });
      add({ kind: "text", name: b ? `${a.label} / ${b.label}` : a.label, text: b ? `{${a.id}} / {${b.id}}` : `{${a.id}}`, x: bx, y: by, w: bw, h: bh, showWhen: notEmpty(a), font: defaultFont({ family: "serif", size: r(44), weight: 800, align: "center", valign: "center", color: fixed(INK), minSize: r(20) }) });
    }
    return list;
  }

  if (style === "duelist") {
    // The whole card is the element color, with a diagonal sheen and a thin dark border.
    plate("Card color", 0, 0, W, H, { radius: r(20), angle: 135, dark: 0.12 });
    add({ kind: "shape", name: "Sheen", x: 0, y: 0, w: W, h: H, fill: fixed("#ffffff"), gradient: { stops: [fixed("#000000")], angle: 135, sharp: false }, opacity: 0.14, radius: r(20) });
    add({ kind: "shape", name: "Border", x: r(4), y: r(4), w: W - r(8), h: H - r(8), stroke: fixed("#2a2520"), strokeWidth: r(6), radius: r(18) });
    const px = r(40);
    const pw = W - 2 * px;
    // Name box with the element emblems at its right.
    const nameY = v(38);
    const nameH = r(84);
    plate("Name box", px, nameY, pw, nameH, { radius: r(4), tint: 0.32, tintColor: "#ffffff", stroke: fixed("#1a1a1a"), strokeWidth: r(4) });
    add({ kind: "shape", name: "Name box inner line", x: px + r(6), y: nameY + r(6), w: pw - r(12), h: nameH - r(12), stroke: fixed("#ffffff"), strokeWidth: r(2), opacity: 0.6, radius: r(2) });
    const emblemW = f.el ? r(140) : 0;
    add({ kind: "text", name: "Name", field: "name", x: px + r(20), y: nameY, w: pw - r(40) - emblemW, h: nameH, font: defaultFont({ size: r(46), weight: 800, valign: "center", color: fixed(INK), letterSpacing: r(0.5), minSize: r(20) }) });
    if (f.el) add({ kind: "elementIcons", name: "Element emblems", field: f.el.id, x: px + pw - r(14) - emblemW, y: nameY + r(11), w: emblemW, h: r(62), font: defaultFont({ align: "end", weight: 800, color: fixed("#ffffff") }), shadow: shadow(4, 2, 0.5) });
    // Cost row under the name, one symbol per point.
    const rowY = nameY + nameH + v(12);
    if (f.cost) add({ kind: "cost", name: f.cost.label, field: f.cost.id, costStyle: "repeat", x: px + r(16), y: rowY, w: pw - r(32), h: r(50), font: defaultFont({ align: "end", weight: 700, color: fixed("#ffffff") }), shadow: shadow(4, 2, 0.5) });
    // Square-ish art in a dark bevel.
    const artY = rowY + v(66);
    const artH = v(500);
    const artW = Math.min(W - r(160), Math.round(artH * 1.12));
    const ax = Math.round((W - artW) / 2);
    add({ kind: "shape", name: "Art bevel", x: ax - r(14), y: artY - r(14), w: artW + r(28), h: artH + r(28), fill: fixed("#3b342b"), gradient: { stops: [fixed("#0f0d0a")], angle: 45, sharp: false }, stroke: fixed("#000000"), strokeWidth: r(2), shadow: shadow(8, 4, 0.4) });
    add({ kind: "image", name: f.art?.label ?? "Picture box", imageField: f.art?.id ?? null, x: ax, y: artY, w: artW, h: artH, fill: fixed("#cfc8b8"), stroke: fixed("#e9e3d2"), strokeWidth: r(2) });
    if (f.rarity) add({ kind: "shape", name: "Rarity mark", rarityIcon: true, shape: "star", x: W - px - r(36), y: artY + artH + r(18), w: r(32), h: r(32), fill: { type: "rarity", fallback: "#9a9a9a" }, stroke: fixed("#1a1a1a"), strokeWidth: r(2), showWhen: notEmpty(f.rarity) });
    // Text box: pale element tint, type line on top, stats under a rule.
    const boxY = artY + artH + v(58);
    const boxBottom = H - v(36);
    plate("Text box", px, boxY, pw, boxBottom - boxY, { radius: r(4), tint: 0.84, stroke: fixed("#2a2520"), strokeWidth: r(4) });
    const tx = px + r(20);
    const tw = pw - r(40);
    let y = boxY + r(12);
    add({ kind: "text", name: "Type line", text: typeLine(true), x: tx, y, w: tw, h: r(36), font: defaultFont({ size: r(26), weight: 800, color: fixed(INK), minSize: r(14) }) });
    y += r(36);
    if (f.kw) {
      add({ kind: "keywords", name: f.kw.label, field: f.kw.id, x: tx, y, w: tw, h: r(32), font: defaultFont({ size: r(24), weight: 700, italic: true, color: fixed(INK), minSize: r(13) }) });
      y += r(34);
    }
    const statsH = f.numbers.length ? r(40) : 0;
    const textBottom = boxBottom - r(10) - (statsH ? statsH + r(10) : 0);
    if (f.text) add({ kind: "text", name: f.text.label, field: f.text.id, x: tx, y, w: tw, h: Math.max(r(40), textBottom - y), font: defaultFont({ family: "serif", size: r(26), color: fixed(INK), lineHeight: 1.15, minSize: r(12) }) });
    if (f.numbers.length) {
      const sy = boxBottom - r(10) - statsH;
      add({ kind: "shape", name: "Stats rule", x: tx, y: sy - r(4), w: tw, h: r(2), fill: fixed(INK), showWhen: notEmpty(f.numbers[0]) });
      add({
        kind: "text",
        name: "Stats",
        text: f.numbers.map((n) => `[${n.label.toUpperCase()} {${n.id}}]`).join("  ·  "),
        x: tx,
        y: sy,
        w: tw,
        h: statsH,
        font: defaultFont({ size: r(28), weight: 800, align: "end", valign: "center", color: fixed(INK), letterSpacing: r(1), minSize: r(14) }),
      });
    }
    return list;
  }

  // Wildlands: neutral outer border with an element keyline, element body.
  add({ kind: "shape", name: "Border", x: 0, y: 0, w: W, h: H, fill: fixed("#ebe6d8"), gradient: { stops: [fixed("#cfc8b4")], angle: 90, sharp: false }, radius: r(34) });
  const bm = r(24);
  plate("Body", bm, bm, W - 2 * bm, H - 2 * bm, { radius: r(18), tint: 0.3, tintColor: "#ffffff", stroke: ELEMENT_COLORS, strokeWidth: r(4) });
  const px = r(48);
  const { health, power } = healthAndPower(f.numbers);
  // Top row: type tab, name, health and element icons.
  add({ kind: "text", name: "Type tab", text: "{type}", x: px, y: v(40), w: r(170), h: r(34), fill: SILVER, gradient: { stops: [SILVER_DARK], angle: 90, sharp: false }, stroke: fixed("#6b7280"), strokeWidth: r(1.5), radius: r(17), padding: r(5), font: defaultFont({ size: r(20), weight: 800, italic: true, valign: "center", color: fixed(INK), uppercase: true, minSize: r(12) }) });
  const iconsW = f.el ? r(180) : 0;
  const hpW = health ? r(176) : 0;
  const nameY = v(74);
  add({ kind: "text", name: "Name", field: "name", x: px, y: nameY, w: W - 2 * px - iconsW - hpW, h: r(70), font: defaultFont({ size: r(46), weight: 800, valign: "center", color: fixed(INK), minSize: r(20) }) });
  if (health) {
    const hx = W - px - iconsW - hpW;
    add({ kind: "text", name: `${health.label} label`, text: health.label.toUpperCase(), x: hx, y: nameY + r(22), w: r(76), h: r(36), showWhen: notEmpty(health), font: defaultFont({ size: r(20), weight: 800, align: "end", valign: "center", color: fixed(INK), minSize: r(10) }) });
    add({ kind: "text", name: health.label, field: health.id, x: hx + r(80), y: nameY, w: hpW - r(88), h: r(70), font: defaultFont({ size: r(54), weight: 900, align: "end", valign: "center", color: fixed(INK), minSize: r(24) }) });
  }
  if (f.el) add({ kind: "elementIcons", name: "Element icons", field: f.el.id, x: W - px - iconsW, y: nameY + r(9), w: iconsW, h: r(52), font: defaultFont({ align: "end", weight: 800, color: fixed("#ffffff") }), shadow: shadow(4, 2, 0.45) });
  // Silver art window, then a small info ribbon.
  const artY = nameY + r(76);
  const artH = v(400);
  const ax = r(58);
  add({ kind: "shape", name: "Art window", x: ax - r(10), y: artY - r(10), w: W - 2 * ax + r(20), h: artH + r(20), fill: SILVER, gradient: { stops: [SILVER_DARK, SILVER], angle: 45, sharp: false }, shadow: shadow(8, 4, 0.35), radius: r(6) });
  add({ kind: "image", name: f.art?.label ?? "Picture box", imageField: f.art?.id ?? null, x: ax, y: artY, w: W - 2 * ax, h: artH, fill: fixed("#e4e0d6") });
  const ribbonY = artY + artH + r(14);
  add({ kind: "text", name: "Info ribbon", text: typeLine(true), x: r(100), y: ribbonY, w: W - r(200), h: r(34), fill: SILVER, gradient: { stops: [SILVER_DARK], angle: 90, sharp: false }, radius: r(4), padding: r(5), font: defaultFont({ size: r(20), weight: 700, italic: true, align: "center", valign: "center", color: fixed(INK), minSize: r(11) }) });
  // Ability area: cost symbols, keywords as the ability name, power on the right.
  let y = ribbonY + r(54);
  const rowH = r(56);
  const costW = f.cost ? r(150) : 0;
  const powerW = power ? r(110) : 0;
  if (f.cost) add({ kind: "cost", name: f.cost.label, field: f.cost.id, costStyle: "repeat", x: px, y: y + r(6), w: costW, h: r(44), font: defaultFont({ align: "start", weight: 700, color: fixed("#ffffff") }), shadow: shadow(3, 2, 0.45) });
  if (f.kw) add({ kind: "keywords", name: f.kw.label, field: f.kw.id, x: px + costW + (costW ? r(14) : 0), y, w: W - 2 * px - costW - powerW - (costW ? r(14) : 0), h: rowH, font: defaultFont({ size: r(36), weight: 800, valign: "center", color: fixed(INK), minSize: r(16) }) });
  if (power) add({ kind: "text", name: power.label, field: power.id, x: W - px - powerW, y, w: powerW, h: rowH, font: defaultFont({ size: r(48), weight: 900, align: "end", valign: "center", color: fixed(INK), minSize: r(20) }) });
  if (f.cost || f.kw || power) y += rowH + r(8);
  const footY = H - v(104);
  if (f.text) add({ kind: "text", name: f.text.label, field: f.text.id, x: px, y, w: W - 2 * px, h: Math.max(r(60), footY - r(10) - y), font: defaultFont({ size: r(29), color: fixed(INK), minSize: r(14) }) });
  // Footer: a rule in the element colors, rarity on the right.
  add({ kind: "shape", name: "Footer rule", x: px, y: footY, w: W - 2 * px, h: r(4), fill: ELEMENT_COLORS, gradient: { stops: [], angle: ACROSS, sharp: false }, radius: r(2) });
  add({ kind: "shape", name: "Footer rule shade", x: px, y: footY, w: W - 2 * px, h: r(4), fill: fixed("#000000"), opacity: 0.35, radius: r(2) });
  if (f.rarity) add({ kind: "shape", name: "Rarity mark", rarityIcon: true, shape: "star", x: W - px - r(36), y: footY + r(18), w: r(36), h: r(36), fill: { type: "rarity", fallback: "#9a9a9a" }, stroke: fixed(INK), strokeWidth: r(1.5), showWhen: notEmpty(f.rarity) });
  return list;
}
