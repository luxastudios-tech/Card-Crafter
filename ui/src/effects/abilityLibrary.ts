// The ability library: ready-made abilities with blanks to fill in. Each
// entry builds ordinary ability data from built-in effects, so the result
// can be edited like any other. Names, zones, fields and resources come
// from the open game, never from here.
import type { Ability, CardFilter, SetupSnapshot, Step, TargetSpec, Trigger } from "../api/types";
import { lifeResource } from "../setup/commonKeywords";
import { cardTypeOptions, elementOptions, keywordOptions, numberFieldOptions, phaseOptions, resourceOptions, zoneOptions, type Option } from "./controls";

export type BlankKind = "number" | "when" | "field" | "resource" | "zone" | "keyword" | "cardType" | "element" | "phase" | "card" | "choice" | "text";

export interface Blank {
  key: string;
  label: string;
  kind: BlankKind;
  /** What an empty choice means; without it the blank must be filled. */
  empty?: string;
  options?: Option[];
  min?: number;
  max?: number;
  start?: (snap: SetupSnapshot) => string | number;
}

export type Values = Record<string, string | number>;

export interface LibraryAbility {
  id: string;
  group: "Damage and healing" | "Cards" | "Your team" | "Their team" | "Resources" | "Chance and timing";
  name: string;
  about: string;
  /** Other words people search for. */
  words: string;
  /** Whether it makes sense in the open game; without it, always. */
  fits?: (snap: SetupSnapshot) => boolean;
  blanks: Blank[];
  build: (v: Values, snap: SetupSnapshot) => Omit<Ability, "id">;
}

// ---- what the open game has ----

const zone = (snap: SetupSnapshot, role: string) => snap.rules.zones.find((z) => z.role === role)?.id ?? "";
const named = (options: Option[], word: RegExp) => options.find((o) => word.test(o.label))?.value;
/** The number field that is most likely a card's health. */
export function healthField(snap: SetupSnapshot): string {
  const checks = (snap.rules.stateChecks ?? []).map((c) => c.field);
  const fields = numberFieldOptions(snap);
  return fields.find((f) => checks.includes(f.value))?.value ?? named(fields, /health|life|toughness|hp/i) ?? fields[0]?.value ?? "";
}
export const attackField = (snap: SetupSnapshot) => {
  const fields = numberFieldOptions(snap);
  return named(fields, /attack|power|strength|damage/i) ?? fields[0]?.value ?? "";
};
const life = (snap: SetupSnapshot) => lifeResource(snap) ?? resourceOptions(snap)[0]?.value ?? "";
const spendable = (snap: SetupSnapshot) => resourceOptions(snap).find((r) => r.value !== life(snap))?.value ?? life(snap);

/** The choices of a blank in the open game. */
export function blankOptions(b: Blank, snap: SetupSnapshot, cards: Option[]): Option[] {
  switch (b.kind) {
    case "when":
      return WHEN;
    case "field":
      return numberFieldOptions(snap);
    case "resource":
      return resourceOptions(snap);
    case "zone":
      return zoneOptions(snap);
    case "keyword":
      return keywordOptions(snap);
    case "cardType":
      return cardTypeOptions(snap);
    case "element":
      return elementOptions(snap);
    case "phase":
      return phaseOptions(snap);
    case "card":
      return cards;
    default:
      return b.options ?? [];
  }
}

export function startValues(a: LibraryAbility, snap: SetupSnapshot, cards: Option[]): Values {
  return Object.fromEntries(
    a.blanks.map((b) => {
      if (b.start) return [b.key, b.start(snap)];
      if (b.kind === "number") return [b.key, b.min ?? 1];
      return [b.key, b.empty !== undefined || b.kind === "text" ? "" : (blankOptions(b, snap, cards)[0]?.value ?? "")];
    }),
  );
}

/** Numbers brought into their blank's range (while typing they can be outside it). */
export function clampValues(a: LibraryAbility, v: Values): Values {
  const out = { ...v };
  for (const b of a.blanks) if (b.kind === "number") out[b.key] = Math.max(b.min ?? 0, Math.min(b.max ?? 99, Number(v[b.key] ?? 0)));
  return out;
}

/** The labels of blanks that still need an answer. */
export function missingBlanks(a: LibraryAbility, v: Values): string[] {
  return a.blanks.filter((b) => b.kind !== "number" && b.empty === undefined && !String(v[b.key] ?? "").trim()).map((b) => b.label);
}

// ---- blanks many entries share ----

const WHEN: Option[] = [
  { value: "played", label: "When this card is played" },
  { value: "destroyed", label: "When this card is destroyed" },
  { value: "turnStarts", label: "At the start of your turn" },
  { value: "turnEnds", label: "At the end of your turn" },
  { value: "tap", label: "Use it by tapping this card" },
  { value: "activated", label: "Use it once per turn" },
];

function trigger(v: Values): Pick<Ability, "trigger" | "cost"> {
  const me = { who: "this" as const };
  switch (v.when) {
    case "destroyed":
      return { trigger: { event: "destroyed", source: me } };
    case "turnStarts":
      return { trigger: { event: "turnStarts", whose: "self" } };
    case "turnEnds":
      return { trigger: { event: "turnEnds", whose: "self" } };
    case "tap":
      return { trigger: { event: "activated" }, cost: { tap: true } };
    case "activated":
      return { trigger: { event: "activated", oncePerTurn: true } };
    default:
      return { trigger: { event: "played", source: me } };
  }
}

const when = (start = "played"): Blank => ({ key: "when", label: "When", kind: "when", start: () => start });
const number = (key: string, label: string, start: number, min = 1, max = 99): Blank => ({ key, label, kind: "number", min, max, start: () => start });
const type = (label = "Card type"): Blank => ({ key: "type", label, kind: "cardType", empty: "Any type" });
const health: Blank = { key: "field", label: "Lowers", kind: "field", start: healthField };
const until: Blank = {
  key: "until",
  label: "Lasts",
  kind: "choice",
  options: [
    { value: "endOfTurn", label: "Until end of turn" },
    { value: "permanent", label: "For good" },
  ],
};

const effect = (id: string, params: Record<string, unknown>, target?: string): Step => ({ do: "effect", effect: `cardforge.${id}`, params: clean(params), ...(target ? { target } : {}) });
const clean = <T extends object>(o: T): T => Object.fromEntries(Object.entries(o).filter(([, x]) => x !== "" && x !== undefined)) as T;
const pick = (key: string, filter: CardFilter, max = 1, more: Partial<TargetSpec> = {}): TargetSpec => ({ key, kind: "card", filter: clean(filter), count: { min: 1, max }, chooser: "controller", ...more });
const all = (key: string, filter: CardFilter): TargetSpec => ({ key, kind: "card", filter: clean(filter), chooser: "all" });
const ofType = (v: Values): CardFilter => ({ cardTypeId: String(v.type ?? "") });
const n = (v: Values, key: string) => Number(v[key] ?? 0);
const lasts = (v: Values) => ({ type: String(v.until) });

export const ABILITY_LIBRARY: LibraryAbility[] = [
  // ---- damage and healing ----
  {
    id: "burn-card",
    group: "Damage and healing",
    name: "Burn a card",
    about: "Deal damage to one enemy card.",
    words: "shoot bolt zap fire ping snipe",
    blanks: [when(), number("amount", "Damage", 2), type(), health],
    build: (v) => ({ name: "Burn", ...trigger(v), targets: [pick("enemy", { owner: "opponent", ...ofType(v) })], steps: [effect("damage", { amount: n(v, "amount"), field: v.field }, "enemy")] }),
  },
  {
    id: "burn-all",
    group: "Damage and healing",
    name: "Burn every enemy card",
    about: "Deal damage to each enemy card.",
    words: "sweep board wipe area aoe storm",
    blanks: [when(), number("amount", "Damage", 1), type(), health],
    build: (v) => ({ name: "Firestorm", ...trigger(v), targets: [all("enemies", { owner: "opponent", ...ofType(v) })], steps: [effect("damage", { amount: n(v, "amount"), field: v.field }, "enemies")] }),
  },
  {
    id: "burn-player",
    group: "Damage and healing",
    name: "Burn the player",
    about: "Your opponent loses health directly.",
    words: "face damage direct drain ping",
    blanks: [when(), number("amount", "Damage", 2), { key: "resource", label: "Lowers", kind: "resource", start: life }],
    build: (v) => ({ name: "Direct hit", ...trigger(v), steps: [effect("damage", { amount: n(v, "amount"), resource: v.resource }, "opponent")] }),
  },
  {
    id: "drain",
    group: "Damage and healing",
    name: "Drain",
    about: "Your opponent loses health and you gain as much.",
    words: "leech vampire steal life lifesteal",
    blanks: [when(), number("amount", "Amount", 1), { key: "resource", label: "Of", kind: "resource", start: life }],
    build: (v) => ({ name: "Drain", ...trigger(v), steps: [effect("damage", { amount: n(v, "amount"), resource: v.resource }, "opponent"), effect("heal", { amount: n(v, "amount"), resource: v.resource }, "controller")] }),
  },
  {
    id: "heal-player",
    group: "Damage and healing",
    name: "Heal yourself",
    about: "You gain health.",
    words: "gain life restore potion",
    blanks: [when(), number("amount", "Amount", 3), { key: "resource", label: "Raises", kind: "resource", start: life }],
    build: (v) => ({ name: "Heal", ...trigger(v), steps: [effect("heal", { amount: n(v, "amount"), resource: v.resource }, "controller")] }),
  },
  {
    id: "heal-card",
    group: "Damage and healing",
    name: "Heal a card",
    about: "One of your cards recovers damage.",
    words: "repair mend restore cure",
    blanks: [when("tap"), number("amount", "Amount", 2), type(), { ...health, label: "Raises" }],
    build: (v) => ({ name: "Mend", ...trigger(v), targets: [pick("friend", { owner: "self", ...ofType(v) })], steps: [effect("heal", { amount: n(v, "amount"), field: v.field }, "friend")] }),
  },
  {
    id: "thorns",
    group: "Damage and healing",
    name: "Thorns",
    about: "Whatever damages this card takes damage back.",
    words: "retaliate reflect revenge counter spikes",
    blanks: [number("amount", "Damage", 1), health],
    build: (v) => ({ name: "Thorns", trigger: { event: "damaged", source: { who: "this" } }, steps: [effect("damage", { amount: n(v, "amount"), field: v.field }, "trigger")] }),
  },
  // ---- cards ----
  {
    id: "draw",
    group: "Cards",
    name: "Draw cards",
    about: "You draw cards.",
    words: "card advantage cantrip",
    blanks: [when(), number("count", "Cards", 1, 1, 20)],
    build: (v) => ({ name: "Draw", ...trigger(v), steps: [effect("draw", { count: n(v, "count") })] }),
  },
  {
    id: "search-deck",
    group: "Cards",
    name: "Search your deck",
    about: "Look through your deck for a card, put it in your hand, then shuffle.",
    words: "tutor find fetch add from deck to hand",
    blanks: [when(), type(), { key: "element", label: "Element", kind: "element", empty: "Any element" }, { key: "to", label: "Goes to", kind: "zone", start: (s) => zone(s, "hand") }],
    build: (v, snap) => ({
      name: "Search",
      ...trigger(v),
      targets: [pick("found", { zone: zone(snap, "deck"), owner: "self", elementId: String(v.element), ...ofType(v) }, 1, { count: { min: 0, max: 1 }, see: true })],
      steps: [effect("move", { to: v.to }, "found"), effect("shuffle", { zone: zone(snap, "deck") }, "controller")],
    }),
  },
  {
    id: "look-top",
    group: "Cards",
    name: "Look at the top of your deck",
    about: "See the top cards, take one, and put the rest on the bottom.",
    words: "scry dig peek reveal filter",
    blanks: [when(), number("count", "Cards to look at", 3, 2, 20)],
    build: (v, snap) => {
      const top: CardFilter = { zone: zone(snap, "deck"), owner: "self", top: n(v, "count") };
      return {
        name: "Dig",
        ...trigger(v),
        targets: [pick("take", top, 1, { see: true }), all("rest", { ...top, exclude: ["take"] })],
        steps: [effect("move", { to: zone(snap, "hand") }, "take"), effect("move", { to: zone(snap, "deck"), position: "bottom" }, "rest")],
      };
    },
  },
  {
    id: "revive",
    group: "Cards",
    name: "Return a card from the discard pile",
    about: "Take one of your discarded cards back.",
    words: "revive graveyard recursion resurrect recover raise dead",
    blanks: [when(), type(), { key: "to", label: "Goes to", kind: "zone", start: (s) => zone(s, "hand") }],
    build: (v, snap) => ({ name: "Recover", ...trigger(v), targets: [pick("back", { zone: zone(snap, "discard"), owner: "self", ...ofType(v) }, 1, { count: { min: 0, max: 1 } })], steps: [effect("move", { to: v.to }, "back")] }),
  },
  {
    id: "discard-draw",
    group: "Cards",
    name: "Discard, then draw",
    about: "You may discard a card to draw new ones.",
    words: "loot rummage cycle filter",
    blanks: [when(), number("count", "Cards to draw", 1, 1, 20)],
    build: (v, snap) => ({
      name: "Loot",
      ...trigger(v),
      targets: [pick("away", { zone: zone(snap, "hand"), owner: "self", excludeSelf: true }, 1, { count: { min: 0, max: 1 } })],
      steps: [{ do: "forEach", target: "away", steps: [effect("discard", {}, "each"), effect("draw", { count: n(v, "count") }, "controller")] }],
    }),
  },
  {
    id: "opponent-discards",
    group: "Cards",
    name: "Your opponent discards",
    about: "They lose random cards from their hand.",
    words: "disrupt hand attack mind",
    blanks: [when(), number("count", "Cards", 1, 1, 20)],
    build: (v) => ({ name: "Mind rot", ...trigger(v), steps: [effect("discard", { count: n(v, "count") }, "opponent")] }),
  },
  {
    id: "mill",
    group: "Cards",
    name: "Empty their deck",
    about: "The top cards of your opponent's deck go to the discard pile.",
    words: "mill grind library deck out",
    blanks: [when(), number("count", "Cards", 2, 1, 20)],
    build: (v, snap) => ({ name: "Mill", ...trigger(v), targets: [all("milled", { zone: zone(snap, "deck"), owner: "opponent", top: n(v, "count") })], steps: [effect("move", { to: zone(snap, "discard") }, "milled")] }),
  },
  {
    id: "goodbye-draw",
    group: "Cards",
    name: "Draw when your cards are destroyed",
    about: "Each time one of your other cards is destroyed, you draw.",
    words: "death sacrifice value aristocrats",
    blanks: [type(), number("count", "Cards", 1, 1, 20)],
    build: (v) => ({ name: "Last gift", trigger: { event: "destroyed", source: clean({ who: "mine" as const, cardTypeId: String(v.type) }) }, steps: [effect("draw", { count: n(v, "count") })] }),
  },
  // ---- your team ----
  {
    id: "boost-one",
    group: "Your team",
    name: "Boost a card",
    about: "One of your cards gets stronger.",
    words: "buff pump strengthen attack up",
    blanks: [when(), type(), { key: "field", label: "Raises", kind: "field", start: attackField }, number("amount", "By", 2), until],
    build: (v) => ({ name: "Boost", ...trigger(v), targets: [pick("friend", { owner: "self", ...ofType(v) })], steps: [effect("modify-value", { field: v.field, amount: n(v, "amount"), duration: lasts(v) }, "friend")] }),
  },
  {
    id: "boost-team",
    group: "Your team",
    name: "Boost your team",
    about: "All your cards get stronger for a while.",
    words: "rally buff everyone overrun battle cry",
    blanks: [when(), type(), { key: "field", label: "Raises", kind: "field", start: attackField }, number("amount", "By", 1), until],
    build: (v) => ({ name: "Rally", ...trigger(v), targets: [all("team", { owner: "self", ...ofType(v) })], steps: [effect("modify-value", { field: v.field, amount: n(v, "amount"), duration: lasts(v) }, "team")] }),
  },
  {
    id: "lord",
    group: "Your team",
    name: "Lead your team",
    about: "While this card is in play, your other cards are stronger.",
    words: "lord aura leader anthem ongoing buff",
    blanks: [type(), { key: "field", label: "Raises", kind: "field", start: attackField }, number("amount", "By", 1)],
    build: (v) => ({ name: "Leader", trigger: { event: "ongoing" }, targets: [all("team", { owner: "self", excludeSelf: true, ...ofType(v) })], steps: [effect("modify-value", { field: v.field, amount: n(v, "amount") }, "team")] }),
  },
  {
    id: "grow",
    group: "Your team",
    name: "Grow",
    about: "This card gets stronger every turn, or each time something happens.",
    words: "level up stack scaling snowball",
    blanks: [when("turnStarts"), { key: "field", label: "Raises", kind: "field", start: attackField }, number("amount", "By", 1)],
    build: (v) => ({ name: "Grow", ...trigger(v), steps: [effect("modify-value", { field: v.field, amount: n(v, "amount"), duration: { type: "permanent" } }, "this")] }),
  },
  {
    id: "give-keyword",
    group: "Your team",
    name: "Give a keyword",
    about: "One of your cards gains a keyword.",
    words: "grant ability flying guard",
    blanks: [when(), { key: "keyword", label: "Keyword", kind: "keyword" }, type(), until],
    build: (v) => ({ name: "Blessing", ...trigger(v), targets: [pick("friend", { owner: "self", ...ofType(v) })], steps: [effect("add-keyword", { keyword: v.keyword, duration: lasts(v) }, "friend")] }),
  },
  {
    id: "token",
    group: "Your team",
    name: "Create a token",
    about: "Put copies of a card into play that come from no deck.",
    words: "summon spawn minion army call",
    blanks: [when(), { key: "card", label: "Card", kind: "card" }, number("count", "Copies", 1, 1, 20)],
    build: (v) => ({ name: "Call", ...trigger(v), steps: [effect("create-token", { card: v.card, count: n(v, "count") }, "controller")] }),
  },
  {
    id: "summon-hand",
    group: "Your team",
    name: "Put a card from your hand into play",
    about: "You may put a card into play without paying for it.",
    words: "summon cheat free special",
    blanks: [when(), type()],
    build: (v, snap) => ({ name: "Summon", ...trigger(v), targets: [pick("friend", { zone: zone(snap, "hand"), owner: "self", excludeSelf: true, ...ofType(v) }, 1, { count: { min: 0, max: 1 } })], steps: [effect("summon", {}, "friend")] }),
  },
  {
    id: "untap",
    group: "Your team",
    name: "Ready a card",
    about: "Untap one of your cards so it can act again.",
    words: "untap refresh again extra attack",
    blanks: [when(), type()],
    build: (v) => ({ name: "Ready", ...trigger(v), targets: [pick("friend", { owner: "self", tapped: true, ...ofType(v) }, 1, { count: { min: 0, max: 1 } })], steps: [effect("tap", { mode: "untap" }, "friend")] }),
  },
  // ---- their team ----
  {
    id: "destroy",
    group: "Their team",
    name: "Destroy a card",
    about: "Destroy one enemy card.",
    words: "kill remove removal assassinate",
    blanks: [when(), type()],
    build: (v) => ({ name: "Destroy", ...trigger(v), targets: [pick("enemy", { owner: "opponent", ...ofType(v) })], steps: [effect("destroy", {}, "enemy")] }),
  },
  {
    id: "destroy-weak",
    group: "Their team",
    name: "Destroy a weak card",
    about: "Destroy an enemy card with a low value.",
    words: "kill small execute smite",
    blanks: [when(), type(), { key: "field", label: "Whose", kind: "field", start: attackField }, number("most", "Is at most", 2, 0)],
    build: (v) => ({ name: "Smite", ...trigger(v), targets: [pick("enemy", { owner: "opponent", field: { field: String(v.field), comparison: "atMost", value: n(v, "most") }, ...ofType(v) })], steps: [effect("destroy", {}, "enemy")] }),
  },
  {
    id: "bounce",
    group: "Their team",
    name: "Send a card back to the hand",
    about: "An enemy card returns to its owner's hand.",
    words: "bounce return unsummon tempo",
    blanks: [when(), type()],
    build: (v, snap) => ({ name: "Return", ...trigger(v), targets: [pick("enemy", { owner: "opponent", ...ofType(v) })], steps: [effect("move", { to: zone(snap, "hand") }, "enemy")] }),
  },
  {
    id: "weaken",
    group: "Their team",
    name: "Weaken a card",
    about: "An enemy card gets weaker.",
    words: "debuff shrink lower reduce curse",
    blanks: [when(), type(), { key: "field", label: "Lowers", kind: "field", start: attackField }, number("amount", "By", 2), until],
    build: (v) => ({ name: "Weaken", ...trigger(v), targets: [pick("enemy", { owner: "opponent", ...ofType(v) })], steps: [effect("modify-value", { field: v.field, amount: -n(v, "amount"), duration: lasts(v) }, "enemy")] }),
  },
  {
    id: "exhaust",
    group: "Their team",
    name: "Tap an enemy card",
    about: "An enemy card is tapped.",
    words: "exhaust freeze stun lock",
    blanks: [when(), type()],
    build: (v) => ({ name: "Freeze", ...trigger(v), targets: [pick("enemy", { owner: "opponent", tapped: false, ...ofType(v) })], steps: [effect("tap", { mode: "tap" }, "enemy")] }),
  },
  {
    id: "steal",
    group: "Their team",
    name: "Take control of a card",
    about: "An enemy card fights for you.",
    words: "steal mind control charm betray",
    blanks: [when(), type(), until],
    build: (v) => ({ name: "Charm", ...trigger(v), targets: [pick("enemy", { owner: "opponent", ...ofType(v) })], steps: [effect("gain-control", { duration: lasts(v) }, "enemy")] }),
  },
  // ---- resources ----
  {
    id: "gain-resource",
    group: "Resources",
    name: "Gain a resource",
    about: "You gain some of a resource.",
    words: "mana energy gold income ramp",
    blanks: [when(), { key: "resource", label: "Resource", kind: "resource", start: spendable }, number("amount", "Amount", 1)],
    build: (v) => ({ name: "Income", ...trigger(v), steps: [effect("modify-resource", { resource: v.resource, amount: n(v, "amount") }, "controller")] }),
  },
  {
    id: "element-pool",
    group: "Resources",
    name: "Add to an element pool",
    about: "You gain points of an element to pay costs with.",
    words: "land mana pool tap for",
    blanks: [when("tap"), { key: "element", label: "Element", kind: "element" }, number("amount", "Amount", 1)],
    build: (v) => ({ name: "Channel", ...trigger(v), steps: [effect("modify-pool", { element: v.element, amount: n(v, "amount") }, "controller")] }),
  },
  {
    id: "steal-resource",
    group: "Resources",
    name: "Steal a resource",
    about: "Your opponent loses some of a resource and you gain it.",
    words: "rob thief take gold tax",
    blanks: [when(), { key: "resource", label: "Resource", kind: "resource", start: spendable }, number("amount", "Amount", 1)],
    build: (v) => ({ name: "Rob", ...trigger(v), steps: [effect("modify-resource", { resource: v.resource, amount: n(v, "amount"), mode: "subtract" }, "opponent"), effect("modify-resource", { resource: v.resource, amount: n(v, "amount") }, "controller")] }),
  },
  {
    id: "cheaper",
    group: "Resources",
    name: "Your next card costs less",
    about: "The next card you play is cheaper.",
    words: "discount reduce cost ramp",
    blanks: [when(), { key: "resource", label: "Resource", kind: "resource", start: spendable }, number("amount", "Less", 1), type()],
    build: (v) => ({ name: "Discount", ...trigger(v), steps: [effect("modify-cost", { amount: n(v, "amount"), mode: "reduce", resource: v.resource, cardType: v.type, uses: 1 }, "controller")] }),
  },
  // ---- chance and timing ----
  {
    id: "dice-damage",
    group: "Chance and timing",
    name: "Roll for damage",
    about: "Roll a die and deal that much damage to an enemy card.",
    words: "dice random gamble luck",
    blanks: [when(), number("sides", "Sides of the die", 6, 2, 1000), type(), health],
    build: (v) => ({
      name: "Wild shot",
      ...trigger(v),
      targets: [pick("enemy", { owner: "opponent", ...ofType(v) })],
      steps: [
        { do: "rollDice", key: "roll", count: 1, sides: n(v, "sides") },
        effect("damage", { amount: { $result: "roll" }, field: v.field }, "enemy"),
      ],
    }),
  },
  {
    id: "coin-draw",
    group: "Chance and timing",
    name: "Flip for a card",
    about: "Flip a coin: heads, you draw; tails, your opponent does.",
    words: "coin random gamble luck",
    blanks: [when(), number("count", "Cards", 1, 1, 20)],
    build: (v) => ({ name: "Coin toss", ...trigger(v), steps: [{ do: "coinFlip", heads: [effect("draw", { count: n(v, "count") }, "controller")], tails: [effect("draw", { count: n(v, "count") }, "opponent")] }] }),
  },
  {
    id: "choose-one",
    group: "Chance and timing",
    name: "Choose one",
    about: "Pick between drawing cards and healing.",
    words: "modal option charm either",
    blanks: [when(), number("cards", "Draw", 1, 1, 20), number("heal", "Or heal", 3), { key: "resource", label: "Of", kind: "resource", start: life }],
    build: (v) => ({
      name: "Choice",
      ...trigger(v),
      steps: [
        {
          do: "chooseOne",
          key: "choice1",
          options: [
            { label: `Draw ${n(v, "cards")}`, steps: [effect("draw", { count: n(v, "cards") }, "controller")] },
            { label: `Heal ${n(v, "heal")}`, steps: [effect("heal", { amount: n(v, "heal"), resource: v.resource }, "controller")] },
          ],
        },
      ],
    }),
  },
  {
    id: "delayed-draw",
    group: "Chance and timing",
    name: "Draw next turn",
    about: "At the start of your next turn, you draw cards.",
    words: "delay later slow suspend",
    blanks: [when(), number("count", "Cards", 2, 1, 20)],
    build: (v) => ({ name: "Foresight", ...trigger(v), steps: [{ do: "later", when: { event: "turnStarts", whose: "self" }, steps: [effect("draw", { count: n(v, "count") }, "controller")] }] }),
  },
  {
    id: "fuse",
    group: "Chance and timing",
    name: "Fuse",
    about: "After some of your turns, this card is destroyed and your opponent takes damage.",
    words: "bomb timer countdown explode delay",
    blanks: [number("turns", "Turns", 2, 1, 5), number("amount", "Damage", 5), { key: "resource", label: "Lowers", kind: "resource", start: life }],
    build: (v) => ({
      name: "Fuse",
      trigger: { event: "played", source: { who: "this" } } as Trigger,
      steps: [{ do: "later", when: { event: "turnStarts", whose: "self", ...(n(v, "turns") > 1 ? { skip: n(v, "turns") - 1 } : {}) }, steps: [effect("destroy", {}, "this"), effect("damage", { amount: n(v, "amount"), resource: v.resource }, "opponent")] }],
    }),
  },
  {
    id: "move",
    group: "Your team",
    name: "Move",
    about: "Once each turn, this card moves to a free space of the board.",
    words: "walk step lane grid space position travel",
    fits: (snap) => !!snap.rules.board,
    blanks: [
      number("spaces", "Spaces", 1, 1, 16),
      { key: "resource", label: "Costs", kind: "resource", empty: "Nothing" },
      number("cost", "Amount", 1, 1, 99),
      { key: "swap", label: "Onto another of your cards", kind: "choice", empty: "Not allowed", options: [{ value: "yes", label: "They change places" }] },
    ],
    build: (v, snap) => ({
      name: "Move",
      trigger: { event: "activated", oncePerTurn: true, zone: snap.rules.board?.zone ?? null } as Trigger,
      ...(v.resource ? { cost: { resources: { [String(v.resource)]: n(v, "cost") } } } : {}),
      steps: [{ do: "moveOnBoard", spaces: n(v, "spaces"), ...(v.swap ? { swap: true } : {}) }],
    }),
  },
  {
    id: "neighbors",
    group: "Your team",
    name: "Strengthen neighbors",
    about: "Your cards next to this card have more of a number.",
    words: "adjacent beside aura buff boost lane grid position",
    fits: (snap) => !!snap.rules.board,
    blanks: [{ key: "field", label: "Number", kind: "field", start: attackField }, number("amount", "More", 1, 1, 99)],
    build: (v, snap) => ({
      name: "Strengthen neighbors",
      trigger: { event: "ongoing", zone: snap.rules.board?.zone ?? null } as Trigger,
      targets: [{ key: "near", kind: "card", filter: { owner: "self", near: { how: "nextTo" } }, chooser: "all" }],
      steps: [effect("modify-value", { field: v.field, amount: n(v, "amount") }, "near")],
    }),
  },
];

/** Entries matching every word typed, best first (name before other words). */
export function searchLibrary(query: string): LibraryAbility[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return ABILITY_LIBRARY;
  const score = (a: LibraryAbility) => {
    let total = 0;
    for (const w of words) {
      if (a.name.toLowerCase().includes(w)) total += 4;
      else if (a.about.toLowerCase().includes(w)) total += 2;
      else if (`${a.words} ${a.group.toLowerCase()}`.includes(w)) total += 1;
      else return 0;
    }
    return total;
  };
  return ABILITY_LIBRARY.map((a) => ({ a, s: score(a) }))
    .filter((x) => x.s > 0)
    .sort((x, y) => y.s - x.s)
    .map((x) => x.a);
}
