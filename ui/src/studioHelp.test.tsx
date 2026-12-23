// Quick open (Ctrl+K) and the help panel (F1).
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import guide from "../../docs/user-guide.md?raw";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => Object.fromEntries(["getAppInfo", "getConfig", "currentProject", "listAssets", "getSetup", "queryCards", "listCards", "listDecks", "getCard", "effectLibrary", "generatorBatches", "generatorCardNotes", "logFrontendError"].map((k) => [k, vi.fn()])));
const mockStudio = vi.hoisted(() => Object.fromEntries(["cardNotes", "board", "document", "whereUsed"].map((k) => [k, vi.fn()])));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./studio/api", () => ({ studioApi: mockStudio }));

import { App } from "./App";
import { NAV_ITEMS } from "./nav";
import { anchor, chapter, parseGuide, searchGuide, topicFor, TOPIC_TITLES } from "./studio/helpTopics";
import { Markdown } from "./studio/Markdown";
import { bestMatches, score } from "./studio/quickOpenMatch";

const snap = demoSnapshot();
const cards = demoCards();
const scout = cards.find((c) => c.name === "Ember Scout")!;

beforeEach(() => {
  cleanup();
  localStorage.clear();
  [mockApi, mockStudio].forEach((m) => Object.values(m).forEach((f) => f.mockReset()));
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.getCard.mockResolvedValue(scout);
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listDecks.mockResolvedValue([]);
  mockApi.generatorBatches.mockResolvedValue([]);
  mockApi.generatorCardNotes.mockResolvedValue(null);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  mockApi.queryCards.mockResolvedValue({ cards, total: cards.length });
  mockStudio.cardNotes.mockResolvedValue({});
  mockStudio.board.mockResolvedValue([]);
  mockStudio.document.mockResolvedValue(null);
  mockStudio.whereUsed.mockResolvedValue([]);
});

const start = async (hash: string, heading: string | RegExp) => {
  window.location.hash = hash;
  render(<App />);
  await screen.findByRole("heading", { name: heading });
};

describe("quick open matching", () => {
  it("puts exact names, then starts, then words, then kinds first", () => {
    const e = (label: string, kind = "Unit") => ({ id: label, label, kind, to: "/" });
    const list = [e("Old Fire Wall"), e("Fireball", "Spell"), e("Fire"), e("Campfire"), e("Water")];
    expect(bestMatches(list, "fire", 9).map((x) => x.label)).toEqual(["Fire", "Fireball", "Old Fire Wall", "Campfire"]);
    expect(bestMatches(list, "ball spell", 9).map((x) => x.label)).toEqual(["Fireball"]);
    expect(bestMatches(list, "ofw", 9).map((x) => x.label)).toEqual(["Old Fire Wall"]);
    expect(bestMatches(list, "  ", 2)).toHaveLength(2);
  });
  it("ignores accents and capitals", () => {
    expect(score("Élan Vital", "Spell", "elan")).toBe(1);
    expect(score("Rock", "Unit", "x")).toBeNull();
  });
});

describe("quick open", () => {
  it("opens with Ctrl+K and goes to a card", async () => {
    const user = userEvent.setup();
    await start("#/", "Welcome to Homebrew");
    await user.keyboard("{Control>}k{/Control}");
    const box = await screen.findByRole("combobox", { name: /Find a card/ });
    expect(box).toHaveFocus();
    await user.type(box, "ember sc");
    const list = screen.getByRole("listbox", { name: "Results" });
    expect(await within(list).findByRole("option", { name: /Ember Scout/ })).toHaveAttribute("aria-selected", "true");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(window.location.hash).toBe(`#/cards/${scout.id}`));
    expect(screen.queryByRole("dialog", { name: "Quick open" })).toBeNull();
  });

  it("opens a setup item itself, also twice in a row", async () => {
    const user = userEvent.setup();
    await start("#/setup", "Game setup");
    const second = snap.keywords[1];
    for (let i = 0; i < 2; i++) {
      await user.click(screen.getByRole("button", { name: /Quick open/ }));
      await user.type(await screen.findByRole("combobox", { name: /Find a card/ }), second.name);
      await user.click(await screen.findByRole("option", { name: new RegExp(`${second.name}.*Keyword`) }));
      await waitFor(() => expect(screen.getByDisplayValue(second.name)).toBeInTheDocument());
      await user.click(screen.getAllByRole("button", { name: new RegExp(`^${snap.keywords[0].name}`) })[0]);
      await waitFor(() => expect(screen.queryByDisplayValue(second.name)).toBeNull());
    }
  });

  it("closes with Escape and gives the focus back", async () => {
    const user = userEvent.setup();
    await start("#/", "Welcome to Homebrew");
    const button = screen.getByRole("button", { name: /Quick open/ });
    await user.click(button);
    await user.type(await screen.findByRole("combobox", { name: /Find a card/ }), "zzzz");
    expect(screen.getByText("Nothing is called that.")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("combobox", { name: /Find a card/ })).toBeNull();
    expect(button).toHaveFocus();
  });
});

describe("help topics", () => {
  const sections = parseGuide(guide);
  it("has a real section for every screen", () => {
    for (const t of TOPIC_TITLES) expect(sections.map((s) => s.title)).toContain(t);
    for (const i of NAV_ITEMS) expect(topicFor(sections, i.path)).not.toBe("");
    expect(topicFor(sections, "/setup?tab=element&item=x")).toBe("4-elements");
    expect(topicFor(sections, "/cards")).toBe("the-library");
    expect(topicFor(sections, "/cards/abc")).toBe("the-card-editor");
  });
  it("splits a guide into chapters and parts, not inside code", () => {
    const s = parseGuide("# T\nintro\n## 1. One\na\n### Part\nb\n```\n## no\n```\n## Two\nc");
    expect(s.map((x) => [x.title, x.level, x.path])).toEqual([
      ["One", 2, []],
      ["Part", 3, ["One"]],
      ["Two", 2, []],
    ]);
    expect(chapter(s, "1-one").map((x) => x.title)).toEqual(["One", "Part"]);
    expect(s[1].body).toContain("## no");
    expect(anchor("Designing what players see (Front End)")).toBe("designing-what-players-see-front-end");
  });
  it("finds sections with all the words, titles first", () => {
    const hits = searchGuide(sections, "summoning requirements");
    expect(hits[0].section.title).toBe("Summoning requirements");
    expect(searchGuide(sections, "qqqzzz")).toEqual([]);
    expect(hits[0].snippet).not.toMatch(/[*`]/);
  });
  it("draws every section of the guide without leftover marks", () => {
    for (const s of sections) {
      const { container, unmount } = render(<Markdown text={s.body} />);
      container.querySelectorAll("code, pre").forEach((c) => c.remove());
      expect(container.textContent, s.title).not.toMatch(/\*\*|\]\(|^\s*\|/m);
      unmount();
    }
  });
  it("draws lists inside lists and tables", () => {
    render(<Markdown text={"1. First\n   more\n   - inner\n2. Second\n\n| A | B |\n|---|---|\n| x | **y** |"} />);
    expect(screen.getAllByRole("list")).toHaveLength(2);
    expect(screen.getAllByRole("listitem")).toHaveLength(3);
    expect(screen.getByRole("cell", { name: "y" }).querySelector("strong")).toBeTruthy();
  });
});

describe("help panel", () => {
  it("opens at the screen in front of you, follows it, searches and closes", async () => {
    const user = userEvent.setup();
    await start("#/cards", "Cards");
    await user.keyboard("{F1}");
    const help = await screen.findByRole("complementary", { name: "Help" });
    expect(within(help).getByRole("heading", { name: "The library" })).toBeInTheDocument();
    window.location.hash = "#/setup";
    expect(await within(help).findByRole("heading", { name: "Game setup: the building blocks" })).toBeInTheDocument();
    await user.type(within(help).getByRole("searchbox"), "summoning requirements");
    await user.click(within(within(help).getByRole("list", { name: "Search results" })).getByRole("button", { name: "Summoning requirements" }));
    expect(within(help).getByRole("heading", { name: "Summoning requirements" })).toBeInTheDocument();
    await user.click(within(help).getByRole("button", { name: "Contents" }));
    expect(within(help).getByRole("list", { name: "Contents" })).toBeInTheDocument();
    await user.click(within(help).getByRole("button", { name: "Close help" }));
    expect(screen.queryByRole("complementary", { name: "Help" })).toBeNull();
  });
});
