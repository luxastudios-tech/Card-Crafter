// Words, defaults and tidying for runs. No React here, so it is easy to test.
import type { SetupSnapshot } from "../api/types";
import type { Handicap } from "../opponents/model";
import { newId } from "../progression/goals";
import type { Foe, Run, Upgrade } from "./types";

export const MAX_FIGHTS = 50;

export function newRun(n: number, snap: SetupSnapshot): Run {
  // Health carries over from the start when the game has something like it.
  const health = snap.resources.find((r) => /health|life|hit points|\bhp\b/i.test(r.name));
  return { id: newId(), name: `Run ${n}`, fights: 8, cardOffers: 3, upgradeOffers: 1, minCards: 10, ...(health ? { carry: { resource: health.id, afterWin: 0, restEvery: 3, rest: 50 } } : {}) };
}
export const newUpgrade = (n: number): Upgrade => ({ id: newId(), name: `Upgrade ${n}` });

export const comesIn = (f: Foe, fight: number) => fight >= (f.from ?? 1) && fight <= (f.to ?? MAX_FIGHTS);

/** Who can turn up in a fight: a boss before anyone else, as the core draws them. */
export function foesOf(run: Run, fight: number): Foe[] {
  const here = (run.foes ?? []).filter((f) => comesIn(f, fight));
  const bosses = here.filter((f) => f.boss);
  return bosses.length ? bosses : here;
}

export function foeName(f: Foe, names: { opponents: Map<string, string>; decks: Map<string, string> }): string {
  return f.name?.trim() || names.opponents.get(f.opponent ?? "") || names.decks.get(f.deck) || "Nobody yet";
}

/** What keeps players from finishing a run, in plain words. */
export function runProblems(run: Run, decks: Set<string>): string[] {
  const out: string[] = [];
  if (!run.starters?.length) out.push("Choose at least one deck to start with.");
  else if (run.starters.some((d) => !decks.has(d))) out.push("A deck to start with is gone.");
  const foes = run.foes ?? [];
  if (foes.some((f) => !f.deck)) out.push("An opponent has no deck.");
  else if (foes.some((f) => !decks.has(f.deck))) out.push("The deck of an opponent is gone.");
  const empty = Array.from({ length: run.fights }, (_, i) => i + 1).filter((n) => !foesOf(run, n).length);
  if (empty.length) out.push(empty.length === run.fights ? "Add someone to fight." : `Nobody turns up in fight ${empty.join(", ")}.`);
  return out;
}

/** What an upgrade's numbers do: "+5 Health, 1 extra card each turn". */
export function bonusText(b: Handicap | undefined, snap: SetupSnapshot): string {
  if (!b) return "";
  const res = (id: string) => snap.resources.find((r) => r.id === id)?.name ?? "?";
  const pool = (id: string) => `${snap.elements.find((e) => e.id === id)?.name ?? "?"} in the pool`;
  const part = (m: Record<string, number> | undefined, name: (id: string) => string, when: string) =>
    Object.entries(m ?? {})
      .filter(([, n]) => n)
      .map(([id, n]) => `${n > 0 ? "+" : "−"}${Math.abs(n)} ${name(id)}${when}`);
  const cards = (n: number | undefined, when: string) => (n ? [`${n} extra ${n === 1 ? "card" : "cards"}${when}`] : []);
  return [...part(b.start, res, " at the start"), ...part(b.perTurn, res, " each turn"), ...part(b.startPools, pool, " at the start"), ...part(b.perTurnPools, pool, " each turn"), ...cards(b.startCards, " at the start"), ...cards(b.cardsPerTurn, " each turn")].join(", ");
}

/** The upgrade in words: the creator's own, else its numbers and its card. */
export function upgradeText(u: Upgrade, snap: SetupSnapshot, cardName: (id: string) => string | undefined): string {
  return u.text?.trim() || [bonusText(u.bonus, snap), u.cardId ? `${cardName(u.cardId) ?? "A missing card"} helps you all match long` : ""].filter(Boolean).join(". ");
}

const cut = <T extends object>(x: T, keep: (k: string, v: unknown) => boolean): T => Object.fromEntries(Object.entries(x).filter(([k, v]) => keep(k, v))) as T;

function tidyBonus(b: Handicap | undefined): Handicap | undefined {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(b ?? {})) {
    if (typeof v === "number") {
      if (v) out[k] = v;
    } else {
      const m = cut((v ?? {}) as object, (_, n) => !!n);
      if (Object.keys(m).length) out[k] = m;
    }
  }
  return Object.keys(out).length ? (out as Handicap) : undefined;
}

export function tidyRun(r: Run): Run {
  const some = (_: string, v: unknown) => v !== undefined && v !== null && v !== "" && v !== false && !(Array.isArray(v) && !v.length);
  const odds = (k: string, v: unknown) => some(k, v) && !((k === "weight" || k === "limit") && v === 1);
  const out = cut<Run>(
    {
      ...r,
      name: r.name.trim(),
      foes: r.foes?.map((f) => ({ ...cut({ ...f, name: f.name?.trim() }, some), deck: f.deck })),
      cards: r.cards?.map((c) => cut(c, odds)),
      upgrades: r.upgrades?.map((u) => cut({ ...u, name: u.name.trim(), bonus: tidyBonus(u.bonus) }, odds)),
      prizes: r.prizes?.filter((p) => p.rewards.length).map((p) => ({ ...p, wins: Math.max(1, Math.min(r.fights, p.wins)) })),
    },
    some,
  );
  if (r.canRemove === false) out.canRemove = false;
  else delete out.canRemove;
  return out;
}

/** "3 of 8 won" and the like, for the list of runs. */
export const bestText = (run: Run, best: number | undefined) => (best === undefined ? "Not tried yet" : best >= run.fights ? "Finished" : `Best: ${best} of ${run.fights} won`);
