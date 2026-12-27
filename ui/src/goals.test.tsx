import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FrontEnd, GameRules, PackStatus, PlayerProfile, SetupSnapshot } from "./api/types";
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
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));

import { App } from "./App";
import { PacksScreen } from "./packs/PacksScreen";
import { ProfileEditor } from "./frontend/FrontEndShell";
import { presetFrontEnd } from "./frontend/model";
import { GoalsView, nextQuests, timeUntil } from "./progression/GoalsView";
import { LooksView } from "./progression/LooksView";
import { NewsToasts, newsMayHaveCome } from "./progression/NewsToasts";
import { cleanStyle, deckStyleOf, frontFor, goalText, rewardProblem, rewardText, tidyProgression } from "./progression/goals";
import type { Goal, ProgressView, ProgressionRules } from "./progression/goalTypes";
import { dressOf } from "./progression/lookArt";

const cards = demoCards();
const cardMap = new Map(cards.map((c) => [c.id, c]));
const name = (id: string) => cardMap.get(id)?.name;
let stored: SetupSnapshot;
const el = demoSnapshot().elements[0];

beforeEach(() => {
  localStorage.clear();
  Object.values(mockApi).forEach((f) => f.mockReset());
  stored = demoSnapshot();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(async () => structuredClone(stored));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.listDecks.mockResolvedValue([{ id: "d1", name: "Starter", description: "", isDemo: false, cards: [], createdAt: "", updatedAt: "" }]);
  mockApi.saveRules.mockImplementation(async (rules: GameRules) => {
    stored = { ...stored, rules };
    return rules;
  });
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

const goal = (more: Partial<Goal>): Goal => ({ id: "g", name: "G", kind: "win", count: 1, ...more });
const progress = (more: Partial<ProgressView> = {}): ProgressView => ({ money: [], looks: [], titles: [], packs: {}, achievements: [], daily: [], weekly: [], ...more });
const withRules = (progression: ProgressionRules): SetupSnapshot => ({ ...stored, rules: { ...stored.rules, progression } });

describe("goals in words", () => {
  it("say what to do and when it counts", () => {
    const t = (g: Partial<Goal>) => goalText(goal(g), stored, name);
    expect(t({})).toBe("Win a match.");
    expect(t({ count: 3, computerOnly: true, maxTurns: 8 })).toBe("Win 3 matches against the computer by turn 8.");
    expect(t({ deck: { elementIds: [el.id] } })).toBe(`Win a match with only ${el.name} cards in your deck.`);
    expect(t({ kind: "playCards", count: 5, cards: { elementIds: [el.id] }, oneMatch: true })).toBe(`Play 5 ${el.name} cards in one match.`);
    expect(t({ kind: "playCards", count: 2, cards: { cardIds: [cards[0].id] } })).toBe(`Play ${cards[0].name} 2 times.`);
    expect(t({ kind: "collect", count: 0 })).toBe("Collect every card.");
    // Match conditions do not show on goals that are not about matches.
    expect(t({ kind: "openPacks", count: 2, computerOnly: true })).toBe("Open 2 packs.");
  });

  it("know when a reward would give nothing", () => {
    const r = withRules({ currencies: [{ id: "gem", currency: { name: "Gems", starting: 0, perWin: 0, perLoss: 0, perMatch: 0, minTurns: 0, icon: "◆" } }] }).rules;
    expect(rewardText(r, { type: "currency", currency: "gem", amount: 5 }, name)).toBe("5 ◆");
    expect(rewardProblem(r, { type: "currency", currency: "gem", amount: 5 })).toBeNull();
    expect(rewardProblem(r, { type: "currency", amount: 5 })).toContain("shop is off");
    expect(rewardProblem(r, { type: "card", cardId: "x", count: 1 })).toContain("already have every card");
  });

  it("tidy away what is empty, and keep an untouched game untouched", () => {
    expect(tidyProgression(undefined)).toBeUndefined();
    expect(tidyProgression({ looks: [], achievements: [], deckStyles: { d: {} }, quests: { enabled: false, perDay: 3, perWeek: 2 } })).toBeUndefined();
    const t = tidyProgression({
      looks: [{ id: "a", name: " Red ", kind: "sleeve", color: "#ff0000", tableLookId: "x", free: true, price: { amount: 5 } }],
      deckStyles: { d: { sleeve: "a", back: "a", box: "gone" } },
      achievements: [goal({ kind: "openPacks", cards: {}, maxTurns: 4, rewards: [] })],
    })!;
    expect(t.looks).toEqual([{ id: "a", name: "Red", kind: "sleeve", color: "#ff0000", free: true }]);
    expect(t.deckStyles).toEqual({ d: { sleeve: "a" } });
    expect(t.achievements).toEqual([{ id: "g", name: "G", kind: "openPacks", count: 1 }]);
  });

  it("count down to midnight and to Monday", () => {
    const tuesday = new Date(2026, 11, 22, 21, 0);
    expect(timeUntil(nextQuests(false, tuesday), tuesday)).toBe("3 hours");
    expect(nextQuests(true, tuesday)).toEqual(new Date(2026, 11, 28));
    expect(nextQuests(true, new Date(2026, 11, 28, 9))).toEqual(new Date(2027, 0, 4));
  });
});

describe("the Rewards screen", () => {
  it("builds a currency, a look and an achievement that gives it, and saves them", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/rewards";
    render(<App />);
    await screen.findByRole("heading", { name: "Rewards", level: 1 });
    await user.click(screen.getByRole("button", { name: "Currencies" }));
    await user.click(screen.getByRole("button", { name: "Add a currency" }));
    await user.click(screen.getByRole("button", { name: "Looks" }));
    await user.selectOptions(screen.getByLabelText("Add a look"), "sleeve");
    const look = screen.getByRole("group", { name: "Editing Sleeves 1" });
    await user.selectOptions(within(look).getByLabelText("How players get it"), "price");
    expect(within(look).getByLabelText("Paid in")).toHaveDisplayValue("Gems");
    // The premade deck can wear it.
    const deck = screen.getByRole("group", { name: "Look of Starter" });
    await user.selectOptions(within(deck).getByLabelText("Sleeves"), "Sleeves 1");
    await user.click(screen.getByRole("button", { name: "Achievements" }));
    await user.click(screen.getByRole("button", { name: "Add an achievement" }));
    const g = screen.getByRole("group", { name: "Editing Achievement 1" });
    await user.click(within(within(g).getByRole("group", { name: "Only with these cards in the deck: Element" })).getByLabelText(el.name));
    expect(within(g).getByLabelText("In words")).toHaveTextContent(`with only ${el.name} cards in your deck`);
    await user.selectOptions(within(g).getByLabelText("Add a reward"), "look");
    // Neither can be removed while something uses it.
    await user.click(screen.getByRole("button", { name: "Currencies" }));
    await user.click(screen.getByRole("button", { name: "Delete Gems" }));
    expect(screen.getByRole("alert")).toHaveTextContent('the price of "Sleeves 1"');
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await screen.findByText("Rewards saved.");
    const p = stored.rules.progression!;
    const [l] = p.looks!;
    expect(l.price).toEqual({ currency: p.currencies![0].id, amount: 100 });
    expect(p.deckStyles).toEqual({ d1: { sleeve: l.id } });
    expect(p.achievements![0]).toMatchObject({ kind: "win", count: 1, deck: { elementIds: [el.id] }, rewards: [{ type: "look", lookId: l.id }] });
    expect(p.quests).toBeUndefined();
    expect(screen.queryByRole("button", { name: "Save changes" })).toBeNull();
  });
});

describe("outlines around avatars", () => {
  it("are designed on the Rewards screen", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/rewards";
    render(<App />);
    await screen.findByRole("heading", { name: "Rewards", level: 1 });
    await user.click(screen.getByRole("button", { name: "Looks" }));
    await user.selectOptions(screen.getByLabelText("Add a look"), "outline");
    const look = screen.getByRole("group", { name: "Editing Outline 1" });
    await user.click(within(look).getByRole("button", { name: "Flames" }));
    fireEvent.change(within(look).getByLabelText("Thickness"), { target: { value: "12" } });
    await user.selectOptions(within(look).getByLabelText("Movement"), "pulse");
    await user.click(within(look).getByLabelText("Glows"));
    await user.selectOptions(within(look).getByLabelText("How players get it"), "free");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await screen.findByText("Rewards saved.");
    expect(stored.rules.progression!.looks![0]).toMatchObject({ kind: "outline", free: true, outline: { shape: "flames", width: 12, motion: "pulse", glow: true } });
  });

  it("are worn in the profile by players who have them", async () => {
    const user = userEvent.setup();
    const rules = withRules({ looks: [{ id: "o", name: "Gold ring", kind: "outline", color: "#ffcc00" }, { id: "x", name: "Not yet", kind: "outline", color: "#ff0000" }] });
    const save = vi.fn(async (p: PlayerProfile) => p);
    render(<ProfileEditor front={frontFor(rules.rules, { profile: { enabled: true } } as FrontEnd, progress({ looks: ["o"] }))} snap={rules} cards={cardMap} ownership={null} profile={{ name: "Ada" }} onSave={save} />);
    expect(screen.queryByRole("button", { name: "Not yet" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Gold ring" }));
    await user.click(screen.getByRole("button", { name: "Save profile" }));
    expect(save).toHaveBeenCalledWith({ name: "Ada", outlineId: "o" });
  });
});

describe("a player's rewards", () => {
  it("shows open goals first and hides secret ones until they are reached", () => {
    const snap = withRules({ achievements: [goal({ id: "a", name: "Done one" }), goal({ id: "b", name: "Open one", count: 4, rewards: [{ type: "title", title: "Hero" }] }), goal({ id: "c", name: "Hidden", secret: true })], quests: { enabled: true, perDay: 1, perWeek: 1, daily: [goal({ id: "q", name: "Today" })] } });
    render(
      <GoalsView
        snap={snap}
        cards={cardMap}
        progress={progress({
          achievements: [
            { id: "a", n: 1, target: 1, done: "2026-12-22T10:00:00Z" },
            { id: "b", n: 1, target: 4 },
            { id: "c", n: 0, target: 1 },
          ],
          daily: [{ id: "q", n: 0, target: 1 }],
        })}
      />,
    );
    const list = screen.getByRole("region", { name: "Achievements" });
    expect(within(list).getAllByRole("listitem", { name: /one$/ }).map((x) => x.getAttribute("aria-label"))).toEqual(["Open one", "Done one"]);
    expect(list).toHaveTextContent("1 of 3 reached, 1 secret");
    expect(list).toHaveTextContent('The title "Hero"');
    expect(screen.queryByText("Hidden")).toBeNull();
    expect(screen.getByRole("region", { name: "Daily quests" })).toHaveTextContent("Today");
  });

  it("sells looks, says how to earn the others, and dresses a deck in what is owned", async () => {
    const user = userEvent.setup();
    const rules = withRules({
      currencies: [{ id: "gem", currency: { name: "Gems", starting: 0, perWin: 0, perLoss: 0, perMatch: 0, minTurns: 0 } }],
      looks: [
        { id: "a", name: "Cheap", kind: "sleeve", color: "#ff0000", price: { currency: "gem", amount: 5 } },
        { id: "b", name: "Dear", kind: "sleeve", color: "#00ff00", price: { currency: "gem", amount: 50 } },
        { id: "c", name: "Earned", kind: "sleeve", color: "#0000ff" },
        { id: "d", name: "Mine", kind: "sleeve", color: "#0000ff" },
      ],
      achievements: [goal({ name: "Winner", rewards: [{ type: "look", lookId: "c" }] })],
    }).rules;
    const buy = vi.fn().mockResolvedValue(undefined);
    const style = vi.fn().mockResolvedValue(undefined);
    render(<LooksView rules={rules} progress={progress({ money: [{ id: "gem", name: "Gems", icon: "", amount: 10 }], looks: ["d"] })} decks={[{ id: "d1", name: "Starter", description: "", isDemo: false, cards: [], createdAt: "", updatedAt: "" }]} onBuy={buy} onStyle={style} />);
    expect(screen.getByRole("button", { name: "Buy Dear" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Buy Cheap" }));
    expect(buy).toHaveBeenCalledWith("a");
    expect(screen.getByRole("listitem", { name: "Earned" })).toHaveTextContent('Reach "Winner"');
    const select = screen.getByRole("combobox", { name: "Sleeves" });
    expect(within(select).getByRole("option", { name: "Cheap (locked)" })).toBeDisabled();
    await user.selectOptions(select, "Mine");
    expect(style).toHaveBeenCalledWith("d1", { sleeve: "d" });
  });

  it("adds what was earned to the profile and takes locked tables out of the settings", () => {
    const front = { ...presetFrontEnd("classic", {}, stored.rules, []), tableLooks: [{ id: "t1", name: "Free", table: {} }, { id: "t2", name: "Locked", table: {} }] } as unknown as NonNullable<GameRules["frontEnd"]>;
    const rules = withRules({ looks: [{ id: "l", name: "Night", kind: "table", color: "#000000", tableLookId: "t2" }, { id: "v", name: "Face", kind: "avatar", color: "#000000", assetId: "pic" }] }).rules;
    const before = frontFor(rules, front, progress());
    expect(before.tableLooks!.map((t) => t.id)).toEqual(["t1"]);
    const after = frontFor(rules, front, progress({ looks: ["l", "v"], titles: ["Champion"] }));
    expect(after.tableLooks!.map((t) => t.id)).toEqual(["t1", "t2"]);
    expect(after.profile!.avatarAssetIds).toContain("pic");
    expect(after.profile!.titles).toContain("Champion");
    expect(after.profile!.outlineIds).toEqual([]);
    expect(frontFor(stored.rules, front, null)).toBe(front);
  });

  it("tells news once, and again when something new comes", async () => {
    const take = vi.fn().mockResolvedValueOnce([]).mockResolvedValue([]);
    const snap = withRules({});
    render(<NewsToasts snap={snap} cards={cardMap} take={take} />);
    await waitFor(() => expect(take).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("listitem")).toBeNull();
    take.mockResolvedValueOnce([{ kind: "achievement", name: "First win", rewards: [{ type: "title", title: "Hero" }] }]);
    act(() => newsMayHaveCome());
    expect(await screen.findByText("First win")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText("First win")).toBeNull();
  });
});

describe("deck looks", () => {
  it("fall back to the creator's, and leave out looks that are gone", () => {
    const rules = withRules({ looks: [{ id: "s", name: "Red", kind: "sleeve", color: "#ff0000", assetId: "red" }], deckStyles: { d: { sleeve: "s" } } }).rules;
    expect(deckStyleOf({ id: "d" }, rules)).toEqual({ style: { sleeve: "s" } });
    expect(deckStyleOf({ id: "d", style: {} } as { id: string }, rules)).toEqual({});
    expect(deckStyleOf({ id: "other" }, rules)).toEqual({});
    // A sleeve's picture is the back, unless the deck has a card back too.
    expect(dressOf(rules, { sleeve: "s" })).toMatchObject({ sleeve: "#ff0000", back: "red" });
    expect(dressOf(rules, { sleeve: "gone" })).toBeUndefined();
    expect(cleanStyle({ box: "", mat: "m" })).toEqual({ mat: "m" });
  });
});

describe("packs paid in other currencies and from rewards", () => {
  it("offer each way to open", async () => {
    const user = userEvent.setup();
    const pack = { id: "p1", name: "Embers", cardsPerPack: 1, cards: [cards[0].id], pointCost: null, price: 5, priceCurrency: "gem", look: { color: "#aa2200", color2: "#ff8800", textColor: "#ffffff", imageFit: "window" as const, foil: true } };
    const shop = { enabled: true, currency: { name: "Coins", starting: 0, perWin: 0, perLoss: 0, perMatch: 0, minTurns: 0 } };
    const snap = { ...stored, rules: { ...stored.rules, packs: { enabled: true, packs: [pack], shop, earning: { enabled: true, startingPacks: 0, perWin: 1, perLoss: 0, minTurns: 0 } } } };
    const status: PackStatus = { enabled: true, packsOpened: 0, cards: [], packsToOpen: 0, currency: 0, money: [{ id: "gem", name: "Gems", icon: "", amount: 5 }], granted: { p1: 2 }, earning: snap.rules.packs.earning };
    const open = vi.fn().mockReturnValue(new Promise(() => {}));
    render(<PacksScreen snap={snap} cards={cards} status={status} openPacks={open} />);
    expect(screen.getAllByLabelText("Your balances")[0]).toHaveTextContent("Gems: 5");
    expect(screen.getByRole("button", { name: "Buy Embers" })).toHaveTextContent("Buy for 5 Gems");
    expect(screen.queryByRole("button", { name: "Open Embers" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Open Embers from rewards" }));
    await user.click(await screen.findByRole("button", { name: /Tear open/ }));
    await waitFor(() => expect(open).toHaveBeenCalledWith("p1", 1, "granted"));
  });
});
