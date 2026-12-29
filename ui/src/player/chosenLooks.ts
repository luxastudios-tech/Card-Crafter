// What a copy of a player's deck wears.
import type { Prints } from "../api/types";
import type { PlayerDeck } from "./api";

/** The looks to give a copy of a deck: the player's choices, or a premade deck's own. The rest stay picked by themselves. */
export const chosenOnly = (d: PlayerDeck | undefined): { prints?: Prints } => {
  const list = Object.entries(d?.prints ?? {}).filter(([id]) => d!.premade || d!.chosenPrints?.includes(id));
  return list.length ? { prints: Object.fromEntries(list) } : {};
};
