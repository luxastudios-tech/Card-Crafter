// What differs between two states of a card, in words. Used by the card's
// history (and anything else that compares cards).
import { CARD_AUTO_TEXT_KEY, CARD_BACK_KEY, CARD_KEPT_OUT_KEY, CARD_LEADER_KEY, CARD_LIVING_KEY, CARD_VERSIONS_KEY, CARD_VISUALS_KEY, type Card, type FieldDef, type SetupSnapshot } from "../api/types";
import { cardType } from "../render/resolve";
import { versionsOf } from "../render/versions";
import { formatFieldValue } from "../setup/format";

export interface CardDifference {
  label: string;
  /** What it was; empty when it had none. */
  from: string;
  to: string;
}

const same = (a: unknown, b: unknown) => JSON.stringify(sorted(a ?? null)) === JSON.stringify(sorted(b ?? null));
/** Keys in one order, so two equal values always read the same. */
function sorted(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(sorted);
  if (v && typeof v === "object") return Object.fromEntries(Object.entries(v).sort(([a], [b]) => a.localeCompare(b)).map(([k, x]) => [k, sorted(x)]));
  return v;
}

const empty = (v: unknown) => v === undefined || v === null || v === "" || (Array.isArray(v) && v.length === 0) || (typeof v === "object" && Object.keys(v!).length === 0);

function text(f: FieldDef, v: unknown, snap: SetupSnapshot, images: (id: string) => string | undefined): string {
  if (empty(v)) return "";
  if (f.kind === "image") return images(String(v)) ?? "A picture that is gone";
  if (f.kind === "abilities" && Array.isArray(v)) return v.map((a, i) => (a as { name?: string })?.name || `Ability ${i + 1}`).join(", ");
  return formatFieldValue(f, v, snap);
}

/** Differences going from `a` to `b`, in the order the card shows its fields. */
export function cardDifferences(a: Card, b: Card, snap: SetupSnapshot, imageName: (id: string) => string | undefined = () => undefined): CardDifference[] {
  const out: CardDifference[] = [];
  const add = (label: string, from: string, to: string) => out.push({ label, from, to: from === to && from !== "" ? `${to} (changed inside)` : to });
  if (a.name !== b.name) add("Name", a.name, b.name);
  const ta = cardType(snap, a.cardTypeId);
  const tb = cardType(snap, b.cardTypeId);
  if (a.cardTypeId !== b.cardTypeId) add("Card type", ta?.name ?? "A deleted type", tb?.name ?? "A deleted type");
  const fields = [...(tb?.data.fields ?? []), ...(ta?.data.fields ?? []).filter((f) => !tb?.data.fields.some((x) => x.id === f.id))];
  for (const f of fields) {
    const from = a.values[f.id];
    const to = b.values[f.id];
    if (same(from, to) || (empty(from) && empty(to))) continue;
    add(f.label, text(f, from, snap, imageName), text(f, to, snap, imageName));
  }
  const template = (c: Card) => (c.templateId ? (snap.templates.find((t) => t.id === c.templateId)?.name ?? "A deleted template") : "The card type's");
  if ((a.templateId ?? null) !== (b.templateId ?? null)) add("Template", template(a), template(b));
  else if ((a.templateVersion ?? null) !== (b.templateVersion ?? null)) add("Template version", String(a.templateVersion ?? "newest"), String(b.templateVersion ?? "newest"));
  if (!same(a.layout ?? {}, b.layout ?? {})) add("Adjustments to the look", empty(a.layout) ? "" : "Some", empty(b.layout) ? "" : "Some");
  const part = (key: string, label: string, name: (v: unknown) => string) => {
    if (!same(a.values[key], b.values[key])) add(label, name(a.values[key]), name(b.values[key]));
  };
  part(CARD_BACK_KEY, "Back side", (v) => (empty(v) || (v as { enabled?: boolean }).enabled === false ? "" : (v as { name?: string }).name || "Yes"));
  part(CARD_VERSIONS_KEY, "Versions", (v) => versionsOf({ [CARD_VERSIONS_KEY]: v }).map((x) => x.name).join(", "));
  part(CARD_LEADER_KEY, `${snap.rules.deck.leader?.label.trim() || "Leader"} stats`, (v) => (empty(v) ? "" : "Set"));
  part(CARD_AUTO_TEXT_KEY, "Text written from the abilities", (v) => (empty(v) ? "" : "On"));
  part(CARD_LIVING_KEY, "Living artwork", (v) => (empty(v) ? "" : "Set"));
  part(CARD_KEPT_OUT_KEY, "Kept out of decks", (v) => (v ? "Yes" : ""));
  part(CARD_VISUALS_KEY, "Visual effects", (v) => (empty(v) ? "" : "Set"));
  if (!same(a.parked ?? {}, b.parked ?? {})) add("Values kept aside", String(Object.keys(a.parked ?? {}).length || ""), String(Object.keys(b.parked ?? {}).length || ""));
  return out;
}
