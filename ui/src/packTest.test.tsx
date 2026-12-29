import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PackStatus, SetupSnapshot, TestCollection } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  listAssets: vi.fn(),
  saveRules: vi.fn(),
  effectLibrary: vi.fn(),
  testPackStatus: vi.fn(),
  testOpenPacks: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";

const cards = demoCards();
// The demo's Skeleton is made by abilities only: no collection counts it.
const shown = cards.filter((c) => !c.values.$keptOut);
const id = (n: string) => cards.find((c) => c.name === n)!.id;
const LOCKED = () => [id("Ember Scout"), id("Fireball")];

function snapWithPacks(enabled = true): SetupSnapshot {
  const s = demoSnapshot();
  s.rules = {
    ...s.rules,
    packs: {
      enabled,
      collection: "copies",
      lockedCards: LOCKED(),
      packs: [
        { id: "p1", name: "Embers", cardsPerPack: 2, cards: LOCKED(), look: { color: "#aa2200", color2: "#ff8800", textColor: "#ffffff", imageFit: "window", foil: true } },
        { id: "p2", name: "Tides", cardsPerPack: 1, cards: [id("Stone Brute")], look: { color: "#2255aa", color2: "#00aaff", textColor: "#ffffff", imageFit: "window", foil: true } },
      ],
    },
  };
  return s;
}

/** What the engine would answer for a collection (copies mode). */
const statusOf = (c: TestCollection): PackStatus => ({
  enabled: true,
  packsOpened: c.packsOpened,
  cards: cards.map((x) => {
    const n = c.cards[x.id] ?? 0;
    return { cardId: x.id, pulled: n, allowed: LOCKED().includes(x.id) ? n : null };
  }),
});

beforeEach(() => {
  localStorage.clear();
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockResolvedValue(snapWithPacks());
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.testPackStatus.mockImplementation(async (c: TestCollection) => statusOf(c));
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

function go(path: string) {
  window.location.hash = path;
  return render(<App />);
}

async function openOne(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(screen.getByRole("button", { name: `Open ${name}` }));
  const dialog = screen.getByRole("dialog", { name: `Opening ${name}` });
  await user.click(within(dialog).getByRole("button", { name: /^Tear open/ }));
  const contents = await within(dialog).findByLabelText("Pack contents", {}, { timeout: 3000 });
  return contents;
}

describe("pack test (studio)", () => {
  it("has its own tab and lists every pack as the published game would", async () => {
    go("#/pack-test");
    expect(await screen.findByRole("heading", { name: "Pack test" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Pack test" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Open Embers" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Open Tides" })).toBeInTheDocument();
    expect(screen.getByLabelText("Collection summary")).toHaveTextContent(`${shown.length - 2} of ${shown.length} cards unlocked · 0 packs opened`);
    expect(mockApi.testPackStatus).toHaveBeenCalledWith({ cards: {}, packsOpened: 0 });
    expect(screen.getByRole("button", { name: "Start over" })).toBeDisabled();
  });

  it("opens packs into a pretend collection that carries over from pack to pack", async () => {
    const user = userEvent.setup();
    go("#/pack-test");
    await screen.findByRole("button", { name: "Open Embers" });

    const pulled = [
      { cardId: id("Ember Scout"), new: true, pulled: 1 },
      { cardId: id("Ember Scout"), new: false, pulled: 2 },
    ];
    const after: TestCollection = { cards: { [id("Ember Scout")]: 2 }, packsOpened: 1 };
    mockApi.testOpenPacks.mockResolvedValueOnce({ packId: "p1", cards: pulled, packs: [pulled], status: statusOf(after) });
    const contents = await openOne(user, "Embers");
    expect(mockApi.testOpenPacks).toHaveBeenCalledWith({ cards: {}, packsOpened: 0 }, "p1", 1);
    await user.click(within(contents).getByRole("button", { name: "Flip card 1" }));
    expect(within(contents).getByText("New!")).toBeInTheDocument();
    await user.click(within(contents).getByRole("button", { name: "Done" }));
    expect(screen.getByLabelText("Collection summary")).toHaveTextContent(`${shown.length - 1} of ${shown.length} cards unlocked · 1 pack opened`);
    expect(JSON.parse(localStorage.getItem(`pack-test:${projectView.summary.id}`)!)).toEqual(after);

    // The next pack is opened against what was pulled so far.
    const one = [{ cardId: id("Stone Brute"), new: false, pulled: 1 }];
    mockApi.testOpenPacks.mockResolvedValueOnce({ packId: "p2", cards: one, packs: [one], status: statusOf({ cards: { ...after.cards, [id("Stone Brute")]: 1 }, packsOpened: 2 }) });
    const c2 = await openOne(user, "Tides");
    expect(mockApi.testOpenPacks).toHaveBeenLastCalledWith(after, "p2", 1);
    await user.click(within(c2).getByRole("button", { name: "Done" }));
    expect(screen.getByLabelText("Collection summary")).toHaveTextContent("2 packs opened");
    expect(mockApi.saveRules).not.toHaveBeenCalled();
  }, 15000); // two openings, each waiting on the opener's real reveal timers

  it("keeps the test collection between visits, and Start over forgets it", async () => {
    const user = userEvent.setup();
    const kept: TestCollection = { cards: { [id("Ember Scout")]: 2 }, packsOpened: 2 };
    localStorage.setItem(`pack-test:${projectView.summary.id}`, JSON.stringify(kept));
    go("#/pack-test");
    expect(await screen.findByLabelText("Collection summary")).toHaveTextContent(`${shown.length - 1} of ${shown.length} cards unlocked · 2 packs opened`);
    expect(mockApi.testPackStatus).toHaveBeenLastCalledWith(kept);

    await user.click(screen.getByRole("button", { name: "Start over" }));
    await waitFor(() => expect(screen.getByLabelText("Collection summary")).toHaveTextContent(`${shown.length - 2} of ${shown.length} cards unlocked · 0 packs opened`));
    expect(JSON.parse(localStorage.getItem(`pack-test:${projectView.summary.id}`)!)).toEqual({ cards: {}, packsOpened: 0 });
    expect(mockApi.saveRules).not.toHaveBeenCalled();
  });

  it("pulls foils, keeps them apart in the collection, and filters by them", async () => {
    const user = userEvent.setup();
    const snap = snapWithPacks();
    snap.rules.packs!.foils = [{ id: "holo", name: "Holo", area: "full", weight: 1, look: { pattern: "holo", colors: ["#ff0000", "#00ff00"], intensity: 0.5, angle: 45, speed: 0 } }];
    snap.rules.packs!.packs![0].foilChance = 100;
    mockApi.getSetup.mockResolvedValue(snap);
    const withFoils = (c: TestCollection): PackStatus => {
      const st = statusOf(c);
      st.cards = st.cards.map((x) => (c.foils?.[x.cardId] ? { ...x, foils: c.foils[x.cardId] } : x));
      return st;
    };
    mockApi.testPackStatus.mockImplementation(async (c: TestCollection) => withFoils(c));
    go("#/pack-test");
    await screen.findByRole("button", { name: "Open Embers" });
    const pulled = [{ cardId: id("Ember Scout"), new: true, pulled: 1, foil: "holo" }];
    const after: TestCollection = { cards: { [id("Ember Scout")]: 1 }, foils: { [id("Ember Scout")]: { holo: 1 } }, packsOpened: 1 };
    mockApi.testOpenPacks.mockResolvedValueOnce({ packId: "p1", cards: pulled, packs: [pulled], status: withFoils(after) });
    const contents = await openOne(user, "Embers");
    await user.click(within(contents).getByRole("button", { name: "Flip card 1" }));
    expect(within(contents).getByText("Holo!")).toBeInTheDocument();
    await user.click(within(contents).getByRole("button", { name: "Done" }));
    expect(JSON.parse(localStorage.getItem(`pack-test:${projectView.summary.id}`)!)).toEqual(after);
    // Completion shows the foil kind's count, and the Foils filter shows only foil cards.
    expect(screen.getByLabelText("Collection completion")).toHaveTextContent(`Holo: 1 of ${shown.length}`);
    await user.click(screen.getByRole("button", { name: "Foils" }));
    const grid = screen.getByRole("list", { name: "Collection" });
    expect(within(grid).getAllByRole("listitem")).toHaveLength(1);
    expect(within(grid).getByText("Holo")).toBeInTheDocument();
  }, 15000);

  it("explains when card packs are off", async () => {
    mockApi.getSetup.mockResolvedValue(snapWithPacks(false));
    go("#/pack-test");
    expect(await screen.findByText(/Card packs are off for this game/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Open Embers" })).not.toBeInTheDocument();
  });

  it("is linked from the Card packs screen", async () => {
    const user = userEvent.setup();
    go("#/packs");
    await user.click(await screen.findByRole("link", { name: "Test as a player" }));
    expect(await screen.findByRole("heading", { name: "Pack test" })).toBeInTheDocument();
  });
});
