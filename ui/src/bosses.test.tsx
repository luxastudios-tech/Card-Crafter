import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MatchView, SetupSnapshot } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke: vi.fn(async () => []) }));

import { BossEditor, bossResource } from "./opponents/BossEditor";
import { tidy, type BossData } from "./opponents/model";
import { BossBar } from "./table/boss";
import { BossFighters, moreSeats, withBossSeats } from "./table/seats";

const snap = demoSnapshot();
const cards = demoCards();
const health = snap.resources.find((r) => r.name === "Health")!;
let latest: BossData | undefined;
function Host({ start }: { start?: BossData }) {
  const [boss, setBoss] = useState(start);
  latest = boss;
  return <BossEditor value={boss} onChange={setBoss} snap={snap} cards={cards} />;
}
beforeEach(() => {
  latest = undefined;
});

describe("the boss part of a computer opponent", () => {
  it("is off until it is turned on, and counts on what the rules lose by", async () => {
    render(<Host />);
    expect(screen.queryByLabelText("Boss resource")).not.toBeInTheDocument();
    await userEvent.click(screen.getByLabelText("This opponent is a boss"));
    expect(latest).toEqual({ resource: health.id });
    expect(bossResource(snap)).toBe(health.id);
    await userEvent.click(screen.getByLabelText("This opponent is a boss"));
    expect(latest).toBeUndefined();
  });

  it("sets its start, what more players add, and phases with cards and a line", async () => {
    const user = userEvent.setup();
    render(<Host start={{ resource: health.id }} />);
    await user.type(screen.getByLabelText("Boss starting Health"), "40");
    await user.type(screen.getByLabelText("Boss Health for each extra player"), "15");
    await user.click(screen.getByRole("button", { name: "Add phase" }));
    await user.click(screen.getByRole("button", { name: "Add phase" }));
    expect(latest!.phases!.map((p) => p.at)).toEqual([{ kind: "percent", percent: 50 }, { kind: "percent", percent: 25 }]);
    const first = within(screen.getByRole("group", { name: "Boss phase 1" }));
    await user.selectOptions(first.getByLabelText("Phase 1 counted in"), "amount");
    await user.type(first.getByLabelText("Phase 1 line"), "Enough!");
    await user.click(first.getByRole("button", { name: "Add a card to Phase 1" }));
    await user.click(first.getByText(/How it plays from here/));
    await user.click(first.getByLabelText("Change aggression"));
    expect(tidy({ boss: latest }).boss).toEqual({
      resource: health.id,
      amount: 40,
      perPlayer: { amount: 15 },
      phases: [
        { id: "phase_1", name: "Phase 1", at: { kind: "amount", amount: 20 }, line: "Enough!", summon: [{ cardId: cards[0].id, count: 1 }], style: { aggression: 2 } },
        { id: "phase_2", name: "Phase 2", at: { kind: "percent", percent: 25 } },
      ],
    });
    // A phase taken out and one put in do not share a key.
    await user.click(screen.getByRole("button", { name: "Remove Phase 1" }));
    await user.click(screen.getByRole("button", { name: "Add phase" }));
    expect(latest!.phases!.map((p) => p.id)).toEqual(["phase_2", "phase_1"]);
  });

  it("gives it abilities without a card, on its own turns", async () => {
    const user = userEvent.setup();
    render(<Host start={{ resource: health.id }} />);
    await user.click(screen.getByText(/Abilities it always has/));
    const list = within(screen.getByRole("group", { name: "Boss abilities" }));
    await user.click(list.getByRole("button", { name: /Add ability/ }));
    expect(latest!.abilities![0].trigger).toEqual({ event: "turnStarts", whose: "self" });
    const trigger = list.getByLabelText("Trigger");
    expect(within(trigger).queryByRole("option", { name: /Activated/i })).not.toBeInTheDocument();
    await user.selectOptions(trigger, "destroyed");
    expect(latest!.abilities![0].trigger).toMatchObject({ event: "destroyed", source: { who: "any" } });
  });
});

it("shows what is left of the boss, its phase and what comes next", () => {
  const view = {
    players: [
      { index: 0, resources: [{ id: health.id, name: "Health", value: 20 }] },
      { index: 1, resources: [{ id: health.id, name: "Health", value: 18 }] },
    ],
    bosses: [{ player: 1, resource: health.id, full: 40, phase: 1, phases: [{ name: "Angry", at: 20 }, { name: "Wild", at: 10 }] }],
  } as unknown as MatchView;
  const { rerender } = render(<BossBar view={view} nameOf={() => "Old King"} />);
  const bar = within(screen.getByRole("region", { name: "Boss: Old King" }));
  expect(bar.getByText("18 of 40 Health")).toBeInTheDocument();
  expect(bar.getByText("Angry")).toBeInTheDocument();
  expect(bar.getByText("Something changes at 10.")).toBeInTheDocument();
  expect(bar.getByRole("meter")).toHaveAttribute("aria-valuenow", "18");
  rerender(<BossBar view={{ ...view, bosses: undefined }} nameOf={() => "Old King"} />);
  expect(screen.queryByText("Old King")).not.toBeInTheDocument();
});

describe("players who fight a boss together", () => {
  const boss: BossData = { resource: health.id };
  const opponents = [
    { id: "king", name: "Old King", data: { boss } },
    { id: "slow", name: "Slow King", data: { boss: { ...boss, turns: "alternate" } } },
    { id: "bot", name: "Bot", data: {} },
  ];
  const game = (rules: object = {}) => ({ ...snap, aiOpponents: opponents, rules: { ...snap.rules, ...rules } }) as unknown as SetupSnapshot;

  it("gives a match against a boss its own seats and teams", () => {
    const duel = game();
    expect(withBossSeats(duel, ["", "opp:bot"], 3)).toBe(duel);
    expect(withBossSeats(duel, ["opp:king", "opp:king"], 3)).toBe(duel);
    // One player against it is an ordinary match for two, also in a game for more.
    expect(withBossSeats(duel, ["", "opp:king"], undefined).rules).toMatchObject({ players: 2 });
    expect(withBossSeats(game({ players: 4 }), ["", "opp:king"], 1).rules.teams).toBeUndefined();
    const three = withBossSeats(duel, ["", "opp:king"], 3).rules;
    expect(three).toMatchObject({ players: 4, teams: { seats: [0, 1, 0, 0], names: ["The team", "Old King"], turns: "together" } });
    expect(moreSeats([], three.players)).toHaveLength(2);
    expect(withBossSeats(duel, ["opp:slow", ""], 2).rules.teams).toMatchObject({ seats: [1, 0, 0], turns: "alternate" });
    // A game with teams keeps what they share; it starts with as many as it has.
    const own = game({ players: 3, teams: { seats: [0, 1, 0], shared: [health.id] } });
    expect(withBossSeats(own, ["", "opp:king"], undefined).rules).toMatchObject({ players: 3, teams: { shared: [health.id], turns: "alternate" } });
    expect(own.rules.teams!.names).toBeUndefined();
  });

  it("asks how many fight only when a boss is chosen", async () => {
    const pick = vi.fn();
    const { rerender } = render(<BossFighters snap={game()} choices={["", "easy"]} value={undefined} onChange={pick} />);
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
    rerender(<BossFighters snap={game()} choices={["", "opp:king"]} value={undefined} onChange={pick} />);
    expect(screen.getByLabelText("Players against the boss")).toHaveValue("1");
    await userEvent.selectOptions(screen.getByLabelText("Players against the boss"), "3 players together");
    expect(pick).toHaveBeenCalledWith(3);
  });
});
