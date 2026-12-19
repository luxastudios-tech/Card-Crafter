import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import type { Card, SetupSnapshot } from "./api/types";
import { effectLibrary } from "./test/effectLibrary";
import { reloadEffectLibrary } from "./effects/library";
import { resolvePaint } from "./render/resolve";
import { cardTags, tagsInUse, withTagInfo } from "./setup/tags";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listAssets: vi.fn(),
  getSetup: vi.fn(),
  saveRules: vi.fn(),
  demoUpdateCheck: vi.fn(),
  listCards: vi.fn(),
  queryCards: vi.fn(),
  effectLibrary: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./api/dialogs", () => ({ dialogs: { pickRuleset: vi.fn(), saveRuleset: vi.fn(), pickFiles: vi.fn() } }));

import { App } from "./App";

/** The demo with a Subtypes tag field on every card type, and only three tagged cards. */
function tagged(): { snap: SetupSnapshot; cards: Card[] } {
  const snap = demoSnapshot();
  snap.cardTypes = snap.cardTypes.map((t) =>
    t.data.fields.some((f) => f.id === "subtypes") ? t : { ...t, data: { ...t.data, fields: [...t.data.fields, { id: "subtypes", label: "Subtypes", kind: "tags" as const }] } },
  );
  const cards = demoCards().map((c) => ({ ...c, values: { ...c.values, subtypes: [] as string[] } }));
  cards[0].values = { ...cards[0].values, subtypes: ["Fish", "Treasure"] };
  cards[1].values = { ...cards[1].values, subtypes: ["treasure"] };
  cards[2].values = { ...cards[2].values, subtypes: ["Raccoon"] };
  return { snap, cards };
}

describe("tag helpers", () => {
  it("reads a card's tags and counts tags in use, ignoring case", () => {
    const { snap, cards } = tagged();
    expect(cardTags(cards[0], snap)).toEqual(["Fish", "Treasure"]);
    const withChoice = { ...snap, cardTypes: snap.cardTypes.map((t) => ({ ...t, data: { ...t.data, fields: [...t.data.fields, { id: "tribe", label: "Tribe", kind: "choice" as const, options: ["Beast"] }] } })) };
    expect(cardTags({ ...cards[0], values: { ...cards[0].values, tribe: "Beast" } }, withChoice)).toEqual(["Fish", "Treasure", "Beast"]);
    const uses = tagsInUse(cards, snap);
    expect(uses.map((u) => [u.name, u.cards])).toEqual([
      ["Fish", 1],
      ["Raccoon", 1],
      ["Treasure", 2],
    ]);
  });

  it("drops a tag's settings once nothing is set", () => {
    const list = withTagInfo([], "Raccoon", { description: "Side deck only" });
    expect(list).toEqual([{ name: "Raccoon", description: "Side deck only" }]);
    expect(withTagInfo(list, "raccoon", { description: "" })).toEqual([]);
  });

  it("colors a card with its first tag that has a color, else the fallback", () => {
    const { snap, cards } = tagged();
    snap.rules = { ...snap.rules, tags: [{ name: "Fish", color: "#2266cc" }, { name: "TREASURE", color: "#d4af37" }, { name: "Raccoon" }] };
    const paint = { type: "tags" as const, fallback: "#888888" };
    expect(resolvePaint(paint, cards[0], snap)).toBe("#2266cc");
    expect(resolvePaint(paint, cards[1], snap)).toBe("#d4af37");
    expect(resolvePaint(paint, cards[2], snap)).toBe("#888888");
    expect(resolvePaint(paint, cards[3], snap)).toBe("#888888");
  });
});

describe("Tags in game setup", () => {
  beforeEach(() => {
    localStorage.clear();
    Object.values(mockApi).forEach((f) => f.mockReset());
    const { snap, cards } = tagged();
    mockApi.getAppInfo.mockResolvedValue(info);
    mockApi.getConfig.mockResolvedValue(config);
    mockApi.currentProject.mockResolvedValue(projectView);
    mockApi.listAssets.mockResolvedValue([]);
    mockApi.getSetup.mockResolvedValue(snap);
    mockApi.listCards.mockResolvedValue(cards);
    mockApi.saveRules.mockResolvedValue(snap.rules);
    mockApi.effectLibrary.mockResolvedValue(effectLibrary);
    mockApi.logFrontendError.mockResolvedValue(undefined);
    mockApi.demoUpdateCheck.mockResolvedValue({ available: false, installedVersion: "0.1.0", appVersion: "0.1.0", changes: 0 });
    reloadEffectLibrary();
  });

  it("lists tags in use and saves an optional color and note", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/setup";
    render(<App />);
    await screen.findByRole("heading", { name: "Game setup", level: 1 });
    await user.click(screen.getByRole("tab", { name: "Tags" }));
    const table = await screen.findByRole("table", { name: "Tags list" });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows.map((r) => within(r).getAllByRole("cell")[0].textContent)).toEqual(["Fish", "Raccoon", "Treasure"]);
    expect(within(rows[2]).getAllByRole("cell")[1]).toHaveTextContent("2");

    await user.click(screen.getByRole("checkbox", { name: "Treasure has a color" }));
    const hex = within(rows[2]).getAllByDisplayValue("#c9a227").find((e) => (e as HTMLInputElement).type === "text")!;
    await user.clear(hex);
    await user.type(hex, "#d4af37");
    await user.type(screen.getByRole("textbox", { name: "Raccoon note" }), "Side deck only");
    await user.click(screen.getByRole("button", { name: "Save tags" }));

    expect(mockApi.saveRules).toHaveBeenCalledTimes(1);
    const saved = mockApi.saveRules.mock.calls[0][0];
    expect(saved.tags).toEqual([
      { name: "Treasure", color: "#d4af37" },
      { name: "Raccoon", description: "Side deck only" },
    ]);
    expect(saved.zones).toEqual(demoSnapshot().rules.zones);
  });
});
