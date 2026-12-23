// Walking an ability's steps, and the names its steps make: decisions,
// numbers ("results") and what the card remembers.
import type { Ability, Step } from "../api/types";

/** The lists of steps inside a step, in order. */
export function innerSteps(s: Step): Step[][] {
  switch (s.do) {
    case "effect":
    case "rollDice":
    case "remember":
    case "setState":
    case "moveOnBoard":
      return [];
    case "if":
      return [s.then, s.else ?? []];
    case "may":
      return [s.steps, s.else ?? []];
    case "coinFlip":
      return [s.heads, s.tails];
    case "forEach":
    case "repeat":
    case "later":
      return [s.steps];
    case "bid":
      return [s.then, s.else ?? []];
    case "chooseOne":
    case "vote":
      return s.options.map((o) => o.steps);
    case "secretPick":
      return [...(s.pick.kind === "option" ? s.pick.options.map((o) => o.steps) : []), s.each ?? [], s.then ?? []];
    case "randomTable":
      return s.rows.map((r) => r.steps);
  }
}

/** Every step, including the ones inside others, in order. */
export function allSteps(steps: Step[]): Step[] {
  return steps.flatMap((s) => [s, ...innerSteps(s).flatMap(allSteps)]);
}

const unique = (list: string[]) => [...new Set(list.filter(Boolean))];

/** Every decision key in a list of steps. */
export function decisionKeys(steps: Step[]): string[] {
  return allSteps(steps).flatMap((s) => (s.do === "may" || s.do === "chooseOne" || s.do === "bid" || s.do === "vote" || s.do === "secretPick" ? [s.key] : []));
}

/** Names of the numbers the steps make: dice, tables, counted repeats, bids, votes and secret picks. */
export function resultKeys(steps: Step[]): string[] {
  return unique(allSteps(steps).flatMap((s) => (s.do === "rollDice" || s.do === "randomTable" || s.do === "repeat" || s.do === "bid" || s.do === "vote" || s.do === "secretPick" ? [s.key ?? ""] : [])));
}

/** Names of what the abilities make their card remember. */
export function memoryKeys(abilities: Ability[]): string[] {
  return unique(abilities.flatMap((a) => allSteps(a.steps)).flatMap((s) => (s.do === "remember" && s.what.kind !== "nothing" ? [s.key] : [])));
}

/** A name as people type it, turned into one the engine accepts. */
export const toKey = (s: string) => s.toLowerCase().replace(/[^a-z0-9_]/g, "_").slice(0, 40);
export const keyWords = (key: string) => key.replace(/_/g, " ");
