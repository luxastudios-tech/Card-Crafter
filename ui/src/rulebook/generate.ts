// Writes the rulebook's sections from the game's settings, in plain words.
// The text is a small Markdown: "## " and "### " headings, "- " and "1. "
// lists, "**bold**" and "*italic*". Nothing here knows any particular game:
// a part the game does not use is left out.
import type { Ability, CombatRole, Condition, DeckCardFilter, DeckRule, ElementPayment, GameRules, SetupSnapshot, WinCondition } from "../api/types";
import { colorlessName } from "../api/types";
import { article, conditionText, describeAbility, fieldLabel, zoneName, type DescribeContext } from "../effects/describe";
import { plainText } from "../render/markup";
import { boardText, combatSystemText } from "./fighting";
import { secretPhaseText, teamsText } from "./together";

export const RULEBOOK_PARTS = ["goal", "need", "teams", "setup", "turn", "playing", "board", "combat", "markets", "states", "types", "zones", "resources", "elements", "keywords", "other"] as const;
export type RulebookPart = (typeof RULEBOOK_PARTS)[number];
export const PART_TITLES: Record<RulebookPart, string> = {
  goal: "How to win",
  teams: "Teams",
  need: "What you need",
  setup: "Setting up",
  turn: "Your turn",
  playing: "Playing cards",
  board: "The board",
  combat: "Combat",
  markets: "Buying cards",
  states: "Match states",
  types: "Kinds of cards",
  zones: "The play area",
  resources: "Resources",
  elements: "Elements",
  keywords: "Keywords",
  other: "Other rules",
};

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const list = (xs: string[], word = "and") => (xs.length < 2 ? (xs[0] ?? "") : xs.length === 2 ? `${xs[0]} ${word} ${xs[1]}` : `${xs.slice(0, -1).join(", ")} ${word} ${xs[xs.length - 1]}`);
const upper = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
/** A full sentence: capital first, and an end mark. */
const sentence = (s: string) => {
  const t = upper(s.trim());
  return !t || /[.!?:)"]$/.test(t) ? t : `${t}.`;
};
const bullets = (xs: string[]) => xs.filter(Boolean).map((x) => `- ${x}`).join("\n");
const steps = (xs: string[]) => xs.filter(Boolean).map((x, i) => `${i + 1}. ${x}`).join("\n");
const paragraphs = (...xs: (string | false | null | undefined)[]) => xs.filter(Boolean).join("\n\n");
const named = (items: { id: string; name: string }[], ids: string[]) => ids.flatMap((id) => items.find((x) => x.id === id)?.name ?? []);
const lower = (s: string) => s.charAt(0).toLowerCase() + s.slice(1);

/** What the creator wrote about an item, on one line. Notes on the demo content start with "Example". */
function note(item: { isDemo?: boolean; data: { description?: string } }): string {
  let t = plainText(item.data.description ?? "").replace(/\s+/g, " ").trim();
  if (item.isDemo) t = t.replace(/^Example[^:.]*[:.]\s*/, "");
  return t ? sentence(t) : "";
}

interface Ctx {
  snap: SetupSnapshot;
  rules: GameRules;
  d: DescribeContext;
  res: (id: string | null | undefined) => string;
  zone: (id: string | null | undefined) => string;
  phase: (id: string | null | undefined) => string;
  /** The other players, for this many players. */
  opponents: string;
  /** The resources used in matches, with their numbers. */
  resources: SetupSnapshot["resources"];
}

/** One section's text from the settings; empty when the game has nothing to say there. */
export function generatePart(part: RulebookPart, d: DescribeContext): string {
  const { snap } = d;
  const rules = snap.rules;
  const c: Ctx = {
    snap,
    rules,
    d,
    res: (id) => snap.resources.find((r) => r.id === id)?.name ?? "resource",
    zone: (id) => zoneName(snap, id),
    phase: (id) => rules.phases.find((p) => p.id === id)?.name ?? rules.phases[0]?.name ?? "first",
    opponents: rules.players > 2 ? "the other players" : "your opponent",
    resources: snap.resources.flatMap((r) => {
      const mode = rules.resourceModes?.[r.id] ?? "on";
      if (mode === "off") return [];
      const demo = mode === "demo" ? snap.demoResources?.find((x) => x.id === r.id)?.data : undefined;
      return [demo ? { ...r, data: { ...r.data, ...demo } } : r];
    }),
  };
  return PARTS[part](c);
}

/* ------------------------------------------------------------- winning */

function win(w: WinCondition, c: Ctx): string {
  switch (w.type) {
    case "resourceAtOrBelow":
      return `A player with ${w.value === 0 ? `0 ${c.res(w.resourceId)}` : `${w.value} ${c.res(w.resourceId)} or less`} loses.`;
    case "resourceAtOrAbove":
      return `A player who reaches ${w.value} ${c.res(w.resourceId)} wins.`;
    case "emptyZoneDraw":
      return `A player who must draw from an empty ${c.zone(w.zone)} loses.`;
    case "custom":
      return sentence(w.description);
    case "condition":
      return w.description?.trim() ? sentence(w.description) : `You ${w.result === "lose" ? "lose" : "win"} as soon as ${conditionText(w.condition, c.d)}.`;
    case "turnLimit":
      return w.resourceId ? `The game ends after ${count(w.turns, "turn")}, counting every player's turns. The player with the most ${c.res(w.resourceId)} wins; a tie is a draw.` : `The game ends in a draw after ${count(w.turns, "turn")}, counting every player's turns.`;
  }
}

/* --------------------------------------------------------------- decks */

function filterWords(f: DeckCardFilter, c: Ctx): string {
  const s = c.snap;
  const type = named(s.cardTypes, f.cardTypeId ? [f.cardTypeId] : [])[0];
  return [
    ...named(s.rarities, f.rarityId ? [f.rarityId] : []),
    ...named(s.elements, f.elementId ? [f.elementId] : []),
    f.tag ?? "",
    type ? `${type} cards` : "cards",
    ...named(s.keywords, f.keywordId ? [f.keywordId] : []).map((k) => `with ${k}`),
  ]
    .filter(Boolean)
    .join(" ");
}
function deckRule(r: DeckRule, c: Ctx): string {
  const what = [r.filter, ...(r.orFilters ?? [])].map((f) => filterWords(f, c)).join(" or ");
  if (r.everyCard) return `Only ${what} are allowed.`;
  if (r.min != null && r.max != null) return r.min === r.max ? `Exactly ${r.min} ${what}.` : `${r.min} to ${r.max} ${what}.`;
  if (r.min != null) return `At least ${r.min} ${what}.`;
  if (r.max != null) return r.max === 0 ? `No ${what}.` : `At most ${r.max} ${what}.`;
  return sentence(r.name);
}
const sizeText = (min: number, max: number | null | undefined) => (max == null ? (min > 0 ? `at least ${count(min, "card")}` : "any number of cards") : max === min ? `exactly ${count(min, "card")}` : min > 0 ? `${min} to ${max} cards` : `up to ${count(max, "card")}`);

function need(c: Ctx): string {
  const { rules, snap } = c;
  const deck = rules.deck;
  const sec = deck.secondary;
  const lead = deck.leader;
  const label = lead?.label.trim() || "Leader";
  const main = sec?.primaryLabel.trim() || "deck";
  const byRarity = Object.entries(deck.maxCopiesByRarity ?? {}).flatMap(([id, n]) => {
    const r = snap.rarities.find((x) => x.id === id);
    return r ? [`${n} of ${article(r.name)} ${r.name} card`] : [];
  });
  const typeCopies = snap.cardTypes.filter((t) => t.data.restrictions?.maxCopiesPerDeck != null).map((t) => `${t.data.restrictions.maxCopiesPerDeck} of ${article(t.name)} ${t.name}`);
  const eligible = lead?.eligible;
  const who = [
    eligible?.rarityIds?.length ? list(named(snap.rarities, eligible.rarityIds), "or") : "",
    eligible?.tags?.length ? list(eligible.tags) : "",
    eligible?.cardTypeIds?.length ? list(named(snap.cardTypes, eligible.cardTypeIds), "or") : "card",
  ]
    .filter(Boolean)
    .join(" ");
  const extra = named(snap.elements, lead?.alwaysAllowedElements ?? []);
  const counters = [...c.resources.map((r) => r.name)];
  return paragraphs(
    `${upper(count(rules.players, "player"))}, each with a deck of their own${counters.length ? `, and something to keep track of ${list(counters)}, such as dice or paper` : ""}.`,
    `### Building a deck`,
    bullets([
      `Your ${main} has ${sizeText(deck.minSize, deck.maxSize)}.`,
      deck.maxCopies != null || byRarity.length || typeCopies.length
        ? `${deck.maxCopies != null ? `At most ${count(deck.maxCopies, "copy", "copies")} of each card` : "Any number of copies of a card"}${byRarity.length || typeCopies.length ? `, but at most ${list([...byRarity, ...typeCopies])}` : ""}.`
        : "",
      deck.allowedElements?.length ? `Only ${list(named(snap.elements, deck.allowedElements))} cards.` : "",
      deck.maxElements != null ? `Cards of at most ${count(deck.maxElements, "element")}.` : "",
      ...(deck.custom ?? []).map((r) => deckRule(r, c)),
    ]),
    lead &&
      paragraphs(
        `### Your ${label}`,
        `Every deck has one ${label}: ${article(who)} ${who}. It ${lead.countsTowardSize ? "counts" : "does not count"} toward the size of the deck.${
          lead.matchElements ? ` Every ${lead.onlyElementCosts ? "card whose cost names an element" : "card with an element"} must match the ${label}'s elements${extra.length ? `; ${list(extra)} cards are always allowed` : ""}.` : ""
        }`,
      ),
    sec &&
      paragraphs(
        `### ${sec.label.trim() || "Second deck"}`,
        `You ${sec.required ? "also need" : "may also bring"} ${article(sec.label)} ${sec.label.trim() || "second deck"} of ${sizeText(sec.minSize, sec.maxSize)}.`,
        bullets([
          sec.cardTypeIds?.length ? `Only ${list(named(snap.cardTypes, sec.cardTypeIds))} cards${sec.onlyThere ? ", which cannot be in the other deck" : ""}.` : "",
          sec.maxCopies != null ? `At most ${count(sec.maxCopies, "copy", "copies")} of each card.` : "",
          ...(sec.custom ?? []).map((r) => deckRule(r, c)),
        ]),
      ),
  );
}

/* --------------------------------------------------------------- setup */

function setup(c: Ctx): string {
  const { rules, snap } = c;
  const s = rules.setup;
  const lead = rules.deck.leader;
  const sec = rules.deck.secondary;
  const deckZone = rules.zones.find((z) => z.role === "deck");
  const start = c.resources.filter((r) => r.data.startingValue !== 0).map((r) => `${r.data.startingValue} ${r.name}`);
  const pools = snap.elements.filter((e) => (e.data.pool?.starting ?? 0) > 0).map((e) => `${e.data.pool!.starting} ${e.name}`);
  const m = s.mulligan;
  const later = Object.entries(s.laterPlayerResources ?? {})
    .filter(([id, n]) => n && c.resources.some((r) => r.id === id))
    .map(([id, n]) => `${n} more ${c.res(id)}`);
  const laterAll = [s.laterPlayerCards ? count(s.laterPlayerCards, "more card") : "", ...later].filter(Boolean);
  return steps([
    lead && (lead.startZone ? `Put your ${lead.label.trim() || "Leader"} in your ${c.zone(lead.startZone)}.` : `Take your ${lead.label.trim() || "Leader"} into your hand.`),
    `Shuffle your deck${deckZone ? ` and put it face down in your ${deckZone.name} area` : ""}.`,
    sec ? `Put your ${sec.label.trim() || "second deck"} in your ${c.zone(sec.zone)}${sec.shuffle ? ", shuffled" : ""}.` : "",
    ...(s.openingDeals ?? []).map((o) => `Put the top ${o.count === 1 ? "card" : `${o.count} cards`} of your deck${o.faceDown ? ", face down," : ""} into your ${c.zone(o.zone)}.`),
    start.length || pools.length ? `Each player starts with ${list([...start, ...pools])}.` : "",
    s.firstPlayer === "random" ? "Decide at random who goes first." : "Agree on who goes first.",
    s.startingHand > 0 ? `Draw ${count(s.startingHand, "card")}.` : "",
    laterAll.length ? `Every player who does not go first gets ${list(laterAll)}.` : "",
    m && m.max > 0 ? mulligan(m) : "",
  ].map((x) => x || ""));
}
function mulligan(m: NonNullable<GameRules["setup"]["mulligan"]>): string {
  const times = m.max === 1 ? "once" : `up to ${m.max} times`;
  const how = m.style === "bottom" ? `If you then keep, put one card from your hand on the bottom of your deck for each time you did this${m.freeFirst ? " after the first" : ""}.` : m.fewerEachTime ? `Draw ${count(m.fewerEachTime, "card")} fewer each time${m.freeFirst ? ", except the first time" : ""}.` : "";
  return `If you do not like your hand, you may shuffle it back and draw a new one, ${times}. ${how}`.trim();
}

/* ---------------------------------------------------------------- turn */

function turn(c: Ctx): string {
  const { rules, snap } = c;
  const t = rules.turn;
  const tapped = lower(rules.terms?.tapped?.trim() || "tapped");
  const drawIn = t.drawPhase || rules.phases[0]?.id;
  const emptied = new Map<string, string[]>();
  for (const e of snap.elements) if (e.data.pool?.emptyAtPhase) emptied.set(e.data.pool.emptyAtPhase, [...(emptied.get(e.data.pool.emptyAtPhase) ?? []), e.name]);
  if (rules.colorlessPool?.emptyAtPhase) emptied.set(rules.colorlessPool.emptyAtPhase, [...(emptied.get(rules.colorlessPool.emptyAtPhase) ?? []), colorlessName(snap)]);
  const phases = rules.phases.map((p, i) => {
    const facts: string[] = [];
    if (i === 0 && t.untapEachTurn !== false) facts.push(`Your ${tapped} cards become ${lower(rules.terms?.untapped?.trim() || "untapped")}.`);
    for (const r of c.resources) {
      const g = r.data.generation;
      if ((g.phase || rules.phases[0]?.id) !== p.id) continue;
      if (g.resetEachTurn) facts.push(`Your ${r.name} goes back to ${r.data.startingValue}${g.perTurn ? `, then you gain ${g.perTurn}` : ""}.`);
      else if (g.perTurn) facts.push(`You gain ${g.perTurn} ${r.name}${r.data.maxValue != null ? `, up to ${r.data.maxValue}` : ""}.`);
    }
    if (p.id === drawIn && t.drawPerTurn > 0) facts.push(`Draw ${count(t.drawPerTurn, "card")}${t.drawMode === "manual" && t.drawRequired === false ? " if you like" : ""}.${rules.setup.firstTurnDraw ? "" : " The player who goes first does not draw on their first turn."}`);
    const gone = emptied.get(p.id) ?? [];
    if (gone.length) facts.push(gone.length === snap.elements.length + (rules.colorlessPool?.emptyAtPhase ? 1 : 0) ? "Element points you did not spend are lost." : `${list(gone)} points you did not spend are lost.`);
    if (p.skipFirstTurn) facts.push(p.skipFirstTurn === "firstPlayer" ? "The first player skips this on their first turn." : "Every player skips this on their first turn.");
    if (p.secret) facts.push(secretPhaseText(p.secret, snap));
    const own = plainText(p.description).trim();
    return `**${p.name}.** ${[own && sentence(own), ...facts].filter(Boolean).join(" ")}`.trim();
  });
  return paragraphs(
    `Players take turns. ${rules.phases.length > 1 ? "Each turn has these parts, in order:" : ""}`.trim(),
    rules.phases.length > 1 ? steps(phases) : phases[0],
    t.maxHandSize != null && `You can hold ${count(t.maxHandSize, "card")} at the end of your turn. If you have more, discard down to ${t.maxHandSize}.`,
    t.decisionSeconds ? `Players have ${t.decisionSeconds} seconds for each decision.` : "",
  );
}

/* ------------------------------------------------------------- playing */

function payment(p: ElementPayment, c: Ctx): string {
  switch (p.method) {
    case "pool":
      return "An element cost is paid with points from your element pool. Points of any element pay for a part of the cost that names no element.";
    case "sacrifice":
      return `An element cost is paid by moving cards of those elements from your ${c.zone(p.fromZone)} to your ${c.zone(p.toZone)}${p.byField ? `; each is worth its ${fieldLabel(c.snap, p.byField)}` : ""}.`;
    case "attached":
      return `An element cost is paid with cards of those elements attached to the card${p.consume ? `; they are used up${p.toZone ? ` and go to your ${c.zone(p.toZone)}` : ""}` : ", which stay attached"}.`;
    case "countOnly":
      return `To play a card you need enough cards of the elements in its cost in your ${c.zone(p.zone)}. They are not used up.`;
    case "custom":
      return sentence(p.description);
  }
}
const hasField = (c: Ctx, kind: string) => c.snap.cardTypes.some((t) => t.data.fields.some((f) => f.kind === kind));

function playing(c: Ctx): string {
  const { rules, snap } = c;
  const usual = rules.elementPayment ?? { method: "pool" };
  const own = snap.cardTypes.filter((t) => t.data.elementPayment && JSON.stringify(t.data.elementPayment) !== JSON.stringify(usual));
  const responses = rules.turn.responses;
  const fast = snap.cardTypes.filter((t) => t.data.speed === "response").map((t) => t.name);
  const reqs = new Set(snap.cardTypes.flatMap((t) => t.data.requirementIds ?? []));
  const anyRequirement = hasField(c, "requirements");
  const shown = snap.requirements.filter((r) => reqs.has(r.id) || (anyRequirement && !r.isDemo));
  return paragraphs(
    "On your turn you may play cards from your hand. Show the card, pay what it costs, choose what it affects, then do what it says.",
    hasField(c, "elementCost") && paragraphs(payment(usual, c), ...own.map((t) => `**${t.name}:** ${payment(t.data.elementPayment!, c)}`)),
    hasField(c, "cost") && "A card that costs a resource is paid for from what you have. If you do not have enough, you cannot play it.",
    shown.length > 0 && paragraphs("### Requirements", "Some cards can only be played when something is true:", bullets(shown.map((r) => `**${r.name}:** ${sentence(conditionText(r.data.condition as Condition, c.d))}`))),
    responses?.enabled &&
      paragraphs(
        "### Responding",
        `After a player plays a card or uses an ability, the other players may respond before it takes effect${fast.length ? ` with ${list(fast, "or")} cards and abilities that say so` : ""}. When everyone passes in a row, ${responses.resolve === "wholeChain" ? "everything waiting takes effect, the newest first" : "the newest one takes effect, and then players may respond again"}.`,
      ),
  );
}

/* -------------------------------------------------------------- combat */

function combat(c: Ctx): string {
  const { rules, snap, d } = c;
  const attacks = snap.cardTypes.flatMap((t) => (t.data.abilities ?? []).filter((a) => a.combat).map((a) => ({ type: t.name, a })));
  const cr = { attackCards: true, attackPlayers: true, blocking: true, ...rules.combat };
  const tapped = lower(rules.terms?.tapped?.trim() || "tapped");
  const damage = (rules.elementDamage ?? []).map((e) => {
    const how = e.change === "multiply" ? `is multiplied by ${e.amount / 100}` : e.change === "add" ? `is ${e.amount} higher` : e.change === "subtract" ? `is ${e.amount} lower` : "is prevented";
    return `Damage from an element that is "${e.label}" against the target's element ${how}.`;
  });
  if (cr.system) return paragraphs(combatSystemText(cr.system, rules, snap, tapped), damage.length > 0 && bullets(damage));
  const allowed = attacks.filter(({ a }) => (a.combat === "attackCard" ? cr.attackCards : cr.attackPlayers));
  if (!allowed.length) return "";
  const can = (role: CombatRole) => allowed.filter(({ a }) => a.combat === role);
  const types = [...new Set(allowed.map((x) => x.type))];
  const at = [can("attackCard").length ? "an enemy card" : "", can("attackPlayer").length ? (rules.players > 2 ? "another player" : "your opponent") : ""].filter(Boolean);
  return paragraphs(
    `${list(types)} cards can attack ${list(at, "or")}.`,
    bullets(allowed.map(({ type, a }) => `**${type}${a.name ? `, ${a.name}` : ""}:** ${a.text?.trim() ? sentence(plainText(a.text)) : sentence(describeAbility(a, d))}`)),
    `A ${tapped} card cannot attack again until it is ${lower(rules.terms?.untapped?.trim() || "untapped")}.`,
    !cr.blocking && "Attacks cannot be blocked.",
    damage.length > 0 && bullets(damage),
  );
}

/* -------------------------------------------------- markets and states */

function markets(c: Ctx): string {
  return (c.rules.markets ?? [])
    .map((m) => {
      const res = c.res(m.resource);
      const price = m.price.kind === "cost" ? `the ${res} cost printed on the card` : m.price.kind === "field" ? `its ${fieldLabel(c.snap, m.price.field)} in ${res}` : `${m.price.amount} ${res}`;
      const to = m.to ? c.zone(m.to) : (c.rules.zones.find((z) => z.role === "discard")?.name ?? "discard pile");
      const place = m.place === "top" ? "on top of " : m.place === "bottom" ? "on the bottom of " : m.place === "random" ? "at a random place in " : "into ";
      const phases = (m.phases ?? []).map(c.phase);
      return paragraphs(
        `### ${m.name}`,
        `${count(m.size, "card")} from the ${c.zone(m.deck)} ${m.size === 1 ? "lies" : "lie"} face up in the ${c.zone(m.row)}, for sale to everyone.`,
        bullets([
          `On your turn${phases.length ? `, in the ${list(phases, "or")} phase,` : ""} you may buy ${m.perTurn != null ? (m.perTurn === 1 ? "one of them" : `up to ${m.perTurn} of them`) : "any number of them"}. A card costs ${price}.`,
          `Put a card you buy ${place}your ${to}.`,
          m.refill === "atOnce" ? "Fill an empty place at once." : m.sweep ? "At the start of each turn, replace the whole row." : "Fill the empty places at the start of each turn.",
        ]),
      );
    })
    .join("\n\n");
}

function states(c: Ctx): string {
  const says = (abilities: Ability[] | undefined) => (abilities ?? []).map((a) => sentence(a.text?.trim() ? plainText(a.text) : describeAbility(a, c.d))).join(" ");
  return (c.rules.states ?? [])
    .map((s) => {
      const values = s.values ?? [];
      const start = values.length ? values[s.start ?? 0]?.name : String(s.start ?? 0);
      const by = s.advance?.by ?? 1;
      const range = [s.min != null ? `below ${s.min}` : "", s.max != null ? `above ${s.max}` : ""].filter(Boolean);
      const moves = s.advance && (values.length ? `It moves on ${by === 1 ? "to the next one" : `${by} places`} every ${s.advance.every}.` : `It goes ${by < 0 ? "down" : "up"} by ${Math.abs(by)} every ${s.advance.every}.`);
      return paragraphs(
        `### ${s.name}`,
        [s.description?.trim() ? sentence(plainText(s.description)) : "", start !== undefined ? `It starts at ${start}${!values.length && range.length ? `, and is never ${range.join(" or ")}` : ""}.` : "", moves, says(s.abilities)].filter(Boolean).join(" "),
        bullets(values.map((v) => `**${v.name}.** ${[v.description?.trim() ? sentence(plainText(v.description)) : "", says(v.abilities)].filter(Boolean).join(" ")}`.trim())),
      );
    })
    .join("\n\n");
}

/* ----------------------------------------------- cards, zones, numbers */

function types(c: Ctx): string {
  return c.snap.cardTypes
    .map((t) => {
      const r = t.data.restrictions;
      const zones = (r?.playZones ?? []).map(c.zone);
      const facts = [
        note(t),
        zones.length ? `Played to the ${list(zones, "or")}.` : "",
        t.data.afterPlay ? `After its effect it goes to the ${c.zone(t.data.afterPlay)}.` : "",
        r?.maxPlaysPerTurn != null ? `You may play ${count(r.maxPlaysPerTurn, "card")} of this kind each turn.` : "",
        t.data.playFace === "down" ? "It is played face down." : t.data.playFace === "choice" ? "You may play it face up or face down." : "",
      ].filter(Boolean);
      return paragraphs(`### ${t.name}`, facts.join(" "));
    })
    .join("\n\n");
}

function zones(c: Ctx): string {
  return bullets(
    c.rules.zones.map((z) => {
      const seen = z.visibility === "public" ? "Everyone can see its cards." : z.visibility === "owner" ? "Only you can see its cards." : "Nobody looks at its cards.";
      const role = { deck: "Where you draw from.", hand: "The cards you can play.", play: "Cards here are in play.", discard: "Used and destroyed cards go here.", other: "" }[z.role];
      return `**${z.name}.** ${[role, z.shared ? "All players share it." : "", seen, z.maxCards != null ? `It holds ${count(z.maxCards, "card")} at most${z.shared ? "" : " for each player"}.` : ""].filter(Boolean).join(" ")}`;
    }),
  );
}

function resources(c: Ctx): string {
  return bullets(
    c.resources.map((r) => {
      const { startingValue: s, minValue: lo, maxValue: hi, generation: g } = r.data;
      const own = note(r);
      return `**${r.name}.** ${[own, `You start with ${s}${hi != null ? ` and can have ${hi} at most` : ""}.`, lo < 0 ? `It can go down to ${lo}.` : "", g.perTurn ? `You gain ${g.perTurn} each turn, in the ${c.phase(g.phase)} phase.` : ""].filter(Boolean).join(" ")}`;
    }),
  );
}

function elements(c: Ctx): string {
  const { snap } = c;
  if (!snap.elements.length) return "";
  const labels = new Map((c.rules.elementDamage ?? []).map((e) => [e.label.toLowerCase(), e]));
  const rows = snap.elements.map((e) => {
    const by = new Map<string, string[]>();
    for (const [id, label] of Object.entries(e.data.relations ?? {})) {
      const n = named(snap.elements, [id])[0];
      if (n && label.trim()) by.set(label.trim(), [...(by.get(label.trim()) ?? []), n]);
    }
    const rel = [...by].map(([label, names]) => `${upper(label)} against ${list(names)}.`).join(" ");
    return `**${e.name}.** ${rel || (e.isDemo ? "" : note(e))}`.trim();
  });
  return paragraphs(`Cards can belong to ${list(snap.elements.map((e) => e.name), "or")}.`, rows.some((r) => !/^\*\*[^*]+\*\*$/.test(r)) ? bullets(rows) : "", labels.size > 0 && !snap.cardTypes.some((t) => t.data.abilities?.some((a) => a.combat)) ? "These change the damage cards deal to each other." : "");
}

function keywords(c: Ctx): string {
  return bullets(
    [...c.snap.keywords]
      .sort((a, b) => a.name.localeCompare(b.name))
      .map((k) => {
        const reminder = plainText(k.data.reminderText ?? "").trim();
        const own = reminder ? sentence(reminder) : note(k);
        const does = own || (k.data.behavior ?? []).map((a) => sentence(describeAbility(a, { ...c.d, params: k.data.parameters }))).join(" ");
        return `**${[k.name, ...(k.data.parameters ?? []).map((p) => (p.kind === "number" ? "N" : p.label))].join(" ")}.** ${does}`.trim();
      }),
  );
}

function other(c: Ctx): string {
  const { rules } = c;
  const word = (w: string | undefined, usual: string) => lower(w?.trim() || usual);
  return bullets([
    ...(rules.stateChecks ?? []).map((s) => (s.description.trim() ? sentence(s.description) : `A card in play with ${s.atOrBelow} ${fieldLabel(c.snap, s.field)} or less goes to the ${c.zone(s.moveTo)}.`)),
    rules.terms?.tapped?.trim() ? `**${upper(rules.terms.tapped.trim())}** means a card has been used this turn; turn it sideways to show it.` : `**Tapped** means a card has been used this turn; turn it sideways to show it.`,
    rules.faceDown?.enabled !== false && c.snap.cardTypes.some((t) => t.data.playFace) ? `Only its controller may look at a card that is ${word(rules.terms?.faceDown, "face down")}.${rules.faceDown?.reveal !== false ? " They may turn it up on their turn." : ""}` : "",
    rules.tokensVanish ? "Tokens are gone for good when they leave play." : "",
    "When a card says something different from these rules, the card is right.",
  ]);
}

const PARTS: Record<RulebookPart, (c: Ctx) => string> = {
  goal: (c) => (c.rules.winConditions.length === 1 ? win(c.rules.winConditions[0], c) : bullets(c.rules.winConditions.map((w) => win(w, c)))),
  teams: (c) => teamsText(c.snap),
  need,
  setup,
  turn,
  playing,
  board: (c) => boardText(c.snap),
  combat,
  markets,
  states,
  types,
  zones,
  resources,
  elements,
  keywords,
  other,
};
