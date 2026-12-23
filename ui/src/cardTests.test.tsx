import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { demoCards } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  listCards: vi.fn(),
  testMatchView: vi.fn(),
  logFrontendError: vi.fn(),
}));
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { call } from "./api/client";
import { App } from "./App";
import { likelyStart, SaveCardTest } from "./cardtests/SaveCardTest";
import { runCardTests, showCardTestsOf, type CardTestResult } from "./cardtests/model";

const [card] = demoCards();
const test = (patch: Partial<CardTestResult> = {}): CardTestResult => ({ file: "1.json", name: "Bolt hits", savedAt: "2026-12-22T00:00:00Z", commands: 2, cards: [card.id], status: "same", messages: [], ...patch });
const different = (patch: Partial<CardTestResult> = {}) => test({ status: "different", messages: ["Tide Warden (Player 2) has Health 9, not 4."], ...patch });
let results: CardTestResult[];

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  showCardTestsOf(null);
  results = [test()];
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listCards.mockResolvedValue([card]);
  mockApi.testMatchView.mockResolvedValue(null);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string) => (cmd === "run_card_tests" ? results : undefined));
});
const runs = () => invoke.mock.calls.filter(([c]) => c === "run_card_tests").length;
const open = (hash: string) => {
  window.location.hash = hash;
  return render(<App />);
};

describe("Card tests screen", () => {
  it("lists tests that changed first, says what changed and accepts it", async () => {
    const user = userEvent.setup();
    results = [test(), different({ file: "2.json", name: "Warden holds" })];
    open("#/card-tests");
    const list = await screen.findByRole("list", { name: "Card tests" });
    await within(list).findByText("Warden holds");
    expect(within(list).getAllByText(/Bolt hits|Warden holds/).map((x) => x.textContent)).toEqual(["Warden holds", "Bolt hits"]);
    expect(list).toHaveTextContent("Tide Warden (Player 2) has Health 9, not 4.");
    expect(list).toHaveTextContent(card.name);
    expect(screen.getByText("Tests with a different result: 1 of 2.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Card tests/ })).toHaveTextContent("1");
    results = [test(), test({ file: "2.json", name: "Warden holds" })];
    await user.click(screen.getByRole("button", { name: "Accept new result" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("accept_card_test", { file: "2.json" }));
    expect(await screen.findByText("Every test gives its recorded result.")).toBeInTheDocument();
  });

  it("asks before a test takes the place of a running match", async () => {
    const user = userEvent.setup();
    mockApi.testMatchView.mockResolvedValue({});
    open("#/card-tests");
    await user.click(await screen.findByRole("button", { name: "Watch" }));
    await screen.findByRole("button", { name: "Watch the test" });
    expect(invoke).not.toHaveBeenCalledWith("open_card_test", expect.anything());
  });

  it("renames and deletes", async () => {
    const user = userEvent.setup();
    open("#/card-tests");
    await user.click(await screen.findByRole("button", { name: "Rename" }));
    const dialog = screen.getByRole("dialog");
    await user.clear(within(dialog).getByLabelText("Name"));
    await user.type(within(dialog).getByLabelText("Name"), "Bolt freezes");
    await user.click(within(dialog).getByRole("button", { name: "Rename" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("rename_card_test", { file: "1.json", name: "Bolt freezes" }));
    await user.click(await screen.findByRole("button", { name: "Delete" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("delete_card_test", { file: "1.json" }));
  });
});

describe("running by itself", () => {
  it("runs after a change and says when a test starts to differ", async () => {
    open("#/settings");
    await waitFor(() => expect(runs()).toBe(1), { timeout: 4000 });
    results = [different()];
    await act(async () => {
      await call("save_card", {});
      await call("save_rules", {});
    });
    const toast = await screen.findByRole("status", { name: "Card tests" }, { timeout: 4000 });
    expect(runs()).toBe(2);
    expect(toast).toHaveTextContent("Card test “Bolt hits” has a new result");
    // Still broken after the next run, and gone once it is fixed.
    await act(() => runCardTests());
    expect(toast).toBeInTheDocument();
    results = [test()];
    await act(() => runCardTests());
    expect(screen.queryByRole("status", { name: "Card tests" })).not.toBeInTheDocument();
  }, 12000);

  it("stays quiet about tests that already differed, and when turned off", async () => {
    results = [different()];
    localStorage.setItem("card-tests-auto", "off");
    open("#/settings");
    await screen.findByRole("heading", { level: 1 });
    await act(() => runCardTests());
    await act(() => runCardTests());
    expect(screen.queryByRole("status", { name: "Card tests" })).not.toBeInTheDocument();
    await act(async () => void (await call("save_card", {})));
    await new Promise((r) => setTimeout(r, 1800));
    expect(runs()).toBe(2);
  });
});

describe("Save as card test", () => {
  const steps = ["mulligan", "playCard", "choose", "endTurn"].map((kind) => ({ kind, text: kind }));
  it("starts at the last card played", () => {
    expect(likelyStart(steps, 4)).toBe(1);
    expect(likelyStart(steps, 1)).toBe(0);
  });
  it("saves the chosen moves up to the step on screen", async () => {
    const user = userEvent.setup();
    const onSaved = vi.fn();
    render(<SaveCardTest steps={steps} to={3} onClose={() => {}} onSaved={onSaved} />);
    expect(screen.getAllByRole("option")).toHaveLength(3);
    await user.type(screen.getByLabelText("What should happen"), " It freezes ");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalledWith("It freezes"));
    expect(invoke).toHaveBeenCalledWith("save_card_test", { place: "bench", name: "It freezes", from: 1, to: 3 });
  });
});
