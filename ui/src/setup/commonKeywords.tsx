import { useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Ability, KeywordData, SetupSnapshot } from "../api/types";
import { newAbility } from "../effects/AbilityEditor";

/** A ready-made keyword: its text and a behavior built from built-in effects. */
export interface CommonKeyword {
  id: string;
  name: string;
  /** What it needs from the project, in words, when something is missing. */
  needs?: "resource" | "combatSystem";
  summary: string;
  build: (ctx: { lifeId: string; selfId: string }) => Omit<KeywordData, "behavior"> & { behavior: Ability[] };
}

const ongoing = (name: string, effect: string, params: Record<string, unknown>): Ability => ({
  ...newAbility(),
  name,
  trigger: { event: "ongoing" } as Ability["trigger"],
  steps: [{ do: "effect", effect, target: "this", params } as Ability["steps"][number]],
});

const permanent = { type: "permanent" };

export const COMMON_KEYWORDS: CommonKeyword[] = [
  {
    id: "hexproof",
    name: "Hexproof",
    summary: "Can't be targeted by opponents' cards and abilities (it can still be attacked and block).",
    build: () => ({
      kind: "passive",
      reminderText: "Can't be targeted by opponents.",
      description: "This card can't be chosen as a target by effects an opponent controls. Attacking and blocking are not targeting.",
      behavior: [ongoing("Hexproof", "cardforge.protect", { protection: "untargetable", from: "opponents", duration: permanent })],
    }),
  },
  {
    id: "indestructible",
    name: "Indestructible",
    summary: "Can't be destroyed by effects or lethal damage. Sacrificing and moving still work.",
    build: () => ({
      kind: "passive",
      reminderText: "Can't be destroyed.",
      description: "Destroy effects and lethal damage don't destroy this card. It can still be sacrificed, moved or discarded.",
      behavior: [ongoing("Indestructible", "cardforge.protect", { protection: "indestructible", from: "anyone", duration: permanent })],
    }),
  },
  {
    id: "deathtouch",
    name: "Deathtouch",
    summary: "Any card this deals damage to is destroyed.",
    build: () => ({
      kind: "triggered",
      reminderText: "Any damage this deals to a card destroys it.",
      description: "Whenever this card deals damage to a card, that card is destroyed.",
      behavior: [
        {
          ...newAbility(),
          name: "Deathtouch",
          trigger: { event: "dealsDamage", source: { who: "this" }, to: "cards" } as Ability["trigger"],
          steps: [{ do: "effect", effect: "cardforge.destroy", target: "trigger", params: {} } as Ability["steps"][number]],
        },
      ],
    }),
  },
  {
    id: "trample",
    name: "Trample",
    needs: "resource",
    summary: "Damage this deals past lethal to a card hits that card's controller.",
    build: ({ lifeId }) => ({
      kind: "passive",
      reminderText: "Excess damage hits the controller.",
      description: "Damage this card deals to a card beyond what destroys it is dealt to that card's controller.",
      behavior: [ongoing("Trample", "cardforge.trample", { resource: lifeId, duration: permanent })],
    }),
  },
  {
    id: "lifelink",
    name: "Lifelink",
    needs: "resource",
    summary: "Whenever this deals damage, its controller gains that much.",
    build: ({ lifeId }) => ({
      kind: "triggered",
      reminderText: "Damage dealt by this also heals you.",
      description: "Whenever this card deals damage, its controller gains that much.",
      behavior: [
        {
          ...newAbility(),
          name: "Lifelink",
          trigger: { event: "dealsDamage", source: { who: "this" } } as Ability["trigger"],
          steps: [{ do: "effect", effect: "cardforge.heal", target: "controller", params: { resource: lifeId, amount: { $damage: true }, cap: false } } as Ability["steps"][number]],
        },
      ],
    }),
  },
  {
    id: "defender",
    name: "Defender",
    summary: "Can't attack. It can still block.",
    build: () => ({
      kind: "passive",
      reminderText: "Can't attack.",
      description: "This card can't use its attack abilities.",
      behavior: [ongoing("Defender", "cardforge.restrict", { what: "attack", duration: permanent })],
    }),
  },
  {
    id: "flying",
    name: "Flying",
    summary: "Can only be blocked by cards that also have Flying.",
    build: ({ selfId }) => ({
      kind: "passive",
      reminderText: "Can only be blocked by cards with Flying.",
      description: "When this card attacks, only cards with Flying can block it.",
      behavior: [ongoing("Flying", "cardforge.restrict", { what: "beBlocked", unlessKeyword: selfId, duration: permanent })],
    }),
  },
  {
    id: "unblockable",
    name: "Unblockable",
    summary: "Can't be blocked.",
    build: () => ({
      kind: "passive",
      reminderText: "Can't be blocked.",
      description: "When this card attacks, nothing can block it.",
      behavior: [ongoing("Unblockable", "cardforge.restrict", { what: "beBlocked", duration: permanent })],
    }),
  },
  ...(
    [
      ["first-strike", "First strike", "firstStrike", "Deals its combat damage before cards without it.", "Deals combat damage first."],
      ["double-strike", "Double strike", "doubleStrike", "Deals its combat damage first, and again with the other cards.", "Deals combat damage first, then again."],
      ["haste", "Haste", "attacksAtOnce", "Can attack on the turn it arrives.", "Can attack at once."],
      ["vigilance", "Vigilance", "staysUntapped", "Attacking doesn't tap it.", "Stays untapped when it attacks."],
    ] as const
  ).map(
    ([id, name, trait, summary, reminderText]): CommonKeyword => ({
      id,
      name,
      needs: "combatSystem",
      summary,
      build: () => ({ kind: "passive", reminderText, description: summary, behavior: [ongoing(name, "cardforge.combat-trait", { trait, duration: permanent })] }),
    }),
  ),
];

/** The resource players lose when damaged: one named like life or health, or the first one. */
export function lifeResource(snap: SetupSnapshot): string | null {
  const named = snap.resources.find((r) => /life|health|hp|vitality/i.test(r.name));
  return (named ?? snap.resources[0])?.id ?? null;
}

/** Adds a ready-made keyword to the project; it opens for editing like any other. */
export function CommonKeywordPicker({ snap, reload, readOnly }: { snap: SetupSnapshot; reload: () => Promise<void>; readOnly: boolean }) {
  const [pick, setPick] = useState("");
  const [error, setError] = useState<string | null>(null);
  const chosen = COMMON_KEYWORDS.find((k) => k.id === pick);
  const lifeId = lifeResource(snap);
  const taken = (name: string) => snap.keywords.some((k) => k.name.toLowerCase() === name.toLowerCase());
  const missing = chosen?.needs === "resource" && !lifeId;

  async function add() {
    if (!chosen) return;
    setError(null);
    try {
      let name = chosen.name;
      for (let n = 2; taken(name); n++) name = `${chosen.name} ${n}`;
      const first = chosen.build({ lifeId: lifeId ?? "", selfId: "" });
      let item = await api.saveSetupItem("keyword", { id: null, name, data: first });
      if (chosen.id === "flying") {
        // Flying names itself: only cards with this keyword may block.
        item = await api.saveSetupItem("keyword", { id: item.id, name, data: chosen.build({ lifeId: lifeId ?? "", selfId: item.id }) });
      }
      sessionStorage.setItem("setup-selected-keyword", item.id);
      setPick("");
      await reload();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <div className="stack common-keywords">
      <label>
        Start from a common keyword
        <select aria-label="Common keyword" value={pick} disabled={readOnly} onChange={(e) => setPick(e.target.value)}>
          <option value="">Choose…</option>
          {COMMON_KEYWORDS.map((k) => (
            <option key={k.id} value={k.id}>
              {k.name}
              {taken(k.name) ? " (already added)" : ""}
            </option>
          ))}
        </select>
      </label>
      {chosen && <p className="muted small">{chosen.summary} Its behavior is built from built-in effects, and you can change anything after adding it.</p>}
      {chosen?.needs === "resource" && lifeId && (
        <p className="muted small">It uses the {snap.resources.find((r) => r.id === lifeId)?.name} resource; change it in the behavior if your game uses another.</p>
      )}
      {missing && <p className="muted small">This one needs a resource players lose when damaged. Add a resource first.</p>}
      {chosen && (
        <button type="button" onClick={() => void add()} disabled={readOnly || missing}>
          Add {chosen.name}
        </button>
      )}
      {chosen?.needs === "combatSystem" && !snap.rules.combat?.system && (
        <p className="muted small">This one works in games with the combat system, which yours doesn&apos;t use yet. Turn it on in Rules, Combat. With attack abilities, which side deals damage first is set in those abilities&apos; steps.</p>
      )}
      {error && <p className="error">{error}</p>}
    </div>
  );
}
