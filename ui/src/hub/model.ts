// Pure helpers for the ready-drawn front end: which pop-ups show today, new
// ones and ready-filled ones, and what the game has for each tab.
import type { Card, CardPack, FrontEnd, GameRules, SetupSnapshot } from "../api/types";
import { cardRarity, cardSetId, packCardIds } from "../packs/model";
import { templateForCard } from "../render/resolve";
import { isOn } from "../shop/dates";
import type { Hub, HubTab, Popup, PopupKind, Popups } from "./types";

export const MAX_POPUPS = 5;
export const MAX_POPUP_CARDS = 5;
export const USUAL_SECONDS = 7;

export const HUB_TABS: { id: HubTab; name: string }[] = [
  { id: "home", name: "Home" },
  { id: "profile", name: "Profile" },
  { id: "decks", name: "Decks" },
  { id: "packs", name: "Packs" },
  { id: "shop", name: "Shop" },
  { id: "events", name: "Events" },
];

export const KINDS: { id: PopupKind; name: string }[] = [
  { id: "set", name: "New set" },
  { id: "video", name: "Video" },
  { id: "campaign", name: "Campaign" },
  { id: "event", name: "Event" },
  { id: "custom", name: "Other" },
];

/** A front end players see: designed screens, or the ready-drawn ones. */
export const showsFrontEnd = (f: FrontEnd | undefined) => !!f?.enabled && (!!f.hub?.enabled || (f.screens?.length ?? 0) > 0);

/** Width of a card for each unit of its height, as its template draws it. */
export function cardShape(card: Card, snap: SetupSnapshot): number {
  const c = templateForCard(card, snap)?.data;
  return c?.width && c.height ? c.width / c.height : 0.716;
}

/** The pop-ups players see today, in order. */
export const popupsToday = (p: Popups | undefined) => (p?.list ?? []).filter((x) => !x.off && isOn(x.dates));

function freshId(taken: string[]): string {
  let n = taken.length + 1;
  while (taken.includes(`popup${n}`)) n++;
  return `popup${n}`;
}

const START: Record<PopupKind, Partial<Popup>> = {
  set: { label: "New set", title: "Name of the set", button: "See the packs", shows: "cards", background: { scene: "dawn" } },
  video: { label: "Watch", title: "Name of the video", button: "Watch the video", shows: "nothing", background: { scene: "arcane" }, go: null },
  campaign: { label: "Campaign", title: "Name of the story", button: "Start the road", shows: "picture", background: { scene: "gloom" }, go: { type: "campaign" } },
  event: { label: "Event", title: "Name of the event", button: "Take a look", shows: "picture", background: { scene: "frost" }, go: { type: "events" } },
  custom: { label: "News", title: "Your news", shows: "nothing", background: { scene: "morning" } },
};

/** A pop-up to begin with; `rules` fills in what the game has. */
export function newPopup(kind: PopupKind, taken: string[], rules: GameRules): Popup {
  const p: Popup = { id: freshId(taken), kind, title: "", shows: "nothing", ...structuredClone(START[kind]) };
  if (kind === "set") {
    const shop = rules.campaigns?.shops?.find((s) => !s.campaign);
    p.go = shop ? { type: "shop", shop: shop.id } : { type: "packs" };
    const pack = rules.packs?.enabled ? rules.packs.packs?.find((x) => !x.campaignOnly) : undefined;
    if (pack) Object.assign(p, { title: pack.name.slice(0, 40), pack: pack.id });
  }
  if (kind === "campaign") {
    const c = rules.campaigns?.list?.[0];
    if (c) Object.assign(p, { title: c.name.slice(0, 40), ...(c.imageAssetId ? { background: { imageAssetId: c.imageAssetId } } : {}) });
  }
  if (kind === "event") {
    const e = rules.live?.events?.[0];
    if (e) Object.assign(p, { title: e.name.slice(0, 40), dates: e.dates });
  }
  return p;
}

/** A place holds one card; a card stands in one place only. */
export function setPlace(p: Popup, i: number, cardId: string): Popup {
  const cards = Array.from({ length: MAX_POPUP_CARDS }, (_, n) => {
    const had = p.cards?.[n] ?? "";
    return n === i ? cardId : had === cardId ? "" : had;
  });
  return { ...p, cards };
}

/** Five cards that show a group off: the last rarity in the game's list first. */
export function bestCards(cards: Card[], snap: SetupSnapshot): string[] {
  const rank = new Map(snap.rarities.map((r, i) => [r.id, i]));
  const of = (c: Card) => rank.get(cardRarity(c, snap) ?? "") ?? -1;
  return cards
    .filter((c) => !c.deletedAt)
    .sort((a, b) => of(b) - of(a) || a.name.localeCompare(b.name))
    .slice(0, MAX_POPUP_CARDS)
    .map((c) => c.id);
}

/** What the five places can be filled from: the game's sets and its packs. */
export interface Source {
  id: string;
  name: string;
  cards: string[];
  pack?: string;
}
export function sources(cards: Card[], snap: SetupSnapshot): Source[] {
  const packs = popupPacks(snap.rules);
  const sets = snap.cardSets.flatMap((s): Source[] => {
    const own = cards.filter((c) => cardSetId(c, snap) === s.id);
    return own.length ? [{ id: `set:${s.id}`, name: s.name, cards: bestCards(own, snap), pack: packs.find((p) => p.setId === s.id)?.id }] : [];
  });
  const byId = new Map(cards.map((c) => [c.id, c]));
  const fromPacks = packs
    .filter((p) => !p.setId)
    .map((p): Source => ({ id: `pack:${p.id}`, name: p.name, cards: bestCards(packCardIds(p, cards, snap).flatMap((id) => byId.get(id) ?? []), snap), pack: p.id }));
  return [...sets, ...fromPacks];
}

/** Saved without what is not set, so files stay small and comparable. */
export function tidyPopups(p: Popups | undefined): Popups | undefined {
  const list = (p?.list ?? []).map((x) => {
    const out: Popup = { id: x.id, kind: x.kind, title: x.title.trim(), shows: x.shows };
    if (x.off) out.off = true;
    if (x.label?.trim()) out.label = x.label.trim();
    if (x.text?.trim()) out.text = x.text.trim();
    if (x.button?.trim()) out.button = x.button.trim();
    if (x.link?.trim()) out.link = x.link.trim();
    else if (x.go) out.go = x.go;
    if (x.dates && (x.dates.from || x.dates.until)) out.dates = x.dates;
    const b = x.background;
    if (b?.imageAssetId) out.background = { imageAssetId: b.imageAssetId };
    else if (b?.scene) out.background = { scene: b.scene };
    if (x.cards?.some(Boolean)) out.cards = x.cards;
    if (x.pack) out.pack = x.pack;
    if (x.pictureAssetId) out.pictureAssetId = x.pictureAssetId;
    return out;
  });
  const seconds = p?.seconds && p.seconds !== USUAL_SECONDS ? p.seconds : undefined;
  if (!list.length && !seconds) return undefined;
  return { ...(seconds ? { seconds } : {}), ...(list.length ? { list } : {}) };
}

/** What keeps the pop-ups from being saved, in words. */
export function popupProblem(p: Popup): string | null {
  if (!p.title.trim()) return "Every pop-up needs a heading.";
  const link = p.link?.trim();
  if (link && !/^https:\/\/[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+([/?#][^\s"<>\\`']*)?$/.test(link)) return `"${p.title}": the web link needs a whole address, such as https://www.youtube.com/watch?v=…`;
  if (p.dates?.from && p.dates.until && p.dates.until < p.dates.from) return `"${p.title}": the last day is before the first.`;
  return null;
}

/** Packs a pop-up can show. */
export const popupPacks = (rules: GameRules): CardPack[] => (rules.packs?.enabled ? (rules.packs.packs ?? []) : []);

export const hubOf = (f: FrontEnd | undefined): Hub => f?.hub ?? {};
