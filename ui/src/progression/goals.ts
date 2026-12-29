// Words, defaults and tidying for currencies, looks, achievements and
// quests. No React here, so it is easy to test.
import type { Currency, FrontEnd, GameRules, SetupSnapshot } from "../api/types";
import { DEFAULT_CURRENCY, amount } from "../packs/ShopSettings";
import type { CardPick, DeckStyle, Goal, GoalKind, Look, LookKind, Outline, OutlineShape, Price, ProgressView, ProgressionRules, QuestRules, Reward } from "./goalTypes";
import { tidyTournament } from "./tournaments";

export const MAX_REWARDS = 10;
export const MAX_ACTIVE_QUESTS = 10;
export const NO_QUESTS: QuestRules = { enabled: false, perDay: 3, perWeek: 2 };

export const LOOK_KINDS: { kind: LookKind; one: string; many: string; about: string }[] = [
  { kind: "avatar", one: "Avatar", many: "Avatars", about: "A picture for the player's profile." },
  { kind: "outline", one: "Outline", many: "Outlines", about: "Drawn around the player's avatar, wherever it shows. Pick a shape and colors, or use a picture of your own with a see-through middle." },
  { kind: "deckBox", one: "Deck box", many: "Deck boxes", about: "Shown with the deck, and next to the player's name at the table." },
  { kind: "sleeve", one: "Sleeves", many: "Sleeves", about: "A colored edge around every card of the deck. With a picture, the picture is the sleeve's back." },
  { kind: "cardBack", one: "Card back", many: "Card backs", about: "The picture on the deck's face-down cards." },
  { kind: "playmat", one: "Playmat", many: "Playmats", about: "A picture under the player's half of the table." },
  { kind: "table", one: "Table design", many: "Table designs", about: "One of the table looks made in the Front End tab, picked in the player's settings." },
];
export const lookKind = (k: LookKind) => LOOK_KINDS.find((x) => x.kind === k)!;

export const OUTLINE_SHAPES: { shape: OutlineShape; name: string }[] = [
  { shape: "metal", name: "Metal ring" },
  { shape: "solid", name: "Plain ring" },
  { shape: "double", name: "Two rings" },
  { shape: "beads", name: "Beads" },
  { shape: "rope", name: "Rope" },
  { shape: "rays", name: "Sun rays" },
  { shape: "flames", name: "Flames" },
  { shape: "laurel", name: "Laurel" },
  { shape: "gems", name: "Gems" },
];
/** As in the core (`Outline::default`). */
export const OUTLINE: Outline = { shape: "metal", color2: "#ffe9b0", width: 8, scale: 130, glow: false, motion: "none" };
export const outlineOf = (l: Pick<Look, "outline">): Outline => ({ ...OUTLINE, ...l.outline });
/** The outline a player wears, if the game still has it. */
export const outlineLook = (rules: GameRules, id: string | undefined): Look | undefined => (id ? rules.progression?.looks?.find((l) => l.id === id && l.kind === "outline") : undefined);

/** The parts of a deck's style with the kind of look each takes. */
export const STYLE_SLOTS: { slot: keyof DeckStyle; kind: LookKind; label: string }[] = [
  { slot: "box", kind: "deckBox", label: "Deck box" },
  { slot: "sleeve", kind: "sleeve", label: "Sleeves" },
  { slot: "back", kind: "cardBack", label: "Card back" },
  { slot: "mat", kind: "playmat", label: "Playmat" },
];

export const GOAL_KINDS: { kind: GoalKind; label: string; count: string }[] = [
  { kind: "win", label: "Win matches", count: "Wins" },
  { kind: "play", label: "Finish matches, won or not", count: "Matches" },
  { kind: "streak", label: "Win matches in a row", count: "Wins in a row" },
  { kind: "playCards", label: "Play cards", count: "Cards" },
  { kind: "damage", label: "Damage other players", count: "Damage" },
  { kind: "openPacks", label: "Open packs", count: "Packs" },
  { kind: "collect", label: "Collect different cards", count: "Different cards" },
  { kind: "craft", label: "Craft cards", count: "Cards" },
];
export const fromMatches = (k: GoalKind) => k !== "openPacks" && k !== "collect" && k !== "craft";

export const newId = () => crypto.randomUUID();
export const newGoal = (name: string): Goal => ({ id: newId(), name, kind: "win", count: 1 });
export const newLook = (kind: LookKind, name: string): Look => ({ id: newId(), name, kind, color: "#3b6fd4" });

/** The game's currencies, the shop's (id "") first. */
export function currencies(rules: GameRules): { id: string; name: string; icon?: string; iconAssetId?: string }[] {
  const out: { id: string; name: string; icon?: string; iconAssetId?: string }[] = [];
  const of = (id: string, c: Currency) => ({ id, name: c.name, icon: c.icon, ...(c.iconAssetId ? { iconAssetId: c.iconAssetId } : {}) });
  const shop = rules.packs?.shop;
  if (rules.packs?.enabled && shop?.enabled) out.push(of("", shop.currency));
  for (const c of rules.progression?.currencies ?? []) out.push(of(c.id, c.currency));
  return out;
}

export function priceText(rules: GameRules, p: Price): string {
  const c = currencies(rules).find((x) => x.id === (p.currency ?? ""));
  return c ? amount(p.amount, c.name, c.icon) : `${p.amount} of a missing currency`;
}

type CardNames = (id: string) => string | undefined;

/** One reward in words, such as "2 × Booster" or "50 Gems". */
export function rewardText(rules: GameRules, r: Reward, cardName: CardNames): string {
  switch (r.type) {
    case "currency":
      return priceText(rules, r);
    case "points":
      return amount(r.amount, rules.packs?.earning?.name?.trim() || "Pack points", rules.packs?.earning?.icon);
    case "packs": {
      const p = rules.packs?.packs?.find((x) => x.id === r.packId);
      return `${r.count} × ${p?.name ?? "a missing pack"}`;
    }
    case "card":
      return `${r.count > 1 ? `${r.count} × ` : ""}${cardName(r.cardId) ?? "a missing card"}`;
    case "title":
      return `The title "${r.title}"`;
    case "look": {
      const l = rules.progression?.looks?.find((x) => x.id === r.lookId);
      return l ? `${l.name} (${lookKind(l.kind).one.toLowerCase()})` : "a missing look";
    }
    case "deck":
      return `The deck ${r.name || "a creator made"}`;
    case "unlockPack":
      return `${r.count > 1 ? `${r.count} × ` : ""}${rules.live?.unlockPacks?.find((p) => p.id === r.packId)?.name ?? "a missing Unlock Pack"}`;
  }
}

/** Why a reward would give nothing in this game; null when it works. */
export function rewardProblem(rules: GameRules, r: Reward): string | null {
  const packs = !!rules.packs?.enabled;
  if (r.type === "currency" && !(r.currency ?? "") && !(packs && rules.packs?.shop?.enabled)) return "The shop is off, so its currency is not given.";
  if (r.type === "points" && !(packs && rules.packs?.earning?.enabled)) return "Players do not earn pack points in this game, so none are given.";
  if (r.type === "packs" && !packs) return "Card packs are off, so players cannot open it.";
  if (r.type === "card" && !packs && !rules.campaigns?.onlyCards?.includes(r.cardId)) return "Card packs are off, so players already have every card.";
  return null;
}

const list = (words: string[], last: string) => (words.length < 2 ? (words[0] ?? "") : `${words.slice(0, -1).join(", ")} ${last} ${words[words.length - 1]}`);

/** "Water or Fire Unit" for the cards a goal counts; empty for any card. */
export function pickText(pick: CardPick | undefined, snap: SetupSnapshot, cardName: CardNames): string {
  if (!pick) return "";
  const names = (ids: string[] | undefined, items: { id: string; name: string }[]) => list((ids ?? []).map((i) => items.find((x) => x.id === i)?.name ?? "missing"), "or");
  const cards = list((pick.cardIds ?? []).map((i) => cardName(i) ?? "a missing card"), "or");
  const words = [names(pick.rarityIds, snap.rarities), names(pick.elementIds, snap.elements), names(pick.cardTypeIds, snap.cardTypes)].filter(Boolean).join(" ");
  const set = names(pick.setIds, snap.cardSets ?? []);
  return [cards || words, set && `from ${set}`].filter(Boolean).join(" ");
}

/** What a goal asks for, in one sentence. */
export function goalText(g: Goal, snap: SetupSnapshot, cardName: CardNames): string {
  const n = g.count;
  const s = (one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
  const cards = pickText(g.cards, snap, cardName);
  const which = cards ? `${cards} ` : "";
  // Named cards read as names, everything else as a kind of card.
  const named = !!g.cards?.cardIds?.length;
  const card = named ? cards : `${which}card`;
  const base = {
    win: n === 1 ? "Win a match" : `Win ${s("match", "matches")}`,
    play: n === 1 ? "Finish a match" : `Finish ${s("match", "matches")}`,
    streak: `Win ${s("match", "matches")} in a row`,
    playCards: named ? `Play ${cards}${n > 1 ? ` ${n} times` : ""}` : `Play ${s(card)}`,
    damage: `Deal ${n} damage to other players`,
    openPacks: n === 1 ? "Open a pack" : `Open ${s("pack")}`,
    collect: n === 0 ? (cards ? `Collect every card: ${cards}` : "Collect every card") : named ? `Collect ${n > 1 ? `${n} of: ` : ""}${cards}` : `Collect ${n > 1 ? `${n} different ` : "a "}${card}${n > 1 ? "s" : ""}`,
    craft: n === 1 ? "Craft a card" : `Craft ${s("card")}`,
  }[g.kind];
  if (!fromMatches(g.kind)) return `${base}.`;
  const deck = pickText(g.deck, snap, cardName);
  const opponent = g.opponentId && (snap.aiOpponents.find((o) => o.id === g.opponentId)?.name ?? "a missing opponent");
  const more = [
    deck && `with only ${deck} cards in your deck`,
    opponent ? `against ${opponent}` : g.computerOnly && "against the computer",
    g.maxTurns && `by turn ${g.maxTurns}`,
    g.oneMatch && (g.kind === "playCards" || g.kind === "damage") && "in one match",
  ].filter(Boolean);
  return `${[base, ...more].join(" ")}.`;
}

// ------------------------------------------------------------- tidying

const tidyPick = (p: CardPick | undefined): CardPick | undefined => {
  const out = Object.fromEntries(Object.entries(p ?? {}).filter(([, v]) => v?.length)) as CardPick;
  return Object.keys(out).length ? out : undefined;
};

/** Leave out what is empty, off or does not apply to the goal's kind. */
export function tidyGoal(g: Goal): Goal {
  const out: Goal = { id: g.id, name: g.name.trim(), kind: g.kind, count: g.count };
  if (g.description?.trim()) out.description = g.description.trim();
  if (g.iconAssetId) out.iconAssetId = g.iconAssetId;
  const cards = g.kind === "playCards" || g.kind === "collect" ? tidyPick(g.cards) : undefined;
  if (cards) out.cards = cards;
  if (fromMatches(g.kind)) {
    const deck = tidyPick(g.deck);
    if (deck) out.deck = deck;
    if (g.opponentId) out.opponentId = g.opponentId;
    if (g.computerOnly) out.computerOnly = true;
    if (g.maxTurns) out.maxTurns = g.maxTurns;
    if (g.oneMatch && (g.kind === "playCards" || g.kind === "damage")) out.oneMatch = true;
  }
  if (g.rewards?.length) out.rewards = g.rewards;
  if (g.secret) out.secret = true;
  return out;
}

/** Drop everything left at its default; undefined when nothing is used. */
export function tidyProgression(p: ProgressionRules | undefined): ProgressionRules | undefined {
  if (!p) return undefined;
  // What this version does not know about (from a newer one) is kept.
  const out: ProgressionRules = { ...p };
  const looks = (p.looks ?? []).map((l) => {
    const x: Look = { ...l, name: l.name.trim() };
    if (!x.description?.trim()) delete x.description;
    if (!x.assetId || x.kind === "table") delete x.assetId;
    if (!x.tableLookId || x.kind !== "table") delete x.tableLookId;
    if (x.kind !== "outline") delete x.outline;
    if (!x.free) delete x.free;
    if (!x.price || x.free) delete x.price;
    else if (!x.price.currency) x.price = { amount: x.price.amount };
    return x;
  });
  const currencies = (p.currencies ?? []).map((c) => {
    const x = { ...c.currency, name: c.currency.name.trim() };
    if (!x.icon?.trim()) delete x.icon;
    if (!x.iconAssetId) delete x.iconAssetId;
    return { ...c, currency: x };
  });
  const kindOf = new Map(looks.map((l) => [l.id, l.kind]));
  const deckStyles = Object.fromEntries(
    Object.entries(p.deckStyles ?? {})
      .map(([id, s]) => [id, cleanStyle(s, (kind, look) => kindOf.get(look) === kind)] as const)
      .filter(([, s]) => Object.keys(s).length),
  );
  const achievements = (p.achievements ?? []).map(tidyGoal);
  const q = p.quests;
  const quests = q && { ...q, daily: q.daily?.map(tidyGoal), weekly: q.weekly?.map(tidyGoal) };
  if (quests && !quests.daily?.length) delete quests.daily;
  if (quests && !quests.weekly?.length) delete quests.weekly;
  const put = <K extends keyof ProgressionRules>(k: K, v: ProgressionRules[K], used: boolean) => {
    if (used) out[k] = v;
    else delete out[k];
  };
  put("currencies", currencies, currencies.length > 0);
  put("looks", looks, looks.length > 0);
  put("deckStyles", deckStyles, Object.keys(deckStyles).length > 0);
  const tournaments = (p.tournaments ?? []).map(tidyTournament);
  put("tournaments", tournaments, tournaments.length > 0);
  put("achievements", achievements, achievements.length > 0);
  put("quests", quests, !!quests && (quests.enabled || !!quests.daily || !!quests.weekly || quests.perDay !== NO_QUESTS.perDay || quests.perWeek !== NO_QUESTS.perWeek));
  return Object.keys(out).length ? out : undefined;
}

/** A style without empty choices and ones `keep` turns down. */
export function cleanStyle(s: DeckStyle | undefined, keep: (kind: LookKind, id: string) => boolean = () => true): DeckStyle {
  const out: DeckStyle = {};
  for (const { slot, kind } of STYLE_SLOTS) {
    const id = s?.[slot];
    if (id && keep(kind, id)) out[slot] = id;
  }
  return out;
}

export const newCurrency = (n: number) => ({ id: newId(), currency: { ...DEFAULT_CURRENCY, name: n ? `Currency ${n + 1}` : "Gems", perWin: 10 } });

/** What still uses a currency or a look, so removing it does not leave a goal without its reward. */
export function usesOf(rules: GameRules, what: { currency?: string; look?: string; unlockPack?: string }): string[] {
  const p = rules.progression ?? {};
  const out: string[] = [];
  const gives = (r: Reward) => (r.type === "currency" ? !!what.currency && r.currency === what.currency : r.type === "look" ? !!what.look && r.lookId === what.look : r.type === "unlockPack" && !!what.unlockPack && r.packId === what.unlockPack);
  for (const g of [...(p.achievements ?? []), ...(p.quests?.daily ?? []), ...(p.quests?.weekly ?? [])])
    if (g.rewards?.some(gives)) out.push(`the reward of "${g.name}"`);
  for (const t of p.tournaments ?? []) {
    if (t.prizes?.some((z) => z.rewards.some(gives))) out.push(`a prize of "${t.name}"`);
    if (what.currency && t.entry?.currency === what.currency) out.push(`the entry fee of "${t.name}"`);
  }
  if (what.currency) {
    for (const l of p.looks ?? []) if (l.price?.currency === what.currency) out.push(`the price of "${l.name}"`);
    for (const k of rules.packs?.packs ?? []) if (k.priceCurrency === what.currency) out.push(`the price of the pack "${k.name}"`);
    if (rules.packs?.shop?.decks?.some((d) => d.currency === what.currency)) out.push("a deck in the shop");
  }
  for (const c of rules.campaigns?.list ?? [])
    for (const s of c.stops ?? []) {
      const pays = s.does.type === "battle" && !!what.currency && [s.does.retry, ...(s.does.everyWin ?? [])].some((p) => p?.currency === what.currency);
      if (pays || s.rewards?.some((r) => gives(r.reward))) out.push(`the stop "${s.name}" of ${c.name}`);
    }
  for (const r of rules.campaigns?.runs ?? []) if (r.prizes?.some((p) => p.rewards.some(gives))) out.push(`a prize of the run "${r.name}"`);
  const live = rules.live;
  for (const e of live?.events ?? []) {
    if (e.quests?.some((q) => q.rewards?.some(gives))) out.push(`a quest of the event "${e.name}"`);
    if (what.currency && e.leftover?.type === "convert" && e.leftover.into.to === what.currency) out.push(`the leftovers of the event "${e.name}"`);
  }
  if (live?.login?.days?.some((d) => d.rewards?.some(gives))) out.push("a login gift");
  for (const t of live?.tracks ?? []) if (t.steps?.some((s) => s.rewards?.some(gives))) out.push(`a prize of "${t.name}"`);
  for (const c of live?.codes ?? []) if (c.rewards?.some(gives)) out.push(`the bonus code "${c.code ?? ""}"`);
  for (const k of live?.unlockPacks ?? []) if (k.rewards?.some(gives) || k.chances?.some((c) => gives(c.reward))) out.push(`the Unlock Pack "${k.name}"`);
  for (const s of rules.campaigns?.shops ?? []) if (s.items?.some((i) => [i.sells, ...(i.with ?? [])].some(gives) || (what.currency && i.price.currency === what.currency))) out.push(`the shop "${s.name}"`);
  return out;
}

/** The front end with the avatars, outlines and titles a player earned added, and the table designs they do not have taken out. */
export function frontFor(rules: GameRules, front: FrontEnd, p: ProgressView | null): FrontEnd {
  const looks = rules.progression?.looks ?? [];
  if (!looks.length && !p?.titles.length) return front;
  const owned = new Set(p ? p.looks : looks.filter((l) => l.free).map((l) => l.id));
  const add = (have: string[] | undefined, more: (string | undefined)[]) => [...new Set([...(have ?? []), ...more.filter((x): x is string => !!x)])];
  const locked = new Set(looks.filter((l) => l.kind === "table" && !owned.has(l.id)).map((l) => l.tableLookId));
  const open = new Set(looks.filter((l) => l.kind === "table" && owned.has(l.id)).map((l) => l.tableLookId));
  return {
    ...front,
    profile: {
      ...front.profile,
      avatarAssetIds: add(front.profile?.avatarAssetIds, looks.filter((l) => l.kind === "avatar" && owned.has(l.id)).map((l) => l.assetId)),
      outlineIds: looks.filter((l) => l.kind === "outline" && owned.has(l.id)).map((l) => l.id),
      titles: add(front.profile?.titles?.map((t) => t.trim()), p?.titles ?? []),
    },
    tableLooks: front.tableLooks?.filter((t) => open.has(t.id) || !locked.has(t.id)),
  };
}

/** The features a game offers its players, for tabs and menus. */
export const hasGoals = (r: GameRules) => (r.progression?.achievements?.length ?? 0) > 0 || (!!r.progression?.quests?.enabled && ((r.progression.quests.daily?.length ?? 0) > 0 || (r.progression.quests.weekly?.length ?? 0) > 0));
export const hasLooks = (r: GameRules) => (r.progression?.looks?.length ?? 0) > 0;
export const hasTournaments = (r: GameRules) => (r.progression?.tournaments?.length ?? 0) > 0;
/** Looks a deck can wear. */
export const hasDeckLooks = (r: GameRules) => (r.progression?.looks ?? []).some((l) => STYLE_SLOTS.some((s) => s.kind === l.kind));

/** The seat setting for a deck's look: its own style, else what the creator gave it. */
export function deckStyleOf(deck: { id: string } | undefined, rules: GameRules): { style?: DeckStyle } {
  if (!deck) return {};
  const style = cleanStyle((deck as { style?: DeckStyle }).style ?? rules.progression?.deckStyles?.[deck.id]);
  return Object.keys(style).length ? { style } : {};
}
