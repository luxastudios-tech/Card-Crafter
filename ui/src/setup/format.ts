// Helpers shared by the game setup screens and the card list.
import type { FieldDef, FieldKind, SetupSnapshot } from "../api/types";

export const FIELD_KIND_LABELS: Record<FieldKind, string> = {
  text: "Text",
  longText: "Long text",
  number: "Number",
  boolean: "Yes / No",
  choice: "Choice",
  tags: "Tags",
  image: "Image",
  element: "Element",
  keywords: "Keywords",
  rarity: "Rarity",
  cost: "Cost",
  requirements: "Summoning requirements",
  elementCost: "Element cost",
  abilities: "Abilities",
};

/** Field kinds the card type editor offers. Abilities have no editor yet
 * (they arrive with the visual effect editor), so they are not offered. */
export const SELECTABLE_FIELD_KINDS = (Object.keys(FIELD_KIND_LABELS) as FieldKind[]).filter((k) => k !== "abilities");

/** Lowercase key from a label: "Attack Bonus" -> "attack_bonus". */
export function slugify(label: string, fallback = "item"): string {
  let s = label
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "");
  if (!/^[a-z]/.test(s)) s = `${fallback}_${s}`.replace(/_+$/, "");
  return s.slice(0, 40);
}

export function nameOf(list: { id: string; name: string }[], id: unknown): string {
  return list.find((i) => i.id === id)?.name ?? "(missing)";
}

/** Human-readable value of a card field. */
export function formatFieldValue(field: FieldDef, value: unknown, snap: SetupSnapshot): string {
  if (value === undefined || value === null || value === "") return "";
  const many = (v: unknown) => (Array.isArray(v) ? v : [v]);
  switch (field.kind) {
    case "boolean":
      return value ? "Yes" : "No";
    case "element":
      return many(value).map((v) => nameOf(snap.elements, v)).join(", ");
    case "keywords":
      return many(value)
        .map((v) => {
          if (v && typeof v === "object" && "id" in v) {
            const entry = v as { id: unknown; values?: Record<string, unknown> };
            const vals = Object.values(entry.values ?? {}).map(String);
            return [nameOf(snap.keywords, entry.id), ...vals].join(" ");
          }
          return nameOf(snap.keywords, v);
        })
        .join(", ");
    case "abilities": {
      const n = Array.isArray(value) ? value.length : 0;
      return n === 1 ? "1 ability" : `${n} abilities`;
    }
    case "requirements":
      return many(value).map((v) => nameOf(snap.requirements, v)).join(", ");
    case "rarity":
      return nameOf(snap.rarities, value);
    case "cost":
      return Object.entries(value as Record<string, number>)
        .map(([rid, n]) => `${n} ${nameOf(snap.resources, rid)}`)
        .join(", ");
    case "elementCost":
      return Object.entries(value as Record<string, number>)
        .map(([eid, n]) => `${n} ${eid === "any" ? "Any" : nameOf(snap.elements, eid)}`)
        .join(", ");
    case "tags":
    case "choice":
      return many(value).join(", ");
    case "image":
      return "Image";
    default:
      return String(value);
  }
}
