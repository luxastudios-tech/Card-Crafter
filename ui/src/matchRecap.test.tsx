import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Recap } from "./table/matchTools";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke }));

import { RecapButton, ticks } from "./table/MatchRecap";

const recap: Recap = {
  players: ["Ana", "Ben"],
  winners: [1],
  reason: "every other player lost",
  turns: 3,
  charts: [
    { id: "h", name: "Health", decides: true, players: [[20, 20, 8, 0], [20, 17, 17, 17]] },
    { id: "e", name: "Energy", decides: false, players: [[0, 1, 1, 2], [0, 0, 1, 1]] },
  ],
  turning: { fromTurn: 2, toTurn: 3, text: "Ben took the lead in round 2 and kept it." },
  timeline: [
    { turn: 1, player: 0, step: 2, lines: ["Ana played Ember Scout."] },
    { turn: 2, player: 1, step: 5, lines: ["Ben played Fireball."] },
    { turn: 3, player: 0, step: 6, lines: [] },
  ],
  cards: [{ cardId: "c1", name: "Fireball", player: 1, text: "12 damage to players" }],
};

beforeEach(() => {
  invoke.mockReset();
  invoke.mockResolvedValue(recap);
});

describe("Match recap", () => {
  it("tells the match, and shows the board after a turn", async () => {
    const user = userEvent.setup();
    const onLook = vi.fn();
    render(<RecapButton place="bench" onLook={onLook} />);
    await user.click(screen.getByRole("button", { name: "Match recap" }));
    const dialog = await screen.findByRole("dialog", { name: "Match recap" });
    expect(dialog).toHaveTextContent("Ben won on turn 3: every other player lost.");
    const turning = within(dialog).getByRole("region", { name: "Turning point" });
    expect(turning).toHaveTextContent("Ben took the lead in round 2 and kept it.");
    expect(within(turning).getByText("Ben played Fireball.")).toBeInTheDocument();
    expect(turning).not.toHaveTextContent("Ember Scout");
    expect(within(dialog).getByRole("region", { name: "Cards that did the most" })).toHaveTextContent("12 damage to players");
    expect(within(dialog).getByText("Nothing was played.")).toBeInTheDocument();
    // The numbers behind the chart, and the other resource.
    expect(within(dialog).getByRole("row", { name: "Turn 2 8 17" })).toBeInTheDocument();
    await user.selectOptions(within(dialog).getByLabelText("Resource shown"), "Energy");
    expect(within(dialog).getByRole("row", { name: "Turn 3 2 1" })).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Show the board after turn 2" }));
    expect(onLook).toHaveBeenCalledWith(5);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    // Opening it again does not work it out again.
    await user.click(screen.getByRole("button", { name: "Match recap" }));
    await screen.findByRole("dialog");
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it("shows the amounts of the turn pointed at", async () => {
    const user = userEvent.setup();
    render(<RecapButton place="table" />);
    await user.click(screen.getByRole("button", { name: "Match recap" }));
    const chart = await screen.findByRole("img", { name: /Health of Ana and Ben/ });
    chart.getBoundingClientRect = () => ({ left: 0, width: 600, top: 0, height: 200, right: 600, bottom: 200, x: 0, y: 0, toJSON: () => "" });
    fireEvent.mouseMove(chart, { clientX: 400 });
    const tip = chart.parentElement!.querySelector(".recap-tip");
    await waitFor(() => expect(tip ?? chart.parentElement!.querySelector(".recap-tip")).toHaveTextContent("Turn 2 8 Ana 17 Ben"));
    expect(screen.queryByRole("button", { name: /Show the board/ })).not.toBeInTheDocument();
  });

  it("says so when it cannot be worked out", async () => {
    const user = userEvent.setup();
    invoke.mockRejectedValue("this match cannot be played again");
    render(<RecapButton place="table" />);
    await user.click(screen.getByRole("button", { name: "Match recap" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("this match cannot be played again");
  });

  it("has round axis steps that cover the amounts", () => {
    expect(ticks(0, 20)).toEqual([0, 5, 10, 15, 20]);
    expect(ticks(0, 1)).toEqual([0, 1]);
    expect(ticks(-3, 8000)).toEqual([-5000, 0, 5000, 10000].slice(0));
  });
});
