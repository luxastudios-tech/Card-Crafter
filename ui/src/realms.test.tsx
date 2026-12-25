// The ready-drawn front end ("Realms"): its helpers, the screens players
// see, the Pop-ups page and its settings on the Front End page.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Card, FrontEnd, GameRules, SetupSnapshot } from "./api/types";
import type { Shop } from "./campaigns/types";
import type { HubData, HubDriver } from "./hub/driver";
import type { PlayerDeck } from "./player/api";
import type { Look, ProgressView } from "./progression/goalTypes";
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
  testPackStatus: vi.fn(),
  customEffectReport: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";
import { FrontEndShell } from "./frontend/FrontEndShell";
import { featured, goodsOf } from "./hub/goods";
import { bestCards, MAX_POPUPS, newPopup, popupProblem, popupsToday, setPlace, showsFrontEnd, sources, tidyPopups } from "./hub/model";
import type { Popup } from "./hub/types";
import { foesOf, mayLead, wayOf } from "./hub/ways";

const base = demoSnapshot();
const cards = demoCards();
const named = (name: string) => cards.find((c) => c.name === name)!;
const popup = (p: Partial<Popup>): Popup => ({ id: "popup1", kind: "set", title: "Dawnstorm", shows: "cards", ...p });
const withRules = (patch: Partial<GameRules>): SetupSnapshot => ({ ...base, rules: { ...base.rules, ...patch } });

const deck = (id: string, name: string, own: Card[]): PlayerDeck => ({ id, name, description: "", cards: own.map((c) => ({ cardId: c.id, count: 2 })), secondary: {}, premade: true, missingCards: 0, createdAt: "", updatedAt: "" }) as unknown as PlayerDeck;
const decks = [deck("d1", "Fire deck", [named("Ember Scout")]), deck("d2", "Earth deck", [named("Moss Golem")])];
const looks: Look[] = [
  { id: "l1", name: "Forest playmat", kind: "playmat", color: "#1f3b28", price: { currency: "gem", amount: 60 } } as Look,
  { id: "l2", name: "Golden sleeves", kind: "sleeve", color: "#f0b429" } as Look,
];
const progression = { looks, currencies: [{ id: "gem", currency: { name: "Gems", icon: "◆" } }] } as never;
const progress = { money: [{ id: "gem", name: "Gems", icon: "◆", amount: 300 }], looks: [], titles: [], packs: {}, achievements: [], daily: [], weekly: [] } as unknown as ProgressView;
const data = (more: Partial<HubData> = {}): HubData => ({ decks, rivals: [], reports: Object.fromEntries(decks.map((d) => [d.id, { valid: true, problems: [] }])) as unknown as HubData["reports"], progress, packs: null, shops: {}, campaigns: [], runs: null, tournaments: null, stats: null, match: null, ...more });

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockResolvedValue(base);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue([]);
  mockApi.saveRules.mockResolvedValue(undefined);
  mockApi.customEffectReport.mockResolvedValue({ dependencies: [], warnings: [] });
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

describe("pop-ups", () => {
  it("shows those that are on and of today, in order", () => {
    const list = [popup({ id: "a" }), popup({ id: "b", off: true }), popup({ id: "c", dates: { from: "2001-01-01", until: "2001-02-01" } }), popup({ id: "d" })];
    expect(popupsToday({ list }).map((p) => p.id)).toEqual(["a", "d"]);
    expect(popupsToday(undefined)).toEqual([]);
  });

  it("puts a card in one place only and keeps five places", () => {
    const p = setPlace(setPlace(popup({}), 0, "x"), 3, "x");
    expect(p.cards).toEqual(["", "", "", "x", ""]);
  });

  it("fills a new one with what the game has", () => {
    const rules = { ...base.rules, packs: { enabled: true, packs: [{ id: "p1", name: "Dawn pack" }] } } as unknown as GameRules;
    expect(newPopup("set", ["popup2"], rules)).toMatchObject({ id: "popup3", title: "Dawn pack", pack: "p1", go: { type: "packs" } });
    expect(newPopup("video", [], base.rules).title).toBeTruthy();
  });

  it("offers the best five cards of each set", () => {
    const five = bestCards(cards, base);
    expect(five).toHaveLength(5);
    const last = base.rarities.at(-1)!.id;
    expect(cards.filter((c) => five.includes(c.id)).every((c) => c.values.rarity === last)).toBe(true);
    for (const s of sources(cards, base)) expect(s.cards.length).toBeLessThanOrEqual(5);
  });

  it("finds what is wrong with a web link, a heading and dates", () => {
    expect(popupProblem(popup({ title: " " }))).toMatch(/heading/);
    for (const link of ["http://a.com", "javascript:alert(1)", "https://localhost", "https://a.com/ b"]) expect(popupProblem(popup({ link }))).toMatch(/web link/);
    expect(popupProblem(popup({ link: "https://www.youtube.com/watch?v=abc" }))).toBeNull();
    expect(popupProblem(popup({ dates: { from: "2027-02-01", until: "2027-01-01" } }))).toMatch(/last day/);
  });

  it("saves nothing that is not set", () => {
    expect(tidyPopups({ list: [] })).toBeUndefined();
    expect(tidyPopups({ seconds: 7, list: [popup({ label: " ", off: undefined, cards: ["", ""], dates: {} })] })).toEqual({ list: [{ id: "popup1", kind: "set", title: "Dawnstorm", shows: "cards" }] });
  });
});

describe("what the screens work out", () => {
  it("lists the creator's free play opponents before the two levels, and keeps their own deck", () => {
    const opponent = (id: string, more: object) => ({ id, name: id, data: { base: "normal", ...more } });
    const snap = { ...base, aiOpponents: [opponent("Aurelia", { freeplay: true, deck: { type: "always", deckId: "d2" } }), opponent("Hidden", {})] } as unknown as SetupSnapshot;
    const foes = foesOf(snap, decks);
    expect(foes.map((f) => f.name)).toEqual(["Aurelia", "Easy", "Normal"]);
    // Without its deck the player picks one for it.
    expect(foesOf(snap, []).find((f) => f.name === "Aurelia")?.deck).toBeUndefined();
  });

  it("knows which cards may lead a deck", () => {
    const rules = { ...base.rules, deck: { ...base.rules.deck, leader: { eligible: { tags: ["Legendary"] } } } } as unknown as GameRules;
    const snap = { ...base, rules };
    expect(mayLead(named("Solara, Dawnstorm Herald"), snap, [])).toBe(true);
    expect(mayLead(named("Ember Scout"), snap, [])).toBe(false);
  });

  it("shows the part of a campaign around the next stop", () => {
    const stops = Array.from({ length: 12 }, (_, i) => ({ id: `s${i}`, name: `Stop ${i}` }));
    const way = wayOf({ stops } as never, { stops: stops.map((s, i) => ({ id: s.id, state: i < 6 ? "done" : i === 6 ? "open" : "locked" })) } as never);
    expect(way.next?.id).toBe("s6");
    expect(way.steps).toHaveLength(7);
    expect(way.steps.map((s) => s.stop.id)).toContain("s6");
    expect([way.done, way.all]).toEqual([6, 12]);
  });

  it("lists a look once when a shop sells it for the same price", () => {
    const item = (id: string, amount: number) => ({ id, sells: { type: "look", lookId: "l1" }, price: { currency: "gem", amount } });
    const snap = withRules({ progression, campaigns: { shops: [{ id: "s", name: "Shop", items: [item("i1", 60), item("i2", 40)] }] as unknown as Shop[] } as never });
    const goods = goodsOf(snap, data(), () => undefined);
    expect(goods.map((g) => [g.name, g.price.amount])).toEqual([
      ["Forest playmat", 60],
      ["Forest playmat", 40],
    ]);
    expect(featured(goods, []).hero).not.toBeNull();
    expect(goodsOf(snap, data({ progress: { ...progress, looks: ["l1"] } }), () => undefined).every((g) => g.state === "owned")).toBe(true);
  });

  it("counts as a front end without any screens", () => {
    expect(showsFrontEnd({ enabled: true, hub: { enabled: true } })).toBe(true);
    expect(showsFrontEnd({ enabled: true })).toBe(false);
    expect(showsFrontEnd({ hub: { enabled: true } })).toBe(false);
  });
});

describe("the screens", () => {
  const front: FrontEnd = { enabled: true, hub: { enabled: true }, popups: { list: [popup({ title: "Dawnstorm rising", cards: [named("Ember Scout").id], button: "See more", go: { type: "decks" } }), popup({ id: "popup2", kind: "video", title: "Watch the tour", button: "Watch", shows: "nothing", link: "https://www.youtube.com/watch?v=abc" })] } };
  const snap = withRules({ frontEnd: front, progression, packs: { enabled: false } as never });
  const driver = (d: Partial<HubDriver> = {}, more: Partial<HubData> = {}) =>
    ({ canBuild: true, load: vi.fn(async () => data(more)), table: vi.fn((m) => <p>Table: {m ? `${m.mode} ${m.computer ?? ""} ${m.decks.join(" ")}` : "goes on"}</p>), endMatch: vi.fn(async () => undefined), buyLook: vi.fn(async () => undefined), openLink: vi.fn(async () => undefined), ...d }) as unknown as HubDriver;
  const show = (hub: HubDriver, f = front) => render(<FrontEndShell gameName="Shattered Realms" gameKey="g" front={f} snap={{ ...snap, rules: { ...snap.rules, frontEnd: f } }} cards={cards} profile={null} ownership={null} saveProfile={async (p) => p} renderBuiltIn={() => null} hub={hub} />);
  const tab = (name: string) => within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name });

  it("opens on Home and leaves out tabs the game has nothing for", async () => {
    show(driver());
    expect(await screen.findByRole("heading", { name: "Dawnstorm rising" })).toBeInTheDocument();
    expect(within(screen.getByRole("navigation", { name: "Main" })).getAllByRole("button").map((b) => b.textContent)).toEqual(["Home", "Profile", "Decks", "Shop"]);
  });

  it("hides the tabs the creator hides", async () => {
    show(driver(), { ...front, hub: { enabled: true, hidden: ["shop"] } });
    await screen.findByRole("heading", { name: "Dawnstorm rising" });
    expect(screen.queryByRole("button", { name: "Shop" })).toBeNull();
  });

  it("asks before a pop-up opens a web page", async () => {
    const user = userEvent.setup();
    const hub = driver();
    show(hub);
    await user.click(await screen.findByRole("button", { name: "Watch" }));
    expect(hub.openLink).not.toHaveBeenCalled();
    expect(screen.getByText(/youtube\.com/)).toBeInTheDocument();
    await user.click(within(screen.getByRole("dialog")).getAllByRole("button").at(-1)!);
    await waitFor(() => expect(hub.openLink).toHaveBeenCalledWith("popup2"));
  });

  it("starts a match on one device with the decks picked", async () => {
    const user = userEvent.setup();
    const hub = driver();
    show(hub);
    await user.click(await screen.findByRole("button", { name: "Play" }));
    await user.click(screen.getByRole("button", { name: /Split screen/ }));
    await user.click(screen.getByRole("button", { name: "Start match" }));
    expect(await screen.findByText(/Table: hotseat/)).toBeInTheDocument();
    expect(vi.mocked(hub.table).mock.calls[0][0]).toMatchObject({ mode: "hotseat", start: true });
  });

  it("asks before a new match ends the one that is there", async () => {
    const user = userEvent.setup();
    const hub = driver({}, { match: "saved" });
    show(hub);
    await user.click(await screen.findByRole("button", { name: "Play" }));
    expect(screen.getByRole("button", { name: "Continue your match" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Against the computer/ }));
    await user.click(screen.getByRole("button", { name: "Start match" }));
    expect(hub.table).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "End it and start" }));
    await waitFor(() => expect(hub.endMatch).toHaveBeenCalled());
    expect(await screen.findByText(/Table: computer/)).toBeInTheDocument();
  });

  it("connects to nobody online in the preview", async () => {
    const user = userEvent.setup();
    const hub = driver();
    show(hub);
    await user.click(await screen.findByRole("button", { name: "Play" }));
    await user.click(screen.getByRole("button", { name: /Play online/ }));
    expect(screen.getByText("Play online in Homebrew Player")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Start match" })).toBeNull();
    expect(hub.table).not.toHaveBeenCalled();
  });

  it("buys a look after a question", async () => {
    const user = userEvent.setup();
    const hub = driver();
    show(hub);
    await screen.findByRole("heading", { name: "Dawnstorm rising" });
    await user.click(tab("Shop"));
    await user.click(await screen.findByRole("button", { name: "Buy Forest playmat" }));
    expect(hub.buyLook).not.toHaveBeenCalled();
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: /^Buy/ }));
    await waitFor(() => expect(hub.buyLook).toHaveBeenCalledWith("l1"));
    expect(await screen.findByText("Forest playmat is yours.")).toBeInTheDocument();
  });

  it("changes nothing in the preview", async () => {
    const user = userEvent.setup();
    const hub = driver({ preview: true });
    show(hub);
    await screen.findByRole("heading", { name: "Dawnstorm rising" });
    expect(document.documentElement.dataset.frontEnd).toBeUndefined();
    await user.click(tab("Shop"));
    await user.click(await screen.findByRole("button", { name: "Buy Forest playmat" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: /^Buy/ }));
    expect(await screen.findByText(/This is a preview/)).toBeInTheDocument();
    expect(hub.buyLook).not.toHaveBeenCalled();
  });
});

describe("the creator's pages", () => {
  const open = async (hash: string, title: string) => {
    window.location.hash = hash;
    render(<App />);
    await screen.findByRole("heading", { name: title, level: 1 });
  };
  const saved = () => (mockApi.saveRules.mock.calls.at(-1)![0] as GameRules).frontEnd!;

  it("keeps everything about the front end together in the menu", async () => {
    await open("#/popups", "Pop-ups");
    const names = ["Front End", "Events", "Pop-ups", "Shop", "Rewards", "Campaigns", "Themes"];
    const links = screen.getAllByRole("link").map((l) => l.textContent?.trim());
    const at = links.indexOf("Front End");
    expect(links.slice(at, at + names.length)).toEqual(names);
  });

  it("makes a pop-up with the cards picked and saves only that", async () => {
    const user = userEvent.setup();
    mockApi.getSetup.mockResolvedValue(withRules({ frontEnd: { enabled: true, hub: { enabled: true }, theme: { textColor: "#ffffff" } } }));
    await open("#/popups", "Pop-ups");
    await user.click(await screen.findByRole("button", { name: "New set" }));
    const heading = screen.getByRole("textbox", { name: "Heading" });
    await user.clear(heading);
    expect(screen.getByRole("button", { name: "Save changes" })).toBeDisabled();
    await user.type(heading, "Dawnstorm");
    await user.click(screen.getByRole("button", { name: /^Place 2:/ }));
    await user.type(screen.getByRole("searchbox", { name: "Find a card" }), "Ember Scout");
    await user.click(within(screen.getByRole("group", { name: "Choices" })).getByRole("button", { name: "Ember Scout" }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(saved().theme).toEqual({ textColor: "#ffffff" });
    expect(saved().popups!.list![0]).toMatchObject({ title: "Dawnstorm", shows: "cards" });
    expect(saved().popups!.list![0].cards![1]).toBe(named("Ember Scout").id);
  });

  it("offers no sixth pop-up", async () => {
    const list = Array.from({ length: MAX_POPUPS }, (_, i) => popup({ id: `popup${i + 1}`, title: `News ${i + 1}` }));
    mockApi.getSetup.mockResolvedValue(withRules({ frontEnd: { enabled: true, hub: { enabled: true }, popups: { list } } }));
    await open("#/popups", "Pop-ups");
    expect(await screen.findByText(/Five is the most/)).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Add a pop-up" })).toBeNull();
  });

  it("changes a background, hides a tab, and offers only what Realms uses", async () => {
    const user = userEvent.setup();
    mockApi.getSetup.mockResolvedValue(withRules({ frontEnd: { enabled: true, hub: { enabled: true } } }));
    await open("#/front-end", "Front End");
    const realms = await screen.findByRole("region", { name: "Realms screens" });
    await user.click(within(within(realms).getByRole("group", { name: "Screens" })).getByRole("button", { name: "Shop" }));
    await user.click(within(within(realms).getByRole("group", { name: "Background" })).getAllByRole("button", { pressed: false })[0]);
    await user.click(within(realms).getByRole("checkbox", { name: "Players see this tab" }));
    expect(screen.queryByRole("tab", { name: "Menu bar" })).toBeNull();
    await user.click(screen.getByRole("tab", { name: "Theme" }));
    expect(screen.getByLabelText("Logo")).toBeInTheDocument();
    expect(screen.queryByLabelText("Background color")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Save front end" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect(saved().hub).toMatchObject({ enabled: true, hidden: ["shop"] });
    expect(saved().hub!.backgrounds!.shop!.scene).toBeTruthy();
  });
});
