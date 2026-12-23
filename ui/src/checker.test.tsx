// The ability checker in the card editor and on the Effects screen.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";
import { CARD_BACK_KEY, type Ability, type CardQuery } from "./api/types";
import type { Finding } from "./effects/rulesApi";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke }));
const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listAssets: vi.fn(),
  getSetup: vi.fn(),
  queryCards: vi.fn(),
  listCards: vi.fn(),
  getCard: vi.fn(),
  effectLibrary: vi.fn(),
  discoverEffects: vi.fn(),
  customEffectReport: vi.fn(),
  logFrontendError: vi.fn(),
  generatorCardNotes: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";

const snap = demoSnapshot();
const cards = demoCards();
const scout = cards.find((c) => c.name === "Ember Scout")!;
const type = snap.cardTypes.find((t) => t.id === scout.cardTypeId)!;
const abilities = type.data.fields.find((f) => f.kind === "abilities")!.id;
const draw = { id: "d", name: "Study", trigger: { event: "played" }, steps: [{ do: "effect", effect: "cardforge.draw", params: { count: 2 } }] } as unknown as Ability;
const place = { kind: "card" as const, id: scout.id, name: scout.name };
const finding = (over: Partial<Finding>): Finding => ({ kind: "never", place, abilityId: "d", ability: "Study", message: "This can never trigger: no reason.", ...over });

let found: Finding[] = [];
const asked = () => invoke.mock.calls.filter((c) => c[0] === "check_abilities").map((c) => c[1].draft);

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  found = [];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string) => (cmd === "check_abilities" ? found : cmd === "shared_ability_uses" ? {} : undefined));
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.queryCards.mockImplementation(async (q: CardQuery) => ({ cards: q.trashed ? [] : cards, total: cards.length }));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.discoverEffects.mockResolvedValue({ effects: [], roots: [] });
  mockApi.customEffectReport.mockResolvedValue({ dependencies: [], warnings: [] });
  mockApi.generatorCardNotes.mockRejectedValue(new Error("none"));
});

function go(hash: string) {
  window.location.hash = hash;
  render(<App />);
}

describe("in the card editor", () => {
  it("shows what is wrong beside the ability, keeps the sides apart and asks again after a change", async () => {
    const user = userEvent.setup();
    const back = { mode: "face", name: "Night", values: { ...scout.values, [abilities]: [draw] } };
    mockApi.getCard.mockResolvedValue({ ...scout, values: { ...scout.values, [abilities]: [draw], [CARD_BACK_KEY]: back } });
    found = [finding({}), finding({ message: "The back is wrong.", place: { ...place, back: true } }), finding({ kind: "text", abilityId: undefined, ability: undefined, message: "The text says 4." })];
    go(`#/cards/${scout.id}?tab=config`);
    const front = await screen.findByText("This can never trigger: no reason.");
    expect(asked().at(-1)).toMatchObject({ id: scout.id, cardTypeId: scout.cardTypeId, name: scout.name });
    const section = screen.getByRole("group", { name: "Back side" });
    expect(section).not.toContainElement(front);
    expect(within(section).getByText("The back is wrong.")).toBeInTheDocument();
    expect(screen.getByText("The text says 4.")).toBeInTheDocument();

    // Called fine: it stays away, also after the next check.
    await user.click(within(front.closest("li")!).getByRole("button", { name: "It's fine" }));
    expect(screen.queryByText("This can never trigger: no reason.")).toBeNull();
    const n = asked().length;
    await user.type(screen.getByLabelText("Name on the back"), "x");
    await waitFor(() => expect(asked().length).toBeGreaterThan(n));
    expect(asked().at(-1).values[CARD_BACK_KEY].name).toBe("Nightx");
    expect(screen.queryByText("This can never trigger: no reason.")).toBeNull();
  });
});

describe("on the Effects screen", () => {
  it("lists the whole game's findings with links, and brings back what was called fine", async () => {
    const user = userEvent.setup();
    found = [finding({}), finding({ kind: "loop", place: { kind: "keyword", id: "kw1", name: "Echo" }, ability: "", message: "This can go on forever." })];
    go("#/effects");
    expect(await screen.findByRole("heading", { name: "Ability checker (2)" })).toBeInTheDocument();
    expect(asked()).toEqual([null]);
    const list = screen.getByRole("list", { name: "What the checker found" });
    expect(within(list).getByRole("link", { name: scout.name })).toHaveAttribute("href", `#/cards/${scout.id}?tab=config`);
    expect(within(list).getByRole("link", { name: "Echo" })).toHaveAttribute("href", "#/setup?tab=keyword&item=kw1");
    expect(within(list).getByText("Study:")).toBeInTheDocument();
    for (const b of within(list).getAllByRole("button", { name: "It's fine" })) await user.click(b);
    expect(screen.getByText("Nothing else to look at.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Show them again" }));
    expect(screen.getByRole("heading", { name: "Ability checker (2)" })).toBeInTheDocument();
  });

  it("says so when there is nothing", async () => {
    go("#/effects");
    expect(await screen.findByText(/every ability makes sense/)).toBeInTheDocument();
  });
});
