// Bonus codes and Unlock Packs: new ones, odds, a pretend player for the
// studio, and tidying. No React here, so it is easy to test.
import type { GameRules } from "../api/types";
import { DEFAULT_PACK_LOOK } from "../packs/model";
import { newId } from "../progression/goals";
import type { ProgressView, Reward } from "../progression/goalTypes";
import { isOn } from "../shop/dates";
import type { BonusCode, Chance, LiveRules, Redeemed, UnlockPack, Unlocked } from "./types";

/** Same as the core. */
export const MAX_CODES = 500;
export const MAX_UNLOCK_PACKS = 100;
export const MAX_CHANCES = 100;
export const MAX_DRAWS = 10;
export const MAX_WEIGHT = 1000;
/** Longest thing a player can type in. */
export const MAX_TYPED = 64;

/** A code without what makes no difference. */
export const plainCode = (code: string) => code.replace(/[\s_-]/g, "").toUpperCase();

/** Nothing that looks like something else. */
const LETTERS = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/** A code nobody guesses, such as K7QM-2XPD-9HRW. */
export function randomCode(): string {
  const n = crypto.getRandomValues(new Uint8Array(12));
  return Array.from(n, (x, i) => (i && i % 4 === 0 ? "-" : "") + LETTERS[x % LETTERS.length]).join("");
}

export const newCode = (): BonusCode => ({ id: newId(), code: randomCode(), rewards: [] });
export const newUnlockPack = (n: number): UnlockPack => ({ id: newId(), name: n ? `Unlock Pack ${n + 1}` : "Unlock Pack", look: { ...DEFAULT_PACK_LOOK, color: "#b45309", color2: "#be185d", tagline: "Unlock Pack" }, rewards: [], draws: 1, chances: [] });

/** Why the game could not be saved with this code; null when it is fine. */
export function codeProblem(codes: BonusCode[], c: BonusCode): string | null {
  const plain = plainCode(c.code ?? "");
  if (plain.length < 3 || plain.length > 40 || !/^[\p{L}\p{N}]+$/u.test(plain)) return "A code is 3 to 40 letters and digits, with dashes if you like.";
  if (codes.some((x) => x.id !== c.id && plainCode(x.code ?? "") === plain)) return "Another code is the same. Capitals, spaces and dashes make no difference.";
  return null;
}

/**
 * How likely each chance is in one pack, from 0 to 1, for a player who has
 * none of it yet. Drawing by weight without putting back is the same as
 * giving each a random time (exponential, by its weight) and taking the
 * earliest ones, which adds up to one sum for each chance.
 */
export function chanceOdds(chances: Chance[], draws: number): number[] {
  const total = chances.reduce((n, c) => n + c.weight, 0);
  if (draws >= chances.length) return chances.map(() => 1);
  if (draws <= 1) return chances.map((c) => (draws ? c.weight / total : 0));
  const PARTS = 200;
  return chances.map((c, i) => {
    let sum = 0;
    for (let k = 0; k < PARTS; k++) {
      const left = 1 - (k + 0.5) / PARTS;
      // The chances of 0, 1, 2… others being earlier.
      const before = [1, ...Array<number>(draws - 1).fill(0)];
      chances.forEach((o, j) => {
        if (j === i) return;
        const early = 1 - left ** (o.weight / c.weight);
        for (let m = draws - 1; m >= 0; m--) before[m] = before[m] * (1 - early) + (m ? before[m - 1] * early : 0);
      });
      sum += before.reduce((a, b) => a + b, 0);
    }
    return sum / PARTS;
  });
}
export const oddsText = (p: number) => (p >= 0.9995 ? "100%" : p < 0.001 ? "under 0.1%" : `${p < 0.1 ? (p * 100).toFixed(1).replace(/\.0$/, "") : Math.round(p * 100)}%`);

/** What one pack could hold; the real drawing is the core's. */
export function sampleUnlock(p: UnlockPack): Reward[] {
  const out = [...(p.rewards ?? [])];
  const left = [...(p.chances ?? [])];
  for (let n = 0; n < (p.draws ?? 0) && left.length; n++) {
    let at = Math.random() * left.reduce((s, c) => s + c.weight, 0);
    const i = left.findIndex((c) => (at -= c.weight) < 0);
    out.push(left.splice(i < 0 ? left.length - 1 : i, 1)[0].reward);
  }
  return out;
}

/** The packs a player can open now, in the game's order. */
export const waitingPacks = (rules: GameRules, progress: ProgressView | null | undefined): { pack: UnlockPack; count: number }[] =>
  (rules.live?.unlockPacks ?? []).flatMap((pack) => {
    const count = progress?.unlocks?.[pack.id] ?? 0;
    return count > 0 ? [{ pack, count }] : [];
  });

const withPacks = (progress: ProgressView, rewards: Reward[]): ProgressView => {
  const unlocks = { ...progress.unlocks };
  for (const r of rewards) if (r.type === "unlockPack") unlocks[r.packId] = (unlocks[r.packId] ?? 0) + r.count;
  return { ...progress, unlocks };
};
/** The studio's preview answers codes and opens packs without a player. */
export function pretendRedeem(rules: GameRules, progress: ProgressView, typed: string): Redeemed {
  const plain = plainCode(typed);
  const c = plain && rules.live?.codes?.find((x) => !x.off && plainCode(x.code ?? "") === plain);
  if (!c) throw new Error("that code does not work here; check the spelling");
  if (!isOn(c.dates)) throw new Error("this code does not work today");
  const rewards = c.rewards ?? [];
  return { message: c.message ?? "", rewards, progress: withPacks(progress, rewards) };
}
export function pretendOpen(rules: GameRules, progress: ProgressView, packId: string): Unlocked {
  const pack = rules.live?.unlockPacks?.find((p) => p.id === packId);
  if (!pack) throw new Error("this game does not have that pack");
  return { packId, rewards: sampleUnlock(pack), progress: { ...progress, unlocks: { ...progress.unlocks, [packId]: Math.max(0, (progress.unlocks?.[packId] ?? 0) - 1) } } };
}

export function tidyUnlocks(l: LiveRules): Pick<LiveRules, "codes" | "unlockPacks"> {
  return {
    codes: l.codes?.map((c) => {
      const { code, message, dates, off, rewards, ...rest } = c;
      const text = message?.trim();
      return {
        ...rest,
        ...(code ? { code: code.trim() } : {}),
        ...(text ? { message: text } : {}),
        ...(dates && Object.keys(dates).length ? { dates } : {}),
        ...(off ? { off } : {}),
        ...(rewards?.length ? { rewards } : {}),
      };
    }),
    unlockPacks: l.unlockPacks?.map((p) => {
      const { description, rewards, chances, draws, ...rest } = p;
      const text = description?.trim();
      return {
        ...rest,
        name: p.name.trim(),
        ...(text ? { description: text } : {}),
        ...(rewards?.length ? { rewards } : {}),
        ...(draws ? { draws } : {}),
        ...(chances?.length ? { chances } : {}),
      };
    }),
  };
}
