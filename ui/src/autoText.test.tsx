// Rules text that is written from a card's abilities.
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";
import { CARD_AUTO_TEXT_KEY, CARD_BACK_KEY, type Ability, type Card, type CardQuery } from "./api/types";
import { describeAbility } from "./effects/describe";
import { fillBothSides, outdatedTexts, writeText } from "./cards/autoText";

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
  saveCard: vi.fn(),
  effectLibrary: vi.fn(),
  logFrontendError: vi.fn(),
  generatorCardNotes: vi.fn(),
}));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";
import { gameChanged } from "./api/client";

const snap = demoSnapshot();
const cards = demoCards();
const scout = cards.find((c) => c.name === "Ember Scout")!;
const type = snap.cardTypes.find((t) => t.id === scout.cardTypeId)!;
const key = (kind: string) => type.data.fields.find((f) => f.kind === kind)!.id;
const [abilities, text, keywords] = [key("abilities"), key("longText"), key("keywords")];
const ctx = { snap, library: effectLibrary, cardNames: {} };
const draw = (count: number, own?: string): Ability => ({ id: `d${count}`, name: "Study", trigger: { event: "played" }, steps: [{ do: "effect", effect: "cardforge.draw", params: { count } }], ...(own ? { text: own } : {}) }) as Ability;
const withText = (list: Ability[], more: object = {}): Card => ({ ...scout, values: { ...scout.values, [abilities]: list, [CARD_AUTO_TEXT_KEY]: { field: text }, ...more } });

/** What the core would hand out and store. */
let following: Card[] = [];
const stored = () => invoke.mock.calls.filter((c) => c[0] === "save_auto_texts").map((c) => c[1].texts);

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  following = [];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { texts: unknown[] }) => (cmd === "auto_text_cards" ? following : cmd === "save_auto_texts" ? args.texts.length : undefined));
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.queryCards.mockImplementation(async (q: CardQuery) => ({ cards: q.trashed ? [] : cards, total: cards.length }));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.generatorCardNotes.mockRejectedValue(new Error("none"));
});

function go(hash: string) {
  window.location.hash = hash;
  render(<App />);
}

describe("the words", () => {
  it("describes each ability on a line, prefers its own text, and never gives the card a keyword", () => {
    const kw = snap.keywords[0];
    const c = withText([draw(2), draw(1, `Gains {${kw.name}}.`)], { [keywords]: [{ id: kw.id }] });
    const lines = `${describeAbility(draw(2), ctx)}\nGains **${kw.name}**.`;
    expect(writeText(c.values, type, { field: text }, ctx)).toBe(lines);
    const more = writeText(c.values, type, { field: text, keywords: true }, ctx);
    expect(more.startsWith(`**${kw.name}`)).toBe(true);
    expect(more).not.toMatch(/[{}]/);
    expect(more.endsWith(lines)).toBe(true);
  });

  it("stays within the field's length", () => {
    const short = { ...type, data: { ...type.data, fields: type.data.fields.map((f) => (f.id === text ? { ...f, maxLength: 20 } : f)) } };
    const out = writeText(withText([draw(2, "é".repeat(50))]).values, short, { field: text }, ctx);
    expect([...out]).toHaveLength(20);
    expect(out.endsWith("…")).toBe(true);
  });

  it("finds the sides that are out of date, and leaves other cards alone", () => {
    const c = withText([draw(2)], { [CARD_BACK_KEY]: { mode: "face", values: { [abilities]: [draw(3)], [CARD_AUTO_TEXT_KEY]: { field: text } } } });
    const found = outdatedTexts([scout, c], ctx);
    expect(found.map((t) => [t.back, t.text])).toEqual([
      [false, describeAbility(draw(2), ctx)],
      [true, describeAbility(draw(3), ctx)],
    ]);
    const done = { ...c, values: fillBothSides(c.values, c.cardTypeId, ctx) };
    expect(outdatedTexts([done], ctx)).toEqual([]);
    // A back with only information has no abilities to describe.
    const infoBack = { ...done, values: { ...done.values, [CARD_BACK_KEY]: { mode: "info" as const, values: { [CARD_AUTO_TEXT_KEY]: { field: text } } } } };
    expect(outdatedTexts([infoBack], ctx)).toEqual([]);
    expect(fillBothSides(scout.values, scout.cardTypeId, ctx)).toBe(scout.values);
  });
});

describe("in the card editor", () => {
  it("writes the text when ticked, locks it, saves it, and leaves the words when unticked", async () => {
    const user = userEvent.setup();
    const c = { ...scout, values: { ...scout.values, [abilities]: [draw(2)], [text]: "Old words." } };
    mockApi.getCard.mockResolvedValue(c);
    mockApi.saveCard.mockImplementation(async (x: Card) => ({ ...c, ...x, parked: {} }));
    go(`#/cards/${scout.id}?tab=config`);
    const label = type.data.fields.find((f) => f.id === text)!.label;
    const box = await screen.findByLabelText(label);
    expect(box).toHaveValue("Old words.");
    const tick = screen.getByRole("checkbox", { name: `${label}: write it from the abilities` });
    expect(tick).not.toBeChecked();
    await user.click(tick);
    const want = describeAbility(draw(2), ctx);
    expect(box).toHaveValue(want);
    expect(box).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(mockApi.saveCard.mock.calls[0][0].values).toMatchObject({ [text]: want, [CARD_AUTO_TEXT_KEY]: { field: text } });
    await user.click(tick);
    expect(box).toHaveValue(want);
    expect(box).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(mockApi.saveCard.mock.calls[1][0].values).not.toHaveProperty(CARD_AUTO_TEXT_KEY);
  });

  it("offers it for the other side too, and not on a back with only information", async () => {
    const user = userEvent.setup();
    mockApi.getCard.mockResolvedValue({ ...scout, values: { ...scout.values, [CARD_BACK_KEY]: { mode: "face", values: { ...scout.values, [abilities]: [draw(3)] } } } });
    go(`#/cards/${scout.id}?tab=config`);
    const back = within(await screen.findByRole("group", { name: "Back side" }));
    await user.click(back.getByRole("checkbox", { name: /^Back: .*write it from the abilities$/ }));
    expect(back.getByDisplayValue(describeAbility(draw(3), ctx))).toBeDisabled();
    await user.selectOptions(back.getByLabelText("The back side is"), "info");
    expect(back.queryByRole("checkbox", { name: /write it from the abilities/ })).toBeNull();
    expect(back.getByDisplayValue(describeAbility(draw(3), ctx))).toBeEnabled();
  });
});

describe("keeping up with the game", () => {
  it("brings old texts up to date when a project opens and after a change, and stores nothing otherwise", async () => {
    following = [withText([draw(2)])];
    go("#/");
    const want = [{ id: scout.id, back: false, field: text, text: describeAbility(draw(2), ctx) }];
    await waitFor(() => expect(stored()).toEqual([want]));
    following = [withText([draw(2)], { [text]: want[0].text })];
    const asked = () => invoke.mock.calls.filter((c) => c[0] === "auto_text_cards").length;
    const n = asked();
    act(() => gameChanged());
    await waitFor(() => expect(asked()).toBe(n + 1));
    await act(async () => new Promise((r) => setTimeout(r, 20)));
    expect(stored()).toHaveLength(1);
  });

  it("does nothing in a project that is read-only", async () => {
    mockApi.currentProject.mockResolvedValue({ ...projectView, readOnly: true });
    following = [withText([draw(2)])];
    go("#/");
    await waitFor(() => expect(mockApi.currentProject).toHaveBeenCalled());
    await act(async () => new Promise((r) => setTimeout(r, 300)));
    expect(stored()).toEqual([]);
  });
});
