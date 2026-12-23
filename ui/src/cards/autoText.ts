// Rules text that is written from a card's abilities and follows them. A
// card asks for it with the reserved value `$autoText`, which names the text
// field to fill (`setup::auto_text` in the core). The words are stored in
// that field, so everything that shows a card reads them like typed text.
import { api, call, cardsChanged } from "../api/client";
import { CARD_AUTO_TEXT_KEY, CARD_BACK_KEY, type Ability, type AutoText, type Card, type CardBackSide, type CardTypeData, type FieldDef, type SetupItem } from "../api/types";
import { describeAbility, type DescribeContext } from "../effects/describe";
import { backTypeId } from "../render/back";
import { formatFieldValue } from "../setup/format";

type Values = Record<string, unknown>;
type Type = SetupItem<CardTypeData> | undefined;

export const autoTextOf = (values: Values | undefined): AutoText | undefined => {
  const a = values?.[CARD_AUTO_TEXT_KEY] as AutoText | undefined;
  return a && typeof a.field === "string" ? a : undefined;
};

/** A keyword in braces would be given to the card, so it is only shown. */
const shown = (text: string) => text.replace(/\{([^{}\n]+)\}/g, "**$1**").trim();

/** The text for a card of this type. */
export function writeText(values: Values, type: Type, a: AutoText, ctx: DescribeContext): string {
  const fields = type?.data.fields ?? [];
  const lines: string[] = [];
  if (a.keywords) {
    const names = fields.filter((f) => f.kind === "keywords").map((f) => formatFieldValue(f, values[f.id], ctx.snap)).filter(Boolean);
    if (names.length) lines.push(`**${names.join(", ")}**`);
  }
  for (const f of fields) {
    if (f.kind !== "abilities" || !Array.isArray(values[f.id])) continue;
    for (const x of values[f.id] as Ability[]) lines.push(shown(x.text?.trim() || describeAbility(x, ctx)));
  }
  const max = Math.min(fields.find((f) => f.id === a.field)?.maxLength ?? 5000, 5000);
  const text = lines.filter(Boolean).join("\n");
  return [...text].length > max ? `${[...text].slice(0, max - 1).join("")}…` : text;
}

const canFill = (f: FieldDef | undefined) => f?.kind === "longText";

/** The values with their text written, when they ask for it. */
export function fillText(values: Values, type: Type, ctx: DescribeContext): Values {
  const a = autoTextOf(values);
  if (!a || !canFill(type?.data.fields.find((f) => f.id === a.field))) return values;
  const text = writeText(values, type, a, ctx);
  if ((values[a.field] ?? "") === text) return values;
  const next = { ...values, [a.field]: text };
  if (!text) delete next[a.field];
  return next;
}

export interface NewText {
  id: string;
  back?: boolean;
  field: string;
  text: string;
}

/** The same for a card's values with its other side in them. */
export function fillBothSides(values: Values, typeId: string, ctx: DescribeContext): Values {
  const typeOf = (id: string) => ctx.snap.cardTypes.find((t) => t.id === id);
  const front = fillText(values, typeOf(typeId), ctx);
  const back = values[CARD_BACK_KEY] as CardBackSide | undefined;
  if (back?.mode !== "face" || !back.values) return front;
  const filled = fillText(back.values, typeOf(backTypeId(back, typeId)), ctx);
  return filled === back.values ? front : { ...front, [CARD_BACK_KEY]: { ...back, values: filled } };
}

/** The texts of these cards that are out of date. */
export function outdatedTexts(cards: Card[], ctx: DescribeContext): NewText[] {
  const out: NewText[] = [];
  const side = (id: string, back: boolean, values: Values, typeId: string) => {
    const a = autoTextOf(values);
    const next = a && fillText(values, ctx.snap.cardTypes.find((t) => t.id === typeId), ctx);
    if (a && next && next !== values) out.push({ id, back, field: a.field, text: String(next[a.field] ?? "") });
  };
  for (const c of cards) {
    side(c.id, false, c.values, c.cardTypeId);
    const b = c.values[CARD_BACK_KEY] as CardBackSide | undefined;
    // Only an other side has abilities of its own.
    if (b?.values && b.mode === "face") side(c.id, true, b.values, backTypeId(b, c.cardTypeId));
  }
  return out;
}

/** Bring every text that follows its card's abilities up to date. */
export async function refreshTexts(): Promise<number> {
  const cards = await call<Card[] | undefined>("auto_text_cards");
  if (!cards?.length) return 0;
  const [snap, library, all] = await Promise.all([api.getSetup(), api.effectLibrary(), api.listCards({})]);
  const texts = outdatedTexts(cards, { snap, library: library ?? [], cardNames: Object.fromEntries(all.map((c) => [c.id, c.name])) });
  if (!texts.length) return 0;
  const n = await call<number>("save_auto_texts", { texts });
  if (n > 0) cardsChanged();
  return n;
}
