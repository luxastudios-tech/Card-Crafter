// Calls for shared abilities and the other rules tools.
import { invoke } from "@tauri-apps/api/core";
import { cardsChanged, gameChanged } from "../api/client";
import type { Ability, EffectSource, MatchView } from "../api/types";

export interface SharedUse {
  kind: "card" | "cardType" | "keyword";
  id: string;
  name: string;
}
export interface SharedChange {
  id: string;
  changed: SharedUse[];
}

/** `effect.json`. Kept whole, so settings this version does not know survive a save. */
export interface EffectDetails {
  id: string;
  name: string;
  description?: string;
  version: string;
  author?: string | null;
  entry: string;
  kind?: "action" | "condition" | "payment";
  parameters?: EffectSetting[];
  targeting?: { kind: string; count?: { min: number; max: number } } | null;
  permissions?: string[];
  [k: string]: unknown;
}
export interface EffectSetting {
  key: string;
  type: "integer" | "number" | "string" | "boolean" | "choice";
  label?: string;
  description?: string;
  required?: boolean;
  default?: unknown;
  min?: number;
  max?: number;
  choices?: string[];
}
export interface ScriptProblem {
  message: string;
  line?: number;
}
export interface EffectDraft {
  folder: string;
  place: EffectSource;
  manifest: EffectDetails;
  code: string;
  stamp: string;
  mine: boolean;
  earlier: { id: string; version: string; savedAt: string }[];
  problems: ScriptProblem[];
}
export interface EffectStarter {
  id: string;
  manifest: EffectDetails;
  code: string;
}
export interface SaveEffect {
  folder?: string;
  inProject?: boolean;
  manifest: EffectDetails;
  code: string;
  stamp?: string;
  takeOver?: boolean;
  unfinished?: boolean;
}
export type TryTarget = "none" | "you" | "opponent" | "yourCard" | "theirCard" | "yourCards" | "theirCards";
export interface TryScript {
  params: Record<string, unknown>;
  target: TryTarget;
  seed: number;
  times: number;
}
export interface ScriptTrial {
  before: MatchView;
  after: MatchView;
  error?: ScriptProblem;
  logs: string[];
  requests: { effect: string; params: Record<string, unknown>; targets: string[] }[];
  happened: string[];
  allowed?: boolean;
  reason?: string;
  instructions: number;
  instructionLimit: number;
}

/** Something the ability checker thinks is a mistake (`engine::advice` in the core). */
export interface Finding {
  kind: "never" | "noTarget" | "loop" | "text";
  place: { kind: "card" | "cardType" | "keyword" | "state"; id: string; name: string; back?: boolean };
  /** Missing: about the card as a whole. */
  abilityId?: string;
  ability?: string;
  message: string;
}

/** A card as it is being edited; no id for a new one. */
export interface CardDraft {
  id: string;
  cardTypeId: string;
  name: string;
  values: Record<string, unknown>;
}

/** One ability to run on a pretend board, with the answers to its choices so far. */
export interface TryAbilityAsk {
  card: CardDraft;
  ability: string;
  back: boolean;
  seed: number;
  answers: number[][];
  /** Run it even when its condition is not true there. */
  anyway: boolean;
}
export interface AbilityTrial {
  before: MatchView;
  /** With a choice in it, the ability waits for an answer. */
  after: MatchView;
  happened: string[];
  /** Why its condition is not true on this board. */
  blocked?: string;
}

const changing = async <T,>(p: Promise<T>): Promise<T> => {
  const r = await p;
  cardsChanged();
  // The cards with a copy of it changed too.
  gameChanged();
  return r;
};

export const rulesApi = {
  saveSharedAbility: (ability: Ability) => changing(invoke<SharedChange>("save_shared_ability", { ability })),
  deleteSharedAbility: (id: string) => changing(invoke<SharedChange>("delete_shared_ability", { id })),
  sharedAbilityUses: () => invoke<Record<string, SharedUse[]>>("shared_ability_uses"),
  checkAbilities: async (draft?: CardDraft) => invoke<Finding[]>("check_abilities", { draft: draft ?? null }),
  tryAbility: (ask: TryAbilityAsk) => invoke<AbilityTrial>("try_ability", { ask }),
  effectStarters: () => invoke<EffectStarter[]>("effect_starters"),
  openEffect: (folder: string) => invoke<EffectDraft>("open_effect", { folder }),
  readEarlierEffect: (folder: string, id: string) => invoke<[EffectDetails, string]>("read_earlier_effect", { folder, id }),
  checkEffect: (manifest: EffectDetails, code: string) => invoke<ScriptProblem[]>("check_effect", { manifest, code }),
  saveEffect: (effect: SaveEffect) => invoke<EffectDraft>("save_effect", { effect }),
  tryEffect: (manifest: EffectDetails, code: string, ask: TryScript) => invoke<ScriptTrial>("try_effect", { manifest, code, ask }),
};
