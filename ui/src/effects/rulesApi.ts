// Calls for shared abilities and the other rules tools.
import { invoke } from "@tauri-apps/api/core";
import { cardsChanged } from "../api/client";
import type { Ability } from "../api/types";

export interface SharedUse {
  kind: "card" | "cardType" | "keyword";
  id: string;
  name: string;
}
export interface SharedChange {
  id: string;
  changed: SharedUse[];
}

const changing = async <T,>(p: Promise<T>): Promise<T> => {
  const r = await p;
  cardsChanged();
  return r;
};

export const rulesApi = {
  saveSharedAbility: (ability: Ability) => changing(invoke<SharedChange>("save_shared_ability", { ability })),
  deleteSharedAbility: (id: string) => changing(invoke<SharedChange>("delete_shared_ability", { id })),
  sharedAbilityUses: () => invoke<Record<string, SharedUse[]>>("shared_ability_uses"),
};
