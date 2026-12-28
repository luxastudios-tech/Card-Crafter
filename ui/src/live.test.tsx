import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FrontEnd, GameRules, SetupSnapshot } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  listAssets: vi.fn(),
  listDecks: vi.fn(),
  saveRules: vi.fn(),
  sampleProgress: vi.fn(),
  previewAsPlayer: vi.fn(),
  logFrontendError: vi.fn(),
}));
const mockPlayer = vi.hoisted(() => ({ progress: vi.fn(), takeGift: vi.fn(), tutorials: vi.fn(), singleShop: vi.fn(), liveShopOpens: vi.fn(() => Promise.resolve(false)), packStatus: vi.fn(), previewSet: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./player/api", async (orig) => ({ ...(await orig<typeof import("./player/api")>()), playerApi: mockPlayer }));

import { App } from "./App";
import { tidyCampaigns } from "./campaigns/model";
import { currentLook, restyle } from "./frontend/gameTheme";
import { LOOKS } from "./frontend/templates";
import { leftUntil } from "./live/Banner";
import { bannersOf, duplicateEvent, eventProblems, newEvent, readyEvent, removeEvent, removeTrack, setMember, tidyLive, withLive } from "./live/model";
import type { LiveEvent } from "./live/types";
import { PlayerShop } from "./player/PlayerCampaigns";
import { FrontEndShell } from "./frontend/FrontEndShell";
import { GIFT_LOOKS, giftsDesign, lacksTake } from "./live/giftsDesign";
import { GiftOffer, PlayerLive } from "./player/PlayerLive";
import { PreviewBar } from "./player/PreviewBar";
import { tidyProgression, usesOf } from "./progression/goals";
import type { ProgressView } from "./progression/goalTypes";
import { addDays, isOn, running, setAhead, timeLeft, today, upcoming, whenText } from "./shop/dates";

const cards = demoCards();
const coin = (id: string) => ({ id, currency: { name: id, starting: 0, perWin: 1, perLoss: 0, perMatch: 0, minTurns: 0 } });
const event = (more: Partial<LiveEvent> = {}): LiveEvent => ({ id: "e", name: "Winter Fair", dates: { from: "2026-12-20", until: "2027-01-05", yearly: true }, banner: { title: "Snow!" }, ...more });
let stored: SetupSnapshot;
const game = (): GameRules => ({
  ...demoSnapshot().rules,
  progression: { currencies: [coin("gems"), coin("candy")] },
  campaigns: {
    shops: [
      {
        id: "s",
        name: "Stall",
        tabs: [
          { id: "t1", label: "Things", shows: { type: "items" } },
          { id: "t2", label: "Mine", shows: { type: "collection" } },
        ],
        featured: [{ id: "f", banner: { title: "Two for one" }, item: "b" }],
        daily: { slots: 2, picks: [{ item: "a", off: 25, only: true }] },
        items: [
          { id: "a", sells: { type: "title", title: "Alone" }, price: { currency: "gems", amount: 8 } },
          { id: "b", name: "Big box", sells: { type: "title", title: "Boxer" }, with: [{ type: "card", cardId: cards[0].id, count: 2 }], decks: ["d"], price: { currency: "gems", amount: 20 }, limit: 2, limitEvery: "week" },
        ],
      },
    ],
  },
  live: { events: [event({ shops: ["s"] })], login: { enabled: true, days: [{ rewards: [{ type: "currency", currency: "gems", amount: 5 }] }, {}] }, tracks: [{ id: "t", name: "Path", perWin: 5, perLoss: 0, perMatch: 0, perQuest: 0, minTurns: 0, steps: [{ id: "s1", points: 5, rewards: [{ type: "title", title: "Walker" }] }, { id: "s2", points: 15 }] }] },
});
const progress = (more: Partial<ProgressView> = {}): ProgressView => ({
  money: [{ id: "gems", name: "gems", icon: "", amount: 50 }],
  looks: [],
  titles: [],
  packs: {},
  achievements: [],
  daily: [],
  weekly: [],
  live: { events: [{ id: "e", on: true, dates: { from: "2026-12-20", until: "2027-01-05" }, quests: [] }], tracks: [{ id: "t", dates: {}, points: 7, given: ["s1"] }], login: { taken: 0, ready: true } },
  ...more,
});

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 11, 24, 10) });
  localStorage.clear();
  window.location.hash = "";
  stored = { ...demoSnapshot(), rules: game() };
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(async () => structuredClone(stored));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue([]);
  mockApi.saveRules.mockImplementation(async (rules: GameRules) => {
    stored = { ...stored, rules };
    return rules;
  });
  mockApi.sampleProgress.mockImplementation(async () => progress());
  mockApi.previewAsPlayer.mockResolvedValue(undefined);
  mockPlayer.progress.mockImplementation(async () => progress());
  mockPlayer.tutorials.mockResolvedValue({ offer: false, tutorials: [] });
});
afterEach(() => {
  setAhead(0);
  vi.useRealTimers();
});

describe("days", () => {
  it("come back every year", () => {
    const d = { from: "2026-12-20", until: "2027-01-05", yearly: true };
    expect(isOn(d, "2026-12-19")).toBe(false);
    expect(isOn(d, "2027-01-05")).toBe(true);
    expect(isOn(d, "2027-01-06")).toBe(false);
    expect(running(d, "2029-01-01")).toEqual({ from: "2028-12-20", until: "2029-01-05" });
    expect(upcoming(d, "2027-02-01")).toEqual({ from: "2027-12-20", until: "2028-01-05" });
    expect(upcoming({ from: "2024-02-29", until: "2024-03-02", yearly: true }, "2025-01-01")).toEqual({ from: "2025-02-28", until: "2025-03-02" });
    expect(timeLeft(d, "2029-01-05")).toBe("Last day");
    expect(whenText(d, "2027-02-01")).toMatch(/^Starts .*, every year$/);
    expect(whenText({ until: "2026-01-01" }, "2026-02-01")).toMatch(/^Ended/);
  });
  it("follow the day a preview pretends", () => {
    setAhead(10);
    expect(today()).toBe("2027-01-03");
    expect(addDays("2027-01-03", 1)).toBe("2027-01-04");
    expect(leftUntil("2027-01-03")).toBe("14:00:00");
    expect(leftUntil("2027-01-05")).toBe("2 days 14 hours");
    expect(leftUntil("2027-01-02")).toBeNull();
  });
});

describe("events", () => {
  it("take their days along and give them back", () => {
    const start = withLive(game(), { events: [event()] });
    let r = setMember(start, "e", "currencies", "candy", true);
    r = setMember(r, "e", "items", "s/a", true);
    expect(r.live!.events![0]).toMatchObject({ currencies: ["candy"], items: ["s/a"] });
    // As the core stamps them when they are saved.
    const dates = { from: "2026-12-20", until: "2027-01-05", yearly: true };
    Object.assign(r.progression!.currencies![1], { dates, expires: true, converts: { per: 1, gives: 1 } });
    r.campaigns!.shops![0].items![0].dates = dates;
    const gone = removeEvent(r, "e");
    expect(gone.live!.events).toEqual([]);
    expect(gone.progression!.currencies![1]).toEqual(coin("candy"));
    expect(gone.campaigns!.shops![0].items![0]).not.toHaveProperty("dates");
    expect(setMember(r, "e", "currencies", "candy", false).progression!.currencies![1]).toEqual(coin("candy"));
  });
  it("come ready-made with all their parts", () => {
    const { rules, id } = readyEvent(game());
    const e = rules.live!.events!.find((x) => x.id === id)!;
    expect(e.quests).toHaveLength(3);
    expect(e.shops).toEqual(["s"]);
    expect(rules.progression!.currencies!.some((c) => c.id === e.currencies![0])).toBe(true);
    expect(rules.live!.tracks!.some((t) => t.id === e.tracks![0])).toBe(true);
    expect(eventProblems(rules, e).join()).toMatch(/Nothing costs Event tokens yet/);
    const twin = duplicateEvent(e);
    expect(twin.id).not.toBe(e.id);
    expect(twin.currencies).toBeUndefined();
    expect(removeTrack(rules, e.tracks![0]).live!.events!.find((x) => x.id === id)!.tracks).toEqual([]);
  });
  it("are saved without what is empty", () => {
    expect(tidyLive({ events: [], tracks: [], login: { enabled: false, days: [] } })).toBeUndefined();
    const e = tidyLive({ events: [{ ...newEvent(0), name: " A ", description: " ", items: [], leftover: { type: "expire" } }] })!.events![0];
    expect(Object.keys(e).sort()).toEqual(["announce", "banner", "dates", "id", "name"]);
    const track = tidyLive(game().live)!.tracks![0];
    expect(track.steps!.map((s) => s.points)).toEqual([5, 15]);
  });
  it("count as a use of a currency", () => {
    const r = withLive(game(), { events: [event({ leftover: { type: "convert", into: { to: "gems", per: 2, gives: 1 } } })] });
    const uses = usesOf(r, { currency: "gems" }).join();
    expect(uses).toMatch(/leftovers of the event "Winter Fair"/);
    expect(uses).toMatch(/a login gift/);
    expect(uses).toMatch(/the shop "Stall"/);
  });
});

describe("a shop's extras", () => {
  it("are tidied with what they point at", () => {
    const c = game().campaigns!;
    const s = c.shops![0];
    const out = tidyCampaigns({ shops: [{ ...s, items: [{ ...s.items![0], name: " ", limitEvery: "day", with: [], decks: [] }] }] })!.shops![0];
    expect(out.items![0]).toEqual({ id: "a", sells: { type: "title", title: "Alone" }, price: { currency: "gems", amount: 8 } });
    expect(out.featured![0].item).toBeUndefined();
    expect(out.daily).toEqual({ slots: 2, picks: [{ item: "a", off: 25, only: true }] });
    expect(tidyCampaigns(c)!.shops![0].items![1].limitEvery).toBe("week");
    // Nothing else a saved shop had is lost.
    expect(tidyCampaigns(tidyCampaigns(c))).toEqual(tidyCampaigns(c));
  });
  it("show events' banners first", () => {
    const r = game();
    expect(bannersOf(r, r.campaigns!.shops![0], "2026-12-24").map((b) => b.id)).toEqual(["e", "f"]);
    expect(bannersOf(r, r.campaigns!.shops![0], "2027-06-01").map((b) => b.id)).toEqual(["f"]);
  });
  it("sell deals and bundles in the Player", async () => {
    vi.useRealTimers();
    const shop = { bought: {}, money: progress().money, got: [], decks: { d: "Fire deck" }, deals: [{ item: "a", off: 25, price: 6, taken: false }] };
    mockPlayer.singleShop.mockResolvedValueOnce(shop);
    mockPlayer.packStatus.mockResolvedValue(null);
    stored.rules.live!.events = [];
    const user = userEvent.setup();
    render(<PlayerShop shopId="s" gameName="Game" />);
    const deals = await screen.findByRole("region", { name: "Today's deals" });
    // Sold only as a deal, so it is not on the shelf.
    expect(screen.getAllByText('The title "Alone"')).toHaveLength(1);
    expect(screen.getByText("The deck Fire deck")).toBeInTheDocument();
    expect(screen.getByText("2 left this week")).toBeInTheDocument();
    mockPlayer.singleShop.mockResolvedValueOnce({ ...shop, deals: [{ ...shop.deals[0], taken: true }] });
    await user.click(within(deals).getByRole("button", { name: 'Buy The title "Alone" for 6 gems today' }));
    expect(mockPlayer.singleShop).toHaveBeenLastCalledWith("s", "a", true);
    expect(await within(deals).findByRole("button", { name: 'The title "Alone" taken today' })).toBeDisabled();
    mockPlayer.singleShop.mockResolvedValueOnce({ ...shop, got: stored.rules.campaigns!.shops![0].items!.slice(1).flatMap((i) => [i.sells, ...i.with!]), gotDecks: ["Fire deck"] });
    await user.click(within(screen.getByRole("region", { name: "Featured" })).getByRole("button", { name: /^Buy Big box/ }));
    expect(mockPlayer.singleShop).toHaveBeenLastCalledWith("s", "b", undefined);
    expect(await screen.findByText(/You got The title "Boxer".*the deck Fire deck/)).toBeInTheDocument();
  });
  it("offer nothing that cannot be bought", async () => {
    vi.useRealTimers();
    const s = stored.rules.campaigns!.shops![0];
    // The banner's box is sold in another season, and the limit of the deal is used up.
    s.items![0].limit = 1;
    s.items![1].dates = { from: "2001-01-01", until: "2001-02-01" };
    stored.rules.live!.events = [];
    mockPlayer.singleShop.mockResolvedValue({ bought: { "s/a": 1 }, money: progress().money, got: [], decks: {}, deals: [{ item: "a", off: 25, price: 6, taken: false }] });
    mockPlayer.packStatus.mockResolvedValue(null);
    render(<PlayerShop shopId="s" gameName="Game" />);
    expect(await screen.findByRole("button", { name: 'The title "Alone" sold out' })).toBeDisabled();
    expect(screen.getByText("Two for one")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Buy Big box/ })).toBeNull();
  });
});

describe("the Player", () => {
  it("offers today's gift once and shows it taken", async () => {
    vi.useRealTimers();
    const user = userEvent.setup();
    mockPlayer.takeGift.mockResolvedValue(progress({ live: { events: [], tracks: [], login: { taken: 1, ready: false } } }));
    render(<GiftOffer snap={stored} cards={new Map(cards.map((c) => [c.id, c]))} />);
    await user.click(await screen.findByRole("button", { name: "Take today's gift" }));
    expect(await screen.findByRole("listitem", { name: "Day 1: taken" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByText("Day 1")).toBeNull();
  });
  it("waits with the gift while the tutorial is offered", async () => {
    vi.useRealTimers();
    mockPlayer.tutorials.mockResolvedValue({ offer: true, tutorials: [] });
    render(<GiftOffer snap={stored} cards={new Map()} />);
    await waitFor(() => expect(mockPlayer.tutorials).toHaveBeenCalled());
    expect(mockPlayer.progress).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  it("shows events with a way to their shop, and tracks", async () => {
    vi.useRealTimers();
    const run = vi.fn();
    const user = userEvent.setup();
    render(<PlayerLive run={run} />);
    const e = await screen.findByRole("region", { name: "Winter Fair" });
    await user.click(within(e).getByRole("button", { name: "Stall" }));
    expect(run).toHaveBeenCalledWith({ type: "shop", shop: "s" });
    const track = screen.getByRole("region", { name: "Path" });
    expect(within(track).getByRole("listitem", { name: "5 points: yours" })).toBeInTheDocument();
    expect(within(track).getByText("8 to go")).toBeInTheDocument();
  });
  it("moves the day of a preview", async () => {
    vi.useRealTimers();
    const user = userEvent.setup();
    mockPlayer.previewSet.mockResolvedValue({ persona: "new", day: "2027-01-01", ahead: 8 });
    const changed = vi.fn();
    render(<PreviewBar info={{ persona: "new", day: "2026-12-31", ahead: 7 }} onChange={changed} />);
    await user.click(screen.getByRole("button", { name: "Next day" }));
    expect(mockPlayer.previewSet).toHaveBeenCalledWith({ day: "2027-01-01" });
    await waitFor(() => expect(changed).toHaveBeenCalled());
    await user.click(screen.getByRole("button", { name: "Get rich" }));
    expect(mockPlayer.previewSet).toHaveBeenLastCalledWith({ persona: "rich" });
  });
});

describe("a daily gifts page of the creator's own", () => {
  const designed = (more: Partial<FrontEnd> = {}): FrontEnd => {
    const front: FrontEnd = { enabled: true, screens: [{ id: "home", name: "Home", blocks: [{ id: "g", kind: "button", label: "Gifts", action: { type: "gifts" }, box: { x: 0, y: 0, w: 20, h: 10 } }] }], ...more };
    const page = giftsDesign("realms", front, stored.rules);
    page.blocks = page.blocks!.map((b) => (b.kind !== "gifts" ? b : b.part === "take" ? { ...b, label: "Claim it" } : b.part === "days" ? { ...b, label: "Login #" } : b));
    page.blocks.push({ id: "shop", kind: "button", label: "To the shop", action: { type: "shop", shop: "s" }, box: { x: 0, y: 90, w: 10, h: 8 } });
    return { ...front, gifts: page };
  };
  const all = new Map(cards.map((c) => [c.id, c]));

  it("can start from every design, each with a way to take the gift", () => {
    for (const l of GIFT_LOOKS) {
      const s = giftsDesign(l.id, {}, stored.rules);
      expect(lacksTake(s)).toBe(false);
      expect(new Set(s.blocks!.map((b) => b.id)).size).toBe(s.blocks!.length);
    }
  });
  it("is what the Player offers when the game opens, without buttons that lead away", async () => {
    vi.useRealTimers();
    const user = userEvent.setup();
    stored.rules.frontEnd = designed();
    mockPlayer.takeGift.mockResolvedValue(progress({ live: { events: [], tracks: [], login: { taken: 1, ready: false } } }));
    render(<GiftOffer snap={stored} cards={all} gameName="Game" />);
    expect(await screen.findByText("Login 1")).toBeInTheDocument();
    expect(screen.getByText(/^Today: 5 gems/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "To the shop" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Claim it" }));
    expect(await screen.findByRole("listitem", { name: "Day 1: taken" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Taken" })).toBeDisabled();
  });
  it("stays Homebrew's own while the front end is off", async () => {
    vi.useRealTimers();
    stored.rules.frontEnd = designed({ enabled: false });
    render(<PlayerLive page="gifts" />);
    expect(await screen.findByRole("button", { name: "Take today's gift" })).toBeInTheDocument();
    expect(screen.queryByText("Login 1")).toBeNull();
  });
  it("fills the page of a designed front end, always with a way back", async () => {
    vi.useRealTimers();
    const user = userEvent.setup();
    stored.rules.frontEnd = designed();
    render(<FrontEndShell gameName="Game" gameKey="g" front={stored.rules.frontEnd} snap={stored} cards={cards} profile={null} ownership={null} saveProfile={async (p) => p} renderBuiltIn={(page, _a, _b, run) => (page === "gifts" ? <PlayerLive page="gifts" run={run} /> : <p>{page}</p>)} />);
    await user.click(screen.getByRole("button", { name: "Gifts" }));
    expect(await screen.findByRole("button", { name: "Claim it" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "To the shop" }));
    expect(screen.getByText("shop")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "← Back" }));
    await user.click(await screen.findByRole("button", { name: "← Back" }));
    expect(screen.getByRole("button", { name: "Gifts" })).toBeInTheDocument();
  });
  it("loses its own colors with the rest when a theme takes over everything", () => {
    stored.rules.frontEnd = designed();
    expect(restyle(stored.rules, LOOKS[0]).frontEnd!.gifts).toEqual(stored.rules.frontEnd.gifts);
    const days = restyle(stored.rules, LOOKS[0], true).frontEnd!.gifts!.blocks!.find((b) => b.id === "days");
    expect(days).toMatchObject({ part: "days", label: "Login #", days: {} });
  });
  it("is designed in Front End, starting from the link beside the gifts", async () => {
    stored.rules.frontEnd = { enabled: true, hub: { enabled: true } };
    const user = await open("Events");
    await user.click(await screen.findByRole("button", { name: "Daily gifts" }));
    await user.click(screen.getByRole("link", { name: "Design the page players see" }));
    await user.click(await screen.findByRole("button", { name: "Realms (morning)" }));
    await user.click(screen.getByRole("button", { name: "Take button" }));
    await user.type(screen.getByLabelText("Button label"), "Claim");
    await user.click(screen.getByRole("button", { name: "Gift calendar" }));
    await user.click(screen.getByLabelText("Say what each gift is"));
    await user.click(screen.getByRole("button", { name: "Hide Take button" }));
    expect(screen.getByText(/players cannot take their gift/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Show Take button" }));
    await user.selectOptions(screen.getByLabelText("Show the page"), "taken");
    expect(screen.getByRole("button", { name: "Taken" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^Save/ }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const page = stored.rules.frontEnd!.gifts!;
    expect(page.scene).toBe("morning");
    expect(page.blocks!.find((b) => b.id === "take")).toMatchObject({ label: "Claim" });
    expect(page.blocks!.find((b) => b.id === "days")).toMatchObject({ days: { noWords: true, fill: "#101f2c" } });
    await user.click(await screen.findByRole("button", { name: "Use Homebrew's own page" }));
    await user.click(screen.getByRole("button", { name: /^Save/ }));
    await waitFor(() => expect(stored.rules.frontEnd!.gifts).toBeUndefined());
  });
});

const open = async (page: string) => {
  vi.useRealTimers();
  window.location.hash = `#/${page.toLowerCase()}`;
  render(<App />);
  await screen.findByRole("heading", { name: page, level: 1 });
  return userEvent.setup();
};

describe("the Events screen", () => {
  it("builds an event and saves all it reaches", async () => {
    stored.rules.live = undefined;
    const user = await open("Events");
    await user.click(await screen.findByRole("button", { name: "Add a ready-made event" }));
    const box = screen.getByRole("group", { name: "Event New event" });
    await user.click(within(within(box).getByRole("group", { name: "In the shop" })).getByLabelText('The title "Alone" (Stall)'));
    await user.selectOptions(within(box).getByLabelText("What is left when it ends"), "convert");
    await user.click(within(within(box).getByRole("group", { name: "Table background" })).getByRole("button", { name: "Frost" }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const r = mockApi.saveRules.mock.calls[0][0] as GameRules;
    const e = r.live!.events![0];
    expect(e.items).toEqual(["s/a"]);
    expect(e.tableBackground).toEqual({ scene: "frost" });
    expect(e.leftover).toEqual({ type: "convert", into: { to: "gems", per: 10, gives: 1 } });
    expect(r.progression!.currencies!.map((c) => c.currency.name)).toEqual(["gems", "candy", "Event tokens"]);
    expect(r.zones).toEqual(stored.rules.zones);
  });
  it("sets up gifts and a track, and asks for a button", async () => {
    stored.rules.live = undefined;
    stored.rules.frontEnd = { enabled: true, screens: [{ id: "home", name: "Home", blocks: [{ id: "m", name: "M", kind: "menu", items: [], box: { x: 0, y: 0, w: 10, h: 10 } }] }] };
    const user = await open("Events");
    await user.click(await screen.findByRole("button", { name: "Daily gifts" }));
    await user.click(screen.getByLabelText("Players get a gift each day they open the game"));
    expect(within(screen.getByRole("list", { name: "Gifts" })).getAllByRole("listitem").length).toBeGreaterThanOrEqual(7);
    await user.click(screen.getByRole("button", { name: "Daily gifts: add one" }));
    await user.click(screen.getByRole("button", { name: "Reward tracks" }));
    await user.click(screen.getByRole("button", { name: "Add a reward track" }));
    await user.click(screen.getByRole("button", { name: "Add a prize" }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const r = mockApi.saveRules.mock.calls[0][0] as GameRules;
    expect(r.live!.login!.days).toHaveLength(7);
    expect(r.live!.tracks![0].steps!.map((s) => s.points)).toEqual([20, 40]);
    expect(JSON.stringify(r.frontEnd)).toContain('"gifts"');
  });
  it("opens the game as a player on the event's first day", async () => {
    stored.rules.live!.events = [event({ dates: { from: "2099-05-01", until: "2099-05-08" } })];
    const user = await open("Events");
    await user.click(await screen.findByRole("button", { name: "Try as a player" }));
    await user.click(screen.getByLabelText("A rich player, with plenty of every currency"));
    await user.click(screen.getByRole("button", { name: "Open the game" }));
    expect(mockApi.previewAsPlayer).toHaveBeenCalledWith({ persona: "rich", day: "2099-05-01" });
    expect(await screen.findByText(/opens in its own window/)).toBeInTheDocument();
  });
});

describe("themes", () => {
  const ember = LOOKS.find((l) => l.id === "ember")!;
  const frost = LOOKS.find((l) => l.id === "frost")!;
  it("change what nobody colored by hand, and follow one another", () => {
    const r = game();
    r.table = { ...r.table, theme: { zoneColor: "#123456", matAssetId: "pic" } };
    r.campaigns!.list = [{ id: "c", name: "C", map: { id: "m", name: "M", backgroundColor: "#aabbcc", blocks: [{ id: "t", name: "T", kind: "text", text: "Hi", color: "#010203", box: { x: 0, y: 0, w: 1, h: 1 } }] }, paths: { style: "dashed", color: "#ff0000" }, stops: [] }];
    const a = restyle(r, ember);
    expect(currentLook(a)?.id).toBe("ember");
    expect(a.table!.theme).toMatchObject({ zoneColor: "#123456", matAssetId: "pic", backgroundColor: ember.theme.backgroundColor });
    expect(a.campaigns).toEqual(r.campaigns);
    const b = restyle(a, frost);
    expect(b.table!.theme).toMatchObject({ zoneColor: "#123456", backgroundColor: frost.theme.backgroundColor });
    const all = restyle(b, ember, true);
    expect(all.table!.theme!.zoneColor).toBe(ember.theme.panelColor);
    const c = all.campaigns!.list![0];
    expect(c.map.backgroundColor).toBeUndefined();
    expect(c.map.blocks![0]).not.toHaveProperty("color");
    expect(c.paths).toEqual({ style: "dashed" });
  });
  it("are applied with one click", async () => {
    const user = await open("Themes");
    await user.click(await screen.findByRole("button", { name: "Tide" }));
    await user.click(screen.getByRole("button", { name: "Use Tide everywhere" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const r = mockApi.saveRules.mock.calls[0][0] as GameRules;
    expect(currentLook(r)?.id).toBe("tide");
    expect(await screen.findByRole("button", { name: "As it is: Tide" })).toBeInTheDocument();
    expect(tidyProgression(r.progression)).toEqual(tidyProgression(stored.rules.progression));
  });
});
