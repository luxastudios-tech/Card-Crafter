// Alternate versions of a card: what is drawn for each copy, the card
// editor's Versions section, and choosing looks in decks.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import demoDecks from "../../crates/cardforge-core/demo/decks.json";
import { CARD_VERSIONS_KEY, type Card, type CardQuery, type CardVersion, type Deck, type FoilKind } from "./api/types";
import type { PlayerDeck } from "./player/api";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";
import { config, info, projectView } from "./test/fixtures";

const names = ["getAppInfo", "getConfig", "currentProject", "listAssets", "getSetup", "queryCards", "listCards", "getCard", "saveCard", "effectLibrary", "logFrontendError", "generatorCardNotes", "listDecks", "checkDeck", "checkDeckCards", "saveDeck"];
const mockApi = vi.hoisted(() => ({}) as Record<string, ReturnType<typeof vi.fn>>);
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
const mockPlayer = vi.hoisted(() => ({ decks: vi.fn(), saveDeck: vi.fn(), setDeckPrints: vi.fn(), packStatus: vi.fn() }));
vi.mock("./player/api", () => ({ playerApi: mockPlayer }));
vi.mock("./api/dialogs", () => ({ dialogs: {} }));

import { App } from "./App";
import { versionProblems } from "./cards/VersionsSection";
import { simulateVersions } from "./packs/model";
import { PlayerDecks } from "./player/PlayerDecks";
import { allPrints, capPrints, livePrints, printKey, printLook, printName, splitPrint } from "./render/versions";

const snap = demoSnapshot();
const holo: FoilKind = { id: "holo", name: "Holo", area: "full", weight: 1, look: { pattern: "rainbow", colors: ["#fff", "#000"], intensity: 0.5, speed: 0, angle: 0 } } as unknown as FoilKind;
const full: CardVersion = { id: "full", name: "Full art", templateId: snap.templates[1].id, templateVersion: 1, values: { text: "Seen at dawn." }, packChance: 5 };
const cards = demoCards().map((c) => (c.name === "Ember Scout" ? { ...c, values: { ...c.values, [CARD_VERSIONS_KEY]: [full] } } : c));
const scout = cards.find((c) => c.name === "Ember Scout")!;
const plainScout = demoCards().find((c) => c.name === "Ember Scout")!;

beforeEach(() => {
  for (const n of names) mockApi[n] = vi.fn();
  Object.values(mockPlayer).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.queryCards.mockImplementation(async (q: CardQuery) => ({ cards: q.trashed ? [] : cards, total: cards.length }));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.generatorCardNotes.mockRejectedValue(new Error("none"));
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockApi.checkDeck.mockResolvedValue({ valid: true, size: 3, minSize: 0, maxSize: null, elements: [], rules: [], problems: [] });
  mockApi.checkDeckCards.mockResolvedValue({ valid: true, size: 3, minSize: 0, maxSize: null, elements: [], rules: [], problems: [] });
});

describe("the print of a copy", () => {
  it("names a version, a foil, or both", () => {
    for (const [v, f] of [["full", null], [null, "holo"], ["full", "holo"], [null, null]] as const) expect(splitPrint(printKey(v, f))).toEqual({ version: v, foil: f });
    expect(printName(scout, "v:full+holo", [holo])).toBe("Full art, Holo");
    expect(printName(scout, "v:gone", [holo])).toBeNull();
    expect(allPrints(scout, [holo])).toEqual(["v:full", "holo", "v:full+holo"]);
    expect(livePrints(scout, { "v:full": 1, "v:gone": 2, gone: 1 }, [holo])).toEqual([["v:full", 1]]);
    expect(capPrints({ a: 2, b: 2 }, 3)).toEqual({ a: 2, b: 1 });
  });

  it("draws the version's own looks and keeps values a match changed", () => {
    const look = printLook(scout, "v:full+holo", [holo]);
    expect(look.foil).toBe(holo);
    expect(look.card).toMatchObject({ name: "Ember Scout", templateId: full.templateId, templateVersion: 1 });
    expect(look.card.values.text).toBe("Seen at dawn.");
    expect(look.card.values.attack).toBe(scout.values.attack);
    const live: Card = { ...scout, values: { ...scout.values, attack: 9, text: "Silenced" } };
    const shown = printLook(live, "v:full", [], scout).card;
    expect(shown.values).toMatchObject({ attack: 9, text: "Silenced" });
    // A version or foil that is gone draws the card as it is.
    expect(printLook(scout, "v:gone", [holo])).toEqual({ card: scout, foil: undefined });
  });

  it("rolls versions by their share and checks them", () => {
    const always: Card = { ...scout, values: { ...scout.values, [CARD_VERSIONS_KEY]: [{ ...full, packChance: 100 }] } };
    expect(simulateVersions([always.id, "x"], new Map([[always.id, always]])).map((v) => v?.id)).toEqual(["full", undefined]);
    const type = snap.cardTypes.find((t) => t.id === scout.cardTypeId);
    expect(versionProblems([full], type)).toEqual([]);
    expect(versionProblems([{ ...full, name: "" }, { ...full, id: "b", packChance: 99 }], type)).toHaveLength(2);
  });
});

describe("versions in the card editor", () => {
  it("adds a version, previews it and saves it with the card", async () => {
    const user = userEvent.setup();
    mockApi.getCard.mockResolvedValue(plainScout);
    window.location.hash = `#/cards/${scout.id}`;
    render(<App />);
    await screen.findByDisplayValue("Ember Scout");
    expect(screen.queryByLabelText("Version shown")).toBeNull();
    await user.click(screen.getByRole("tab", { name: "Card configuration" }));
    const section = screen.getByRole("group", { name: "Versions" });
    await user.click(within(section).getByRole("button", { name: "Add version" }));
    const row = within(section).getByRole("group", { name: "Version Full art" });
    // Only looks can differ: no rule fields in the form.
    expect(within(row).queryByLabelText("Full art: Attack")).toBeNull();
    await user.type(within(row).getByLabelText("Full art: Rules text"), "At dawn");
    expect(screen.getByLabelText("Version shown")).toHaveDisplayValue("Full art");
    mockApi.saveCard.mockImplementation(async (c: Card) => ({ ...plainScout, ...c, parked: {} }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockApi.saveCard).toHaveBeenCalled());
    const [v] = mockApi.saveCard.mock.calls[0][0].values[CARD_VERSIONS_KEY];
    expect(v).toMatchObject({ name: "Full art", values: { text: "At dawn" } });
    expect(v.id).toMatch(/^[0-9a-f]{8}$/);
  });
});

describe("looks in decks", () => {
  it("lets the creator give copies a version", async () => {
    const user = userEvent.setup();
    const deck: Deck = { ...demoDecks[0], cards: [{ cardId: scout.id, count: 3 }], isDemo: false, createdAt: "", updatedAt: "" } as Deck;
    mockApi.listDecks.mockResolvedValue([deck]);
    mockApi.saveDeck.mockImplementation(async (d: Deck) => ({ ...deck, ...d }));
    window.location.hash = `#/decks/${deck.id}`;
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Versions and foils of Ember Scout" }));
    await user.click(screen.getByRole("button", { name: "One Full art more" }));
    expect(screen.getByRole("button", { name: "Versions and foils of Ember Scout" })).toHaveTextContent("1 Full art, 2 normal");
    await user.click(screen.getByRole("button", { name: "Save deck" }));
    await waitFor(() => expect(mockApi.saveDeck).toHaveBeenCalled());
    expect(mockApi.saveDeck.mock.calls[0][0].prints).toEqual({ [scout.id]: { "v:full": 1 } });
  });

  it("shows a player each kind they own, and lets them choose", async () => {
    const user = userEvent.setup();
    const s = demoSnapshot();
    s.rules = { ...s.rules, packs: { enabled: true, foils: [holo] } };
    mockApi.getSetup.mockResolvedValue(s);
    mockPlayer.packStatus.mockResolvedValue({ enabled: true, packsOpened: 1, cards: [{ cardId: scout.id, pulled: 3, allowed: 3, foils: { holo: 1, "v:full": 1 } }] });
    const deck: PlayerDeck = { id: "mine", name: "Mine", description: "", isDemo: false, cards: [{ cardId: scout.id, count: 3 }], leaderId: null, createdAt: "", updatedAt: "", premade: false, missingCards: 0, prints: { [scout.id]: { "v:full": 1, holo: 1 } } };
    mockPlayer.decks.mockResolvedValue([deck]);
    mockPlayer.setDeckPrints.mockResolvedValue({ ...deck, prints: { [scout.id]: { "v:full": 1 } }, chosenPrints: [scout.id] });
    render(<PlayerDecks canBuild />);
    await user.click(await screen.findByRole("button", { name: "Mine" }));
    const looks = screen.getByRole("button", { name: "Versions and foils of Ember Scout" });
    expect(looks).toHaveTextContent("1 Holo, 1 Full art, 1 normal (automatic)");
    await user.click(looks);
    expect(screen.getByRole("button", { name: "One Holo more" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "One Holo less" }));
    expect(mockPlayer.setDeckPrints).toHaveBeenCalledWith("mine", scout.id, { "v:full": 1 });
    expect(await screen.findByText("1 Full art, 2 normal")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Choose automatically" }));
    expect(mockPlayer.setDeckPrints).toHaveBeenLastCalledWith("mine", scout.id, null);
  });
});
