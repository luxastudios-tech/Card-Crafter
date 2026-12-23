// Plain-language text for dice, random tables, "repeat", "later" and
// "remember" steps.
import type { LaterMoment, Step } from "../api/types";
import { conditionText, elementName, phaseName, refText, typeName, valueText, whose, type DescribeContext } from "./describe";
import { moveText } from "./board";
import { stateStepText } from "./states";
import { keyWords } from "./stepKinds";

type More = Extract<Step, { do: "rollDice" | "randomTable" | "repeat" | "later" | "remember" | "setState" | "moveOnBoard" }>;

const NTH = ["next", "second", "third", "fourth", "fifth"];

/** "at the start of your next turn". */
export function laterText(w: LaterMoment, ctx: DescribeContext): string {
  const nth = NTH[w.skip ?? 0] ?? `${(w.skip ?? 0) + 1}th`;
  const whoseTurn = !w.whose || w.whose === "any" ? `the ${nth}` : `${whose(w.whose)} ${nth}`;
  const times = (w.times ?? 1) > 1 ? ` (${w.times} times)` : "";
  if (w.event === "turnStarts") return `at the start of ${whoseTurn} turn${times}`;
  if (w.event === "turnEnds") {
    const any = !w.whose || w.whose === "any";
    if (any && !w.skip) return `at the end of this turn${times}`;
    return `the ${nth} time ${any ? "a" : whose(w.whose)} turn ends${times}`;
  }
  return `at the start of ${whoseTurn} ${phaseName(ctx.snap, w.phase ?? "")} phase${times}`;
}

function list(names: string[]): string {
  return names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}`;
}

export function moreStepText(s: More, ctx: DescribeContext, refs: Record<string, string>, steps: (s: Step[]) => string): string {
  switch (s.do) {
    case "rollDice": {
      const n = valueText(s.count ?? 1, ctx, refs);
      const sides = valueText(s.sides ?? 6, ctx, refs);
      const keep = s.keep === "highest" ? ", keeping the highest" : s.keep === "lowest" ? ", keeping the lowest" : "";
      const plus = s.plus === undefined || s.plus === 0 ? "" : typeof s.plus === "number" && s.plus < 0 ? ` and subtract ${-s.plus}` : ` and add ${valueText(s.plus, ctx, refs)}`;
      return `roll ${n === "1" ? `a ${sides}-sided die` : `${n} ${sides}-sided dice`}${keep}${plus}`;
    }
    case "randomTable": {
      const total = s.rows.reduce((n, r) => n + (r.weight ?? 1), 0) || 1;
      const rows = s.rows.map((r) => `"${r.label}" (${Math.round(((r.weight ?? 1) / total) * 100)}%): ${steps(r.steps)}`);
      return `one of these happens at random: ${rows.join("; or ")}`;
    }
    case "repeat": {
      const each = steps(s.steps);
      if (s.until) return `${s.checkFirst ? "unless" : "repeat this until"} ${conditionText(s.until, ctx, refs)}${s.checkFirst ? ", repeat this until it is so" : ""}: ${each}`;
      if (s.ask) return `do this, then again as often as you want (at most ${s.max ?? 20} times): ${each}`;
      if (typeof (s.times ?? 1) !== "number") return `do this as many times as ${valueText(s.times, ctx, refs)}: ${each}`;
      return `do this ${s.times === 1 ? "once" : `${s.times ?? 1} times`}: ${each}`;
    }
    case "later":
      return `${laterText(s.when, ctx)}, ${steps(s.steps)}`;
    case "setState":
      return stateStepText(s, ctx.snap, (v) => valueText(v, ctx, refs));
    case "moveOnBoard":
      return moveText(s, ctx.snap, refText(s.target, ctx, refs), (v) => valueText(v, ctx, refs));
    case "remember": {
      const as = ` as this card's ${keyWords(s.key)}`;
      const w = s.what;
      if (w.kind === "nothing") return `forget this card's ${keyWords(s.key)}`;
      if (w.kind === "targets") return `remember ${refText(w.of, ctx, refs)}${as}`;
      if (w.kind === "value") return `remember ${valueText(w.value, ctx, refs)}${as}`;
      const who = w.chooser === "opponent" ? "your opponent chooses" : w.chooser === "random" ? "pick at random" : "choose";
      if (w.kind === "number") return `${who} a number from ${w.min} to ${w.max}${as}`;
      const names = (w.options ?? []).map((id) => (w.kind === "element" ? elementName(ctx.snap, id) : typeName(ctx.snap, id)));
      return `${who} ${names.length ? list(names) : w.kind === "element" ? "an element" : "a card type"}${as}`;
    }
  }
}
