// Pure helpers for the game's front end (`rules.frontEnd`): new screens and
// blocks, presets, action names and the collection's numbers. No React here,
// so it is easy to test.
import { applyStyle } from "../render/gameStyle";
import type { Block, BlockKind, CardOwnership, FrontAction, FrontEnd, GameRules, MenuItem, Screen, SetupSnapshot, TableBox, TableLook, TableLayout } from "../api/types";
import type { CampaignPart } from "../campaigns/types";
import type { GiftPart } from "../live/types";
import { hasEvents, hasGifts, hasTracks, hasUnlocks } from "../live/model";
import { hasGoals, hasLooks, hasTournaments } from "../progression/goals";
import { hasPuzzles } from "../puzzles/model";
import { hasTutorials } from "../tutorials/model";
import { clampBox } from "../table/designModel";

export { clampBox, snapBox } from "../table/designModel";

export const ACTION_LABELS: Record<FrontAction["type"], string> = {
  screen: "Open a screen",
  back: "Go back",
  play: "Play a match",
  decks: "Decks",
  packs: "Open packs",
  limited: "Sealed and draft",
  puzzles: "Puzzles",
  tutorial: "Tutorial",
  replays: "Replays",
  collection: "Collection",
  profile: "Profile",
  stats: "Statistics",
  goals: "Achievements and quests",
  looks: "Looks",
  tournaments: "Tournaments",
  campaign: "Campaigns",
  run: "Runs",
  shop: "A shop",
  events: "Events",
  gifts: "Daily gifts",
  tracks: "Reward tracks",
  unlocks: "Codes and Unlock Packs",
  whatsNew: "What's new",
  settings: "Settings",
  credits: "Credits",
  quit: "Quit the game",
};

export const BLOCK_LABELS: Record<BlockKind["kind"], string> = {
  image: "Image",
  scenery: "Animated scenery",
  text: "Text",
  shape: "Shape or panel",
  button: "Button",
  menu: "Menu",
  title: "Game title",
  cards: "Card showcase",
  profile: "Player badge",
  collection: "Collection",
  campaign: "Campaign part",
  gifts: "Daily gifts part",
};

/** Blocks for any screen; campaign parts are only for a campaign's stops, gift parts for the daily gifts page. */
export const PLAIN_BLOCKS = (Object.keys(BLOCK_LABELS) as BlockKind["kind"][]).filter((k) => k !== "campaign" && k !== "gifts");

export const PART_LABELS: Record<CampaignPart, string> = {
  name: "Stop's name",
  conversation: "Conversation",
  choices: "Choices",
  rewards: "Rewards",
  goods: "Things for sale",
  money: "Player's money",
  continue: "Continue button",
};
export const PART_HELP: Record<CampaignPart, string> = {
  name: "The name of the stop.",
  conversation: "Who is speaking and what they say, one line after the other. After the last line the stop is done.",
  choices: "The options the player picks from. Picking one finishes the stop.",
  rewards: "What the stop gives. Where the player may choose, they pick here.",
  goods: "Everything the shop sells, with its price and a button to buy it.",
  money: "What the player has of each currency.",
  continue: "Starts the battle, takes the rewards or leaves the shop. For a battle played with the player's own decks it also asks for the deck.",
};

export const GIFT_PARTS: GiftPart[] = ["days", "take", "note", "name"];
export const GIFT_LABELS: Record<GiftPart, string> = { name: "Page's heading", days: "Gift calendar", note: "Next gift", take: "Take button" };
export const GIFT_HELP: Record<GiftPart, string> = {
  name: "The heading set under Events, Daily gifts.",
  days: "A box for each day with its gift. Taken days get a tick, and today's box lights up. Many days scroll.",
  note: "Says what today's gift is, or what comes next and when.",
  take: "Takes today's gift. Players cannot take gifts without it.",
};

/** A short description of an action, for lists. */
export function describeAction(a: FrontAction, front: FrontEnd | undefined): string {
  if (a.type === "screen") return `Open "${front?.screens?.find((s) => s.id === a.screenId)?.name ?? "a missing screen"}"`;
  if (a.type === "play") return a.mode === "hotseat" ? "Play: two players, one device" : a.mode === "computer" ? "Play against the computer" : "Play a match";
  return ACTION_LABELS[a.type];
}

/** Whether a game can run an action at all (packs need card packs). */
export function actionAvailable(a: FrontAction, snap: Pick<SetupSnapshot, "rules" | "scenarios">): boolean {
  const rules = snap.rules;
  if (a.type === "puzzles") return hasPuzzles(snap);
  if (a.type === "tutorial") return hasTutorials(snap);
  if (a.type === "replays") return !!rules.table?.replays;
  if (a.type === "packs") return !!rules.packs?.enabled;
  if (a.type === "limited") return !!(rules.packs?.limited?.sealed?.enabled || rules.packs?.limited?.draft?.enabled);
  if (a.type === "goals") return hasGoals(rules);
  if (a.type === "looks") return hasLooks(rules);
  if (a.type === "tournaments") return hasTournaments(rules);
  if (a.type === "events") return hasEvents(rules);
  if (a.type === "gifts") return hasGifts(rules);
  if (a.type === "tracks") return hasTracks(rules);
  if (a.type === "unlocks") return hasUnlocks(rules);
  if (a.type === "campaign") return (rules.campaigns?.list ?? []).some((c) => !a.campaign || c.id === a.campaign);
  if (a.type === "run") return (rules.campaigns?.runs ?? []).some((r) => !a.run || r.id === a.run);
  if (a.type === "shop") return (rules.campaigns?.shops ?? []).some((s) => s.id === a.shop && !s.campaign);
  if (a.type === "profile") return rules.frontEnd?.profile?.enabled !== false;
  return true;
}

function freshId(taken: Iterable<string>, base: string): string {
  const set = new Set(taken);
  let n = 1;
  while (set.has(`${base}${n}`)) n++;
  return `${base}${n}`;
}

export function newScreen(front: FrontEnd, name = "New screen"): Screen {
  return { id: freshId((front.screens ?? []).map((s) => s.id), "screen"), name, showMenu: true, blocks: [] };
}

export function newBlock(kind: BlockKind["kind"], screen: Screen, front: FrontEnd): Block {
  const id = freshId((screen.blocks ?? []).map((b) => b.id), kind);
  const firstScreen = front.screens?.find((s) => s.id !== screen.id);
  const base = { id, name: BLOCK_LABELS[kind] };
  switch (kind) {
    case "image":
      return { ...base, kind, assetId: "", box: { x: 35, y: 30, w: 30, h: 30 } };
    case "scenery":
      return { ...base, kind, scene: "grass", box: { x: 0, y: 78, w: 100, h: 22 } };
    case "text":
      return { ...base, kind, text: "Text", size: 5, box: { x: 30, y: 40, w: 40, h: 12 } };
    case "shape":
      return { ...base, kind, shape: "rectangle", fill: "#1f2933", radius: 2, box: { x: 30, y: 25, w: 40, h: 50 }, opacity: 0.85 };
    case "button":
      return { ...base, kind, label: "Play", action: firstScreen ? { type: "screen", screenId: firstScreen.id } : { type: "play" }, box: { x: 40, y: 60, w: 20, h: 9 } };
    case "menu":
      return {
        ...base,
        kind,
        items: [
          { label: "Play", action: { type: "play" } },
          { label: "Decks", action: { type: "decks" } },
          { label: "Collection", action: { type: "collection" } },
          { label: "Settings", action: { type: "settings" } },
        ],
        gap: 2,
        box: { x: 38, y: 45, w: 24, h: 44 },
      };
    case "title":
      return { ...base, kind, box: { x: 20, y: 8, w: 60, h: 22 } };
    case "cards":
      return { ...base, kind, cardIds: [], fan: true, box: { x: 30, y: 30, w: 40, h: 40 } };
    case "profile":
      return { ...base, kind, box: { x: 74, y: 3, w: 24, h: 10 } };
    case "collection":
      return { ...base, kind, box: { x: 5, y: 15, w: 90, h: 80 } };
    case "campaign":
      return { ...base, kind, part: "name", box: { x: 20, y: 6, w: 60, h: 12 } };
    case "gifts":
      return { ...base, kind, part: "name", box: { x: 20, y: 6, w: 60, h: 12 } };
  }
}

/** The screen a front end opens on. */
export function startScreen(front: FrontEnd | undefined): Screen | undefined {
  const screens = front?.screens ?? [];
  return screens.find((s) => s.id === front?.startScreen) ?? screens[0];
}

const item = (label: string, action: FrontAction): MenuItem => ({ label, action });

export type FrontPresetId = "classic" | "arcade" | "minimal";
export const FRONT_PRESETS: { id: FrontPresetId; name: string; description: string }[] = [
  { id: "classic", name: "Classic", description: "Logo at the top, a menu in the middle, the player's badge in the corner." },
  { id: "arcade", name: "Arcade", description: "Big buttons in a row along the bottom, a card showcase above them." },
  { id: "minimal", name: "Minimal", description: "Title on the left, a short menu below it, nothing else." },
];

/** A button for every part of the game there is. */
export function mainMenu(rules: GameRules): MenuItem[] {
  const packs = !!rules.packs?.enabled;
  return [
    item("Play", { type: "screen", screenId: "play" }),
    item("Decks", { type: "decks" }),
    ...(packs ? [item("Open packs", { type: "packs" })] : []),
    ...(rules.packs?.limited?.sealed?.enabled || rules.packs?.limited?.draft?.enabled ? [item("Sealed & draft", { type: "limited" })] : []),
    ...(rules.campaigns?.list?.length ? [item("Campaign", { type: "campaign" })] : []),
    ...(rules.campaigns?.runs?.length ? [item("Runs", { type: "run" })] : []),
    ...(hasTournaments(rules) ? [item("Tournaments", { type: "tournaments" })] : []),
    ...(rules.campaigns?.shops ?? []).filter((s) => !s.campaign).slice(0, 1).map((s) => item("Shop", { type: "shop", shop: s.id })),
    ...(hasEvents(rules) ? [item("Events", { type: "events" })] : []),
    ...(hasTracks(rules) ? [item("Reward track", { type: "tracks" })] : []),
    ...(hasGifts(rules) ? [item("Daily gifts", { type: "gifts" })] : []),
    ...(hasUnlocks(rules) ? [item("Codes and Unlock Packs", { type: "unlocks" })] : []),
    item("Collection", { type: "collection" }),
    item("Settings", { type: "settings" }),
    item("Quit", { type: "quit" }),
  ];
}

/**
 * A complete starting front end: a home screen and a play screen with working
 * buttons. Keeps the theme, options and table looks already set.
 */
export function presetFrontEnd(preset: FrontPresetId, keep: FrontEnd, rules: GameRules, showcase: string[]): FrontEnd {
  const main = mainMenu(rules);
  const playMenu: MenuItem[] = [item("Against the computer", { type: "play", mode: "computer" }), item("Two players, one device", { type: "play", mode: "hotseat" }), item("Back", { type: "back" })];
  let home: Screen;
  if (preset === "classic") {
    home = {
      id: "home",
      name: "Home",
      blocks: [
        { id: "title1", name: "Game title", kind: "title", box: { x: 20, y: 6, w: 60, h: 24 } },
        { id: "menu1", name: "Main menu", kind: "menu", items: main, gap: 1.5, box: { x: 37, y: 36, w: 26, h: 58 } },
        { id: "profile1", name: "Player badge", kind: "profile", box: { x: 74, y: 3, w: 24, h: 10 } },
      ],
    };
  } else if (preset === "arcade") {
    home = {
      id: "home",
      name: "Home",
      blocks: [
        { id: "title1", name: "Game title", kind: "title", box: { x: 3, y: 4, w: 40, h: 16 } },
        { id: "cards1", name: "Card showcase", kind: "cards", cardIds: showcase.slice(0, 5), fan: true, box: { x: 20, y: 20, w: 60, h: 52 } },
        { id: "menu1", name: "Main menu", kind: "menu", items: main, direction: "horizontal", gap: 1, box: { x: 4, y: 80, w: 92, h: 13 }, style: { textSize: 3.2 } },
        { id: "profile1", name: "Player badge", kind: "profile", box: { x: 74, y: 3, w: 24, h: 10 } },
      ],
    };
  } else {
    home = {
      id: "home",
      name: "Home",
      blocks: [
        { id: "title1", name: "Game title", kind: "title", box: { x: 6, y: 12, w: 44, h: 22 } },
        { id: "menu1", name: "Main menu", kind: "menu", items: main.filter((m) => m.action.type !== "settings"), gap: 1.2, box: { x: 6, y: 40, w: 24, h: 50 }, style: { borderColor: "#ffffff", radius: 0 } },
      ],
    };
  }
  const play: Screen = {
    id: "play",
    name: "Play",
    showMenu: preset !== "minimal",
    blocks: [
      { id: "text1", name: "Heading", kind: "text", text: "Choose how to play", size: 7, bold: true, heading: true, box: { x: 20, y: 14, w: 60, h: 14 } },
      { id: "menu1", name: "Play menu", kind: "menu", items: playMenu, gap: 2, box: { x: 34, y: 36, w: 32, h: 40 } },
    ],
  };
  const others = (keep.screens ?? []).filter((s) => s.id !== "home" && s.id !== "play");
  return {
    ...keep,
    enabled: true,
    screens: [home, play, ...others],
    startScreen: "home",
    menu: keep.menu ?? (preset === "minimal" ? undefined : { items: [item("Home", { type: "screen", screenId: "home" }), item("Decks", { type: "decks" }), item("Collection", { type: "collection" })], onBuiltIn: true }),
  };
}

/** Whether a player can leave a screen by what is on it. */
export function hasWayOut(screen: Screen, front: FrontEnd): boolean {
  const leads = (a: FrontAction) => a.type === "back" || a.type === "screen";
  const items = screen.showMenu ? (front.menu?.items ?? []) : [];
  return items.some((i) => leads(i.action)) || (screen.blocks ?? []).some((b) => !b.hidden && (b.kind === "button" ? leads(b.action) : b.kind === "menu" && b.items.some((i) => leads(i.action))));
}

/** Every action behind a button, menu item or menu bar entry of the front end. */
export function actionsOf(front: FrontEnd | undefined): FrontAction[] {
  const items = (front?.menu?.items ?? []).map((i) => i.action);
  for (const s of front?.screens ?? [])
    for (const b of s.blocks ?? []) {
      if (b.kind === "button") items.push(b.action);
      if (b.kind === "menu") items.push(...b.items.map((i) => i.action));
    }
  return items;
}

/** Put a button on the start screen: in its menu, before the last entries, or on its own. */
export function withButton(front: FrontEnd, label: string, action: FrontAction): FrontEnd {
  const start = startScreen(front);
  if (!start) return front;
  const blocks = start.blocks ?? [];
  const menu = blocks.find((b) => b.kind === "menu");
  const put = (list: MenuItem[]) => {
    const end = list.findIndex((i) => i.action.type === "settings" || i.action.type === "quit" || i.action.type === "back");
    const at = end < 0 ? list.length : end;
    return [...list.slice(0, at), { label, action }, ...list.slice(at)];
  };
  const next: Block[] = menu
    ? blocks.map((b) => (b === menu && b.kind === "menu" ? { ...b, items: put(b.items) } : b))
    : [...blocks, { ...newBlock("button", start, front), name: label, label, action } as Block];
  return { ...front, screens: front.screens!.map((s) => (s === start ? { ...s, blocks: next } : s)) };
}

/** Write the front end into the latest rules, keeping every other part. */
export function withFrontEnd(rules: GameRules, front: FrontEnd): GameRules {
  const out = { ...rules };
  if (!front || Object.keys(front).length === 0) delete out.frontEnd;
  else out.frontEnd = front;
  return out;
}

// ------------------------------------------------------------ collection

export interface CollectionEntry {
  cardId: string;
  owned: boolean;
  /** Copies the player has, when the game counts them (null: unlimited). */
  copies: number | null;
}

/** Every card with whether the player has it. No ownership list: everything is unlocked. */
export function collectionEntries(cardIds: string[], ownership: CardOwnership[] | null): CollectionEntry[] {
  const by = new Map((ownership ?? []).map((o) => [o.cardId, o]));
  return cardIds.map((cardId) => {
    if (!ownership) return { cardId, owned: true, copies: null };
    const o = by.get(cardId);
    if (!o) return { cardId, owned: false, copies: 0 };
    return { cardId, owned: o.allowed !== 0, copies: o.allowed };
  });
}

/** Percent of cards the player has (0 to 100, whole numbers). */
export function completion(entries: CollectionEntry[]): number {
  if (!entries.length) return 100;
  return Math.round((entries.filter((e) => e.owned).length / entries.length) * 100);
}

// ------------------------------------------------------------ table looks

/** The table a player sees: the chosen look, else the main table. */
export function tableLookFor(rules: GameRules, lookId: string | null | undefined): TableLayout | undefined {
  if (lookId) {
    const l = rules.frontEnd?.tableLooks?.find((x) => x.id === lookId);
    if (l) return applyStyle(l.table, rules.style);
  }
  return applyStyle(rules.table, rules.style);
}

export function newTableLook(front: FrontEnd, from: TableLayout | undefined, name: string): TableLook {
  return { id: freshId((front.tableLooks ?? []).map((l) => l.id), "look"), name, table: structuredClone(from ?? {}) };
}

const lookKey = (projectId: string) => `table-look:${projectId}`;
export function chosenTableLook(projectId: string): string | null {
  try {
    return localStorage.getItem(lookKey(projectId));
  } catch {
    return null;
  }
}
export function setChosenTableLook(projectId: string, id: string | null) {
  try {
    if (id) localStorage.setItem(lookKey(projectId), id);
    else localStorage.removeItem(lookKey(projectId));
  } catch {
    /* storage unavailable: the choice lasts for this screen only */
  }
}

export function moveBox(b: TableBox, dx: number, dy: number): TableBox {
  return clampBox({ ...b, x: b.x + dx, y: b.y + dy });
}
