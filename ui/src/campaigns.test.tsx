import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GameRules, SetupSnapshot } from "./api/types";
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
  testCampaign: vi.fn(),
  logFrontendError: vi.fn(),
}));
const mockPlayer = vi.hoisted(() => ({ decks: vi.fn(), campaigns: vi.fn(), campaignStep: vi.fn(), startCampaignMatch: vi.fn(), singleShop: vi.fn(), liveShopOpens: vi.fn(() => Promise.resolve(false)), campaignOpen: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./player/api", async (orig) => ({ ...(await orig<typeof import("./player/api")>()), playerApi: mockPlayer }));
vi.mock("./routes/GameTable", async (orig) => ({ ...(await orig<typeof import("./routes/GameTable")>()), PlayTable: () => <p>The table</p> }));

import { App } from "./App";
import { connect, cleanPaths, freshView, lacksPart, mergeRewards, partsOf, neededPart, problemsOf, removeStop, stopScreen, SCREEN_PRESETS, STOP_TYPES, tidyCampaigns } from "./campaigns/model";
import type { Campaign, CampaignRules, CampaignView, Stop } from "./campaigns/types";
import { PlayerCampaigns, PlayerShop } from "./player/PlayerCampaigns";
import { usesOf } from "./progression/goals";

const cards = demoCards();
const card = cards[0];
let stored: SetupSnapshot;
const at = (id: string, x: number, more: Partial<Stop>): Stop => ({ id, name: id, x, y: 50, size: 10, does: { type: "reward" }, ...more });
const tide: Campaign = {
  id: "tide",
  name: "The Tide",
  map: { id: "map", name: "Map" },
  stops: [
    at("Sailor", 10, { does: { type: "conversation", lines: [{ speaker: "Ada", text: "Ahoy" }, { text: "The sea is calm." }] } }),
    at("Fork", 30, { after: [{ stop: "Sailor" }], does: { type: "choice", options: [{ id: "sea", label: "By sea" }, { id: "land", label: "By land" }] } }),
    at("Pirates", 50, { after: [{ stop: "Fork", option: "sea" }], does: { type: "battle", deck: "d1", retry: { currency: "gem", amount: 3 } } }),
    at("Stall", 50, { y: 80, after: [{ stop: "Fork", option: "land" }], does: { type: "shop", shop: "stall" } }),
    at("Chest", 80, { after: [{ stop: "Pirates" }, { stop: "Stall" }], secret: true, does: { type: "reward", pick: 1 }, rewards: [{ reward: { type: "card", cardId: card.id, count: 1 } }, { reward: { type: "currency", currency: "gem", amount: 9 } }] }),
  ],
};
const rules: CampaignRules = { list: [tide], shops: [{ id: "stall", name: "Stall", campaign: "tide", items: [{ id: "one", sells: { type: "card", cardId: card.id, count: 1 }, price: { currency: "gem", amount: 4 }, limit: 2 }, { id: "two", sells: { type: "title", title: "Rich" }, price: { currency: "gem", amount: 400 } }] }] };
const view = (states: Record<string, "locked" | "open" | "done" | "hidden">, more: Partial<CampaignView> = {}): CampaignView => ({
  ...freshView(tide),
  started: true,
  money: [{ id: "gem", name: "Gems", icon: "", amount: 10 }],
  stops: tide.stops!.map((s) => ({ id: s.id, state: states[s.id] ?? "locked" })),
  ...more,
});

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  window.location.hash = "";
  stored = demoSnapshot();
  stored = { ...stored, rules: { ...stored.rules, progression: { currencies: [{ id: "gem", currency: { name: "Gems", starting: 5 } as never }] }, campaigns: structuredClone(rules) } };
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(() => Promise.resolve(stored));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue([{ id: "d1", name: "Pirate crew", cards: [], kind: "primary" }]);
  mockApi.saveRules.mockImplementation((r: GameRules) => {
    stored = { ...stored, rules: r };
    return Promise.resolve(r);
  });
  mockPlayer.decks.mockResolvedValue([{ id: "p1", name: "My deck", cards: [], premade: false, missingCards: 0 }]);
});

describe("campaign helpers", () => {
  it("connects stops both ways and refuses circles", () => {
    const stops = tide.stops!;
    expect(connect(stops, "Pirates", "Sailor")).toBeNull();
    expect(connect(stops, "Sailor", "Sailor")).toBeNull();
    const more = connect(stops, "Sailor", "Chest")!;
    expect(more[4].after).toHaveLength(3);
    expect(connect(more, "Sailor", "Chest")![4].after).toEqual(stops[4].after);
  });

  it("keeps the way open when a stop or an option goes", () => {
    const rest = removeStop(tide.stops!, "Fork");
    expect(rest.find((s) => s.id === "Pirates")!.after).toEqual([{ stop: "Sailor" }]);
    const changed = tide.stops!.map((s) => (s.id === "Fork" ? { ...s, does: { type: "reward" as const } } : s));
    expect(cleanPaths(changed)[2].after).toEqual([{ stop: "Fork" }]);
    expect(cleanPaths(tide.stops!)).toEqual(tide.stops);
  });

  it("gives every kind of stop ready screens that work", () => {
    for (const t of STOP_TYPES)
      for (const p of SCREEN_PRESETS) {
        const s = stopScreen(t.type, p.id);
        expect(lacksPart(s, t.type)).toBe(false);
        expect(new Set(s.blocks!.map((b) => b.id)).size).toBe(s.blocks!.length);
        expect(partsOf(t.type)).toContain(neededPart(t.type));
      }
  });

  it("names what is missing", () => {
    expect(problemsOf(tide, rules, new Set(["d1"])).size).toBe(0);
    const bad = problemsOf({ ...tide, stops: [at("a", 1, { after: [{ stop: "b" }], does: { type: "battle", deck: "" } })] }, {}, new Set());
    expect(bad.get("")).toEqual(["No stop is open from the start."]);
    expect(bad.get("a")).toEqual(["Choose the opponent's deck."]);
  });

  it("tidies, keeps rewards with their settings, and finds uses", () => {
    expect(tidyCampaigns({ list: [], shops: [], onlyCards: [] })).toBeUndefined();
    const own = tidyCampaigns({ list: [{ ...tide, stops: [{ ...tide.stops![4], rewards: [{ reward: { type: "card", cardId: "x", count: 1 }, stays: true }] }] }] })!;
    expect(own.list![0].stops![0].rewards).toEqual([{ reward: { type: "card", cardId: "x", count: 1 } }]);
    const [a, b] = [{ type: "card" as const, cardId: "a", count: 1 }, { type: "card" as const, cardId: "b", count: 1 }];
    expect(mergeRewards([{ reward: a }, { reward: b, stays: true }], [b])).toEqual([{ reward: b, stays: true }]);
    expect(mergeRewards([{ reward: b, stays: true }], [{ ...b, count: 2 }])[0].stays).toBe(true);
    expect(usesOf(stored.rules, { currency: "gem" })).toEqual(['the stop "Pirates" of The Tide', 'the stop "Chest" of The Tide', 'the shop "Stall"']);
  });
});

describe("the studio's Shop page", () => {
  it("builds a shop with tabs, turns selling on, and leaves the rest alone", async () => {
    delete stored.rules.campaigns;
    const before = structuredClone(stored.rules.progression);
    window.location.hash = "#/shop";
    render(<App />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Make a shop with tabs" }));
    const front = screen.getByRole("tablist", { name: "Shop: tabs" });
    expect(within(front).getAllByRole("tab").map((t) => t.textContent)).toEqual(["Card packs", "Cards", "Decks"]);
    await user.click(within(front).getByRole("tab", { name: "Cards" }));
    await user.click(screen.getByRole("button", { name: "Add cards" }));
    const shelf = screen.getByRole("dialog");
    for (const c of cards.slice(0, 2)) {
      await user.clear(within(shelf).getByLabelText("Search cards"));
      await user.type(within(shelf).getByLabelText("Search cards"), c.name);
      await user.click(within(shelf).getByRole("button", { name: c.name }));
    }
    await user.click(within(shelf).getByRole("button", { name: /^Add 2/ }));
    await user.clear(screen.getByLabelText("Tab name"));
    await user.type(screen.getByLabelText("Tab name"), "Singles");
    await user.click(screen.getByRole("button", { name: `Details of ${cards[0].name}` }));
    await user.click(within(screen.getByRole("group", { name: `Days of ${cards[0].name}` })).getByLabelText("Limited time"));
    await user.selectOptions(screen.getByLabelText("Add a tab"), "collection");
    await user.click(screen.getByText(/^Money:/));
    await user.click(screen.getByRole("button", { name: "Add an event currency" }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await screen.findByText("Shop saved.");
    const saved = mockApi.saveRules.mock.calls[0][0] as GameRules;
    const shop = saved.campaigns!.shops![0];
    expect(shop.tabs!.map((t) => [t.label, t.shows.type])).toEqual([["Card packs", "packs"], ["Singles", "items"], ["Decks", "decks"], ["My cards", "collection"]]);
    expect(shop.items!.map((i) => i.tab)).toEqual([shop.tabs![1].id, shop.tabs![1].id]);
    expect(saved.packs).toMatchObject({ enabled: true, shop: { enabled: true } });
    expect(shop.items![0].dates).toEqual({ from: expect.stringMatching(/^\d{4}-\d\d-\d\d$/), until: expect.any(String) });
    expect(shop.items![1].dates).toBeUndefined();
    const [gems, event] = saved.progression!.currencies!;
    expect({ ...saved.progression, currencies: [gems] }).toEqual(before);
    expect(event).toMatchObject({ currency: { name: "Event tokens" }, dates: { until: expect.any(String) }, expires: true });
  });
});

describe("the studio's Campaigns screen", () => {
  const open = async () => {
    window.location.hash = "#/campaigns";
    render(<App />);
    return userEvent.setup();
  };

  it("makes a campaign, adds stops along a path and saves only its part", async () => {
    delete stored.rules.campaigns;
    stored.scenarios = [{ id: "ambush", name: "Ambush", data: { turn: 3, activePlayer: 0 } } as SetupSnapshot["scenarios"][number]];
    const before = JSON.stringify(stored.rules);
    const user = await open();
    await user.click(await screen.findByRole("button", { name: "Make the first campaign" }));
    await user.click(screen.getByRole("button", { name: "Start with an empty map" }));
    await user.click(screen.getByRole("button", { name: "Add battle" }));
    const panel = screen.getByRole("group", { name: "Editing Battle" });
    expect(within(panel).getByText("Choose the opponent's deck.")).toBeInTheDocument();
    expect(within(panel).getByText("Welcome")).toBeInTheDocument();
    await user.selectOptions(within(panel).getByLabelText("Plays this deck"), "d1");
    await user.selectOptions(within(panel).getByLabelText("Who begins"), "player");
    await user.selectOptions(within(panel).getByLabelText("Starts from"), "ambush");
    expect(within(panel).getByLabelText("Who begins")).toBeDisabled();
    await user.click(within(panel).getByLabelText("Trying again after a loss costs something"));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await screen.findByText("Campaigns saved.");
    const { campaigns, ...rest } = mockApi.saveRules.mock.calls[0][0] as GameRules;
    expect(JSON.stringify(rest)).toBe(before);
    const [first, second] = campaigns!.list![0].stops!;
    expect(second.after).toEqual([{ stop: first.id }]);
    expect(second.does).toMatchObject({ type: "battle", deck: "d1", scenario: "ambush", retry: { currency: "gem", amount: 10 } });
  });

  it("starts from a ready-made map, says what is missing and takes stops off with Delete", async () => {
    delete stored.rules.campaigns;
    stored.rules.packs = { enabled: true, packs: [{ id: "deep", name: "Deep pack", cardsPerPack: 5, cards: cards.map((c) => c.id), campaignOnly: true }] } as GameRules["packs"];
    const user = await open();
    await user.click(await screen.findByRole("button", { name: "Make the first campaign" }));
    const dialog = screen.getByRole("dialog");
    await user.clear(within(dialog).getByLabelText("Name"));
    await user.type(within(dialog).getByLabelText("Name"), "The Isles");
    await user.click(within(dialog).getByRole("button", { name: "Use the map The road" }));
    expect(screen.getByText(/Everything is in place/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add card pack" }));
    const gift = screen.getByRole("group", { name: "Editing Deep pack" });
    expect(within(gift).getByText(/Found only in campaigns\./)).toBeInTheDocument();
    await user.keyboard("{Delete}");
    expect(screen.queryByRole("button", { name: "Deep pack: reward" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Add battle" }));
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Battle: battle" }).closest(".designer-overlay")!);
    const todo = screen.getByRole("group", { name: "Still to do" });
    expect(within(todo).getByText("Choose the opponent's deck.")).toBeInTheDocument();
    await user.click(within(todo).getByRole("button", { name: "Battle" }));
    expect(screen.getByRole("group", { name: "Editing Battle" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Delete stop" }));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await screen.findByText("Campaigns saved.");
    const saved = (mockApi.saveRules.mock.calls[0][0] as GameRules).campaigns!;
    expect(saved.list![0]).toMatchObject({ name: "The Isles" });
    expect(saved.list![0].stops).toHaveLength(7);
    expect(saved.shops![0].campaign).toBe(saved.list![0].id);
  });

  it("designs a stop's own screen from a ready look", async () => {
    const user = await open();
    const stop = await screen.findByRole("button", { name: "Sailor: conversation" });
    await user.pointer([{ keys: "[MouseLeft]", target: stop }]);
    await user.click(await screen.findByRole("button", { name: "Design its screen" }));
    await user.selectOptions(screen.getByLabelText("Start from"), "meadow");
    const canvas = screen.getByRole("region", { name: "Conversation" });
    expect(within(canvas).getByText("Ahoy")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Swaying grass" }));
    expect(screen.getByRole("group", { name: "Block properties" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Conversation" }));
    await user.click(screen.getByRole("button", { name: "Delete" }));
    expect(screen.getByText("Add conversation, or players cannot go on.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(screen.queryByText("Add conversation, or players cannot go on.")).toBeNull();
  });

  it("ties a shop to a campaign and marks cards as found only there", async () => {
    const user = await open();
    await user.click(await screen.findByRole("button", { name: "Shops" }));
    await user.click(screen.getByRole("button", { name: "Stall" }));
    expect(screen.getByLabelText("Campaign shop")).toBeChecked();
    expect(screen.getByLabelText("Campaign shop")).toBeDisabled();
    expect(screen.queryByLabelText("Stays in this campaign")).toBeNull();
    await user.click(screen.getByRole("button", { name: `Details of ${card.name}` }));
    await user.click(screen.getByLabelText("Found only in campaigns"));
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await screen.findByText("Campaigns saved.");
    expect((mockApi.saveRules.mock.calls[0][0] as GameRules).campaigns!.onlyCards).toEqual([card.id]);
  });
});

describe("campaigns in Homebrew Player", () => {
  const show = async (v: CampaignView) => {
    mockPlayer.campaigns.mockResolvedValue([v]);
    render(<PlayerCampaigns gameId="g" gameName="Tide" afterMatch={async () => null} />);
    await screen.findByRole("region", { name: "The Tide", hidden: false }).catch(() => screen.findAllByRole("region", { name: "The Tide" }));
    return userEvent.setup();
  };

  it("reads a conversation to the end and shows the map again", async () => {
    mockPlayer.campaignStep.mockResolvedValue({ view: view({ Sailor: "done", Fork: "open" }), got: [{ type: "currency", currency: "gem", amount: 5 }] });
    const user = await show(view({ Sailor: "open", Chest: "hidden" }, { started: false }));
    expect(screen.queryByRole("button", { name: /Chest/ })).toBeNull();
    expect(screen.getByRole("button", { name: "Fork: choice, locked" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Sailor: conversation, open" }));
    expect(screen.getByText("Ahoy")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(screen.getByRole("button", { name: "Go on" }));
    expect(mockPlayer.campaignStep).toHaveBeenCalledWith("tide", { type: "finish", stop: "Sailor", picks: [] });
    await user.click(within(await screen.findByRole("dialog", { name: "You got" })).getByRole("button", { name: "Continue" }));
    expect(screen.getByRole("button", { name: "Fork: choice, open" })).toBeEnabled();
  });

  it("chooses a path, picks a reward and buys", async () => {
    mockPlayer.campaignStep.mockResolvedValue({ view: view({ Fork: "done", Stall: "open", Chest: "open" }), got: [] });
    const user = await show(view({ Fork: "open", Stall: "open", Chest: "open" }));
    await user.click(screen.getByRole("button", { name: "Fork: choice, open" }));
    await user.click(screen.getByRole("button", { name: "By land" }));
    expect(mockPlayer.campaignStep).toHaveBeenLastCalledWith("tide", { type: "choose", stop: "Fork", option: "land" });
    await user.click(await screen.findByRole("button", { name: "Chest: reward, open" }));
    expect(screen.getByRole("button", { name: "Take it" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: /Gems/, pressed: false }));
    await user.click(screen.getByRole("button", { name: "Take it" }));
    expect(mockPlayer.campaignStep).toHaveBeenLastCalledWith("tide", { type: "finish", stop: "Chest", picks: [1] });
    await user.click(await screen.findByRole("button", { name: "Stall: shop, open" }));
    expect(screen.getByRole("button", { name: /Buy The title "Rich"/ })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: new RegExp(`Buy ${card.name}`) }));
    expect(mockPlayer.campaignStep).toHaveBeenLastCalledWith("tide", { type: "buy", stop: "Stall", item: "one" });
  });

  it("brings a second deck only to a battle it fits", async () => {
    mockPlayer.startCampaignMatch.mockResolvedValue({});
    const deck = { ...stored.rules.deck, secondary: { label: "Side deck" } as never };
    stored = { ...stored, rules: { ...stored.rules, deck, formats: [{ id: "small", name: "Small", deck } as never] } };
    mockPlayer.decks.mockResolvedValue([
      { id: "p1", name: "My deck", cards: [], premade: false, missingCards: 0 },
      { id: "p2", name: "Small deck", cards: [], premade: false, missingCards: 0, formatId: "small" },
      { id: "s1", name: "Extra", cards: [], premade: false, missingCards: 0, kind: "secondary" },
    ]);
    const v = view({ Pirates: "open", Sailor: "open" });
    v.stops[0].format = "small";
    v.stops[2].payAgain = true;
    const battle = stored.rules.campaigns!.list![0].stops!;
    battle[0].does = { type: "battle", deck: "d1" };
    const user = await show(v);
    await user.click(screen.getByRole("button", { name: "Pirates: battle, open" }));
    await user.selectOptions(screen.getByLabelText("Side deck"), "Extra");
    await user.click(screen.getByRole("button", { name: /map/i }));
    await user.click(screen.getByRole("button", { name: "Sailor: battle, open" }));
    expect(screen.getByLabelText("Side deck")).toHaveValue("");
    await user.click(screen.getByRole("button", { name: "Fight" }));
    expect(await screen.findByText("The table")).toBeInTheDocument();
    expect(mockPlayer.startCampaignMatch).toHaveBeenCalledWith("tide", "Sailor", "p2", null, "");
  });

  it("says what another try costs and opens the table", async () => {
    mockPlayer.startCampaignMatch.mockResolvedValue({});
    const v = view({ Pirates: "open" });
    v.stops[2].payAgain = true;
    const user = await show(v);
    await user.click(screen.getByRole("button", { name: "Pirates: battle, open" }));
    expect(screen.getByLabelText("Your deck")).toHaveValue("p1");
    await user.click(screen.getByRole("button", { name: /Try again for 3 Gems/ }));
    expect(await screen.findByText("The table")).toBeInTheDocument();
    expect(mockPlayer.startCampaignMatch).toHaveBeenCalledWith("tide", "Pirates", "p1", null, "");
    await user.click(screen.getByRole("button", { name: "← The Tide" }));
    await waitFor(() => expect(mockPlayer.campaigns).toHaveBeenCalledTimes(2));
  });

  it("opens the packs a stop gave, right on the map", async () => {
    const pack = { id: "deep", name: "Deep pack", cardsPerPack: 1, cards: [card.id], campaignOnly: true, look: { color: "#123", color2: "#456", textColor: "#fff", imageFit: "window" } };
    stored.rules.packs = { enabled: true, packs: [pack] } as GameRules["packs"];
    const pulled = [{ cardId: card.id, isNew: true }];
    mockPlayer.campaignOpen.mockResolvedValue({ view: view({ Sailor: "done" }), opening: { packId: "deep", cards: pulled, packs: [pulled], status: {} } });
    const user = await show(view({ Sailor: "done" }, { packs: { deep: 1 } }));
    await user.click(await screen.findByRole("button", { name: "Packs to open (1)" }));
    const stage = await screen.findByLabelText("Drag across the top of the pack to open it");
    stage.getBoundingClientRect = () => ({ left: 0, top: 0, width: 240, height: 380, right: 240, bottom: 380, x: 0, y: 0, toJSON: () => ({}) });
    fireEvent.pointerDown(stage, { clientX: 220, pointerId: 3 });
    fireEvent.pointerMove(stage, { clientX: 20, pointerId: 3 });
    await waitFor(() => expect(mockPlayer.campaignOpen).toHaveBeenCalledWith("tide", "deep", 1));
    await user.click(await screen.findByRole("button", { name: "Done" }, { timeout: 3000 }));
    expect(screen.queryByRole("button", { name: /Packs to open/ })).toBeNull();
  });

  it("sells an item only on its days", async () => {
    const [item, other] = rules.shops![0].items!;
    stored.rules.campaigns = { shops: [{ ...rules.shops![0], campaign: undefined, items: [{ ...item, dates: { until: "2020-01-01" } }, { ...other, dates: { until: "2999-01-01" } }] }] };
    mockPlayer.singleShop.mockResolvedValue({ bought: {}, money: [{ id: "gem", name: "Gems", icon: "", amount: 9 }, { id: "old", name: "Old tokens", icon: "", amount: 0, closed: true }], got: [] });
    render(<PlayerShop shopId="stall" gameName="Tide" />);
    expect(await screen.findByText(/^Until /)).toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "For sale" })).getAllByRole("listitem")).toHaveLength(1);
    expect(screen.queryByText(/Old tokens/)).toBeNull();
  });

  it("sells single things in a shop of its own", async () => {
    stored.rules.campaigns = { shops: [{ ...rules.shops![0], campaign: undefined }] };
    mockPlayer.singleShop.mockImplementation((_: string, item: string | null) => Promise.resolve({ bought: item ? { "stall/one": 2 } : {}, money: [{ id: "gem", name: "Gems", icon: "", amount: 9 }], got: [] }));
    render(<PlayerShop shopId="stall" gameName="Tide" />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: new RegExp(`Buy ${card.name}`) }));
    expect(await screen.findByText("Sold out")).toBeInTheDocument();
  });
});
