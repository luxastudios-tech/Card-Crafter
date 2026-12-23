// Matching for quick open. Pure.
export interface Entry {
  id: string;
  label: string;
  /** What it is, shown beside the name ("Deck", "Unit"). */
  kind: string;
  /** Address of the screen that opens it. */
  to: string;
}

const fold = (s: string) => s.normalize("NFKD").replace(/[\u0300-\u036f]/g, "").toLowerCase();

/** How well a name matches the typed text; null when it does not. Lower is better. */
export function score(label: string, kind: string, text: string): number | null {
  const l = fold(label);
  const t = fold(text).trim();
  if (!t) return 0;
  if (l === t) return 0;
  if (l.startsWith(t)) return 1;
  const words = t.split(/\s+/);
  const starts = l.split(/[^\p{L}\p{N}]+/u);
  if (words.every((w) => starts.some((s) => s.startsWith(w)))) return 2;
  if (l.includes(t)) return 3;
  // Words may also name the kind of thing: "fire deck".
  const all = `${l} ${fold(kind)}`;
  if (words.every((w) => all.includes(w))) return 4;
  // First letters: "es" finds "Ember Scout".
  if (words.length === 1 && t.length > 1 && starts.map((s) => s[0] ?? "").join("").startsWith(t)) return 5;
  return null;
}

/** The best matches, in order; with nothing typed, the first entries as they are. */
export function bestMatches(entries: Entry[], text: string, max: number): Entry[] {
  if (!text.trim()) return entries.slice(0, max);
  return entries
    .map((e, i) => ({ e, i, s: score(e.label, e.kind, text) }))
    .filter((x): x is { e: Entry; i: number; s: number } => x.s !== null)
    .sort((a, b) => a.s - b.s || a.e.label.length - b.e.label.length || a.i - b.i)
    .slice(0, max)
    .map((x) => x.e);
}
