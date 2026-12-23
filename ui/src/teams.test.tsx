import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import type { Ability, Card, Deck, GameRules, MatchView, SetupSnapshot, TeamRules } from "./api/types";
import { ownerOptions } from "./effects/controls";
import { describeAbility } from "./effects/describe";
import { fitTeams, TeamEditor, teamSummary } from "./setup/TeamEditor";
import { HandOverButtons, moreSeats, moreSeatsReady, turnWords, winnersWords, withMoreSeats } from "./table/seats";
import { demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
const withTeams = (teams: TeamRules): SetupSnapshot => ({ ...snap, rules: { ...snap.rules, players: teams.seats.length, teams } });

describe("the team settings", () => {
  it("picks who plays together and keeps only what is used", async () => {
    const user = userEvent.setup();
    let rules: GameRules = snap.rules;
    function Harness() {
      const [r, setR] = useState(snap.rules);
      return (
        <TeamEditor
          rules={r}
          snap={snap}
          onChange={(p) => {
            rules = { ...r, ...p };
            setR(rules);
          }}
        />
      );
    }
    render(<Harness />);
    await user.selectOptions(screen.getByLabelText("Teams"), "2v2");
    expect([rules.players, rules.teams]).toEqual([4, { seats: [0, 1, 0, 1] }]);
    await user.selectOptions(screen.getByLabelText("Team turns"), "together");
    await user.click(screen.getByLabelText(snap.resources[0].name));
    await user.type(screen.getByLabelText("Name of team 2"), "Red");
    await user.click(screen.getByLabelText(/see each other's hands/));
    expect(rules.teams).toEqual({ seats: [0, 1, 0, 1], turns: "together", shared: [snap.resources[0].id], names: ["", "Red"], seeHands: true });
    expect(teamSummary(rules)).toBe("2 against 2, each team has its turn together");
    await user.click(screen.getByLabelText(snap.resources[0].name));
    await user.selectOptions(screen.getByLabelText("Team turns"), "alternate");
    expect(rules.teams).not.toHaveProperty("shared");
    expect(rules.teams).not.toHaveProperty("turns");
    await user.selectOptions(screen.getByLabelText("Team of player 3"), "1");
    expect(screen.getByLabelText("Teams")).toHaveValue("1v3");
    await user.selectOptions(screen.getByLabelText("Teams"), "");
    expect(rules.teams).toBeUndefined();
  });

  it("follows the number of players", () => {
    expect(fitTeams({ seats: [0, 1, 0, 1] }, 3)?.seats).toEqual([0, 1, 0]);
    expect(fitTeams({ seats: [0, 0, 1] }, 2)?.seats).toEqual([0, 1]);
    expect(fitTeams({ seats: [0, 1] }, 4)?.seats).toEqual([0, 1, 0, 1]);
    expect(fitTeams(undefined, 4)).toBeUndefined();
  });
});

describe("teammates in abilities", () => {
  it("offers and describes them", () => {
    expect(ownerOptions(snap).map((o) => o.value)).toEqual(["self", "opponent", "any"]);
    expect(ownerOptions(snap, "ally")).toHaveLength(5);
    const teams = withTeams({ seats: [0, 1, 0, 1] });
    expect(ownerOptions(teams, undefined, true).map((o) => o.label)).toContain("A teammate");
    const a: Ability = {
      id: "a",
      trigger: { event: "turnStarts", whose: "team" },
      targets: [{ key: "t", kind: "card", filter: { owner: "ally" }, count: { min: 1, max: 1 } }],
      steps: [
        { do: "effect", effect: "cardforge.draw", params: { count: 1 }, target: "yourAllies" },
        { do: "effect", effect: "cardforge.destroy", params: {}, target: "t" },
      ],
    };
    const text = describeAbility(a, { snap: teams, library: [] });
    expect(text).toMatch(/your team's turn/);
    expect(text).toMatch(/your teammates/);
    expect(text).toMatch(/a teammate controls/);
  });
});

describe("matches for more than two", () => {
  const deck = (id: string): Deck => ({ id, name: id, cards: [{ cardId: "c", count: 2 }] }) as unknown as Deck;
  const cards = [{ id: "c", name: "C" }] as unknown as Card[];
  const start = { decks: [["c"], ["c"]], leaders: [null, null], seats: [] };

  it("adds the other seats to a match start", () => {
    const seats = moreSeats([{ deckId: "d", computer: "easy" }, { deckId: "e", name: "Kim" }], 4);
    expect(moreSeats(null, 2)).toEqual([]);
    expect(moreSeatsReady(seats, [deck("d")], snap)).toBe(false);
    expect(moreSeatsReady(seats, [deck("d"), deck("e")], snap)).toBe(true);
    const all = withMoreSeats(start, seats, [deck("d"), deck("e")], cards, snap);
    expect(all.decks).toEqual([["c"], ["c"], ["c", "c"], ["c", "c"]]);
    expect(all.leaders).toEqual([null, null, null, null]);
    expect(all.seats).toEqual([{}, {}, { name: "Computer 3", ai: "easy" }, { name: "Kim" }]);
    expect(withMoreSeats(start, [], [], cards, snap)).toBe(start);
    expect(() => withMoreSeats(start, seats, [], cards, snap)).toThrow(/no longer exists/);
  });

  const view = {
    activePlayer: 2,
    players: [0, 1, 0, 1].map((team, index) => ({ index, team, resources: [], pools: [], outcome: null })),
    teams: [
      { name: "Blue", players: [0, 2] },
      { name: "Red", players: [1, 3] },
    ],
    handOver: [0],
    choice: null,
  } as unknown as MatchView;
  const nameOf = (p: number) => `P${p + 1}`;

  it("says whose turn it is and who won", async () => {
    expect(turnWords({ ...view, teamTurns: true }, nameOf)).toBe("Blue's turn, P3 acts");
    expect(turnWords(view, nameOf)).toBe("P3's turn");
    expect(winnersWords(view, [1, 3], nameOf)).toBe("Red won");
    expect(winnersWords({ ...view, teams: undefined }, [1], nameOf)).toBe("P2 won");
    const give = vi.fn();
    render(<HandOverButtons view={view} disabled={false} nameOf={nameOf} onHandOver={give} />);
    await userEvent.click(screen.getByRole("button", { name: "Let P1 act" }));
    expect(give).toHaveBeenCalledWith(0);
  });
});
