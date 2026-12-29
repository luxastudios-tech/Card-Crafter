// Events, login gifts and reward tracks: ready-made ones, what belongs to an
// event, and tidying. No React here, so it is easy to test.
import type { Card, Dates, GameRules } from "../api/types";
import type { Shop, ShopItem } from "../campaigns/types";
import { newCurrency, newId, rewardText, tidyGoal } from "../progression/goals";
import type { GameCurrency, Goal, Reward } from "../progression/goalTypes";
import { sellsForMoney } from "../sales/paid";
import { addDays, isOn, running, today } from "../shop/dates";
import { tidyUnlocks } from "./unlocks";
import type { Banner, LiveEvent, LiveRules, Track, TrackStep } from "./types";

/** Same as the core. */
export const MAX_EVENTS = 60;
export const MAX_TRACKS = 20;
export const MAX_STEPS = 100;
export const MAX_LOGIN_DAYS = 62;
export const MAX_FEATURED = 10;
export const MAX_SLOTS = 8;
export const MAX_BUNDLE_DECKS = 5;

export const hasEvents = (r: GameRules) => (r.live?.events?.length ?? 0) > 0;
export const hasGifts = (r: GameRules) => !!r.live?.login?.enabled && (r.live.login.days?.length ?? 0) > 0;
export const hasTracks = (r: GameRules) => (r.live?.tracks?.length ?? 0) > 0;
/** There is something a player could type in. */
export const hasBonusCodes = (r: GameRules) => (r.live?.codes ?? []).some((c) => !c.off);
export const hasCodes = (r: GameRules) => hasBonusCodes(r) || sellsForMoney(r);
export const hasUnlockPacks = (r: GameRules) => (r.live?.unlockPacks?.length ?? 0) > 0;
/** The page with the box for codes and the Unlock Packs. */
export const hasUnlocks = (r: GameRules) => hasCodes(r) || hasUnlockPacks(r);
export const hasLive = (r: GameRules) => hasEvents(r) || hasGifts(r) || hasTracks(r) || hasUnlocks(r);

// ---------------------------------------------------- what belongs to an event

/** The parts of the game an event can switch on and off. */
export type MemberKind = "currencies" | "items" | "packs" | "decks" | "campaigns" | "tracks";
export const MEMBER_KINDS: MemberKind[] = ["currencies", "items", "packs", "decks", "campaigns", "tracks"];

/** The event a part of the game follows, if any. */
export const eventOf = (live: LiveRules | undefined, kind: MemberKind, id: string) => (live?.events ?? []).find((e) => e[kind]?.includes(id));

/** Set or clear the days of one part of the game, so nothing is left behind when it leaves an event. */
function free(rules: GameRules, kind: MemberKind, id: string): GameRules {
  const clear = <T extends { dates?: Dates }>(x: T): T => {
    const { dates: _d, ...rest } = x;
    return rest as T;
  };
  const p = rules.progression;
  const packs = rules.packs;
  const camp = rules.campaigns;
  switch (kind) {
    case "currencies":
      return p
        ? {
            ...rules,
            progression: {
              ...p,
              currencies: p.currencies?.map((c) => {
                if (c.id !== id) return c;
                const { expires: _e, converts: _c, ...rest } = clear(c);
                return rest;
              }),
            },
          }
        : rules;
    case "items":
      return camp ? { ...rules, campaigns: { ...camp, shops: camp.shops?.map((s) => ({ ...s, items: s.items?.map((i) => (`${s.id}/${i.id}` === id ? clear(i) : i)) })) } } : rules;
    case "packs":
      return packs ? { ...rules, packs: { ...packs, packs: packs.packs?.map((x) => (x.id === id ? clear(x) : x)) } } : rules;
    case "decks":
      return packs?.shop ? { ...rules, packs: { ...packs, shop: { ...packs.shop, decks: packs.shop.decks?.map((d) => (d.deckId === id ? clear(d) : d)) } } } : rules;
    case "campaigns":
      return camp ? { ...rules, campaigns: { ...camp, list: camp.list?.map((c) => (c.id === id ? clear(c) : c)) } } : rules;
    case "tracks":
      return { ...rules, live: { ...rules.live, tracks: rules.live?.tracks?.map((t) => (t.id === id ? clear(t) : t)) } };
  }
}

export const withLive = (rules: GameRules, patch: Partial<LiveRules>): GameRules => ({ ...rules, live: { ...rules.live, ...patch } });
export const setEvent = (rules: GameRules, e: LiveEvent): GameRules => withLive(rules, { events: rules.live?.events?.map((x) => (x.id === e.id ? e : x)) });

/** Put a part of the game into an event, or take it out. */
export function setMember(rules: GameRules, event: string, kind: MemberKind, id: string, on: boolean): GameRules {
  const e = rules.live?.events?.find((x) => x.id === event);
  if (!e) return rules;
  const list = (e[kind] ?? []).filter((x) => x !== id);
  const next = setEvent(rules, { ...e, [kind]: on ? [...list, id] : list });
  return on ? next : free(next, kind, id);
}

/** Without the event; what it held stays in the game, there at all times. */
export function removeEvent(rules: GameRules, id: string): GameRules {
  const e = rules.live?.events?.find((x) => x.id === id);
  if (!e) return rules;
  let out = rules;
  for (const kind of MEMBER_KINDS) for (const m of e[kind] ?? []) out = free(out, kind, m);
  return withLive(out, { events: out.live!.events!.filter((x) => x.id !== id) });
}

export interface Member {
  id: string;
  name: string;
}
/** Everything of one kind an event could hold. */
export function candidates(rules: GameRules, kind: MemberKind, names: { card: (id: string) => string | undefined; deck: (id: string) => string | undefined }): Member[] {
  switch (kind) {
    case "currencies":
      return (rules.progression?.currencies ?? []).map((c) => ({ id: c.id, name: c.currency.name }));
    case "items":
      return (rules.campaigns?.shops ?? []).flatMap((s) => (s.items ?? []).map((i) => ({ id: `${s.id}/${i.id}`, name: `${itemName(rules, i, names.card)} (${s.name})` })));
    case "packs":
      return (rules.packs?.packs ?? []).filter((p) => !p.campaignOnly).map((p) => ({ id: p.id, name: p.name }));
    case "decks":
      return (rules.packs?.shop?.decks ?? []).map((d) => ({ id: d.deckId, name: names.deck(d.deckId) ?? "A missing deck" }));
    case "campaigns":
      return (rules.campaigns?.list ?? []).map((c) => ({ id: c.id, name: c.name }));
    case "tracks":
      return (rules.live?.tracks ?? []).map((t) => ({ id: t.id, name: t.name }));
  }
}

/** What a shop calls a thing it sells. */
export const itemName = (rules: GameRules, i: ShopItem, card: (id: string) => string | undefined) => i.name?.trim() || rewardText(rules, i.sells, card);
export const isBundle = (i: ShopItem) => !!i.with?.length || !!i.decks?.length;

// ----------------------------------------------------------------- new ones

export const newEvent = (n: number): LiveEvent => {
  const now = today();
  return { id: newId(), name: n ? `Event ${n + 1}` : "New event", dates: { from: now, until: addDays(now, 13) }, announce: 3, banner: {} };
};

/** An event ready to play: its own currency, quests that pay it and a track of prizes. */
export function readyEvent(rules: GameRules): { rules: GameRules; id: string } {
  const events = rules.live?.events ?? [];
  const e = newEvent(events.length);
  const coin: GameCurrency = { id: newId(), currency: { ...newCurrency(1).currency, name: "Event tokens", icon: "✦", perWin: 10, perLoss: 4 } };
  const pay = (amount: number): Reward[] => [{ type: "currency", currency: coin.id, amount }];
  const quest = (name: string, kind: Goal["kind"], count: number, amount: number): Goal => ({ id: newId(), name, kind, count, rewards: pay(amount) });
  const track: Track = { ...newTrack(1), name: "Event track", steps: [1, 2, 3, 4, 5].map((i) => ({ id: newId(), points: i * 30, rewards: i === 5 ? [{ type: "title", title: "Event champion" }] : pay(10 * i) })) };
  return {
    id: e.id,
    rules: {
      ...rules,
      progression: { ...rules.progression, currencies: [...(rules.progression?.currencies ?? []), coin] },
      live: {
        ...rules.live,
        tracks: [...(rules.live?.tracks ?? []), track],
        events: [
          ...events,
          {
            ...e,
            description: "Play matches to earn event tokens, finish the quests and climb the track before time runs out.",
            banner: { text: "For a short time only" },
            shops: (rules.campaigns?.shops ?? []).filter((s) => !s.campaign).map((s) => s.id),
            currencies: [coin.id],
            tracks: [track.id],
            quests: [quest("Warm up", "play", 3, 20), quest("Three wins", "win", 3, 40), quest("On a roll", "streak", 2, 40)],
          },
        ],
      },
    },
  };
}

export const newTrack = (n: number): Track => ({ id: newId(), name: n ? `Reward track ${n + 1}` : "Reward track", perWin: 10, perLoss: 4, perMatch: 0, perQuest: 10, minTurns: 0, steps: [] });

/** The next prize a bit further along than the last. */
export function nextStep(steps: TrackStep[]): TrackStep {
  const at = [0, ...steps.map((s) => s.points)].sort((a, b) => a - b);
  const gap = at.length > 1 ? at[at.length - 1] - at[at.length - 2] : 20;
  return { id: newId(), points: at[at.length - 1] + Math.max(1, gap), rewards: [] };
}

/** Something small every day and something bigger at the end of each week. */
export function sampleDays(rules: GameRules, days: number, cards: Card[] = []): { rewards: Reward[] }[] {
  const shop = !!rules.packs?.enabled && !!rules.packs.shop?.enabled;
  const other = rules.progression?.currencies?.find((c) => !c.dates);
  const coin = shop ? {} : other ? { currency: other.id } : null;
  const pack = rules.packs?.enabled ? rules.packs.packs?.find((p) => !p.campaignOnly) : undefined;
  return Array.from({ length: days }, (_, i) => {
    if (i % 7 === 6) return { rewards: pack ? [{ type: "packs", packId: pack.id, count: 1 }] : coin ? [{ type: "currency", ...coin, amount: 100 }] : [{ type: "title", title: "Loyal player" }] };
    return { rewards: coin ? [{ type: "currency", ...coin, amount: 10 + 5 * (i % 7) }] : cards.length ? [{ type: "card", cardId: cards[(i * 5) % cards.length].id, count: 1 }] : [] };
  });
}

// ------------------------------------------------------------------- banners

export interface ShownBanner {
  id: string;
  banner: Banner;
  /** Counting down to this day. */
  until?: string;
  item?: string;
  tab?: string;
  event?: string;
}
/** The banners at the top of a shop today: events first, then its own. */
export function bannersOf(rules: GameRules, shop: Shop, day = today()): ShownBanner[] {
  const at = (dates: Dates | undefined) => running(dates, day)?.until;
  if (shop.campaign) return [];
  return [
    ...(rules.live?.events ?? []).filter((e) => e.shops?.includes(shop.id) && isOn(e.dates, day)).map((e) => ({ id: e.id, banner: { ...e.banner, title: e.banner.title || e.name }, until: at(e.dates), event: e.id })),
    ...(shop.featured ?? []).filter((f) => isOn(f.dates, day)).map((f) => ({ id: f.id, banner: f.banner, until: at(f.dates), item: f.item, tab: f.tab })),
  ];
}

// -------------------------------------------------------------------- tidying

export function tidyBanner(b: Banner | undefined): Banner {
  const out: Banner = {};
  if (b?.title?.trim()) out.title = b.title.trim();
  if (b?.text?.trim()) out.text = b.text.trim();
  if (b?.imageAssetId) out.imageAssetId = b.imageAssetId;
  if (b?.color) out.color = b.color;
  return out;
}

const drop = <T extends object>(x: T, ...empty: (keyof T)[]): T => {
  for (const k of empty) {
    const v = x[k];
    if (!v || (Array.isArray(v) && !v.length)) delete x[k];
  }
  return x;
};

export function tidyLive(l: LiveRules | undefined): LiveRules | undefined {
  if (!l) return undefined;
  const out: LiveRules = { ...l };
  out.events = (l.events ?? []).map((e) => {
    const x: LiveEvent = { ...e, name: e.name.trim(), description: e.description?.trim(), banner: tidyBanner(e.banner), quests: e.quests?.map(tidyGoal) };
    if (x.leftover?.type === "expire") delete x.leftover;
    return drop(x, "description", "announce", "shops", "quests", ...MEMBER_KINDS);
  });
  out.tracks = (l.tracks ?? []).map((t) => {
    const x: Track = { ...t, name: t.name.trim(), description: t.description?.trim(), steps: [...(t.steps ?? [])].sort((a, b) => a.points - b.points).map((s) => drop({ ...s }, "rewards")) };
    return drop(x, "description", "dates", "steps");
  });
  const login = l.login && drop({ ...l.login, name: l.login.name?.trim(), days: l.login.days?.map((d) => drop({ ...d }, "rewards")) }, "name", "days", "again", "inARow");
  if (login && (login.enabled || login.days)) out.login = login;
  else delete out.login;
  Object.assign(out, tidyUnlocks(l));
  drop(out, "events", "tracks", "codes", "unlockPacks");
  return Object.keys(out).length ? out : undefined;
}

/** What would not work for players yet, in words. */
export function eventProblems(rules: GameRules, e: LiveEvent): string[] {
  const out: string[] = [];
  if (!e.name.trim()) out.push("The event needs a name.");
  if (!e.dates.from || !e.dates.until) out.push(e.dates.until ? "Choose the first day." : e.dates.from ? "Without a last day the event never ends." : "Choose its days.");
  if (e.leftover?.type === "convert" && !e.currencies?.length) out.push("It has no currency of its own, so nothing is left to convert.");
  for (const id of e.currencies ?? []) {
    const c = rules.progression?.currencies?.find((x) => x.id === id);
    if (!c) continue;
    const spent = (rules.campaigns?.shops ?? []).some((s) => s.items?.some((i) => i.price.currency === id)) || (rules.packs?.packs ?? []).some((p) => p.priceCurrency === id) || (rules.packs?.shop?.decks ?? []).some((d) => d.currency === id) || (rules.progression?.looks ?? []).some((l) => l.price?.currency === id) || (rules.progression?.tournaments ?? []).some((t) => t.entry?.currency === id);
    if (!spent) out.push(`Nothing costs ${c.currency.name} yet. Give something in a shop that price.`);
  }
  return out;
}

/** Without the track; events let go of it too. */
export const removeTrack = (rules: GameRules, id: string): GameRules =>
  withLive(rules, { tracks: rules.live?.tracks?.filter((t) => t.id !== id), events: rules.live?.events?.map((e) => (e.tracks?.includes(id) ? { ...e, tracks: e.tracks.filter((x) => x !== id) } : e)) });

/** A copy for another time, with a banner and quests of its own; what else belongs to the first stays there. */
export function duplicateEvent(e: LiveEvent): LiveEvent {
  const { currencies: _c, items: _i, packs: _p, decks: _d, campaigns: _m, tracks: _t, leftover: _l, ...rest } = structuredClone(e);
  return { ...rest, id: newId(), name: `${e.name} (copy)`.slice(0, 60), quests: rest.quests?.map((q) => ({ ...q, id: newId() })) };
}
