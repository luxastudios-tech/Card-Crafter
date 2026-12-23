// Which column of a spreadsheet is which part of a card: the choices, and a
// first guess from the headings. Pure.
import type { SetupSnapshot } from "../api/types";
import type { SheetPreview } from "./api";

export interface Target {
  value: string;
  label: string;
}

/** What a column can be. With one card type chosen, only its fields. */
export function targetsFor(snap: SetupSnapshot, cardTypeId: string | null, byColumn: boolean): Target[] {
  const out: Target[] = [
    { value: "name", label: "Card name" },
    { value: "type", label: "Card type" },
  ];
  const types = byColumn || !cardTypeId ? snap.cardTypes : snap.cardTypes.filter((t) => t.id === cardTypeId);
  const seen = new Map<string, string>();
  for (const t of types) {
    for (const f of t.data.fields) {
      if (!seen.has(f.id)) seen.set(f.id, f.label);
    }
  }
  const labels = [...seen.values()];
  for (const [id, label] of seen) {
    const twice = labels.filter((l) => l === label).length > 1;
    out.push({ value: `field:${id}`, label: twice ? `${label} (${id})` : label });
  }
  out.push({ value: "id", label: "Homebrew card id" });
  return out;
}

const plain = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
/** Other words people use at the top of a column. */
const WORDS: Record<string, string[]> = {
  name: ["name", "cardname", "title", "cardtitle", "card"],
  type: ["type", "cardtype", "kind"],
  id: ["id", "cardid"],
};
const FIELD_WORDS: string[][] = [
  ["attack", "atk", "power", "strength", "damage"],
  ["health", "hp", "toughness", "life", "hitpoints"],
  ["defense", "defence", "def", "armor", "armour"],
  ["cost", "manacost", "mana", "price"],
  ["text", "rulestext", "rules", "description", "effect", "cardtext", "ability"],
  ["element", "color", "colour", "faction", "affinity"],
  ["keywords", "keyword"],
  ["rarity"],
  ["artwork", "art", "image", "picture"],
  ["flavor", "flavour", "flavortext", "flavourtext", "quote"],
  ["set", "cardset", "expansion"],
];

/** A target for each column (null: leave it out), each used once. */
export function guessTargets(headers: string[], targets: Target[]): (string | null)[] {
  const out: (string | null)[] = headers.map(() => null);
  const used = new Set<string>();
  const give = (match: (head: string, t: Target) => boolean) =>
    headers.forEach((h, i) => {
      const head = plain(h);
      if (out[i] || !head) return;
      const t = targets.find((x) => !used.has(x.value) && match(head, x));
      if (t) {
        out[i] = t.value;
        used.add(t.value);
      }
    });
  const names = (t: Target) => [plain(t.label), plain(t.value.replace(/^field:/, ""))];
  // The game's own words first, then the usual ones.
  give((head, t) => names(t).includes(head));
  give((head, t) => !!WORDS[t.value]?.includes(head));
  give((head, t) => t.value.startsWith("field:") && FIELD_WORDS.some((w) => w.includes(head) && names(t).some((n) => w.includes(n))));
  return out;
}

/** A CSV that Homebrew wrote, which is read without asking about columns. */
export const isHomebrewCsv = (s: SheetPreview) => s.sheets.length === 1 && s.sheets[0] === "" && s.headerRow === 1 && s.headers.slice(0, 3).join() === "id,name,type";
