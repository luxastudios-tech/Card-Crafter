// Plain-language text for abilities, shown under the editor and offered as
// card text: "When this card is played, if your opponent controls a Unit:
// deal 3 damage to one enemy Unit."
import type { Ability, CardFilter, Condition, Duration, KeywordParam, LibraryEffect, MemoryTest, Owner, SetupSnapshot, Step, TargetSpec, Trigger } from "../api/types";
import { ANY_ELEMENT, colorlessName } from "../api/types";
import { laneName, nearText } from "./board";
import { contestText } from "./contests";
import { secretPickText } from "./secretPick";
import { moreStepText } from "./describeSteps";
import { stateConditionText, stateName, stateTriggerText } from "./states";
import { keyWords } from "./stepKinds";

export interface DescribeContext {
  snap: SetupSnapshot;
  library: LibraryEffect[];
  /** Keyword parameters, for behaviors. */
  params?: KeywordParam[];
  /** Card names by id, for tokens. */
  cardNames?: Record<string, string>;
}

const nameOf = (list: { id: string; name: string }[], id: string | null | undefined, fallback: string) => list.find((x) => x.id === id)?.name ?? (id ? fallback : fallback);

export function fieldLabel(snap: SetupSnapshot, key: string): string {
  for (const t of snap.cardTypes) {
    const f = t.data.fields.find((x) => x.id === key);
    if (f) return f.label;
  }
  return key;
}

export const zoneName = (snap: SetupSnapshot, id: string | null | undefined) => snap.rules.zones.find((z) => z.id === id)?.name ?? (id || "a zone");
const resourceName = (snap: SetupSnapshot, id: unknown) => nameOf(snap.resources, String(id ?? ""), "a resource");
/** "Fire, Water or Earth (your pick)" for an element picked from a list. */
function chosenElements(snap: SetupSnapshot, list: unknown): string {
  const names = (Array.isArray(list) ? list : []).map((id) => (id === ANY_ELEMENT ? colorlessName(snap) : nameOf(snap.elements, String(id), "an element")));
  if (names.length === 0) return "an element (none ticked)";
  if (names.length === 1) return names[0];
  return `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]} (your pick)`;
}
export const elementName = (snap: SetupSnapshot, id: unknown): string =>
  id && typeof id === "object" && "$chooseElement" in id ? chosenElements(snap, (id as { $chooseElement: unknown }).$chooseElement) : id === ANY_ELEMENT ? "any element" : id === "all" ? "of every element" : nameOf(snap.elements, String(id ?? ""), "an element");
const keywordName = (snap: SetupSnapshot, id: unknown) => nameOf(snap.keywords, String(id ?? ""), "a keyword");
export const typeName = (snap: SetupSnapshot, id: unknown) => nameOf(snap.cardTypes, String(id ?? ""), "card");
export const phaseName = (snap: SetupSnapshot, id: string) => snap.rules.phases.find((p) => p.id === id)?.name ?? id;

const OWNERS: Record<Owner, [player: string, whose: string]> = {
  self: ["you", "your"],
  opponent: ["your opponent", "your opponent's"],
  any: ["a player", "a player's"],
  ally: ["a teammate", "a teammate's"],
  team: ["one of your team", "your team's"],
};
export const whose = (o: Owner | undefined, subject = false) => OWNERS[o ?? "self"][subject ? 0 : 1];

/** "a" or "an" (a Unit, an Ember, an Upgrade). */
export function article(word: string) {
  return /^(?:[aeio]|u(?!n[iy]|s[eu]|r[aeiou]))/i.test(word) ? "an" : "a";
}

function plural(n: number, word: string) {
  return n === 1 ? `1 ${word}` : `${n} ${word}s`;
}

export function comparison(c: "atLeast" | "atMost" | "exactly", n: number) {
  return c === "atLeast" ? `at least ${n}` : c === "atMost" ? `at most ${n}` : `exactly ${n}`;
}

/** A parameter value as words: numbers, keyword values and card values. */
export function valueText(v: unknown, ctx: DescribeContext, refs: Record<string, string> = {}): string {
  if (v && typeof v === "object" && !Array.isArray(v)) {
    const o = v as Record<string, unknown>;
    if (typeof o.$param === "string") {
      const p = ctx.params?.find((x) => x.key === o.$param);
      return `[${p?.label || o.$param}]`;
    }
    if (typeof o.$field === "string") {
      const of = typeof o.of === "string" ? o.of : "this";
      return `${possessive(refText(of, ctx, refs))} ${fieldLabel(ctx.snap, o.$field)}`;
    }
    if (o.$excess) return "the excess damage";
    if (o.$damage) return "the damage dealt";
    if (typeof o.$result === "string") return `the ${keyWords(o.$result)} result`;
    if (typeof o.$memory === "string") return `the remembered ${keyWords(o.$memory)}`;
    if (typeof o.$state === "string") return `the ${stateName(ctx.snap, o.$state)}`;
    if (typeof o.$x === "string") return o.$x === "ability" || o.$x === "this" ? "X" : `${possessive(refText(o.$x, ctx, refs))} X`;
    if (o.$count && typeof o.$count === "object") {
      const f = o.$count as CardFilter;
      const noun = f.cardTypeId ? typeName(ctx.snap, f.cardTypeId) : "card";
      const text = filterText(f, ctx, { min: 0, max: 0 }, "all", refs).replace(/^each /, "");
      const i = text.indexOf(noun);
      return `the number of ${i < 0 ? text : `${text.slice(0, i)}${noun}s${text.slice(i + noun.length)}`}`;
    }
    if (typeof o.$counters === "string") {
      const of = typeof o.of === "string" ? o.of : "this";
      return `the number of ${o.$counters} counters on ${refText(of, ctx, refs)}`;
    }
  }
  return v === undefined || v === null ? "?" : String(v);
}

function possessive(s: string) {
  if (s === "you") return "your";
  return s.endsWith("s") ? `${s}'` : `${s}'s`;
}

/** " matching the remembered element". */
function memoryText(m: MemoryTest): string {
  return m.sameName ? ` that is a copy of the remembered ${keyWords(m.key)}` : ` matching the remembered ${keyWords(m.key)}`;
}

function filterText(f: CardFilter | undefined, ctx: DescribeContext, count?: { min: number; max: number }, chooser?: string, refs: Record<string, string> = {}): string {
  const snap = ctx.snap;
  const noun = f?.cardTypeId ? typeName(snap, f.cardTypeId) : "card";
  const bits: string[] = [];
  if (f?.tag) bits.push(f.tag);
  if (f?.elementId) bits.push(elementName(snap, f.elementId));
  const owner = f?.owner;
  const adj = owner === "opponent" ? "enemy " : "";
  let qty = "one";
  let many = false;
  if (chooser === "all") {
    qty = "each";
  } else if (count) {
    if (count.min === count.max) {
      qty = count.max === 1 ? "one" : String(count.max);
      many = count.max !== 1;
    } else {
      qty = count.min === 0 ? `up to ${count.max}` : `${count.min} to ${count.max}`;
      many = count.max !== 1;
    }
  }
  if (chooser === "random") qty = many ? `${qty} random` : "a random";
  let s = `${qty} ${adj}${bits.length ? bits.join(" ") + " " : ""}${noun}${many ? "s" : ""}`;
  const zone = f?.zone && snap.rules.zones.find((z) => z.id === f.zone);
  const isPlay = zone ? zone.role === "play" : !f?.zone;
  if (owner === "self") s += isPlay ? " you control" : ` in your ${zoneName(snap, f?.zone)}`;
  else if (owner === "ally" || owner === "team") s += isPlay ? ` ${owner === "ally" ? "a teammate" : "your team"} controls` : ` in ${whose(owner)} ${zoneName(snap, f?.zone)}`;
  else if (f?.zone && !isPlay) s += ` in ${owner === "opponent" ? "their" : "a"} ${zoneName(snap, f.zone)}`;
  if (f?.keywordId) s += ` with ${keywordName(snap, f.keywordId)}`;
  if (f?.field) s += ` with ${comparison(f.field.comparison, f.field.value)} ${fieldLabel(snap, f.field.field)}`;
  if (f?.tapped !== undefined) s = s.replace(/^(\S+ )/, `$1${f.tapped ? "tapped" : "untapped"} `);
  if (f?.faceDown !== undefined) s += f.faceDown ? " that is face down" : " that is face up";
  if (f?.flipped !== undefined) s += f.flipped ? " showing its back side" : " showing its front";
  if (f?.memory) s += memoryText(f.memory);
  if (f?.near) s += nearText(f.near, snap, refText(f.near.of, ctx, refs));
  if (f?.lane) s += ` in ${laneName(snap, f.lane)}`;
  if (f?.excludeSelf) s += " other than this card";
  if (f?.top) s += ` among the top ${f.top === 1 ? "card" : `${f.top} cards`}`;
  if (f?.exclude?.length) s += ` not chosen for ${f.exclude.map((k) => `"${k}"`).join(" or ")}`;
  if (f?.cardId) s = `${qty} copy of ${ctx.cardNames?.[f.cardId] ?? "a card"}`;
  if (f?.condition) s += ` (only if ${conditionText(f.condition, ctx, refs)})`;
  return s;
}

export function targetText(t: TargetSpec, ctx: DescribeContext): string {
  if (t.kind === "player") {
    if (t.chooser === "all" && t.player === "ally") return "each teammate";
    if (t.chooser === "all" && t.player === "team") return "your whole team";
    if (t.chooser === "all" && (t.player ?? "any") === "any") return "each player";
    return whose(t.player ?? "any", true);
  }
  return filterText(t.filter, ctx, t.count ?? { min: 1, max: 1 }, t.chooser);
}

export function refText(ref: string | undefined, _ctx: DescribeContext, refs: Record<string, string>): string {
  switch (ref) {
    case undefined:
    case "this":
      return "this card";
    case "controller":
      return "you";
    case "opponent":
      return "your opponent";
    case "yourAllies":
      return "your teammates";
    case "yourTeam":
      return "your whole team";
    case "trigger":
      return "that card";
    case "triggerPlayer":
      return "that player";
    case "each":
      return refs.each ?? "it";
    case "candidate":
      return "it";
    default:
      if (ref.startsWith("memory:")) return `the remembered ${keyWords(ref.slice(7))}`;
      return refs[ref] ?? ref;
  }
}

function sourceText(s: { who?: string; cardTypeId?: string; elementId?: string; keywordId?: string; tag?: string; memory?: MemoryTest } | undefined, ctx: DescribeContext): string {
  const who = s?.who ?? "this";
  if (who === "this") return "this card";
  const noun = s?.cardTypeId ? typeName(ctx.snap, s.cardTypeId) : "card";
  const bits = [s?.elementId ? elementName(ctx.snap, s.elementId) : "", s?.tag?.trim() ?? "", noun].filter(Boolean).join(" ");
  const kw = (s?.keywordId ? ` with ${keywordName(ctx.snap, s.keywordId)}` : "") + (s?.memory ? memoryText(s.memory) : "");
  if (who === "mine") return `one of your ${bits}s${kw}`;
  if (who === "opponents") return `an enemy ${bits}${kw}`;
  if (who === "allies") return `one of a teammate's ${bits}s${kw}`;
  if (who === "team") return `one of your team's ${bits}s${kw}`;
  return `${article(bits)} ${bits}${kw}`;
}

export function triggerText(t: Trigger, ctx: DescribeContext): string {
  const snap = ctx.snap;
  switch (t.event) {
    case "played":
      return `When ${sourceText(t.source, ctx)} is played`;
    case "entersZone":
      return `When ${sourceText(t.source, ctx)} enters ${t.zone ? `the ${zoneName(snap, t.zone)}` : "a zone"}`;
    case "leavesZone":
      return `When ${sourceText(t.source, ctx)} leaves ${t.zone ? `the ${zoneName(snap, t.zone)}` : "a zone"}`;
    case "bought":
      return `When ${sourceText(t.source, ctx)} is bought`;
    case "drawn":
      return `When ${sourceText(t.source, ctx)} is drawn`;
    case "destroyed":
      return `When ${sourceText(t.source, ctx)} is destroyed`;
    case "turnedFaceUp":
      return `When ${sourceText(t.source, ctx)} is turned face up`;
    case "flipped":
      return `When ${sourceText(t.source, ctx)} flips${t.toBack === true ? " to its back side" : t.toBack === false ? " to its front" : ""}`;
    case "turnStarts":
      return `At the start of ${t.whose === "any" ? "each" : whose(t.whose)} turn`;
    case "turnEnds":
      return `At the end of ${t.whose === "any" ? "each" : whose(t.whose)} turn`;
    case "phaseStarts":
      return `At the start of ${t.whose === "any" ? "each" : whose(t.whose)} ${phaseName(snap, t.phase)} phase`;
    case "valueChanged":
      return `When ${possessive(sourceText(t.source, ctx))} ${fieldLabel(snap, t.field)} changes`;
    case "counterChanged": {
      const what = t.name ? `${t.name} counters` : "counters";
      const how = t.added === true ? "are put on" : t.added === false ? "are removed from" : "change on";
      return `When ${what} ${how} ${sourceText(t.source, ctx)}`;
    }
    case "dealsDamage":
      return `When ${sourceText(t.source, ctx)} deals damage${t.to === "cards" ? " to a card" : t.to === "players" ? " to a player" : ""}`;
    case "damaged":
      return `When ${sourceText(t.source, ctx)} is dealt damage`;
    case "attacks":
      return `When ${sourceText(t.source, ctx)} attacks`;
    case "blocks":
      return `When ${sourceText(t.source, ctx)} blocks`;
    case "blocked":
      return `When ${sourceText(t.source, ctx)} is blocked`;
    case "movedOnBoard":
      return `When ${sourceText(t.source, ctx)} moves on the board`;
    case "resourceChanged":
      return `When ${whose(t.whose)} ${resourceName(snap, t.resourceId)} changes`;
    case "stateChanged":
      return stateTriggerText(t, snap);
    case "activated":
      return `${t.fromFaceDown ? "While face down or up, activate" : "Activate"}${t.zone ? ` from the ${zoneName(snap, t.zone)}` : ""}${t.speed === "response" ? " (also in response)" : ""}${t.oncePerTurn ? " (once per turn)" : ""}`;
    case "ongoing":
      return `While this card is in ${t.zone ? `the ${zoneName(snap, t.zone)}` : "play"}`;
  }
}

export function conditionText(c: Condition, ctx: DescribeContext, refs: Record<string, string> = {}): string {
  const snap = ctx.snap;
  const subj = (s?: string) => refText(s, ctx, refs);
  switch (c.type) {
    case "all":
      // A nested "any" inside "all" (or the other way round) is put in
      // parentheses so the words keep the grouping.
      return c.conditions.map((x) => (x.type === "any" && x.conditions.length > 1 ? `(${conditionText(x, ctx, refs)})` : conditionText(x, ctx, refs))).join(" and ") || "always";
    case "any":
      return c.conditions.map((x) => (x.type === "all" && x.conditions.length > 1 ? `(${conditionText(x, ctx, refs)})` : conditionText(x, ctx, refs))).join(" or ") || "never";
    case "not":
      return `not (${conditionText(c.condition, ctx, refs)})`;
    case "resourceCost":
      return c.amount === null ? `you pay its ${resourceName(snap, c.resourceId)} cost` : `you pay ${c.amount} ${resourceName(snap, c.resourceId)}`;
    case "resourceAtLeast":
      return `you have at least ${c.amount} ${resourceName(snap, c.resourceId)}`;
    case "cardCount": {
      const zone = snap.rules.zones.find((z) => z.id === c.zone);
      const noun = [c.elementId ? elementName(snap, c.elementId) : "", c.cardTypeId ? typeName(snap, c.cardTypeId) : "card"].filter(Boolean).join(" ");
      const withKw = c.keywordId ? ` with ${keywordName(snap, c.keywordId)}` : "";
      if (zone?.role === "play" && c.comparison === "atLeast" && c.count === 1) {
        const who = c.owner === "opponent" ? "your opponent controls" : c.owner === "any" ? "anyone controls" : c.owner === "ally" ? "a teammate controls" : c.owner === "team" ? "your team controls" : "you control";
        return `${who} ${article(noun)} ${noun}${withKw}`;
      }
      return `${whose(c.owner)} ${zoneName(snap, c.zone)} has ${comparison(c.comparison, c.count)} ${noun}${c.count === 1 ? "" : "s"}${withKw}`;
    }
    case "valueCompare":
      return `${possessive(subj(c.subject))} ${fieldLabel(snap, c.field)} is ${comparison(c.comparison, c.value)}`;
    case "hasKeyword":
      return `${subj(c.subject)} has ${keywordName(snap, c.keywordId)}`;
    case "hasTag":
      return `${subj(c.subject)} is tagged ${c.tag.trim() || "…"}`;
    case "hasElement":
      return `${subj(c.subject)} is ${elementName(snap, c.elementId)}`;
    case "inZone":
      return `${subj(c.subject)} is in the ${zoneName(snap, c.zone)}`;
    case "turnOf":
      return c.owner === "any" ? "it is anyone's turn" : `it is ${whose(c.owner)} turn`;
    case "phaseIs":
      return `it is the ${phaseName(snap, c.phase)} phase`;
    case "counters":
      return `${subj(c.subject)} has ${comparison(c.comparison, c.count)} ${c.name} counters`;
    case "cardState": {
      const word =
        c.state === "tapped"
          ? c.value === false
            ? "untapped"
            : "tapped"
          : c.state === "flipped"
            ? c.value === false
              ? "showing its front"
              : "showing its back side"
            : c.value === false
              ? "face up"
              : "face down";
      return `${subj(c.subject)} is ${word}`;
    }
    case "poolAtLeast":
      return `you have at least ${c.amount} ${c.elementId === ANY_ELEMENT ? colorlessName(snap) : elementName(snap, c.elementId)} in your pool`;
    case "elementRelation":
      return `${subj(c.from)} is "${c.label}" against ${c.to ? subj(c.to) : "the target"}`;
    case "placeOn":
      return `it is placed on ${filterText(c.filter, ctx)}`;
    case "materials": {
      const to = c.to ? `, sent to ${snap.rules.zones.find((z) => z.id === c.to)?.name ?? c.to}` : "";
      return `you give up ${c.count} ${c.count === 1 ? "material" : "materials"}: ${filterText({ ...c.filter, owner: "self" }, ctx)}${to}`;
    }
    case "result":
      return `the ${keyWords(c.key)} result is ${comparison(c.comparison, c.value)}`;
    case "remembers":
      return c.value === undefined ? `this card remembers a ${keyWords(c.key)}` : `the remembered ${keyWords(c.key)} is ${comparison(c.comparison ?? "atLeast", c.value)}`;
    case "matchesMemory":
      return `${subj(c.subject)} ${c.sameName ? "is a copy of" : "matches"} the remembered ${keyWords(c.key)}`;
    case "matchState":
      return stateConditionText(c, snap, comparison);
    case "matching": {
      const n = c.count;
      const text = filterText(c.filter, ctx, { min: n, max: n }, undefined, refs).replace(/^(one|\d+) /, "");
      return n === 0 && c.comparison === "exactly" ? `there is no ${filterText(c.filter, ctx, undefined, undefined, refs).replace(/^one /, "")}` : `there ${n === 1 ? "is" : "are"} ${comparison(c.comparison ?? "atLeast", n)} ${text}`;
    }
    case "custom":
      return c.description || "a custom condition holds";
  }
}

function durationText(d: unknown): string {
  const x = d as Duration | undefined;
  switch (x?.type) {
    case "endOfTurn":
      return " until end of turn";
    case "endOfPhase":
      return " until end of phase";
    case "turns":
      return x.turns === 1 ? " for 1 turn" : ` for ${x.turns} turns`;
    case "whileSourceInZone":
      return " while this card stays where it is";
    default:
      return "";
  }
}

function playerVerb(subject: string, verb: string, third: string) {
  return subject === "you" ? `you ${verb}` : `${subject} ${third}`;
}

export function stepText(s: Step, ctx: DescribeContext, refs: Record<string, string>, defaultTarget?: (effect: string) => string): string {
  const snap = ctx.snap;
  if (s.do === "if") {
    const then = stepsText(s.then, ctx, refs, defaultTarget);
    const other = s.else && s.else.length ? `; otherwise ${stepsText(s.else, ctx, refs, defaultTarget)}` : "";
    return `if ${conditionText(s.condition, ctx, refs)}, ${then}${other}`;
  }
  if (s.do === "forEach") {
    return `for each of ${refText(s.target, ctx, refs)}: ${stepsText(s.steps, ctx, { ...refs, each: "it" }, defaultTarget)}`;
  }
  if (s.do === "coinFlip") {
    return `flip a coin: if heads, ${stepsText(s.heads, ctx, refs, defaultTarget)}; if tails, ${stepsText(s.tails, ctx, refs, defaultTarget)}`;
  }
  if (s.do === "may") {
    const cost = costParts(s.cost, ctx);
    const yes = stepsText(s.steps, ctx, refs, defaultTarget);
    const verbs = [cost.length ? `pay ${cost.join(" and ")}` : "", s.cost?.tap ? "tap this card" : ""].filter(Boolean);
    const head = verbs.length ? `you may ${verbs.join(" and ")}; if you do, ${yes}` : `you may ${yes}`;
    const no = s.else && s.else.length ? `; if you don't, ${stepsText(s.else, ctx, refs, defaultTarget)}` : "";
    return head + no;
  }
  if (s.do === "chooseOne") {
    const who = s.chooser === "opponent" ? "your opponent chooses one" : s.chooser === "random" ? "one at random" : "choose one";
    const opts = s.options.map((o) => `"${o.label}": ${stepsText(o.steps, ctx, refs, defaultTarget)}`);
    return `${who} — ${opts.join("; or ")}`;
  }
  if (s.do === "bid" || s.do === "vote") return contestText(s, ctx, refs, (steps, inside) => stepsText(steps, ctx, inside, defaultTarget));
  if (s.do === "secretPick") {
    const filter = s.pick.kind === "card" && s.pick.filter && Object.keys(s.pick.filter).length ? filterText(s.pick.filter, ctx, { min: 1, max: 1 }, undefined, refs) : "";
    return secretPickText(s, refs, filter, (steps, inside) => stepsText(steps, ctx, inside, defaultTarget));
  }
  if (s.do !== "effect") return moreStepText(s, ctx, refs, (steps) => stepsText(steps, ctx, refs, defaultTarget));
  const info = ctx.library.find((e) => e.id === s.effect);
  const p = s.params ?? {};
  const v = (k: string) => valueText(p[k] ?? info?.params.find((x) => x.key === k)?.default, ctx, refs);
  const fallbackRef = defaultTarget?.(s.effect) ?? (info?.targets === "players" ? "controller" : "this");
  const t = refText(s.target ?? fallbackRef, ctx, refs);
  const dur = durationText(p.duration);
  switch (s.effect) {
    case "cardforge.damage": {
      const by = typeof p.dealtBy === "string" && p.dealtBy ? `${refText(p.dealtBy, ctx, refs)} deals` : "deal";
      const trample = p.excessToController ? " (damage past lethal hits its controller)" : "";
      const text = p.resource && !p.field ? `${by} ${v("amount")} damage to ${possessive(t)} ${resourceName(snap, p.resource)}` : `${by} ${v("amount")} damage to ${t}`;
      return text + trample;
    }
    case "cardforge.heal":
      return `restore ${v("amount")} ${p.resource ? resourceName(snap, p.resource) : p.field ? fieldLabel(snap, String(p.field)) : ""} to ${t}`.replace("  ", " ");
    case "cardforge.modify-value": {
      const n = valueText(p.amount, ctx, refs);
      const sign = typeof p.amount === "number" && p.amount >= 0 ? "+" : "";
      return `give ${t} ${sign}${n} ${fieldLabel(snap, String(p.field ?? ""))}${dur}`;
    }
    case "cardforge.set-value":
      return `set ${possessive(t)} ${fieldLabel(snap, String(p.field ?? ""))} to ${v("value")}${dur}`;
    case "cardforge.modify-cost": {
      const what = p.resource ? resourceName(snap, p.resource) : p.element ? elementName(snap, p.element) : "";
      const amount = `${v("amount")}${what ? " " + what : ""} ${p.mode === "increase" ? "more" : "less"}`;
      if (/^(you|your opponent|each opponent|players?|the player)/.test(t) || /player/.test(t)) {
        const uses = p.uses === undefined ? 1 : Number(p.uses);
        const which = p.cardType ? `${typeName(snap, String(p.cardType))} card` : "card";
        const cards = uses === 0 ? `${which}s ${possessive(t)} play` : uses === 1 ? `the next ${which} ${t} play` : `the next ${uses} ${which}s ${t} play`;
        return `${cards} cost${uses === 1 ? "s" : ""} ${amount}${dur}`;
      }
      return `${t} cost${t === "this card" || /^one /.test(t) ? "s" : ""} ${amount}${dur}`;
    }
    case "cardforge.combat-trait": {
      const what: Record<string, string> = { doubleStrike: "combat damage first and again with the others", attacksAtOnce: "", staysUntapped: "" };
      const one = t === "this card" || t === "that card" || t === "it" || /^(one|a) /.test(t);
      if (p.trait === "attacksAtOnce") return `${t} can attack on the turn ${one ? "it arrives" : "they arrive"}${dur}`;
      if (p.trait === "staysUntapped") return `attacking doesn't tap ${t}${dur}`;
      return `${t} ${one ? "deals" : "deal"} ${what[String(p.trait)] ?? "combat damage first"}${dur}`;
    }
    case "cardforge.draw": {
      const n = Number(p.count ?? 1);
      const count = typeof p.count === "object" ? `${v("count")} cards` : plural(n, "card");
      return playerVerb(t, `draw ${count}`, `draws ${count}`);
    }
    case "cardforge.discard":
      return info?.targets && /you|opponent|player/.test(t) && !/card/.test(t) ? playerVerb(t, `discard ${v("count")} at random`, `discards ${v("count")} at random`) : `discard ${t}`;
    case "cardforge.move":
      return `${p.side === "you" ? "put" : "move"} ${t} ${p.side === "you" ? "into" : "to"} ${p.side === "you" ? "your" : p.side === "controller" ? "its controller's" : "its owner's"} ${zoneName(snap, String(p.to ?? ""))}${p.position && p.position !== "top" ? ` (${p.position})` : ""}${p.order === "chooser" ? " in any order" : ""}`;
    case "cardforge.destroy":
      return `destroy ${t}`;
    case "cardforge.sacrifice":
      return `sacrifice ${t}`;
    case "cardforge.attach":
      return `attach ${t} to ${refText(String(p.onto ?? ""), ctx, refs)}`;
    case "cardforge.detach":
      return `detach ${t}`;
    case "cardforge.summon":
      return `summon ${t}${p.to ? ` to the ${zoneName(snap, String(p.to))}` : ""}`;
    case "cardforge.play-card": {
      const who = p.playedBy === "opponent" ? "your opponent" : p.playedBy === "owner" ? "its owner" : "you";
      return `play ${t}${p.to ? ` to the ${zoneName(snap, String(p.to))}` : ""} as if ${who} played it${p.payCosts ? ", paying its costs" : " for free"}`;
    }
    case "cardforge.create-token": {
      const n = Number(p.count ?? 1);
      const card = ctx.cardNames?.[String(p.card)] ?? "a card";
      return `create ${n === 1 ? "a" : n} ${card} token${n === 1 ? "" : "s"} for ${t}`;
    }
    case "cardforge.add-keyword": {
      const values = p.values && typeof p.values === "object" ? Object.values(p.values as Record<string, unknown>).map((x) => valueText(x, ctx, refs)) : [];
      return `give ${t} ${keywordName(snap, p.keyword)}${values.length ? " " + values.join(" ") : ""}${dur}`;
    }
    case "cardforge.remove-keyword":
      return `${t} loses ${keywordName(snap, p.keyword)}${dur}`;
    case "cardforge.modify-resource":
    case "cardforge.modify-pool": {
      const el =
        p.element && typeof p.element === "object" && "$element" in (p.element as object)
          ? (() => {
              const of = String((p.element as { $element: string }).$element);
              return of === "this" ? "of this card's element" : `of ${possessive(refText(of, ctx, refs))} element`;
            })()
          : s.effect === "cardforge.modify-pool" && p.element === ANY_ELEMENT
            ? colorlessName(snap)
            : elementName(snap, p.element);
      const what = s.effect === "cardforge.modify-pool" ? `${el} in their pool` : resourceName(snap, p.resource);
      const amount = v("amount");
      if (p.mode === "set") return `set ${possessive(t)} ${what} to ${amount}`;
      if (p.mode === "subtract") return playerVerb(t, `lose ${amount} ${what}`, `loses ${amount} ${what}`).replace("their pool", t === "you" ? "your pool" : "their pool");
      return playerVerb(t, `gain ${amount} ${what}`, `gains ${amount} ${what}`).replace("their pool", t === "you" ? "your pool" : "their pool");
    }
    case "cardforge.shuffle":
      return `shuffle ${possessive(t)} ${zoneName(snap, String(p.zone ?? ""))}`;
    case "cardforge.tap":
      return `${p.mode === "untap" ? "untap" : "tap"} ${t}`;
    case "cardforge.turn-face":
      return `turn ${t} face ${p.side === "up" ? "up" : "down"}`;
    case "cardforge.flip":
      return p.side === "back" ? `flip ${t} to ${/^(this card|it$)/.test(t) ? "its" : "their"} back side` : p.side === "front" ? `flip ${t} to ${/^(this card|it$)/.test(t) ? "its" : "their"} front` : `flip ${t} over`;
    case "cardforge.extra-turn": {
      const n = Number(p.count ?? 1);
      const what = n === 1 ? "an extra turn" : `${n} extra turns`;
      return playerVerb(t, `take ${what} after this one`, `takes ${what} after this one`);
    }
    case "cardforge.extra-phase": {
      const n = Number(p.count ?? 1);
      const what = `${n === 1 ? "an extra" : `${n} extra`} ${phaseName(snap, String(p.phase ?? ""))} ${n === 1 ? "phase" : "phases"}`;
      return `after this phase, have ${what}`;
    }
    case "cardforge.go-to-phase":
      return p.phase ? `go to the ${phaseName(snap, String(p.phase))} phase` : "end the turn";
    case "cardforge.negate": {
      const kind = p.cardType ? `${typeName(snap, p.cardType)} ` : "";
      const whose = p.whose === "any" ? "the" : "an opponent's";
      const move = p.moveTo ? ` and put its card in the ${zoneName(snap, String(p.moveTo))}` : "";
      return `negate ${whose} ${kind}ability this responds to${move}`;
    }
    case "cardforge.become-copy": {
      const model = p.of ? refText(String(p.of), ctx, refs) : ctx.cardNames?.[String(p.card)] ?? "a card";
      return `${t} become${/^(this card|one |it$)/.test(t) ? "s" : ""} a copy of ${model} until ${/^(this card|one |it$)/.test(t) ? "it leaves" : "they leave"} its zone`;
    }
    case "cardforge.copy-ability":
      return "copy the ability this responds to (you control the copy)";
    case "cardforge.replace": {
      const would = p.when === "leavesPlay" ? "leave play" : p.when === "discarded" ? "be discarded" : "be destroyed";
      const instead = p.instead ? `put ${t === "this card" ? "it" : "them"} in ${t === "this card" ? "its" : "their"} owner's ${zoneName(snap, String(p.instead))} instead` : `${t === "this card" ? "it stays" : "they stay"} in play instead, with damage removed, tapped`;
      return `${p.once ? "the next time" : "if"} ${t} would ${would}, ${instead}${dur}`;
    }
    case "cardforge.playable": {
      const after = p.afterPlay ? `; once played, put it in its owner's ${zoneName(snap, String(p.afterPlay))}` : "";
      return `${t} can be played from where ${/s$/.test(t) && !/^this/.test(t) ? "they are" : "it is"}${dur}${after}`;
    }
    case "cardforge.mill": {
      const n = typeof p.count === "object" ? v("count") : String(Number(p.count ?? 1));
      const from = p.from ? zoneName(snap, String(p.from)) : "deck";
      const to = p.to ? zoneName(snap, String(p.to)) : "discard pile";
      const cards = n === "1" ? "the top card" : `the top ${n} cards`;
      return playerVerb(t, `put ${cards} of your ${from} into your ${to}`, `puts ${cards} of their ${from} into their ${to}`);
    }
    case "cardforge.reveal":
      return `reveal ${t}`;
    case "cardforge.protect": {
      const from = p.from === "anyone" ? "" : " by your opponents";
      const n = Number(p.amount ?? 0);
      const is = /^(this card|one |it$)/.test(t) ? "is" : "are";
      let what: string;
      if (p.protection === "indestructible") what = `${t} can't be destroyed${from ? " by your opponents' effects" : ""}${p.statLethal ? " (lowering its stats to lethal still destroys it)" : ""}`;
      else if (p.protection === "preventDamage") {
        const amount = typeof p.amount === "object" ? v("amount") : String(n);
        what = n === 0 && typeof p.amount !== "object"
          ? `prevent all damage to ${t}${from ? " from your opponents" : ""}`
          : p.shield
            ? `prevent the next ${amount} damage to ${t}${from ? " from your opponents" : ""}`
            : `${t} take${is === "is" ? "s" : ""} ${amount} less damage each time${from ? " from your opponents" : ""}`;
      } else what = `${t} can't be targeted${from}`;
      return `${what}${dur}`;
    }
    case "cardforge.gain-control":
      return `${p.to === "opponent" ? "your opponent gains" : "gain"} control of ${t}${dur}`;
    case "cardforge.restrict":
      if (p.what === "beBlocked") {
        const k = typeof p.unlessKeyword === "string" && p.unlessKeyword ? snap.keywords.find((x) => x.id === p.unlessKeyword)?.name ?? "a keyword" : null;
        return `${t} can't be blocked${k ? ` except by cards with ${k}` : ""}${dur}`;
      }
      return `${t} can't ${p.what === "block" ? "block" : "attack"}${dur}`;
    case "cardforge.trample":
      return `damage ${t} deal${/^(this card|one |it$)/.test(t) ? "s" : ""} past lethal to a card also hits its controller's ${resourceName(snap, String(p.resource ?? ""))}${dur}`;
    case "cardforge.counter": {
      const n = Number(p.amount);
      return n < 0 ? `remove ${-n} ${p.name} counter${n === -1 ? "" : "s"} from ${t}` : `put ${v("amount")} ${p.name} counter${n === 1 ? "" : "s"} on ${t}`;
    }
    default: {
      const name = info?.name ?? s.effect;
      const shown = Object.entries(p)
        .slice(0, 4)
        .map(([k, x]) => `${info?.params.find((q) => q.key === k)?.label ?? k} ${valueText(x, ctx, refs)}`);
      const on = info && info.targets !== "none" && s.target ? ` on ${t}` : "";
      return `${name}${on}${shown.length ? ` (${shown.join(", ")})` : ""}`;
    }
  }
}

function stepsText(steps: Step[], ctx: DescribeContext, refs: Record<string, string>, defaultTarget?: (effect: string) => string): string {
  if (steps.length === 0) return "do nothing";
  return steps.map((s) => stepText(s, ctx, refs, defaultTarget)).join(", then ");
}

function costParts(cost: Ability["cost"], ctx: DescribeContext): string[] {
  const parts: string[] = [];
  for (const [id, n] of Object.entries(cost?.resources ?? {})) if (n) parts.push(`${n} ${resourceName(ctx.snap, id)}`);
  for (const [id, n] of Object.entries(cost?.elements ?? {})) if (n) parts.push(`${n} ${elementName(ctx.snap, id)}`);
  return parts;
}

function costText(a: Ability, ctx: DescribeContext): string {
  const parts = costParts(a.cost, ctx);
  const pay = parts.length ? `pay ${parts.join(" and ")}` : "";
  const all = [pay, a.cost?.tap ? "tap this card" : ""].filter(Boolean);
  return all.length ? ` (${all.join(", ")})` : "";
}

function limitText(l: Ability["limit"]): string {
  if (!l) return "";
  const n = l.count ?? 1;
  const times = n === 1 ? "once" : n === 2 ? "twice" : `${n} times`;
  return ` (${times} per ${l.per === "game" ? "game" : "turn"}${l.byName ? " for all copies" : ""})`;
}

/** The whole ability as one sentence. */
export function describeAbility(a: Ability, ctx: DescribeContext): string {
  const refs: Record<string, string> = {};
  for (const t of a.targets ?? []) refs[t.key] = targetText(t, ctx);
  const where = a.worksIn && a.trigger.event !== "activated" && a.trigger.event !== "ongoing" ? ` while this card is in the ${zoneName(ctx.snap, a.worksIn)}` : "";
  const head = triggerText(a.trigger, ctx) + where + (a.trigger.event === "activated" ? costText(a, ctx) : "") + limitText(a.limit);
  const cond = a.condition ? `, if ${conditionText(a.condition, ctx, refs)}` : "";
  const body = stepsText(a.steps, ctx, refs) + (a.tapAfter ? ", then tap this card" : "");
  return `${head}${cond}: ${body}.`;
}
