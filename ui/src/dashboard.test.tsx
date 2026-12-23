// The dashboard: its numbers and its page.
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Card } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => Object.fromEntries(["getAppInfo", "getConfig", "currentProject", "getSetup", "listCards", "listDecks", "logFrontendError"].map((k) => [k, vi.fn()])));
const mockStudio = vi.hoisted(() => Object.fromEntries(["cardNotes", "document", "board", "health"].map((k) => [k, vi.fn()])));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./studio/api", () => ({ studioApi: mockStudio }));
vi.mock("./api/dialogs", () => ({ dialogs: {} }));

import { App } from "./App";
import { artReport, balance, counted, recentWork } from "./studio/dashboard";

const snap = demoSnapshot();
const T0 = "2026-12-01T10:00:00Z";
const demo = demoCards().map((c) => ({ ...c, isDemo: true, createdAt: T0, updatedAt: T0 }));
const scout = demo.find((c) => c.name === "Ember Scout")!;
const artField = snap.cardTypes.find((t) => t.id === scout.cardTypeId)!.data.fields.find((f) => f.kind === "image")!.id;
const own = (id: string, patch: Partial<Card> = {}): Card => ({ ...scout, id, name: `Own ${id}`, isDemo: false, values: { ...scout.values, [artField]: null }, ...patch });
const healthy = { cards: [], decks: [], missingFiles: [] };

describe("dashboard numbers", () => {
  it("counts own cards, sets and missing artwork", () => {
    const withArt = own("b", { values: { ...scout.values, [artField]: "asset-1" } });
    const cards = [...demo, own("a"), withArt];
    expect(counted(cards, snap, "", false).map((c) => c.id)).toEqual(["a", "b"]);
    expect(counted(cards, snap, "", true)).toHaveLength(cards.length);
    expect(counted(cards, snap, "no-such-set", true)).toEqual([]);
    const r = artReport([own("a"), withArt], snap);
    expect(r.withField).toBe(2);
    expect(r.missing.map((c) => c.id)).toEqual(["a"]);
  });

  it("puts every costed card in its element's row", () => {
    const b = balance(demo, snap);
    const one = balance([scout], snap);
    const row = one.rows.find((r) => r.total > 0)!;
    expect(row.id).toBe([scout.values.element].flat()[0]);
    expect(row.counts.reduce((x, y) => x + y, 0)).toBe(1);
    expect(b.rows.every((r) => r.counts.length === b.maxCost + 1)).toBe(true);
    expect(b.peak).toBeGreaterThan(1);
    // Empty elements stay, so a gap can be seen; "No element" only when used.
    expect(one.rows).toHaveLength(snap.elements.length);
    const costed = demo.length - b.uncosted;
    expect(b.rows.reduce((n, r) => n + r.total, 0)).toBeGreaterThanOrEqual(costed);
  });

  it("lists what changed last, and demo content only once it was changed", () => {
    const deck = { id: "d", name: "My deck", description: "", isDemo: false, cards: [], createdAt: T0, updatedAt: "2026-12-05T10:00:00Z" };
    const plain = { ...snap, templates: [], cardTypes: [], elements: [], resources: [], keywords: [], requirements: [], rarities: [], cardSets: [], visualEffects: [] };
    const cards = [demo[0], { ...demo[1], updatedAt: "2026-12-03T10:00:00Z" }, own("a", { createdAt: "2026-12-06T10:00:00Z", updatedAt: "2026-12-06T10:00:00Z" })];
    const r = recentWork(cards, [deck], plain);
    expect(r.map((x) => [x.name, x.kind, x.made])).toEqual([
      ["Own a", "Card", true],
      ["My deck", "Deck", false],
      [demo[1].name, "Card", false],
    ]);
    expect(recentWork(cards, [deck], plain, 1)).toHaveLength(1);
  });
});

describe("dashboard page", () => {
  beforeEach(() => {
    cleanup();
    localStorage.clear();
    [mockApi, mockStudio].forEach((m) => Object.values(m).forEach((f) => f.mockReset()));
    mockApi.getAppInfo.mockResolvedValue(info);
    mockApi.getConfig.mockResolvedValue(config);
    mockApi.currentProject.mockResolvedValue(projectView);
    mockApi.getSetup.mockResolvedValue(snap);
    mockApi.listCards.mockResolvedValue([...demo, own("a"), own("b")]);
    mockApi.listDecks.mockResolvedValue([]);
    mockApi.logFrontendError.mockResolvedValue(undefined);
    mockStudio.cardNotes.mockResolvedValue({ a: { text: "", todos: [{ text: "Pick a pose", done: false }, { text: "Old", done: true }], status: "art" } });
    mockStudio.board.mockResolvedValue([{ id: "art", name: "Needs art" }]);
    mockStudio.document.mockResolvedValue([{ id: "p", name: "First set", slots: [{ id: "s", want: 4 }], setId: "", status: "art" }]);
    mockStudio.health.mockResolvedValue(healthy);
    window.location.hash = "#/dashboard";
  });

  it("shows progress, balance, missing art and recent work", async () => {
    const user = userEvent.setup();
    render(<App />);
    const tiles = await screen.findByRole("list", { name: "At a glance" });
    await waitFor(() => expect(tiles).toHaveTextContent("0things need attention"));
    expect(tiles).toHaveTextContent("2cards");
    expect(tiles).toHaveTextContent("0%have artwork (0 of 2)");
    expect(tiles).toHaveTextContent("1open to-do");
    const status = screen.getByRole("list", { name: "Cards by status" });
    expect(status).toHaveTextContent("Needs art1 of 2");
    expect(status).toHaveTextContent("No status1 of 2");
    expect(screen.getByRole("list", { name: "Set plans" })).toHaveTextContent("First set1 of 4");
    expect(screen.getByRole("list", { name: "Open to-dos" })).toHaveTextContent("Own a: Pick a pose");
    expect(within(screen.getByRole("list", { name: "Cards without artwork" })).getAllByRole("link")).toHaveLength(2);
    expect(screen.getByRole("table", { name: "Cards by element and cost" })).toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "Recent work" })).getByRole("link", { name: "Own a" })).toHaveAttribute("href", "#/cards/a");
    await user.click(screen.getByLabelText("Count demo cards"));
    expect(tiles).toHaveTextContent(`${demo.length + 2}cards`);
  });

  it("lists what needs attention, with links", async () => {
    mockStudio.health.mockResolvedValue({
      cards: [{ id: "a", name: "Own a", problems: ["Cost is required", "Name is too long"] }],
      decks: [{ id: "d", name: "My deck", problems: ["the deck has 3 cards; it needs at least 40"] }],
      missingFiles: ["assets/artwork/dragon.png"],
    });
    render(<App />);
    expect(await screen.findByRole("list", { name: "Cards that need attention" })).toHaveTextContent("Own a: Cost is required and 1 more");
    expect(within(screen.getByRole("list", { name: "Decks that need attention" })).getByRole("link")).toHaveAttribute("href", "#/decks/d");
    expect(screen.getByRole("list", { name: "Missing files" })).toHaveTextContent("dragon.png");
    expect(screen.getByRole("list", { name: "At a glance" })).toHaveTextContent("3things need attention");
  });
});
