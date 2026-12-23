import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke }));

import type { Card, Deck, SetupSnapshot } from "./api/types";
import { actionAvailable } from "./frontend/model";
import { PlayerTutorials, TutorialOffer, playerTutorialHost } from "./player/PlayerTutorials";
import { tidy, type ScenarioData } from "./scenarios/model";
import { TutorialGuide, placeBubble } from "./tutorials/TutorialGuide";
import { TutorialSection } from "./tutorials/TutorialSection";
import { withDecks, type TutorialHost, type TutorialView } from "./tutorials/model";

let answers: Record<string, unknown>;
beforeEach(() => {
  answers = {};
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string) => answers[cmd]);
});

const snap = {
  rules: { players: 2, setup: { startingHand: 3 }, zones: [{ id: "deck", name: "Deck", role: "deck" }, { id: "hand", name: "Hand", role: "hand" }] },
  cardTypes: [{ id: "t", name: "Unit", data: { fields: [{ id: "ab", kind: "abilities" }], abilities: [] } }],
  scenarios: [],
} as unknown as SetupSnapshot;
const cards = [
  { id: "a", name: "Ant", cardTypeId: "t", values: {} },
  { id: "b", name: "Bee", cardTypeId: "t", values: { ab: [{ id: "x", name: "Sting", trigger: { event: "activated" } }, { id: "y", trigger: { event: "played" } }] } },
] as unknown as Card[];

describe("a scenario as a tutorial", () => {
  it("is saved without empty settings", () => {
    expect(tidy({ turn: 1, activePlayer: 0, tutorial: {} }).tutorial).toEqual({});
    expect(tidy({ turn: 1, activePlayer: 0, tutorial: { steps: [{ text: "Hi", free: false, early: true, wait: { type: "endTurn" } }], ending: " ", script: [{ turn: 2, player: 1, action: { type: "endTurn" } }] } }).tutorial).toEqual({ steps: [{ text: "Hi", wait: { type: "endTurn" } }], script: [{ turn: 2, action: { type: "endTurn" } }] });
    expect("tutorial" in tidy({ turn: 1, activePlayer: 0 })).toBe(false);
  });

  it("puts two decks on the board in one order", () => {
    const start: ScenarioData = { turn: 1, activePlayer: 0, cards: [{ cardId: "old", player: 0, zone: "deck" }, { cardId: "a", player: 0, zone: "hand" }, { cardId: "keep", player: 1, zone: "deck" }] };
    const d = withDecks(start, [["a", "a", "b"], []], "deck", 3, () => 0.999);
    expect(d.cards).toEqual([
      { cardId: "a", player: 0, zone: "hand" },
      { cardId: "keep", player: 1, zone: "deck" },
      { cardId: "a", player: 0, zone: "deck", copies: 2 },
      { cardId: "b", player: 0, zone: "deck" },
    ]);
    expect(d.players).toEqual([{ draw: 3 }]);
  });

  function Editor({ start }: { start: ScenarioData }) {
    const [data, setData] = useState(start);
    return (
      <MemoryRouter>
        <TutorialSection id="s" data={data} decks={[] as Deck[]} snap={snap} cards={cards} readOnly={false} ready save={async () => true} onChange={setData} />
        <output aria-label="data">{JSON.stringify(data)}</output>
      </MemoryRouter>
    );
  }
  const now = () => JSON.parse(screen.getByLabelText("data").textContent!) as ScenarioData;

  it("edits what a step waits for and points at", async () => {
    const user = userEvent.setup();
    render(<Editor start={{ turn: 1, activePlayer: 0, players: [{ deckId: "d" }] }} />);
    await user.click(screen.getByRole("checkbox", { name: /Teach new players/ }));
    expect(now().players).toEqual([{}]);
    await user.click(screen.getByRole("button", { name: "Add a step" }));
    await user.type(screen.getByLabelText("Step 1 message"), "Hello");
    await user.selectOptions(screen.getByLabelText("Step 1 waits for"), "Use an ability");
    await user.selectOptions(screen.getByLabelText("Step 1 waits for: card"), "Bee");
    expect(now().tutorial!.steps![0].wait).toEqual({ type: "activate", cardId: "b", ability: "x" });
    await user.selectOptions(screen.getByLabelText("Step 1 points at"), "A zone");
    await user.selectOptions(screen.getByLabelText("Step 1 points at: zone"), "Hand");
    expect(now().tutorial!.steps![0].point).toEqual({ type: "zone", zone: "hand", player: 0 });
    await user.click(screen.getByRole("button", { name: "Add a message before step 1" }));
    expect(now().tutorial!.steps!.map((s) => s.text)).toEqual(["", "Hello"]);
  });

  it("offers attacks and blocks only in a game with the combat system", async () => {
    const user = userEvent.setup();
    const { rerender } = render(<Editor start={{ turn: 1, activePlayer: 0, tutorial: { steps: [{ text: "Go" }] } }} />);
    const kinds = () => within(screen.getAllByRole("combobox").find((x) => within(x).queryByRole("option", { name: "End turn" }))!).getAllByRole("option").map((o) => o.textContent);
    expect(kinds()).not.toContain("Attack with a card");
    const rules = snap.rules as unknown as Record<string, unknown>;
    rules.combat = { system: { attack: "power", health: "health", resource: "life" } };
    try {
      rerender(<Editor start={{ turn: 1, activePlayer: 0 }} />);
      expect(kinds()).toContain("Attack with a card");
      expect(kinds()).not.toContain("Split damage among blockers");
      const pick = screen.getAllByRole("combobox").find((x) => within(x).queryByRole("option", { name: "Block with a card" }))!;
      await user.selectOptions(pick, "Block with a card");
      await user.selectOptions(screen.getByRole("combobox", { name: /attacker$/ }), "Bee");
      expect(JSON.parse(screen.getByLabelText("data").textContent!).tutorial.steps[0].wait).toEqual({ type: "block", cardId: "a", attacker: "b" });
    } finally {
      delete rules.combat;
    }
  });

  it("shows a recorded step that lets a teammate act", () => {
    const { rerender } = render(<Editor key="a" start={{ turn: 1, activePlayer: 0, tutorial: { steps: [{ text: "Go", wait: { type: "handOver", player: 2 } }] } }} />);
    expect(screen.getByLabelText("Step 1 waits for")).toHaveDisplayValue("Let a teammate act");
    expect(within(screen.getByRole("listitem", { name: "Step 1" })).getByText("Player 3")).toBeInTheDocument();
    // It names a teammate, so it is not offered for a new step.
    rerender(<Editor key="b" start={{ turn: 1, activePlayer: 0, tutorial: { steps: [{ text: "Go" }] } }} />);
    expect(within(screen.getByLabelText("Step 1 waits for")).queryByRole("option", { name: "Let a teammate act" })).toBeNull();
  });

  it("shows which step does not work, until something changes", async () => {
    const user = userEvent.setup();
    answers = { check_tutorial: { problem: { step: 1, why: "Ant cannot be played at this point" }, asides: [0] } };
    render(<Editor start={{ turn: 1, activePlayer: 0, tutorial: { steps: [{ text: "Hi" }, { text: "Ant", wait: { type: "play", cardId: "a" } }] } }} />);
    await user.click(screen.getByRole("button", { name: "Check every step" }));
    expect(await screen.findByText(/Step 2 does not work/)).toBeInTheDocument();
    expect(within(screen.getByRole("listitem", { name: "Step 2" })).getByText(/It stops here/)).toBeInTheDocument();
    expect(within(screen.getByRole("listitem", { name: "Step 1" })).getByText(/something to answer/)).toBeInTheDocument();
    await user.type(screen.getByLabelText("Step 1 message"), "!");
    expect(screen.queryByText(/Step 2 does not work/)).not.toBeInTheDocument();
  });
});

describe("the message beside the table", () => {
  const screenSize = { width: 1000, height: 800 };
  const size = { width: 300, height: 100 };
  const covers = (p: { left: number; top: number }, b: { left: number; top: number; width: number; height: number }) => p.left < b.left + b.width && p.left + size.width > b.left && p.top < b.top + b.height && p.top + size.height > b.top;

  it("hides neither the card nor where it goes", () => {
    const card = { left: 450, top: 640, width: 100, height: 140 };
    const zone = { left: 100, top: 400, width: 800, height: 200 };
    const p = placeBubble(size, screenSize, card, [zone]);
    expect(covers(p, card) || covers(p, zone)).toBe(false);
  });

  it("stays on screen", () => {
    for (const b of [{ left: 0, top: 0, width: 40, height: 20 }, { left: 960, top: 780, width: 40, height: 20 }, { left: 0, top: 0, width: 1000, height: 800 }]) {
      const p = placeBubble(size, screenSize, b, []);
      expect(p.left).toBeGreaterThanOrEqual(0);
      expect(p.top).toBeGreaterThanOrEqual(0);
      expect(p.left + size.width).toBeLessThanOrEqual(1000);
      expect(p.top + size.height).toBeLessThanOrEqual(800);
    }
  });

  const t: TutorialView = { id: "a", name: "Basics", step: 0, steps: 2, state: "read", text: "Hello", free: false };
  const guide = (p: Partial<TutorialView>, host: Partial<TutorialHost> = {}, onNext = vi.fn(), onStart = vi.fn()) => <TutorialGuide tutorial={{ ...t, ...p }} host={{ start: vi.fn(), next: vi.fn(), leave: vi.fn(), leaveLabel: "Leave", ...host }} busy={false} onNext={onNext} onStart={onStart} />;

  it("goes on with Next only where there is something to read", async () => {
    const onNext = vi.fn();
    const { rerender } = render(guide({}, {}, onNext));
    expect(screen.getByText("1 of 2")).toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "Next" }));
    expect(onNext).toHaveBeenCalled();
    rerender(guide({ step: 1, state: "move", text: "Play it" }));
    expect(screen.queryByRole("button", { name: "Next" })).not.toBeInTheDocument();
    rerender(guide({ step: 1, state: "stuck", text: "Play it", free: true }));
    expect(screen.getByRole("button", { name: "Skip this step" })).toBeInTheDocument();
    rerender(guide({ step: 1, state: "waiting", text: undefined }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("remembers a finished tutorial once and offers the next one", async () => {
    answers = { tutorial_done: true, player_tutorials: { offer: false, tutorials: [{ id: "a", name: "A", done: true }, { id: "b", name: "B", done: false }] } };
    const onStart = vi.fn();
    const host = playerTutorialHost("Kim", vi.fn());
    const { rerender } = render(guide({}, host));
    expect(invoke).not.toHaveBeenCalled();
    rerender(guide({ step: 2, state: "done", text: "Bye" }, host, vi.fn(), onStart));
    await userEvent.setup().click(await screen.findByRole("button", { name: "Next tutorial" }));
    expect(onStart).toHaveBeenCalledWith("b");
    expect(invoke.mock.calls.filter(([c]) => c === "tutorial_done")).toHaveLength(1);
  });

  it("does not call a match that ended early finished", () => {
    render(guide({ step: 1, state: "done", text: undefined }, { done: vi.fn() }));
    expect(screen.getByText(/ended before the last step/)).toBeInTheDocument();
  });
});

describe("tutorials in Homebrew Player", () => {
  it("offers the first one once, and takes no for an answer", async () => {
    answers = { player_tutorials: { offer: true, tutorials: [{ id: "a", name: "A", done: false }] } };
    const onPlay = vi.fn();
    const { unmount } = render(<TutorialOffer gameName="Five Realms" onPlay={onPlay} />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Skip" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(invoke).toHaveBeenCalledWith("tutorial_offered", undefined);
    expect(onPlay).not.toHaveBeenCalled();
    unmount();
    render(<TutorialOffer gameName="Five Realms" playerName="Kim" onPlay={onPlay} />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Start the tutorial" }));
    await waitFor(() => expect(onPlay).toHaveBeenCalled());
    expect(invoke).toHaveBeenCalledWith("start_tutorial", { id: "a", playerName: "Kim" });
  });

  it("lists them to play again", async () => {
    answers = { player_tutorials: { offer: false, tutorials: [{ id: "a", name: "A", text: "Lands.", done: true }] } };
    const onPlay = vi.fn();
    render(<PlayerTutorials onPlay={onPlay} />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Play again" }));
    await waitFor(() => expect(onPlay).toHaveBeenCalled());
  });

  it("shows a menu button only in a game that has one", () => {
    const of = (data: object) => ({ rules: {}, scenarios: [{ id: "a", name: "A", data }] }) as unknown as SetupSnapshot;
    expect(actionAvailable({ type: "tutorial" }, of({ tutorial: {} }))).toBe(true);
    expect(actionAvailable({ type: "tutorial" }, of({ puzzle: {} }))).toBe(false);
  });
});
