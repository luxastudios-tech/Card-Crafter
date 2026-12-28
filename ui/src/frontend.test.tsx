import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FrontEnd, GameRules } from "./api/types";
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
import { FRONT_PRESETS, collectionEntries, completion, presetFrontEnd, startScreen, tableLookFor, withFrontEnd } from "./frontend/model";

const snap = demoSnapshot();
const cards = demoCards();
// The demo's Skeleton is made by abilities only: no collection counts it.
const shown = cards.filter((c) => !c.values.$keptOut);

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.saveRules.mockResolvedValue(undefined);
  mockApi.customEffectReport.mockResolvedValue({ dependencies: [], warnings: [] });
  mockApi.logFrontendError.mockResolvedValue(undefined);
});

describe("front end model", () => {
  it("builds every preset with a home screen whose buttons all lead somewhere", () => {
    for (const p of FRONT_PRESETS) {
      const f = presetFrontEnd(p.id, { theme: { textColor: "#ffffff" } }, snap.rules, cards.map((c) => c.id));
      expect(f.enabled).toBe(true);
      expect(f.theme?.textColor).toBe("#ffffff");
      expect(startScreen(f)?.id).toBe("home");
      const ids = new Set(f.screens!.map((s) => s.id));
      for (const s of f.screens!)
        for (const b of s.blocks ?? []) {
          const actions = b.kind === "menu" ? b.items.map((i) => i.action) : b.kind === "button" ? [b.action] : [];
          for (const a of actions) if (a.type === "screen") expect(ids.has(a.screenId)).toBe(true);
        }
    }
  });

  it("leaves Open packs out of presets for games without packs", () => {
    const f = presetFrontEnd("classic", {}, { ...snap.rules, packs: { enabled: false } }, []);
    const menu = f.screens![0].blocks!.find((b) => b.kind === "menu");
    expect(menu?.kind === "menu" && menu.items.some((i) => i.action.type === "packs")).toBe(false);
  });

  it("counts the collection and treats games without packs as all unlocked", () => {
    expect(collectionEntries(["a", "b"], null).every((e) => e.owned)).toBe(true);
    const e = collectionEntries(["a", "b", "c", "d"], [
      { cardId: "a", pulled: 2, allowed: 2 },
      { cardId: "b", pulled: 0, allowed: 0 },
      { cardId: "c", pulled: 0, allowed: null },
    ]);
    expect(e.map((x) => x.owned)).toEqual([true, false, true, false]);
    expect(e[0].copies).toBe(2);
    expect(completion(e)).toBe(50);
  });

  it("picks the chosen table look, else the main table", () => {
    const rules: GameRules = { ...snap.rules, table: { cardBackAssetId: "main" }, frontEnd: { tableLooks: [{ id: "look1", name: "Night", table: { cardBackAssetId: "night" } }] } };
    expect(tableLookFor(rules, "look1")?.cardBackAssetId).toBe("night");
    expect(tableLookFor(rules, "gone")?.cardBackAssetId).toBe("main");
    expect(tableLookFor(rules, null)?.cardBackAssetId).toBe("main");
  });

  it("replaces only the front end in the rules", () => {
    const out = withFrontEnd(snap.rules, { enabled: true, screens: [] });
    expect(out.zones).toEqual(snap.rules.zones);
    expect(out.frontEnd?.enabled).toBe(true);
    expect(withFrontEnd({ ...snap.rules, frontEnd: { enabled: true } }, {}).frontEnd).toBeUndefined();
  });
});

describe("Front End tab", () => {
  it("is in the sidebar and saves a preset front end into the rules", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/";
    render(<App />);
    await user.click(await screen.findByRole("link", { name: "Front End" }));
    expect(await screen.findByRole("heading", { name: "Front End" })).toBeInTheDocument();
    expect(screen.getByText(/No screens yet/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Use the template Classic" }));
    // The canvas is the real renderer: the preset's menu shows its buttons.
    const canvas = screen.getByRole("region", { name: "Home" });
    expect(within(canvas).getByRole("button", { name: "Collection" })).toBeInTheDocument();
    expect(within(canvas).getByRole("heading", { name: "Alpha" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save front end" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const saved = mockApi.saveRules.mock.calls[0][0] as GameRules;
    expect(saved.zones).toEqual(snap.rules.zones);
    expect(saved.frontEnd?.enabled).toBe(true);
    expect(saved.frontEnd?.screens?.map((s) => s.id)).toEqual(["home", "play"]);
  });

  it("adds a button, edits its label and action, and undoes", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/front-end";
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Add a screen" }));
    await user.click(screen.getByRole("button", { name: "Add button" }));
    const props = screen.getByRole("group", { name: "Block properties" });
    const label = within(props).getByRole("textbox", { name: "Button label" });
    await user.clear(label);
    await user.type(label, "Battle!");
    await user.selectOptions(within(props).getByRole("combobox", { name: "Does" }), "play");
    await user.selectOptions(within(props).getByRole("combobox", { name: "Does: who plays" }), "computer");
    expect(within(screen.getByRole("region", { name: "Home" })).getByRole("button", { name: "Battle!" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save front end" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const f = (mockApi.saveRules.mock.calls[0][0] as GameRules).frontEnd!;
    const b = f.screens![0].blocks![0];
    expect(b).toMatchObject({ kind: "button", label: "Battle!", action: { type: "play", mode: "computer" } });
    // Undo steps back one change at a time.
    await user.click(screen.getByRole("button", { name: "Undo" }));
    await user.click(screen.getByRole("button", { name: "Button" }));
    expect(within(screen.getByRole("group", { name: "Block properties" })).getByRole("combobox", { name: "Does: who plays" })).toHaveValue("choose");
  });

  it("previews the front end: collection, profile and back", async () => {
    const user = userEvent.setup();
    const front = presetFrontEnd("classic", {}, snap.rules, []);
    mockApi.getSetup.mockResolvedValue({ ...snap, rules: { ...snap.rules, packs: { enabled: false }, frontEnd: front } });
    window.location.hash = "#/front-end";
    render(<App />);
    await user.click(await screen.findByRole("tab", { name: "Preview as player" }));
    const home = await screen.findByRole("region", { name: "Home" });
    await user.click(within(home).getByRole("button", { name: "Collection" }));
    expect(await screen.findByRole("heading", { name: "Collection" })).toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "Cards" })).getAllByRole("listitem").length).toBe(shown.length);
    await user.click(screen.getByRole("button", { name: "← Back" }));
    await user.click(within(screen.getByRole("region", { name: "Home" })).getByRole("button", { name: "Your profile" }));
    await user.type(screen.getByRole("textbox", { name: "Your name" }), "Sam");
    await user.click(screen.getByRole("button", { name: "Save profile" }));
    expect(await screen.findByText("Profile saved.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "← Back" }));
    expect(within(screen.getByRole("region", { name: "Home" })).getByText("Sam")).toBeInTheDocument();
    // Play opens Homebrew's own screens in the Player; the preview says so.
    await user.click(within(screen.getByRole("region", { name: "Home" })).getByRole("button", { name: "Play" }));
    await user.click(within(await screen.findByRole("region", { name: "Play" })).getByRole("button", { name: "Against the computer" }));
    expect(await screen.findByText(/the match setup with the computer as Player 2/)).toBeInTheDocument();
  });
});

describe("front end shell", () => {
  const front: FrontEnd = presetFrontEnd("classic", { tableLooks: [{ id: "look1", name: "Night table", table: {} }] }, { ...snap.rules, packs: { enabled: true } }, []);
  const shell = (over: Partial<Parameters<typeof FrontEndShell>[0]> = {}) => {
    const renderBuiltIn = vi.fn((page: string) => <p>Built-in {page}</p>);
    const saveProfile = vi.fn(async (p) => p);
    render(
      <FrontEndShell
        front={front}
        snap={{ ...snap, rules: { ...snap.rules, packs: { enabled: true }, frontEnd: front } }}
        cards={cards}
        gameName="Five Realms"
        gameKey="game-1"
        profile={{ name: "Ada" }}
        saveProfile={saveProfile}
        ownership={cards.map((c, i) => ({ cardId: c.id, pulled: i % 2, allowed: i % 2 }))}
        renderBuiltIn={renderBuiltIn}
        {...over}
      />,
    );
    return { renderBuiltIn, saveProfile };
  };

  it("runs built-in pages from buttons and shows locked cards faded", async () => {
    const user = userEvent.setup();
    const { renderBuiltIn } = shell();
    const home = screen.getByRole("region", { name: "Home" });
    expect(within(home).getByText("Ada")).toBeInTheDocument();
    await user.click(within(home).getByRole("button", { name: "Open packs" }));
    expect(screen.getByText("Built-in packs")).toBeInTheDocument();
    expect(renderBuiltIn).toHaveBeenLastCalledWith("packs", { type: "packs" }, expect.any(Function), expect.any(Function));
    await user.click(screen.getByRole("button", { name: "← Back" }));
    await user.click(within(screen.getByRole("region", { name: "Home" })).getByRole("button", { name: "Collection" }));
    const had = shown.filter((c) => cards.indexOf(c) % 2).length;
    expect(screen.getAllByRole("button", { name: /\(locked\)/ }).length).toBe(shown.length - had);
    expect(screen.getByLabelText("Collection completion")).toHaveTextContent(`${had} of ${shown.length} cards`);
    await user.click(screen.getByRole("checkbox", { name: "Only cards I have" }));
    expect(screen.queryAllByRole("button", { name: /\(locked\)/ })).toHaveLength(0);
  });

  it("lets the player pick a table look in Settings", async () => {
    const user = userEvent.setup();
    shell();
    await user.click(within(screen.getByRole("region", { name: "Home" })).getByRole("button", { name: "Settings" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Table look" }), "look1");
    expect(localStorage.getItem("table-look:game-1")).toBe("look1");
  });

  it("hides buttons for features the game does not have", () => {
    shell({ snap: { ...snap, rules: { ...snap.rules, packs: { enabled: false }, frontEnd: front } } });
    expect(within(screen.getByRole("region", { name: "Home" })).queryByRole("button", { name: "Open packs" })).not.toBeInTheDocument();
  });
});
